//! Deterministic Path of Exile 2 stack-count, orb-tier numeral, and uncut-gem
//! Roman-numeral level readers.
//!
//! ZERO Windows OCR dependency: uses calibrated 12x16 digit glyph templates
//! (see `NOTICE.txt` for MIT attribution to Exalt Eye) with touching-digit
//! valley splitting so merged pairs/triples (`20`, `66`, `337`, `564`) are
//! cleanly separated and recognized in pure Rust.

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use image::imageops::{resize, FilterType};
use image::RgbImage;
use once_cell::sync::Lazy;
use std::collections::HashMap;

pub const DIGIT_W: usize = 12;
pub const DIGIT_H: usize = 16;
pub const DIGIT_LEN: usize = DIGIT_W * DIGIT_H;

/// Calibrated 12x16 PoE 2 stack-count digit templates for digits `0..=9`
/// (10 x 192 row-major u8 grayscale values, base64-encoded).
/// Derived from Exalt Eye (`stash_scan.py`, MIT License - see `NOTICE.txt`).
const DIGIT_TEMPLATES_B64: &str = "AAAAtf////+1AAAAAACR6v/////qkQAAAHbmn3h4eKv/5nYAAN//SgAAAGD//98AKOTfPgAAAFHj/98A9/47AgAAAANQ/98A//81AAAAAABK//jH//81AAAAAABK//////81AAAAAABK//////9hEAAAAABK//jH////SgAAAABK/98A////SgAAAABK/98AWOr/SgAAAD/B/98AAN//ny0AAGD/5nYAAKDw/41ISI3qkQAAAADK//////+1AAAAAAASJUOHxv//////oqWzwMrd7///////8fPVuJCt0Pn/////p6d8UB5bo/T/////AAAAAABLnPT/////AAAAAABLnPT/////AAAAAABLnPT/////AAAAAABLnPT/////AAAAAABLnPT/////AAAAAABLnPT/////AAAAAABLnPT/////AAAAAABLnPT/////AAAAAABLnPT/////AAAAAABLnPT/////AAAAAABLnPT/////AAAAAABLnPT/////AID////////UKwAAt9vvs42N5//zw1wA///eXC0taLz//8OHp6eLHAAAAID/////AAAAAAAAAID//+vXAAAAAAAAAID//4QIAAAAAAAAAID//4AAAAAAAAAafsvroEcAAAAAAAAr1P/aShMAAAAAABxZ3eOmIgAAAAABB4T++HwAAAAAAAAks+vbTBQAAAAAAFS28KxJDwAAAAAAeLz//7x4eHh4eHh4////////////////////////////////AID////////UKwAA5/Lvsl0/2P/763QA///YPgwHIZT//4AAODguCQAAAID//4AAAAAAAAAfmNv//4AAAAAAAFS28P/idCwAAAAUZLz////UKwAAAAAQT2yO6P/rnEQAAAAAAAAXccP//7x4AAAAAAAAAID/////AAAAAAAAAID/////AAAAAAAAAID//9u3AAAAAAAJLpz//4AAAAAHIShM2//43WwAGBg/2P/76+fAJwAA///////UKwAAAAAAAAAAAAAV6v+bMQAAAAAAADrp/P9uBAAAAAAAAED///9qAAAAAAAAU9T///+QJgAAAABr1NFX8P94DgAAAACV/78V6v9qAAAAAHHUwE4V6v9qAAAAAL//lQAV6v9qAAAAeNy5TwAV6v9qAAAA//+naGh08/+naGho/////////////+mnt7e3t7e8+f/jxIkAAAAAAAAV6v+bMQAAAAAAAAAV6v+UKgAAAAAAAAAV6v9qAAAAAAAAAAAV6v9qAAAAAID//////////4AAAID//////////4AAAIDbTCgoKCgoKBQAx+PUKwAAAAAAAAAA///UKwAAAAAAAAAA///wtqenp6eLHAAAaGhoaLT////uqUwAAAAAADyO6P///4AAAAAAAAAXccP//7x4AAAAAAAAAID/////AAAAAAAAAID/////AAAAAAAAAID//9u3AAAAAAAJLpz//4AAAAAHIShM2//43mwAGBg/2P/76+fAJwAA///////UKwAAAAAAAAAAAED/////ry8AAAAAYO3/////992tAAB+6P/tOigoKE6/AJXo/80zBQAAAAoqAL//szYAAAAAAAAAAL//lQAAAAAAAAAAAL//1JeXl5eXdzgAh+H//914eN3/5pIA////zWUAAGXN/914////lQAAAACV////////lQAAAABu2P//t+3/lQAAAABErv//AL//rCoAAACV//HHAL///78AAACV/78AAK31/8UYGBif9a0AAACV////////lQAA////////////////////////////////KCg6gV46gcn//5QoAAAEFw4EF47//4AAAAAAAAAfmNvgZyQAAAAAAAAr1P/UKwAAAAAAAEyp7v/UKwAAAAAAAID//7xjFAAAAAAAAID//4AAAAAAAAARVrTuqUwAAAAAAAAr1P/UKwAAAAAAACRn4NuYHwAAAAAAAID//4AAAAAAAAAAKJT//4AAAAAAAAAA///763QAAAAAAAAA///UKwAAAAAAAAAAAAAAIN//////YAAAAJfz9P3/////95cAAJ//4TEUFDHh//frAJ//3yAAAAMYqf//AJ//6nAiABu/8awkAJ/////jgyDf/58AACCA////69H4gCAAAAAWVOb/////YAAAAABGxPb/////1XUAAHDQ6GJLS2Lo/+Kzq9++SQoAACDf//////+fAAAAAAtQwf/////ZiBMAAAAAn///a8f/3yAAABKB1v//AJ//8JqLi5rw/8pzAE9/j++vf39/f08AAAAAav////9qAAAAAACH8f/////xhwAAAKHupigoKMn/7qEAx/H/lQAAACqs/78A////lQAAAACV/+23////lQAAAACV////////lQAAAACV////eN3/lQAAAACV////AL//x3h4eHjH////AHGXwv/2oJfU/+WXAAAARqeaDgCV/78AAAAAAAAAADaz/78AAAAAAAAAAL//6JUAKCgoFwooKMn/lQAA5/n/n1L//+3nhwAAAL///////0AAAAAA";

