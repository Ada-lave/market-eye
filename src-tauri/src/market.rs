use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::State;

use crate::catalog::{
    get_or_fetch_orders, get_or_fetch_statistics, is_valid_ingame_order, item_matches_words,
    item_url, max_ingame_buy_price, min_ingame_sell_price, now_unix,
};
use crate::db::{CatalogItem, LocalDb};
use crate::wfm::{Priority, Wfm};

const HISTORY_TTL_SECS: i64 = 60 * 60;
const ORDERBOOK_TTL_SECS: i64 = 60;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketCatalogItem {
    pub slug: String,
    pub label: String,
    pub name_en: String,
    pub category: String,
    pub image_url: String,
    pub item_url: String,
    pub max_rank: i64,
    pub ducats: i64,
    pub vaulted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MarketPoint {
    pub sampled: i64,
    pub source: String,
    pub ask: Option<f64>,
    pub mid: Option<f64>,
    pub bid: Option<f64>,
    pub sellers: Option<i64>,
    pub buyers: Option<i64>,
    pub volume: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderbookEntry {
    pub id: String,
    pub seller: String,
    pub platinum: i64,
    pub quantity: i64,
    pub rank: Option<i64>,
    pub subtype: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketOrderbook {
    pub slug: String,
    pub ask: Option<i64>,
    pub bid: Option<i64>,
    pub sellers: Vec<OrderbookEntry>,
    pub buyers: Vec<OrderbookEntry>,
    pub source: String,
    pub fetched_at: i64,
}

pub fn classify_category(item: &CatalogItem) -> &'static str {
    let has_tag = |tag: &str| item.tags.iter().any(|t| t.eq_ignore_ascii_case(tag));
    if has_tag("relic") {
        "Реликвии"
    } else if has_tag("arcane") || has_tag("arcane_enhancement") {
        "Мистификаторы"
    } else if has_tag("mod") {
        "Моды"
    } else if has_tag("prime") || item.slug.contains("_prime_") {
        if !item.parts.is_empty() || has_tag("set") || item.slug.ends_with("_set") {
            "Прайм-сеты"
        } else {
            "Прайм-детали"
        }
    } else {
        "Прочее"
    }
}

/// Parses ISO-8601 UTC timestamp like `2026-12-29T12:00:00.000+00:00` or `...Z` to unix seconds.
fn parse_iso_utc(raw: &str) -> Option<i64> {
    let date_part = raw.get(0..10)?;
    let year: i64 = date_part.get(0..4)?.parse().ok()?;
    let month: i64 = date_part.get(5..7)?.parse().ok()?;
    let day: i64 = date_part.get(8..10)?.parse().ok()?;
    let (hour, min, sec) = if raw.len() >= 19 {
        (
            raw.get(11..13)?.parse::<i64>().ok()?,
            raw.get(14..16)?.parse::<i64>().ok()?,
            raw.get(17..19)?.parse::<i64>().ok()?,
        )
    } else {
        (0, 0, 0)
    };
    let days = days_from_civil(year, month, day);
    Some(days * 86_400 + hour * 3_600 + min * 60 + sec)
}

/// Howard Hinnant's civil-from-epoch inverse algorithm (UTC days since 1970-01-01).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn parse_market_history(stats: &Value, days: u32, now: i64) -> Vec<MarketPoint> {
    let cutoff = now - (days.max(1) as i64) * 86_400;
    let bucket = if days <= 2 { "48hours" } else { "90days" };
    let source = if days <= 2 { "hourly" } else { "daily" };

    let Some(rows) = stats
        .get("statistics_closed")
        .and_then(|s| s.get(bucket))
        .and_then(|v| v.as_array())
    else {
        return Vec::new();
    };

    // Aggregate by timestamp to merge mod_rank rows cleanly if any (preferring rank 0 if present).
    let mut points: Vec<MarketPoint> = rows
        .iter()
        .filter_map(|row| {
            let dt = row.get("datetime").and_then(|v| v.as_str())?;
            let sampled = parse_iso_utc(dt)?;
            if sampled < cutoff {
                return None;
            }
            if let Some(rank) = row.get("mod_rank").and_then(|v| v.as_i64()) {
                if rank != 0 {
                    return None;
                }
            }
            let min_p = row.get("min_price").and_then(|v| v.as_f64());
            let max_p = row.get("max_price").and_then(|v| v.as_f64());
            let median = row
                .get("median")
                .and_then(|v| v.as_f64())
                .or_else(|| row.get("avg_price").and_then(|v| v.as_f64()));
            let volume = row.get("volume").and_then(|v| v.as_i64());
            Some(MarketPoint {
                sampled,
                source: source.to_string(),
                ask: max_p,
                mid: median,
                bid: min_p,
                sellers: None,
                buyers: None,
                volume,
            })
        })
        .collect();

    points.sort_by_key(|p| p.sampled);
    points
}

#[tauri::command]
pub fn market_search(
    db: State<'_, LocalDb>,
    query: String,
    category: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<MarketCatalogItem>, String> {
    let max_items = limit.unwrap_or(40).clamp(1, 200);
    let cat_filter = category
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty() && c != "all");
    let words: Vec<String> = query
        .to_lowercase()
        .replace('_', " ")
        .split_whitespace()
        .map(|s| s.to_string())
        .collect();

    let catalog = db.list_catalog_items()?;
    Ok(catalog
        .into_iter()
        .filter(|it| {
            if let Some(ref cat) = cat_filter {
                if classify_category(it) != cat.as_str() {
                    return false;
                }
            }
            item_matches_words(it, &words)
        })
        .take(max_items)
        .map(|it| {
            let category = classify_category(&it).to_string();
            let label = if it.name_ru.is_empty() {
                it.name_en.clone()
            } else {
                it.name_ru.clone()
            };
            MarketCatalogItem {
                item_url: item_url(&it.slug),
                slug: it.slug,
                label,
                name_en: it.name_en,
                category,
                image_url: it.image_url,
                max_rank: it.max_rank,
                ducats: it.ducats,
                vaulted: it.vaulted,
            }
        })
        .collect())
}

#[tauri::command]
pub async fn market_item_history(
    db: State<'_, LocalDb>,
    wfm: State<'_, Wfm>,
    slug: String,
    days: u32,
) -> Result<Vec<MarketPoint>, String> {
    let clean_slug = slug.trim();
    let clamped_days = days.clamp(1, 90);
    let Some(stats) =
        get_or_fetch_statistics(&db, &wfm, clean_slug, HISTORY_TTL_SECS, true, Priority::High)
            .await
    else {
        return Ok(Vec::new());
    };
    Ok(parse_market_history(&stats, clamped_days, now_unix()))
}

#[tauri::command]
pub async fn market_item_orders(
    db: State<'_, LocalDb>,
    wfm: State<'_, Wfm>,
    slug: String,
) -> Result<MarketOrderbook, String> {
    let clean_slug = slug.trim();
    let now = now_unix();
    let Some((orders, src)) =
        get_or_fetch_orders(&db, &wfm, clean_slug, ORDERBOOK_TTL_SECS, true, Priority::High).await
    else {
        return Ok(MarketOrderbook {
            slug: clean_slug.to_string(),
            ask: None,
            bid: None,
            sellers: Vec::new(),
            buyers: Vec::new(),
            source: "none".to_string(),
            fetched_at: now,
        });
    };

    let mut sellers = Vec::new();
    let mut buyers = Vec::new();

    if let Some(arr) = orders.as_array() {
        for raw in arr {
            if !is_valid_ingame_order(raw) {
                continue;
            }
            let Some(platinum) = raw.get("platinum").and_then(|v| v.as_i64()).filter(|&p| p > 0)
            else {
                continue;
            };
            let entry = OrderbookEntry {
                id: raw
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                seller: raw
                    .get("user")
                    .and_then(|u| u.get("ingameName"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                platinum,
                quantity: raw.get("quantity").and_then(|v| v.as_i64()).unwrap_or(1),
                rank: raw.get("rank").and_then(|v| v.as_i64()),
                subtype: raw
                    .get("subtype")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
            };
            match raw.get("type").and_then(|v| v.as_str()) {
                Some("sell") => sellers.push(entry),
                Some("buy") => buyers.push(entry),
                _ => {}
            }
        }
    }

    sellers.sort_by_key(|e| e.platinum);
    sellers.truncate(20);
    buyers.sort_by_key(|a| std::cmp::Reverse(a.platinum));
    buyers.truncate(20);

    Ok(MarketOrderbook {
        slug: clean_slug.to_string(),
        ask: min_ingame_sell_price(&orders, false),
        bid: max_ingame_buy_price(&orders),
        sellers,
        buyers,
        source: src.to_string(),
        fetched_at: now,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample(slug: &str, tags: &[&str], parts: &[&str]) -> CatalogItem {
        CatalogItem {
            id: slug.to_string(),
            slug: slug.to_string(),
            name_en: slug.to_string(),
            name_ru: String::new(),
            tags: tags.iter().map(|s| s.to_string()).collect(),
            image_url: String::new(),
            parts: parts.iter().map(|s| s.to_string()).collect(),
            quantity_in_set: 1,
            max_rank: 0,
            ducats: 0,
            vaulted: false,
            game_ref: String::new(),
            updated_at: 0,
        }
    }

    #[test]
    fn classify_category_covers_all_groups() {
        assert_eq!(classify_category(&sample("lith_a1_relic", &["relic"], &[])), "Реликвии");
        assert_eq!(
            classify_category(&sample("arcane_energize", &["arcane_enhancement"], &[])),
            "Мистификаторы"
        );
        assert_eq!(classify_category(&sample("serration", &["mod"], &[])), "Моды");
        assert_eq!(
            classify_category(&sample("ash_prime_set", &["prime", "set"], &["p1"])),
            "Прайм-сеты"
        );
        assert_eq!(
            classify_category(&sample("ash_prime_systems", &["prime"], &[])),
            "Прайм-детали"
        );
        assert_eq!(classify_category(&sample("fish", &[], &[])), "Прочее");
    }

    #[test]
    fn parse_market_history_sorts_filters_by_days_and_rank() {
        let now = parse_iso_utc("2026-12-29T12:00:00.000+00:00").unwrap();
        let stats = json!({
            "statistics_closed": {
                "90days": [
                    {
                        "datetime": "2026-12-28T00:00:00.000+00:00",
                        "median": 25.0, "min_price": 20.0, "max_price": 30.0,
                        "volume": 12, "mod_rank": 0
                    },
                    {
                        "datetime": "2026-12-28T00:00:00.000+00:00",
                        "median": 999.0, "min_price": 900.0, "max_price": 1000.0,
                        "volume": 1, "mod_rank": 5
                    },
                    {
                        "datetime": "2026-12-20T00:00:00.000+00:00",
                        "median": 22.0, "min_price": 18.0, "max_price": 26.0,
                        "volume": 8, "mod_rank": 0
                    },
                    {
                        "datetime": "2026-11-01T00:00:00.000+00:00",
                        "median": 15.0, "min_price": 10.0, "max_price": 20.0,
                        "volume": 5, "mod_rank": 0
                    }
                ]
            }
        });

        let d7 = parse_market_history(&stats, 7, now);
        assert_eq!(d7.len(), 1);
        assert_eq!(d7[0].mid, Some(25.0));
        assert_eq!(d7[0].source, "daily");

        let d30 = parse_market_history(&stats, 30, now);
        assert_eq!(d30.len(), 2);
        assert!(d30[0].sampled < d30[1].sampled);

        let d90 = parse_market_history(&stats, 90, now);
        assert_eq!(d90.len(), 3);
    }
}
