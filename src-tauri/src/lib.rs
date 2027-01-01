mod catalog;
mod daily;
mod db;
mod inventory;
mod market;
mod matcher;
mod ocr;
mod queue;
mod relics;
mod watchlist;
mod wfm;
mod wfm_presence;

use keyring_core::{Entry, Error as KeyringError};
use ocr::{OcrCapabilities, OcrScanResult};
use serde::{Deserialize, Serialize};
use std::str::FromStr;
use std::sync::Mutex;
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, PhysicalPosition, WindowEvent,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

const KEYRING_SERVICE: &str = "warframe-eye-desktop";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotkeyConfig {
    pub toggle_window: String,
    pub scan_relics: String,
    pub scan_inventory: String,
    pub scan_user_relics: String,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            toggle_window: "Control+Shift+M".to_string(),
            scan_relics: "F9".to_string(),
            scan_inventory: "F10".to_string(),
            scan_user_relics: "F11".to_string(),
        }
    }
}

#[derive(Debug, Default)]
struct ActiveShortcuts {
    toggle_window: Option<Shortcut>,
    scan_relics: Option<Shortcut>,
    scan_inventory: Option<Shortcut>,
    scan_user_relics: Option<Shortcut>,
}

struct HotkeyRegistry(Mutex<ActiveShortcuts>);

#[derive(Debug, Clone, Serialize)]
pub struct HotkeyUpdateResult {
    pub warnings: Vec<String>,
}

fn parse_optional_shortcut(label: &str, raw: &str) -> Result<Option<Shortcut>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    Shortcut::from_str(trimmed)
        .map(Some)
        .map_err(|_| format!("Некорректная комбинация клавиш для «{label}»: {trimmed}"))
}

fn apply_hotkeys(app: &AppHandle, config: &HotkeyConfig) -> Result<Vec<String>, String> {
    let toggle = parse_optional_shortcut("Показать / скрыть окно", &config.toggle_window)?;
    let scan_relics = parse_optional_shortcut("Скан наград реликвий", &config.scan_relics)?;
    let scan_inv = parse_optional_shortcut("Скан киоска дукатов", &config.scan_inventory)?;
    let scan_user_relics =
        parse_optional_shortcut("Скан консоли реликвий", &config.scan_user_relics)?;

    let slots = [
        ("Показать / скрыть окно", toggle),
        ("Скан наград реликвий", scan_relics),
        ("Скан киоска дукатов", scan_inv),
        ("Скан консоли реликвий", scan_user_relics),
    ];

    for i in 0..slots.len() {
        if let Some(a) = slots[i].1 {
            for j in (i + 1)..slots.len() {
                if slots[j].1 == Some(a) {
                    return Err(format!(
                        "Дублирующаяся клавиша для «{}» и «{}».",
                        slots[i].0, slots[j].0
                    ));
                }
            }
        }
    }

    let _ = app.global_shortcut().unregister_all();
    let mut warnings = Vec::new();
    let mut active = ActiveShortcuts::default();

    for (idx, (label, maybe_sc)) in slots.into_iter().enumerate() {
        if let Some(sc) = maybe_sc {
            match app.global_shortcut().register(sc) {
                Ok(()) => match idx {
                    0 => active.toggle_window = Some(sc),
                    1 => active.scan_relics = Some(sc),
                    2 => active.scan_inventory = Some(sc),
                    3 => active.scan_user_relics = Some(sc),
                    _ => {}
                },
                Err(err) => {
                    warnings.push(format!("«{label}»: клавиша занята системой ({err})"));
                }
            }
        }
    }

    if let Ok(mut guard) = app.state::<HotkeyRegistry>().0.lock() {
        *guard = active;
    }

    Ok(warnings)
}

fn normalize_account(account: &str) -> String {
    let trimmed = account.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        "default".to_string()
    } else {
        trimmed.to_string()
    }
}

#[tauri::command]
fn keyring_get_token(account: String) -> Result<Option<String>, String> {
    let entry = Entry::new(KEYRING_SERVICE, &normalize_account(&account))
        .map_err(|err| format!("Keyring init failed: {err}"))?;
    match entry.get_password() {
        Ok(token) => Ok(Some(token)),
        Err(KeyringError::NoEntry) => Ok(None),
        Err(err) => Err(format!("Keyring read failed: {err}")),
    }
}

