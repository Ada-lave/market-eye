use serde::Serialize;
#[cfg(windows)]
use std::time::Instant;

#[derive(Debug, Clone, Serialize)]
pub struct OcrCapabilities {
    pub os: String,
    pub engine: String,
    pub available: bool,
    pub note: String,
    pub ppocr_installed: bool,
    pub ppocr_size_bytes: u64,
    pub ppocr_dir: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct OcrModelDownloadProgress {
    pub file: String,
    pub file_index: usize,
    pub file_count: usize,
    pub downloaded: u64,
    pub total: u64,
    pub percent: u8,
}

#[derive(Debug, Clone, Serialize)]
pub struct OcrScanResult {
    pub slots: Vec<String>,
    pub engine: String,
    pub elapsed_ms: u64,
    pub warning: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub debug_path: Option<String>,
}

/// Height-scaled Warframe reward text coordinates (works across 16:9, 16:10, 21:9, 32:9).
#[cfg(any(windows, test))]
const TEXT_Y0_RATIO: f64 = 0.370;
#[cfg(any(windows, test))]
const TEXT_Y1_RATIO: f64 = 0.438;
#[cfg(any(windows, test))]
const CARD_WIDTH_RATIO: f64 = 0.225;
#[cfg(any(windows, test))]
const MAX_INVENTORY_CARDS: usize = 60;

#[cfg(any(windows, test))]
fn ui_unit(width: usize, height: usize) -> f64 {
    (height as f64).min((width as f64) * 9.0 / 16.0)
}

#[cfg(any(windows, test))]
fn reward_strip_box(width: usize, height: usize) -> (usize, usize, usize, usize, f64) {
    let unit = ui_unit(width, height);
    let card_w = unit * CARD_WIDTH_RATIO;
    let strip_w = ((card_w * 4.0).round() as usize).min(width);
    let x0 = width.saturating_sub(strip_w) / 2;
    let y0 = ((height as f64) * TEXT_Y0_RATIO).round().max(0.0) as usize;
    let y1 = (((height as f64) * TEXT_Y1_RATIO).round() as usize).min(height);
    (x0, y0, strip_w, y1.saturating_sub(y0), card_w)
}

#[cfg(any(windows, test))]
fn clean_ocr_text(raw: &str) -> String {
    let joined = raw
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    joined.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(any(windows, test))]
fn inventory_grid_box(width: usize, height: usize) -> (usize, usize, usize, usize) {
    // Warframe Ducat Kiosk spans the full left ~77% of the viewport (9 cols on 21:9, 6-7 on 16:9).
    let x0 = ((width as f64) * 0.030).round().max(0.0) as usize;
    let x1 = (((width as f64) * 0.776).round() as usize).min(width);
    let y0 = ((height as f64) * 0.172).round().max(0.0) as usize;
    let y1 = (((height as f64) * 0.940).round() as usize).min(height);
    (x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0))
}

#[cfg(any(windows, test))]
fn relic_console_grid_box(width: usize, height: usize) -> (usize, usize, usize, usize) {
    // Void Relic Refinement console grid sits on the left ~64% of the screen,
    // keeping clear of the right-hand relic rewards detail pane.
    let x0 = ((width as f64) * 0.025).round().max(0.0) as usize;
    let x1 = (((width as f64) * 0.650).round() as usize).min(width);
    let y0 = ((height as f64) * 0.170).round().max(0.0) as usize;
    let y1 = (((height as f64) * 0.940).round() as usize).min(height);
    (x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0))
}

#[cfg(any(windows, test))]
fn is_relic_code_token(cleaned: &str) -> bool {
    let chars: Vec<char> = cleaned.chars().collect();
    if chars.len() < 2 || chars.len() > 3 {
        return false;
    }
    chars[0].is_alphabetic()
        && chars[1..]
            .iter()
            .all(|c| c.is_ascii_digit() || matches!(c, 'O' | 'О' | 'o' | 'о' | 'I' | 'l' | 'І'))
}

#[cfg(any(windows, test))]
#[derive(Debug, Clone)]
struct TextBox {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    text: String,
}

#[cfg(any(windows, test))]
const CARD_INNER_PAD_RATIO: f64 = 0.004;

#[cfg(any(windows, test))]
fn relic_slot_x_ranges(strip_w: usize, card_w: f64, is_odd: bool) -> Vec<(usize, usize)> {
    let count = if is_odd { 3 } else { 4 };
    let cx = (strip_w as f64) / 2.0;
    let total_w = card_w * (count as f64);
    let x_start = cx - total_w / 2.0;
    let pad = card_w * (CARD_INNER_PAD_RATIO / CARD_WIDTH_RATIO);

    let mut ranges = Vec::with_capacity(count);
    for idx in 0..count {
        let x0 = (x_start + (idx as f64) * card_w + pad).max(0.0).round() as usize;
        let x1 = ((x_start + ((idx + 1) as f64) * card_w - pad)
            .min(strip_w as f64)
            .round() as usize)
            .min(strip_w);
        if x1 > x0 + 8 {
            ranges.push((x0, x1));
        }
    }
    ranges
}

#[cfg(windows)]
fn crop_bgra_x_range(src: &[u8], src_w: usize, src_h: usize, x0: usize, x1: usize) -> Vec<u8> {
    let dst_w = x1.saturating_sub(x0);
    let mut out = vec![0u8; dst_w * src_h * 4];
    for y in 0..src_h {
        let s_off = (y * src_w + x0) * 4;
        let d_off = y * dst_w * 4;
        out[d_off..d_off + dst_w * 4].copy_from_slice(&src[s_off..s_off + dst_w * 4]);
    }
    out
}

#[cfg(any(windows, test))]
fn assemble_slot_text(mut words: Vec<TextBox>) -> String {
    if words.is_empty() {
        return String::new();
    }
    words.sort_by(|a, b| {
        a.y.partial_cmp(&b.y)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))
    });

    let mut lines: Vec<(f32, f32, Vec<TextBox>)> = Vec::new();
    for word in words {
        let wcy = word.y + word.h * 0.5;
        if let Some((line_cy, line_h, line_words)) = lines.last_mut() {
            let ref_h = (*line_h).max(word.h).max(1.0);
            if (wcy - *line_cy).abs() <= ref_h * 0.65 {
                *line_h = (*line_h).max(word.h);
                line_words.push(word);
                continue;
            }
        }
        lines.push((wcy, word.h, vec![word]));
    }

    let mut joined_parts = Vec::with_capacity(lines.len());
    for (_, _, mut line_words) in lines {
        line_words.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
        for w in line_words {
            joined_parts.push(w.text);
        }
    }
    clean_ocr_text(&joined_parts.join(" "))
}

#[cfg(any(windows, test))]
fn score_relic_layout(
    words: &[TextBox],
    strip_cx: f32,
    card_w_px: f32,
    is_odd: bool,
) -> (f32, bool) {
    let margin = (card_w_px * 0.03).max(4.0);
    let walls: &[f32] = if is_odd {
        &[strip_cx - 0.5 * card_w_px, strip_cx + 0.5 * card_w_px]
    } else {
        &[strip_cx - card_w_px, strip_cx, strip_cx + card_w_px]
    };
    let centers: &[f32] = if is_odd {
        &[strip_cx - card_w_px, strip_cx, strip_cx + card_w_px]
    } else {
        &[
            strip_cx - 1.5 * card_w_px,
            strip_cx - 0.5 * card_w_px,
            strip_cx + 0.5 * card_w_px,
            strip_cx + 1.5 * card_w_px,
        ]
    };

    let mut cost = 0.0f32;
    let mut has_cross_boundary = false;

    for word in words {
        let wx0 = word.x;
        let wx1 = word.x + word.w;
        let wcx = word.x + word.w * 0.5;

        if word.w > card_w_px * 0.96 {
            has_cross_boundary = true;
        }
        for &wall in walls {
            if wx0 < wall - margin && wx1 > wall + margin {
                has_cross_boundary = true;
                let overlap = (wall - wx0).min(wx1 - wall);
                cost += 10.0 + (overlap / card_w_px) * 10.0;
            }
        }
        if is_odd {
            let half_span = 1.55 * card_w_px;
            if wx0 < strip_cx - half_span || wx1 > strip_cx + half_span {
                cost += 15.0;
            }
        }
        let min_dist = centers
            .iter()
            .map(|&c| (wcx - c).abs())
            .fold(f32::INFINITY, f32::min);
        cost += (min_dist / card_w_px).powi(2);
    }

    (cost, has_cross_boundary)
}

#[cfg(any(windows, test))]
fn bucket_relic_strip(
    words: Vec<TextBox>,
    strip_cx: f32,
    card_w_px: f32,
) -> (bool, bool, Vec<String>) {
    let cleaned_words: Vec<TextBox> = words
        .into_iter()
        .filter_map(|mut w| {
            let text = clean_ocr_text(&w.text);
            if text.is_empty() {
                return None;
            }
            w.text = text;
            Some(w)
        })
        .collect();

    if cleaned_words.is_empty() || card_w_px <= 1.0 {
        return (false, false, Vec::new());
    }

    let (even_cost, even_cross) = score_relic_layout(&cleaned_words, strip_cx, card_w_px, false);
    let (odd_cost, odd_cross) = score_relic_layout(&cleaned_words, strip_cx, card_w_px, true);
    let is_odd = odd_cost < even_cost;
    let has_cross_boundary = if is_odd { odd_cross } else { even_cross };

    let slot_count = if is_odd { 3usize } else { 4usize };
    let x_start = strip_cx - (slot_count as f32) * card_w_px * 0.5;
    let mut buckets: Vec<Vec<TextBox>> = vec![Vec::new(); slot_count];

    for word in cleaned_words {
        let wcx = word.x + word.w * 0.5;
        let idx = (((wcx - x_start) / card_w_px).floor() as isize)
            .clamp(0, (slot_count - 1) as isize) as usize;
        buckets[idx].push(word);
    }

    let slots = buckets
        .into_iter()
        .map(assemble_slot_text)
        .filter(|text| text.chars().filter(|c| c.is_alphabetic()).count() >= 3)
        .collect();

    (is_odd, has_cross_boundary, slots)
}