/// Mean-centered, unit-norm 12x16 digit templates for digits `0..=9`.
static DIGIT_TEMPLATES: Lazy<[[f32; DIGIT_LEN]; 10]> = Lazy::new(|| {
    let raw = STANDARD
        .decode(DIGIT_TEMPLATES_B64)
        .expect("valid base64 digit templates");
    assert_eq!(raw.len(), 10 * DIGIT_LEN, "expected 10x192 digit bytes");
    let mut out = [[0.0f32; DIGIT_LEN]; 10];
    for d in 0..10 {
        let slice = &raw[d * DIGIT_LEN..(d + 1) * DIGIT_LEN];
        let mut mean = 0.0f32;
        for &b in slice {
            mean += b as f32 / 255.0;
        }
        mean /= DIGIT_LEN as f32;
        let mut norm_sq = 0.0f32;
        for i in 0..DIGIT_LEN {
            let v = slice[i] as f32 / 255.0 - mean;
            out[d][i] = v;
            norm_sq += v * v;
        }
        let norm = norm_sq.sqrt().max(1e-9);
        for v in &mut out[d] {
            *v /= norm;
        }
    }
    out
});

#[derive(Debug, Clone, Copy)]
struct CompBox {
    x0: usize,
    y0: usize,
    x1: usize, // exclusive
    y1: usize, // exclusive
    area: usize,
}

impl CompBox {
    #[inline]
    fn width(&self) -> usize {
        self.x1.saturating_sub(self.x0)
    }

    #[inline]
    fn height(&self) -> usize {
        self.y1.saturating_sub(self.y0)
    }
}

/// Extract 8-connected components from a binary mask (`h` rows of `w` bools).
fn find_components(mask: &[bool], w: usize, h: usize) -> Vec<(CompBox, Vec<(usize, usize)>)> {
    let mut seen = vec![false; w * h];
    let mut stack: Vec<(usize, usize)> = Vec::with_capacity(64);
    let mut out = Vec::new();

    for y0 in 0..h {
        for x0 in 0..w {
            let idx = y0 * w + x0;
            if !mask[idx] || seen[idx] {
                continue;
            }
            seen[idx] = true;
            stack.clear();
            stack.push((x0, y0));
            let mut pts = Vec::with_capacity(32);
            let mut minx = x0;
            let mut maxx = x0;
            let mut miny = y0;
            let mut maxy = y0;

            while let Some((cx, cy)) = stack.pop() {
                pts.push((cx, cy));
                if cx < minx {
                    minx = cx;
                }
                if cx > maxx {
                    maxx = cx;
                }
                if cy < miny {
                    miny = cy;
                }
                if cy > maxy {
                    maxy = cy;
                }
                let y_lo = cy.saturating_sub(1);
                let y_hi = (cy + 1).min(h - 1);
                let x_lo = cx.saturating_sub(1);
                let x_hi = (cx + 1).min(w - 1);
                for ny in y_lo..=y_hi {
                    let row_off = ny * w;
                    for nx in x_lo..=x_hi {
                        let nidx = row_off + nx;
                        if mask[nidx] && !seen[nidx] {
                            seen[nidx] = true;
                            stack.push((nx, ny));
                        }
                    }
                }
            }

            let area = pts.len();
            out.push((
                CompBox {
                    x0: minx,
                    y0: miny,
                    x1: maxx + 1,
                    y1: maxy + 1,
                    area,
                },
                pts,
            ));
        }
    }

    out.sort_by_key(|(b, _)| b.x0);
    out
}

