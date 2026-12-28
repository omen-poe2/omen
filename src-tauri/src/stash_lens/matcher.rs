//! Multi-core pure-Rust template matcher for stackables, uncut gems, and
//! multi-cell / 1x1 unique items across Stash, Inventory, and Reward windows.

use crate::stash_lens::detect::{
    detect_slots_from_components, extract_region_components, filter_header_icon_indices,
    rect_overlap, reward_grid_cluster_mask, reward_search_region, slot_in_search_bound,
    ImageIntegrals, RectI, FULL_IMAGE_REGION, REF_H, REWARD_GEOMETRIES, REWARD_REGION,
};
use crate::stash_lens::digits::{detect_orb_tier_strokes, read_stack_count, read_uncut_gem_level};
use crate::stash_lens::templates::{
    rgb_to_full_and_coarse, rgb_to_gem_vec, rgb_to_unique_vec24, rgb_to_unique_vec48,
    LensTemplateIndex, StackableTemplate, UniqueTemplate, COARSE_VEC_LEN, FULL_VEC_LEN,
    STACKABLE_BG,
};
use image::imageops::{resize, FilterType};
use image::{Rgb, RgbImage};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

pub const COARSE_SHORTLIST: usize = 32;
pub const MATCH_THRESHOLD: f32 = 0.74;
pub const FORGEMARK_THRESHOLD: f32 = 0.68;
pub const REFINED_THRESHOLD: f32 = 0.80;
pub const ESSENCE_REFINED_THRESHOLD: f32 = 0.70;
pub const GEM_THRESHOLD: f32 = 0.70;
pub const GEM_MARGIN: f32 = 0.06;

pub const UNIQUE_MATCH_THRESHOLD: f32 = 0.55;
pub const UNIQUE_MATCH_MARGIN: f32 = 0.12;
pub const UNIQUE_MULTI_MATCH_THRESHOLD: f32 = 0.60;
pub const UNIQUE_MULTI_MATCH_MARGIN: f32 = 0.14;
pub const UNIQUE_FLASK_MATCH_THRESHOLD: f32 = 0.50;
pub const UNIQUE_FLASK_MATCH_MARGIN: f32 = 0.28;

const UNIQUE_TABLET_NAMES: &[&str] = &[
    "The Grand Project",
    "Visions of Paradise",
    "Unforeseen Consequences",
    "Freedom of Faith",
    "Clear Skies",
    "Wraeclast Besieged",
    "Cruel Hegemony",
    "Season of the Hunt",
    "Mastered Domain",
];

#[derive(Debug, Clone, Copy)]
pub struct CellStats {
    pub std: f32,
    pub bright_frac: f32,
    pub p95: f32,
}

#[derive(Debug, Clone)]
pub struct MatchedSlot {
    pub rect: RectI,
    pub name: String,
    pub base_type: String,
    pub category: String,
    pub icon_url: String,
    pub is_unique: bool,
    pub score: f32,
    pub count: u32,
}

#[derive(Debug, Clone)]
pub struct PanelMatchOutcome {
    pub slots: Vec<MatchedSlot>,
    pub occupied_cells: usize,
    pub unmatched_cells: usize,
    pub unrecognized_rects: Vec<RectI>,
    pub tried_rects: Vec<RectI>,
}

/// Fast 4-way unrolled dot product for SIMD auto-vectorization.
#[inline]
pub fn dot_f32(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len().min(b.len());
    let mut s0 = 0.0f32;
    let mut s1 = 0.0f32;
    let mut s2 = 0.0f32;
    let mut s3 = 0.0f32;
    let chunks = n / 4;
    let mut i = 0usize;
    for _ in 0..chunks {
        s0 += a[i] * b[i];
        s1 += a[i + 1] * b[i + 1];
        s2 += a[i + 2] * b[i + 2];
        s3 += a[i + 3] * b[i + 3];
        i += 4;
    }
    let mut rem = 0.0f32;
    while i < n {
        rem += a[i] * b[i];
        i += 1;
    }
    (s0 + s1) + (s2 + s3) + rem
}

/// Fast sub-image RGB crop clamped safely to image boundaries.
pub fn crop_rgb(img: &RgbImage, rect: RectI) -> Option<RgbImage> {
    let clamped = rect.clamp_to(img.width(), img.height())?;
    let w = clamped.w as u32;
    let h = clamped.h as u32;
    let src_w = img.width() as usize;
    let src_raw = img.as_raw();
    let mut dst = vec![0u8; (w * h * 3) as usize];
    let row_bytes = (w as usize) * 3;
    let x0_bytes = (clamped.x as usize) * 3;
    for row in 0..(h as usize) {
        let src_off = ((clamped.y as usize) + row) * src_w * 3 + x0_bytes;
        let dst_off = row * row_bytes;
        dst[dst_off..dst_off + row_bytes]
            .copy_from_slice(&src_raw[src_off..src_off + row_bytes]);
    }
    RgbImage::from_raw(w, h, dst)
}

/// Compute interior cell luminance stats `(std, bright_frac, p95)` on a 32x32 resize
/// ignoring the 3px outer border ring.
pub fn compute_cell_stats(cell: &RgbImage) -> CellStats {
    let small = resize(cell, 32, 32, FilterType::Triangle);
    let raw = small.as_raw();
    let mut vals = Vec::with_capacity(26 * 26);
    let mut sum = 0.0f32;
    let mut bright_cnt = 0usize;

    for y in 3..29usize {
        for x in 3..29usize {
            let p = (y * 32 + x) * 3;
            let lum = (raw[p] as f32 + raw[p + 1] as f32 + raw[p + 2] as f32) * (1.0 / 3.0);
            vals.push(lum);
            sum += lum;
            if lum > 90.0 {
                bright_cnt += 1;
            }
        }
    }

    let n = vals.len() as f32;
    let mean = sum / n;
    let mut var = 0.0f32;
    for &v in &vals {
        let d = v - mean;
        var += d * d;
    }
    let std = (var / n).sqrt();
    vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let p95_idx = ((vals.len() as f32 * 0.95) as usize).min(vals.len() - 1);
    let p95 = vals[p95_idx];

    CellStats {
        std,
        bright_frac: bright_cnt as f32 / n,
        p95,
    }
}

#[inline]
pub fn cell_occupied(stats: CellStats, w: u32, h: u32) -> bool {
    w >= 8 && h >= 8 && (stats.std > 8.0 || stats.bright_frac > 0.04)
}

/// Calibrated PoE 2 ghost placeholder suppression (Essences, Omens, 1080p vs 1440p).
pub fn is_ghost_dim(stats: CellStats, cell_w: u32, name: Option<&str>) -> bool {
    if cell_w < 8 {
        return true;
    }
    if let Some(n) = name {
        if n.contains("Essence of ") {
            return stats.bright_frac < 0.03 && stats.p95 < 90.0;
        }
    }
    if cell_w < 64 && stats.bright_frac < 0.02 && stats.p95 < 60.0 {
        return true;
    }
    if let Some(n) = name {
        if n.starts_with("Omen of ") {
            return stats.bright_frac < 0.005 && stats.p95 < 90.0;
        }
    }
    stats.bright_frac < 0.005 && stats.p95 < 60.0
}

#[inline]
fn is_count_ghost(stats: CellStats) -> bool {
    stats.bright_frac < 0.05 && stats.p95 < 90.0
}

fn build_cell_crops(cell: &RgbImage) -> Vec<RgbImage> {
    let w = cell.width();
    let h = cell.height();
    if w < 8 || h < 8 {
        return Vec::new();
    }
    let mut crops = Vec::with_capacity(5);
    crops.push(cell.clone());

    // Bottom-80%-masked crop (handles oversized icons like Gemcutter's Prism and bottom pills)
    let cut_y = ((h as f32 * 0.80) as u32).min(h);
    if cut_y < h {
        let mut masked = cell.clone();
        for y in cut_y..h {
            for x in 0..w {
                masked.put_pixel(x, y, Rgb(STACKABLE_BG));
            }
        }
        crops.push(masked);
    }

    // Center insets: 5%, 11%, 18%
    for frac in [0.05f32, 0.11, 0.18] {
        let mx = (w as f32 * frac) as i32;
        let my = (h as f32 * frac) as i32;
        let cw = w as i32 - 2 * mx;
        let ch = h as i32 - 2 * my;
        if cw >= 8 && ch >= 8 {
            if let Some(sub) = crop_rgb(cell, RectI::new(mx, my, cw, ch)) {
                crops.push(sub);
            }
        }
    }
    crops
}

fn strip_tier_prefix(name: &str) -> &str {
    name.strip_prefix("Greater ")
        .or_else(|| name.strip_prefix("Perfect "))
        .or_else(|| name.strip_prefix("Lesser "))
        .unwrap_or(name)
}

fn has_tier_prefix(name: &str) -> bool {
    name.starts_with("Greater ") || name.starts_with("Perfect ") || name.starts_with("Lesser ")
}