#[cfg(any(windows, test))]
fn is_truncated_card_text(text: &str) -> bool {
    let trimmed = text.trim();
    trimmed.ends_with(':')
        || trimmed.ends_with(';')
        || trimmed.ends_with("..")
        || trimmed.ends_with('…')
        || trimmed.ends_with('-')
}

#[cfg(any(windows, test))]
struct GridCard {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    first_line_h: f32,
    last_line_h: f32,
    line_count: usize,
    text: String,
}

#[cfg(any(windows, test))]
fn group_grid_cards(segments: Vec<TextBox>, content_top: f32, content_bottom: f32) -> Vec<String> {
    let (cards, _) =
        group_grid_cards_with_bounds(segments, content_top, content_bottom, false, MAX_INVENTORY_CARDS);
    cards.into_iter().map(|c| c.text).collect()
}

#[cfg(test)]
fn group_relic_console_cards(
    segments: Vec<TextBox>,
    content_top: f32,
    content_bottom: f32,
) -> Vec<String> {
    let (cards, _) = group_grid_cards_with_bounds(segments, content_top, content_bottom, true, 80);
    cards.into_iter().map(|c| c.text).collect()
}

/// Checks whether a Void Relic Refinement console card represents an owned relic by inspecting
/// the 3D relic icon region directly above the card's title text in the raw BGRA capture.
/// Owned relics (Lith / Meso / Neo / Axi / Requiem) render with warm metallic gold, bronze,
/// amber, or crimson hues; unowned relics render desaturated gray.
#[cfg(any(windows, test))]
fn is_relic_card_owned(
    bgra: &[u8],
    bgra_w: usize,
    bgra_h: usize,
    card: &GridCard,
    median_line_h: f32,
    pad: f32,
    scale: f32,
) -> bool {
    if bgra_w == 0 || bgra_h == 0 || bgra.len() < bgra_w * bgra_h * 4 {
        return true;
    }
    let inv_scale = 1.0 / scale.max(1.0);
    let tx = (card.x - pad) * inv_scale;
    let ty = (card.y - pad) * inv_scale;
    let tw = card.w * inv_scale;
    let line_h = (median_line_h * inv_scale).max(6.0);

    // Sample the interior of the relic icon directly above the title text, staying clear of
    // outer card borders (which may highlight on hover) and neighboring cards.
    let cx = tx + tw * 0.5;
    let half_w = (tw * 0.42).max(line_h * 1.8).min(line_h * 3.2);
    let x0 = (cx - half_w).floor().max(0.0) as usize;
    let x1 = ((cx + half_w).ceil().max(0.0) as usize).min(bgra_w);
    let y0 = (ty - line_h * 4.5).floor().max(0.0) as usize;
    let y1 = ((ty - line_h * 0.7).ceil().max(0.0) as usize).min(bgra_h);

    if x1 <= x0 + 6 || y1 <= y0 + 6 {
        return true;
    }

    let mut total = 0usize;
    let mut colored = 0usize;
    for y in y0..y1 {
        let row_off = y * bgra_w * 4;
        for x in x0..x1 {
            let off = row_off + x * 4;
            let b = bgra[off] as u16;
            let g = bgra[off + 1] as u16;
            let r = bgra[off + 2] as u16;
            let max_c = r.max(g).max(b);
            let min_c = r.min(g).min(b);
            let chroma = max_c - min_c;
            total += 1;
            if max_c >= 50 && chroma >= 20 && (chroma as f32) >= (max_c as f32) * 0.16 {
                colored += 1;
            }
        }
    }

    if total == 0 {
        return true;
    }
    (colored as f32) / (total as f32) >= 0.06
}

#[cfg(any(windows, test))]
#[allow(clippy::too_many_arguments)]
fn group_relic_console_cards_with_bgra(
    segments: Vec<TextBox>,
    content_top: f32,
    content_bottom: f32,
    bgra: &[u8],
    bgra_w: usize,
    bgra_h: usize,
    pad: f32,
    scale: f32,
) -> (Vec<String>, usize) {
    let (cards, median_line_h) =
        group_grid_cards_with_bounds(segments, content_top, content_bottom, true, 80);
    let mut owned = Vec::with_capacity(cards.len());
    let mut filtered_unowned = 0usize;
    for card in cards {
        if is_relic_card_owned(bgra, bgra_w, bgra_h, &card, median_line_h, pad, scale) {
            owned.push(card.text);
        } else {
            filtered_unowned += 1;
        }
    }
    (owned, filtered_unowned)
}

#[cfg(any(windows, test))]
fn group_grid_cards_with_bounds(
    segments: Vec<TextBox>,
    content_top: f32,
    content_bottom: f32,
    keep_relic_codes: bool,
    max_cards: usize,
) -> (Vec<GridCard>, f32) {
    let mut text_segments: Vec<TextBox> = Vec::new();

    for seg in segments {
        let cleaned = clean_ocr_text(&seg.text);
        let alpha_chars = cleaned.chars().filter(|c| c.is_alphabetic()).count();
        let has_digit = cleaned.chars().any(|c| c.is_ascii_digit());
        // Skip pure numbers and tiny badge artifacts (e.g. "2", "@2", "O3") so they never merge
        // into neighboring item titles; for the Void Relic console, keep short relic codes ("A1", "S15").
        if alpha_chars == 0 {
            continue;
        }
        if has_digit && cleaned.chars().count() <= 3 && !(keep_relic_codes && is_relic_code_token(&cleaned)) {
            continue;
        }
        text_segments.push(TextBox {
            text: cleaned,
            ..seg
        });
    }

    text_segments.sort_by(|a, b| {
        a.y.partial_cmp(&b.y)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))
    });

    let mut merged: Vec<GridCard> = Vec::new();
    for seg in text_segments {
        let seg_cx = seg.x + seg.w * 0.5;
        let mut best_idx: Option<usize> = None;
        let mut best_dx = f32::MAX;

        for (idx, existing) in merged.iter().enumerate() {
            let ref_h = existing.last_line_h.max(seg.h).max(1.0);
            let ex_cx = existing.x + existing.w * 0.5;
            let v_gap = seg.y - (existing.y + existing.h);
            let max_v_gap = ref_h * 1.45;
            let horiz_overlap =
                (existing.x + existing.w).min(seg.x + seg.w) - existing.x.max(seg.x);
            let dx = (ex_cx - seg_cx).abs();
            let close_center = dx <= existing.w.max(seg.w) * 0.55 + ref_h * 0.85;
            if v_gap >= -ref_h * 0.25
                && v_gap <= max_v_gap
                && (horiz_overlap > -ref_h * 0.5 || close_center)
                && dx < best_dx
            {
                best_dx = dx;
                best_idx = Some(idx);
            }
        }

        if let Some(idx) = best_idx {
            let existing = &mut merged[idx];
            existing.text = clean_ocr_text(&format!("{} {}", existing.text, seg.text));
            let new_x = existing.x.min(seg.x);
            let new_r = (existing.x + existing.w).max(seg.x + seg.w);
            let new_b = (existing.y + existing.h).max(seg.y + seg.h);
            existing.x = new_x;
            existing.w = new_r - new_x;
            existing.h = new_b - existing.y;
            existing.last_line_h = seg.h.max(1.0);
            existing.line_count += 1;
        } else {
            let lh = seg.h.max(1.0);
            merged.push(GridCard {
                x: seg.x,
                y: seg.y,
                w: seg.w,
                h: seg.h,
                first_line_h: lh,
                last_line_h: lh,
                line_count: 1,
                text: seg.text,
            });
        }
    }

    if merged.is_empty() {
        return (Vec::new(), 1.0);
    }

    let mut line_heights: Vec<f32> = merged.iter().map(|c| c.first_line_h).collect();
    line_heights.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median_line_h = line_heights[line_heights.len() / 2].max(1.0);

    // Group cards into horizontal kiosk rows so we can detect and discard a partially scrolled
    // bottom (or top) row whose second line ("Каркас", "Система", etc.) is clipped off-screen.
    let mut order: Vec<usize> = (0..merged.len()).collect();
    order.sort_by(|&a, &b| {
        merged[a]
            .y
            .partial_cmp(&merged[b].y)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                merged[a]
                    .x
                    .partial_cmp(&merged[b].x)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });

    let mut rows: Vec<(f32, Vec<usize>)> = Vec::new();
    for idx in order {
        let cy = merged[idx].y;
        if let Some((row_y, indices)) = rows.last_mut() {
            if (cy - *row_y).abs() <= median_line_h * 2.4 {
                indices.push(idx);
                continue;
            }
        }
        rows.push((cy, vec![idx]));
    }

    let is_top_clipped = |c: &GridCard| c.y < content_top + c.first_line_h * 0.35;
    let is_bottom_clipped = |c: &GridCard| (c.y + c.h) > content_bottom - c.last_line_h * 0.55;

    let mut skip_first_row = false;
    let mut skip_last_row = false;
    if rows.len() >= 2 {
        if let Some((_, first_indices)) = rows.first() {
            skip_first_row = first_indices.iter().any(|&i| is_top_clipped(&merged[i]));
        }
        if let Some((_, last_indices)) = rows.last() {
            let has_clipped_or_truncated = last_indices
                .iter()
                .any(|&i| is_bottom_clipped(&merged[i]) || is_truncated_card_text(&merged[i].text));
            let has_earlier_multiline = rows[..rows.len() - 1]
                .iter()
                .flat_map(|(_, idxs)| idxs.iter())
                .any(|&i| merged[i].line_count >= 2);
            let single_line_near_bottom = has_earlier_multiline
                && last_indices.iter().all(|&i| merged[i].line_count == 1)
                && last_indices
                    .iter()
                    .any(|&i| content_bottom - (merged[i].y + merged[i].h) < median_line_h * 1.65);
            skip_last_row = has_clipped_or_truncated || single_line_near_bottom;
        }
    }

    let mut cards: Vec<GridCard> = Vec::new();
    let row_count = rows.len();
    for (row_idx, (_, indices)) in rows.into_iter().enumerate() {
        if (row_idx == 0 && skip_first_row) || (row_idx + 1 == row_count && skip_last_row) {
            continue;
        }
        for idx in indices {
            let item = &merged[idx];
            if is_top_clipped(item)
                || is_bottom_clipped(item)
                || is_truncated_card_text(&item.text)
            {
                continue;
            }
            let cleaned = clean_ocr_text(&item.text);
            let alpha_chars = cleaned.chars().filter(|c| c.is_alphabetic()).count();
            if alpha_chars < 4 {
                continue;
            }
            if !cards.iter().any(|c| c.text == cleaned) {
                cards.push(GridCard {
                    x: item.x,
                    y: item.y,
                    w: item.w,
                    h: item.h,
                    first_line_h: item.first_line_h,
                    last_line_h: item.last_line_h,
                    line_count: item.line_count,
                    text: cleaned,
                });
            }
            if cards.len() >= max_cards {
                return (cards, median_line_h);
            }
        }
    }
    (cards, median_line_h)
}