/// Bilinearly resize a binary mask sub-box `[x0..x1, y0..y1]` to 12x16, then
/// mean-center and L2-normalize into a correlation vector.
fn box_to_digit_vec(mask: &[bool], mw: usize, b: CompBox) -> Option<[f32; DIGIT_LEN]> {
    let sw = b.width();
    let sh = b.height();
    if sw == 0 || sh == 0 {
        return None;
    }

    let mut vec = [0.0f32; DIGIT_LEN];
    let mut sum = 0.0f32;

    for dy in 0..DIGIT_H {
        let sy = ((dy as f32 + 0.5) * sh as f32 / DIGIT_H as f32 - 0.5).clamp(0.0, (sh - 1) as f32);
        let y_lo = sy.floor() as usize;
        let y_hi = (y_lo + 1).min(sh - 1);
        let fy = sy - y_lo as f32;
        let row_lo = (b.y0 + y_lo) * mw;
        let row_hi = (b.y0 + y_hi) * mw;

        for dx in 0..DIGIT_W {
            let sx =
                ((dx as f32 + 0.5) * sw as f32 / DIGIT_W as f32 - 0.5).clamp(0.0, (sw - 1) as f32);
            let x_lo = sx.floor() as usize;
            let x_hi = (x_lo + 1).min(sw - 1);
            let fx = sx - x_lo as f32;

            let v00 = if mask[row_lo + b.x0 + x_lo] { 1.0f32 } else { 0.0 };
            let v10 = if mask[row_lo + b.x0 + x_hi] { 1.0f32 } else { 0.0 };
            let v01 = if mask[row_hi + b.x0 + x_lo] { 1.0f32 } else { 0.0 };
            let v11 = if mask[row_hi + b.x0 + x_hi] { 1.0f32 } else { 0.0 };

            let top = v00 + (v10 - v00) * fx;
            let bot = v01 + (v11 - v01) * fx;
            let val = top + (bot - top) * fy;
            vec[dy * DIGIT_W + dx] = val;
            sum += val;
        }
    }

    let mean = sum / DIGIT_LEN as f32;
    let mut norm_sq = 0.0f32;
    for v in &mut vec {
        *v -= mean;
        norm_sq += *v * *v;
    }
    let norm = norm_sq.sqrt();
    if norm < 1e-6 {
        return None;
    }
    for v in &mut vec {
        *v /= norm;
    }
    Some(vec)
}

/// Trim empty rows/cols around a horizontal slice `[sx0..sx1]` of a component mask.
fn trim_sub_box(mask: &[bool], mw: usize, sx0: usize, sy0: usize, sx1: usize, sy1: usize) -> Option<CompBox> {
    let mut minx = sx1;
    let mut maxx = sx0;
    let mut miny = sy1;
    let mut maxy = sy0;
    let mut area = 0usize;

    for y in sy0..sy1 {
        let row = y * mw;
        for x in sx0..sx1 {
            if mask[row + x] {
                area += 1;
                if x < minx {
                    minx = x;
                }
                if x >= maxx {
                    maxx = x + 1;
                }
                if y < miny {
                    miny = y;
                }
                if y >= maxy {
                    maxy = y + 1;
                }
            }
        }
    }
    if area == 0 || minx >= maxx || miny >= maxy {
        return None;
    }
    Some(CompBox {
        x0: minx,
        y0: miny,
        x1: maxx,
        y1: maxy,
        area,
    })
}

/// Evaluate a candidate horizontal cut list `cuts` (strictly increasing in `[b.x0..=b.x1]`)
/// by trimming each piece and scoring it against the 12x16 digit templates.
/// Returns `(min_adjusted_score, pieces)` when every piece meets size/area constraints.
fn score_split_cuts(
    mask: &[bool],
    mw: usize,
    b: CompBox,
    cuts: &[usize],
    min_h: f32,
    min_area: usize,
) -> Option<(f32, Vec<CompBox>)> {
    let mut pieces = Vec::with_capacity(cuts.len().saturating_sub(1));
    let mut min_score = f32::INFINITY;
    for pair in cuts.windows(2) {
        if pair[1] <= pair[0] + 1 {
            return None;
        }
        let sub = trim_sub_box(mask, mw, pair[0], b.y0, pair[1], b.y1)?;
        if (sub.height() as f32) < min_h || sub.area < min_area {
            return None;
        }
        let vec = box_to_digit_vec(mask, mw, sub)?;
        let (_d, best_s, second_s) = match_digit_vec(&vec);
        let adj = if best_s - second_s >= 0.10 {
            best_s
        } else {
            best_s - 0.15
        };
        if adj < min_score {
            min_score = adj;
        }
        pieces.push(sub);
    }
    if pieces.len() >= 2 {
        Some((min_score, pieces))
    } else {
        None
    }
}

