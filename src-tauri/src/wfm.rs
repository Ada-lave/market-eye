use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION, CONTENT_TYPE, COOKIE, USER_AGENT};
use reqwest::Method;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::State;
use tokio::sync::{oneshot, Mutex};

const MIN_SPACING: Duration = Duration::from_millis(400);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(12);
const CATALOG_TIMEOUT: Duration = Duration::from_secs(30);
const WORLD_STATE_TIMEOUT: Duration = Duration::from_secs(20);
const WFM_V2_BASE: &str = "https://api.warframe.market/v2";
const WFM_V1_BASE: &str = "https://api.warframe.market/v1";
const RELIC_DROP_URLS: &[&str] = &[
    "https://raw.githubusercontent.com/WFCD/warframe-drop-data/gh-pages/data/relics.json",
    "https://drops.warframestat.us/data/relics.json",
];
const WORLD_STATE_URL: &str = "https://api.warframe.com/cdn/worldState.php";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    Low = 0,
    Normal = 1,
    High = 2,
}

struct Waiter {
    priority: Priority,
    seq: u64,
    wait_on_cooldown: bool,
    tx: oneshot::Sender<Result<(), WfmError>>,
}

impl PartialEq for Waiter {
    fn eq(&self, other: &Self) -> bool {
        self.priority == other.priority && self.seq == other.seq
    }
}

impl Eq for Waiter {}

impl PartialOrd for Waiter {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Waiter {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        // Max-heap: higher Priority first; ties broken by smaller seq (FIFO).
        self.priority
            .cmp(&other.priority)
            .then_with(|| Reverse(self.seq).cmp(&Reverse(other.seq)))
    }
}

struct RateState {
    next_slot: Instant,
    cooldown_until: Instant,
    next_seq: u64,
    dispatcher_running: bool,
    queue: BinaryHeap<Waiter>,
}

struct RateLimiter {
    min_spacing: Duration,
    state: Mutex<RateState>,
}

impl RateLimiter {
    fn new(min_spacing: Duration) -> Arc<Self> {
        let now = Instant::now();
        Arc::new(Self {
            min_spacing,
            state: Mutex::new(RateState {
                next_slot: now,
                cooldown_until: now,
                next_seq: 0,
                dispatcher_running: false,
                queue: BinaryHeap::new(),
            }),
        })
    }

    async fn cooldown_remaining_secs(&self) -> u64 {
        let rate = self.state.lock().await;
        let now = Instant::now();
        if rate.cooldown_until > now {
            let rem = rate.cooldown_until - now;
            rem.as_secs()
                .saturating_add(u64::from(rem.subsec_nanos() > 0))
                .max(1)
        } else {
            0
        }
    }

    async fn acquire(self: &Arc<Self>, priority: Priority) -> Result<(), WfmError> {
        self.acquire_inner(priority, false).await
    }

    async fn acquire_patient(self: &Arc<Self>, priority: Priority) -> Result<(), WfmError> {
        self.acquire_inner(priority, true).await
    }

    async fn acquire_inner(
        self: &Arc<Self>,
        priority: Priority,
        wait_on_cooldown: bool,
    ) -> Result<(), WfmError> {
        let rx = {
            let mut rate = self.state.lock().await;
            let now = Instant::now();
            if rate.cooldown_until > now && !wait_on_cooldown {
                let remaining = (rate.cooldown_until - now).as_secs().max(1);
                return Err(WfmError::RateLimited {
                    retry_after: remaining,
                });
            }
            let effective_slot = rate.next_slot.max(rate.cooldown_until);
            if rate.queue.is_empty() && effective_slot <= now {
                rate.next_slot = now + self.min_spacing;
                return Ok(());
            }

            let (tx, rx) = oneshot::channel();
            let seq = rate.next_seq;
            rate.next_seq = rate.next_seq.wrapping_add(1);
            rate.queue.push(Waiter {
                priority,
                seq,
                wait_on_cooldown,
                tx,
            });

            if !rate.dispatcher_running {
                rate.dispatcher_running = true;
                let limiter = Arc::clone(self);
                tokio::spawn(async move {
                    limiter.run_dispatcher().await;
                });
            }
            rx
        };

        rx.await.map_err(|_| WfmError::Network {
            message: "rate limiter waiter cancelled".to_string(),
        })?
    }