#[tauri::command]
fn keyring_set_token(account: String, token: String) -> Result<(), String> {
    let entry = Entry::new(KEYRING_SERVICE, &normalize_account(&account))
        .map_err(|err| format!("Keyring init failed: {err}"))?;
    entry
        .set_password(&token)
        .map_err(|err| format!("Keyring write failed: {err}"))
}

#[tauri::command]
fn keyring_delete_token(account: String) -> Result<(), String> {
    let entry = Entry::new(KEYRING_SERVICE, &normalize_account(&account))
        .map_err(|err| format!("Keyring init failed: {err}"))?;
    match entry.delete_credential() {
        Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
        Err(err) => Err(format!("Keyring delete failed: {err}")),
    }
}

#[tauri::command]
fn relic_ocr_capabilities() -> OcrCapabilities {
    ocr::capabilities()
}

#[tauri::command]
async fn relic_scan_screen(
    language: String,
    engine: Option<String>,
    debug_dump: Option<bool>,
    calibration: ocr::Calibration,
) -> Result<OcrScanResult, String> {
    let eng = engine.unwrap_or_else(|| "windows".to_string());
    let dump = debug_dump.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        ocr::scan_screen(calibration, &language, &eng, dump)
    })
    .await
    .map_err(|err| format!("OCR task failed: {err}"))
}

#[tauri::command]
async fn inventory_scan_screen(
    language: String,
    engine: Option<String>,
    debug_dump: Option<bool>,
    calibration: ocr::Calibration,
) -> Result<OcrScanResult, String> {
    let eng = engine.unwrap_or_else(|| "windows".to_string());
    let dump = debug_dump.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        ocr::scan_inventory_screen(calibration, &language, &eng, dump)
    })
    .await
    .map_err(|err| format!("Inventory OCR task failed: {err}"))
}

#[tauri::command]
async fn relic_console_scan_screen(
    language: String,
    engine: Option<String>,
    debug_dump: Option<bool>,
    calibration: ocr::Calibration,
) -> Result<OcrScanResult, String> {
    let eng = engine.unwrap_or_else(|| "windows".to_string());
    let dump = debug_dump.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        ocr::scan_relic_console_screen(calibration, &language, &eng, dump)
    })
    .await
    .map_err(|err| format!("Relic console OCR task failed: {err}"))
}

#[tauri::command]
fn hotkeys_update(app: AppHandle, config: HotkeyConfig) -> Result<HotkeyUpdateResult, String> {
    let warnings = apply_hotkeys(&app, &config)?;
    Ok(HotkeyUpdateResult { warnings })
}

#[tauri::command]
async fn ocr_download_ppocr(app: AppHandle) -> Result<OcrCapabilities, String> {
    ocr::download_ppocr_models(|progress| {
        let _ = app.emit_to("main", "ocr-model-progress", &progress);
    })
    .await
}

#[tauri::command]
async fn ocr_delete_ppocr() -> Result<OcrCapabilities, String> {
    tauri::async_runtime::spawn_blocking(ocr::delete_ppocr_models)
        .await
        .map_err(|err| format!("Delete OCR models task failed: {err}"))?
}

#[tauri::command]
fn overlay_show(app: AppHandle, payload: serde_json::Value) -> Result<(), String> {
    let Some(window) = app.get_webview_window("overlay") else {
        return Err("Окно оверлея не найдено.".to_string());
    };

    if let Some(mode) = payload.get("preview").and_then(|v| v.as_str()) {
        #[cfg(not(windows))]
        return Err(format!("Предпросмотр {mode} доступен на Windows."));
        #[cfg(windows)]
        {
            let cal = serde_json::from_value(payload["calibration"].clone())
                .map_err(|e| e.to_string())?;
            let (x, y, w, h) = ocr::preview(cal, mode)?;
            window
                .set_position(PhysicalPosition::new(x, y))
                .map_err(|e| e.to_string())?;
            window
                .set_size(tauri::PhysicalSize::new(w, h))
                .map_err(|e| e.to_string())?;
            window
                .set_ignore_cursor_events(true)
                .map_err(|e| e.to_string())?;
            app.emit_to("overlay", "overlay-payload", payload)
                .map_err(|e| e.to_string())?;
            return window.show().map_err(|e| e.to_string());
        }
    }
    window
        .set_size(tauri::LogicalSize::new(980.0, 210.0))
        .map_err(|e| e.to_string())?;
    let position_mode = payload
        .get("position")
        .and_then(|v| v.as_str())
        .unwrap_or("top");

    if let Ok(Some(monitor)) = window.primary_monitor() {
        let mon_pos = monitor.position();
        let mon_size = monitor.size();
        let win_size = window.outer_size().unwrap_or(tauri::PhysicalSize {
            width: 980,
            height: 210,
        });
        let x = mon_pos.x + ((mon_size.width as i32 - win_size.width as i32) / 2).max(0);
        let y = if position_mode == "bottom" {
            mon_pos.y + (mon_size.height as i32 - win_size.height as i32 - 48).max(0)
        } else {
            mon_pos.y + 36
        };
        let _ = window.set_position(PhysicalPosition::new(x, y));
    }

    let _ = window.set_ignore_cursor_events(true);
    let _ = window.set_always_on_top(true);
    let _ = window.show();
    let _ = app.emit_to("overlay", "overlay-payload", payload);
    Ok(())
}