/// Split a touching wide component (`aspect > 0.95`) by searching candidate digit counts
/// `k` in `2..=4` and local seam offsets around `s * comp_w / k` (plus minimum-ink valleys),
/// picking the split that maximizes the worst-digit template correlation.
fn split_wide_component(
    mask: &[bool],
    mw: usize,
    b: CompBox,
    avg_digit_w: f32,
    min_h: f32,
    min_area: usize,
) -> Vec<CompBox> {
    let comp_w = b.width();
    let comp_h = b.height();
    let aspect = comp_w as f32 / comp_h.max(1) as f32;
    if aspect <= 0.95 || (comp_w as f32) < (1.55 * avg_digit_w).max(6.0) {
        return vec![b];
    }

    // Column ink density profile for valley candidate generation
    let mut col_ink = vec![0usize; comp_w];
    for y in b.y0..b.y1 {
        let row = y * mw;
        for dx in 0..comp_w {
            if mask[row + b.x0 + dx] {
                col_ink[dx] += 1;
            }
        }
    }

    let primary_k = ((comp_w as f32 / avg_digit_w.max(3.0)).round() as usize).clamp(2, 4);
    let mut cand_ks = vec![primary_k];
    if primary_k > 2 {
        cand_ks.push(primary_k - 1);
    }
    if primary_k < 4 {
        cand_ks.push(primary_k + 1);
    }

    let mut best: Option<(f32, Vec<CompBox>)> = None;
    let mut consider = |cuts: &[usize]| {
        if let Some((sc, pieces)) = score_split_cuts(mask, mw, b, cuts, min_h, min_area) {
            if best.as_ref().map(|(bs, _)| sc > *bs).unwrap_or(true) {
                best = Some((sc, pieces));
            }
        }
    };

    for k in cand_ks {
        if comp_w < k * 3 {
            continue;
        }
        if k == 2 {
            let target = comp_w / 2;
            let rad = ((comp_w / 6).max(2)).min(4);
            let lo = target.saturating_sub(rad).max(2);
            let hi = (target + rad).min(comp_w.saturating_sub(2));
            for cut in lo..=hi {
                consider(&[b.x0, b.x0 + cut, b.x1]);
            }
        } else if k == 3 {
            let t1 = comp_w / 3;
            let t2 = (2 * comp_w) / 3;
            for d1 in -2isize..=2 {
                let c1 = (t1 as isize + d1).clamp(2, comp_w as isize - 4) as usize;
                for d2 in -2isize..=2 {
                    let c2 = (t2 as isize + d2).clamp(c1 as isize + 2, comp_w as isize - 2) as usize;
                    consider(&[b.x0, b.x0 + c1, b.x0 + c2, b.x1]);
                }
            }
        } else {
            // k == 4: try uniform cuts and minimum-ink valley cuts
            let mut uniform = vec![b.x0];
            let mut valley = vec![b.x0];
            let mut prev = 0usize;
            for s in 1..4 {
                let t = (s * comp_w) / 4;
                uniform.push(b.x0 + t);
                let lo = t.saturating_sub(2).max(prev + 2);
                let hi = (t + 2).min(comp_w.saturating_sub(2));
                let mut bc = t.clamp(lo, hi);
                let mut bi = usize::MAX;
                for col in lo..=hi {
                    if col_ink[col] < bi {
                        bi = col_ink[col];
                        bc = col;
                    }
                }
                prev = bc;
                valley.push(b.x0 + bc);
            }
            uniform.push(b.x1);
            valley.push(b.x1);
            consider(&uniform);
            consider(&valley);
        }
    }

    best.map(|(_, p)| p).unwrap_or_else(|| vec![b])
}

/// Score a single normalized 12x16 digit vector against all 10 templates.
/// Returns `(best_digit, best_score, second_score)`.
fn match_digit_vec(vec: &[f32; DIGIT_LEN]) -> (u8, f32, f32) {
    let tmpls = &*DIGIT_TEMPLATES;
    let mut best_d = 0u8;
    let mut best_s = f32::NEG_INFINITY;
    let mut second_s = f32::NEG_INFINITY;

    for (d, tmpl) in tmpls.iter().enumerate() {
        let mut dot = 0.0f32;
        for i in 0..DIGIT_LEN {
            dot += tmpl[i] * vec[i];
        }
        if dot > best_s {
            second_s = best_s;
            best_s = dot;
            best_d = d as u8;
        } else if dot > second_s {
            second_s = dot;
        }
    }
    (best_d, best_s, second_s)
}

