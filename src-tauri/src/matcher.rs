use std::collections::HashSet;

use crate::db::CatalogItem;

const GENERIC_TOKENS: &[&str] = &[
    "prime",
    "прайм",
    "blueprint",
    "bp",
    "чертеж",
    "set",
    "комплект",
    "набор",
];

const BLUEPRINT_WORDS: &[&str] = &["blueprint", "bp", "чертеж"];

const UI_NOISE_PHRASES: &[&str] = &[
    "продать за дукаты",
    "sell for ducats",
    "в наличии",
    "in inventory",
    "ducat value",
];

const UI_NOISE_TOKENS: &[&str] = &[
    "изготовлено",
    "изготовлен",
    "наличии",
    "дукаты",
    "дукатов",
    "дукат",
    "crafted",
    "owned",
    "ducats",
    "ducat",
    "equipped",
    "mastered",
];

const FORMA_EXACT: &[&str] = &[
    "forma",
    "forma blueprint",
    "forma bp",
    "форма",
    "чертеж формы",
    "чертеж форма",
    "форма чертеж",
];

fn token_weight(token: &str) -> f64 {
    if GENERIC_TOKENS.contains(&token) {
        0.35
    } else {
        1.0
    }
}

fn is_blueprint_word(token: &str) -> bool {
    BLUEPRINT_WORDS.contains(&token)
}

fn is_cyrillic_lower(ch: char) -> bool {
    ('а'..='я').contains(&ch)
}

fn is_latin_lower(ch: char) -> bool {
    ch.is_ascii_lowercase()
}

fn latin_to_cyrillic(ch: char) -> char {
    match ch {
        'a' => 'а',
        'b' => 'в',
        'c' => 'с',
        'e' => 'е',
        'h' => 'н',
        'k' => 'к',
        'm' => 'м',
        'o' => 'о',
        'p' => 'р',
        't' => 'т',
        'x' => 'х',
        'y' => 'у',
        _ => ch,
    }
}

fn cyrillic_to_latin(ch: char) -> char {
    match ch {
        'а' => 'a',
        'в' => 'b',
        'с' => 'c',
        'е' => 'e',
        'н' => 'h',
        'к' => 'k',
        'м' => 'm',
        'о' => 'o',
        'р' => 'p',
        'т' => 't',
        'х' => 'x',
        'у' => 'y',
        _ => ch,
    }
}

fn digit_to_cyrillic(ch: char) -> char {
    match ch {
        '0' => 'о',
        '3' => 'з',
        _ => ch,
    }
}

fn digit_to_latin(ch: char) -> char {
    match ch {
        '0' => 'o',
        '1' => 'l',
        _ => ch,
    }
}

fn is_qty_sep(ch: char) -> bool {
    matches!(ch, 'x' | 'X' | 'х' | 'Х' | '×')
}