#[tauri::command]
fn overlay_hide(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("overlay") {
        let _ = window.hide();
    }
    let _ = app.emit("overlay-hidden", ());
    Ok(())
}

#[tauri::command]
fn toast_push(app: AppHandle, payload: serde_json::Value) -> Result<(), String> {
    let Some(window) = app.get_webview_window("toast") else {
        return Err("Окно игровых уведомлений не найдено.".to_string());
    };

    let corner = payload
        .get("corner")
        .and_then(|v| v.as_str())
        .unwrap_or("top-right");

    if let Ok(Some(monitor)) = window.primary_monitor() {
        let mon_pos = monitor.position();
        let mon_size = monitor.size();
        let win_size = window.outer_size().unwrap_or(tauri::PhysicalSize {
            width: 380,
            height: 340,
        });
        let x = mon_pos.x + (mon_size.width as i32 - win_size.width as i32 - 12).max(0);
        let y = if corner == "bottom-right" {
            mon_pos.y + (mon_size.height as i32 - win_size.height as i32 - 48).max(0)
        } else {
            mon_pos.y + 18
        };
        let _ = window.set_position(PhysicalPosition::new(x, y));
    }

    let _ = window.set_ignore_cursor_events(true);
    let _ = window.set_always_on_top(true);
    let _ = window.show();
    let _ = app.emit_to("toast", "toast-push", payload);
    Ok(())
}

#[tauri::command]
fn toast_hide(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("toast") {
        let _ = window.hide();
    }
    Ok(())
}