/// Attempt to read a stack count from the top-left crop with a specific
/// `(min_channel_threshold, max_sat_spread, height_frac)` configuration.
fn read_stack_pass(
    cell: &RgbImage,
    min_chan: u8,
    max_spread: u8,
    h_frac: f32,
) -> Option<(u32, f32)> {
    let w = cell.width() as usize;
    let h = cell.height() as usize;
    if w < 8 || h < 8 {
        return None;
    }

    let cw = ((w as f32 * 0.62) as usize).clamp(4, w);
    let ch = ((h as f32 * h_frac) as usize).clamp(4, h);

    // Binarize near-white low-saturation digit ink
    let mut raw_ink = vec![false; cw * ch];
    for y in 0..ch {
        for x in 0..cw {
            let p = cell.get_pixel(x as u32, y as u32).0;
            let mn = p[0].min(p[1]).min(p[2]);
            let mx = p[0].max(p[1]).max(p[2]);
            if mn > min_chan && (mx - mn) < max_spread {
                raw_ink[y * cw + x] = true;
            }
        }
    }

    let raw_comps = find_components(&raw_ink, cw, ch);
    if raw_comps.is_empty() {
        return None;
    }

    let min_h = (0.42 * ch as f32).max(4.0);
    let max_single_w = (0.42 * cw as f32).max(4.0);
    let max_merged_w = (0.92 * cw as f32).max(max_single_w);
    let min_area = ((0.01 * (ch * cw) as f32).round() as usize).max(6);

    // Keep digit-shaped and candidate merged-digit components
    let mut filtered_ink = vec![false; cw * ch];
    let mut kept_boxes: Vec<CompBox> = Vec::new();
    let mut single_widths: Vec<f32> = Vec::new();

    for (b, pts) in raw_comps {
        let bh = b.height() as f32;
        let bw = b.width() as f32;
        if bh < min_h || b.area < min_area {
            continue;
        }
        // Reject very short/wide horizontal bars or full-width highlights
        if bw > max_merged_w {
            continue;
        }
        // Keep single digits directly; allow wider components only if plausibly 2-4 touching digits
        if bw <= max_single_w {
            for (px, py) in pts {
                filtered_ink[py * cw + px] = true;
            }
            if bw / bh <= 0.95 {
                single_widths.push(bw);
            }
            kept_boxes.push(b);
        } else if (bw / bh) <= 3.6 {
            for (px, py) in pts {
                filtered_ink[py * cw + px] = true;
            }
            kept_boxes.push(b);
        }
    }

    if kept_boxes.is_empty() {
        return None;
    }

    // Drop stray icon highlight blobs far to the right of the left-aligned stack number
    // (real stack numbers start near x=0..0.35*cw and digits are tightly spaced).
    kept_boxes.sort_by_key(|b| b.x0);

    // Estimate nominal single-digit width (PoE 2 digits average ~0.68 of their height)
    let avg_digit_w = if !single_widths.is_empty() {
        single_widths.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        single_widths[single_widths.len() / 2].max(3.0)
    } else {
        let med_h = kept_boxes[kept_boxes.len() / 2].height() as f32;
        (med_h * 0.68).max(3.0)
    };

    // Expand touching wide digit components via vertical-valley splitting
    let mut digit_boxes: Vec<CompBox> = Vec::new();
    for b in kept_boxes {
        let pieces = split_wide_component(&filtered_ink, cw, b, avg_digit_w, min_h, min_area);
        for p in pieces {
            if (p.width() as f32) <= max_single_w * 1.15 {
                digit_boxes.push(p);
            }
        }
    }

    digit_boxes.sort_by_key(|b| b.x0);
    if digit_boxes.is_empty() {
        return None;
    }

    // Keep only the contiguous leftmost digit cluster (drops isolated bright icon noise on the right)
    let mut cluster: Vec<CompBox> = Vec::with_capacity(4);
    let max_gap = (avg_digit_w * 1.35).max(5.0);
    // Reject if the first component doesn't even start in the left half of the stack crop
    if (digit_boxes[0].x0 as f32) > (cw as f32 * 0.55) {
        return None;
    }
    cluster.push(digit_boxes[0]);
    for b in digit_boxes.into_iter().skip(1) {
        let prev = *cluster.last().unwrap();
        let gap = b.x0.saturating_sub(prev.x1) as f32;
        let y_diff = (b.y0 as isize - prev.y0 as isize).unsigned_abs() as f32;
        if gap <= max_gap && y_diff <= (ch as f32 * 0.35).max(3.0) {
            cluster.push(b);
        } else {
            break;
        }
    }

    if cluster.is_empty() || cluster.len() > 4 {
        return None;
    }

    let bar = if h < 64 { 0.58f32 } else { 0.70f32 };
    let min_margin = 0.10f32;

    let mut value: u32 = 0;
    let mut min_score = f32::INFINITY;
    for b in &cluster {
        let vec = box_to_digit_vec(&filtered_ink, cw, *b)?;
        let (digit, best, second) = match_digit_vec(&vec);
        if best < bar || (best - second) < min_margin {
            return None;
        }
        if best < min_score {
            min_score = best;
        }
        value = value.saturating_mul(10).saturating_add(digit as u32);
    }

    if (1..=5000).contains(&value) {
        Some((value, min_score))
    } else {
        None
    }
}

