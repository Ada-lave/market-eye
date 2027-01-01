use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::State;

use crate::db::{CatalogItem, LocalDb};
use crate::wfm::{Priority, Wfm};

pub const CATALOG_TTL_SECS: i64 = 24 * 3600;
pub const BACKFILL_STALE_SECS: i64 = 24 * 3600;
const CATALOG_SYNC_KEY: &str = "catalog_synced_at";
const WFM_ASSETS_BASE: &str = "https://warframe.market/static/assets/";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedValuationPrice {
    pub platinum: Option<i64>,
    pub price_source: String,
    pub price_updated_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogSyncResult {
    pub count: usize,
    pub updated_at: i64,
    pub from_cache: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogSearchItem {
    pub item_id: String,
    pub slug: String,
    pub name: String,
    pub russian_name: String,
    pub item_url: String,
    pub image_url: String,
    pub ducats: i64,
    pub vaulted: bool,
    pub max_rank: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogLookupItemResponse {
    pub item_id: String,
    pub slug: String,
    pub name: String,
    pub russian_name: String,
    pub item_url: String,
    pub ducats: i64,
    pub vaulted: bool,
    pub max_rank: i64,
    pub market_ask: Option<i64>,
    pub market_bid: Option<i64>,
    pub price_updated_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogLookupResponse {
    pub items: Vec<CatalogLookupItemResponse>,
}

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn item_url(slug: &str) -> String {
    format!("https://warframe.market/items/{slug}")
}

pub fn parse_wfm_catalog(raw: &Value, now: i64) -> Vec<CatalogItem> {
    let Some(arr) = raw.as_array() else {
        return Vec::new();
    };
    let mut items = Vec::with_capacity(arr.len());
    for entry in arr {
        let Some(id) = entry.get("id").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(slug) = entry.get("slug").and_then(|v| v.as_str()) else {
            continue;
        };
        let i18n = entry.get("i18n");
        let en = i18n.and_then(|m| m.get("en"));
        let ru = i18n.and_then(|m| m.get("ru"));

        let name_en = en
            .and_then(|m| m.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or(slug)
            .to_string();
        let name_ru = ru
            .and_then(|m| m.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let image_path = [
            ru.and_then(|m| m.get("icon")).and_then(|v| v.as_str()),
            en.and_then(|m| m.get("icon")).and_then(|v| v.as_str()),
            ru.and_then(|m| m.get("thumb")).and_then(|v| v.as_str()),
            en.and_then(|m| m.get("thumb")).and_then(|v| v.as_str()),
        ]
        .into_iter()
        .flatten()
        .find(|p| p.starts_with("items/images/"));

        let image_url = image_path
            .map(|p| format!("{WFM_ASSETS_BASE}{p}"))
            .unwrap_or_default();

        let tags: Vec<String> = entry
            .get("tags")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();

        let set_root = entry
            .get("setRoot")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let parts: Vec<String> = if set_root {
            entry
                .get("setParts")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };

        items.push(CatalogItem {
            id: id.to_string(),
            slug: slug.to_string(),
            name_en,
            name_ru,
            tags,
            image_url,
            parts,
            quantity_in_set: entry
                .get("quantityInSet")
                .and_then(|v| v.as_i64())
                .unwrap_or(1)
                .max(1),
            max_rank: entry.get("maxRank").and_then(|v| v.as_i64()).unwrap_or(0),
            ducats: entry.get("ducats").and_then(|v| v.as_i64()).unwrap_or(0),
            vaulted: entry
                .get("vaulted")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            game_ref: entry
                .get("gameRef")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            updated_at: now,
        });
    }
    items
}

pub async fn ensure_catalog(
    db: &LocalDb,
    wfm: &Wfm,
    force: bool,
) -> Result<CatalogSyncResult, String> {
    let now = now_unix();
    let count = db.catalog_count()? as usize;
    if !force && count > 0 {
        if let Some((_, updated_at)) = db.get_kv(CATALOG_SYNC_KEY)? {
            if now - updated_at < CATALOG_TTL_SECS {
                return Ok(CatalogSyncResult {
                    count,
                    updated_at,
                    from_cache: true,
                });
            }
        }
    }

    match wfm.fetch_catalog().await {
        Ok(raw) => {
            let items = parse_wfm_catalog(&raw, now);
            if items.is_empty() {
                return Err("Пустой ответ каталога Warframe Market".to_string());
            }
            let inserted = db.upsert_catalog_items(&items)?;
            db.set_kv(CATALOG_SYNC_KEY, &inserted.to_string(), now)?;
            Ok(CatalogSyncResult {
                count: inserted,
                updated_at: now,
                from_cache: false,
            })
        }
        Err(err) => {
            if count > 0 {
                let updated_at = db.get_kv(CATALOG_SYNC_KEY)?.map(|(_, ts)| ts).unwrap_or(0);
                Ok(CatalogSyncResult {
                    count,
                    updated_at,
                    from_cache: true,
                })
            } else {
                Err(format!("Не удалось загрузить каталог WFM: {err:?}"))
            }
        }
    }
}

pub fn is_valid_ingame_order(order: &Value) -> bool {
    if order.get("visible").and_then(|v| v.as_bool()) != Some(true) {
        return false;
    }
    let status = order
        .get("user")
        .and_then(|u| u.get("status"))
        .and_then(|v| v.as_str());
    status == Some("ingame")
}

pub fn min_ingame_sell_price(orders: &Value, intact_only: bool) -> Option<i64> {
    let arr = orders.as_array()?;
    arr.iter()
        .filter(|o| {
            is_valid_ingame_order(o)
                && o.get("type").and_then(|v| v.as_str()) == Some("sell")
                && o.get("perTrade").and_then(|v| v.as_i64()).unwrap_or(1) == 1
                && (!intact_only
                    || o.get("subtype")
                        .and_then(|v| v.as_str())
                        .map(|s| s.eq_ignore_ascii_case("intact"))
                        .unwrap_or(true))
        })
        .filter_map(|o| {
            o.get("platinum")
                .and_then(|v| v.as_i64())
                .filter(|&p| p > 0)
        })
        .min()
}

pub fn max_ingame_buy_price(orders: &Value) -> Option<i64> {
    let arr = orders.as_array()?;
    arr.iter()
        .filter(|o| {
            is_valid_ingame_order(o)
                && o.get("type").and_then(|v| v.as_str()) == Some("buy")
                && o.get("perTrade").and_then(|v| v.as_i64()).unwrap_or(1) == 1
        })
        .filter_map(|o| {
            o.get("platinum")
                .and_then(|v| v.as_i64())
                .filter(|&p| p > 0)
        })
        .max()
}

/// Computes volume-weighted median price and total volume over `statistics_closed.48hours`.
pub fn stats_48h_median(stats: &Value, max_rank: i64) -> Option<(f64, i64)> {
    let rows = stats
        .get("statistics_closed")
        .and_then(|s| s.get("48hours"))
        .and_then(|v| v.as_array())?;

    let mut samples: Vec<(f64, i64)> = Vec::new();
    let mut total_vol: i64 = 0;

    for row in rows {
        if max_rank > 0 {
            let rank = row.get("mod_rank").and_then(|v| v.as_i64()).unwrap_or(-1);
            if rank != 0 {
                continue;
            }
        }
        let vol = row.get("volume").and_then(|v| v.as_i64()).unwrap_or(0);
        let price = row
            .get("median")
            .and_then(|v| v.as_f64())
            .or_else(|| row.get("avg_price").and_then(|v| v.as_f64()));
        if vol > 0 {
            if let Some(p) = price {
                if p > 0.0 {
                    samples.push((p, vol));
                    total_vol += vol;
                }
            }
        }
    }

    if total_vol <= 0 || samples.is_empty() {
        return None;
    }

    samples.sort_by(|a, b| a.0.total_cmp(&b.0));
    let midpoint = (total_vol + 1) / 2;
    let mut acc = 0_i64;
    let mut median_price = samples[0].0;
    for (p, vol) in samples {
        acc += vol;
        if acc >= midpoint {
            median_price = p;
            break;
        }
    }
    Some(((median_price * 100.0).round() / 100.0, total_vol))
}

pub async fn get_or_fetch_orders(
    db: &LocalDb,
    wfm: &Wfm,
    slug: &str,
    ttl_secs: i64,
    live_fetch: bool,
    priority: Priority,
) -> Option<(Value, &'static str)> {
    let now = now_unix();
    let cache_key = format!("orders:{slug}");
    if let Ok(Some(entry)) = db.get_price_cache(&cache_key, now - ttl_secs) {
        if let Ok(val) = serde_json::from_str::<Value>(&entry.payload_json) {
            return Some((val, "cache"));
        }
    }

    if live_fetch {
        if let Ok(val) = wfm.fetch_orders(slug, priority).await {
            if let Ok(encoded) = serde_json::to_string(&val) {
                let _ = db.set_price_cache(&cache_key, "orders", &encoded, now);
            }
            return Some((val, "live"));
        }
    }

    // Fallback to stale cache if live fetch failed or was disabled.
    if let Ok(Some(entry)) = db.get_price_cache(&cache_key, 0) {
        if let Ok(val) = serde_json::from_str::<Value>(&entry.payload_json) {
            return Some((val, "cache"));
        }
    }

    None
}

pub async fn get_or_fetch_statistics(
    db: &LocalDb,
    wfm: &Wfm,
    slug: &str,
    ttl_secs: i64,
    live_fetch: bool,
    priority: Priority,
) -> Option<Value> {
    let now = now_unix();
    let cache_key = format!("stats:{slug}");
    if let Ok(Some(entry)) = db.get_price_cache(&cache_key, now - ttl_secs) {
        if let Ok(val) = serde_json::from_str::<Value>(&entry.payload_json) {
            return Some(val);
        }
    }

    if live_fetch {
        if let Ok(val) = wfm.fetch_statistics(slug, priority).await {
            if let Ok(encoded) = serde_json::to_string(&val) {
                let _ = db.set_price_cache(&cache_key, "stats", &encoded, now);
            }
            return Some(val);
        }
    }

    if let Ok(Some(entry)) = db.get_price_cache(&cache_key, 0) {
        if let Ok(val) = serde_json::from_str::<Value>(&entry.payload_json) {
            return Some(val);
        }
    }

    None
}

pub fn resolve_cached_valuation_price(
    db: &LocalDb,
    slug: &str,
    max_rank: i64,
    intact_only: bool,
    live_ttl_secs: i64,
) -> CachedValuationPrice {
    let now = now_unix();
    let orders_entry = db
        .get_price_cache(&format!("orders:{slug}"), 0)
        .ok()
        .flatten();
    let stats_entry = db
        .get_price_cache(&format!("stats:{slug}"), 0)
        .ok()
        .flatten();

    if let Some(ref o_entry) = orders_entry {
        if let Ok(orders) = serde_json::from_str::<Value>(&o_entry.payload_json) {
            if let Some(ask) = min_ingame_sell_price(&orders, intact_only) {
                let src = if now - o_entry.updated_at <= live_ttl_secs {
                    "live"
                } else {
                    "cache"
                };
                return CachedValuationPrice {
                    platinum: Some(ask),
                    price_source: src.to_string(),
                    price_updated_at: Some(o_entry.updated_at),
                };
            }
        }
    }

    if let Some(ref s_entry) = stats_entry {
        if let Ok(stats) = serde_json::from_str::<Value>(&s_entry.payload_json) {
            if let Some((median, _)) = stats_48h_median(&stats, max_rank) {
                let ts = orders_entry
                    .as_ref()
                    .map(|o| o.updated_at.min(s_entry.updated_at))
                    .unwrap_or(s_entry.updated_at);
                return CachedValuationPrice {
                    platinum: Some((median.round() as i64).max(1)),
                    price_source: "stats_48h".to_string(),
                    price_updated_at: Some(ts),
                };
            }
        }
    }

    // Both orders and stats were checked, and neither yielded an ingame seller or 48h sale.
    if let (Some(o_entry), Some(s_entry)) = (orders_entry, stats_entry) {
        return CachedValuationPrice {
            platinum: None,
            price_source: "no_sellers".to_string(),
            price_updated_at: Some(o_entry.updated_at.min(s_entry.updated_at)),
        };
    }

    CachedValuationPrice {
        platinum: None,
        price_source: "none".to_string(),
        price_updated_at: None,
    }
}

pub fn item_matches_words(item: &CatalogItem, words: &[String]) -> bool {
    if words.is_empty() {
        return true;
    }
    let haystack = format!(
        "{} {} {}",
        item.name_en.to_lowercase(),
        item.name_ru.to_lowercase(),
        item.slug.replace('_', " ").to_lowercase()
    );
    words.iter().all(|w| haystack.contains(w.as_str()))
}

#[tauri::command]
pub async fn catalog_sync(
    db: State<'_, LocalDb>,
    wfm: State<'_, Wfm>,
    force: Option<bool>,
) -> Result<CatalogSyncResult, String> {
    ensure_catalog(&db, &wfm, force.unwrap_or(false)).await
}

#[tauri::command]
pub fn catalog_search(
    db: State<'_, LocalDb>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<CatalogSearchItem>, String> {
    let max_items = limit.unwrap_or(15).clamp(1, 100);
    let words: Vec<String> = query
        .to_lowercase()
        .replace('_', " ")
        .split_whitespace()
        .map(|s| s.to_string())
        .collect();
    if words.is_empty() {
        return Ok(Vec::new());
    }

    let items = db.list_catalog_items()?;
    Ok(items
        .into_iter()
        .filter(|it| item_matches_words(it, &words))
        .take(max_items)
        .map(|it| CatalogSearchItem {
            item_id: it.id,
            item_url: item_url(&it.slug),
            slug: it.slug,
            name: it.name_en,
            russian_name: it.name_ru,
            image_url: it.image_url,
            ducats: it.ducats,
            vaulted: it.vaulted,
            max_rank: it.max_rank,
        })
        .collect())
}

#[tauri::command]
pub fn catalog_lookup(
    db: State<'_, LocalDb>,
    item_ids: Vec<String>,
    slugs: Vec<String>,
) -> Result<CatalogLookupResponse, String> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();

    if !item_ids.is_empty() {
        for item in db.get_catalog_items_by_ids(&item_ids)? {
            if seen.insert(item.slug.clone()) {
                found.push(item);
            }
        }
    }

    for slug in slugs {
        let trimmed = slug.trim();
        if trimmed.is_empty() || seen.contains(trimmed) {
            continue;
        }
        if let Some(item) = db.get_catalog_item_by_slug(trimmed)? {
            if seen.insert(item.slug.clone()) {
                found.push(item);
            }
        }
    }

    let items = found
        .into_iter()
        .map(|it| {
            let cache_key = format!("orders:{}", it.slug);
            let (market_ask, market_bid, price_updated_at) = db
                .get_price_cache(&cache_key, 0)
                .ok()
                .flatten()
                .and_then(|e| {
                    let orders = serde_json::from_str::<Value>(&e.payload_json).ok()?;
                    Some((
                        min_ingame_sell_price(&orders, false),
                        max_ingame_buy_price(&orders),
                        Some(e.updated_at),
                    ))
                })
                .unwrap_or((None, None, None));
            CatalogLookupItemResponse {
                item_id: it.id,
                item_url: item_url(&it.slug),
                slug: it.slug,
                name: it.name_en,
                russian_name: it.name_ru,
                ducats: it.ducats,
                vaulted: it.vaulted,
                max_rank: it.max_rank,
                market_ask,
                market_bid,
                price_updated_at,
            }
        })
        .collect();

    Ok(CatalogLookupResponse { items })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_wfm_catalog_maps_fields_and_images() {
        let raw = json!([
            {
                "id": "abc123",
                "slug": "ash_prime_set",
                "tags": ["prime", "set"],
                "setRoot": true,
                "setParts": ["abc123", "p1", "p2"],
                "quantityInSet": 1,
                "maxRank": 0,
                "ducats": 0,
                "vaulted": true,
                "gameRef": "/Lotus/Ash",
                "i18n": {
                    "en": {"name": "Ash Prime Set", "thumb": "items/images/en/thumbs/ash.png"},
                    "ru": {"name": "Эш Прайм: Комплект", "icon": "items/images/en/ash.png"}
                }
            }
        ]);
        let items = parse_wfm_catalog(&raw, 999);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "abc123");
        assert_eq!(items[0].name_ru, "Эш Прайм: Комплект");
        assert_eq!(
            items[0].image_url,
            "https://warframe.market/static/assets/items/images/en/ash.png"
        );
        assert_eq!(items[0].parts, vec!["abc123", "p1", "p2"]);
        assert!(items[0].vaulted);
    }

    #[test]
    fn order_price_helpers_filter_ingame_visible_unit_lots() {
        let orders = json!([
            {"type": "sell", "visible": true, "platinum": 10, "perTrade": 1, "user": {"status": "offline"}},
            {"type": "sell", "visible": false, "platinum": 12, "perTrade": 1, "user": {"status": "ingame"}},
            {"type": "sell", "visible": true, "platinum": 15, "perTrade": 5, "user": {"status": "ingame"}},
            {"type": "sell", "visible": true, "platinum": 20, "perTrade": 1, "subtype": "radiant", "user": {"status": "ingame"}},
            {"type": "sell", "visible": true, "platinum": 25, "perTrade": 1, "subtype": "intact", "user": {"status": "ingame"}},
            {"type": "buy", "visible": true, "platinum": 18, "perTrade": 1, "user": {"status": "ingame"}},
            {"type": "buy", "visible": true, "platinum": 40, "perTrade": 1, "user": {"status": "online"}}
        ]);
        assert_eq!(min_ingame_sell_price(&orders, false), Some(20));
        assert_eq!(min_ingame_sell_price(&orders, true), Some(25));
        assert_eq!(max_ingame_buy_price(&orders), Some(18));
    }

    #[test]
    fn stats_48h_median_is_volume_weighted_and_filters_rank() {
        let stats = json!({
            "statistics_closed": {
                "48hours": [
                    {"mod_rank": 0, "volume": 2, "median": 10.0},
                    {"mod_rank": 0, "volume": 5, "median": 20.0},
                    {"mod_rank": 5, "volume": 100, "median": 999.0}
                ]
            }
        });
        assert_eq!(stats_48h_median(&stats, 5), Some((20.0, 7)));
        assert_eq!(stats_48h_median(&stats, 0), Some((999.0, 107)));
    }

    #[test]
    fn cached_valuation_price_distinguishes_missing_48h_fallback_and_no_sellers() {
        let db = LocalDb::open_in_memory().unwrap();
        let now = now_unix();

        // 1. Nothing cached -> "none"
        let p0 = resolve_cached_valuation_price(&db, "rare_part", 0, false, 600);
        assert_eq!(p0.platinum, None);
        assert_eq!(p0.price_source, "none");
        assert_eq!(p0.price_updated_at, None);

        // 2. Orders cached with 0 ingame sellers, no stats yet -> still "none" so stats get fetched
        db.set_price_cache("orders:rare_part", "orders", "[]", now - 30)
            .unwrap();
        let p1 = resolve_cached_valuation_price(&db, "rare_part", 0, false, 600);
        assert_eq!(p1.platinum, None);
        assert_eq!(p1.price_source, "none");

        // 3. Stats cached with 0 sales too -> verified "no_sellers"
        db.set_price_cache(
            "stats:rare_part",
            "stats",
            r#"{"statistics_closed":{"48hours":[]}}"#,
            now - 20,
        )
        .unwrap();
        let p2 = resolve_cached_valuation_price(&db, "rare_part", 0, false, 600);
        assert_eq!(p2.platinum, None);
        assert_eq!(p2.price_source, "no_sellers");
        assert!(p2.price_updated_at.is_some());

        // 4. Stats cached with 48h median -> "stats_48h" fallback
        db.set_price_cache(
            "stats:rare_part",
            "stats",
            r#"{"statistics_closed":{"48hours":[{"volume":3,"median":45.0}]}}"#,
            now - 10,
        )
        .unwrap();
        let p3 = resolve_cached_valuation_price(&db, "rare_part", 0, false, 600);
        assert_eq!(p3.platinum, Some(45));
        assert_eq!(p3.price_source, "stats_48h");
    }
}