/// Extracts leading (`2x Foo`) or trailing (`Foo x2`) quantity from an OCR line.
pub fn extract_quantity(raw: &str) -> (String, i64) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (String::new(), 1);
    }

    // Leading: e.g. "3x Ash Prime Systems" or "3 х Эш Прайм"
    let chars: Vec<(usize, char)> = trimmed.char_indices().collect();
    let mut i = 0;
    while i < chars.len() && chars[i].1.is_ascii_digit() {
        i += 1;
    }
    if (1..=3).contains(&i) {
        let num_end = chars[i].0;
        let mut j = i;
        while j < chars.len() && chars[j].1.is_whitespace() {
            j += 1;
        }
        if j < chars.len() && is_qty_sep(chars[j].1) {
            let mut k = j + 1;
            if k < chars.len() && chars[k].1.is_whitespace() {
                while k < chars.len() && chars[k].1.is_whitespace() {
                    k += 1;
                }
                if k < chars.len() {
                    if let Ok(qty) = trimmed[..num_end].parse::<i64>() {
                        if qty >= 1 {
                            let rest = trimmed[chars[k].0..].trim().to_string();
                            return (rest, qty.clamp(1, 999));
                        }
                    }
                }
            }
        }
    }

    // Trailing: e.g. "Ash Prime Systems x2" or "Ash Prime Systems × 2"
    let mut end = chars.len();
    while end > 0 && chars[end - 1].1.is_ascii_digit() {
        end -= 1;
    }
    let digit_count = chars.len() - end;
    if (1..=3).contains(&digit_count) && end > 0 {
        let num_start = chars[end].0;
        let mut j = end;
        while j > 0 && chars[j - 1].1.is_whitespace() {
            j -= 1;
        }
        if j > 0 && is_qty_sep(chars[j - 1].1) {
            let sep_idx = j - 1;
            if sep_idx > 0 && chars[sep_idx - 1].1.is_whitespace() {
                let name = trimmed[..chars[sep_idx].0].trim();
                if !name.is_empty() {
                    if let Ok(qty) = trimmed[num_start..].parse::<i64>() {
                        if qty >= 1 {
                            return (name.to_string(), qty.clamp(1, 999));
                        }
                    }
                }
            }
        }
    }

    (trimmed.to_string(), 1)
}

fn strip_leading_qty_prefix(s: &str) -> &str {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == 0 {
        return s;
    }
    let rest = s[i..].trim_start();
    let mut chars = rest.chars();
    if let Some(ch) = chars.next() {
        if is_qty_sep(ch) {
            let after_x = chars.as_str();
            if after_x.starts_with(char::is_whitespace) {
                return after_x.trim_start();
            }
        }
    }
    s
}

fn normalize_ocr_script(text: &str) -> String {
    let cyrillic = text.chars().filter(|&c| is_cyrillic_lower(c)).count();
    let latin = text.chars().filter(|&c| is_latin_lower(c)).count();

    if cyrillic >= 2 && cyrillic > latin {
        let tokens: Vec<String> = text
            .split_whitespace()
            .map(|tok| {
                let converted: String = tok.chars().map(latin_to_cyrillic).collect();
                if converted.chars().any(is_cyrillic_lower) {
                    converted.chars().map(digit_to_cyrillic).collect()
                } else {
                    converted
                }
            })
            .collect();
        return tokens.join(" ");
    }

    if latin >= 2 && latin > cyrillic {
        let tokens: Vec<String> = text
            .split_whitespace()
            .map(|tok| {
                let converted: String = tok.chars().map(cyrillic_to_latin).collect();
                if converted.chars().any(is_latin_lower) {
                    converted.chars().map(digit_to_latin).collect()
                } else {
                    converted
                }
            })
            .collect();
        return tokens.join(" ");
    }

    text.to_string()
}

fn strip_ui_noise(text: &str) -> String {
    let mut cleaned = text.to_string();
    for phrase in UI_NOISE_PHRASES {
        cleaned = cleaned.replace(phrase, " ");
    }
    let tokens: Vec<&str> = cleaned.split_whitespace().collect();
    let filtered: Vec<&str> = tokens
        .iter()
        .copied()
        .filter(|t| !UI_NOISE_TOKENS.contains(t) && !t.chars().all(|c| c.is_ascii_digit()))
        .collect();
    if filtered.len() >= 2 {
        filtered.join(" ")
    } else {
        tokens.join(" ")
    }
}

