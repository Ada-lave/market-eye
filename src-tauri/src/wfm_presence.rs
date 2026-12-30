use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, State};
use tokio::sync::{oneshot, Mutex};
use tokio_tungstenite::tungstenite::{
    client::IntoClientRequest,
    http::{header, HeaderValue},
    Message,
};

const WFM_WS_URL: &str = "wss://ws.warframe.market/socket";
const PING_INTERVAL: Duration = Duration::from_secs(25);
const STATUS_REFRESH_INTERVAL: Duration = Duration::from_secs(300);
const OFFLINE_ACK_TIMEOUT: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, Serialize)]
pub struct WfmPresenceSnapshot {
    pub active: bool,
    pub connected: bool,
    pub status: String,
    pub error: Option<String>,
}

struct PresenceInner {
    /// Sends `true` when stopping should explicitly set WFM status to `invisible` (offline),
    /// or `false` when replacing the connection with a new status.
    stop_tx: Option<oneshot::Sender<bool>>,
    snapshot: WfmPresenceSnapshot,
}

pub struct WfmPresence {
    version: String,
    inner: Arc<Mutex<PresenceInner>>,
}

impl WfmPresence {
    pub fn new(version: &str) -> Self {
        Self {
            version: version.to_string(),
            inner: Arc::new(Mutex::new(PresenceInner {
                stop_tx: None,
                snapshot: WfmPresenceSnapshot {
                    active: false,
                    connected: false,
                    status: "ingame".to_string(),
                    error: None,
                },
            })),
        }
    }

    pub async fn stop(&self, app: Option<&AppHandle>) {
        let mut inner = self.inner.lock().await;
        if let Some(tx) = inner.stop_tx.take() {
            let _ = tx.send(true);
        }
        inner.snapshot.active = false;
        inner.snapshot.connected = false;
        inner.snapshot.status = "invisible".to_string();
        inner.snapshot.error = None;
        let snap = inner.snapshot.clone();
        drop(inner);
        if let Some(handle) = app {
            let _ = handle.emit_to("main", "wfm-presence-state", &snap);
        }
    }
}

fn normalize_status(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "online" => "online",
        "invisible" | "offline" => "invisible",
        _ => "ingame",
    }
}

fn build_set_status_message(id: &str, status: &str) -> String {
    json!({
        "route": "@wfm|cmd/status/set",
        "id": id,
        "payload": { "status": status }
    })
    .to_string()
}

fn is_status_set_reply(text: &str) -> bool {
    let Ok(packet) = serde_json::from_str::<Value>(text) else {
        return false;
    };
    matches!(
        packet.get("route").and_then(|v| v.as_str()),
        Some("@wfm|cmd/status/set:ok" | "@wfm|cmd/status/set:error")
    )
}

async fn update_snapshot(
    inner: &Arc<Mutex<PresenceInner>>,
    app: &AppHandle,
    connected: bool,
    error: Option<String>,
) {
    let snap = {
        let mut state = inner.lock().await;
        if !state.snapshot.active {
            return;
        }
        state.snapshot.connected = connected;
        state.snapshot.error = error;
        state.snapshot.clone()
    };
    let _ = app.emit_to("main", "wfm-presence-state", &snap);
}

