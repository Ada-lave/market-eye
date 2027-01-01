use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, State};
use tokio::sync::Mutex;

use crate::catalog::{get_or_fetch_orders, is_valid_ingame_order, item_matches_words, now_unix};
use crate::db::{CatalogItem, LocalDb, WatchRow};
use crate::wfm::{Priority, Wfm};

const MAX_WATCH_ITEMS: usize = 50;
const WATCH_ORDER_TTL_SECS: i64 = 120;

#[derive(Default)]
pub struct WatchPollerState {
    last_alerted: Mutex<HashMap<i64, (String, i64)>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchResponse {
    pub id: i64,
    pub slug: String,
    pub max_price: i64,
    pub min_rank: i64,
    pub variant: String,
    pub label: String,
    pub enabled: bool,
    pub price: Option<i64>,
    pub seller: Option<String>,
    pub whisper: Option<String>,
    pub image_url: String,
    pub price_updated_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchItem {
    pub slug: String,
    pub label: String,
    pub max_rank: i64,
    pub image_url: String,
}

pub fn find_best_watch_order(orders: &Value, min_rank: i64) -> Option<(i64, String, Option<i64>)> {
    let arr = orders.as_array()?;
    let mut best: Option<(i64, String, String, Option<i64>)> = None;

    for order in arr {
        if !is_valid_ingame_order(order) {
            continue;
        }
        if order.get("type").and_then(|v| v.as_str()) != Some("sell") {
            continue;
        }
        if order.get("perTrade").and_then(|v| v.as_i64()).unwrap_or(1) != 1 {
            continue;
        }
        if order.get("quantity").and_then(|v| v.as_i64()).unwrap_or(1) < 1 {
            continue;
        }
        let rank_opt = order.get("rank").and_then(|v| v.as_i64());
        if rank_opt.unwrap_or(0) < min_rank {
            continue;
        }
        let Some(price) = order
            .get("platinum")
            .and_then(|v| v.as_i64())
            .filter(|&p| p > 0)
        else {
            continue;
        };
        let seller = order
            .get("user")
            .and_then(|u| u.get("ingameName"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if seller.is_empty() {
            continue;
        }
        let order_id = order
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        match &best {
            Some((bp, _, bid, _)) if (price, &order_id) >= (*bp, bid) => {}
            _ => best = Some((price, seller, order_id, rank_opt)),
        }
    }

    best.map(|(p, s, _, r)| (p, s, r))
}

pub fn format_whisper(seller: &str, name_en: &str, rank: Option<i64>, price: i64) -> String {
    let english = match rank {
        Some(r) => format!("{name_en} (rank {r})"),
        None => name_en.to_string(),
    };
    format!("/w {seller} Hi! I want to buy {english} for {price} platinum. (warframe.market)")
}

fn describe_watch(
    row: &WatchRow,
    item: Option<&CatalogItem>,
    best_order: Option<(i64, String, Option<i64>)>,
    price_updated_at: Option<i64>,
) -> WatchResponse {
    let mut label = row.label.clone();
    let (price, seller, whisper) = match (best_order, item) {
        (Some((p, s, rank)), Some(it)) => {
            if let Some(r) = rank {
                label = format!("{label} (ранг {r})");
            }
            let w = format_whisper(&s, &it.name_en, rank, p);
            (Some(p), Some(s), Some(w))
        }
        (Some((p, s, _)), None) => (Some(p), Some(s), None),
        _ => (None, None, None),
    };
    WatchResponse {
        id: row.id,
        slug: row.slug.clone(),
        max_price: row.max_price,
        min_rank: row.min_rank,
        variant: row.variant.clone(),
        label,
        enabled: row.enabled,
        price,
        seller,
        whisper,
        image_url: item.map(|i| i.image_url.clone()).unwrap_or_default(),
        price_updated_at,
    }
}

fn build_watch_response_from_cache(
    db: &LocalDb,
    row: &WatchRow,
    item: Option<&CatalogItem>,
) -> WatchResponse {
    let entry = db
        .get_price_cache(&format!("orders:{}", row.slug), 0)
        .ok()
        .flatten();
    let price_updated_at = entry.as_ref().map(|e| e.updated_at);
    let best = entry
        .and_then(|e| serde_json::from_str::<Value>(&e.payload_json).ok())
        .and_then(|orders| find_best_watch_order(&orders, row.min_rank));
    describe_watch(row, item, best, price_updated_at)
}

pub async fn notify_watch_for_slug(
    app: &AppHandle,
    db: &LocalDb,
    poller: &WatchPollerState,
    slug: &str,
) {
    let Ok(rows) = db.list_watchlist() else {
        return;
    };
    let Some(row) = rows.into_iter().find(|r| r.slug == slug && r.enabled) else {
        return;
    };
    let item = db.get_catalog_item_by_slug(slug).ok().flatten();
    let resp = build_watch_response_from_cache(db, &row, item.as_ref());
    if let (Some(price), Some(seller)) = (resp.price, resp.seller.as_ref()) {
        if price <= row.max_price {
            let key = (seller.clone(), price);
            let mut guard = poller.last_alerted.lock().await;
            let already_sent = guard.get(&row.id).is_some_and(|prev| prev == &key);
            if !already_sent {
                guard.insert(row.id, key);
                let _ = app.emit_to("main", "watch-alert", &resp);
            }
        } else {
            poller.last_alerted.lock().await.remove(&row.id);
        }
    }
}

#[tauri::command]
pub fn watchlist_list(db: State<'_, LocalDb>) -> Result<Vec<WatchResponse>, String> {
    let rows = db.list_watchlist()?;
    let catalog = db.list_catalog_items()?;
    let by_slug: HashMap<&str, &CatalogItem> =
        catalog.iter().map(|i| (i.slug.as_str(), i)).collect();

    Ok(rows
        .iter()
        .map(|row| {
            build_watch_response_from_cache(&db, row, by_slug.get(row.slug.as_str()).copied())
        })
        .collect())
}

#[tauri::command]
pub fn watchlist_search(db: State<'_, LocalDb>, query: String) -> Result<Vec<WatchItem>, String> {
    let words: Vec<String> = query
        .to_lowercase()
        .replace('_', " ")
        .split_whitespace()
        .map(|s| s.to_string())
        .collect();
    if words.is_empty() {
        return Ok(Vec::new());
    }
    let catalog = db.list_catalog_items()?;
    Ok(catalog
        .into_iter()
        .filter(|it| item_matches_words(it, &words))
        .take(15)
        .map(|it| {
            let label = if it.name_ru.is_empty() {
                it.name_en
            } else {
                it.name_ru
            };
            WatchItem {
                slug: it.slug,
                label,
                max_rank: it.max_rank,
                image_url: it.image_url,
            }
        })
        .collect())
}

#[tauri::command]
pub fn watchlist_add(
    db: State<'_, LocalDb>,
    slug: String,
    max_price: i64,
    min_rank: i64,
    variant: Option<String>,
) -> Result<i64, String> {
    let clean_slug = slug.trim();
    let Some(item) = db.get_catalog_item_by_slug(clean_slug)? else {
        return Err("Предмет не найден в каталоге.".to_string());
    };
    if !(1..=900_000).contains(&max_price) || !(0..=item.max_rank).contains(&min_rank) {
        return Err(format!(
            "Цена от 1 до 900000 пл., ранг от 0 до {}.",
            item.max_rank
        ));
    }
    let existing = db.list_watchlist()?;
    if existing.len() >= MAX_WATCH_ITEMS && !existing.iter().any(|w| w.slug == item.slug) {
        return Err(format!("В списке уже {MAX_WATCH_ITEMS} предметов."));
    }
    let label = if item.name_ru.is_empty() {
        item.name_en.clone()
    } else {
        item.name_ru.clone()
    };
    db.upsert_watch(
        &item.slug,
        &label,
        max_price,
        min_rank,
        variant.as_deref().unwrap_or(""),
        true,
        now_unix(),
    )
}

#[tauri::command]
pub fn watchlist_update(db: State<'_, LocalDb>, id: i64, enabled: bool) -> Result<bool, String> {
    db.set_watch_enabled(id, enabled, now_unix())
}

#[tauri::command]
pub async fn watchlist_delete(
    db: State<'_, LocalDb>,
    state: State<'_, WatchPollerState>,
    id: i64,
) -> Result<bool, String> {
    state.last_alerted.lock().await.remove(&id);
    db.delete_watch(id)
}

async fn poll_watchlist_once(
    app: &AppHandle,
    db: &LocalDb,
    wfm: &Wfm,
    poller: &WatchPollerState,
    priority: Priority,
) -> Result<Vec<WatchResponse>, String> {
    let rows = db.list_watchlist()?;
    let catalog = db.list_catalog_items()?;
    let by_slug: HashMap<&str, &CatalogItem> =
        catalog.iter().map(|i| (i.slug.as_str(), i)).collect();

    let mut responses = Vec::with_capacity(rows.len());

    for row in &rows {
        let item = by_slug.get(row.slug.as_str()).copied();
        if row.enabled {
            let _ =
                get_or_fetch_orders(db, wfm, &row.slug, WATCH_ORDER_TTL_SECS, true, priority).await;
        }
        let resp = build_watch_response_from_cache(db, row, item);

        if row.enabled {
            if let (Some(price), Some(seller)) = (resp.price, resp.seller.as_ref()) {
                if price <= row.max_price {
                    let key = (seller.clone(), price);
                    let mut guard = poller.last_alerted.lock().await;
                    let already_sent = guard.get(&row.id).is_some_and(|prev| prev == &key);
                    if !already_sent {
                        guard.insert(row.id, key);
                        let _ = app.emit_to("main", "watch-alert", &resp);
                    }
                } else {
                    poller.last_alerted.lock().await.remove(&row.id);
                }
            }
        }

        responses.push(resp);
    }

    Ok(responses)
}

#[tauri::command]
pub async fn watchlist_check_now(
    app: AppHandle,
    db: State<'_, LocalDb>,
    wfm: State<'_, Wfm>,
    state: State<'_, WatchPollerState>,
) -> Result<Vec<WatchResponse>, String> {
    poll_watchlist_once(&app, &db, &wfm, &state, Priority::Normal).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn find_best_watch_order_respects_status_lot_and_min_rank() {
        let orders = json!([
            {
                "id": "o1", "type": "sell", "visible": true, "platinum": 100,
                "perTrade": 1, "quantity": 1, "rank": 0,
                "user": {"status": "ingame", "ingameName": "LowRankSeller"}
            },
            {
                "id": "o2", "type": "sell", "visible": true, "platinum": 50,
                "perTrade": 2, "quantity": 2, "rank": 5,
                "user": {"status": "ingame", "ingameName": "BulkSeller"}
            },
            {
                "id": "o3", "type": "sell", "visible": true, "platinum": 200,
                "perTrade": 1, "quantity": 1, "rank": 5,
                "user": {"status": "offline", "ingameName": "OfflineSeller"}
            },
            {
                "id": "o4", "type": "sell", "visible": true, "platinum": 350,
                "perTrade": 1, "quantity": 1, "rank": 5,
                "user": {"status": "ingame", "ingameName": "GoodSeller"}
            }
        ]);

        let best = find_best_watch_order(&orders, 5).unwrap();
        assert_eq!(best, (350, "GoodSeller".to_string(), Some(5)));

        let best_any = find_best_watch_order(&orders, 0).unwrap();
        assert_eq!(best_any, (100, "LowRankSeller".to_string(), Some(0)));
    }

    #[test]
    fn format_whisper_matches_wfm_convention() {
        assert_eq!(
            format_whisper("Tenno", "Arcane Energize", Some(5), 400),
            "/w Tenno Hi! I want to buy Arcane Energize (rank 5) for 400 platinum. (warframe.market)"
        );
        assert_eq!(
            format_whisper("Tenno", "Ash Prime Set", None, 120),
            "/w Tenno Hi! I want to buy Ash Prime Set for 120 platinum. (warframe.market)"
        );
    }
}