#[cfg(windows)]
const PPOCR_FILES: &[(&str, &str)] = &[
    (
        "det.onnx",
        "https://huggingface.co/monkt/paddleocr-onnx/resolve/main/detection/v3/det.onnx",
    ),
    (
        "rec.onnx",
        "https://huggingface.co/monkt/paddleocr-onnx/resolve/main/languages/eslav/rec.onnx",
    ),
    (
        "dict.txt",
        "https://huggingface.co/monkt/paddleocr-onnx/resolve/main/languages/eslav/dict.txt",
    ),
];

#[cfg(windows)]
static PPOCR_CACHE: std::sync::OnceLock<
    std::sync::Mutex<Option<std::sync::Arc<pure_onnx_ocr::OcrEngine>>>,
> = std::sync::OnceLock::new();

#[cfg(windows)]
fn ppocr_models_dir() -> std::path::PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("warframe-eye")
        .join("ocr-models")
        .join("ppocr-eslav-v1")
}

#[cfg(windows)]
fn ppocr_status() -> (bool, u64, String) {
    let dir = ppocr_models_dir();
    let dir_str = dir.to_string_lossy().to_string();
    let mut total_bytes = 0u64;
    let mut all_present = true;
    for (filename, _) in PPOCR_FILES {
        let path = dir.join(filename);
        match std::fs::metadata(&path) {
            Ok(meta) if meta.len() > 0 => {
                total_bytes += meta.len();
            }
            _ => {
                all_present = false;
            }
        }
    }
    (all_present, if all_present { total_bytes } else { 0 }, dir_str)
}

#[cfg(windows)]
pub async fn download_ppocr_models<F>(mut on_progress: F) -> Result<OcrCapabilities, String>
where
    F: FnMut(OcrModelDownloadProgress),
{
    use std::io::Write;

    let dir = ppocr_models_dir();
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Не удалось создать каталог моделей OCR: {e}"))?;

    let client = reqwest::Client::builder()
        .user_agent("warframe-eye-desktop")
        .build()
        .map_err(|e| format!("Не удалось создать HTTP-клиент: {e}"))?;

    let file_count = PPOCR_FILES.len();
    for (idx, (filename, url)) in PPOCR_FILES.iter().enumerate() {
        let mut response = client
            .get(*url)
            .send()
            .await
            .map_err(|e| format!("Ошибка загрузки {filename}: {e}"))?
            .error_for_status()
            .map_err(|e| format!("Сервер вернул ошибку для {filename}: {e}"))?;

        let total = response.content_length().unwrap_or(0);
        let part_path = dir.join(format!("{filename}.part"));
        let final_path = dir.join(filename);

        let mut file = std::fs::File::create(&part_path)
            .map_err(|e| format!("Не удалось создать файл {filename}: {e}"))?;
        let mut downloaded = 0u64;
        let mut last_percent = 255u8;

        on_progress(OcrModelDownloadProgress {
            file: (*filename).to_string(),
            file_index: idx + 1,
            file_count,
            downloaded: 0,
            total,
            percent: 0,
        });

        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|e| format!("Обрыв загрузки {filename}: {e}"))?
        {
            file.write_all(&chunk)
                .map_err(|e| format!("Ошибка записи {filename}: {e}"))?;
            downloaded += chunk.len() as u64;
            let percent = downloaded
                .saturating_mul(100)
                .checked_div(total)
                .map_or(0, |p| p.min(100) as u8);
            if percent != last_percent {
                last_percent = percent;
                on_progress(OcrModelDownloadProgress {
                    file: (*filename).to_string(),
                    file_index: idx + 1,
                    file_count,
                    downloaded,
                    total,
                    percent,
                });
            }
        }
        drop(file);
        if final_path.exists() {
            let _ = std::fs::remove_file(&final_path);
        }
        std::fs::rename(&part_path, &final_path)
            .map_err(|e| format!("Не удалось сохранить {filename}: {e}"))?;
    }

    // Reset cached engine so fresh models are loaded on next scan.
    if let Some(lock) = PPOCR_CACHE.get() {
        if let Ok(mut guard) = lock.lock() {
            *guard = None;
        }
    }

    Ok(capabilities())
}

#[cfg(not(windows))]
pub async fn download_ppocr_models<F>(_on_progress: F) -> Result<OcrCapabilities, String>
where
    F: FnMut(OcrModelDownloadProgress),
{
    Err("Скачивание моделей PP-OCRv5 доступно только на Windows.".to_string())
}

#[cfg(windows)]
pub fn delete_ppocr_models() -> Result<OcrCapabilities, String> {
    if let Some(lock) = PPOCR_CACHE.get() {
        if let Ok(mut guard) = lock.lock() {
            *guard = None;
        }
    }
    let dir = ppocr_models_dir();
    if dir.exists() {
        std::fs::remove_dir_all(&dir)
            .map_err(|e| format!("Не удалось удалить модели PP-OCRv5: {e}"))?;
    }
    Ok(capabilities())
}

#[cfg(not(windows))]
pub fn delete_ppocr_models() -> Result<OcrCapabilities, String> {
    Ok(capabilities())
}

#[cfg(windows)]
fn get_or_load_ppocr_engine() -> Result<std::sync::Arc<pure_onnx_ocr::OcrEngine>, String> {
    let lock = PPOCR_CACHE.get_or_init(|| std::sync::Mutex::new(None));
    if let Ok(guard) = lock.lock() {
        if let Some(engine) = guard.as_ref() {
            return Ok(std::sync::Arc::clone(engine));
        }
    }

    let (installed, _, _) = ppocr_status();
    if !installed {
        return Err(
            "Модели PP-OCRv5 не скачаны. Нажмите «Скачать PP-OCRv5» во вкладке «Настройки»."
                .to_string(),
        );
    }

    let dir = ppocr_models_dir();
    let threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(2, 4))
        .unwrap_or(2);
    let engine = pure_onnx_ocr::OcrEngineBuilder::new()
        .det_model_path(dir.join("det.onnx"))
        .rec_model_path(dir.join("rec.onnx"))
        .dictionary_path(dir.join("dict.txt"))
        .inference_threads(threads)
        .build()
        .map_err(|e| format!("Не удалось инициализировать PP-OCRv5: {e}"))?;

    let arc = std::sync::Arc::new(engine);
    if let Ok(mut guard) = lock.lock() {
        *guard = Some(std::sync::Arc::clone(&arc));
    }
    Ok(arc)
}

#[cfg(windows)]
fn bgra_to_padded_rgb_image(
    bgra: &[u8],
    w: usize,
    h: usize,
    pad: usize,
) -> Result<(image::DynamicImage, Vec<u8>, usize, usize), String> {
    let out_w = w + pad * 2;
    let out_h = h + pad * 2;
    let mut rgb = vec![12u8; out_w * out_h * 3];
    let mut padded_bgra = vec![0u8; out_w * out_h * 4];
    for px in padded_bgra.as_chunks_mut::<4>().0 {
        px[0] = 12;
        px[1] = 12;
        px[2] = 12;
        px[3] = 255;
    }

    for y in 0..h {
        for x in 0..w {
            let src = (y * w + x) * 4;
            let b = bgra[src];
            let g = bgra[src + 1];
            let r = bgra[src + 2];

            let dst_rgb = ((y + pad) * out_w + (x + pad)) * 3;
            rgb[dst_rgb] = r;
            rgb[dst_rgb + 1] = g;
            rgb[dst_rgb + 2] = b;

            let dst_bgra = ((y + pad) * out_w + (x + pad)) * 4;
            padded_bgra[dst_bgra] = b;
            padded_bgra[dst_bgra + 1] = g;
            padded_bgra[dst_bgra + 2] = r;
            padded_bgra[dst_bgra + 3] = 255;
        }
    }

    let img = image::RgbImage::from_raw(out_w as u32, out_h as u32, rgb)
        .ok_or_else(|| "Не удалось собрать RGB-буфер для PP-OCRv5.".to_string())?;
    Ok((image::DynamicImage::ImageRgb8(img), padded_bgra, out_w, out_h))
}