async fn run_presence_loop(
    app: AppHandle,
    inner: Arc<Mutex<PresenceInner>>,
    version: String,
    token: String,
    target_status: String,
    mut stop_rx: oneshot::Receiver<bool>,
) {
    let mut backoff_secs: u64 = 2;

    loop {
        if stop_rx.try_recv().is_ok() {
            break;
        }

        let connect_result = async {
            let mut request = WFM_WS_URL
                .into_client_request()
                .map_err(|err| format!("WS request error: {err}"))?;
            let headers = request.headers_mut();
            headers.insert(
                "Sec-WebSocket-Protocol",
                HeaderValue::from_static("wfm"),
            );
            headers.insert(
                header::ORIGIN,
                HeaderValue::from_static("https://warframe.market"),
            );
            if let Ok(ua) = HeaderValue::from_str(&format!(
                "WarframeEye-Desktop/{version} (+https://github.com/Ada-lave/warframe-eye)"
            )) {
                headers.insert(header::USER_AGENT, ua);
            }
            if let Ok(cookie) = HeaderValue::from_str(&format!("JWT={token}")) {
                headers.insert(header::COOKIE, cookie);
            }
            if let Ok(auth) = HeaderValue::from_str(&format!("Bearer {token}")) {
                headers.insert(header::AUTHORIZATION, auth);
            }

            tokio_tungstenite::connect_async(request)
                .await
                .map_err(|err| format!("Ошибка подключения к WFM WS: {err}"))
        }
        .await;

        let (ws_stream, _) = match connect_result {
            Ok(pair) => pair,
            Err(err) => {
                update_snapshot(&inner, &app, false, Some(err)).await;
                tokio::select! {
                    _ = &mut stop_rx => break,
                    _ = tokio::time::sleep(Duration::from_secs(backoff_secs)) => {}
                }
                backoff_secs = (backoff_secs * 2).min(60);
                continue;
            }
        };

        let (mut write, mut read) = ws_stream.split();

        let sign_in_msg = json!({
            "route": "@wfm|cmd/auth/signIn",
            "id": "warframe-eye-auth",
            "payload": { "token": token }
        });
        let set_status_msg = build_set_status_message("warframe-eye-status", &target_status);

        let init_ok = write
            .send(Message::Text(sign_in_msg.to_string().into()))
            .await
            .is_ok()
            && write
                .send(Message::Text(set_status_msg.into()))
                .await
                .is_ok();

        if !init_ok {
            update_snapshot(
                &inner,
                &app,
                false,
                Some("Не удалось отправить статус на WFM.".to_string()),
            )
            .await;
            tokio::select! {
                _ = &mut stop_rx => break,
                _ = tokio::time::sleep(Duration::from_secs(backoff_secs)) => {}
            }
            backoff_secs = (backoff_secs * 2).min(60);
            continue;
        }

        backoff_secs = 2;
        update_snapshot(&inner, &app, true, None).await;

        let mut ping_interval = tokio::time::interval(PING_INTERVAL);
        ping_interval.tick().await;
        let mut refresh_interval = tokio::time::interval(STATUS_REFRESH_INTERVAL);
        refresh_interval.tick().await;

        let mut auth_failed = false;

        loop {
            tokio::select! {
                stop_signal = &mut stop_rx => {
                    if stop_signal.unwrap_or(false) {
                        let offline_msg =
                            build_set_status_message("warframe-eye-status-offline", "invisible");
                        if write.send(Message::Text(offline_msg.into())).await.is_ok() {
                            let _ = tokio::time::timeout(OFFLINE_ACK_TIMEOUT, async {
                                while let Some(Ok(msg)) = read.next().await {
                                    if let Message::Text(text) = msg {
                                        if is_status_set_reply(&text) {
                                            break;
                                        }
                                    }
                                }
                            })
                            .await;
                        }
                    }
                    let _ = write.send(Message::Close(None)).await;
                    return;
                }
                _ = ping_interval.tick() => {
                    if write.send(Message::Ping(Vec::new().into())).await.is_err() {
                        break;
                    }
                }
                _ = refresh_interval.tick() => {
                    let msg = build_set_status_message("warframe-eye-status-keepalive", &target_status);
                    if write.send(Message::Text(msg.into())).await.is_err() {
                        break;
                    }
                }
                incoming = read.next() => {
                    match incoming {
                        Some(Ok(Message::Text(text))) => {
                            if let Ok(packet) = serde_json::from_str::<Value>(&text) {
                                let route = packet
                                    .get("route")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("");
                                if route == "@wfm|cmd/auth/signIn:error"
                                    || route == "@wfm|protect/error"
                                {
                                    auth_failed = true;
                                    update_snapshot(
                                        &inner,
                                        &app,
                                        false,
                                        Some("WFM отклонил авторизацию WebSocket. Проверьте JWT-токен.".to_string()),
                                    )
                                    .await;
                                    break;
                                }
                                if route == "@wfm|cmd/status/set:ok" {
                                    update_snapshot(&inner, &app, true, None).await;
                                }
                            }
                        }
                        Some(Ok(Message::Ping(data))) => {
                            if write.send(Message::Pong(data)).await.is_err() {
                                break;
                            }
                        }
                        Some(Ok(Message::Close(_))) | Some(Err(_)) | None => {
                            break;
                        }
                        _ => {}
                    }
                }
            }
        }

        if auth_failed {
            let mut state = inner.lock().await;
            state.snapshot.active = false;
            state.snapshot.connected = false;
            state.stop_tx = None;
            break;
        }

        update_snapshot(&inner, &app, false, None).await;
        tokio::select! {
            _ = &mut stop_rx => break,
            _ = tokio::time::sleep(Duration::from_secs(backoff_secs)) => {}
        }
        backoff_secs = (backoff_secs * 2).min(60);
    }
}