/// Deterministically read a PoE 2 stack count (`1..=5000`) from the top-left of a slot cell.
///
/// Returns `None` when uncertain (callers should default to `1`).
pub fn read_stack_count(cell: &RgbImage) -> Option<u32> {
    if cell.width() < 8 || cell.height() < 8 {
        return None;
    }
    // Primary pass: strict PoE 2 crisp white ink threshold
    if let Some((v, _)) = read_stack_pass(cell, 140, 45, 0.34) {
        return Some(v);
    }
    // Fallback 1: slightly softer ink threshold for JPEG-compressed screenshots
    if let Some((v, _)) = read_stack_pass(cell, 125, 55, 0.34) {
        return Some(v);
    }
    // Fallback 2: slightly taller crop when slot alignment shifted up a couple pixels
    if let Some((v, _)) = read_stack_pass(cell, 135, 50, 0.38) {
        return Some(v);
    }
    None
}

/// Count tier-numeral vertical strokes (`II` -> 2, `III` -> 3, base -> 0) in the
/// bottom-right corner of a cell (`0.70..1.0` y, `0.62..1.0` x).
///
/// Scale-aware so both 1440p (`~70px`), 1080p (`~52px`), and half-res (`~35px`)
/// cells classify Greater (`II`) vs Perfect (`III`) vs base orbs accurately.
pub fn detect_orb_tier_strokes(cell: &RgbImage) -> u8 {
    let w = cell.width() as usize;
    let h = cell.height() as usize;
    if w < 12 || h < 12 {
        return 0;
    }

    let y0 = (h as f32 * 0.70) as usize;
    let x0 = (w as f32 * 0.62) as usize;
    let cw = w.saturating_sub(x0);
    let ch = h.saturating_sub(y0);
    if cw < 4 || ch < 4 {
        return 0;
    }

    let scale = (h as f32 / 68.0).clamp(0.45, 1.6);
    let min_bright_total = (35.0 * scale * scale).round().max(10.0) as usize;
    let min_col_height = (8.0 * scale).round().max(4.0) as usize;

    let mut total_bright = 0usize;
    let mut col_counts = vec![0usize; cw];

    for y in y0..h {
        for (ci, x) in (x0..w).enumerate() {
            let p = cell.get_pixel(x as u32, y as u32).0;
            let sum = p[0] as u16 + p[1] as u16 + p[2] as u16;
            if sum > 450 {
                // mean RGB > 150
                total_bright += 1;
                col_counts[ci] += 1;
            }
        }
    }

    if total_bright < min_bright_total {
        return 0;
    }

    let mut groups: u8 = 0;
    let mut in_group = false;
    for &c in &col_counts {
        if c >= min_col_height && !in_group {
            groups = groups.saturating_add(1);
            in_group = true;
        } else if c < min_col_height {
            in_group = false;
        }
    }

    match groups {
        2 | 3 => groups,
        _ => 0,
    }
}

fn roman_to_level(s: &str) -> Option<u8> {
    match s {
        "I" => Some(1),
        "II" => Some(2),
        "III" => Some(3),
        "IV" => Some(4),
        "V" => Some(5),
        "VI" => Some(6),
        "VII" => Some(7),
        "VIII" => Some(8),
        "IX" => Some(9),
        "X" => Some(10),
        "XI" => Some(11),
        "XII" => Some(12),
        "XIII" => Some(13),
        "XIV" => Some(14),
        "XV" => Some(15),
        "XVI" => Some(16),
        "XVII" => Some(17),
        "XVIII" => Some(18),
        "XIX" => Some(19),
        "XX" => Some(20),
        _ => None,
    }
}

/// Distinguish Roman `X` from `V` by bottom-quarter horizontal ink spread:
/// `X` has bright strokes at both bottom corners (`spread >= 0.6`), whereas
/// `V` converges to a single point at the bottom center.
fn wide_glyph_is_x(bright: &[bool], w: usize, bh: usize, x0: usize, x1: usize) -> bool {
    let mut min_row = bh;
    let mut max_row = 0usize;
    for y in 0..bh {
        let row = y * w;
        for x in x0..=x1 {
            if bright[row + x] {
                if y < min_row {
                    min_row = y;
                }
                if y >= max_row {
                    max_row = y + 1;
                }
            }
        }
    }
    if min_row >= max_row {
        return true;
    }
    let gh = max_row - min_row;
    let bot_start = min_row + ((gh as f32 * 0.75) as usize);
    let mut min_col = x1 + 1;
    let mut max_col = x0;
    let mut found = false;
    for y in bot_start..max_row {
        let row = y * w;
        for x in x0..=x1 {
            if bright[row + x] {
                found = true;
                if x < min_col {
                    min_col = x;
                }
                if x > max_col {
                    max_col = x;
                }
            }
        }
    }
    if !found {
        return true;
    }
    let spread = (max_col - min_col + 1) as f32 / (x1 - x0 + 1).max(1) as f32;
    spread >= 0.6
}