#[cfg(windows)]
fn run_ppocr_boxes(img: &image::DynamicImage) -> Result<(Vec<TextBox>, String), String> {
    let engine = get_or_load_ppocr_engine()?;
    let results = engine
        .run_from_image(img)
        .map_err(|e| format!("Ошибка распознавания PP-OCRv5: {e}"))?;

    let mut boxes = Vec::with_capacity(results.len());
    let mut raw_lines = Vec::with_capacity(results.len());
    for res in results {
        let text = clean_ocr_text(&res.text);
        if text.is_empty() || res.confidence < 0.45 {
            continue;
        }
        raw_lines.push(format!("{text} ({:.2})", res.confidence));
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for pt in res.bounding_box.exterior().points() {
            let x = pt.x() as f32;
            let y = pt.y() as f32;
            if x < min_x {
                min_x = x;
            }
            if x > max_x {
                max_x = x;
            }
            if y < min_y {
                min_y = y;
            }
            if y > max_y {
                max_y = y;
            }
        }
        if !min_x.is_finite() || !min_y.is_finite() {
            continue;
        }
        boxes.push(TextBox {
            x: min_x,
            y: min_y,
            w: (max_x - min_x).max(1.0),
            h: (max_y - min_y).max(1.0),
            text,
        });
    }
    Ok((boxes, raw_lines.join(" | ")))
}

#[cfg(windows)]
fn available_windows_languages() -> Vec<String> {
    use windows::Media::Ocr::OcrEngine;

    let Ok(langs) = OcrEngine::AvailableRecognizerLanguages() else {
        return Vec::new();
    };
    let Ok(count) = langs.Size() else {
        return Vec::new();
    };
    let mut tags = Vec::with_capacity(count as usize);
    for i in 0..count {
        if let Ok(lang) = langs.GetAt(i) {
            if let Ok(tag) = lang.LanguageTag() {
                tags.push(tag.to_string_lossy());
            }
        }
    }
    tags
}

#[cfg(windows)]
pub fn capabilities() -> OcrCapabilities {
    let langs = available_windows_languages();
    let has_ru = langs.iter().any(|t| t.to_ascii_lowercase().starts_with("ru"));
    let has_en = langs.iter().any(|t| t.to_ascii_lowercase().starts_with("en"));
    let (ppocr_installed, ppocr_size_bytes, ppocr_dir) = ppocr_status();

    if langs.is_empty() {
        return OcrCapabilities {
            os: "windows".to_string(),
            engine: if ppocr_installed {
                "PP-OCRv5 (ONNX)".to_string()
            } else {
                "Windows.Media.Ocr".to_string()
            },
            available: ppocr_installed,
            note: "В Windows не установлены языковые пакеты OCR. Установите язык в Параметрах Windows или скачайте автономный движок PP-OCRv5 ниже.".to_string(),
            ppocr_installed,
            ppocr_size_bytes,
            ppocr_dir,
        };
    }

    let summary = match (has_ru, has_en) {
        (true, true) => "установлены RU и EN".to_string(),
        (true, false) => "установлен только RU (для английского клиента игры добавьте English в Windows или используйте PP-OCRv5)".to_string(),
        (false, true) => "установлен только EN (для русского клиента игры добавьте Русский в Windows или используйте PP-OCRv5)".to_string(),
        (false, false) => format!("доступные пакеты: {}", langs.join(", ")),
    };

    OcrCapabilities {
        os: "windows".to_string(),
        engine: "Windows.Media.Ocr".to_string(),
        available: true,
        note: format!(
            "Встроенный Windows OCR ({summary}). Захватывает клиентскую область окна Warframe (поддерживаются второй монитор и оконный/Borderless режим)."
        ),
        ppocr_installed,
        ppocr_size_bytes,
        ppocr_dir,
    }
}

#[cfg(not(windows))]
pub fn capabilities() -> OcrCapabilities {
    OcrCapabilities {
        os: std::env::consts::OS.to_string(),
        engine: "unsupported".to_string(),
        available: false,
        note: "Локальный OCR поддерживается только на Windows (Windows.Media.Ocr / PP-OCRv5).".to_string(),
        ppocr_installed: false,
        ppocr_size_bytes: 0,
        ppocr_dir: String::new(),
    }
}

#[cfg(windows)]
pub fn scan_screen(cal: Calibration, language: &str, engine_choice: &str, debug_dump: bool) -> OcrScanResult {
    let started = Instant::now();
    let engine_label = if engine_choice == "ppocr" {
        "PP-OCRv5 (ONNX)"
    } else {
        "Windows.Media.Ocr"
    };
    let result = if engine_choice == "ppocr" {
        scan_ppocr_relics_impl(cal, debug_dump)
    } else {
        scan_windows_impl(cal, language, debug_dump)
    };
    match result {
        Ok((slots, debug_path)) => OcrScanResult {
            slots,
            engine: engine_label.to_string(),
            elapsed_ms: started.elapsed().as_millis() as u64,
            warning: None,
            debug_path,
        },
        Err(err) => OcrScanResult {
            slots: Vec::new(),
            engine: engine_label.to_string(),
            elapsed_ms: started.elapsed().as_millis() as u64,
            warning: Some(format!("Ошибка {engine_label}: {err}")),
            debug_path: None,
        },
    }
}

#[cfg(windows)]
pub fn scan_inventory_screen(
    cal: Calibration,
    language: &str,
    engine_choice: &str,
    debug_dump: bool,
) -> OcrScanResult {
    let started = Instant::now();
    let engine_label = if engine_choice == "ppocr" {
        "PP-OCRv5 (ONNX)"
    } else {
        "Windows.Media.Ocr"
    };
    let result = if engine_choice == "ppocr" {
        scan_ppocr_inventory_impl(cal, debug_dump)
    } else {
        scan_windows_inventory_impl(cal, language, debug_dump)
    };
    match result {
        Ok((slots, debug_path)) => OcrScanResult {
            slots,
            engine: engine_label.to_string(),
            elapsed_ms: started.elapsed().as_millis() as u64,
            warning: None,
            debug_path,
        },
        Err(err) => OcrScanResult {
            slots: Vec::new(),
            engine: engine_label.to_string(),
            elapsed_ms: started.elapsed().as_millis() as u64,
            warning: Some(format!("Ошибка {engine_label}: {err}")),
            debug_path: None,
        },
    }
}

#[cfg(windows)]
pub fn scan_relic_console_screen(
    cal: Calibration,
    language: &str,
    engine_choice: &str,
    debug_dump: bool,
) -> OcrScanResult {
    let started = Instant::now();
    let engine_label = if engine_choice == "ppocr" {
        "PP-OCRv5 (ONNX)"
    } else {
        "Windows.Media.Ocr"
    };
    let result = if engine_choice == "ppocr" {
        scan_ppocr_relic_console_impl(cal, debug_dump)
    } else {
        scan_windows_relic_console_impl(cal, language, debug_dump)
    };
    match result {
        Ok((slots, debug_path)) => OcrScanResult {
            slots,
            engine: engine_label.to_string(),
            elapsed_ms: started.elapsed().as_millis() as u64,
            warning: None,
            debug_path,
        },
        Err(err) => OcrScanResult {
            slots: Vec::new(),
            engine: engine_label.to_string(),
            elapsed_ms: started.elapsed().as_millis() as u64,
            warning: Some(format!("Ошибка {engine_label}: {err}")),
            debug_path: None,
        },
    }
}

#[cfg(windows)]
fn preprocess_and_pad_bgra(
    src: &[u8],
    src_w: usize,
    src_h: usize,
    scale: usize,
    pad: usize,
) -> (Vec<u8>, usize, usize) {
    let up_w = src_w * scale;
    let up_h = src_h * scale;
    let mut lum = vec![0.0f32; up_w * up_h];

    let inv_scale = 1.0 / (scale as f64);
    for dy in 0..up_h {
        let fy = (dy as f64) * inv_scale;
        let iy0 = (fy.floor() as usize).min(src_h - 1);
        let iy1 = (iy0 + 1).min(src_h - 1);
        let ty = fy - (iy0 as f64);

        for dx in 0..up_w {
            let fx = (dx as f64) * inv_scale;
            let ix0 = (fx.floor() as usize).min(src_w - 1);
            let ix1 = (ix0 + 1).min(src_w - 1);
            let tx = fx - (ix0 as f64);

            let p00 = (iy0 * src_w + ix0) * 4;
            let p10 = (iy0 * src_w + ix1) * 4;
            let p01 = (iy1 * src_w + ix0) * 4;
            let p11 = (iy1 * src_w + ix1) * 4;

            let mut rgb = [0.0f64; 3];
            for c in 0..3 {
                let top = (src[p00 + c] as f64) * (1.0 - tx) + (src[p10 + c] as f64) * tx;
                let bot = (src[p01 + c] as f64) * (1.0 - tx) + (src[p11 + c] as f64) * tx;
                rgb[c] = top * (1.0 - ty) + bot * ty;
            }
            // Perceptual luminance (BGRA order: 0=B, 1=G, 2=R) + contrast stretch.
            let y_val = 0.114 * rgb[0] + 0.587 * rgb[1] + 0.299 * rgb[2];
            let stretched = ((y_val - 28.0) * 1.38).clamp(0.0, 255.0) as f32;
            lum[dy * up_w + dx] = stretched;
        }
    }

    let out_w = up_w + pad * 2;
    let out_h = up_h + pad * 2;
    let mut out = vec![0u8; out_w * out_h * 4];
    for px in out.as_chunks_mut::<4>().0 {
        px[0] = 12;
        px[1] = 12;
        px[2] = 12;
        px[3] = 255;
    }

    // Mild 5-tap unsharp mask to crisp up Cyrillic/Latin glyph edges.
    for y in 0..up_h {
        let y_up = y.saturating_sub(1);
        let y_dn = (y + 1).min(up_h - 1);
        for x in 0..up_w {
            let x_lt = x.saturating_sub(1);
            let x_rt = (x + 1).min(up_w - 1);

            let center = lum[y * up_w + x];
            let blur = (4.0 * center
                + lum[y * up_w + x_lt]
                + lum[y * up_w + x_rt]
                + lum[y_up * up_w + x]
                + lum[y_dn * up_w + x])
                * 0.125;
            let sharp = (center + 0.45 * (center - blur)).clamp(0.0, 255.0) as u8;

            let dst = ((y + pad) * out_w + (x + pad)) * 4;
            out[dst] = sharp;
            out[dst + 1] = sharp;
            out[dst + 2] = sharp;
            out[dst + 3] = 255;
        }
    }

    (out, out_w, out_h)
}

