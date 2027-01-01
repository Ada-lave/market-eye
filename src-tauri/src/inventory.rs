use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::catalog::{
    get_or_fetch_orders, get_or_fetch_statistics, item_url, min_ingame_sell_price, now_unix,
    resolve_cached_valuation_price, stats_48h_median, CachedValuationPrice, BACKFILL_STALE_SECS,
};
use crate::db::{CatalogItem, LocalDb};
use crate::matcher::{extract_quantity, match_relic_item};
use crate::queue::{QueueItemSpec, WfmQueue};
use crate::relics::InventoryClearResponse;
use crate::wfm::{Priority, Wfm};

const MAX_INVENTORY_QUERIES: usize = 60;
const INV_ORDER_TTL_SECS: i64 = 10 * 60;
const INV_STATS_TTL_SECS: i64 = 4 * 3600;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InventoryItemResponse {
    pub query: String,
    pub item_id: String,
    pub slug: String,
    pub name: String,
    pub russian_name: String,
    pub item_url: String,
    pub quantity: i64,
    pub platinum: Option<i64>,
    pub price_source: String,
    pub price_updated_at: Option<i64>,
    pub ducats: i64,
    pub plat_per_100_ducats: Option<f64>,
    pub vaulted: bool,
    pub confidence: f64,
    pub recommendation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InventoryEvaluateResponse {
    pub items: Vec<InventoryItemResponse>,
    pub unmatched: Vec<String>,
    pub evaluated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InventoryListResponse {
    pub items: Vec<InventoryItemResponse>,
    pub evaluated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetPartResponse {
    pub slug: String,
    pub label: String,
    pub needed: i64,
    pub owned: i64,
    pub price: Option<i64>,
    pub price_source: String,
    pub price_updated_at: Option<i64>,
    pub image_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrimeSetResponse {
    pub slug: String,
    pub label: String,
    pub image_url: String,
    pub parts: Vec<SetPartResponse>,
    pub total: i64,
    pub have: i64,
    pub cost: Option<i64>,
    pub separate: Option<i64>,
    pub price: Option<i64>,
    pub price_source: String,
    pub price_updated_at: Option<i64>,
    pub delta: Option<i64>,
}

pub fn inventory_recommendation(
    platinum: Option<i64>,
    ducats: i64,
    min_plat_to_sell: i64,
    min_plat_per_100_ducats: f64,
) -> (Option<f64>, &'static str) {
    let Some(plat) = platinum else {
        return (None, "unknown");
    };
    let ratio = if ducats > 0 {
        Some(((plat as f64 * 100.0 / ducats as f64) * 10.0).round() / 10.0)
    } else {
        None
    };
    if ducats <= 0 {
        return (
            None,
            if plat >= min_plat_to_sell {
                "sell_plat"
            } else {
                "unknown"
            },
        );
    }
    let ratio_val = ratio.unwrap_or(0.0);
    if plat >= min_plat_to_sell && ratio_val >= min_plat_per_100_ducats {
        (ratio, "sell_plat")
    } else {
        (ratio, "ducats")
    }
}

pub fn compute_prime_set_row(
    set_slug: &str,
    required: &BTreeMap<String, i64>,
    owned_map: &HashMap<String, i64>,
    by_slug: &HashMap<String, &CatalogItem>,
    prices: &HashMap<String, CachedValuationPrice>,
) -> Option<PrimeSetResponse> {
    let total: i64 = required.values().sum();
    let mut have = 0_i64;
    let mut parts = Vec::with_capacity(required.len());
    let mut missing_all_priced = true;
    let mut owned_all_priced = true;
    let mut cost = 0_i64;
    let mut separate = 0_i64;

    for (part_slug, &needed) in required {
        let owned = owned_map.get(part_slug).copied().unwrap_or(0).min(needed);
        have += owned;
        let part_info = prices.get(part_slug);
        let part_price = part_info.and_then(|i| i.platinum);
        if needed > owned {
            match part_price {
                Some(p) => cost += p * (needed - owned),
                None => missing_all_priced = false,
            }
        }
        if owned > 0 {
            match part_price {
                Some(p) => separate += p * owned,
                None => owned_all_priced = false,
            }
        }
        let item = by_slug.get(part_slug.as_str());
        let label = item
            .map(|i| {
                if i.name_ru.is_empty() {
                    i.name_en.clone()
                } else {
                    i.name_ru.clone()
                }
            })
            .unwrap_or_else(|| part_slug.clone());
        let image_url = item.map(|i| i.image_url.clone()).unwrap_or_default();
        parts.push(SetPartResponse {
            slug: part_slug.clone(),
            label,
            needed,
            owned,
            price: part_price,
            price_source: part_info
                .map(|i| i.price_source.clone())
                .unwrap_or_else(|| "none".to_string()),
            price_updated_at: part_info.and_then(|i| i.price_updated_at),
            image_url,
        });
    }

    if have == 0 || (total - have) > 2 {
        return None;
    }

    let cost_opt = if missing_all_priced { Some(cost) } else { None };
    let separate_opt = if owned_all_priced {
        Some(separate)
    } else {
        None
    };
    let set_info = prices.get(set_slug);
    let set_price = set_info.and_then(|i| i.platinum);
    let delta = match (set_price, separate_opt, cost_opt) {
        (Some(val), Some(sep), Some(c)) => Some(val - sep - c),
        _ => None,
    };

    let set_item = by_slug.get(set_slug);
    let label = set_item
        .map(|i| {
            if i.name_ru.is_empty() {
                i.name_en.clone()
            } else {
                i.name_ru.clone()
            }
        })
        .unwrap_or_else(|| set_slug.to_string());
    let image_url = set_item.map(|i| i.image_url.clone()).unwrap_or_default();

    Some(PrimeSetResponse {
        slug: set_slug.to_string(),
        label,
        image_url,
        parts,
        total,
        have,
        cost: cost_opt,
        separate: separate_opt,
        price: set_price,
        price_source: set_info
            .map(|i| i.price_source.clone())
            .unwrap_or_else(|| "none".to_string()),
        price_updated_at: set_info.and_then(|i| i.price_updated_at),
        delta,
    })
}

#[allow(clippy::too_many_arguments)]
fn build_inventory_response_item(
    query: String,
    item: &CatalogItem,
    quantity: i64,
    platinum: Option<i64>,
    price_source: String,
    price_updated_at: Option<i64>,
    confidence: f64,
    min_plat_to_sell: i64,
    min_plat_per_100_ducats: f64,
) -> InventoryItemResponse {
    let (ratio, rec) = inventory_recommendation(
        platinum,
        item.ducats,
        min_plat_to_sell,
        min_plat_per_100_ducats,
    );
    InventoryItemResponse {
        query,
        item_id: item.id.clone(),
        item_url: item_url(&item.slug),
        slug: item.slug.clone(),
        name: item.name_en.clone(),
        russian_name: item.name_ru.clone(),
        quantity,
        platinum,
        price_source,
        price_updated_at,
        ducats: item.ducats,
        plat_per_100_ducats: ratio,
        vaulted: item.vaulted,
        confidence,
        recommendation: rec.to_string(),
    }
}

#[tauri::command]
pub fn inventory_list(db: State<'_, LocalDb>) -> Result<InventoryListResponse, String> {
    let rows = db.list_inventory()?;
    let catalog = db.list_catalog_items()?;
    let by_slug: HashMap<&str, &CatalogItem> =
        catalog.iter().map(|i| (i.slug.as_str(), i)).collect();

    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        let Some(cat) = by_slug.get(row.slug.as_str()) else {
            continue;
        };
        let resolved =
            resolve_cached_valuation_price(&db, &cat.slug, cat.max_rank, false, INV_ORDER_TTL_SECS);
        let (plat, src, updated_at) =
            if resolved.platinum.is_some() || resolved.price_updated_at.is_some() {
                (
                    resolved.platinum,
                    resolved.price_source,
                    resolved.price_updated_at,
                )
            } else if row.platinum.is_some() {
                (row.platinum, "cache".to_string(), Some(row.updated_at))
            } else {
                (None, "none".to_string(), None)
            };
        items.push(build_inventory_response_item(
            cat.name_en.clone(),
            cat,
            row.quantity,
            plat,
            src,
            updated_at,
            1.0,
            10,
            12.0,
        ));
    }

    Ok(InventoryListResponse {
        items,
        evaluated_at: now_unix(),
    })
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn inventory_evaluate(
    db: State<'_, LocalDb>,
    wfm: State<'_, Wfm>,
    queries: Vec<String>,
    live_fetch: Option<bool>,
    live_limit: Option<usize>,
    min_plat_to_sell: Option<i64>,
    min_plat_per_100_ducats: Option<f64>,
    persist: Option<bool>,
    replace: Option<bool>,
) -> Result<InventoryEvaluateResponse, String> {
    let fetch = live_fetch.unwrap_or(true);
    let max_live = live_limit.unwrap_or(8).clamp(0, MAX_INVENTORY_QUERIES);
    let min_plat = min_plat_to_sell.unwrap_or(10);
    let min_ratio = min_plat_per_100_ducats.unwrap_or(12.0);
    let should_persist = persist.unwrap_or(true);
    let should_replace = replace.unwrap_or(false);

    let catalog = db.list_catalog_items()?;
    let now = now_unix();

    let mut merged: BTreeMap<String, (String, CatalogItem, i64, f64)> = BTreeMap::new();
    let mut unmatched = Vec::new();

    for raw in queries.into_iter().take(MAX_INVENTORY_QUERIES) {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let (clean_query, qty) = extract_quantity(trimmed);
        match match_relic_item(&catalog, &clean_query, false) {
            Some((item, conf)) => {
                merged
                    .entry(item.slug.clone())
                    .and_modify(|e| {
                        e.2 += qty;
                        if conf > e.3 {
                            e.3 = conf;
                        }
                    })
                    .or_insert((trimmed.to_string(), item, qty, conf));
            }
            None => unmatched.push(trimmed.to_string()),
        }
    }

    if should_persist && should_replace {
        db.clear_inventory()?;
    }

    let mut items = Vec::with_capacity(merged.len());
    let mut live_used = 0usize;

    for (_, (query, item, qty, conf)) in merged {
        let allow_live = fetch && live_used < max_live;
        let (plat, src, price_updated_at) = if allow_live {
            let mut found_plat = None;
            let mut found_src = "none".to_string();
            if let Some((orders, o_src)) = get_or_fetch_orders(
                &db,
                &wfm,
                &item.slug,
                INV_ORDER_TTL_SECS,
                true,
                Priority::Normal,
            )
            .await
            {
                if o_src == "live" {
                    live_used += 1;
                }
                if let Some(ask) = min_ingame_sell_price(&orders, false) {
                    found_plat = Some(ask);
                    found_src = o_src.to_string();
                }
            }
            if found_plat.is_none() {
                if let Some(stats) = get_or_fetch_statistics(
                    &db,
                    &wfm,
                    &item.slug,
                    INV_STATS_TTL_SECS,
                    true,
                    Priority::Normal,
                )
                .await
                {
                    if let Some((median, _)) = stats_48h_median(&stats, item.max_rank) {
                        found_plat = Some((median.round() as i64).max(1));
                        found_src = "stats_48h".to_string();
                    } else {
                        found_src = "no_sellers".to_string();
                    }
                }
            }
            let resolved = resolve_cached_valuation_price(
                &db,
                &item.slug,
                item.max_rank,
                false,
                INV_ORDER_TTL_SECS,
            );
            (found_plat, found_src, resolved.price_updated_at)
        } else {
            let resolved = resolve_cached_valuation_price(
                &db,
                &item.slug,
                item.max_rank,
                false,
                INV_ORDER_TTL_SECS,
            );
            (
                resolved.platinum,
                resolved.price_source,
                resolved.price_updated_at,
            )
        };

        if should_persist {
            db.upsert_inventory_item(&item.slug, qty, plat, now)?;
        }

        items.push(build_inventory_response_item(
            query,
            &item,
            qty,
            plat,
            src,
            price_updated_at,
            conf,
            min_plat,
            min_ratio,
        ));
    }

    Ok(InventoryEvaluateResponse {
        items,
        unmatched,
        evaluated_at: now_unix(),
    })
}

#[tauri::command]
pub fn inventory_set_quantity(
    db: State<'_, LocalDb>,
    slug: String,
    quantity: i64,
) -> Result<bool, String> {
    db.set_inventory_quantity(slug.trim(), quantity, now_unix())
}

#[tauri::command]
pub fn inventory_delete(db: State<'_, LocalDb>, slug: String) -> Result<bool, String> {
    db.delete_inventory_item(slug.trim())
}

#[tauri::command]
pub fn inventory_clear(db: State<'_, LocalDb>) -> Result<InventoryClearResponse, String> {
    let removed = db.clear_inventory()?;
    Ok(InventoryClearResponse { ok: true, removed })
}

#[tauri::command]
pub async fn inventory_sets(
    app: AppHandle,
    db: State<'_, LocalDb>,
    queue: State<'_, WfmQueue>,
    force_refresh: Option<bool>,
) -> Result<Vec<PrimeSetResponse>, String> {
    let inv_rows = db.list_inventory()?;
    if inv_rows.is_empty() {
        return Ok(Vec::new());
    }

    let catalog = db.list_catalog_items()?;
    let by_id: HashMap<&str, &CatalogItem> = catalog.iter().map(|i| (i.id.as_str(), i)).collect();
    let by_slug: HashMap<String, &CatalogItem> =
        catalog.iter().map(|i| (i.slug.clone(), i)).collect();

    let owned_map: HashMap<String, i64> = inv_rows
        .iter()
        .map(|r| (r.slug.clone(), r.quantity))
        .collect();

    // Load cached prime set compositions.
    let mut sets: BTreeMap<String, BTreeMap<String, i64>> = BTreeMap::new();
    for row in db.list_prime_sets()? {
        if let Ok(parts) = serde_json::from_str::<BTreeMap<String, i64>>(&row.parts_json) {
            if !parts.is_empty() {
                sets.insert(row.set_slug, parts);
            }
        }
    }

    // Supplement with catalog `parts` metadata where already present.
    let now = now_unix();
    let mut missing_set_slugs = Vec::new();
    for root in &catalog {
        if !root.slug.contains("_prime_") || !root.slug.ends_with("_set") {
            continue;
        }
        if sets.contains_key(&root.slug) {
            continue;
        }
        if !root.parts.is_empty() {
            let mut req = BTreeMap::new();
            let mut complete = true;
            for pid in &root.parts {
                if pid == &root.id {
                    continue;
                }
                match by_id.get(pid.as_str()) {
                    Some(part_item) => {
                        req.insert(part_item.slug.clone(), part_item.quantity_in_set.max(1));
                    }
                    None => {
                        complete = false;
                        break;
                    }
                }
            }
            if complete && !req.is_empty() {
                if let Ok(json) = serde_json::to_string(&req) {
                    let _ = db.upsert_prime_set(&root.slug, &json, now);
                }
                sets.insert(root.slug.clone(), req);
                continue;
            }
        }
        missing_set_slugs.push(root.slug.clone());
    }

    // Collect price map from price_cache (with stats_48h fallback) + recent inventory platinum values.
    let mut slugs_needed: HashSet<String> = HashSet::new();
    for (set_slug, req) in &sets {
        let have: i64 = req
            .iter()
            .map(|(p, &n)| owned_map.get(p).copied().unwrap_or(0).min(n))
            .sum();
        let total: i64 = req.values().sum();
        if have > 0 && (total - have) <= 2 {
            slugs_needed.insert(set_slug.clone());
            for p in req.keys() {
                slugs_needed.insert(p.clone());
            }
        }
    }

    let mut prices: HashMap<String, CachedValuationPrice> = HashMap::new();
    let cutoff = now - BACKFILL_STALE_SECS;
    for row in &inv_rows {
        if row.updated_at >= cutoff {
            if let Some(plat) = row.platinum {
                if plat > 0 {
                    prices.insert(
                        row.slug.clone(),
                        CachedValuationPrice {
                            platinum: Some(plat),
                            price_source: "cache".to_string(),
                            price_updated_at: Some(row.updated_at),
                        },
                    );
                }
            }
        }
    }

    for slug in &slugs_needed {
        let max_rank = by_slug.get(slug.as_str()).map(|i| i.max_rank).unwrap_or(0);
        let resolved =
            resolve_cached_valuation_price(&db, slug, max_rank, false, INV_ORDER_TTL_SECS);
        if resolved.platinum.is_some() || resolved.price_updated_at.is_some() {
            prices.insert(slug.clone(), resolved);
        }
    }

    // Enqueue missing set compositions and missing/stale (>24h or forced) prices in WfmQueue.
    let mut queue_specs = Vec::with_capacity(missing_set_slugs.len() + slugs_needed.len());
    for set_slug in missing_set_slugs {
        queue_specs.push(QueueItemSpec {
            kind: "set".to_string(),
            slug: set_slug,
        });
    }
    for slug in slugs_needed {
        queue_specs.push(QueueItemSpec {
            kind: "orders_48h".to_string(),
            slug,
        });
    }
    if !queue_specs.is_empty() {
        let force = force_refresh.unwrap_or(false);
        let prio = if force {
            Priority::Normal
        } else {
            Priority::Low
        };
        let ttl = if force { 0 } else { BACKFILL_STALE_SECS };
        let _ = queue
            .enqueue_specs(&app, queue_specs, "sets", prio, None, ttl)
            .await;
    }

    let mut result = Vec::new();
    for (set_slug, req) in &sets {
        if let Some(row) = compute_prime_set_row(set_slug, req, &owned_map, &by_slug, &prices) {
            result.push(row);
        }
    }

    result.sort_by(|a, b| {
        (a.total - a.have)
            .cmp(&(b.total - b.have))
            .then_with(|| a.delta.is_none().cmp(&b.delta.is_none()))
            .then_with(|| b.delta.unwrap_or(0).cmp(&a.delta.unwrap_or(0)))
            .then_with(|| a.slug.cmp(&b.slug))
    });

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn priced(plat: i64) -> CachedValuationPrice {
        CachedValuationPrice {
            platinum: Some(plat),
            price_source: "cache".to_string(),
            price_updated_at: Some(1000),
        }
    }

    #[test]
    fn inventory_recommendation_thresholds() {
        assert_eq!(
            inventory_recommendation(None, 45, 10, 12.0),
            (None, "unknown")
        );
        assert_eq!(
            inventory_recommendation(Some(15), 100, 10, 12.0),
            (Some(15.0), "sell_plat")
        );
        assert_eq!(
            inventory_recommendation(Some(5), 100, 10, 12.0),
            (Some(5.0), "ducats")
        );
        assert_eq!(
            inventory_recommendation(Some(12), 100, 10, 15.0),
            (Some(12.0), "ducats")
        );
        assert_eq!(
            inventory_recommendation(Some(20), 0, 10, 12.0),
            (None, "sell_plat")
        );
    }

    #[test]
    fn compute_prime_set_delta_calculates_profit_and_filters_incomplete() {
        let mut req = BTreeMap::new();
        req.insert("ash_prime_blueprint".to_string(), 1);
        req.insert("ash_prime_chassis".to_string(), 1);
        req.insert("ash_prime_systems".to_string(), 1);

        let mut owned = HashMap::new();
        owned.insert("ash_prime_blueprint".to_string(), 1);
        owned.insert("ash_prime_chassis".to_string(), 1);

        let mut prices = HashMap::new();
        prices.insert("ash_prime_set".to_string(), priced(120));
        prices.insert("ash_prime_blueprint".to_string(), priced(30));
        prices.insert("ash_prime_chassis".to_string(), priced(20));
        prices.insert("ash_prime_systems".to_string(), priced(40));

        let by_slug = HashMap::new();
        let row = compute_prime_set_row("ash_prime_set", &req, &owned, &by_slug, &prices).unwrap();
        assert_eq!(row.have, 2);
        assert_eq!(row.total, 3);
        assert_eq!(row.separate, Some(50));
        assert_eq!(row.cost, Some(40));
        assert_eq!(row.price, Some(120));
        assert_eq!(row.delta, Some(30));

        // 0 owned parts => hidden
        assert!(
            compute_prime_set_row("ash_prime_set", &req, &HashMap::new(), &by_slug, &prices)
                .is_none()
        );
    }
}
