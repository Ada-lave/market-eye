use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::State;

use crate::catalog::{
    get_or_fetch_orders, get_or_fetch_statistics, item_url, min_ingame_sell_price, now_unix,
    resolve_cached_valuation_price, stats_48h_median,
};
use crate::db::{CatalogItem, LocalDb, RelicDropRow};
use crate::matcher::{is_forma_query, match_relic_item, normalize_relic_text};
use crate::wfm::{Priority, Wfm};

const DROP_TABLE_TTL_SECS: i64 = 24 * 3600;
const DROP_TABLE_SYNC_KEY: &str = "relic_drops_synced_at";
const RELIC_ORDER_TTL_SECS: i64 = 10 * 60;
const RELIC_STATS_TTL_SECS: i64 = 60 * 60;
const MAX_USER_RELIC_QUERIES: usize = 120;

const PRIME_TIERS: &[&str] = &["Lith", "Meso", "Neo", "Axi"];

pub const INTACT_CHANCE_COMMON: f64 = 0.2533;
pub const INTACT_CHANCE_UNCOMMON: f64 = 0.11;
pub const INTACT_CHANCE_RARE: f64 = 0.02;

pub const RADIANT_CHANCE_COMMON: f64 = 0.1667;
pub const RADIANT_CHANCE_UNCOMMON: f64 = 0.20;
pub const RADIANT_CHANCE_RARE: f64 = 0.10;

pub fn intact_chance(rarity: &str) -> f64 {
    match rarity {
        "common" => INTACT_CHANCE_COMMON,
        "uncommon" => INTACT_CHANCE_UNCOMMON,
        "rare" => INTACT_CHANCE_RARE,
        _ => 0.0,
    }
}

pub fn radiant_chance(rarity: &str) -> f64 {
    match rarity {
        "common" => RADIANT_CHANCE_COMMON,
        "uncommon" => RADIANT_CHANCE_UNCOMMON,
        "rare" => RADIANT_CHANCE_RARE,
        _ => 0.0,
    }
}

fn tier_ru(tier: &str) -> &'static str {
    match tier {
        "Lith" => "Лит",
        "Meso" => "Мезо",
        "Neo" => "Нео",
        "Axi" => "Акси",
        _ => "",
    }
}

fn rarity_order(rarity: &str) -> u8 {
    match rarity {
        "rare" => 0,
        "uncommon" => 1,
        "common" => 2,
        _ => 9,
    }
}

pub fn rarity_from_intact_chance(chance: f64) -> &'static str {
    if chance >= 20.0 {
        "common"
    } else if chance >= 5.0 {
        "uncommon"
    } else {
        "rare"
    }
}