#[cfg(windows)]
fn write_bgra_bmp(path: &std::path::Path, bgra: &[u8], w: usize, h: usize) -> std::io::Result<()> {
    use std::io::Write;

    let pixel_bytes = (w * h * 4) as u32;
    let file_size = 54 + pixel_bytes;
    let mut header = [0u8; 54];
    header[0..2].copy_from_slice(b"BM");
    header[2..6].copy_from_slice(&file_size.to_le_bytes());
    header[10..14].copy_from_slice(&54u32.to_le_bytes());
    header[14..18].copy_from_slice(&40u32.to_le_bytes());
    header[18..22].copy_from_slice(&(w as i32).to_le_bytes());
    header[22..26].copy_from_slice(&(-(h as i32)).to_le_bytes()); // top-down DIB
    header[26..28].copy_from_slice(&1u16.to_le_bytes());
    header[28..30].copy_from_slice(&32u16.to_le_bytes());
    header[34..38].copy_from_slice(&pixel_bytes.to_le_bytes());

    let mut file = std::fs::File::create(path)?;
    file.write_all(&header)?;
    file.write_all(bgra)?;
    Ok(())
}

#[cfg(windows)]
fn save_debug_dump(
    kind: &str,
    bgra: &[u8],
    w: usize,
    h: usize,
    meta: &str,
    slots: &[String],
) -> Option<String> {
    let base_dir = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("warframe-eye")
        .join("ocr-debug");
    std::fs::create_dir_all(&base_dir).ok()?;

    let bmp_path = base_dir.join(format!("last_{kind}_crop.bmp"));
    let txt_path = base_dir.join(format!("last_{kind}_ocr.txt"));
    let _ = write_bgra_bmp(&bmp_path, bgra, w, h);

    let mut report = String::new();
    report.push_str(meta);
    report.push_str("\n--- SLOTS ---\n");
    for (idx, slot) in slots.iter().enumerate() {
        report.push_str(&format!("{}: {}\n", idx + 1, slot));
    }
    let _ = std::fs::write(&txt_path, report);
    Some(base_dir.to_string_lossy().to_string())
}

#[cfg(windows)]
fn run_windows_ocr(
    engine: &windows::Media::Ocr::OcrEngine,
    bgra: &[u8],
    w: usize,
    h: usize,
) -> Result<windows::Media::Ocr::OcrResult, String> {
    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Storage::Streams::DataWriter;

    let writer = DataWriter::new().map_err(|e| e.to_string())?;
    writer.WriteBytes(bgra).map_err(|e| e.to_string())?;
    let buffer = writer.DetachBuffer().map_err(|e| e.to_string())?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        w as i32,
        h as i32,
    )
    .map_err(|e| e.to_string())?;

    engine
        .RecognizeAsync(&bitmap)
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|e| e.to_string())
}

#[cfg(windows)]
fn resolve_warframe_client_rect() -> Result<(i32, i32, usize, usize, &'static str), String> {
    use windows::core::w;
    use windows::Win32::Foundation::{POINT, RECT};
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetClientRect, GetSystemMetrics, IsIconic, SM_CXSCREEN, SM_CYSCREEN,
    };

    unsafe {
        if let Ok(hwnd) = FindWindowW(None, w!("Warframe")) {
            if !IsIconic(hwnd).as_bool() {
                let mut rect = RECT::default();
                if GetClientRect(hwnd, &mut rect).is_ok() {
                    let w = rect.right - rect.left;
                    let h = rect.bottom - rect.top;
                    if w >= 640 && h >= 360 {
                        let mut origin = POINT { x: 0, y: 0 };
                        if ClientToScreen(hwnd, &mut origin).as_bool() {
                            return Ok((origin.x, origin.y, w as usize, h as usize, "warframe-window"));
                        }
                    }
                }
            }
        }

        let width = GetSystemMetrics(SM_CXSCREEN);
        let height = GetSystemMetrics(SM_CYSCREEN);
        if width <= 0 || height <= 0 {
            return Err("Не удалось определить размеры экрана.".to_string());
        }
        Ok((0, 0, width as usize, height as usize, "primary-monitor"))
    }
}

#[cfg(windows)]
fn capture_screen_region_bgra(
    screen_x: i32,
    screen_y: i32,
    width: usize,
    height: usize,
) -> Result<Vec<u8>, String> {
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        HGDIOBJ, SRCCOPY,
    };

    if width == 0 || height == 0 {
        return Err("Пустая область захвата экрана.".to_string());
    }

    unsafe {
        let w = width as i32;
        let h = height as i32;
        let hdc_screen = GetDC(None);
        if hdc_screen.is_invalid() {
            return Err("GetDC вернул некорректный дескриптор.".to_string());
        }
        let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
        let hbitmap = CreateCompatibleBitmap(hdc_screen, w, h);
        let hbitmap_obj = HGDIOBJ(hbitmap.0);
        let old = SelectObject(hdc_mem, hbitmap_obj);

        let blit_res = BitBlt(
            hdc_mem,
            0,
            0,
            w,
            h,
            Some(hdc_screen),
            screen_x,
            screen_y,
            SRCCOPY,
        );
        let mut pixels = vec![0u8; width * height * 4];
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let dib_lines = if blit_res.is_ok() {
            GetDIBits(
                hdc_mem,
                hbitmap,
                0,
                height as u32,
                Some(pixels.as_mut_ptr() as *mut _),
                &mut bmi,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };

        SelectObject(hdc_mem, old);
        let _ = DeleteObject(hbitmap_obj);
        let _ = DeleteDC(hdc_mem);
        let _ = ReleaseDC(None, hdc_screen);

        if blit_res.is_err() || dib_lines == 0 {
            return Err("Не удалось захватить кадр экрана (GDI BitBlt).".to_string());
        }
        Ok(pixels)
    }
}

#[cfg(windows)]
fn create_windows_ocr_engine(language: &str) -> Result<windows::Media::Ocr::OcrEngine, String> {
    use windows::core::HSTRING;
    use windows::Globalization::Language;
    use windows::Media::Ocr::OcrEngine;

    match language {
        "ru" => {
            let lang = Language::CreateLanguage(&HSTRING::from("ru"))
                .map_err(|e| format!("Не удалось создать язык ru: {e}"))?;
            OcrEngine::TryCreateFromLanguage(&lang).map_err(|_| {
                "В Windows не установлен языковой пакет OCR для русского языка. Установите «Русский» в Параметрах Windows или выберите другой язык OCR.".to_string()
            })
        }
        "en" => {
            let lang = Language::CreateLanguage(&HSTRING::from("en-US"))
                .map_err(|e| format!("Не удалось создать язык en-US: {e}"))?;
            OcrEngine::TryCreateFromLanguage(&lang).map_err(|_| {
                "В Windows не установлен языковой пакет OCR для английского языка (en-US). Установите «English (United States)» в Параметрах Windows или выберите другой язык OCR.".to_string()
            })
        }
        _ => OcrEngine::TryCreateFromUserProfileLanguages()
            .map_err(|e| format!("Не удалось инициализировать OcrEngine: {e}")),
    }
}

#[cfg(windows)]
fn extract_word_boxes(result: &windows::Media::Ocr::OcrResult) -> Vec<TextBox> {
    let mut boxes = Vec::new();
    let Ok(lines) = result.Lines() else {
        return boxes;
    };
    let Ok(line_count) = lines.Size() else {
        return boxes;
    };
    for i in 0..line_count {
        let Ok(line) = lines.GetAt(i) else {
            continue;
        };
        let Ok(words) = line.Words() else {
            continue;
        };
        let Ok(word_count) = words.Size() else {
            continue;
        };
        for j in 0..word_count {
            let Ok(word) = words.GetAt(j) else {
                continue;
            };
            let Ok(rect) = word.BoundingRect() else {
                continue;
            };
            let Ok(text) = word.Text() else {
                continue;
            };
            let word_str = text.to_string_lossy();
            if word_str.trim().is_empty() {
                continue;
            }
            boxes.push(TextBox {
                x: rect.X,
                y: rect.Y,
                w: rect.Width,
                h: rect.Height,
                text: word_str.trim().to_string(),
            });
        }
    }
    boxes
}