fn read_uncut_gem_level_once(cell: &RgbImage) -> Option<u8> {
    let w = cell.width() as usize;
    let h = cell.height() as usize;
    if w < 8 || h < 8 {
        return None;
    }
    let y0 = (h as f32 * 0.62) as usize;
    let y1 = ((h as f32 * 0.98) as usize).min(h);
    if y1 <= y0 {
        return None;
    }
    let bh = y1 - y0;

    let mut bright = vec![false; w * bh];
    let mut col = vec![0usize; w];
    for (by, y) in (y0..y1).enumerate() {
        for x in 0..w {
            let p = cell.get_pixel(x as u32, y as u32).0;
            let mn = p[0].min(p[1]).min(p[2]);
            let mx = p[0].max(p[1]).max(p[2]);
            if mn > 150 && (mx - mn) < 60 {
                bright[by * w + x] = true;
                col[x] += 1;
            }
        }
    }

    let mut glyphs: Vec<(usize, usize)> = Vec::new();
    let mut i = 0usize;
    while i < w {
        if col[i] >= 2 {
            let mut j = i;
            let mut max_c = 0usize;
            while j < w && col[j] >= 1 {
                if col[j] > max_c {
                    max_c = col[j];
                }
                j += 1;
            }
            let gw = j - i;
            if max_c >= 3 && !(gw <= 2 && max_c <= 3) {
                let x1 = j - 1;
                if (x1 as f32) >= 0.18 * w as f32 {
                    glyphs.push((i, x1));
                }
            }
            i = j;
        } else {
            i += 1;
        }
    }

    if glyphs.is_empty() || glyphs.len() > 5 {
        return None;
    }

    let wide_thresh = (0.09 * w as f32).max(3.0);
    let mut roman = String::with_capacity(glyphs.len());
    for (gx0, gx1) in glyphs {
        if (gx1 - gx0 + 1) as f32 >= wide_thresh {
            if wide_glyph_is_x(&bright, w, bh, gx0, gx1) {
                roman.push('X');
            } else {
                roman.push('V');
            }
        } else {
            roman.push('I');
        }
    }

    roman_to_level(&roman)
}

/// Scale-invariant PoE 2 Uncut Gem level reader (`1..=20`) using multi-width
/// voting across canonical cell widths `(37, 40, 44)` px (`>= 2` votes required).
pub fn read_uncut_gem_level(cell: &RgbImage) -> Option<u8> {
    let w = cell.width();
    let h = cell.height();
    if w < 8 || h < 8 {
        return None;
    }

    let mut counts: HashMap<u8, usize> = HashMap::new();
    for target_w in [40u32, 37u32, 44u32] {
        let lvl = if w == target_w {
            read_uncut_gem_level_once(cell)
        } else {
            let target_h = ((h as f32 * target_w as f32 / w as f32).round() as u32).max(8);
            let resized = resize(cell, target_w, target_h, FilterType::Lanczos3);
            read_uncut_gem_level_once(&resized)
        };
        if let Some(v) = lvl {
            *counts.entry(v).or_insert(0) += 1;
        }
    }

    counts
        .into_iter()
        .max_by_key(|&(_, cnt)| cnt)
        .and_then(|(lvl, cnt)| if cnt >= 2 { Some(lvl) } else { None })
}

