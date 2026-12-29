use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, State};

use crate::catalog::{
    get_or_fetch_orders, get_or_fetch_statistics, min_ingame_sell_price, now_unix, stats_48h_median,
};
use crate::db::LocalDb;
use crate::relics::{
    build_normalized_item_map, intact_chance, resolve_drop_item, StoredDropReward,
};
use crate::wfm::{Priority, Wfm};

const DAILY_CATALOG_JSON: &str = include_str!("daily_catalog.json");
const DAILY_STATS_TTL_SECS: i64 = 4 * 3600;
const VARZIA_TTL_SECS: i64 = 6 * 3600;
const AYA_ORDERS_TTL_SECS: i64 = 15 * 60;
const VARZIA_KV_KEY: &str = "varzia_rotation";

const PACK_WEIGHTS: &[(&str, [f64; 4])] = &[
    ("eidolon", [40.0, 35.0, 20.0, 5.0]),
    ("duviri", [0.0, 45.0, 50.0, 5.0]),
    ("cavia", [0.0, 45.0, 50.0, 5.0]),
    ("necralisk", [0.0, 0.0, 100.0, 0.0]),
    ("holdfasts", [0.0, 0.0, 100.0, 0.0]),
    ("hollvania", [0.0, 0.0, 95.0, 5.0]),
    ("ostron", [10.0, 30.0, 60.0, 0.0]),
    ("solaris", [15.0, 15.0, 70.0, 0.0]),
    ("steel", [0.0, 0.0, 100.0, 0.0]),
];

const TIER_NAMES: [&str; 4] = ["common", "uncommon", "rare", "legendary"];