#[cfg(windows)]
fn extract_grid_segments(result: &windows::Media::Ocr::OcrResult) -> Vec<TextBox> {
    let mut segments = Vec::new();
    let Ok(lines) = result.Lines() else {
        return segments;
    };
    let Ok(line_count) = lines.Size() else {
        return segments;
    };
    for i in 0..line_count {
        let Ok(line) = lines.GetAt(i) else {
            continue;
        };
        let Ok(words) = line.Words() else {
            continue;
        };
        let Ok(word_count) = words.Size() else {
            continue;
        };
        let mut current: Option<TextBox> = None;
        for j in 0..word_count {
            let Ok(word) = words.GetAt(j) else {
                continue;
            };
            let Ok(rect) = word.BoundingRect() else {
                continue;
            };
            let Ok(text) = word.Text() else {
                continue;
            };
            let word_str = text.to_string_lossy();
            if word_str.trim().is_empty() {
                continue;
            }
            if let Some(ref mut cur) = current {
                let ref_h = cur.h.max(rect.Height).max(1.0);
                let gap = rect.X - (cur.x + cur.w);
                let max_gap = ref_h * 1.35;
                if gap <= max_gap {
                    cur.text.push(' ');
                    cur.text.push_str(word_str.trim());
                    let right = (cur.x + cur.w).max(rect.X + rect.Width);
                    let bottom = (cur.y + cur.h).max(rect.Y + rect.Height);
                    cur.x = cur.x.min(rect.X);
                    cur.y = cur.y.min(rect.Y);
                    cur.w = right - cur.x;
                    cur.h = bottom - cur.y;
                    continue;
                }
                segments.push(cur.clone());
            }
            current = Some(TextBox {
                x: rect.X,
                y: rect.Y,
                w: rect.Width,
                h: rect.Height,
                text: word_str.trim().to_string(),
            });
        }
        if let Some(cur) = current {
            segments.push(cur);
        }
    }
    segments
}

#[cfg(windows)]
fn scan_windows_inventory_impl(
    cal: Calibration,
    language: &str,
    debug_dump: bool,
) -> Result<(Vec<String>, Option<String>), String> {
    use windows::Media::Ocr::OcrEngine;

    let (win_x, win_y, width, height, source) = resolve_warframe_client_rect()?;
    let engine = create_windows_ocr_engine(language)?;
    let (gx, gy, gw, gh) = cal.grid(width, height, false);
    if gw < 32 || gh < 32 {
        return Err("Область инвентаря слишком мала.".to_string());
    }
    let bgra = capture_screen_region_bgra(win_x + gx as i32, win_y + gy as i32, gw, gh)?;

    let pad = 16usize;
    let max_dim = OcrEngine::MaxImageDimension().unwrap_or(4096) as usize;
    let fits_2x = (gw * 2 + pad * 2) <= max_dim && (gh * 2 + pad * 2) <= max_dim;
    let scale = if height < 1800 && fits_2x { 2 } else { 1 };

    let (crop_buf, cw, ch) = preprocess_and_pad_bgra(&bgra, gw, gh, scale, pad);
    let result = run_windows_ocr(&engine, &crop_buf, cw, ch)?;
    let segments = extract_grid_segments(&result);
    let slots = group_grid_cards(segments, pad as f32, (ch - pad) as f32);

    let debug_path = if debug_dump {
        let raw_text = result.Text().map(|t| t.to_string_lossy()).unwrap_or_default();
        let meta = format!(
            "kind=inventory\nsource={source}\nwindow={win_x},{win_y} {width}x{height}\nroi={gx},{gy} {gw}x{gh}\nscale={scale}\nlanguage={language}\nraw_text={raw_text}\n"
        );
        save_debug_dump("inventory", &crop_buf, cw, ch, &meta, &slots)
    } else {
        None
    };

    Ok((slots, debug_path))
}

#[cfg(windows)]
fn scan_windows_impl(
    cal: Calibration,
    language: &str,
    debug_dump: bool,
) -> Result<(Vec<String>, Option<String>), String> {
    use windows::Media::Ocr::OcrEngine;

    let (win_x, win_y, width, height, source) = resolve_warframe_client_rect()?;
    let engine = create_windows_ocr_engine(language)?;
    let (sx, sy, sw, sh, card_w) = cal.rewards(width, height);
    if sw < 32 || sh < 12 {
        return Err("Область наград слишком мала.".to_string());
    }

    let bgra = capture_screen_region_bgra(win_x + sx as i32, win_y + sy as i32, sw, sh)?;
    let pad = 20usize;
    let max_dim = OcrEngine::MaxImageDimension().unwrap_or(4096) as usize;
    let desired_scale = if height < 900 { 3 } else { 2 };
    let scale = if (sw * desired_scale + pad * 2) <= max_dim
        && (sh * desired_scale + pad * 2) <= max_dim
    {
        desired_scale
    } else if (sw * 2 + pad * 2) <= max_dim && (sh * 2 + pad * 2) <= max_dim {
        2
    } else {
        1
    };

    let (crop_buf, cw, ch) = preprocess_and_pad_bgra(&bgra, sw, sh, scale, pad);
    let result = run_windows_ocr(&engine, &crop_buf, cw, ch)?;
    let words = extract_word_boxes(&result);
    let (is_odd, has_cross_boundary, mut slots) =
        bucket_relic_strip(words, (cw as f32) * 0.5, (card_w * (scale as f64)) as f32);

    // If any OCR word box crossed a hard slot wall (touching cards), re-OCR each slot in isolation
    // from the already-captured strip buffer so neighboring drops can never merge.
    if has_cross_boundary {
        let mut isolated = Vec::with_capacity(if is_odd { 3 } else { 4 });
        for (x0, x1) in relic_slot_x_ranges(sw, card_w, is_odd) {
            let slot_w = x1 - x0;
            let slot_bgra = crop_bgra_x_range(&bgra, sw, sh, x0, x1);
            let (slot_buf, scw, sch) = preprocess_and_pad_bgra(&slot_bgra, slot_w, sh, scale, pad);
            let slot_res = run_windows_ocr(&engine, &slot_buf, scw, sch)?;
            let text = clean_ocr_text(&slot_res.Text().map_err(|e| e.to_string())?.to_string_lossy());
            if text.chars().filter(|c| c.is_alphabetic()).count() >= 3 {
                isolated.push(text);
            }
        }
        if !isolated.is_empty() {
            slots = isolated;
        }
    }

    let debug_path = if debug_dump {
        let raw_text = result.Text().map(|t| t.to_string_lossy()).unwrap_or_default();
        let meta = format!(
            "kind=relics\nsource={source}\nwindow={win_x},{win_y} {width}x{height}\nroi={sx},{sy} {sw}x{sh}\nscale={scale}\nlayout={}\nisolated_fallback={has_cross_boundary}\nlanguage={language}\nraw_text={raw_text}\n",
            if is_odd { "odd-3" } else { "even-4" }
        );
        save_debug_dump("relics", &crop_buf, cw, ch, &meta, &slots)
    } else {
        None
    };

    Ok((slots, debug_path))
}

#[cfg(windows)]
fn scan_ppocr_relics_impl(cal: Calibration, debug_dump: bool) -> Result<(Vec<String>, Option<String>), String> {
    let (win_x, win_y, width, height, source) = resolve_warframe_client_rect()?;
    let (sx, sy, sw, sh, card_w) = cal.rewards(width, height);
    if sw < 32 || sh < 12 {
        return Err("Область наград слишком мала.".to_string());
    }
    let bgra = capture_screen_region_bgra(win_x + sx as i32, win_y + sy as i32, sw, sh)?;
    let pad = 20usize;
    let (img, padded_bgra, cw, ch) = bgra_to_padded_rgb_image(&bgra, sw, sh, pad)?;
    let (boxes, mut raw_text) = run_ppocr_boxes(&img)?;
    let (is_odd, has_cross_boundary, mut slots) =
        bucket_relic_strip(boxes, (cw as f32) * 0.5, card_w as f32);

    // DBNet detects full horizontal lines and can fuse adjacent reward cards into one polygon.
    // Whenever any detected polygon crosses a card boundary, re-run PP-OCRv5 per isolated slot.
    if has_cross_boundary {
        let mut isolated = Vec::with_capacity(if is_odd { 3 } else { 4 });
        let mut raw_parts = Vec::new();
        for (x0, x1) in relic_slot_x_ranges(sw, card_w, is_odd) {
            let slot_w = x1 - x0;
            let slot_bgra = crop_bgra_x_range(&bgra, sw, sh, x0, x1);
            let (slot_img, _, _, _) = bgra_to_padded_rgb_image(&slot_bgra, slot_w, sh, pad)?;
            let (slot_boxes, slot_raw) = run_ppocr_boxes(&slot_img)?;
            if !slot_raw.is_empty() {
                raw_parts.push(slot_raw);
            }
            let text = assemble_slot_text(slot_boxes);
            if text.chars().filter(|c| c.is_alphabetic()).count() >= 3 {
                isolated.push(text);
            }
        }
        if !isolated.is_empty() {
            slots = isolated;
            raw_text = raw_parts.join(" || ");
        }
    }

    let debug_path = if debug_dump {
        let meta = format!(
            "kind=relics\nengine=ppocr\nsource={source}\nwindow={win_x},{win_y} {width}x{height}\nroi={sx},{sy} {sw}x{sh}\nlayout={}\nisolated_fallback={has_cross_boundary}\nraw_text={raw_text}\n",
            if is_odd { "odd-3" } else { "even-4" }
        );
        save_debug_dump("relics", &padded_bgra, cw, ch, &meta, &slots)
    } else {
        None
    };

    Ok((slots, debug_path))
}

#[cfg(windows)]
fn scan_ppocr_inventory_impl(cal: Calibration, debug_dump: bool) -> Result<(Vec<String>, Option<String>), String> {
    let (win_x, win_y, width, height, source) = resolve_warframe_client_rect()?;
    let (gx, gy, gw, gh) = cal.grid(width, height, false);
    if gw < 32 || gh < 32 {
        return Err("Область инвентаря слишком мала.".to_string());
    }
    let bgra = capture_screen_region_bgra(win_x + gx as i32, win_y + gy as i32, gw, gh)?;
    let pad = 16usize;
    let (img, padded_bgra, cw, ch) = bgra_to_padded_rgb_image(&bgra, gw, gh, pad)?;
    let (boxes, raw_text) = run_ppocr_boxes(&img)?;
    let slots = group_grid_cards(boxes, pad as f32, (ch - pad) as f32);

    let debug_path = if debug_dump {
        let meta = format!(
            "kind=inventory\nengine=ppocr\nsource={source}\nwindow={win_x},{win_y} {width}x{height}\nroi={gx},{gy} {gw}x{gh}\nraw_text={raw_text}\n"
        );
        save_debug_dump("inventory", &padded_bgra, cw, ch, &meta, &slots)
    } else {
        None
    };

    Ok((slots, debug_path))
}