#[tauri::command]
pub async fn wfm_presence_start(
    app: AppHandle,
    state: State<'_, WfmPresence>,
    token: String,
    status: String,
) -> Result<WfmPresenceSnapshot, String> {
    let trimmed = token.trim().to_string();
    if trimmed.is_empty() {
        return Err("Требуется JWT-токен Warframe Market.".to_string());
    }
    let normalized_status = normalize_status(&status).to_string();

    // Stop any previous connection first (without forcing invisible, since we are switching status).
    let (stop_tx, stop_rx) = oneshot::channel();
    let snap = {
        let mut inner = state.inner.lock().await;
        if let Some(prev) = inner.stop_tx.take() {
            let _ = prev.send(false);
        }
        inner.stop_tx = Some(stop_tx);
        inner.snapshot = WfmPresenceSnapshot {
            active: true,
            connected: false,
            status: normalized_status.clone(),
            error: None,
        };
        inner.snapshot.clone()
    };

    let inner_arc = Arc::clone(&state.inner);
    let version = state.version.clone();
    let app_clone = app.clone();
    tauri::async_runtime::spawn(async move {
        run_presence_loop(
            app_clone,
            inner_arc,
            version,
            trimmed,
            normalized_status,
            stop_rx,
        )
        .await;
    });

    let _ = app.emit_to("main", "wfm-presence-state", &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn wfm_presence_stop(
    app: AppHandle,
    state: State<'_, WfmPresence>,
) -> Result<WfmPresenceSnapshot, String> {
    state.stop(Some(&app)).await;
    let inner = state.inner.lock().await;
    Ok(inner.snapshot.clone())
}

#[tauri::command]
pub async fn wfm_presence_status(
    state: State<'_, WfmPresence>,
) -> Result<WfmPresenceSnapshot, String> {
    let inner = state.inner.lock().await;
    Ok(inner.snapshot.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_status_maps_offline_and_invisible() {
        assert_eq!(normalize_status("online"), "online");
        assert_eq!(normalize_status("invisible"), "invisible");
        assert_eq!(normalize_status("offline"), "invisible");
        assert_eq!(normalize_status("ingame"), "ingame");
        assert_eq!(normalize_status("unknown"), "ingame");
    }

    #[test]
    fn status_set_message_and_reply_match_wfm_protocol() {
        let msg = build_set_status_message("warframe-eye-status-offline", "invisible");
        let parsed: Value = serde_json::from_str(&msg).expect("valid json");
        assert_eq!(parsed["route"], "@wfm|cmd/status/set");
        assert_eq!(parsed["payload"]["status"], "invisible");

        assert!(is_status_set_reply(r#"{"route":"@wfm|cmd/status/set:ok"}"#));
        assert!(is_status_set_reply(r#"{"route":"@wfm|cmd/status/set:error"}"#));
        assert!(!is_status_set_reply(r#"{"route":"@wfm|cmd/auth/signIn:ok"}"#));
    }
}