    async fn run_dispatcher(self: Arc<Self>) {
        loop {
            let sleep_until = {
                let mut rate = self.state.lock().await;
                let now = Instant::now();

                if rate.cooldown_until > now {
                    let remaining = (rate.cooldown_until - now).as_secs().max(1);
                    let mut kept = BinaryHeap::with_capacity(rate.queue.len());
                    while let Some(waiter) = rate.queue.pop() {
                        if waiter.tx.is_closed() {
                            continue;
                        }
                        if waiter.wait_on_cooldown {
                            kept.push(waiter);
                        } else {
                            let _ = waiter.tx.send(Err(WfmError::RateLimited {
                                retry_after: remaining,
                            }));
                        }
                    }
                    rate.queue = kept;
                    if rate.queue.is_empty() {
                        rate.dispatcher_running = false;
                        return;
                    }
                }

                // Discard waiters whose callers were already dropped.
                while let Some(top) = rate.queue.peek() {
                    if top.tx.is_closed() {
                        rate.queue.pop();
                    } else {
                        break;
                    }
                }

                if rate.queue.is_empty() {
                    rate.dispatcher_running = false;
                    return;
                }

                let effective_slot = rate.next_slot.max(rate.cooldown_until);
                if effective_slot <= now {
                    if let Some(waiter) = rate.queue.pop() {
                        rate.next_slot = now + self.min_spacing;
                        let _ = waiter.tx.send(Ok(()));
                    }
                    continue;
                }

                effective_slot
            };

            let now = Instant::now();
            if sleep_until > now {
                // Wake periodically so newly applied cooldowns or cancelled waiters are observed promptly.
                let chunk = (sleep_until - now).min(Duration::from_millis(250));
                tokio::time::sleep(chunk).await;
            }
        }
    }

    async fn apply_cooldown(&self, seconds: u64) {
        let now = Instant::now();
        let until = now + Duration::from_secs(seconds.max(1));
        let mut rate = self.state.lock().await;
        if until > rate.cooldown_until {
            rate.cooldown_until = until;
        }
        if until > rate.next_slot {
            rate.next_slot = until;
        }
        let remaining = (rate.cooldown_until - now).as_secs().max(1);
        let mut kept = BinaryHeap::with_capacity(rate.queue.len());
        while let Some(waiter) = rate.queue.pop() {
            if waiter.tx.is_closed() {
                continue;
            }
            if waiter.wait_on_cooldown {
                kept.push(waiter);
            } else {
                let _ = waiter.tx.send(Err(WfmError::RateLimited {
                    retry_after: remaining,
                }));
            }
        }
        rate.queue = kept;
    }
}

pub struct Wfm {
    client: reqwest::Client,
    external_client: reqwest::Client,
    rate: Arc<RateLimiter>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum WfmError {
    RateLimited { retry_after: u64 },
    Unauthorized,
    Invalid,
    Network { message: String },
    Status { status: u16 },
    ApiError { status: u16, message: String },
}

impl Wfm {
    pub fn new(version: &str) -> Self {
        let mut headers = HeaderMap::new();
        let ua =
            format!("WarframeEye-Desktop/{version} (+https://github.com/Ada-lave/warframe-eye)");
        if let Ok(value) = HeaderValue::from_str(&ua) {
            headers.insert(USER_AGENT, value);
        }
        headers.insert("Platform", HeaderValue::from_static("pc"));
        headers.insert("Crossplay", HeaderValue::from_static("true"));
        headers.insert("Language", HeaderValue::from_static("ru"));

        let client = reqwest::Client::builder()
            .default_headers(headers)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .expect("failed to initialize Warframe Market HTTP client");

        let mut ext_headers = HeaderMap::new();
        if let Ok(value) = HeaderValue::from_str(&ua) {
            ext_headers.insert(USER_AGENT, value);
        }
        let external_client = reqwest::Client::builder()
            .default_headers(ext_headers)
            .timeout(CATALOG_TIMEOUT)
            .build()
            .expect("failed to initialize external HTTP client");

        Self {
            client,
            external_client,
            rate: RateLimiter::new(MIN_SPACING),
        }
    }