#[cfg(windows)]
fn scan_windows_relic_console_impl(
    cal: Calibration,
    language: &str,
    debug_dump: bool,
) -> Result<(Vec<String>, Option<String>), String> {
    use windows::Media::Ocr::OcrEngine;

    let (win_x, win_y, width, height, source) = resolve_warframe_client_rect()?;
    let engine = create_windows_ocr_engine(language)?;
    let (gx, gy, gw, gh) = cal.grid(width, height, true);
    if gw < 32 || gh < 32 {
        return Err("Область консоли реликвий слишком мала.".to_string());
    }
    let bgra = capture_screen_region_bgra(win_x + gx as i32, win_y + gy as i32, gw, gh)?;

    let pad = 16usize;
    let max_dim = OcrEngine::MaxImageDimension().unwrap_or(4096) as usize;
    let fits_2x = (gw * 2 + pad * 2) <= max_dim && (gh * 2 + pad * 2) <= max_dim;
    let scale = if height < 1800 && fits_2x { 2 } else { 1 };

    let (crop_buf, cw, ch) = preprocess_and_pad_bgra(&bgra, gw, gh, scale, pad);
    let result = run_windows_ocr(&engine, &crop_buf, cw, ch)?;
    let segments = extract_grid_segments(&result);
    let (slots, filtered_unowned) = group_relic_console_cards_with_bgra(
        segments,
        pad as f32,
        (ch - pad) as f32,
        &bgra,
        gw,
        gh,
        pad as f32,
        scale as f32,
    );

    let debug_path = if debug_dump {
        let raw_text = result.Text().map(|t| t.to_string_lossy()).unwrap_or_default();
        let meta = format!(
            "kind=relic_console\nsource={source}\nwindow={win_x},{win_y} {width}x{height}\nroi={gx},{gy} {gw}x{gh}\nscale={scale}\nlanguage={language}\nfiltered_unowned={filtered_unowned}\nraw_text={raw_text}\n"
        );
        save_debug_dump("relic_console", &crop_buf, cw, ch, &meta, &slots)
    } else {
        None
    };

    Ok((slots, debug_path))
}

#[cfg(windows)]
fn scan_ppocr_relic_console_impl(
    cal: Calibration,
    debug_dump: bool,
) -> Result<(Vec<String>, Option<String>), String> {
    let (win_x, win_y, width, height, source) = resolve_warframe_client_rect()?;
    let (gx, gy, gw, gh) = cal.grid(width, height, true);
    if gw < 32 || gh < 32 {
        return Err("Область консоли реликвий слишком мала.".to_string());
    }
    let bgra = capture_screen_region_bgra(win_x + gx as i32, win_y + gy as i32, gw, gh)?;
    let pad = 16usize;
    let (img, padded_bgra, cw, ch) = bgra_to_padded_rgb_image(&bgra, gw, gh, pad)?;
    let (boxes, raw_text) = run_ppocr_boxes(&img)?;
    let (slots, filtered_unowned) = group_relic_console_cards_with_bgra(
        boxes,
        pad as f32,
        (ch - pad) as f32,
        &bgra,
        gw,
        gh,
        pad as f32,
        1.0,
    );

    let debug_path = if debug_dump {
        let meta = format!(
            "kind=relic_console\nengine=ppocr\nsource={source}\nwindow={win_x},{win_y} {width}x{height}\nroi={gx},{gy} {gw}x{gh}\nfiltered_unowned={filtered_unowned}\nraw_text={raw_text}\n"
        );
        save_debug_dump("relic_console", &padded_bgra, cw, ch, &meta, &slots)
    } else {
        None
    };

    Ok((slots, debug_path))
}

#[cfg(not(windows))]
pub fn scan_relic_console_screen(_cal: Calibration,
    _language: &str,
    _engine_choice: &str,
    _debug_dump: bool,
) -> OcrScanResult {
    OcrScanResult {
        slots: Vec::new(),
        engine: "unsupported".to_string(),
        elapsed_ms: 0,
        warning: Some(
            "Локальный OCR поддерживается только на Windows (Windows.Media.Ocr / PP-OCRv5)."
                .to_string(),
        ),
        debug_path: None,
    }
}

#[cfg(not(windows))]
pub fn scan_screen(_cal: Calibration, _language: &str, _engine_choice: &str, _debug_dump: bool) -> OcrScanResult {
    OcrScanResult {
        slots: Vec::new(),
        engine: "unsupported".to_string(),
        elapsed_ms: 0,
        warning: Some(
            "Локальный OCR поддерживается только на Windows (Windows.Media.Ocr / PP-OCRv5)."
                .to_string(),
        ),
        debug_path: None,
    }
}