fn resolve_tier_choice(candidates: &[usize], stackables: &[StackableTemplate], cell: &RgbImage) -> usize {
    if candidates.len() <= 1 {
        return candidates[0];
    }
    let first_base = strip_tier_prefix(&stackables[candidates[0]].name);
    let all_same_base = candidates
        .iter()
        .all(|&idx| strip_tier_prefix(&stackables[idx].name) == first_base);
    if !all_same_base {
        return candidates[0];
    }
    let strokes = detect_orb_tier_strokes(cell);
    let want_prefix = match strokes {
        3 => Some("Perfect "),
        2 => Some("Greater "),
        _ => None,
    };
    for &idx in candidates {
        let name = &stackables[idx].name;
        match want_prefix {
            Some(pref) if name.starts_with(pref) => return idx,
            None if !has_tier_prefix(name) => return idx,
            _ => {}
        }
    }
    candidates[0]
}

/// Two-stage 1x1 stackable matching (`16x16` coarse top-32 -> `32x32` full RGB)
/// across all 5 cell crop variants, with tied-tier stroke resolution.
pub fn match_stackable_cell(
    cell: &RgbImage,
    stackables: &[StackableTemplate],
    allowed: Option<&[usize]>,
    threshold: f32,
) -> Option<(usize, f32)> {
    if stackables.is_empty() {
        return None;
    }
    let crops = build_cell_crops(cell);
    if crops.is_empty() {
        return None;
    }

    let n_allowed = allowed.map(|a| a.len()).unwrap_or(stackables.len());
    if n_allowed == 0 {
        return None;
    }

    let mut best_score = threshold;
    let mut best_indices: Vec<usize> = Vec::new();
    let mut coarse_buf: Vec<(f32, usize)> = Vec::with_capacity(n_allowed);
    let mut full_buf: Vec<(f32, usize)> = Vec::with_capacity(COARSE_SHORTLIST.min(n_allowed));

    for crop in &crops {
        let (full_vec, coarse_vec) = rgb_to_full_and_coarse(crop);

        full_buf.clear();
        if n_allowed > COARSE_SHORTLIST {
            coarse_buf.clear();
            if let Some(allow) = allowed {
                for &idx in allow {
                    let cs = dot_f32(&stackables[idx].coarse_vec, &coarse_vec);
                    coarse_buf.push((cs, idx));
                }
            } else {
                for (idx, st) in stackables.iter().enumerate() {
                    let cs = dot_f32(&st.coarse_vec, &coarse_vec);
                    coarse_buf.push((cs, idx));
                }
            }
            let k = COARSE_SHORTLIST;
            coarse_buf.select_nth_unstable_by(k - 1, |a, b| {
                b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal)
            });
            for &(_, idx) in &coarse_buf[..k] {
                let fs = dot_f32(&stackables[idx].full_vec, &full_vec);
                full_buf.push((fs, idx));
            }
        } else if let Some(allow) = allowed {
            for &idx in allow {
                let fs = dot_f32(&stackables[idx].full_vec, &full_vec);
                full_buf.push((fs, idx));
            }
        } else {
            for (idx, st) in stackables.iter().enumerate() {
                let fs = dot_f32(&st.full_vec, &full_vec);
                full_buf.push((fs, idx));
            }
        }

        let mut top = f32::NEG_INFINITY;
        for &(fs, _) in &full_buf {
            if fs > top {
                top = fs;
            }
        }
        if top > best_score + 0.005 {
            best_score = top;
            best_indices.clear();
            for &(fs, idx) in &full_buf {
                if fs >= top - 0.005 {
                    best_indices.push(idx);
                }
            }
            best_indices.sort_by(|&a, &b| {
                let sa = full_buf.iter().find(|x| x.1 == a).map(|x| x.0).unwrap_or(0.0);
                let sb = full_buf.iter().find(|x| x.1 == b).map(|x| x.0).unwrap_or(0.0);
                sb.partial_cmp(&sa).unwrap_or(std::cmp::Ordering::Equal)
            });
        }
    }

    if best_indices.is_empty() {
        return None;
    }
    let winner = resolve_tier_choice(&best_indices, stackables, cell);
    Some((winner, best_score))
}

fn max_coarse_score(vec: &[f32; COARSE_VEC_LEN], stackables: &[StackableTemplate], allowed: &[usize]) -> f32 {
    let mut best = f32::NEG_INFINITY;
    for &idx in allowed {
        let s = dot_f32(&stackables[idx].coarse_vec, vec);
        if s > best {
            best = s;
        }
    }
    best
}

fn is_relaxed_refined_item(st: &StackableTemplate) -> bool {
    if st.name.contains("Essence")
        || st.name.ends_with(" Tablet")
        || UNIQUE_TABLET_NAMES.iter().any(|&u| u == st.name)
    {
        return true;
    }
    matches!(
        st.category.as_str(),
        "Currency" | "Ritual" | "Omens" | "Essences" | "Forgemarks" | "PrecursorTablets" | "UniqueTablets"
    )
}

fn is_always_refine_shortlist_cat(cat: &str) -> bool {
    matches!(
        cat,
        "Ritual"
            | "Omens"
            | "Essences"
            | "Currency"
            | "Fragments"
            | "Breach"
            | "Delirium"
            | "Verisium"
            | "Abyss"
            | "Expedition"
            | "PrecursorTablets"
            | "UniqueTablets"
            | "Forgemarks"
    )
}

/// Hierarchical offset refinement for remaining unmatched occupied slots.
fn refine_unmatched_slots(
    img: &RgbImage,
    integrals: &ImageIntegrals,
    rects: &[RectI],
    stackables: &[StackableTemplate],
    allowed: &[usize],
    taken: &mut Vec<(f32, f32)>,
    scale: f32,
) -> HashMap<usize, (RectI, RgbImage, usize, f32)> {
    let mut out = HashMap::new();
    if rects.is_empty() || stackables.is_empty() || allowed.is_empty() {
        return out;
    }

    let radius = (24.0 * scale).round().max(6.0) as i32;
    let step = ((4.0 * scale).round() as i32).max(2);
    let fine = (step / 2).max(2);

    let always_cats: Vec<usize> = allowed
        .iter()
        .copied()
        .filter(|&i| is_always_refine_shortlist_cat(&stackables[i].category))
        .collect();

    // Parallel per-rect candidate offset search + full 32x32 match
    let n_rects = rects.len();
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 8)
        .min(n_rects);
    let chunk_size = (n_rects + threads - 1) / threads;

    let mut per_rect_best: Vec<(usize, Vec<(RectI, RgbImage, usize, f32)>)> = Vec::with_capacity(n_rects);

    std::thread::scope(|s| {
        let mut handles = Vec::new();
        for (chunk_idx, chunk) in rects.chunks(chunk_size.max(1)).enumerate() {
            let base_idx = chunk_idx * chunk_size.max(1);
            let always_ref = &always_cats;
            handles.push(s.spawn(move || {
                let mut local = Vec::with_capacity(chunk.len());
                for (off_i, &rect) in chunk.iter().enumerate() {
                    let r_idx = base_idx + off_i;
                    // Per-rect template shortlist: top-256 coarse at center + always_cats
                    let center_vec = integrals.coarse_box_vector(rect);
                    let mut scored: Vec<(f32, usize)> = allowed
                        .iter()
                        .map(|&idx| (dot_f32(&stackables[idx].coarse_vec, &center_vec), idx))
                        .collect();
                    let top_k = 256.min(scored.len());
                    if scored.len() > top_k {
                        scored.select_nth_unstable_by(top_k - 1, |a, b| {
                            b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal)
                        });
                        scored.truncate(top_k);
                    }
                    let mut short_set: HashSet<usize> = scored.into_iter().map(|(_, i)| i).collect();
                    for &i in always_ref {
                        short_set.insert(i);
                    }
                    let shortlist: Vec<usize> = short_set.into_iter().collect();

                    // Stage 1: coarse 2*step grid
                    let mut cands: Vec<(f32, i32, i32)> = Vec::new();
                    let mut tried: HashSet<(i32, i32)> = HashSet::new();
                    let s2 = step * 2;
                    let mut dy = -radius;
                    while dy <= radius {
                        let mut dx = -radius;
                        while dx <= radius {
                            if dx != 0 || dy != 0 {
                                tried.insert((dx, dy));
                                let r = RectI::new(rect.x + dx, rect.y + dy, rect.w, rect.h);
                                let cv = integrals.coarse_box_vector(r);
                                let sc = max_coarse_score(&cv, stackables, &shortlist);
                                cands.push((sc, dx, dy));
                            }
                            dx += s2;
                        }
                        dy += s2;
                    }
                    cands.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

                    // Stage 2: expand top 6 by +-step
                    let top6: Vec<(i32, i32)> = cands.iter().take(6).map(|&(_, x, y)| (x, y)).collect();
                    for (bx, by) in top6 {
                        for fy in [-step, 0, step] {
                            for fx in [-step, 0, step] {
                                let off = (bx + fx, by + fy);
                                if off == (0, 0) || !tried.insert(off) {
                                    continue;
                                }
                                let r = RectI::new(rect.x + off.0, rect.y + off.1, rect.w, rect.h);
                                let cv = integrals.coarse_box_vector(r);
                                let sc = max_coarse_score(&cv, stackables, &shortlist);
                                cands.push((sc, off.0, off.1));
                            }
                        }
                    }
                    cands.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

                    // Stage 3: fine expansion around top 6, pruned to top 12 by coarse score
                    let fine_offs = [-fine, -1, 0, 1, fine];
                    let coarse_fine = [-fine, 0, fine];
                    let mut expanded_set: HashSet<(i32, i32)> = HashSet::new();
                    let mut expanded_scored: Vec<(f32, i32, i32)> = Vec::new();
                    for (rank, &(_, bx, by)) in cands.iter().take(6).enumerate() {
                        let offs: &[i32] = if rank < 2 { &fine_offs } else { &coarse_fine };
                        for &fy in offs {
                            for &fx in offs {
                                let off = (bx + fx, by + fy);
                                if expanded_set.insert(off) {
                                    let r = RectI::new(rect.x + off.0, rect.y + off.1, rect.w, rect.h);
                                    let cv = integrals.coarse_box_vector(r);
                                    let sc = max_coarse_score(&cv, stackables, &shortlist);
                                    expanded_scored.push((sc, off.0, off.1));
                                }
                            }
                        }
                    }
                    expanded_scored
                        .sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
                    expanded_scored.truncate(12);

                    // Full 32x32 matching on top 12 offsets
                    let mut hits_for_rect = Vec::new();
                    for &(_, dx, dy) in &expanded_scored {
                        let r = RectI::new(rect.x + dx, rect.y + dy, rect.w, rect.h);
                        let Some(cell) = crop_rgb(img, r) else {
                            continue;
                        };
                        if let Some((tmpl_idx, score)) =
                            match_stackable_cell(&cell, stackables, Some(allowed), ESSENCE_REFINED_THRESHOLD)
                        {
                            let st = &stackables[tmpl_idx];
                            if st.name.starts_with("Uncut ") {
                                continue;
                            }
                            if score < REFINED_THRESHOLD && !is_relaxed_refined_item(st) {
                                continue;
                            }
                            hits_for_rect.push((r, cell, tmpl_idx, score));
                        }
                    }
                    local.push((r_idx, hits_for_rect));
                }
                local
            }));
        }
        for h in handles {
            if let Ok(v) = h.join() {
                per_rect_best.extend(v);
            }
        }
    });

    per_rect_best.sort_by_key(|(idx, _)| *idx);
    let taken_dist = 20.0 * scale;
    for (r_idx, candidates) in per_rect_best {
        let mut best: Option<(RectI, RgbImage, usize, f32)> = None;
        for (r, cell, tmpl_idx, score) in candidates {
            let cx = r.cx();
            let cy = r.cy();
            if taken
                .iter()
                .any(|&(tx, ty)| (cx - tx).abs() < taken_dist && (cy - ty).abs() < taken_dist)
            {
                continue;
            }
            if best.as_ref().map(|b| score > b.3).unwrap_or(true) {
                best = Some((r, cell, tmpl_idx, score));
            }
        }
        if let Some(winner) = best {
            taken.push((winner.0.cx(), winner.0.cy()));
            out.insert(r_idx, winner);
        }
    }

    out
}