#[derive(Debug, Deserialize)]
struct DailyCatalog {
    standing: BTreeMap<String, Value>,
    collections: BTreeMap<String, BTreeMap<String, Vec<String>>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VarziaRotation {
    pub refs: Vec<String>,
    pub expires: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StandingOffer {
    pub slug: String,
    pub label: String,
    pub factions: Vec<String>,
    pub cost: i64,
    pub price: f64,
    pub volume: i64,
    pub value: f64,
    pub image_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArcanePack {
    pub key: String,
    pub ev: Option<f64>,
    pub coverage: f64,
    pub image_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AyaDrop {
    pub label: String,
    pub price: Option<i64>,
    pub image_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AyaRelic {
    pub slug: String,
    pub label: String,
    pub price: Option<i64>,
    pub ev: Option<f64>,
    pub drops: Vec<AyaDrop>,
    pub image_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyResponse {
    pub standing: Vec<StandingOffer>,
    pub packs: Vec<ArcanePack>,
    pub aya: Vec<AyaRelic>,
}

#[derive(Debug, Clone, Serialize)]
struct DailyProgressPayload {
    done: usize,
    total: usize,
}

fn load_catalog() -> DailyCatalog {
    serde_json::from_str(DAILY_CATALOG_JSON).expect("embedded daily_catalog.json must be valid")
}

fn parse_standing_entry(value: &Value) -> Option<(i64, Vec<String>)> {
    let arr = value.as_array()?;
    let cost = arr.first()?.as_i64()?;
    let factions: Vec<String> = arr
        .iter()
        .skip(1)
        .filter_map(|v| v.as_str().map(|s| s.to_string()))
        .collect();
    if cost <= 0 {
        return None;
    }
    Some((cost, factions))
}

pub fn read_varzia_rotation(world: &Value, now: i64) -> VarziaRotation {
    let Some(traders) = world.get("PrimeVaultTraders").and_then(|v| v.as_array()) else {
        return VarziaRotation {
            refs: Vec::new(),
            expires: 0,
        };
    };

    for trader in traders {
        let start = trader
            .get("Activation")
            .and_then(|a| a.get("$date"))
            .and_then(|d| d.get("$numberLong"))
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<i64>().ok())
            .map(|ms| ms / 1000)
            .unwrap_or(0);
        let end = trader
            .get("Expiry")
            .and_then(|a| a.get("$date"))
            .and_then(|d| d.get("$numberLong"))
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<i64>().ok())
            .map(|ms| ms / 1000)
            .unwrap_or(0);

        if start <= now && now < end {
            let refs = trader
                .get("Manifest")
                .and_then(|v| v.as_array())
                .map(|manifest| {
                    manifest
                        .iter()
                        .filter(|row| row.get("RegularPrice").and_then(|v| v.as_i64()) == Some(1))
                        .filter_map(|row| row.get("ItemType").and_then(|v| v.as_str()))
                        .filter(|item_type| item_type.contains("/Projections/"))
                        .map(|item_type| {
                            item_type
                                .replace("/StoreItems/", "/")
                                .strip_suffix("Bronze")
                                .unwrap_or(item_type)
                                .to_string()
                        })
                        .collect()
                })
                .unwrap_or_default();
            return VarziaRotation { refs, expires: end };
        }
    }

    VarziaRotation {
        refs: Vec::new(),
        expires: 0,
    }
}

pub fn compute_pack_ev(
    tiers: &BTreeMap<String, Vec<String>>,
    weights: [f64; 4],
    prices: &HashMap<String, f64>,
) -> (Option<f64>, f64) {
    let mut value = 0.0;
    let mut coverage = 0.0;
    for (tier_name, weight) in TIER_NAMES.iter().zip(weights.iter()) {
        let Some(members) = tiers.get(*tier_name) else {
            continue;
        };
        if members.is_empty() || *weight <= 0.0 {
            continue;
        }
        let share = weight / members.len() as f64;
        for slug in members {
            if let Some(&price) = prices.get(slug) {
                coverage += share;
                value += price * share;
            }
        }
    }
    let ev = if coverage > 0.0 {
        Some(((3.0 * value / 100.0) * 100.0).round() / 100.0)
    } else {
        None
    };
    (ev, (coverage * 10.0).round() / 10.0)
}

async fn get_varzia_rotation(db: &LocalDb, wfm: &Wfm, force: bool, now: i64) -> VarziaRotation {
    if !force {
        if let Ok(Some((json_str, updated_at))) = db.get_kv(VARZIA_KV_KEY) {
            if let Ok(rot) = serde_json::from_str::<VarziaRotation>(&json_str) {
                if rot.expires > now && now - updated_at < VARZIA_TTL_SECS {
                    return rot;
                }
            }
        }
    }
    if let Ok(world) = wfm.fetch_world_state().await {
        let rot = read_varzia_rotation(&world, now);
        if let Ok(encoded) = serde_json::to_string(&rot) {
            let _ = db.set_kv(VARZIA_KV_KEY, &encoded, now);
        }
        return rot;
    }
    db.get_kv(VARZIA_KV_KEY)
        .ok()
        .flatten()
        .and_then(|(s, _)| serde_json::from_str(&s).ok())
        .unwrap_or(VarziaRotation {
            refs: Vec::new(),
            expires: 0,
        })
}

#[tauri::command]
pub async fn daily_compute(
    app: AppHandle,
    db: State<'_, LocalDb>,
    wfm: State<'_, Wfm>,
    factions: Vec<String>,
    refresh: Option<bool>,
) -> Result<DailyResponse, String> {
    let should_refresh = refresh.unwrap_or(false);
    let now = now_unix();
    let daily_cat = load_catalog();
    let catalog = db.list_catalog_items()?;
    let by_slug: HashMap<&str, _> = catalog.iter().map(|i| (i.slug.as_str(), i)).collect();
    let faction_filter: HashSet<String> = factions
        .into_iter()
        .map(|f| f.trim().to_uppercase())
        .filter(|f| !f.is_empty())
        .collect();

    let standing_entries: Vec<(String, i64, Vec<String>)> = daily_cat
        .standing
        .iter()
        .filter_map(|(slug, val)| {
            let (cost, fs) = parse_standing_entry(val)?;
            if !faction_filter.is_empty() && !fs.iter().any(|f| faction_filter.contains(f)) {
                return None;
            }
            Some((slug.clone(), cost, fs))
        })
        .collect();

    let mut total_tasks = standing_entries.len();
    for (pack_key, _) in PACK_WEIGHTS {
        if let Some(tiers) = daily_cat.collections.get(*pack_key) {
            total_tasks += tiers.values().map(|v| v.len()).sum::<usize>();
        }
    }

    let mut done = 0usize;
    let emit_progress = |done: usize, total: usize| {
        if should_refresh && total > 0 {
            let _ = app.emit_to("main", "daily-progress", DailyProgressPayload { done, total });
        }
    };

    let mut standing = Vec::new();
    for (slug, cost, fs) in standing_entries {
        if let Some(item) = by_slug.get(slug.as_str()) {
            let stats = get_or_fetch_statistics(
                &db,
                &wfm,
                &slug,
                DAILY_STATS_TTL_SECS,
                should_refresh,
                Priority::Normal,
            )
            .await;
            if let Some(s) = stats {
                if let Some((price, volume)) = stats_48h_median(&s, item.max_rank) {
                    let label = if item.name_ru.is_empty() {
                        item.name_en.clone()
                    } else {
                        item.name_ru.clone()
                    };
                    let value = ((price * 25_000.0 / cost as f64) * 100.0).round() / 100.0;
                    standing.push(StandingOffer {
                        slug,
                        label,
                        factions: fs,
                        cost,
                        price,
                        volume,
                        value,
                        image_url: item.image_url.clone(),
                    });
                }
            }
        }
        done += 1;
        if done.is_multiple_of(5) || done == total_tasks {
            emit_progress(done, total_tasks);
        }
    }
    standing.sort_by(|a, b| b.value.total_cmp(&a.value));

    let mut packs = Vec::with_capacity(PACK_WEIGHTS.len());
    for (key, weights) in PACK_WEIGHTS {
        let Some(tiers) = daily_cat.collections.get(*key) else {
            continue;
        };
        let mut pack_image = String::new();
        for tier_name in ["legendary", "rare", "uncommon", "common"] {
            if let Some(members) = tiers.get(tier_name) {
                for slug in members {
                    if pack_image.is_empty() {
                        if let Some(it) = by_slug.get(slug.as_str()) {
                            if !it.image_url.is_empty() {
                                pack_image = it.image_url.clone();
                            }
                        }
                    }
                }
            }
        }

        let mut prices = HashMap::new();
        for members in tiers.values() {
            for slug in members {
                if let Some(item) = by_slug.get(slug.as_str()) {
                    let stats = get_or_fetch_statistics(
                        &db,
                        &wfm,
                        slug,
                        DAILY_STATS_TTL_SECS,
                        should_refresh,
                        Priority::Normal,
                    )
                    .await;
                    if let Some(s) = stats {
                        if let Some((price, _)) = stats_48h_median(&s, item.max_rank) {
                            prices.insert(slug.clone(), price);
                        }
                    }
                }
                done += 1;
                if done.is_multiple_of(5) || done == total_tasks {
                    emit_progress(done, total_tasks);
                }
            }
        }

        let (ev, coverage) = compute_pack_ev(tiers, *weights, &prices);
        packs.push(ArcanePack {
            key: (*key).to_string(),
            ev,
            coverage,
            image_url: pack_image,
        });
    }
    packs.sort_by(|a, b| b.ev.unwrap_or(0.0).total_cmp(&a.ev.unwrap_or(0.0)));

    // Aya (Prime Resurgence / Varzia)
    let mut aya = Vec::new();
    let rotation = get_varzia_rotation(&db, &wfm, should_refresh, now).await;
    if rotation.expires > now && !rotation.refs.is_empty() {
        let norm_map = build_normalized_item_map(&catalog);
        let drops_map: HashMap<String, Vec<StoredDropReward>> = db
            .list_relic_drops()?
            .into_iter()
            .filter_map(|r| {
                let parsed = serde_json::from_str::<Vec<StoredDropReward>>(&r.rewards_json).ok()?;
                Some((r.slug, parsed))
            })
            .collect();

        for relic in &catalog {
            if relic.game_ref.is_empty() || !rotation.refs.contains(&relic.game_ref) {
                continue;
            }
            let rewards = drops_map.get(&relic.slug).cloned().unwrap_or_default();
            let mut value = 0.0;
            let mut complete = rewards.len() == 6;
            let mut drops = Vec::with_capacity(rewards.len());

            for reward in rewards {
                let (item_opt, is_forma) = resolve_drop_item(&catalog, &norm_map, &reward.item_name);
                let price = if is_forma {
                    Some(0)
                } else if let Some(it) = item_opt {
                    get_or_fetch_orders(
                        &db,
                        &wfm,
                        &it.slug,
                        AYA_ORDERS_TTL_SECS,
                        should_refresh,
                        Priority::Normal,
                    )
                    .await
                    .and_then(|(orders, _)| min_ingame_sell_price(&orders, false))
                } else {
                    None
                };
                match price {
                    Some(p) => value += p as f64 * intact_chance(&reward.rarity),
                    None => complete = false,
                }
                drops.push(AyaDrop {
                    label: reward.item_name,
                    price,
                    image_url: item_opt.map(|i| i.image_url.clone()).unwrap_or_default(),
                });
            }

            let relic_price = get_or_fetch_orders(
                &db,
                &wfm,
                &relic.slug,
                AYA_ORDERS_TTL_SECS,
                should_refresh,
                Priority::Normal,
            )
            .await
            .and_then(|(orders, _)| min_ingame_sell_price(&orders, true));

            let label = if relic.name_ru.is_empty() {
                relic.name_en.clone()
            } else {
                relic.name_ru.clone()
            };
            aya.push(AyaRelic {
                slug: relic.slug.clone(),
                label,
                price: relic_price,
                ev: if complete {
                    Some((value * 100.0).round() / 100.0)
                } else {
                    None
                },
                drops,
                image_url: relic.image_url.clone(),
            });
        }
    }

    Ok(DailyResponse {
        standing,
        packs,
        aya,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn embedded_daily_catalog_parses_cleanly() {
        let cat = load_catalog();
        assert!(!cat.standing.is_empty());
        assert!(cat.collections.contains_key("eidolon"));
        assert!(cat.collections.contains_key("cavia"));
    }

    #[test]
    fn read_varzia_rotation_extracts_active_relic_refs() {
        let world = json!({
            "PrimeVaultTraders": [
                {
                    "Activation": {"$date": {"$numberLong": "1000000"}},
                    "Expiry": {"$date": {"$numberLong": "5000000"}},
                    "Manifest": [
                        {
                            "RegularPrice": 1,
                            "ItemType": "/Lotus/StoreItems/Types/Game/Projections/T1VoidProjectionAshVaultABronze"
                        },
                        {
                            "RegularPrice": 2,
                            "ItemType": "/Lotus/StoreItems/Types/Game/Projections/Ignored"
                        }
                    ]
                }
            ]
        });
        let rot = read_varzia_rotation(&world, 2000);
        assert_eq!(rot.expires, 5000);
        assert_eq!(
            rot.refs,
            vec!["/Lotus/Types/Game/Projections/T1VoidProjectionAshVaultA"]
        );

        // Expired trader returns empty
        let expired = read_varzia_rotation(&world, 6000);
        assert_eq!(expired.expires, 0);
        assert!(expired.refs.is_empty());
    }

    #[test]
    fn compute_pack_ev_calculates_three_rolls_and_coverage() {
        let mut tiers = BTreeMap::new();
        tiers.insert("rare".to_string(), vec!["a".to_string(), "b".to_string()]);
        tiers.insert("legendary".to_string(), vec!["c".to_string()]);
        let mut prices = HashMap::new();
        prices.insert("a".to_string(), 10.0);
        prices.insert("b".to_string(), 30.0);
        prices.insert("c".to_string(), 100.0);
        // 50% rare (avg 20), 50% legendary (100) => per roll 60, 3 rolls => 180
        let (ev, cov) = compute_pack_ev(&tiers, [0.0, 0.0, 50.0, 50.0], &prices);
        assert_eq!(cov, 100.0);
        assert_eq!(ev, Some(180.0));
    }
}