pub fn normalize_relic_text(text: &str) -> String {
    let mut cleaned = String::with_capacity(text.len());
    for ch in text.chars() {
        let mapped = match ch {
            'ё' | 'Ё' => 'е',
            '_' | '-' => ' ',
            c if c.is_alphanumeric() || c.is_whitespace() => c,
            _ => ' ',
        };
        for lower in mapped.to_lowercase() {
            cleaned.push(lower);
        }
    }
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let no_qty = strip_leading_qty_prefix(&collapsed).trim();
    let scripted = normalize_ocr_script(no_qty);
    let denoised = strip_ui_noise(&scripted);
    denoised.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn is_forma_query(normalized: &str) -> bool {
    if normalized.is_empty() {
        return false;
    }
    if FORMA_EXACT.contains(&normalized) {
        return true;
    }
    let tokens: Vec<&str> = normalized.split_whitespace().collect();
    if tokens.contains(&"forma") && !normalized.contains("prime") {
        return true;
    }
    if (tokens.contains(&"форма") || tokens.contains(&"формы")) && !normalized.contains("прайм") {
        return true;
    }
    false
}

fn similarity_ratio(a: &str, b: &str) -> f64 {
    if a == b {
        return 1.0;
    }
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let max_len = a_chars.len().max(b_chars.len());
    if max_len == 0 {
        return 1.0;
    }
    if a_chars.is_empty() || b_chars.is_empty() {
        return 0.0;
    }
    let dist = levenshtein(&a_chars, &b_chars);
    1.0 - (dist as f64 / max_len as f64)
}

fn levenshtein(a: &[char], b: &[char]) -> usize {
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0usize; b.len() + 1];
    for (i, &ca) in a.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1)
                .min(curr[j] + 1)
                .min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b.len()]
}

fn dedup_tokens(text: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for tok in text.split_whitespace() {
        if seen.insert(tok.to_string()) {
            out.push(tok.to_string());
        }
    }
    out
}

fn sorted_tokens_str(tokens: &[String], drop_bp: bool) -> String {
    let mut list: Vec<&str> = if drop_bp {
        let filtered: Vec<&str> = tokens
            .iter()
            .map(|s| s.as_str())
            .filter(|t| !is_blueprint_word(t))
            .collect();
        if filtered.len() >= 3 {
            filtered
        } else {
            tokens.iter().map(|s| s.as_str()).collect()
        }
    } else {
        tokens.iter().map(|s| s.as_str()).collect()
    };
    list.sort_unstable();
    list.join(" ")
}

fn weighted_token_score(
    query_tokens: &[String],
    query_weight_sum: f64,
    cand_tokens: &[String],
    cand_weight_sum: f64,
) -> f64 {
    if query_tokens.is_empty() || cand_tokens.is_empty() {
        return 0.0;
    }
    let query_set: HashSet<&str> = query_tokens.iter().map(|s| s.as_str()).collect();
    let mut matched_weight = 0.0;

    for ct in cand_tokens {
        let w = token_weight(ct);
        if query_set.contains(ct.as_str()) {
            matched_weight += w;
            continue;
        }
        let mut best_tok_ratio = 0.0_f64;
        for qt in query_tokens {
            if qt.chars().count().abs_diff(ct.chars().count()) > 3 {
                continue;
            }
            let r = similarity_ratio(qt, ct);
            if r > best_tok_ratio {
                best_tok_ratio = r;
            }
        }
        if best_tok_ratio >= 0.72 {
            matched_weight += w * best_tok_ratio;
        }
    }

    let recall = matched_weight / cand_weight_sum.max(1e-6);
    let precision = matched_weight / query_weight_sum.max(1e-6);
    let denom = recall + precision;
    if denom <= 0.0 {
        0.0
    } else {
        (2.0 * recall * precision) / denom
    }
}

fn is_relic_candidate(item: &CatalogItem, allow_sets: bool) -> bool {
    let slug = item.slug.to_lowercase();
    let is_prime = item.tags.iter().any(|t| t.eq_ignore_ascii_case("prime"))
        || slug.contains("prime")
        || item.ducats > 0;
    if !is_prime {
        return false;
    }
    let is_set = item.tags.iter().any(|t| t.eq_ignore_ascii_case("set")) || slug.ends_with("_set");
    !(is_set && !allow_sets)
}