    async fn acquire_slot(&self, priority: Priority) -> Result<(), WfmError> {
        self.rate.acquire(priority).await
    }

    async fn acquire_patient_slot(&self, priority: Priority) -> Result<(), WfmError> {
        self.rate.acquire_patient(priority).await
    }

    pub async fn cooldown_remaining_secs(&self) -> u64 {
        self.rate.cooldown_remaining_secs().await
    }

    async fn apply_cooldown(&self, seconds: u64) {
        self.rate.apply_cooldown(seconds).await;
    }

    async fn get_wfm_json(
        &self,
        url: &str,
        envelope: &str,
        priority: Priority,
        timeout: Duration,
    ) -> Result<Value, WfmError> {
        for attempt in 0..2 {
            self.acquire_patient_slot(priority).await?;

            let response = self
                .client
                .get(url)
                .timeout(timeout)
                .send()
                .await
                .map_err(|err| WfmError::Network {
                    message: err.to_string(),
                })?;

            let status = response.status();
            if status.as_u16() == 429 {
                let retry_after = response
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or(60)
                    .clamp(1, 300);
                self.apply_cooldown(retry_after).await;
                if attempt == 0 {
                    continue;
                }
                return Err(WfmError::RateLimited { retry_after });
            }

            if !status.is_success() {
                return Err(WfmError::Status {
                    status: status.as_u16(),
                });
            }

            let body: Value = response.json().await.map_err(|err| WfmError::Network {
                message: err.to_string(),
            })?;

            if body.get("error").is_some_and(|v| !v.is_null()) {
                return Err(WfmError::Invalid);
            }

            return body.get(envelope).cloned().ok_or(WfmError::Invalid);
        }
        Err(WfmError::RateLimited { retry_after: 60 })
    }

    pub async fn fetch_orders(&self, slug: &str, priority: Priority) -> Result<Value, WfmError> {
        if !is_valid_slug(slug) {
            return Err(WfmError::Invalid);
        }
        let url = format!("{WFM_V2_BASE}/orders/item/{slug}");
        self.get_wfm_json(&url, "data", priority, REQUEST_TIMEOUT)
            .await
    }

    pub async fn fetch_statistics(
        &self,
        slug: &str,
        priority: Priority,
    ) -> Result<Value, WfmError> {
        if !is_valid_slug(slug) {
            return Err(WfmError::Invalid);
        }
        let url = format!("{WFM_V1_BASE}/items/{slug}/statistics");
        self.get_wfm_json(&url, "payload", priority, REQUEST_TIMEOUT)
            .await
    }

    pub async fn fetch_catalog(&self) -> Result<Value, WfmError> {
        let url = format!("{WFM_V2_BASE}/items");
        self.get_wfm_json(&url, "data", Priority::Normal, CATALOG_TIMEOUT)
            .await
    }

    pub async fn fetch_set_items(&self, slug: &str, priority: Priority) -> Result<Value, WfmError> {
        if !is_valid_slug(slug) {
            return Err(WfmError::Invalid);
        }
        let url = format!("{WFM_V2_BASE}/item/{slug}/set");
        self.get_wfm_json(&url, "data", priority, REQUEST_TIMEOUT)
            .await
    }

    /// Fetches official Warframe relic drop tables directly (bypasses WFM rate limiter).
    pub async fn fetch_relic_drop_tables(&self) -> Result<Value, WfmError> {
        let mut last_err = WfmError::Network {
            message: "No relic drop table URLs configured".to_string(),
        };
        for url in RELIC_DROP_URLS {
            match self
                .external_client
                .get(*url)
                .timeout(CATALOG_TIMEOUT)
                .send()
                .await
            {
                Ok(response) => {
                    let status = response.status();
                    if !status.is_success() {
                        last_err = WfmError::Status {
                            status: status.as_u16(),
                        };
                        continue;
                    }
                    match response.json::<Value>().await {
                        Ok(value) => return Ok(value),
                        Err(err) => {
                            last_err = WfmError::Network {
                                message: err.to_string(),
                            };
                        }
                    }
                }
                Err(err) => {
                    last_err = WfmError::Network {
                        message: err.to_string(),
                    };
                }
            }
        }
        Err(last_err)
    }