/// Match a single cell as an Uncut Skill / Spirit / Support Gem with local offset
/// alignment and Roman-numeral level detection.
pub fn match_uncut_gem(
    img: &RgbImage,
    rect: RectI,
    uncut_gems: &[(String, [f32; FULL_VEC_LEN])],
) -> Option<(String, f32, RectI, RgbImage)> {
    if uncut_gems.is_empty() {
        return None;
    }
    let radius = ((rect.w as f32 * 0.14).round() as i32).max(2);
    let step = ((rect.w as f32 * 0.05).round() as i32).max(1);

    let mut offsets: Vec<(i32, i32)> = Vec::new();
    let mut d = -radius;
    while d <= radius {
        offsets.push((0, d));
        if d != 0 {
            offsets.push((d, 0));
        }
        d += step;
    }

    let score_cell = |cell: &RgbImage| -> Vec<f32> {
        let gv = rgb_to_gem_vec(cell);
        uncut_gems.iter().map(|(_, tv)| dot_f32(tv, &gv)).collect()
    };

    let mut all_scored: Vec<(RectI, RgbImage, Vec<f32>)> = Vec::with_capacity(offsets.len() + 16);
    let mut cross_max = f32::NEG_INFINITY;
    let mut best_cross_off = (0i32, 0i32);
    let mut seen_off: HashSet<(i32, i32)> = HashSet::new();

    for &(dx, dy) in &offsets {
        seen_off.insert((dx, dy));
        let r = RectI::new(rect.x + dx, rect.y + dy, rect.w, rect.h);
        let Some(cell) = crop_rgb(img, r) else {
            continue;
        };
        let sc = score_cell(&cell);
        let m = sc.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        if m > cross_max {
            cross_max = m;
            best_cross_off = (dx, dy);
        }
        all_scored.push((r, cell, sc));
    }

    if cross_max < 0.42 {
        return None;
    }

    // 3x3 step neighborhood around cross winner
    for dy in [-step, 0, step] {
        for dx in [-step, 0, step] {
            let off = (best_cross_off.0 + dx, best_cross_off.1 + dy);
            if !seen_off.insert(off) {
                continue;
            }
            let r = RectI::new(rect.x + off.0, rect.y + off.1, rect.w, rect.h);
            let Some(cell) = crop_rgb(img, r) else {
                continue;
            };
            let sc = score_cell(&cell);
            all_scored.push((r, cell, sc));
        }
    }

    // Center inset crops on the top 3 offsets
    let mut order: Vec<usize> = (0..all_scored.len()).collect();
    order.sort_by(|&a, &b| {
        let ma = all_scored[a].2.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let mb = all_scored[b].2.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        mb.partial_cmp(&ma).unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut inset_entries = Vec::new();
    for &idx in order.iter().take(3) {
        let (r0, ref base_cell, _) = all_scored[idx];
        for extra_crop in build_cell_crops(base_cell).into_iter().skip(1) {
            let sc = score_cell(&extra_crop);
            inset_entries.push((r0, base_cell.clone(), sc));
        }
    }
    all_scored.extend(inset_entries);

    // Best score per gem type
    let mut best_by_type: Vec<(usize, f32, RectI, RgbImage)> = Vec::with_capacity(uncut_gems.len());
    for ti in 0..uncut_gems.len() {
        let mut best_s = f32::NEG_INFINITY;
        let mut best_k = 0usize;
        for (k, entry) in all_scored.iter().enumerate() {
            if entry.2[ti] > best_s {
                best_s = entry.2[ti];
                best_k = k;
            }
        }
        best_by_type.push((ti, best_s, all_scored[best_k].0, all_scored[best_k].1.clone()));
    }
    best_by_type.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    let (win_ti, win_score, aligned_rect, aligned_cell) = &best_by_type[0];
    let second_score = best_by_type.get(1).map(|x| x.1).unwrap_or(0.0);
    if *win_score < GEM_THRESHOLD || (*win_score - second_score) < GEM_MARGIN {
        return None;
    }

    let level = read_uncut_gem_level(aligned_cell);
    if level.is_none() && *win_score < 0.75 {
        return None;
    }

    let kind = &uncut_gems[*win_ti].0;
    let name = match level {
        Some(lv) => format!("Uncut {} Gem (Level {})", kind, lv),
        None => format!("Uncut {} Gem (level unread)", kind),
    };
    Some((name, *win_score, *aligned_rect, aligned_cell.clone()))
}

fn extract_gem_level_from_name(name: &str) -> Option<u8> {
    let start = name.find("(Level ")? + 7;
    let end = name[start..].find(')')? + start;
    name[start..end].parse::<u8>().ok()
}

fn replace_gem_level_in_name(name: &str, level: u8) -> String {
    if let Some(pos) = name.find(" (") {
        format!("{} (Level {})", &name[..pos], level)
    } else {
        format!("{} (Level {})", name, level)
    }
}

/// Propagate strong Skill Gem tab row-consensus levels to unread gems on the same row.
fn apply_gem_row_consensus(hits: &mut [Option<MatchedSlot>], img_width: u32, scale: f32) {
    let pitch_y = 66.5 * scale;
    let max_x = img_width as f32 * 0.45;
    let mut rows: Vec<Vec<usize>> = Vec::new();

    for (i, h) in hits.iter().enumerate() {
        let Some(slot) = h else {
            continue;
        };
        if !slot.name.starts_with("Uncut ") || (slot.rect.x as f32) >= max_x {
            continue;
        }
        let cy = slot.rect.cy();
        if let Some(row) = rows.iter_mut().find(|r| {
            let r0 = hits[r[0]].as_ref().unwrap().rect;
            (cy - r0.cy()).abs() <= 0.4 * pitch_y
        }) {
            row.push(i);
        } else {
            rows.push(vec![i]);
        }
    }

    for row in rows {
        let mut counts: HashMap<u8, usize> = HashMap::new();
        let mut total_read = 0usize;
        for &idx in &row {
            if let Some(lv) = extract_gem_level_from_name(&hits[idx].as_ref().unwrap().name) {
                *counts.entry(lv).or_insert(0) += 1;
                total_read += 1;
            }
        }
        let Some((&best_lv, &best_cnt)) = counts.iter().max_by_key(|&(_, &c)| c) else {
            continue;
        };
        let strong = (best_cnt >= 3 && (best_cnt as f32) >= 0.75 * total_read as f32)
            || (best_cnt >= 2 && best_cnt == total_read);
        if !strong {
            continue;
        }
        let override_misread = best_cnt >= 4 && (best_cnt as f32) >= 0.80 * total_read as f32;
        for &idx in &row {
            let slot = hits[idx].as_mut().unwrap();
            if slot.name.contains("(level unread)") || override_misread {
                slot.name = replace_gem_level_in_name(&slot.name, best_lv);
            }
        }
    }
}

/// Unique acceptance bar `(score, margin)` per footprint, with small-cell relaxation (`<64px`).
pub fn unique_bar(fp: (u8, u8), cell_px: Option<f32>) -> (f32, f32) {
    let (mut thr, mut mar) = match fp {
        (1, 1) => (UNIQUE_MATCH_THRESHOLD, UNIQUE_MATCH_MARGIN),
        (1, 2) => (UNIQUE_FLASK_MATCH_THRESHOLD, UNIQUE_FLASK_MATCH_MARGIN),
        _ => (UNIQUE_MULTI_MATCH_THRESHOLD, UNIQUE_MULTI_MATCH_MARGIN),
    };
    if let Some(cp) = cell_px {
        if cp < 64.0 {
            thr -= 0.03;
            mar = (mar - 0.02).max(0.08);
        }
    }
    (thr, mar)
}

/// Full acceptance gate for a unique candidate (base bar + score-tiered margin relief
/// for multi-cell gear).
pub fn unique_accepts(fp: (u8, u8), score: f32, margin: f32, cell_px: Option<f32>) -> bool {
    let (thr, mar) = unique_bar(fp, cell_px);
    if score >= thr && margin >= mar {
        return true;
    }
    if fp == (1, 1) || fp == (1, 2) {
        return false;
    }
    if score >= 0.68 {
        return margin >= 0.08;
    }
    if score >= 0.64 {
        return margin >= 0.105;
    }
    if score >= 0.57 {
        return margin >= 0.16;
    }
    false
}

/// Score one unique vector against all templates of a footprint, returning
/// `(best_idx, best_score, second_distinct_name_score)`.
fn unique_best_from_vec(vec: &[f32], templates: &[UniqueTemplate], coarse: bool) -> Option<(usize, f32, f32)> {
    if templates.is_empty() {
        return None;
    }
    let mut best_idx = 0usize;
    let mut best_s = f32::NEG_INFINITY;
    let mut top3: [(usize, f32); 4] = [(0, f32::NEG_INFINITY); 4];

    for (idx, t) in templates.iter().enumerate() {
        let tv = if coarse { &t.coarse24 } else { &t.full48 };
        let s = dot_f32(tv, vec);
        if s > best_s {
            best_s = s;
            best_idx = idx;
        }
        // Keep top 4 to safely find second distinct name past normal/desat pairs
        if s > top3[3].1 {
            top3[3] = (idx, s);
            let mut k = 3;
            while k > 0 && top3[k].1 > top3[k - 1].1 {
                top3.swap(k, k - 1);
                k -= 1;
            }
        }
    }

    let best_name = &templates[best_idx].name;
    let mut second_s = 0.0f32;
    for &(idx, s) in &top3 {
        if s.is_finite() && templates[idx].name != *best_name {
            second_s = s;
            break;
        }
    }
    Some((best_idx, best_s, second_s))
}

fn score_unique24(crop: &RgbImage, templates: &[UniqueTemplate]) -> Option<(usize, f32, f32)> {
    let v = rgb_to_unique_vec24(crop);
    unique_best_from_vec(&v, templates, true)
}

fn score_unique48(crop: &RgbImage, templates: &[UniqueTemplate]) -> Option<(usize, f32, f32)> {
    let v = rgb_to_unique_vec48(crop);
    unique_best_from_vec(&v, templates, false)
}

fn near_dup_rect(rect: RectI, tried: &[RectI]) -> bool {
    tried.iter().any(|&t| {
        if rect_overlap(rect, t) <= 0.7 {
            return false;
        }
        let rw = rect.w as f32 / t.w.max(1) as f32;
        let rh = rect.h as f32 / t.h.max(1) as f32;
        rw > 0.9 && rw < 1.11 && rh > 0.9 && rh < 1.11
    })
}

fn needs_stack_count(name: &str, is_unique: bool) -> bool {
    !(is_unique
        || name.starts_with("Uncut ")
        || UNIQUE_TABLET_NAMES.iter().any(|&u| u == name))
}

#[derive(Clone)]
struct UniqueRawCand {
    origin_idx: usize,
    inside: Vec<usize>,
    rect: RectI,
    crop: RgbImage,
}

struct UniqueAcceptedCand {
    score: f32,
    origin_idx: usize,
    inside: Vec<usize>,
    rect: RectI,
    crop: RgbImage,
    slot: MatchedSlot,
}

/// Core matching pipeline over a list of candidate slot rects in a single panel.
pub fn scan_slots_core(
    img: &RgbImage,
    integrals: &ImageIntegrals,
    raw_slots: &[RectI],
    index: &LensTemplateIndex,
    reward_mode: bool,
    is_cropped: bool,
    read_counts: bool,
    skip_rects: &[RectI],
    tried_rects: &[RectI],
    deadline: Option<Instant>,
) -> PanelMatchOutcome {
    let past_deadline = || deadline.map(|d| Instant::now() > d).unwrap_or(false);
    let scale = if is_cropped {
        crate::stash_lens::detect::estimate_cropped_scale(img.width(), img.height())
    } else {
        img.height() as f32 / REF_H
    };

    // 1. Crop & filter occupied cells
    let mut occupied: Vec<(RgbImage, RectI, CellStats)> = Vec::new();
    for &r in raw_slots {
        let Some(clamped) = r.clamp_to(img.width(), img.height()) else {
            continue;
        };
        if skip_rects.iter().any(|&s| rect_overlap(clamped, s) > 0.6) {
            continue;
        }
        let Some(cell) = crop_rgb(img, clamped) else {
            continue;
        };
        let stats = compute_cell_stats(&cell);
        if cell_occupied(stats, cell.width(), cell.height()) {
            occupied.push((cell, clamped, stats));
        }
    }

    if occupied.is_empty() {
        return PanelMatchOutcome {
            slots: Vec::new(),
            occupied_cells: 0,
            unmatched_cells: 0,
            unrecognized_rects: Vec::new(),
            tried_rects: Vec::new(),
        };
    }

    let single_allowed: Vec<usize> = index
        .stackables
        .iter()
        .enumerate()
        .filter(|(_, st)| {
            if reward_mode && st.category.starts_with("Unique") {
                return false;
            }
            true
        })
        .map(|(i, _)| i)
        .collect();

    let forgemark_allowed: Vec<usize> = single_allowed
        .iter()
        .copied()
        .filter(|&i| index.stackables[i].category == "Forgemarks")
        .collect();

    // 2. Parallel direct 1x1 stackable match across occupied cells
    let n_occ = occupied.len();
    let mut hits: Vec<Option<MatchedSlot>> = vec![None; n_occ];
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 8)
        .min(n_occ);
    let chunk_size = (n_occ + threads - 1) / threads;

    std::thread::scope(|s| {
        let mut handles = Vec::new();
        for (chunk_idx, chunk) in occupied.chunks(chunk_size.max(1)).enumerate() {
            let base = chunk_idx * chunk_size.max(1);
            let allowed_ref = &single_allowed;
            let forge_ref = &forgemark_allowed;
            let stack_ref = &index.stackables;
            handles.push(s.spawn(move || {
                let mut local = Vec::with_capacity(chunk.len());
                for (j, (cell, rect, _stats)) in chunk.iter().enumerate() {
                    let mut m = match_stackable_cell(cell, stack_ref, Some(allowed_ref), MATCH_THRESHOLD);
                    if m.is_none() && !forge_ref.is_empty() {
                        m = match_stackable_cell(cell, stack_ref, Some(forge_ref), FORGEMARK_THRESHOLD);
                    }
                    let slot = m.map(|(idx, score)| {
                        let st = &stack_ref[idx];
                        MatchedSlot {
                            rect: *rect,
                            name: st.name.clone(),
                            base_type: String::new(),
                            category: st.category.clone(),
                            icon_url: st.icon_url.clone(),
                            is_unique: st.category.starts_with("Unique"),
                            score,
                            count: 1,
                        }
                    });
                    local.push((base + j, slot));
                }
                local
            }));
        }
        for h in handles {
            if let Ok(v) = h.join() {
                for (idx, slot) in v {
                    hits[idx] = slot;
                }
            }
        }
    });

    // 3. Offset refinement pass on remaining unmatched non-ghost slots
    let mut searched_indices: Vec<usize> = (0..n_occ)
        .filter(|&i| {
            hits[i].is_none()
                && !is_ghost_dim(occupied[i].2, occupied[i].0.width(), None)
                && !near_dup_rect(occupied[i].1, tried_rects)
        })
        .collect();

    let prune_over = if reward_mode { 8 } else { 32 };
    if searched_indices.len() > prune_over && !single_allowed.is_empty() {
        let mut ranked: Vec<(f32, usize)> = searched_indices
            .iter()
            .map(|&i| {
                let cv = integrals.coarse_box_vector(occupied[i].1);
                (max_coarse_score(&cv, &index.stackables, &single_allowed), i)
            })
            .collect();
        ranked.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut kept = Vec::new();
        for (sc, idx) in ranked {
            if sc < 0.38 {
                continue;
            }
            if kept
                .iter()
                .any(|&k: &usize| rect_overlap(occupied[idx].1, occupied[k].1) > 0.45)
            {
                continue;
            }
            kept.push(idx);
            if kept.len() >= 32 {
                break;
            }
        }
        searched_indices = kept;
    }

    let mut out_tried: Vec<RectI> = searched_indices.iter().map(|&i| occupied[i].1).collect();

    if !past_deadline() && !searched_indices.is_empty() {
        let mut taken: Vec<(f32, f32)> = hits
            .iter()
            .filter_map(|h| h.as_ref().map(|s| (s.rect.cx(), s.rect.cy())))
            .collect();
        let search_rects: Vec<RectI> = searched_indices.iter().map(|&i| occupied[i].1).collect();
        let refined = refine_unmatched_slots(
            img,
            integrals,
            &search_rects,
            &index.stackables,
            &single_allowed,
            &mut taken,
            scale,
        );
        for (local_i, (new_rect, new_cell, tmpl_idx, score)) in refined {
            let occ_i = searched_indices[local_i];
            let stats = compute_cell_stats(&new_cell);
            let st = &index.stackables[tmpl_idx];
            occupied[occ_i] = (new_cell, new_rect, stats);
            hits[occ_i] = Some(MatchedSlot {
                rect: new_rect,
                name: st.name.clone(),
                base_type: String::new(),
                category: st.category.clone(),
                icon_url: st.icon_url.clone(),
                is_unique: st.category.starts_with("Unique"),
                score,
                count: 1,
            });
        }
    }

    // 4. Uncut Gem dedicated pass over still-unmatched cells
    if !index.uncut_gems.is_empty() && !past_deadline() {
        let mut gem_taken: Vec<(f32, f32)> = hits
            .iter()
            .filter_map(|h| h.as_ref().map(|s| (s.rect.cx(), s.rect.cy())))
            .collect();
        let gem_cand_idx: Vec<usize> = (0..n_occ)
            .filter(|&i| {
                hits[i].is_none()
                    && !near_dup_rect(occupied[i].1, tried_rects)
                    && !is_ghost_dim(occupied[i].2, occupied[i].0.width(), None)
            })
            .collect();

        if !gem_cand_idx.is_empty() {
            let mut gem_found: Vec<(usize, String, f32, RectI, RgbImage)> = Vec::new();
            let g_threads = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
                .clamp(1, 8)
                .min(gem_cand_idx.len());
            let g_chunk = (gem_cand_idx.len() + g_threads - 1) / g_threads;
            std::thread::scope(|s| {
                let mut handles = Vec::new();
                for chunk in gem_cand_idx.chunks(g_chunk.max(1)) {
                    let occ_ref = &occupied;
                    let gems_ref = &index.uncut_gems;
                    handles.push(s.spawn(move || {
                        let mut local = Vec::new();
                        for &i in chunk {
                            if let Some((name, score, aligned, cell)) =
                                match_uncut_gem(img, occ_ref[i].1, gems_ref)
                            {
                                local.push((i, name, score, aligned, cell));
                            }
                        }
                        local
                    }));
                }
                for h in handles {
                    if let Ok(v) = h.join() {
                        gem_found.extend(v);
                    }
                }
            });
            gem_found.sort_by_key(|x| x.0);
            let dist = 20.0 * scale;
            for (i, name, score, aligned, cell) in gem_found {
                let cx = aligned.cx();
                let cy = aligned.cy();
                if gem_taken
                    .iter()
                    .any(|&(tx, ty)| (cx - tx).abs() < dist && (cy - ty).abs() < dist)
                {
                    continue;
                }
                let stats = compute_cell_stats(&cell);
                occupied[i] = (cell, aligned, stats);
                hits[i] = Some(MatchedSlot {
                    rect: aligned,
                    name,
                    base_type: String::new(),
                    category: "UncutGems".to_string(),
                    icon_url: String::new(),
                    is_unique: false,
                    score,
                    count: 1,
                });
                gem_taken.push((cx, cy));
            }
            if !reward_mode {
                apply_gem_row_consensus(&mut hits, img.width(), scale);
            }
        }
    }

    // 5. Multi-cell Unique pass
    let mut consumed: HashSet<usize> = HashSet::new();
    let mut unique_hit_idx: HashSet<usize> = HashSet::new();

    if !past_deadline() && !index.uniques_by_fp.is_empty() {
        let multi_fps: Vec<(u8, u8)> = index
            .uniques_by_fp
            .keys()
            .copied()
            .filter(|&fp| fp != (1, 1))
            .collect();

        if !multi_fps.is_empty() {
            let mut ws: Vec<i32> = occupied.iter().map(|(_, r, _)| r.w).collect();
            let mut hs: Vec<i32> = occupied.iter().map(|(_, r, _)| r.h).collect();
            ws.sort_unstable();
            hs.sort_unstable();
            let pitch_x = ws[ws.len() / 2] as f32;
            let pitch_y = hs[hs.len() / 2] as f32;
            let centers: Vec<(f32, f32)> = occupied.iter().map(|(_, r, _)| (r.cx(), r.cy())).collect();

            let mut by_fp_raw: HashMap<(u8, u8), Vec<UniqueRawCand>> = HashMap::new();
            for i in 0..n_occ {
                if hits[i].is_some() && !reward_mode {
                    continue;
                }
                let r = occupied[i].1;
                for &(cols, rows) in &multi_fps {
                    let uw = (r.w as f32 + (cols as f32 - 1.0) * pitch_x * 1.02) as i32;
                    let uh = (r.h as f32 + (rows as f32 - 1.0) * pitch_y * 1.02) as i32;
                    let urect = RectI::new(r.x, r.y, uw, uh);
                    if urect.x + urect.w > img.width() as i32 + 4
                        || urect.y + urect.h > img.height() as i32 + 4
                    {
                        continue;
                    }
                    let inside: Vec<usize> = centers
                        .iter()
                        .enumerate()
                        .filter(|&(_, &(cx, cy))| {
                            cx >= (urect.x - 2) as f32
                                && cx < (urect.x + urect.w + 2) as f32
                                && cy >= (urect.y - 2) as f32
                                && cy < (urect.y + urect.h + 2) as f32
                        })
                        .map(|(j, _)| j)
                        .collect();

                    let min_cells = ((cols as f32 * rows as f32 * 0.5).min(3.0)).ceil() as usize;
                    if inside.len() < min_cells.max(1) {
                        continue;
                    }
                    if inside.iter().any(|&j| hits[j].is_some()) {
                        if !reward_mode {
                            continue;
                        }
                        let blocked = inside.iter().any(|&j| {
                            hits[j]
                                .as_ref()
                                .map(|h| h.score >= 0.80 && !h.is_unique)
                                .unwrap_or(false)
                        });
                        if blocked {
                            continue;
                        }
                    }
                    if reward_mode && near_dup_rect(urect, tried_rects) {
                        continue;
                    }
                    if integrals.slot_bg_fraction(urect) < 0.18 {
                        continue;
                    }
                    let Some(crop) = crop_rgb(img, urect) else {
                        continue;
                    };
                    by_fp_raw.entry((cols, rows)).or_default().push(UniqueRawCand {
                        origin_idx: i,
                        inside,
                        rect: urect,
                        crop,
                    });
                }
            }

            let fp_jobs: Vec<((u8, u8), Vec<UniqueRawCand>)> = by_fp_raw.into_iter().collect();
            let mut accepted_all: Vec<UniqueAcceptedCand> = Vec::new();

            std::thread::scope(|s| {
                let mut handles = Vec::new();
                for (fp, raw_list) in &fp_jobs {
                    let fp = *fp;
                    let Some(templates) = index.uniques_by_fp.get(&fp) else {
                        continue;
                    };
                    handles.push(s.spawn(move || {
                        let mut local_tried = Vec::new();
                        let mut local_acc = Vec::new();

                        // Initial 24x24 score
                        let mut scored: Vec<(usize, Option<(usize, f32, f32)>)> = raw_list
                            .iter()
                            .enumerate()
                            .map(|(k, c)| (k, score_unique24(&c.crop, templates)))
                            .collect();

                        // Dedupe overlapping twins keeping best initial
                        if scored.len() > 12 {
                            scored.sort_by(|a, b| {
                                let sa = a.1.map(|x| x.1).unwrap_or(-1.0);
                                let sb = b.1.map(|x| x.1).unwrap_or(-1.0);
                                sb.partial_cmp(&sa).unwrap_or(std::cmp::Ordering::Equal)
                            });
                            let mut kept: Vec<(usize, Option<(usize, f32, f32)>)> = Vec::new();
                            for item in scored {
                                if kept.iter().any(|k| {
                                    rect_overlap(raw_list[item.0].rect, raw_list[k.0].rect) > 0.7
                                }) {
                                    continue;
                                }
                                kept.push(item);
                            }
                            scored = kept;
                        }
                        if scored.len() > 64 {
                            scored.sort_by(|a, b| {
                                let sa = a.1.map(|x| x.1).unwrap_or(-1.0);
                                let sb = b.1.map(|x| x.1).unwrap_or(-1.0);
                                sb.partial_cmp(&sa).unwrap_or(std::cmp::Ordering::Equal)
                            });
                            scored.truncate(64);
                        }

                        for &(k, _) in &scored {
                            local_tried.push(raw_list[k].rect);
                        }

                        let gate = if fp == (1, 2) { 0.30 } else { 0.38 };
                        let mut live: Vec<(usize, (usize, f32, f32), RectI, RgbImage)> = scored
                            .into_iter()
                            .filter_map(|(k, opt)| {
                                let res = opt?;
                                if res.1 >= gate {
                                    Some((k, res, raw_list[k].rect, raw_list[k].crop.clone()))
                                } else {
                                    None
                                }
                            })
                            .collect();

                        // Dedupe live twins (>0.5 overlap) & cap at 16
                        live.sort_by(|a, b| {
                            b.1 .1
                                .partial_cmp(&a.1 .1)
                                .unwrap_or(std::cmp::Ordering::Equal)
                        });
                        let mut live_dedup: Vec<(usize, (usize, f32, f32), RectI, RgbImage)> =
                            Vec::new();
                        for item in live {
                            if live_dedup
                                .iter()
                                .any(|u| rect_overlap(item.2, u.2) > 0.5)
                            {
                                continue;
                            }
                            live_dedup.push(item);
                            if live_dedup.len() >= 16 {
                                break;
                            }
                        }

                        let step_x = ((pitch_x * 0.09) as i32).max(3);
                        let step_y = ((pitch_y * 0.09) as i32).max(3);

                        for (k, mut best_u, mut best_rect, mut best_crop) in live_dedup {
                            if best_u.1 < 0.90 && !past_deadline() {
                                let orig = raw_list[k].rect;
                                // Stage 1: cross (1x2 flasks) or 2D coarse grid (other multi-cell)
                                let mut s1_best_rect = orig;
                                let mut s1_best_score = best_u.1;
                                if fp == (1, 2) {
                                    for n in -7..=7 {
                                        if n == 0 {
                                            continue;
                                        }
                                        let r = RectI::new(orig.x, orig.y + n * step_y, orig.w, orig.h);
                                        if let Some(c) = crop_rgb(img, r) {
                                            if let Some(tb) = score_unique24(&c, templates) {
                                                if tb.1 > s1_best_score {
                                                    s1_best_score = tb.1;
                                                    s1_best_rect = r;
                                                }
                                                if tb.1 > best_u.1 {
                                                    best_u = tb;
                                                    best_rect = r;
                                                    best_crop = c;
                                                }
                                            }
                                        }
                                    }
                                    for n in -3..=3 {
                                        if n == 0 {
                                            continue;
                                        }
                                        let r = RectI::new(orig.x + n * step_x, orig.y, orig.w, orig.h);
                                        if let Some(c) = crop_rgb(img, r) {
                                            if let Some(tb) = score_unique24(&c, templates) {
                                                if tb.1 > s1_best_score {
                                                    s1_best_score = tb.1;
                                                    s1_best_rect = r;
                                                }
                                                if tb.1 > best_u.1 {
                                                    best_u = tb;
                                                    best_rect = r;
                                                    best_crop = c;
                                                }
                                            }
                                        }
                                    }
                                } else {
                                    for ny in [-4, -2, 0, 2, 4] {
                                        for nx in [-4, -2, 0, 2, 4] {
                                            if nx == 0 && ny == 0 {
                                                continue;
                                            }
                                            let r = RectI::new(
                                                orig.x + nx * step_x,
                                                orig.y + ny * step_y,
                                                orig.w,
                                                orig.h,
                                            );
                                            if let Some(c) = crop_rgb(img, r) {
                                                if let Some(tb) = score_unique24(&c, templates) {
                                                    if tb.1 > s1_best_score {
                                                        s1_best_score = tb.1;
                                                        s1_best_rect = r;
                                                    }
                                                    if tb.1 > best_u.1 {
                                                        best_u = tb;
                                                        best_rect = r;
                                                        best_crop = c;
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }

                                // Stage 2: 3x3 step neighborhood around stage-1 winner
                                let cx = s1_best_rect.x;
                                let cy = s1_best_rect.y;
                                for dy in [-step_y, 0, step_y] {
                                    for dx in [-step_x, 0, step_x] {
                                        let r = RectI::new(cx + dx, cy + dy, orig.w, orig.h);
                                        if r == orig {
                                            continue;
                                        }
                                        if let Some(c) = crop_rgb(img, r) {
                                            if let Some(tb) = score_unique24(&c, templates) {
                                                if tb.1 > best_u.1 {
                                                    best_u = tb;
                                                    best_rect = r;
                                                    best_crop = c;
                                                }
                                            }
                                        }
                                    }
                                }

                                // Stage 3: inset variants at winner
                                let insets: &[f32] = if fp == (1, 2) { &[-0.04, 0.05] } else { &[0.05] };
                                let wr = best_rect;
                                for &ins in insets {
                                    let ix = (wr.w as f32 * ins) as i32;
                                    let iy = (wr.h as f32 * ins) as i32;
                                    let r = RectI::new(wr.x + ix, wr.y + iy, wr.w - 2 * ix, wr.h - 2 * iy);
                                    if let Some(c) = crop_rgb(img, r) {
                                        if let Some(tb) = score_unique24(&c, templates) {
                                            if tb.1 > best_u.1 {
                                                best_u = tb;
                                                best_rect = r;
                                                best_crop = c;
                                            }
                                        }
                                    }
                                }

                                // Fine 1-2px stage for 1x2 flasks
                                if fp == (1, 2) && best_u.1 >= 0.40 {
                                    let fx_step = (step_x / 3).max(1);
                                    let fy_step = (step_y / 3).max(1);
                                    let base = best_rect;
                                    let mut dy = -step_y;
                                    while dy <= step_y {
                                        let mut dx = -step_x;
                                        while dx <= step_x {
                                            if dx != 0 || dy != 0 {
                                                let r = RectI::new(base.x + dx, base.y + dy, base.w, base.h);
                                                if let Some(c) = crop_rgb(img, r) {
                                                    if let Some(tb) = score_unique24(&c, templates) {
                                                        if tb.1 > best_u.1 {
                                                            best_u = tb;
                                                            best_rect = r;
                                                            best_crop = c;
                                                        }
                                                    }
                                                }
                                            }
                                            dx += fx_step;
                                        }
                                        dy += fy_step;
                                    }
                                }
                            }

                            // Exact 48x48 rescore before acceptance bar
                            let Some((win_i, win_s, second_s)) = score_unique48(&best_crop, templates) else {
                                continue;
                            };
                            let top_min_y = if is_cropped { 0.02 } else { 0.10 } * img.height() as f32;
                            let navy_ok = !reward_mode
                                || (integrals.slot_bg_fraction(best_rect) >= 0.20
                                    && (best_rect.y as f32) >= top_min_y);
                            let cell_px = best_rect.w as f32 / fp.0.max(1) as f32;
                            if navy_ok && unique_accepts(fp, win_s, win_s - second_s, Some(cell_px)) {
                                let tmpl = &templates[win_i];
                                local_acc.push(UniqueAcceptedCand {
                                    score: win_s,
                                    origin_idx: raw_list[k].origin_idx,
                                    inside: raw_list[k].inside.clone(),
                                    rect: best_rect,
                                    crop: best_crop,
                                    slot: MatchedSlot {
                                        rect: best_rect,
                                        name: tmpl.name.clone(),
                                        base_type: tmpl.base_type.clone(),
                                        category: tmpl.category.clone(),
                                        icon_url: tmpl.icon_url.clone(),
                                        is_unique: true,
                                        score: win_s,
                                        count: 1,
                                    },
                                });
                            }
                        }
                        (local_tried, local_acc)
                    }));
                }

                for h in handles {
                    if let Ok((t, a)) = h.join() {
                        out_tried.extend(t);
                        accepted_all.extend(a);
                    }
                }
            });

            // Greedy score-descending acceptance (swallows weaker 1x1 hits inside footprint)
            accepted_all.sort_by(|a, b| {
                b.score
                    .partial_cmp(&a.score)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            let mut accepted_origins: HashSet<usize> = HashSet::new();
            for cand in accepted_all {
                if accepted_origins.contains(&cand.origin_idx)
                    || cand.inside.iter().any(|j| accepted_origins.contains(j))
                {
                    continue;
                }
                let stats = compute_cell_stats(&cand.crop);
                occupied[cand.origin_idx] = (cand.crop, cand.rect, stats);
                hits[cand.origin_idx] = Some(cand.slot);
                unique_hit_idx.insert(cand.origin_idx);
                accepted_origins.insert(cand.origin_idx);
                for &j in &cand.inside {
                    if j != cand.origin_idx && !accepted_origins.contains(&j) {
                        if reward_mode {
                            hits[j] = None;
                        }
                        consumed.insert(j);
                    }
                }
            }
        }
    }

    // 6. 1x1 Unique pass (jewels, charms, rings, amulets, relics)
    if !past_deadline() {
        if let Some(u1_templates) = index.uniques_by_fp.get(&(1, 1)) {
            let cand_idx: Vec<usize> = (0..n_occ)
                .filter(|&i| {
                    hits[i].is_none()
                        && !consumed.contains(&i)
                        && !(reward_mode && near_dup_rect(occupied[i].1, tried_rects))
                        && (!reward_mode || !is_ghost_dim(occupied[i].2, occupied[i].0.width(), None))
                })
                .collect();

            if reward_mode {
                for &i in &cand_idx {
                    out_tried.push(occupied[i].1);
                }
            }

            let thr = if reward_mode {
                UNIQUE_MULTI_MATCH_THRESHOLD
            } else {
                UNIQUE_MATCH_THRESHOLD
            };
            let mar = if reward_mode {
                UNIQUE_MULTI_MATCH_MARGIN
            } else {
                UNIQUE_MATCH_MARGIN
            };

            let mut u1_results: Vec<(usize, Option<(usize, f32, f32)>, Option<RectI>)> = Vec::new();
            if !cand_idx.is_empty() {
                let u_threads = std::thread::available_parallelism()
                    .map(|n| n.get())
                    .unwrap_or(4)
                    .clamp(1, 8)
                    .min(cand_idx.len());
                let u_chunk = (cand_idx.len() + u_threads - 1) / u_threads;
                std::thread::scope(|s| {
                    let mut handles = Vec::new();
                    for chunk in cand_idx.chunks(u_chunk.max(1)) {
                        let occ_ref = &occupied;
                        handles.push(s.spawn(move || {
                            let mut local = Vec::with_capacity(chunk.len());
                            for &i in chunk {
                                if reward_mode && integrals.slot_bg_fraction(occ_ref[i].1) < 0.20 {
                                    local.push((i, None, None));
                                    continue;
                                }
                                let mut best = score_unique48(&occ_ref[i].0, u1_templates);
                                let mut best_rect = None;
                                // Light alignment rescue in reward mode for shifted 1x1 charms/rings
                                if reward_mode {
                                    if let Some((_, sc0, _)) = best {
                                        if sc0 >= 0.20 && sc0 < thr && !past_deadline() {
                                            let st = ((6.0 * scale).round() as i32).max(3);
                                            let orig = occ_ref[i].1;
                                            let mut c_best_s = sc0;
                                            let mut c_off = (0i32, 0i32);
                                            for dy in [-2 * st, -st, 0, st] {
                                                for dx in [-st, 0, st] {
                                                    if dx == 0 && dy == 0 {
                                                        continue;
                                                    }
                                                    let r = RectI::new(orig.x + dx, orig.y + dy, orig.w, orig.h);
                                                    if let Some(c) = crop_rgb(img, r) {
                                                        if let Some(tb) = score_unique24(&c, u1_templates) {
                                                            if tb.1 > c_best_s {
                                                                c_best_s = tb.1;
                                                                c_off = (dx, dy);
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                            if c_off != (0, 0) && c_best_s >= 0.42 {
                                                let r = RectI::new(orig.x + c_off.0, orig.y + c_off.1, orig.w, orig.h);
                                                if let Some(c) = crop_rgb(img, r) {
                                                    if let Some(exact) = score_unique48(&c, u1_templates) {
                                                        if exact.1 > sc0 {
                                                            best = Some(exact);
                                                            best_rect = Some(r);
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                local.push((i, best, best_rect));
                            }
                            local
                        }));
                    }
                    for h in handles {
                        if let Ok(v) = h.join() {
                            u1_results.extend(v);
                        }
                    }
                });
            }

            for (i, res_opt, aligned_r) in u1_results {
                let Some((win_i, win_s, second_s)) = res_opt else {
                    continue;
                };
                if win_s >= thr && (win_s - second_s) >= mar {
                    let tmpl = &u1_templates[win_i];
                    let r = aligned_r.unwrap_or(occupied[i].1);
                    hits[i] = Some(MatchedSlot {
                        rect: r,
                        name: tmpl.name.clone(),
                        base_type: tmpl.base_type.clone(),
                        category: tmpl.category.clone(),
                        icon_url: tmpl.icon_url.clone(),
                        is_unique: true,
                        score: win_s,
                        count: 1,
                    });
                    unique_hit_idx.insert(i);
                }
            }
        }
    }

    // 7. Ghost placeholder, slot-bg, and full-screen header-band rejection
    let ref_cell = 72.0 * scale;
    for i in 0..n_occ {
        let Some(ref slot) = hits[i] else {
            continue;
        };
        let is_multi_unique = unique_hit_idx.contains(&i)
            && ((slot.rect.w as f32) > 1.3 * ref_cell || (slot.rect.h as f32) > 1.3 * ref_cell);
        if is_multi_unique {
            continue;
        }
        let stats = occupied[i].2;
        let bg_bad = integrals.slot_bg_fraction(slot.rect) < 0.14 && stats.bright_frac < 0.25;
        let header_bad = !is_cropped
            && !slot.name.contains("Essence of ")
            && (slot.rect.y as f32) < 0.125 * img.height() as f32;
        if bg_bad || header_bad || is_ghost_dim(stats, occupied[i].0.width(), Some(&slot.name)) {
            hits[i] = None;
        }
    }

    // 8. Collect matched slots, count real occupied cells, and read stack counts in parallel
    let mut matched_idx: Vec<usize> = Vec::new();
    let mut real_occupied = 0usize;
    let mut unrecognized_rects = Vec::new();
    for i in 0..n_occ {
        if consumed.contains(&i) {
            continue;
        }
        if hits[i].is_some() {
            matched_idx.push(i);
            real_occupied += 1;
        } else if !is_count_ghost(occupied[i].2) {
            real_occupied += 1;
            unrecognized_rects.push(occupied[i].1);
        }
    }

    let mut final_slots: Vec<MatchedSlot> = matched_idx
        .iter()
        .map(|&i| hits[i].clone().unwrap())
        .collect();

    if read_counts && !final_slots.is_empty() {
        let countable: Vec<usize> = final_slots
            .iter()
            .enumerate()
            .filter(|(_, s)| needs_stack_count(&s.name, s.is_unique))
            .map(|(k, _)| k)
            .collect();
        if !countable.is_empty() {
            let mut counts = vec![1u32; countable.len()];
            let c_threads = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
                .clamp(1, 8)
                .min(countable.len());
            let c_chunk = (countable.len() + c_threads - 1) / c_threads;
            std::thread::scope(|s| {
                let mut handles = Vec::new();
                for (ci, chunk) in countable.chunks(c_chunk.max(1)).enumerate() {
                    let base = ci * c_chunk.max(1);
                    let occ_ref = &occupied;
                    let midx_ref = &matched_idx;
                    handles.push(s.spawn(move || {
                        let mut local = Vec::with_capacity(chunk.len());
                        for (j, &slot_k) in chunk.iter().enumerate() {
                            let occ_i = midx_ref[slot_k];
                            let cnt = read_stack_count(&occ_ref[occ_i].0).unwrap_or(1);
                            local.push((base + j, cnt));
                        }
                        local
                    }));
                }
                for h in handles {
                    if let Ok(v) = h.join() {
                        for (idx, cnt) in v {
                            counts[idx] = cnt;
                        }
                    }
                }
            });
            for (pos, &slot_k) in countable.iter().enumerate() {
                final_slots[slot_k].count = counts[pos].max(1);
            }
        }
    }

    let unmatched_cells = real_occupied.saturating_sub(final_slots.len());
    PanelMatchOutcome {
        slots: final_slots,
        occupied_cells: real_occupied,
        unmatched_cells,
        unrecognized_rects,
        tried_rects: out_tried,
    }
}

/// Multi-geometry reward/vendor window scanner (Ritual Favours, Expedition, etc.)
/// with early-stop, search-region bounding, header-icon filtering, and detached
/// world-scenery cluster filtering.
pub fn scan_reward_window<F>(
    img: &RgbImage,
    integrals: &ImageIntegrals,
    index: &LensTemplateIndex,
    is_cropped: bool,
    price_fn: F,
) -> PanelMatchOutcome
where
    F: Fn(&str) -> f64,
{
    let t0 = Instant::now();
    let deadline = Some(t0 + std::time::Duration::from_secs(6));
    let scale = if is_cropped {
        crate::stash_lens::detect::estimate_cropped_scale(img.width(), img.height())
    } else {
        img.height() as f32 / REF_H
    };

    let base_region = if is_cropped {
        FULL_IMAGE_REGION
    } else if (img.width() as f32 / img.height().max(1) as f32) < 2.2 {
        let rx = REWARD_REGION
            .2
            .min((img.width() as f32 - 880.0 * scale) / img.width().max(1) as f32)
            .max(0.35);
        (REWARD_REGION.0, REWARD_REGION.1, rx, REWARD_REGION.3)
    } else {
        REWARD_REGION
    };

    // Extract connected slot-bg components ONCE across all reward geometries!
    let (ox, oy, comps) = extract_region_components(integrals, base_region, scale);

    let mut matched: Vec<MatchedSlot> = Vec::new();
    let mut occupied_rects: Vec<RectI> = Vec::new();
    let mut tried_rects: Vec<RectI> = Vec::new();
    let mut bound: Option<[f32; 4]> = None;
    let mut no_new_streak = 0usize;
    let mut huge_slots = false;

    for (gi, &geometry) in REWARD_GEOMETRIES.iter().enumerate() {
        let elapsed = t0.elapsed().as_secs_f32();
        if gi >= 2 && matched.len() >= 3 && no_new_streak >= 1 {
            break;
        }
        if gi >= 2 && huge_slots {
            break;
        }
        if gi >= 1 && elapsed > 3.5 && (matched.len() >= 1 || elapsed > 5.5) {
            break;
        }
        if gi == 1 && matched.len() >= 5 {
            break;
        }

        let mut slots = detect_slots_from_components(
            integrals,
            ox,
            oy,
            &comps,
            geometry,
            scale,
            true,
        );

        let pitch = geometry.2 * scale;
        if slots.len() > 220 {
            huge_slots = true;
        }

        // Dedupe snapped/unsnapped twins within 0.37 pitch
        let mut dedup: Vec<RectI> = Vec::with_capacity(slots.len());
        for sl in slots {
            if dedup.iter().any(|k| {
                ((sl.x - k.x).abs() as f32) <= 0.37 * pitch
                    && ((sl.y - k.y).abs() as f32) <= 0.37 * pitch
                    && sl.w == k.w
            }) {
                continue;
            }
            dedup.push(sl);
        }
        slots = dedup;

        if bound.is_some() {
            slots.retain(|&s| slot_in_search_bound(s, bound));
        }
        if slots.is_empty() {
            continue;
        }

        let skip_rects: Vec<RectI> = matched.iter().map(|s| s.rect).collect();
        let res = scan_slots_core(
            img,
            integrals,
            &slots,
            index,
            true,
            is_cropped,
            false, // defer stack counts until merged winners
            &skip_rects,
            &tried_rects,
            deadline,
        );
        tried_rects.extend(res.tried_rects);

        let mut new_cnt = 0usize;
        for slot in res.slots {
            if let Some(pos) = matched
                .iter()
                .position(|m| rect_overlap(m.rect, slot.rect) > 0.3)
            {
                if slot.score > matched[pos].score {
                    matched[pos] = slot;
                }
            } else {
                matched.push(slot);
                new_cnt += 1;
            }
        }
        if new_cnt == 0 {
            no_new_streak += 1;
        } else {
            no_new_streak = 0;
        }

        for r in matched
            .iter()
            .map(|s| s.rect)
            .chain(res.unrecognized_rects.into_iter())
        {
            if !occupied_rects.iter().any(|&ex| rect_overlap(r, ex) > 0.3) {
                occupied_rects.push(r);
            }
        }

        if bound.is_none() && matched.len() >= 3 {
            let rects: Vec<RectI> = matched.iter().map(|s| s.rect).collect();
            let totals: Vec<f64> = matched.iter().map(|s| price_fn(&s.name)).collect();
            bound = reward_search_region(&rects, &totals, pitch);
        }
    }

    if bound.is_some() && !matched.is_empty() {
        matched.retain(|s| slot_in_search_bound(s.rect, bound));
    }

    // Read stack counts ONCE on merged stackable winners
    for slot in &mut matched {
        if needs_stack_count(&slot.name, slot.is_unique) {
            if let Some(cell) = crop_rgb(img, slot.rect) {
                slot.count = read_stack_count(&cell).unwrap_or(1).max(1);
            }
        }
    }

    // Drop header icons & detached world scenery matches
    if !matched.is_empty() {
        let rects: Vec<RectI> = matched.iter().map(|s| s.rect).collect();
        let hdr_keep = filter_header_icon_indices(&rects, img.height(), is_cropped);
        let mut after_hdr = Vec::with_capacity(matched.len());
        for (s, keep) in matched.into_iter().zip(hdr_keep) {
            if keep {
                after_hdr.push(s);
            }
        }
        let rects2: Vec<RectI> = after_hdr.iter().map(|s| s.rect).collect();
        let totals2: Vec<f64> = after_hdr
            .iter()
            .map(|s| price_fn(&s.name) * s.count as f64)
            .collect();
        let cl_keep = reward_grid_cluster_mask(&rects2, &totals2);
        matched = after_hdr
            .into_iter()
            .zip(cl_keep)
            .filter_map(|(s, k)| if k { Some(s) } else { None })
            .collect();
    }

    let unrecognized: Vec<RectI> = occupied_rects
        .iter()
        .copied()
        .filter(|&r| !matched.iter().any(|s| rect_overlap(r, s.rect) > 0.3))
        .collect();

    PanelMatchOutcome {
        occupied_cells: occupied_rects.len().max(matched.len()),
        unmatched_cells: unrecognized.len(),
        slots: matched,
        unrecognized_rects: unrecognized,
        tried_rects,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ghost_dim_distinguishes_ghosts_from_real_omens_and_essences() {
        // Classic empty special-tab ghost placeholder
        let ghost = CellStats {
            std: 12.0,
            bright_frac: 0.0,
            p95: 48.0,
        };
        assert!(is_ghost_dim(ghost, 70, None));
        assert!(is_ghost_dim(ghost, 70, Some("Omen of Amelioration")));
        assert!(is_ghost_dim(ghost, 70, Some("Essence of Haste")));

        // Real sparse line-art Omen of Amelioration (bright=0.009, p95=68) MUST survive
        let sparse_omen = CellStats {
            std: 18.0,
            bright_frac: 0.009,
            p95: 68.0,
        };
        assert!(!is_ghost_dim(sparse_omen, 70, Some("Omen of Amelioration")));

        // Essence ghost (bright=0.007, p95=34) MUST be rejected
        let ess_ghost = CellStats {
            std: 14.0,
            bright_frac: 0.007,
            p95: 34.0,
        };
        assert!(is_ghost_dim(ess_ghost, 70, Some("Greater Essence of Abrasion")));

        // Real essence (bright=0.072, p95=107) MUST survive
        let real_ess = CellStats {
            std: 28.0,
            bright_frac: 0.072,
            p95: 107.0,
        };
        assert!(!is_ghost_dim(real_ess, 70, Some("Greater Essence of Abrasion")));

        // 1080p (<64px) border-leak ghost (bright=0.009, p95=38) MUST be rejected
        let small_ghost = CellStats {
            std: 12.0,
            bright_frac: 0.009,
            p95: 38.0,
        };
        assert!(is_ghost_dim(small_ghost, 52, None));
    }

    #[test]
    fn unique_acceptance_bars_match_calibrated_poe2_rules() {
        // True multi-cell uniques accept
        assert!(unique_accepts((2, 2), 0.604, 0.154, Some(72.0)));
        assert!(unique_accepts((2, 3), 0.816, 0.092, Some(72.0))); // score >= 0.68 tier
        // Rare boots -> Nightfall FP (0.559 / 0.132) rejected
        assert!(!unique_accepts((2, 2), 0.559, 0.132, Some(72.0)));
        // 1x2 Flask (Blood of the Warrior dimmed: 0.54 / 0.34) accepts
        assert!(unique_accepts((1, 2), 0.54, 0.34, Some(72.0)));
        // Shield-half -> flask FP (0.57 / 0.17) rejected
        assert!(!unique_accepts((1, 2), 0.57, 0.17, Some(72.0)));
        // 1x1 unique: 0.58 / 0.14 accepts; essence/ring lookalike 0.59 / 0.06 rejected
        assert!(unique_accepts((1, 1), 0.58, 0.14, Some(72.0)));
        assert!(!unique_accepts((1, 1), 0.59, 0.06, Some(72.0)));
    }
}