pub fn relic_slug(tier: &str, code: &str) -> String {
    format!("{}_{}_relic", tier.to_lowercase(), code.to_lowercase())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StoredDropReward {
    pub item_name: String,
    pub rarity: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ParsedRelicDrop {
    pub slug: String,
    pub tier: String,
    pub code: String,
    pub name: String,
    pub rewards: Vec<StoredDropReward>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InventoryClearResponse {
    pub ok: bool,
    pub removed: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelicRewardResponse {
    pub query: String,
    pub matched: bool,
    pub is_forma: bool,
    pub slug: String,
    pub name: String,
    pub russian_name: String,
    pub item_url: String,
    pub platinum: Option<i64>,
    pub price_source: String,
    pub ducats: i64,
    pub plat_per_100_ducats: Option<f64>,
    pub vaulted: bool,
    pub confidence: f64,
    pub best_platinum: bool,
    pub best_ducats: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelicEvaluateResponse {
    pub rewards: Vec<RelicRewardResponse>,
    pub evaluated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelicSearchItemResponse {
    pub slug: String,
    pub name: String,
    pub russian_name: String,
    pub ducats: i64,
    pub vaulted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserRelicDropResponse {
    pub slug: String,
    pub name: String,
    pub russian_name: String,
    pub item_url: String,
    pub rarity: String,
    pub intact_chance: f64,
    pub radiant_chance: f64,
    pub is_forma: bool,
    pub platinum: Option<i64>,
    pub price_source: String,
    pub price_updated_at: Option<i64>,
    pub ducats: i64,
    pub vaulted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserRelicResponse {
    pub slug: String,
    pub tier: String,
    pub code: String,
    pub name: String,
    pub russian_name: String,
    pub item_url: String,
    pub vaulted: bool,
    pub sealed_plat: Option<i64>,
    pub sealed_source: String,
    pub sealed_updated_at: Option<i64>,
    pub ev_intact: Option<f64>,
    pub ev_radiant: Option<f64>,
    pub max_drop_plat: Option<i64>,
    pub recommendation: String,
    pub rewards: Vec<UserRelicDropResponse>,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserRelicListResponse {
    pub relics: Vec<UserRelicResponse>,
    pub evaluated_at: i64,
    pub drop_tables_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserRelicSearchItemResponse {
    pub slug: String,
    pub tier: String,
    pub code: String,
    pub name: String,
    pub russian_name: String,
    pub vaulted: bool,
    pub has_drops: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserRelicEvaluateResponse {
    pub relics: Vec<UserRelicResponse>,
    pub unmatched: Vec<String>,
    pub evaluated_at: i64,
}

pub fn parse_relics_drop_payload(payload: &Value) -> Vec<ParsedRelicDrop> {
    let Some(raw_relics) = payload.get("relics").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut by_slug: BTreeMap<String, ParsedRelicDrop> = BTreeMap::new();

    for entry in raw_relics {
        let tier = entry
            .get("tier")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let code = entry
            .get("relicName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_uppercase();
        let state = entry
            .get("state")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if !PRIME_TIERS.contains(&tier) || code.is_empty() || state != "Intact" {
            continue;
        }
        let slug = relic_slug(tier, &code);
        if by_slug.contains_key(&slug) {
            continue;
        }
        let Some(raw_rewards) = entry.get("rewards").and_then(|v| v.as_array()) else {
            continue;
        };
        let mut rewards = Vec::new();
        for reward in raw_rewards {
            let item_name = reward
                .get("itemName")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if item_name.is_empty() {
                continue;
            }
            let chance = reward.get("chance").and_then(|v| v.as_f64()).unwrap_or(0.0);
            rewards.push(StoredDropReward {
                item_name: item_name.to_string(),
                rarity: rarity_from_intact_chance(chance).to_string(),
            });
        }
        if rewards.is_empty() {
            continue;
        }
        rewards.sort_by(|a, b| {
            rarity_order(&a.rarity)
                .cmp(&rarity_order(&b.rarity))
                .then_with(|| a.item_name.cmp(&b.item_name))
        });
        by_slug.insert(
            slug.clone(),
            ParsedRelicDrop {
                slug,
                tier: tier.to_string(),
                code: code.clone(),
                name: format!("{tier} {code} Relic"),
                rewards,
            },
        );
    }

    by_slug.into_values().collect()
}

pub async fn ensure_relic_drops(db: &LocalDb, wfm: &Wfm, force: bool) -> Result<usize, String> {
    let now = now_unix();
    let existing_count = db.list_relic_drops()?.len();
    if !force && existing_count > 0 {
        if let Some((_, updated_at)) = db.get_kv(DROP_TABLE_SYNC_KEY)? {
            if now - updated_at < DROP_TABLE_TTL_SECS {
                return Ok(existing_count);
            }
        }
    }

    match wfm.fetch_relic_drop_tables().await {
        Ok(payload) => {
            let parsed = parse_relics_drop_payload(&payload);
            if parsed.is_empty() {
                return Ok(existing_count);
            }
            let rows: Vec<RelicDropRow> = parsed
                .into_iter()
                .filter_map(|p| {
                    let rewards_json = serde_json::to_string(&p.rewards).ok()?;
                    Some(RelicDropRow {
                        slug: p.slug,
                        rewards_json,
                        updated_at: now,
                    })
                })
                .collect();
            let count = db.upsert_relic_drops(&rows)?;
            db.set_kv(DROP_TABLE_SYNC_KEY, &count.to_string(), now)?;
            Ok(count)
        }
        Err(_) => Ok(existing_count),
    }
}

fn code_letter_fix(ch: char) -> char {
    match ch {
        'А' => 'A',
        'В' => 'B',
        'С' => 'C',
        'Е' => 'E',
        'Н' => 'H',
        'К' => 'K',
        'М' => 'M',
        'О' => 'O',
        'Р' => 'P',
        'Т' => 'T',
        'Х' => 'X',
        'У' => 'Y',
        _ => ch,
    }
}

fn code_digit_fix(ch: char) -> char {
    match ch {
        'O' | 'О' | 'o' | 'о' => '0',
        'I' | 'l' | 'І' => '1',
        _ => ch,
    }
}

fn match_tier_alias(token: &str) -> Option<&'static str> {
    match token {
        "lith" | "лит" => Some("Lith"),
        "meso" | "мезо" => Some("Meso"),
        "neo" | "нео" => Some("Neo"),
        "axi" | "акси" => Some("Axi"),
        _ => None,
    }
}

pub fn parse_relic_query(raw: &str) -> Option<(String, String)> {
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }

    // Direct WFM slug: lith_a1_relic
    let lower = text.to_lowercase();
    let parts: Vec<&str> = lower.split('_').collect();
    if parts.len() == 3 && parts[2] == "relic" {
        if let Some(tier) = match_tier_alias(parts[0]) {
            let code = parts[1].to_uppercase();
            let mut chars = code.chars();
            if let Some(first) = chars.next() {
                let digits = chars.as_str();
                if first.is_ascii_uppercase()
                    && (1..=2).contains(&digits.len())
                    && digits.chars().all(|c| c.is_ascii_digit())
                {
                    return Some((tier.to_string(), code));
                }
            }
        }
    }

    // Free text with optional separators: "Лит A1", "Axi: S15", "Neo-O1", "Мезо А 1"
    let cleaned: String = text
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let tokens: Vec<&str> = cleaned.split_whitespace().collect();
    for (idx, tok) in tokens.iter().enumerate() {
        let tok_lower = tok.to_lowercase();
        let Some(tier) = match_tier_alias(&tok_lower) else {
            continue;
        };
        if idx + 1 >= tokens.len() {
            continue;
        }
        let mut combined = tokens[idx + 1].to_string();
        if combined.chars().count() == 1 && idx + 2 < tokens.len() {
            combined.push_str(tokens[idx + 2]);
        }
        let mut chars = combined.chars();
        let Some(raw_letter) = chars.next() else {
            continue;
        };
        let letter = raw_letter
            .to_uppercase()
            .next()
            .map(code_letter_fix)
            .unwrap_or(raw_letter);
        let digits: String = chars.map(code_digit_fix).collect();
        if letter.is_ascii_uppercase()
            && (1..=2).contains(&digits.len())
            && digits.chars().all(|c| c.is_ascii_digit())
        {
            return Some((tier.to_string(), format!("{letter}{digits}")));
        }
    }

    None
}

pub fn tier_code_from_slug(slug: &str) -> Option<(String, String)> {
    parse_relic_query(slug)
}

pub fn build_normalized_item_map(items: &[CatalogItem]) -> HashMap<String, &CatalogItem> {
    let mut map = HashMap::with_capacity(items.len() * 2);
    for item in items {
        let en = normalize_relic_text(&item.name_en);
        if !en.is_empty() {
            map.entry(en).or_insert(item);
        }
        if !item.name_ru.is_empty() {
            let ru = normalize_relic_text(&item.name_ru);
            if !ru.is_empty() {
                map.entry(ru).or_insert(item);
            }
        }
    }
    map
}

pub fn resolve_drop_item<'a>(
    items: &'a [CatalogItem],
    norm_map: &HashMap<String, &'a CatalogItem>,
    item_name: &str,
) -> (Option<&'a CatalogItem>, bool) {
    let norm = normalize_relic_text(item_name);
    if is_forma_query(&norm) {
        return (None, true);
    }
    if let Some(&hit) = norm_map.get(&norm) {
        return (Some(hit), false);
    }
    let bp_stripped = norm
        .split_whitespace()
        .filter(|t| *t != "blueprint" && *t != "bp")
        .collect::<Vec<_>>()
        .join(" ");
    if !bp_stripped.is_empty() {
        if let Some(&hit) = norm_map.get(&bp_stripped) {
            return (Some(hit), false);
        }
    }
    if let Some((matched, conf)) = match_relic_item(items, item_name, false) {
        if conf >= 0.78 {
            if let Some(found) = items.iter().find(|i| i.slug == matched.slug) {
                return (Some(found), false);
            }
        }
    }
    (None, false)
}

pub fn recommend_relic(
    sealed_plat: Option<i64>,
    ev_intact: Option<f64>,
    ev_radiant: Option<f64>,
) -> &'static str {
    let Some(ev_i) = ev_intact else {
        return "unknown";
    };
    let ev_r = ev_radiant.unwrap_or(ev_i);
    let sealed = sealed_plat.unwrap_or(0) as f64;
    if sealed > 0.0 && sealed >= ev_i.max(ev_r) * 1.1 {
        "sell_sealed"
    } else if ev_r > ev_i + 2.0 && ev_r >= sealed {
        "refine_radiant"
    } else {
        "open_intact"
    }
}

pub fn compute_ev(rewards: &[UserRelicDropResponse]) -> (Option<f64>, Option<f64>, Option<i64>) {
    if rewards.is_empty() {
        return (None, None, None);
    }
    let mut ev_intact = 0.0;
    let mut ev_radiant = 0.0;
    let mut max_drop: Option<i64> = None;
    let mut all_priced = true;

    for r in rewards {
        let Some(plat) = r.platinum else {
            all_priced = false;
            continue;
        };
        ev_intact += plat as f64 * r.intact_chance;
        ev_radiant += plat as f64 * r.radiant_chance;
        max_drop = Some(max_drop.map_or(plat, |m| m.max(plat)));
    }

    if all_priced {
        (
            Some((ev_intact * 100.0).round() / 100.0),
            Some((ev_radiant * 100.0).round() / 100.0),
            max_drop,
        )
    } else {
        (None, None, max_drop)
    }
}

async fn resolve_platinum_price(
    db: &LocalDb,
    wfm: &Wfm,
    item: &CatalogItem,
    intact_only: bool,
    live_fetch: bool,
    priority: Priority,
) -> (Option<i64>, String, Option<i64>) {
    if !live_fetch {
        let info = resolve_cached_valuation_price(
            db,
            &item.slug,
            item.max_rank,
            intact_only,
            RELIC_ORDER_TTL_SECS,
        );
        return (info.platinum, info.price_source, info.price_updated_at);
    }

    if let Some((orders, src)) =
        get_or_fetch_orders(db, wfm, &item.slug, RELIC_ORDER_TTL_SECS, true, priority).await
    {
        if let Some(ask) = min_ingame_sell_price(&orders, intact_only) {
            let info = resolve_cached_valuation_price(
                db,
                &item.slug,
                item.max_rank,
                intact_only,
                RELIC_ORDER_TTL_SECS,
            );
            return (Some(ask), src.to_string(), info.price_updated_at);
        }
    }
    if let Some(stats) =
        get_or_fetch_statistics(db, wfm, &item.slug, RELIC_STATS_TTL_SECS, true, priority).await
    {
        let info = resolve_cached_valuation_price(
            db,
            &item.slug,
            item.max_rank,
            intact_only,
            RELIC_ORDER_TTL_SECS,
        );
        if let Some((median, _)) = stats_48h_median(&stats, item.max_rank) {
            return (
                Some((median.round() as i64).max(1)),
                "stats_48h".to_string(),
                info.price_updated_at,
            );
        }
        return (None, "no_sellers".to_string(), info.price_updated_at);
    }
    let info = resolve_cached_valuation_price(
        db,
        &item.slug,
        item.max_rank,
        intact_only,
        RELIC_ORDER_TTL_SECS,
    );
    (info.platinum, info.price_source, info.price_updated_at)
}

async fn evaluate_one_user_relic(
    db: &LocalDb,
    wfm: &Wfm,
    catalog: &[CatalogItem],
    norm_map: &HashMap<String, &CatalogItem>,
    slug: &str,
    live_fetch: bool,
) -> Option<UserRelicResponse> {
    let drop_row = db.get_relic_drops(slug).ok().flatten()?;
    let stored_rewards: Vec<StoredDropReward> =
        serde_json::from_str(&drop_row.rewards_json).ok()?;
    let (tier, code) = tier_code_from_slug(slug)?;
    let relic_item = catalog.iter().find(|i| i.slug == slug);

    let (sealed_plat, sealed_source, sealed_updated_at) = if let Some(item) = relic_item {
        resolve_platinum_price(db, wfm, item, true, live_fetch, Priority::Normal).await
    } else {
        (None, "none".to_string(), None)
    };

    let mut rewards = Vec::with_capacity(stored_rewards.len());
    for sr in stored_rewards {
        let (item_opt, is_forma) = resolve_drop_item(catalog, norm_map, &sr.item_name);
        let (plat, price_source, price_updated_at) = if is_forma {
            (Some(0), "forma".to_string(), Some(now_unix()))
        } else if let Some(it) = item_opt {
            resolve_platinum_price(db, wfm, it, false, live_fetch, Priority::Normal).await
        } else {
            (None, "none".to_string(), None)
        };

        rewards.push(UserRelicDropResponse {
            slug: item_opt.map(|i| i.slug.clone()).unwrap_or_default(),
            name: item_opt
                .map(|i| i.name_en.clone())
                .unwrap_or_else(|| sr.item_name.clone()),
            russian_name: item_opt
                .map(|i| {
                    if i.name_ru.is_empty() {
                        i.name_en.clone()
                    } else {
                        i.name_ru.clone()
                    }
                })
                .unwrap_or_else(|| sr.item_name.clone()),
            item_url: item_opt.map(|i| item_url(&i.slug)).unwrap_or_default(),
            rarity: sr.rarity.clone(),
            intact_chance: intact_chance(&sr.rarity),
            radiant_chance: radiant_chance(&sr.rarity),
            is_forma,
            platinum: plat,
            price_source,
            price_updated_at,
            ducats: item_opt.map(|i| i.ducats).unwrap_or(0),
            vaulted: item_opt.map(|i| i.vaulted).unwrap_or(false),
        });
    }

    let (ev_intact, ev_radiant, max_drop_plat) = compute_ev(&rewards);
    let recommendation = recommend_relic(sealed_plat, ev_intact, ev_radiant).to_string();

    Some(UserRelicResponse {
        slug: slug.to_string(),
        name: relic_item
            .map(|i| i.name_en.clone())
            .unwrap_or_else(|| format!("{tier} {code} Relic")),
        russian_name: relic_item
            .filter(|i| !i.name_ru.is_empty())
            .map(|i| i.name_ru.clone())
            .unwrap_or_else(|| format!("Реликвия {} {code}", tier_ru(&tier))),
        item_url: item_url(slug),
        vaulted: relic_item.map(|i| i.vaulted).unwrap_or(false),
        tier,
        code,
        sealed_plat,
        sealed_source,
        sealed_updated_at,
        ev_intact,
        ev_radiant,
        max_drop_plat,
        recommendation,
        rewards,
        updated_at: now_unix(),
    })
}

#[tauri::command]
pub async fn relics_evaluate(
    db: State<'_, LocalDb>,
    wfm: State<'_, Wfm>,
    queries: Vec<String>,
    live_fetch: Option<bool>,
) -> Result<RelicEvaluateResponse, String> {
    let fetch = live_fetch.unwrap_or(true);
    let catalog = db.list_catalog_items()?;
    let mut rewards = Vec::with_capacity(queries.len());

    for raw in queries.into_iter().take(12) {
        let query = raw.trim().to_string();
        if query.is_empty() {
            continue;
        }
        let norm = normalize_relic_text(&query);
        if is_forma_query(&norm) {
            rewards.push(RelicRewardResponse {
                query,
                matched: true,
                is_forma: true,
                slug: "forma_blueprint".to_string(),
                name: "Forma Blueprint".to_string(),
                russian_name: "Форма: Чертёж".to_string(),
                item_url: String::new(),
                platinum: Some(0),
                price_source: "forma".to_string(),
                ducats: 0,
                plat_per_100_ducats: None,
                vaulted: false,
                confidence: 1.0,
                best_platinum: false,
                best_ducats: false,
            });
            continue;
        }

        let Some((item, confidence)) = match_relic_item(&catalog, &query, false) else {
            rewards.push(RelicRewardResponse {
                query,
                matched: false,
                is_forma: false,
                slug: String::new(),
                name: String::new(),
                russian_name: String::new(),
                item_url: String::new(),
                platinum: None,
                price_source: "none".to_string(),
                ducats: 0,
                plat_per_100_ducats: None,
                vaulted: false,
                confidence: 0.0,
                best_platinum: false,
                best_ducats: false,
            });
            continue;
        };

        let (platinum, price_source, _) =
            resolve_platinum_price(&db, &wfm, &item, false, fetch, Priority::High).await;
        let plat_per_100 = platinum.and_then(|p| {
            if item.ducats > 0 {
                Some(((p as f64 * 100.0 / item.ducats as f64) * 10.0).round() / 10.0)
            } else {
                None
            }
        });

        rewards.push(RelicRewardResponse {
            query,
            matched: true,
            is_forma: false,
            item_url: item_url(&item.slug),
            slug: item.slug,
            name: item.name_en,
            russian_name: item.name_ru,
            platinum,
            price_source,
            ducats: item.ducats,
            plat_per_100_ducats: plat_per_100,
            vaulted: item.vaulted,
            confidence,
            best_platinum: false,
            best_ducats: false,
        });
    }

    let max_plat = rewards
        .iter()
        .filter(|r| r.matched && !r.is_forma)
        .filter_map(|r| r.platinum)
        .max()
        .unwrap_or(0);
    let max_ducats = rewards
        .iter()
        .filter(|r| r.matched && !r.is_forma)
        .map(|r| r.ducats)
        .max()
        .unwrap_or(0);

    for r in &mut rewards {
        if r.matched && !r.is_forma {
            r.best_platinum = max_plat > 0 && r.platinum == Some(max_plat);
            r.best_ducats = max_ducats > 0 && r.ducats == max_ducats;
        }
    }

    Ok(RelicEvaluateResponse {
        rewards,
        evaluated_at: now_unix(),
    })
}

#[tauri::command]
pub fn relics_search(
    db: State<'_, LocalDb>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<RelicSearchItemResponse>, String> {
    let max_items = limit.unwrap_or(8).clamp(1, 50);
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
            let is_prime = it.ducats > 0
                || it.tags.iter().any(|t| t.eq_ignore_ascii_case("prime"))
                || it.slug.contains("prime");
            let is_set =
                it.tags.iter().any(|t| t.eq_ignore_ascii_case("set")) || it.slug.ends_with("_set");
            if !is_prime || is_set {
                return false;
            }
            if words.is_empty() {
                return true;
            }
            let hay = format!(
                "{} {} {}",
                it.name_en.to_lowercase(),
                it.name_ru.to_lowercase(),
                it.slug.replace('_', " ").to_lowercase()
            );
            words.iter().all(|w| hay.contains(w.as_str()))
        })
        .take(max_items)
        .map(|it| RelicSearchItemResponse {
            slug: it.slug,
            name: it.name_en,
            russian_name: it.name_ru,
            ducats: it.ducats,
            vaulted: it.vaulted,
        })
        .collect())
}

#[tauri::command]
pub async fn user_relics_list(
    db: State<'_, LocalDb>,
    wfm: State<'_, Wfm>,
) -> Result<UserRelicListResponse, String> {
    let drop_tables_count = ensure_relic_drops(&db, &wfm, false).await?;
    let user_rows = db.list_user_relics()?;
    let catalog = db.list_catalog_items()?;
    let norm_map = build_normalized_item_map(&catalog);

    let mut relics = Vec::with_capacity(user_rows.len());
    for row in user_rows {
        if let Some(ev) =
            evaluate_one_user_relic(&db, &wfm, &catalog, &norm_map, &row.slug, false).await
        {
            relics.push(ev);
        }
    }

    Ok(UserRelicListResponse {
        relics,
        evaluated_at: now_unix(),
        drop_tables_count,
    })
}

#[tauri::command]
pub fn user_relics_search(
    db: State<'_, LocalDb>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<UserRelicSearchItemResponse>, String> {
    let max_items = limit.unwrap_or(12).clamp(1, 50);
    let q = query.trim().to_lowercase();
    let catalog = db.list_catalog_items()?;
    let drops: HashSet<String> = db.list_relic_drops()?.into_iter().map(|r| r.slug).collect();

    let mut results = Vec::new();
    for slug in &drops {
        let Some((tier, code)) = tier_code_from_slug(slug) else {
            continue;
        };
        let item = catalog.iter().find(|i| i.slug == *slug);
        let name = item
            .map(|i| i.name_en.clone())
            .unwrap_or_else(|| format!("{tier} {code} Relic"));
        let russian_name = item
            .filter(|i| !i.name_ru.is_empty())
            .map(|i| i.name_ru.clone())
            .unwrap_or_else(|| format!("Реликвия {} {code}", tier_ru(&tier)));
        if !q.is_empty() {
            let hay = format!(
                "{} {} {} {}",
                slug.replace('_', " "),
                name.to_lowercase(),
                russian_name.to_lowercase(),
                code.to_lowercase()
            );
            if !q.split_whitespace().all(|w| hay.contains(w)) {
                continue;
            }
        }
        results.push(UserRelicSearchItemResponse {
            slug: slug.clone(),
            tier,
            code,
            name,
            russian_name,
            vaulted: item.map(|i| i.vaulted).unwrap_or(false),
            has_drops: true,
        });
    }
    results.sort_by(|a, b| a.slug.cmp(&b.slug));
    results.truncate(max_items);
    Ok(results)
}

#[tauri::command]
pub async fn user_relics_evaluate(
    db: State<'_, LocalDb>,
    wfm: State<'_, Wfm>,
    queries: Vec<String>,
    persist: Option<bool>,
    replace: Option<bool>,
    live_fetch: Option<bool>,
) -> Result<UserRelicEvaluateResponse, String> {
    let should_persist = persist.unwrap_or(true);
    let should_replace = replace.unwrap_or(false);
    let fetch_live = live_fetch.unwrap_or(false);
    let _ = ensure_relic_drops(&db, &wfm, false).await?;

    let now = now_unix();
    let mut slugs = Vec::new();
    let mut seen = HashSet::new();
    let mut unmatched = Vec::new();

    for raw in queries.into_iter().take(MAX_USER_RELIC_QUERIES) {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        match parse_relic_query(trimmed) {
            Some((tier, code)) => {
                let slug = relic_slug(&tier, &code);
                if db.get_relic_drops(&slug)?.is_some() {
                    if seen.insert(slug.clone()) {
                        slugs.push(slug);
                    }
                } else {
                    unmatched.push(trimmed.to_string());
                }
            }
            None => unmatched.push(trimmed.to_string()),
        }
    }

    if should_persist {
        if should_replace {
            db.clear_user_relics()?;
        }
        for slug in &slugs {
            db.upsert_user_relic(slug, 1, now)?;
        }
    }

    let catalog = db.list_catalog_items()?;
    let norm_map = build_normalized_item_map(&catalog);
    let mut relics = Vec::with_capacity(slugs.len());
    for slug in slugs {
        if let Some(ev) =
            evaluate_one_user_relic(&db, &wfm, &catalog, &norm_map, &slug, fetch_live).await
        {
            relics.push(ev);
        }
    }

    Ok(UserRelicEvaluateResponse {
        relics,
        unmatched,
        evaluated_at: now_unix(),
    })
}

#[tauri::command]
pub fn user_relics_delete(db: State<'_, LocalDb>, slug: String) -> Result<bool, String> {
    db.delete_user_relic(slug.trim())
}

#[tauri::command]
pub fn user_relics_clear(db: State<'_, LocalDb>) -> Result<InventoryClearResponse, String> {
    let removed = db.clear_user_relics()?;
    Ok(InventoryClearResponse { ok: true, removed })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_relic_query_handles_ru_en_slugs_and_ocr_confusables() {
        assert_eq!(
            parse_relic_query("lith_a1_relic"),
            Some(("Lith".to_string(), "A1".to_string()))
        );
        assert_eq!(
            parse_relic_query("Акси S15"),
            Some(("Axi".to_string(), "S15".to_string()))
        );
        assert_eq!(
            parse_relic_query("Мезо А1"),
            Some(("Meso".to_string(), "A1".to_string()))
        );
        assert_eq!(
            parse_relic_query("Neo O1"),
            Some(("Neo".to_string(), "O1".to_string()))
        );
        assert_eq!(
            parse_relic_query("Нео Оl"),
            Some(("Neo".to_string(), "O1".to_string()))
        );
        assert_eq!(parse_relic_query("Ash Prime Systems"), None);
    }

    #[test]
    fn parse_relics_drop_payload_filters_intact_prime_tiers() {
        let payload = json!({
            "relics": [
                {
                    "tier": "Lith",
                    "relicName": "A1",
                    "state": "Intact",
                    "rewards": [
                        {"itemName": "Forma Blueprint", "chance": 25.33},
                        {"itemName": "Ash Prime Systems", "chance": 11.0},
                        {"itemName": "Ash Prime Blueprint", "chance": 2.0}
                    ]
                },
                {
                    "tier": "Lith",
                    "relicName": "A1",
                    "state": "Radiant",
                    "rewards": [{"itemName": "Ignored", "chance": 10.0}]
                },
                {
                    "tier": "Requiem",
                    "relicName": "I",
                    "state": "Intact",
                    "rewards": [{"itemName": "Lohk", "chance": 11.0}]
                }
            ]
        });
        let parsed = parse_relics_drop_payload(&payload);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].slug, "lith_a1_relic");
        assert_eq!(parsed[0].rewards[0].rarity, "rare");
        assert_eq!(parsed[0].rewards[1].rarity, "uncommon");
        assert_eq!(parsed[0].rewards[2].rarity, "common");
    }

    #[test]
    fn compute_ev_and_recommendation() {
        let drop = |plat: i64, rarity: &str| UserRelicDropResponse {
            slug: String::new(),
            name: String::new(),
            russian_name: String::new(),
            item_url: String::new(),
            rarity: rarity.to_string(),
            intact_chance: intact_chance(rarity),
            radiant_chance: radiant_chance(rarity),
            is_forma: false,
            platinum: Some(plat),
            price_source: "live".to_string(),
            price_updated_at: Some(1000),
            ducats: 0,
            vaulted: false,
        };
        let rewards = vec![
            drop(100, "rare"),
            drop(20, "uncommon"),
            drop(20, "uncommon"),
            drop(5, "common"),
            drop(5, "common"),
            drop(0, "common"),
        ];
        let (ev_i, ev_r, max_d) = compute_ev(&rewards);
        assert_eq!(max_d, Some(100));
        assert!(ev_i.unwrap() > 8.0 && ev_i.unwrap() < 9.5);
        assert!(ev_r.unwrap() > ev_i.unwrap());
        assert_eq!(recommend_relic(Some(5), ev_i, ev_r), "refine_radiant");
        assert_eq!(recommend_relic(Some(50), ev_i, ev_r), "sell_sealed");
        assert_eq!(
            recommend_relic(Some(2), Some(10.0), Some(11.0)),
            "open_intact"
        );
        assert_eq!(recommend_relic(Some(5), None, None), "unknown");
    }
}