    /// Fetches Warframe WorldState JSON directly (bypasses WFM rate limiter).
    pub async fn fetch_world_state(&self) -> Result<Value, WfmError> {
        let response = self
            .external_client
            .get(WORLD_STATE_URL)
            .timeout(WORLD_STATE_TIMEOUT)
            .send()
            .await
            .map_err(|err| WfmError::Network {
                message: err.to_string(),
            })?;
        let status = response.status();
        if !status.is_success() {
            return Err(WfmError::Status {
                status: status.as_u16(),
            });
        }
        response
            .json::<Value>()
            .await
            .map_err(|err| WfmError::Network {
                message: err.to_string(),
            })
    }

    async fn send_authed_once(
        &self,
        method: Method,
        url: &str,
        token: &str,
        use_bearer: bool,
        json_body: Option<&Value>,
        expect_data: bool,
    ) -> Result<Value, WfmError> {
        self.acquire_slot(Priority::High).await?;

        let mut req = self.client.request(method, url);
        if use_bearer {
            let header =
                HeaderValue::from_str(&format!("Bearer {token}")).map_err(|_| WfmError::Invalid)?;
            req = req.header(AUTHORIZATION, header);
        } else {
            let header =
                HeaderValue::from_str(&format!("JWT={token}")).map_err(|_| WfmError::Invalid)?;
            req = req.header(COOKIE, header);
        }

        if let Some(body) = json_body {
            let encoded = serde_json::to_vec(body).map_err(|_| WfmError::Invalid)?;
            req = req
                .header(CONTENT_TYPE, HeaderValue::from_static("application/json"))
                .body(encoded);
        }

        let response = req.send().await.map_err(|err| WfmError::Network {
            message: err.to_string(),
        })?;

        let status = response.status();
        let status_code = status.as_u16();
        if status_code == 429 {
            let retry_after = response
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(60)
                .clamp(1, 300);
            self.apply_cooldown(retry_after).await;
            return Err(WfmError::RateLimited { retry_after });
        }

        if status_code == 401 || status_code == 403 {
            return Err(WfmError::Unauthorized);
        }

        let raw_text = response.text().await.map_err(|err| WfmError::Network {
            message: err.to_string(),
        })?;

        if !status.is_success() {
            let message = serde_json::from_str::<Value>(&raw_text)
                .ok()
                .and_then(|val| extract_error_message(&val))
                .unwrap_or_else(|| {
                    let trimmed = raw_text.trim();
                    if trimmed.is_empty() {
                        format!("HTTP {status_code}")
                    } else {
                        trimmed.chars().take(200).collect()
                    }
                });
            return Err(WfmError::ApiError {
                status: status_code,
                message,
            });
        }

        if status_code == 204 || raw_text.trim().is_empty() {
            return Ok(Value::Null);
        }

        let body: Value = serde_json::from_str(&raw_text).map_err(|err| WfmError::Network {
            message: err.to_string(),
        })?;

        if body.get("error").is_some_and(|v| !v.is_null()) {
            let message = extract_error_message(&body)
                .unwrap_or_else(|| format!("Ошибка Warframe Market (HTTP {status_code})"));
            return Err(WfmError::ApiError {
                status: status_code,
                message,
            });
        }

        if expect_data {
            body.get("data").cloned().ok_or(WfmError::Invalid)
        } else {
            Ok(body.get("data").cloned().unwrap_or(Value::Null))
        }
    }

    async fn authed_request(
        &self,
        method: Method,
        url: &str,
        raw_token: &str,
        json_body: Option<&Value>,
        expect_data: bool,
    ) -> Result<Value, WfmError> {
        let token = normalize_jwt(raw_token)?;
        match self
            .send_authed_once(method.clone(), url, &token, false, json_body, expect_data)
            .await
        {
            Err(WfmError::Unauthorized) => {
                self.send_authed_once(method, url, &token, true, json_body, expect_data)
                    .await
            }
            other => other,
        }
    }
}

fn extract_error_message(body: &Value) -> Option<String> {
    let err = body.get("error")?;
    if err.is_null() {
        return None;
    }
    if let Some(text) = err.as_str() {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.chars().take(240).collect());
        }
    }
    let serialized = err.to_string();
    if serialized.is_empty() || serialized == "null" {
        None
    } else {
        Some(serialized.chars().take(240).collect())
    }
}