/// Expose raw decoded 12x16 template bytes (0..255) for unit testing synthetic digit rendering.
#[cfg(test)]
pub(crate) fn raw_digit_bitmap(digit: u8) -> [u8; DIGIT_LEN] {
    let raw = STANDARD.decode(DIGIT_TEMPLATES_B64).unwrap();
    let d = (digit as usize).min(9);
    let mut out = [0u8; DIGIT_LEN];
    out.copy_from_slice(&raw[d * DIGIT_LEN..(d + 1) * DIGIT_LEN]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    fn render_synthetic_stack_cell(digits_str: &str, gap_px: i32, cell_size: u32) -> RgbImage {
        let mut img = RgbImage::from_pixel(cell_size, cell_size, Rgb([14, 18, 44]));
        let scale = cell_size as f32 / 70.0;
        let dw = (9.0 * scale).round().max(4.0) as u32;
        let dh = (13.0 * scale).round().max(6.0) as u32;
        let mut cursor_x: i32 = (3.0 * scale).round().max(1.0) as i32;
        let top_y: u32 = (2.0 * scale).round().max(1.0) as u32;

        for ch in digits_str.chars() {
            let d = ch.to_digit(10).unwrap() as u8;
            let bm = raw_digit_bitmap(d);
            let mut tmpl_img = RgbImage::new(DIGIT_W as u32, DIGIT_H as u32);
            for y in 0..DIGIT_H {
                for x in 0..DIGIT_W {
                    let v = bm[y * DIGIT_W + x];
                    tmpl_img.put_pixel(x as u32, y as u32, Rgb([v, v, v]));
                }
            }
            let scaled = resize(&tmpl_img, dw, dh, FilterType::Triangle);
            for y in 0..dh {
                for x in 0..dw {
                    let val = scaled.get_pixel(x, y).0[0];
                    let px = cursor_x + x as i32;
                    let py = top_y + y;
                    if val > 90 && px >= 0 && (px as u32) < cell_size && py < cell_size {
                        img.put_pixel(px as u32, py, Rgb([235, 232, 224]));
                    }
                }
            }
            cursor_x += dw as i32 + gap_px;
        }
        img
    }

    #[test]
    fn reads_clean_and_touching_synthetic_stacks() {
        for d in 1..=9u8 {
            let s = d.to_string();
            let cell = render_synthetic_stack_cell(&s, 1, 70);
            assert_eq!(read_stack_count(&cell), Some(d as u32), "single digit {s}");
        }
        // Separated digits at 1440p cell size (70px)
        for &(label, expected) in &[("11", 11u32), ("20", 20), ("66", 66), ("337", 337), ("564", 564)] {
            let cell = render_synthetic_stack_cell(label, 1, 70);
            assert_eq!(
                read_stack_count(&cell),
                Some(expected),
                "failed separated stack {label}"
            );
        }
        // Touching digits (0px gap -> single merged connected component!)
        for &(label, expected) in &[("20", 20u32), ("66", 66), ("337", 337), ("564", 564)] {
            let cell = render_synthetic_stack_cell(label, 0, 70);
            assert_eq!(
                read_stack_count(&cell),
                Some(expected),
                "failed touching-digit split for {label}"
            );
        }
        // Small 1080p cell size (52px)
        let small = render_synthetic_stack_cell("21", 1, 52);
        assert_eq!(read_stack_count(&small), Some(21));
    }

    #[test]
    fn detects_orb_tier_strokes_base_greater_perfect() {
        let base_cell = RgbImage::from_pixel(70, 68, Rgb([14, 18, 44]));
        assert_eq!(detect_orb_tier_strokes(&base_cell), 0);

        let mut greater = base_cell.clone();
        for y in 52..64 {
            for x in [52u32, 53, 58, 59] {
                greater.put_pixel(x, y, Rgb([225, 215, 195]));
            }
        }
        assert_eq!(detect_orb_tier_strokes(&greater), 2);

        let mut perfect = greater.clone();
        for y in 52..64 {
            for x in [64u32, 65] {
                perfect.put_pixel(x, y, Rgb([225, 215, 195]));
            }
        }
        assert_eq!(detect_orb_tier_strokes(&perfect), 3);
    }

    #[test]
    fn reads_synthetic_uncut_gem_roman_levels() {
        // Render XIX (level 19) on a 40x40 cell in the bottom numeral band
        let mut cell = RgbImage::from_pixel(40, 40, Rgb([10, 12, 36]));
        // X at x=16..=21, y=27..=36
        for k in 0..=8 {
            let y = 27 + k;
            let x_a = 16 + (k * 5) / 8;
            let x_b = 21 - (k * 5) / 8;
            cell.put_pixel(x_a, y, Rgb([230, 226, 215]));
            cell.put_pixel(x_b, y, Rgb([230, 226, 215]));
        }
        // I at x=24..=25, y=27..=36
        for y in 27..=35 {
            cell.put_pixel(24, y, Rgb([230, 226, 215]));
        }
        // X at x=28..=33, y=27..=36
        for k in 0..=8 {
            let y = 27 + k;
            let x_a = 28 + (k * 5) / 8;
            let x_b = 33 - (k * 5) / 8;
            cell.put_pixel(x_a, y, Rgb([230, 226, 215]));
            cell.put_pixel(x_b, y, Rgb([230, 226, 215]));
        }
        assert_eq!(read_uncut_gem_level(&cell), Some(19));

        // Render XV (level 15) - V converges to center at bottom
        let mut cell_xv = RgbImage::from_pixel(40, 40, Rgb([10, 12, 36]));
        for k in 0..=8 {
            let y = 27 + k;
            let x_a = 18 + (k * 5) / 8;
            let x_b = 23 - (k * 5) / 8;
            cell_xv.put_pixel(x_a, y, Rgb([230, 226, 215]));
            cell_xv.put_pixel(x_b, y, Rgb([230, 226, 215]));
        }
        // V at x=27..=33, y=27..=35
        for k in 0..=8 {
            let y = 27 + k;
            let dx = (k * 3) / 8;
            cell_xv.put_pixel(27 + dx, y, Rgb([230, 226, 215]));
            cell_xv.put_pixel(33 - dx, y, Rgb([230, 226, 215]));
        }
        assert_eq!(read_uncut_gem_level(&cell_xv), Some(15));
    }
}