#[cfg(not(windows))]
pub fn scan_inventory_screen(_cal: Calibration,
    _language: &str,
    _engine_choice: &str,
    _debug_dump: bool,
) -> OcrScanResult {
    OcrScanResult {
        slots: Vec::new(),
        engine: "unsupported".to_string(),
        elapsed_ms: 0,
        warning: Some(
            "Локальный OCR поддерживается только на Windows (Windows.Media.Ocr / PP-OCRv5)."
                .to_string(),
        ),
        debug_path: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reward_strip_scales_for_16_9_and_21_9() {
        let (x16, y16, w16, h16, cw16) = reward_strip_box(1920, 1080);
        assert!(w16 > 900 && w16 < 1920);
        assert!(h16 > 60 && h16 < 100);
        assert_eq!(x16, (1920 - w16) / 2);
        assert!(y16 > 380 && y16 < 420);

        let (x21, _y21, w21, h21, cw21) = reward_strip_box(3440, 1440);
        assert!((cw21 / cw16 - (1440.0 / 1080.0)).abs() < 0.01);
        assert_eq!(x21, (3440 - w21) / 2);
        assert!(h21 > h16);
        assert_eq!(relic_slot_x_ranges(w16, cw16, false).len(), 4);
        assert_eq!(relic_slot_x_ranges(w16, cw16, true).len(), 3);
    }

    #[test]
    fn bucket_relic_strip_handles_odd_3_cards_multiline() {
        // Strip width = 4 * 480 = 1920, center = 960.
        // Odd 3 slots: [240..720], [720..1200], [1200..1680].
        let card_w = 480.0;
        let strip_cx = 960.0;
        let words = vec![
            TextBox { x: 320.0, y: 10.0, w: 90.0, h: 24.0, text: "Меса".into() },
            TextBox { x: 420.0, y: 10.0, w: 100.0, h: 24.0, text: "Прайм:".into() },
            TextBox { x: 370.0, y: 42.0, w: 110.0, h: 24.0, text: "Система".into() },
            TextBox { x: 860.0, y: 12.0, w: 95.0, h: 24.0, text: "Чертёж:".into() },
            TextBox { x: 965.0, y: 12.0, w: 95.0, h: 24.0, text: "Форма".into() },
            TextBox { x: 1310.0, y: 10.0, w: 85.0, h: 24.0, text: "Лекс".into() },
            TextBox { x: 1405.0, y: 10.0, w: 95.0, h: 24.0, text: "Прайм:".into() },
            TextBox { x: 1360.0, y: 42.0, w: 90.0, h: 24.0, text: "Ствол".into() },
        ];
        let (is_odd, has_cross, slots) = bucket_relic_strip(words, strip_cx, card_w);
        assert!(is_odd);
        assert!(!has_cross);
        assert_eq!(
            slots,
            vec![
                "Меса Прайм: Система",
                "Чертёж: Форма",
                "Лекс Прайм: Ствол",
            ]
        );
    }

    #[test]
    fn bucket_relic_strip_never_merges_touching_adjacent_cards_in_4_slot_layout() {
        // Strip width = 4 * 480 = 1920, center = 960.
        // Even 4 slots: [0..480], [480..960], [960..1440], [1440..1920].
        // Card 0 ends at x=476, Card 1 starts at x=484 (only 8px gap!).
        let card_w = 480.0;
        let strip_cx = 960.0;
        let words = vec![
            TextBox { x: 20.0, y: 10.0, w: 130.0, h: 24.0, text: "Чертёж:".into() },
            TextBox { x: 160.0, y: 10.0, w: 150.0, h: 24.0, text: "Калибан".into() },
            TextBox { x: 320.0, y: 10.0, w: 156.0, h: 24.0, text: "Прайм:".into() },
            TextBox { x: 484.0, y: 10.0, w: 130.0, h: 24.0, text: "Чертёж:".into() },
            TextBox { x: 624.0, y: 10.0, w: 150.0, h: 24.0, text: "Воруна".into() },
            TextBox { x: 784.0, y: 10.0, w: 156.0, h: 24.0, text: "Прайм:".into() },
            TextBox { x: 640.0, y: 42.0, w: 120.0, h: 24.0, text: "Каркас".into() },
            TextBox { x: 1120.0, y: 10.0, w: 110.0, h: 24.0, text: "Форма".into() },
            TextBox { x: 1520.0, y: 10.0, w: 90.0, h: 24.0, text: "Лекс".into() },
            TextBox { x: 1620.0, y: 10.0, w: 110.0, h: 24.0, text: "Прайм:".into() },
            TextBox { x: 1600.0, y: 42.0, w: 100.0, h: 24.0, text: "Ствол".into() },
        ];
        let (is_odd, has_cross, slots) = bucket_relic_strip(words, strip_cx, card_w);
        assert!(!is_odd);
        assert!(!has_cross);
        assert_eq!(
            slots,
            vec![
                "Чертёж: Калибан Прайм:",
                "Чертёж: Воруна Прайм: Каркас",
                "Форма",
                "Лекс Прайм: Ствол",
            ]
        );
    }

    #[test]
    fn bucket_relic_strip_flags_fused_dbnet_box_for_isolated_fallback() {
        let card_w = 480.0;
        let strip_cx = 960.0;
        // DBNet fused Slot 0 + Slot 1 into a single wide polygon spanning across x=480.
        let words = vec![
            TextBox {
                x: 40.0,
                y: 10.0,
                w: 880.0,
                h: 24.0,
                text: "Чертёж: Калибан Прайм Чертёж: Воруна Прайм".into(),
            },
            TextBox { x: 1020.0, y: 10.0, w: 200.0, h: 24.0, text: "Чертёж: Форма".into() },
            TextBox { x: 1520.0, y: 10.0, w: 260.0, h: 24.0, text: "Лекс Прайм: Ствол".into() },
        ];
        let (is_odd, has_cross, _) = bucket_relic_strip(words, strip_cx, card_w);
        assert!(!is_odd);
        assert!(has_cross);
    }

    #[test]
    fn group_grid_cards_attaches_to_nearest_column() {
        let segments = vec![
            TextBox { x: 20.0, y: 40.0, w: 120.0, h: 20.0, text: "Меса Прайм:".into() },
            TextBox { x: 180.0, y: 40.0, w: 120.0, h: 20.0, text: "Висп Прайм:".into() },
            TextBox { x: 40.0, y: 66.0, w: 80.0, h: 20.0, text: "Система".into() },
            TextBox { x: 200.0, y: 66.0, w: 80.0, h: 20.0, text: "Каркас".into() },
            TextBox { x: 10.0, y: 26.0, w: 20.0, h: 16.0, text: "O3".into() },
        ];
        let cards = group_grid_cards(segments, 16.0, 400.0);
        assert_eq!(cards, vec!["Меса Прайм: Система", "Висп Прайм: Каркас"]);
    }

    #[test]
    fn group_grid_cards_drops_clipped_bottom_row() {
        let segments = vec![
            // Row 1 (complete, 2 lines)
            TextBox { x: 20.0, y: 60.0, w: 140.0, h: 20.0, text: "Чертёж: Меса Прайм:".into() },
            TextBox { x: 40.0, y: 84.0, w: 80.0, h: 20.0, text: "Система".into() },
            TextBox { x: 200.0, y: 60.0, w: 140.0, h: 20.0, text: "Лекс Прайм:".into() },
            TextBox { x: 220.0, y: 84.0, w: 70.0, h: 20.0, text: "Ствол".into() },
            // Row 2 (bottom clipped: first card has trailing ":", second lost ":" via OCR)
            TextBox { x: 20.0, y: 375.0, w: 150.0, h: 20.0, text: "Чертёж: Эмбер Прайм:".into() },
            TextBox { x: 200.0, y: 375.0, w: 150.0, h: 20.0, text: "Чертёж: Воруна Прайм".into() },
        ];
        let cards = group_grid_cards(segments, 16.0, 400.0);
        assert_eq!(cards, vec!["Чертёж: Меса Прайм: Система", "Лекс Прайм: Ствол"]);
    }

    #[test]
    fn group_relic_console_cards_preserves_short_relic_codes() {
        let segments = vec![
            TextBox { x: 20.0, y: 40.0, w: 60.0, h: 20.0, text: "Лит".into() },
            TextBox { x: 30.0, y: 64.0, w: 32.0, h: 20.0, text: "A1".into() },
            TextBox { x: 160.0, y: 40.0, w: 120.0, h: 20.0, text: "Акси S15".into() },
            TextBox { x: 10.0, y: 24.0, w: 18.0, h: 16.0, text: "12".into() },
        ];
        let cards = group_relic_console_cards(segments, 16.0, 400.0);
        assert_eq!(cards, vec!["Лит A1", "Акси S15"]);
    }

    #[test]
    fn group_relic_console_cards_skips_gray_unowned_relics() {
        let w = 420usize;
        let h = 240usize;
        let mut bgra = vec![0u8; w * h * 4];
        // Dark UI background.
        for px in bgra.as_chunks_mut::<4>().0 {
            px[0] = 28;
            px[1] = 24;
            px[2] = 22;
            px[3] = 255;
        }
        let paint_rect = |buf: &mut [u8], x0: usize, y0: usize, x1: usize, y1: usize, r: u8, g: u8, b: u8| {
            for y in y0..y1 {
                for x in x0..x1 {
                    let off = (y * w + x) * 4;
                    buf[off] = b;
                    buf[off + 1] = g;
                    buf[off + 2] = r;
                    buf[off + 3] = 255;
                }
            }
        };
        // Card 1 (owned): golden/bronze relic icon above text at x=60..140, y=60..130.
        paint_rect(&mut bgra, 60, 60, 140, 130, 185, 145, 78);
        // Card 2 (unowned): desaturated gray relic icon above text at x=250..330, y=60..130.
        paint_rect(&mut bgra, 250, 60, 330, 130, 96, 98, 95);

        // Test at scale = 1.0 (PP-OCR coordinates with pad = 16).
        let pad = 16.0f32;
        let segments_1x = vec![
            TextBox { x: 55.0 + pad, y: 150.0 + pad, w: 90.0, h: 18.0, text: "Акси S15".into() },
            TextBox { x: 245.0 + pad, y: 150.0 + pad, w: 90.0, h: 18.0, text: "Лит A1".into() },
        ];
        let (owned_1x, skipped_1x) = group_relic_console_cards_with_bgra(
            segments_1x,
            pad,
            h as f32 + pad,
            &bgra,
            w,
            h,
            pad,
            1.0,
        );
        assert_eq!(owned_1x, vec!["Акси S15"]);
        assert_eq!(skipped_1x, 1);

        // Test at scale = 2.0 (Windows OCR 2x upscale coordinates with pad = 16).
        let segments_2x = vec![
            TextBox { x: 55.0 * 2.0 + pad, y: 150.0 * 2.0 + pad, w: 180.0, h: 36.0, text: "Акси S15".into() },
            TextBox { x: 245.0 * 2.0 + pad, y: 150.0 * 2.0 + pad, w: 180.0, h: 36.0, text: "Лит A1".into() },
        ];
        let (owned_2x, skipped_2x) = group_relic_console_cards_with_bgra(
            segments_2x,
            pad,
            (h * 2) as f32 + pad,
            &bgra,
            w,
            h,
            pad,
            2.0,
        );
        assert_eq!(owned_2x, vec!["Акси S15"]);
        assert_eq!(skipped_2x, 1);
    }
}


#[derive(Clone, Copy, serde::Deserialize)]
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub struct Calibration {
    scale: i32,
    x: i32,
    y: i32,
}

#[cfg(any(windows, test))]
impl Calibration {
    fn factor(self) -> f64 {
        self.scale.clamp(75, 125) as f64 / 100.0
    }

    fn axis(self, start: usize, size: usize, limit: usize, shift: i32) -> (usize, usize) {
        let center = limit as f64 / 2.0;
        let size = ((size as f64 * self.factor()).round() as usize).min(limit);
        let offset = center + (start as f64 - center) * self.factor() + shift as f64;
        (offset.round().clamp(0.0, (limit - size) as f64) as usize, size)
    }

    fn grid(self, w: usize, h: usize, console: bool) -> (usize, usize, usize, usize) {
        let (x, y, width, height) = if console {
            relic_console_grid_box(w, h)
        } else {
            inventory_grid_box(w, h)
        };
        let (x, width) = self.axis(x, width, w, self.x);
        let (y, height) = self.axis(y, height, h, self.y);
        (x, y, width, height)
    }

    fn rewards(self, w: usize, h: usize) -> (usize, usize, usize, usize, f64) {
        let (x, y, width, height, card) = reward_strip_box(w, h);
        let (x, width) = self.axis(x, width, w, self.x);
        let (y, height) = self.axis(y, height, h, self.y);
        (x, y, width, height, card * self.factor())
    }
}

#[cfg(windows)]
pub fn preview(cal: Calibration, mode: &str) -> Result<(i32, i32, u32, u32), String> {
    let (left, top, w, h, _) = resolve_warframe_client_rect()?;
    let (x, y, width, height) = match mode {
        "F9" => {
            let (x, y, width, height, _) = cal.rewards(w, h);
            (x, y, width, height)
        }
        "F10" => cal.grid(w, h, false),
        "F11" => cal.grid(w, h, true),
        _ => return Err("Неизвестная область OCR".into()),
    };
    Ok((left + x as i32, top + y as i32, width as u32, height as u32))
}

#[test]
fn calibration_preserves_defaults_and_bounds() {
    for (w, h) in [(1920, 1080), (3440, 1440), (5120, 1440)] {
        let cal = Calibration { scale: 100, x: 0, y: 0 };
        assert_eq!(cal.rewards(w, h), reward_strip_box(w, h));
        assert_eq!(cal.grid(w, h, false), inventory_grid_box(w, h));
        assert_eq!(cal.grid(w, h, true), relic_console_grid_box(w, h));
        for scale in [75, 125] {
            let cal = Calibration { scale, x: -400, y: 400 };
            let (x, y, width, height, _) = cal.rewards(w, h);
            for (x, y, width, height) in [(x,y,width,height), cal.grid(w,h,false), cal.grid(w,h,true)] {
                assert!(x + width <= w && y + height <= h);
            }
        }
    }
}