fn toggle_main_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let visible = window.is_visible().unwrap_or(false);
    if visible {
        let _ = window.hide();
    } else {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let toggle_item = MenuItem::with_id(app, "toggle", "Показать / Скрыть", true, None::<&str>)?;
    let scan_item = MenuItem::with_id(
        app,
        "scan",
        "Сканировать награды реликвий",
        true,
        None::<&str>,
    )?;
    let inv_scan_item = MenuItem::with_id(
        app,
        "scan_inventory",
        "Сканировать инвентарь (киоск)",
        true,
        None::<&str>,
    )?;
    let user_relics_item = MenuItem::with_id(
        app,
        "scan_user_relics",
        "Сканировать мои реликвии",
        true,
        None::<&str>,
    )?;
    let hide_overlay_item =
        MenuItem::with_id(app, "hide_overlay", "Скрыть оверлей", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &toggle_item,
            &scan_item,
            &inv_scan_item,
            &user_relics_item,
            &hide_overlay_item,
            &quit_item,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id("warframe-eye-tray")
        .menu(&menu)
        .tooltip("Warframe Eye")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "toggle" => toggle_main_window(app),
            "scan" => {
                let _ = app.emit_to("main", "relic-scan-trigger", ());
            }
            "scan_inventory" => {
                let _ = app.emit_to("main", "inventory-scan-trigger", ());
            }
            "scan_user_relics" => {
                let _ = app.emit_to("main", "user-relics-scan-trigger", ());
            }
            "hide_overlay" => {
                let _ = overlay_hide(app.clone());
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}

fn init_keyring_store() {
    #[cfg(windows)]
    {
        if let Ok(store) = windows_native_keyring_store::Store::new() {
            keyring_core::set_default_store(store);
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(store) = dbus_secret_service_keyring_store::Store::new() {
            keyring_core::set_default_store(store);
        }
    }
}

fn install_tls_provider() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    install_tls_provider();
    init_keyring_store();
    tauri::Builder::default()
        .manage(HotkeyRegistry(Mutex::new(ActiveShortcuts::default())))
        .manage(wfm::Wfm::new(env!("CARGO_PKG_VERSION")))
        .manage(queue::WfmQueue::new())
        .manage(wfm_presence::WfmPresence::new(env!("CARGO_PKG_VERSION")))
        .manage(watchlist::WatchPollerState::default())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    let matched = app
                        .state::<HotkeyRegistry>()
                        .0
                        .lock()
                        .ok()
                        .map(|guard| {
                            if guard.toggle_window == Some(*shortcut) {
                                0
                            } else if guard.scan_relics == Some(*shortcut) {
                                1
                            } else if guard.scan_inventory == Some(*shortcut) {
                                2
                            } else if guard.scan_user_relics == Some(*shortcut) {
                                3
                            } else {
                                255
                            }
                        })
                        .unwrap_or(255);
                    match matched {
                        0 => toggle_main_window(app),
                        1 => {
                            let _ = app.emit_to("main", "relic-scan-trigger", ());
                        }
                        2 => {
                            let _ = app.emit_to("main", "inventory-scan-trigger", ());
                        }
                        3 => {
                            let _ = app.emit_to("main", "user-relics-scan-trigger", ());
                        }
                        _ => {}
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            keyring_get_token,
            keyring_set_token,
            keyring_delete_token,
            relic_ocr_capabilities,
            relic_scan_screen,
            inventory_scan_screen,
            relic_console_scan_screen,
            hotkeys_update,
            ocr_download_ppocr,
            ocr_delete_ppocr,
            overlay_show,
            overlay_hide,
            toast_push,
            toast_hide,
            wfm::wfm_fetch,
            wfm::wfm_get_me,
            wfm::wfm_my_orders,
            wfm::wfm_create_order,
            wfm::wfm_update_order,
            wfm::wfm_delete_order,
            wfm::wfm_close_order,
            wfm_presence::wfm_presence_start,
            wfm_presence::wfm_presence_stop,
            wfm_presence::wfm_presence_status,
            queue::wfm_queue_status,
            queue::wfm_queue_enqueue,
            queue::wfm_queue_set_active_scope,
            queue::wfm_queue_set_paused,
            queue::wfm_queue_clear,
            catalog::catalog_sync,
            catalog::catalog_search,
            catalog::catalog_lookup,
            relics::relics_evaluate,
            relics::relics_search,
            relics::user_relics_list,
            relics::user_relics_search,
            relics::user_relics_evaluate,
            relics::user_relics_delete,
            relics::user_relics_clear,
            inventory::inventory_list,
            inventory::inventory_evaluate,
            inventory::inventory_set_quantity,
            inventory::inventory_delete,
            inventory::inventory_clear,
            inventory::inventory_sets,
            watchlist::watchlist_list,
            watchlist::watchlist_search,
            watchlist::watchlist_add,
            watchlist::watchlist_update,
            watchlist::watchlist_delete,
            watchlist::watchlist_check_now,
            daily::daily_compute,
            market::market_search,
            market::market_item_history,
            market::market_item_orders
        ])
        .setup(move |app| {
            let db_path = app
                .path()
                .app_data_dir()
                .map_err(|err| format!("Failed to resolve app_data_dir: {err}"))?
                .join("warframe-eye.sqlite3");
            let local_db = db::LocalDb::open(&db_path)?;
            app.manage(local_db);

            setup_tray(app.handle())?;

            if let Some(overlay) = app.get_webview_window("overlay") {
                let _ = overlay.set_ignore_cursor_events(true);
            }
            if let Some(toast) = app.get_webview_window("toast") {
                let _ = toast.set_ignore_cursor_events(true);
            }

            if let Ok(warnings) = apply_hotkeys(app.handle(), &HotkeyConfig::default()) {
                for w in warnings {
                    eprintln!("warframe-eye: {w}");
                }
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running Warframe Eye desktop application");
}

#[cfg(test)]
mod tests {
    use super::install_tls_provider;

    #[test]
    fn tls_crypto_provider_installs_without_panicking() {
        install_tls_provider();
        assert!(rustls::crypto::CryptoProvider::get_default().is_some());
    }
}