fn normalize_jwt(raw: &str) -> Result<String, WfmError> {
    let mut s = raw.trim().trim_matches('"').trim_matches('\'').trim();
    for prefix in [
        "Cookie:",
        "cookie:",
        "Authorization:",
        "authorization:",
        "JWT=",
        "jwt=",
        "JWT ",
        "jwt ",
        "Bearer ",
        "bearer ",
    ] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.trim().trim_matches('"').trim_matches('\'').trim();
        }
    }
    if s.is_empty() || s.len() > 4096 || s.bytes().any(|b| b < 0x20 || b == 0x7f || b == b';') {
        return Err(WfmError::Invalid);
    }
    Ok(s.to_string())
}

pub(crate) fn is_valid_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 120
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

fn is_valid_order_id(order_id: &str) -> bool {
    !order_id.is_empty()
        && order_id.len() <= 64
        && order_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

#[tauri::command]
pub async fn wfm_fetch(
    state: State<'_, Wfm>,
    kind: String,
    slug: String,
) -> Result<Value, WfmError> {
    match kind.as_str() {
        "orders" => state.fetch_orders(&slug, Priority::High).await,
        "statistics" => state.fetch_statistics(&slug, Priority::High).await,
        _ => Err(WfmError::Invalid),
    }
}

#[tauri::command]
pub async fn wfm_get_me(state: State<'_, Wfm>, token: String) -> Result<Value, WfmError> {
    let url = format!("{WFM_V2_BASE}/me");
    state
        .authed_request(Method::GET, &url, &token, None, true)
        .await
}

#[tauri::command]
pub async fn wfm_my_orders(state: State<'_, Wfm>, token: String) -> Result<Value, WfmError> {
    let url = format!("{WFM_V2_BASE}/orders/my");
    state
        .authed_request(Method::GET, &url, &token, None, true)
        .await
}

#[tauri::command]
pub async fn wfm_create_order(
    state: State<'_, Wfm>,
    token: String,
    payload: Value,
) -> Result<Value, WfmError> {
    if !payload.is_object() {
        return Err(WfmError::Invalid);
    }
    let url = format!("{WFM_V2_BASE}/order");
    state
        .authed_request(Method::POST, &url, &token, Some(&payload), true)
        .await
}

#[tauri::command]
pub async fn wfm_update_order(
    state: State<'_, Wfm>,
    token: String,
    order_id: String,
    payload: Value,
) -> Result<Value, WfmError> {
    if !is_valid_order_id(&order_id) || !payload.is_object() {
        return Err(WfmError::Invalid);
    }
    let url = format!("{WFM_V2_BASE}/order/{order_id}");
    state
        .authed_request(Method::PATCH, &url, &token, Some(&payload), true)
        .await
}

#[tauri::command]
pub async fn wfm_delete_order(
    state: State<'_, Wfm>,
    token: String,
    order_id: String,
) -> Result<Value, WfmError> {
    if !is_valid_order_id(&order_id) {
        return Err(WfmError::Invalid);
    }
    let url = format!("{WFM_V2_BASE}/order/{order_id}");
    state
        .authed_request(Method::DELETE, &url, &token, None, false)
        .await
}

#[tauri::command]
pub async fn wfm_close_order(
    state: State<'_, Wfm>,
    token: String,
    order_id: String,
    quantity: u32,
    remaining_after: u32,
) -> Result<Value, WfmError> {
    if !is_valid_order_id(&order_id) {
        return Err(WfmError::Invalid);
    }
    let close_url = format!("{WFM_V2_BASE}/order/{order_id}/close");
    let body = json!({ "quantity": quantity.max(1) });
    match state
        .authed_request(Method::POST, &close_url, &token, Some(&body), false)
        .await
    {
        Ok(val) => Ok(val),
        Err(WfmError::ApiError {
            status: 404 | 405, ..
        }) => {
            let order_url = format!("{WFM_V2_BASE}/order/{order_id}");
            if remaining_after > 0 {
                let patch = json!({ "quantity": remaining_after });
                state
                    .authed_request(Method::PATCH, &order_url, &token, Some(&patch), true)
                    .await
            } else {
                state
                    .authed_request(Method::DELETE, &order_url, &token, None, false)
                    .await
            }
        }
        Err(err) => Err(err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_and_invalid_slugs() {
        assert!(is_valid_slug("ash_prime_set"));
        assert!(is_valid_slug("lith-a1-relic"));
        assert!(is_valid_slug("mod_123"));
        assert!(!is_valid_slug(""));
        assert!(!is_valid_slug("Ash_Prime"));
        assert!(!is_valid_slug("ash prime"));
        assert!(!is_valid_slug("../orders"));
        assert!(!is_valid_slug(&"a".repeat(121)));
    }

    #[test]
    fn normalize_jwt_strips_prefixes_and_rejects_bad_tokens() {
        assert_eq!(normalize_jwt("JWT=abc.def.ghi").unwrap(), "abc.def.ghi");
        assert_eq!(
            normalize_jwt("Authorization: Bearer \"tok.en\"").unwrap(),
            "tok.en"
        );
        assert_eq!(normalize_jwt("Cookie: jwt=xyz").unwrap(), "xyz");
        assert_eq!(normalize_jwt("   "), Err(WfmError::Invalid));
        assert_eq!(normalize_jwt("bad;token"), Err(WfmError::Invalid));
        assert_eq!(normalize_jwt("bad\ntoken"), Err(WfmError::Invalid));
    }

    #[tokio::test]
    async fn priority_limiter_dispatches_high_before_normal_and_low_with_fifo() {
        let limiter = RateLimiter::new(Duration::from_millis(60));
        // Consume the immediate slot so subsequent callers queue up together.
        limiter.acquire(Priority::High).await.unwrap();

        let order = Arc::new(Mutex::new(Vec::<&'static str>::new()));
        let mut handles = Vec::new();

        for (label, prio) in [
            ("low-1", Priority::Low),
            ("normal-1", Priority::Normal),
            ("high-1", Priority::High),
            ("low-2", Priority::Low),
            ("high-2", Priority::High),
        ] {
            let lim = Arc::clone(&limiter);
            let ord = Arc::clone(&order);
            handles.push(tokio::spawn(async move {
                lim.acquire(prio).await.unwrap();
                ord.lock().await.push(label);
            }));
            // Small stagger so enqueue order matches array order deterministically.
            tokio::time::sleep(Duration::from_millis(5)).await;
        }

        for h in handles {
            h.await.unwrap();
        }

        let got = order.lock().await.clone();
        assert_eq!(got, vec!["high-1", "high-2", "normal-1", "low-1", "low-2"]);
    }

    #[tokio::test]
    async fn priority_limiter_cooldown_fails_queued_and_new_waiters() {
        let limiter = RateLimiter::new(Duration::from_millis(200));
        limiter.acquire(Priority::High).await.unwrap();

        let lim = Arc::clone(&limiter);
        let waiter = tokio::spawn(async move { lim.acquire(Priority::Low).await });
        tokio::time::sleep(Duration::from_millis(10)).await;

        limiter.apply_cooldown(5).await;

        assert!(matches!(
            waiter.await.unwrap(),
            Err(WfmError::RateLimited { .. })
        ));
        assert!(matches!(
            limiter.acquire(Priority::High).await,
            Err(WfmError::RateLimited { .. })
        ));
    }

    #[tokio::test]
    async fn patient_waiters_survive_cooldown_and_resume() {
        let limiter = RateLimiter::new(Duration::from_millis(50));
        limiter.acquire(Priority::High).await.unwrap();

        let lim = Arc::clone(&limiter);
        let patient = tokio::spawn(async move { lim.acquire_patient(Priority::Low).await });
        tokio::time::sleep(Duration::from_millis(10)).await;

        limiter.apply_cooldown(1).await;
        assert!(limiter.cooldown_remaining_secs().await >= 1);

        // Non-patient call fails immediately during cooldown, while patient waiter succeeds after 1s.
        assert!(matches!(
            limiter.acquire(Priority::High).await,
            Err(WfmError::RateLimited { .. })
        ));
        assert!(patient.await.unwrap().is_ok());
    }
}