fn candidate_names(item: &CatalogItem) -> Vec<String> {
    let mut names = vec![
        normalize_relic_text(&item.name_en),
        normalize_relic_text(&item.slug),
    ];
    if !item.name_ru.is_empty() {
        names.push(normalize_relic_text(&item.name_ru));
    }
    let mut extra = Vec::new();
    for candidate in &names {
        let toks: Vec<&str> = candidate.split_whitespace().collect();
        let no_bp: Vec<&str> = toks.iter().copied().filter(|t| !is_blueprint_word(t)).collect();
        if no_bp.len() >= 3 && no_bp.len() < toks.len() {
            extra.push(no_bp.join(" "));
        }
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for name in names.into_iter().chain(extra) {
        if !name.is_empty() && seen.insert(name.clone()) {
            out.push(name);
        }
    }
    out
}

pub fn match_relic_item(
    items: &[CatalogItem],
    raw_query: &str,
    allow_sets: bool,
) -> Option<(CatalogItem, f64)> {
    let query = normalize_relic_text(raw_query);
    if query.is_empty() || is_forma_query(&query) {
        return None;
    }

    let query_tokens = dedup_tokens(&query);
    let query_weight: f64 = query_tokens.iter().map(|t| token_weight(t)).sum::<f64>().max(1e-6);
    let query_sorted = sorted_tokens_str(&query_tokens, false);
    let query_no_bp_sorted = sorted_tokens_str(&query_tokens, true);
    let query_no_bp_tokens = dedup_tokens(&query_no_bp_sorted);
    let query_no_bp_weight: f64 = query_no_bp_tokens
        .iter()
        .map(|t| token_weight(t))
        .sum::<f64>()
        .max(1e-6);

    let has_prime_items = items.iter().any(|it| is_relic_candidate(it, true));

    let mut best: Option<(CatalogItem, f64)> = None;

    for item in items {
        if has_prime_items && !is_relic_candidate(item, allow_sets) {
            continue;
        }
        let is_set = item.tags.iter().any(|t| t.eq_ignore_ascii_case("set"))
            || item.slug.ends_with("_set");
        if is_set && !allow_sets {
            continue;
        }

        let mut item_best = 0.0_f64;
        for cand in candidate_names(item) {
            if cand == query {
                item_best = 1.0;
                break;
            }
            let cand_tokens = dedup_tokens(&cand);
            let cand_weight: f64 =
                cand_tokens.iter().map(|t| token_weight(t)).sum::<f64>().max(1e-6);
            let cand_sorted = sorted_tokens_str(&cand_tokens, false);
            let cand_no_bp_sorted = sorted_tokens_str(&cand_tokens, true);

            if cand_sorted == query_sorted {
                item_best = item_best.max(0.99);
                continue;
            }

            let tok_score =
                weighted_token_score(&query_tokens, query_weight, &cand_tokens, cand_weight);
            let seq_score = similarity_ratio(&query_sorted, &cand_sorted);
            let mut score = tok_score * 0.65 + seq_score * 0.35;

            if query_no_bp_tokens.len() >= 3 && cand_no_bp_sorted == query_no_bp_sorted {
                score = score.max(0.95);
            } else if query_no_bp_tokens.len() >= 3 {
                let cand_no_bp_tokens = dedup_tokens(&cand_no_bp_sorted);
                let cand_no_bp_weight: f64 = cand_no_bp_tokens
                    .iter()
                    .map(|t| token_weight(t))
                    .sum::<f64>()
                    .max(1e-6);
                let bp_tok = weighted_token_score(
                    &query_no_bp_tokens,
                    query_no_bp_weight,
                    &cand_no_bp_tokens,
                    cand_no_bp_weight,
                );
                let bp_seq = similarity_ratio(&query_no_bp_sorted, &cand_no_bp_sorted);
                score = score.max((bp_tok * 0.65 + bp_seq * 0.35) * 0.96);
            }

            // Slight penalty for matching a set when query did not ask for a set.
            if is_set && !query_tokens.iter().any(|t| matches!(t.as_str(), "set" | "комплект" | "набор")) {
                score -= 0.08;
            }

            if score > item_best {
                item_best = score;
            }
        }

        if item_best >= 0.62 {
            match &best {
                Some((_, prev_score)) if item_best <= *prev_score => {}
                _ => best = Some((item.clone(), (item_best * 1000.0).round() / 1000.0)),
            }
        }
    }

    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(slug: &str, name_en: &str, name_ru: &str, ducats: i64, is_set: bool) -> CatalogItem {
        let mut tags = vec!["prime".to_string()];
        if is_set {
            tags.push("set".to_string());
        }
        CatalogItem {
            id: slug.to_string(),
            slug: slug.to_string(),
            name_en: name_en.to_string(),
            name_ru: name_ru.to_string(),
            tags,
            image_url: String::new(),
            parts: Vec::new(),
            quantity_in_set: 1,
            max_rank: 0,
            ducats,
            vaulted: false,
            game_ref: String::new(),
            updated_at: 0,
        }
    }

    #[test]
    fn extract_quantity_handles_leading_and_trailing() {
        assert_eq!(
            extract_quantity("3x Ash Prime Systems"),
            ("Ash Prime Systems".to_string(), 3)
        );
        assert_eq!(
            extract_quantity("Эш Прайм: Каркас × 2"),
            ("Эш Прайм: Каркас".to_string(), 2)
        );
        assert_eq!(
            extract_quantity("Mesa Prime Blueprint"),
            ("Mesa Prime Blueprint".to_string(), 1)
        );
    }

    #[test]
    fn normalize_fixes_script_confusables_and_ui_noise() {
        let norm = normalize_relic_text("Эш Прaйм: Систeма 12 Продать за дукаты");
        assert_eq!(norm, "эш прайм система");

        let en = normalize_relic_text("Ash Prіmе Chassis Blueprint (Owned)");
        assert!(en.contains("ash"));
        assert!(en.contains("chassis"));
        assert!(!en.contains("owned"));
    }

    #[test]
    fn forma_detection_works_ru_and_en() {
        assert!(is_forma_query(&normalize_relic_text("Forma Blueprint")));
        assert!(is_forma_query(&normalize_relic_text("Чертёж Формы")));
        assert!(!is_forma_query(&normalize_relic_text("Ash Prime Systems")));
    }

    #[test]
    fn matches_ru_and_en_items_and_distinguishes_blueprint_from_part() {
        let catalog = vec![
            item(
                "ash_prime_blueprint",
                "Ash Prime Blueprint",
                "Эш Прайм: Чертёж",
                45,
                false,
            ),
            item(
                "ash_prime_systems_blueprint",
                "Ash Prime Systems Blueprint",
                "Эш Прайм: Система (Чертёж)",
                65,
                false,
            ),
            item(
                "ash_prime_set",
                "Ash Prime Set",
                "Эш Прайм: Комплект",
                0,
                true,
            ),
        ];

        let (m1, s1) = match_relic_item(&catalog, "Эш Прайм: Система", false).unwrap();
        assert_eq!(m1.slug, "ash_prime_systems_blueprint");
        assert!(s1 >= 0.9);

        let (m2, _) = match_relic_item(&catalog, "Ash Prime Blueprint", false).unwrap();
        assert_eq!(m2.slug, "ash_prime_blueprint");

        // Confusable Latin 'a'/'e' inside Cyrillic OCR text
        let (m3, _) = match_relic_item(&catalog, "Эш Прaйм Систeмa", false).unwrap();
        assert_eq!(m3.slug, "ash_prime_systems_blueprint");

        // Sets disallowed when allow_sets = false
        assert!(match_relic_item(&catalog, "Ash Prime Set", false)
            .map(|(it, _)| it.slug != "ash_prime_set")
            .unwrap_or(true));
    }
}
