//! Pure-Rust pixel, summed-area table, connected-component, periodic uniform-grid
//! (`12x12` Regular, `24x24` Quad, `12x5` Inventory), and reward-cluster detectors
//! for Omen Stash & Reward Lens.

use crate::stash_lens::templates::{apply_coarse_mask_unit, COARSE_SIZE, COARSE_VEC_LEN};
use image::RgbImage;

pub const REF_H: f32 = 1440.0;

/// `(slot_w, slot_h, pitch_x, pitch_y)` at 1440p reference height.
pub type SlotGeometry = (f32, f32, f32, f32);

pub const STASH_GEOMETRY: SlotGeometry = (70.0, 68.0, 80.0, 90.0);
pub const INVENTORY_GEOMETRY: SlotGeometry = (70.0, 68.0, 70.5, 70.0);
pub const REWARD_GEOMETRY_PRIMARY: SlotGeometry = (72.0, 72.0, 72.0, 72.0);
pub const REWARD_GEOMETRY_ALT: SlotGeometry = (72.0, 72.0, 74.0, 74.0);

pub const REWARD_GEOMETRIES: &[SlotGeometry] = &[
    REWARD_GEOMETRY_PRIMARY,
    REWARD_GEOMETRY_ALT,
    INVENTORY_GEOMETRY,
    STASH_GEOMETRY,
    (60.0, 60.0, 62.0, 62.0),
    (84.0, 84.0, 86.0, 86.0),
];

pub const STASH_REGION: (f32, f32, f32, f32) = (0.0, 0.105, 0.262, 0.86);
pub const INVENTORY_REGION: (f32, f32, f32, f32) = (0.72, 0.52, 1.0, 0.81);
pub const REWARD_REGION: (f32, f32, f32, f32) = (0.02, 0.03, 0.72, 0.97);
pub const FULL_IMAGE_REGION: (f32, f32, f32, f32) = (0.0, 0.0, 1.0, 1.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RectI {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl RectI {
    #[inline]
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    #[inline]
    pub fn cx(&self) -> f32 {
        self.x as f32 + self.w as f32 * 0.5
    }

    #[inline]
    pub fn cy(&self) -> f32 {
        self.y as f32 + self.h as f32 * 0.5
    }

    #[inline]
    pub fn clamp_to(&self, img_w: u32, img_h: u32) -> Option<Self> {
        let x0 = self.x.max(0);
        let y0 = self.y.max(0);
        let x1 = (self.x + self.w).min(img_w as i32);
        let y1 = (self.y + self.h).min(img_h as i32);
        let nw = x1 - x0;
        let nh = y1 - y0;
        if nw >= 8 && nh >= 8 {
            Some(Self {
                x: x0,
                y: y0,
                w: nw,
                h: nh,
            })
        } else {
            None
        }
    }

    #[inline]
    pub fn to_u32_arr(&self) -> [u32; 4] {
        [
            self.x.max(0) as u32,
            self.y.max(0) as u32,
            self.w.max(0) as u32,
            self.h.max(0) as u32,
        ]
    }
}

/// Intersection area divided by the smaller rectangle's area (`0.0..=1.0`).
#[inline]
pub fn rect_overlap(a: RectI, b: RectI) -> f32 {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.w).min(b.x + b.w);
    let y1 = (a.y + a.h).min(b.y + b.h);
    if x1 <= x0 || y1 <= y0 {
        return 0.0;
    }
    let inter = (x1 - x0) as f32 * (y1 - y0) as f32;
    let area_a = (a.w.max(1) as f32) * (a.h.max(1) as f32);
    let area_b = (b.w.max(1) as f32) * (b.h.max(1) as f32);
    inter / area_a.min(area_b).max(1.0)
}

#[inline]
pub fn is_navy_pixel(r: u8, g: u8, b: u8) -> bool {
    b > 22 && b < 115 && b > r && (b - r) > 14 && b > g && (b - g) > 8 && r < 48
}

#[inline]
pub fn is_red_slot_pixel(r: u8, g: u8, b: u8) -> bool {
    r >= 28 && r < 75 && g < 20 && b < 20 && r > g && (r - g) > 22 && r > b && (r - b) > 22
}

#[inline]
pub fn is_unique_brown_pixel(r: u8, g: u8, b: u8) -> bool {
    r >= 42
        && r < 118
        && g >= 26
        && g < 78
        && b < 48
        && r > g
        && (r - g) > 14
        && g > b
        && (g - b) > 8
}

#[inline]
pub fn is_slot_bg_pixel(r: u8, g: u8, b: u8) -> bool {
    is_navy_pixel(r, g, b) || is_red_slot_pixel(r, g, b) || is_unique_brown_pixel(r, g, b)
}

/// Precomputed summed-area tables built in a single pass over the screenshot.
pub struct ImageIntegrals {
    pub width: usize,
    pub height: usize,
    stride: usize, // width + 1
    slot_bg_ii: Vec<i32>,
    navy_ii: Vec<i32>,
    gray_ii: Vec<i64>,
    pub slot_bg_mask: Vec<bool>,
}

impl ImageIntegrals {
    pub fn build(img: &RgbImage) -> Self {
        let width = img.width() as usize;
        let height = img.height() as usize;
        let stride = width + 1;
        let len = (height + 1) * stride;
        let mut slot_bg_ii = vec![0i32; len];
        let mut navy_ii = vec![0i32; len];
        let mut gray_ii = vec![0i64; len];
        let mut slot_bg_mask = vec![false; width * height];

        let raw = img.as_raw();
        for y in 0..height {
            let mut row_bg = 0i32;
            let mut row_navy = 0i32;
            let mut row_gray = 0i64;
            let prev_off = y * stride;
            let cur_off = (y + 1) * stride;
            let mask_off = y * width;
            let raw_row = y * width * 3;

            for x in 0..width {
                let p = raw_row + x * 3;
                let r = raw[p];
                let g = raw[p + 1];
                let b = raw[p + 2];

                let navy = is_navy_pixel(r, g, b);
                let bg = navy || is_red_slot_pixel(r, g, b) || is_unique_brown_pixel(r, g, b);
                slot_bg_mask[mask_off + x] = bg;

                if bg {
                    row_bg += 1;
                }
                if navy {
                    row_navy += 1;
                }
                // Integer BT.601 luma approx (0..=255)
                let gray = ((77u32 * r as u32 + 150u32 * g as u32 + 29u32 * b as u32) >> 8) as i64;
                row_gray += gray;

                let c = cur_off + x + 1;
                let p_idx = prev_off + x + 1;
                slot_bg_ii[c] = slot_bg_ii[p_idx] + row_bg;
                navy_ii[c] = navy_ii[p_idx] + row_navy;
                gray_ii[c] = gray_ii[p_idx] + row_gray;
            }
        }

        Self {
            width,
            height,
            stride,
            slot_bg_ii,
            navy_ii,
            gray_ii,
            slot_bg_mask,
        }
    }

    #[inline]
    pub fn slot_bg_sum(&self, x0: i32, y0: i32, x1: i32, y1: i32) -> i32 {
        let cx0 = x0.clamp(0, self.width as i32) as usize;
        let cy0 = y0.clamp(0, self.height as i32) as usize;
        let cx1 = x1.clamp(0, self.width as i32) as usize;
        let cy1 = y1.clamp(0, self.height as i32) as usize;
        if cx1 <= cx0 || cy1 <= cy0 {
            return 0;
        }
        let s = self.stride;
        self.slot_bg_ii[cy1 * s + cx1]
            - self.slot_bg_ii[cy0 * s + cx1]
            - self.slot_bg_ii[cy1 * s + cx0]
            + self.slot_bg_ii[cy0 * s + cx0]
    }

    #[inline]
    pub fn slot_bg_fraction(&self, rect: RectI) -> f32 {
        let x0 = rect.x.clamp(0, self.width as i32);
        let y0 = rect.y.clamp(0, self.height as i32);
        let x1 = (rect.x + rect.w).clamp(0, self.width as i32);
        let y1 = (rect.y + rect.h).clamp(0, self.height as i32);
        if x1 <= x0 || y1 <= y0 {
            return 0.0;
        }
        let area = ((x1 - x0) as f32) * ((y1 - y0) as f32);
        self.slot_bg_sum(x0, y0, x1, y1) as f32 / area.max(1.0)
    }

    #[inline]
    pub fn navy_sum(&self, x0: i32, y0: i32, x1: i32, y1: i32) -> i32 {
        let cx0 = x0.clamp(0, self.width as i32) as usize;
        let cy0 = y0.clamp(0, self.height as i32) as usize;
        let cx1 = x1.clamp(0, self.width as i32) as usize;
        let cy1 = y1.clamp(0, self.height as i32) as usize;
        if cx1 <= cx0 || cy1 <= cy0 {
            return 0;
        }
        let s = self.stride;
        self.navy_ii[cy1 * s + cx1]
            - self.navy_ii[cy0 * s + cx1]
            - self.navy_ii[cy1 * s + cx0]
            + self.navy_ii[cy0 * s + cx0]
    }

    /// Fast O(1)-per-bin 16x16 box-mean grayscale corner-masked unit vector via `gray_ii`.
    pub fn coarse_box_vector(&self, rect: RectI) -> [f32; COARSE_VEC_LEN] {
        let mut xs = [0usize; COARSE_SIZE + 1];
        let mut ys = [0usize; COARSE_SIZE + 1];
        let wf = rect.w as f32;
        let hf = rect.h as f32;
        for i in 0..=COARSE_SIZE {
            let frac = i as f32 / COARSE_SIZE as f32;
            xs[i] = ((rect.x as f32 + wf * frac).round() as i32).clamp(0, self.width as i32) as usize;
            ys[i] =
                ((rect.y as f32 + hf * frac).round() as i32).clamp(0, self.height as i32) as usize;
        }

        let s = self.stride;
        let mut vec = [0.0f32; COARSE_VEC_LEN];
        for r in 0..COARSE_SIZE {
            let y0 = ys[r];
            let y1 = ys[r + 1];
            let dy = y1.saturating_sub(y0);
            let row0 = y0 * s;
            let row1 = y1 * s;
            for c in 0..COARSE_SIZE {
                let x0 = xs[c];
                let x1 = xs[c + 1];
                let dx = x1.saturating_sub(x0);
                let area = (dx * dy).max(1) as f32;
                let sum = self.gray_ii[row1 + x1]
                    - self.gray_ii[row0 + x1]
                    - self.gray_ii[row1 + x0]
                    + self.gray_ii[row0 + x0];
                vec[r * COARSE_SIZE + c] = sum as f32 / area;
            }
        }
        apply_coarse_mask_unit(&mut vec);
        vec
    }
}

/// Fast exact morphological closing (dilate then erode with a `k x k` square) via integral images.
fn binary_closing(mask: &[bool], w: usize, h: usize, k: usize) -> Vec<bool> {
    if w == 0 || h == 0 || k <= 1 {
        return mask.to_vec();
    }
    let k = k | 1;
    let r = k / 2;

    let window_op = |src: &[bool], pad_val: i32, thresh: i32| -> Vec<bool> {
        let pw = w + 2 * r;
        let ph = h + 2 * r;
        let stride = pw + 1;
        let mut ii = vec![0i32; (ph + 1) * stride];

        for py in 0..ph {
            let mut row_acc = 0i32;
            let prev_off = py * stride;
            let cur_off = (py + 1) * stride;
            let inside_y = py >= r && py < r + h;
            let sy = py.saturating_sub(r);
            for px in 0..pw {
                let v = if inside_y && px >= r && px < r + w {
                    if src[sy * w + (px - r)] {
                        1
                    } else {
                        0
                    }
                } else {
                    pad_val
                };
                row_acc += v;
                ii[cur_off + px + 1] = ii[prev_off + px + 1] + row_acc;
            }
        }

        let mut out = vec![false; w * h];
        for y in 0..h {
            let y0 = y * stride;
            let y1 = (y + k) * stride;
            let dst = y * w;
            for x in 0..w {
                let sum = ii[y1 + x + k] - ii[y0 + x + k] - ii[y1 + x] + ii[y0 + x];
                out[dst + x] = sum >= thresh;
            }
        }
        out
    };

    let dilated = window_op(mask, 0, 1);
    window_op(&dilated, 1, (k * k) as i32)
}

#[derive(Debug, Clone, Copy)]
pub struct ComponentBox {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
    pub area: usize,
}

/// Two-pass union-find connected component labeling on a 3x-downsampled binary mask.
fn label_components_ds3(closed: &[bool], w: usize, h: usize) -> Vec<ComponentBox> {
    let dw = (w + 2) / 3;
    let dh = (h + 2) / 3;
    if dw == 0 || dh == 0 {
        return Vec::new();
    }

    let mut labels = vec![0u32; dw * dh];
    let mut parent: Vec<u32> = vec![0];
    let mut next_label: u32 = 0;

    fn find(parent: &mut [u32], mut a: u32) -> u32 {
        while parent[a as usize] != a {
            let p = parent[a as usize];
            parent[a as usize] = parent[p as usize];
            a = p;
        }
        a
    }

    for dy in 0..dh {
        let sy = dy * 3;
        for dx in 0..dw {
            let sx = dx * 3;
            if !closed[sy * w + sx] {
                continue;
            }
            let left = if dx > 0 { labels[dy * dw + dx - 1] } else { 0 };
            let up = if dy > 0 { labels[(dy - 1) * dw + dx] } else { 0 };
            match (left, up) {
                (0, 0) => {
                    next_label += 1;
                    parent.push(next_label);
                    labels[dy * dw + dx] = next_label;
                }
                (l, 0) => {
                    labels[dy * dw + dx] = find(&mut parent, l);
                }
                (0, u) => {
                    labels[dy * dw + dx] = find(&mut parent, u);
                }
                (l, u) => {
                    let rl = find(&mut parent, l);
                    let ru = find(&mut parent, u);
                    let keep = rl.min(ru);
                    parent[rl as usize] = keep;
                    parent[ru as usize] = keep;
                    labels[dy * dw + dx] = keep;
                }
            }
        }
    }

    let mut boxes: std::collections::HashMap<u32, ComponentBox> = std::collections::HashMap::new();
    for dy in 0..dh {
        let row = dy * dw;
        for dx in 0..dw {
            let lab = labels[row + dx];
            if lab == 0 {
                continue;
            }
            let root = find(&mut parent, lab);
            boxes
                .entry(root)
                .and_modify(|b| {
                    if dx < b.x0 {
                        b.x0 = dx;
                    }
                    if dy < b.y0 {
                        b.y0 = dy;
                    }
                    if dx + 1 > b.x1 {
                        b.x1 = dx + 1;
                    }
                    if dy + 1 > b.y1 {
                        b.y1 = dy + 1;
                    }
                    b.area += 1;
                })
                .or_insert(ComponentBox {
                    x0: dx,
                    y0: dy,
                    x1: dx + 1,
                    y1: dy + 1,
                    area: 1,
                });
        }
    }

    boxes.into_values().collect()
}

/// Extract closed 3x-downsampled slot-background components inside `region`.
pub fn extract_region_components(
    integrals: &ImageIntegrals,
    region: (f32, f32, f32, f32),
    scale: f32,
) -> (i32, i32, Vec<ComponentBox>) {
    let width = integrals.width;
    let height = integrals.height;
    let x0 = ((width as f32 * region.0).floor() as usize).min(width);
    let y0 = ((height as f32 * region.1).floor() as usize).min(height);
    let mut x1 = ((width as f32 * region.2).floor() as usize).min(width);
    let y1 = ((height as f32 * region.3).floor() as usize).min(height);

    // Full-screen stash panel width scales with height, not ultrawide width.
    if region.0 == 0.0 && region.2 <= 0.27 && (width as f32 / height.max(1) as f32) >= 1.35 {
        let h_edge = ((height as f32 * 0.63) as usize).min((width as f32 * 0.52) as usize);
        x1 = x1.max(h_edge).min(width);
    }

    if x1 <= x0 + 8 || y1 <= y0 + 8 {
        return (x0 as i32, y0 as i32, Vec::new());
    }

    let rw = x1 - x0;
    let rh = y1 - y0;
    let mut sub_mask = vec![false; rw * rh];
    for y in 0..rh {
        let src_off = (y0 + y) * width + x0;
        let dst_off = y * rw;
        sub_mask[dst_off..dst_off + rw]
            .copy_from_slice(&integrals.slot_bg_mask[src_off..src_off + rw]);
    }

    let k = (((15.0 * scale).round() as usize) | 1).max(5);
    let closed = binary_closing(&sub_mask, rw, rh, k);
    let comps = label_components_ds3(&closed, rw, rh);
    (x0 as i32, y0 as i32, comps)
}

/// Snap each candidate slot rect to the local offset maximizing slot-background fraction.
fn refine_slots(integrals: &ImageIntegrals, slots: &[RectI], scale: f32) -> Vec<RectI> {
    if slots.is_empty() {
        return Vec::new();
    }
    let radius = (22.0 * scale).round().max(6.0) as i32;
    let mut out = Vec::with_capacity(slots.len());

    for &s in slots {
        let mut bx = s.x;
        let mut by = s.y;
        let mut best_f = integrals.slot_bg_fraction(s);

        // Coarse pass: step 3
        let mut best_c = best_f;
        let mut cdx = 0;
        let mut cdy = 0;
        let mut dy = -radius;
        while dy <= radius {
            let mut dx = -radius;
            while dx <= radius {
                let f = integrals.slot_bg_fraction(RectI::new(bx + dx, by + dy, s.w, s.h));
                if f > best_c {
                    best_c = f;
                    cdx = dx;
                    cdy = dy;
                }
                dx += 3;
            }
            dy += 3;
        }
        if best_c > best_f + 0.01 {
            bx += cdx;
            by += cdy;
            best_f = best_c;
        }

        // Fine pass: +-3 step 1
        let mut best_fine = best_f;
        let mut fdx = 0;
        let mut fdy = 0;
        for dy in -3..=3 {
            for dx in -3..=3 {
                let f = integrals.slot_bg_fraction(RectI::new(bx + dx, by + dy, s.w, s.h));
                if f > best_fine {
                    best_fine = f;
                    fdx = dx;
                    fdy = dy;
                }
            }
        }
        if best_fine > best_f + 0.005 {
            bx += fdx;
            by += fdy;
            best_f = best_fine;
        }

        if best_f >= 0.06 {
            out.push(RectI::new(bx, by, s.w, s.h));
        }
    }

    out.sort_by_key(|r| (r.y, r.x));
    let dedupe_px = (12.0 * scale).max(4.0);
    let mut uniq: Vec<RectI> = Vec::with_capacity(out.len());
    for s in out {
        if !uniq.iter().any(|u| {
            ((s.x - u.x).abs() as f32) < dedupe_px && ((s.y - u.y).abs() as f32) < dedupe_px
        }) {
            uniq.push(s);
        }
    }
    uniq
}

/// Detect occupied slot rectangles in `region` using pre-extracted components
/// (avoiding repeated morphological closing across multiple reward geometries).
pub fn detect_slots_from_components(
    integrals: &ImageIntegrals,
    origin_x: i32,
    origin_y: i32,
    components: &[ComponentBox],
    geometry: SlotGeometry,
    scale: f32,
    include_unsnapped: bool,
) -> Vec<RectI> {
    let (slot_w, slot_h, pitch_x, pitch_y) = geometry;
    let ds = 3i32;
    let min_side = (slot_w.min(slot_h) * 0.54 * scale).max(16.0);
    let min_area = (min_side * min_side * 0.75).max(220.0);

    let mut raw_slots: Vec<RectI> = Vec::new();
    let sw_px = (slot_w * scale).round().max(8.0) as i32;
    let sh_px = (slot_h * scale).round().max(8.0) as i32;
    let px_s = (pitch_x * scale).max(8.0);
    let py_s = (pitch_y * scale).max(8.0);

    for comp in components {
        let x = comp.x0 as i32 * ds + origin_x;
        let y = comp.y0 as i32 * ds + origin_y;
        let w = (comp.x1 - comp.x0) as i32 * ds;
        let h = (comp.y1 - comp.y0) as i32 * ds;
        let area_px = (comp.area * 9) as f32;
        if (w as f32) < min_side || (h as f32) < min_side || area_px < min_area {
            continue;
        }
        let cols = (((w as f32 + (pitch_x - slot_w) * scale) / px_s).round() as i32).max(1);
        let rows = (((h as f32 + (pitch_y - slot_h) * scale) / py_s).round() as i32).max(1);
        for r in 0..rows {
            for c in 0..cols {
                let cx = x + (c as f32 * px_s) as i32;
                let cy = y + (r as f32 * py_s) as i32;
                raw_slots.push(RectI::new(cx, cy, sw_px, sh_px));
            }
        }
    }

    raw_slots.sort_by_key(|r| (r.y, r.x));
    let dedupe_px = (12.0 * scale).max(4.0);
    let mut uniq: Vec<RectI> = Vec::with_capacity(raw_slots.len());
    for s in raw_slots {
        if !uniq.iter().any(|u| {
            ((s.x - u.x).abs() as f32) < dedupe_px && ((s.y - u.y).abs() as f32) < dedupe_px
        }) {
            uniq.push(s);
        }
    }

    let snapped = refine_slots(integrals, &uniq, scale);
    if !include_unsnapped {
        return snapped;
    }

    let mut merged = snapped;
    for s in uniq {
        if integrals.slot_bg_fraction(s) < 0.06 {
            continue;
        }
        if merged.iter().any(|u| {
            ((s.x - u.x).abs() as f32) < dedupe_px && ((s.y - u.y).abs() as f32) < dedupe_px
        }) {
            continue;
        }
        merged.push(s);
    }
    merged.sort_by_key(|r| (r.y, r.x));
    merged
}

pub fn detect_slots(
    integrals: &ImageIntegrals,
    region: (f32, f32, f32, f32),
    geometry: SlotGeometry,
    scale_override: Option<f32>,
    include_unsnapped: bool,
) -> Vec<RectI> {
    let scale = scale_override.unwrap_or_else(|| integrals.height as f32 / REF_H);
    let (ox, oy, comps) = extract_region_components(integrals, region, scale);
    detect_slots_from_components(integrals, ox, oy, &comps, geometry, scale, include_unsnapped)
}

/// Estimate effective PoE 2 UI scale for cropped single-panel images (`w / h < 1.35`).
pub fn estimate_cropped_scale(width: u32, height: u32) -> f32 {
    let w = width as f32;
    let h = height as f32;
    // Standard 1440p PoE 2 Stash/Inventory panel width is ~880px.
    let by_w = w / 880.0;
    let by_h = h / REF_H;
    by_w.max(by_h).clamp(0.45, 2.0)
}

#[derive(Debug, Clone)]
pub struct DetectedGrid {
    pub x: i32,
    pub y: i32,
    pub cell_w: i32,
    pub cell_h: i32,
    pub cols: usize,
    pub rows: usize,
    pub score: f32,
    pub kind: &'static str,
}

impl DetectedGrid {
    pub fn cells(&self) -> Vec<RectI> {
        let mut out = Vec::with_capacity(self.cols * self.rows);
        for r in 0..self.rows {
            for c in 0..self.cols {
                out.push(RectI::new(
                    self.x + (c as i32) * self.cell_w,
                    self.y + (r as i32) * self.cell_h,
                    self.cell_w,
                    self.cell_h,
                ));
            }
        }
        out
    }
}

fn best_periodicity_for_cell(profile: &[f32], cell: usize) -> (usize, f32) {
    let n = profile.len();
    if cell < 8 || n < cell * 2 {
        return (0, -1e9);
    }
    let mut mean_all = 0.0f64;
    for &v in profile {
        mean_all += v as f64;
    }
    mean_all /= n as f64;

    let mut best_off = 0usize;
    let mut best_score = f64::NEG_INFINITY;
    for off in 0..cell {
        let mut sum = 0.0f64;
        let mut cnt = 0usize;
        let mut pos = off;
        while pos < n {
            sum += profile[pos] as f64;
            cnt += 1;
            pos += cell;
        }
        if cnt >= 2 {
            let sc = sum / cnt as f64 - mean_all;
            if sc > best_score {
                best_score = sc;
                best_off = off;
            }
        }
    }
    (best_off, best_score as f32)
}

fn count_grid_lines(profile: &[f32], start: usize, cell: usize) -> (usize, usize) {
    let mut lines: Vec<f32> = Vec::new();
    let mut pos = start;
    while pos < profile.len() {
        let lo = pos.saturating_sub(2);
        let hi = (pos + 2).min(profile.len() - 1);
        let mut peak = 0.0f32;
        for &v in &profile[lo..=hi] {
            if v > peak {
                peak = v;
            }
        }
        lines.push(peak);
        pos += cell;
    }
    if lines.len() < 2 {
        return (0, start);
    }
    let max_v = lines.iter().copied().fold(0.0f32, f32::max);
    if max_v <= 0.0 {
        return (0, start);
    }
    let strong = max_v * 0.45;
    let first = lines.iter().position(|&v| v >= strong).unwrap_or(0);
    let last = lines
        .iter()
        .rposition(|&v| v >= strong)
        .unwrap_or(lines.len() - 1);
    if last <= first {
        return (0, start);
    }
    (last - first, start + first * cell)
}

/// Detect a periodic uniform grid (`12x12` Regular Stash, `24x24` Quad Stash,
/// or `12x5` Inventory) inside `region` via vertical + horizontal edge-profile
/// autocorrelation, with half-period anti-aliasing so `24x24` Quad grids are
/// never misclassified as `12x12`.
pub fn detect_uniform_grid(
    img: &RgbImage,
    region: (f32, f32, f32, f32),
    min_cols: usize,
    min_rows: usize,
) -> Option<DetectedGrid> {
    let width = img.width() as usize;
    let height = img.height() as usize;
    let x0 = ((width as f32 * region.0).floor() as usize).min(width);
    let y0 = ((height as f32 * region.1).floor() as usize).min(height);
    let x1 = ((width as f32 * region.2).floor() as usize).min(width);
    let y1 = ((height as f32 * region.3).floor() as usize).min(height);
    if x1 <= x0 + 64 || y1 <= y0 + 64 {
        return None;
    }
    let rw = x1 - x0;
    let rh = y1 - y0;

    // Build grayscale buffer for the region
    let raw = img.as_raw();
    let mut gray = vec![0.0f32; rw * rh];
    for y in 0..rh {
        let src_row = (y0 + y) * width * 3;
        let dst_row = y * rw;
        for x in 0..rw {
            let p = src_row + (x0 + x) * 3;
            gray[dst_row + x] =
                0.299 * raw[p] as f32 + 0.587 * raw[p + 1] as f32 + 0.114 * raw[p + 2] as f32;
        }
    }

    // Vertical-line edge profile (length rw - 1) and horizontal-line edge profile (length rh - 1)
    let mut col_profile = vec![0.0f32; rw - 1];
    for y in 0..rh {
        let row = y * rw;
        for x in 0..rw - 1 {
            col_profile[x] += (gray[row + x + 1] - gray[row + x]).abs();
        }
    }
    let inv_rh = 1.0 / rh as f32;
    for v in &mut col_profile {
        *v *= inv_rh;
    }

    let mut row_profile = vec![0.0f32; rh - 1];
    for y in 0..rh - 1 {
        let r0 = y * rw;
        let r1 = (y + 1) * rw;
        let mut acc = 0.0f32;
        for x in 0..rw {
            acc += (gray[r1 + x] - gray[r0 + x]).abs();
        }
        row_profile[y] = acc / rw as f32;
    }

    let cell_min = 16usize;
    let cell_max = 120usize.min(rw / 4).min(rh / 4);
    if cell_max < cell_min {
        return None;
    }

    let mut per_cell: Vec<(usize, usize, usize, f32)> = Vec::with_capacity(cell_max - cell_min + 1);
    let mut best = (0usize, 0usize, 0usize, f32::NEG_INFINITY);
    for cell in cell_min..=cell_max {
        let (ox, sx) = best_periodicity_for_cell(&col_profile, cell);
        let (oy, sy) = best_periodicity_for_cell(&row_profile, cell);
        let sc = sx + sy;
        per_cell.push((cell, ox, oy, sc));
        if sc > best.3 {
            best = (cell, ox, oy, sc);
        }
    }

    let (mut chosen_cell, mut chosen_ox, mut chosen_oy, mut chosen_score) = best;
    if chosen_score < 5.5 {
        return None;
    }

    // Anti-harmonic check: a true 24x24 Quad grid with period P scores almost as high
    // at period P as at its 2*P super-harmonic (whereas a 12x12 grid drops ~50% at P/2).
    if chosen_cell >= 32 {
        let half_target = chosen_cell / 2;
        let mut best_half: Option<(usize, usize, usize, f32)> = None;
        for &(c, ox, oy, sc) in &per_cell {
            if c.abs_diff(half_target) <= 1 {
                if best_half.map(|b| sc > b.3).unwrap_or(true) {
                    best_half = Some((c, ox, oy, sc));
                }
            }
        }
        if let Some((hc, hox, hoy, hsc)) = best_half {
            if hsc >= chosen_score * 0.72 {
                let (hcols, _) = count_grid_lines(&col_profile, hox, hc);
                let (hrows, _) = count_grid_lines(&row_profile, hoy, hc);
                if hcols >= 18 && hrows >= 18 && hcols <= 28 && hrows <= 28 {
                    chosen_cell = hc;
                    chosen_ox = hox;
                    chosen_oy = hoy;
                    chosen_score = hsc;
                }
            }
        }
    }

    let (cols, gx) = count_grid_lines(&col_profile, chosen_ox, chosen_cell);
    let (rows, gy) = count_grid_lines(&row_profile, chosen_oy, chosen_cell);
    if cols < min_cols || rows < min_rows || cols > 28 || rows > 28 {
        return None;
    }

    let kind = if cols >= 20 && rows >= 20 {
        "quad_24x24"
    } else if cols >= 10 && cols <= 13 && rows >= 4 && rows <= 6 {
        "inventory_12x5"
    } else if cols >= 10 && cols <= 14 && rows >= 10 && rows <= 14 {
        "regular_12x12"
    } else {
        "uniform_grid"
    };

    Some(DetectedGrid {
        x: (x0 + gx) as i32,
        y: (y0 + gy) as i32,
        cell_w: chosen_cell as i32,
        cell_h: chosen_cell as i32,
        cols,
        rows,
        score: chosen_score,
        kind,
    })
}

/// Grid-line contrast alignment offset `(dx, dy, line_score)` for the fixed PoE 2
/// right-hand 12x5 inventory panel anchor.
fn inventory_origin_offset(img: &RgbImage, x0: f32, y0: f32, pitch: f32, scale: f32) -> (i32, i32, f32) {
    let width = img.width() as i32;
    let height = img.height() as i32;
    let margin = (30.0 * scale).round() as i32;
    let reach = (14.0 * scale).round().max(4.0) as i32;
    let side = ((7.0 * scale).round() as i32).max(2);
    let gx = x0.round() as i32;
    let gy = y0.round() as i32;

    if gx - margin < 0 || gy - margin < 0 {
        return (0, 0, 0.0);
    }

    let col_y0 = (gy - reach).clamp(0, height);
    let col_y1 = (gy + (5.0 * pitch) as i32 + reach).clamp(0, height);
    let col_x0 = (gx - margin).clamp(0, width);
    let col_x1 = width;
    if col_y1 <= col_y0 || col_x1 <= col_x0 {
        return (0, 0, 0.0);
    }

    let raw = img.as_raw();
    let w_us = width as usize;

    let mut col_prof = vec![0.0f32; (col_x1 - col_x0) as usize];
    for y in col_y0..col_y1 {
        let r_off = (y as usize) * w_us * 3;
        for x in col_x0..col_x1 {
            let p = r_off + (x as usize) * 3;
            let g = (0.299 * raw[p] as f32 + 0.587 * raw[p + 1] as f32 + 0.114 * raw[p + 2] as f32)
                .min(80.0);
            col_prof[(x - col_x0) as usize] += g;
        }
    }
    let inv_col_h = 1.0 / (col_y1 - col_y0) as f32;
    for v in &mut col_prof {
        *v *= inv_col_h;
    }

    let row_y0 = (gy - margin).clamp(0, height);
    let row_y1 = (gy + (5.0 * pitch) as i32 + margin).clamp(0, height);
    let row_x0 = (gx - reach).clamp(0, width);
    let row_x1 = (gx + (12.0 * pitch) as i32 + reach).clamp(0, width);
    if row_y1 <= row_y0 || row_x1 <= row_x0 {
        return (0, 0, 0.0);
    }

    let mut row_prof = vec![0.0f32; (row_y1 - row_y0) as usize];
    let inv_row_w = 1.0 / (row_x1 - row_x0) as f32;
    for y in row_y0..row_y1 {
        let r_off = (y as usize) * w_us * 3;
        let mut acc = 0.0f32;
        for x in row_x0..row_x1 {
            let p = r_off + (x as usize) * 3;
            let g = (0.299 * raw[p] as f32 + 0.587 * raw[p + 1] as f32 + 0.114 * raw[p + 2] as f32)
                .min(80.0);
            acc += g;
        }
        row_prof[(y - row_y0) as usize] = acc * inv_row_w;
    }

    let axis_score = |profile: &[f32], count: usize, off: i32| -> Option<f32> {
        let mut vals = Vec::with_capacity(count);
        for i in 0..count {
            let idx = (margin as f32 + i as f32 * pitch + off as f32).round() as i32;
            if idx < 0 || idx as usize >= profile.len() {
                return None;
            }
            let lo = (idx - side).clamp(0, profile.len() as i32 - 1) as usize;
            let hi = (idx + side).clamp(0, profile.len() as i32 - 1) as usize;
            vals.push(profile[idx as usize] - 0.5 * (profile[lo] + profile[hi]));
        }
        vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let keep = ((vals.len() * 2 + 2) / 3).max(1);
        let start = vals.len() - keep;
        let sum: f32 = vals[start..].iter().sum();
        Some(sum / keep as f32)
    };

    let mut best_dx = 0i32;
    let mut best_cx = f32::NEG_INFINITY;
    for dx in -reach..=reach {
        if let Some(cx) = axis_score(&col_prof, 12, dx) {
            if cx > best_cx {
                best_cx = cx;
                best_dx = dx;
            }
        }
    }

    let mut best_dy = 0i32;
    let mut best_ry = f32::NEG_INFINITY;
    for dy in -reach..=reach {
        if let Some(ry) = axis_score(&row_prof, 6, dy) {
            if ry > best_ry {
                best_ry = ry;
                best_dy = dy;
            }
        }
    }

    if best_cx.is_finite() && best_ry.is_finite() {
        (best_dx, best_dy, best_cx + best_ry)
    } else {
        (0, 0, 0.0)
    }
}

/// Detect the exact 12x5 PoE 2 inventory cell grid (supports full-screen right-panel
/// anchor + cropped single-panel inventory screenshots).
pub fn detect_inventory_slots(
    img: &RgbImage,
    integrals: &ImageIntegrals,
    is_cropped: bool,
) -> (Vec<RectI>, bool) {
    let width = img.width() as f32;
    let height = img.height() as f32;

    if is_cropped {
        // Cropped inventory panel (e.g. 880x1230): 12x5 grid sits in bottom half
        if let Some(grid) = detect_uniform_grid(img, (0.0, 0.45, 1.0, 0.96), 10, 4) {
            if grid.cols >= 10 && grid.cols <= 14 && grid.rows >= 4 && grid.rows <= 6 {
                return (grid.cells(), true);
            }
        }
        // Fallback: slot-bg detection in bottom half with cropped scale
        let scale = estimate_cropped_scale(img.width(), img.height());
        let slots = detect_slots(
            integrals,
            (0.0, 0.45, 1.0, 0.96),
            INVENTORY_GEOMETRY,
            Some(scale),
            false,
        );
        return (slots, false);
    }

    let scale = height / REF_H;
    let pitch = 70.5 * scale;
    let x0 = width - 21.0 * scale - 12.0 * pitch;
    let y0 = 786.0 * scale;

    if x0 >= 0.0 && y0 >= 0.0 {
        let (dx, dy, line_score) = inventory_origin_offset(img, x0, y0, pitch, scale);
        if line_score > 20.0 * scale {
            let mut cells = Vec::with_capacity(60);
            let p_int = pitch.round() as i32;
            for r in 0..5 {
                for c in 0..12 {
                    let cx = (x0 + dx as f32 + c as f32 * pitch) as i32;
                    let cy = (y0 + dy as f32 + r as f32 * pitch) as i32;
                    cells.push(RectI::new(cx, cy, p_int, p_int));
                }
            }
            return (cells, true);
        }
    }

    // Generic right-panel fallback
    let slots = detect_slots(integrals, INVENTORY_REGION, INVENTORY_GEOMETRY, None, false);
    (slots, false)
}

/// Drop Ritual Favours header icons (lock/reroll/hourglass buttons above grid top).
pub fn filter_header_icon_indices(rects: &[RectI], img_height: u32, is_cropped: bool) -> Vec<bool> {
    let n = rects.len();
    let mut keep = vec![true; n];
    if n < 5 {
        return keep;
    }
    let s = img_height as f32 / REF_H;
    let mut tops: Vec<i32> = rects.iter().map(|r| r.y).collect();
    tops.sort_unstable();
    let grid_top = tops
        .iter()
        .copied()
        .max_by_key(|&t| {
            tops.iter()
                .filter(|&&u| ((u - t).abs() as f32) <= 12.0 * s)
                .count()
        })
        .unwrap_or(0);

    let max_header_y = if is_cropped { 0.16 } else { 0.22 } * img_height as f32;
    for (i, r) in rects.iter().enumerate() {
        let narrow = (r.w as f32) <= 90.0 * s && (r.h as f32) <= 180.0 * s;
        let above = r.cy() < grid_top as f32 && (r.y as f32) < max_header_y;
        if narrow && above {
            keep[i] = false;
        }
    }
    keep
}

fn slot_origin_pitch(rects: &[RectI]) -> f32 {
    if rects.is_empty() {
        return 0.0;
    }
    let mut sizes: Vec<i32> = rects.iter().map(|r| r.w.max(r.h)).collect();
    sizes.sort_unstable();
    sizes[sizes.len() / 2] as f32
}

/// Filter detached world-scenery false matches outside the reward window grid cluster.
/// Returns a `Vec<bool>` mask indicating which items belong to the reward grid.
pub fn reward_grid_cluster_mask(rects: &[RectI], totals: &[f64]) -> Vec<bool> {
    let n = rects.len();
    if n <= 2 {
        return vec![true; n];
    }
    let mut pitch = slot_origin_pitch(rects);
    if pitch <= 0.0 {
        return vec![true; n];
    }
    let mut small: Vec<i32> = rects.iter().map(|r| r.w.min(r.h)).collect();
    small.sort_unstable();
    let quartile = small[small.len() / 4] as f32;
    if quartile > 0.0 && quartile < pitch {
        pitch = quartile;
    }

    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }

    let edge_gap = |a: RectI, b: RectI| -> f32 {
        let gx = (b.x - (a.x + a.w)).max(a.x - (b.x + b.w)).max(0) as f32;
        let gy = (b.y - (a.y + a.h)).max(a.y - (b.y + b.h)).max(0) as f32;
        gx.max(gy) / pitch
    };

    for i in 0..n {
        for j in (i + 1)..n {
            if edge_gap(rects[i], rects[j]) <= 3.2 {
                let ri = find(&mut parent, i);
                let rj = find(&mut parent, j);
                if ri != rj {
                    parent[ri] = rj;
                }
            }
        }
    }

    let mut clusters: std::collections::HashMap<usize, Vec<usize>> = std::collections::HashMap::new();
    for i in 0..n {
        clusters.entry(find(&mut parent, i)).or_default().push(i);
    }
    if clusters.len() <= 1 {
        return vec![true; n];
    }

    let best_cluster = clusters
        .values()
        .max_by(|a, b| {
            a.len().cmp(&b.len()).then_with(|| {
                let sa: f64 = a.iter().map(|&idx| totals[idx]).sum();
                let sb: f64 = b.iter().map(|&idx| totals[idx]).sum();
                sa.partial_cmp(&sb).unwrap_or(std::cmp::Ordering::Equal)
            })
        })
        .unwrap();

    if best_cluster.len() < 3 {
        return vec![true; n];
    }

    let mut in_best = vec![false; n];
    let mut bx0 = i32::MAX;
    let mut by0 = i32::MAX;
    let mut bx1 = i32::MIN;
    let mut by1 = i32::MIN;
    for &idx in best_cluster {
        in_best[idx] = true;
        let r = rects[idx];
        bx0 = bx0.min(r.x);
        by0 = by0.min(r.y);
        bx1 = bx1.max(r.x + r.w);
        by1 = by1.max(r.y + r.h);
    }

    let mut keep = vec![false; n];
    let max_gap = 3.2 * pitch;
    for i in 0..n {
        if in_best[i] {
            keep[i] = true;
            continue;
        }
        let r = rects[i];
        let gap = (bx0 - (r.x + r.w))
            .max(r.x - bx1)
            .max(by0 - (r.y + r.h))
            .max(r.y - by1)
            .max(0) as f32;
        if gap <= max_gap {
            keep[i] = true;
        }
    }
    keep
}

/// Derive a search bounding box `(x0, y0, x1, y1)` from a confident cluster of `>= 3`
/// reward matches to keep later geometries out of world scenery.
pub fn reward_search_region(rects: &[RectI], totals: &[f64], cell_pitch: f32) -> Option<[f32; 4]> {
    let n = rects.len();
    if n < 3 || cell_pitch <= 0.0 {
        return None;
    }
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    let edge_gap = |a: RectI, b: RectI| -> f32 {
        let gx = (b.x - (a.x + a.w)).max(a.x - (b.x + b.w)).max(0) as f32;
        let gy = (b.y - (a.y + a.h)).max(a.y - (b.y + b.h)).max(0) as f32;
        gx.max(gy) / cell_pitch
    };
    for i in 0..n {
        for j in (i + 1)..n {
            if edge_gap(rects[i], rects[j]) <= 3.2 {
                let ri = find(&mut parent, i);
                let rj = find(&mut parent, j);
                if ri != rj {
                    parent[ri] = rj;
                }
            }
        }
    }
    let mut clusters: std::collections::HashMap<usize, Vec<usize>> = std::collections::HashMap::new();
    for i in 0..n {
        clusters.entry(find(&mut parent, i)).or_default().push(i);
    }
    let best = clusters.values().max_by(|a, b| {
        a.len().cmp(&b.len()).then_with(|| {
            let sa: f64 = a.iter().map(|&idx| totals[idx]).sum();
            let sb: f64 = b.iter().map(|&idx| totals[idx]).sum();
            sa.partial_cmp(&sb).unwrap_or(std::cmp::Ordering::Equal)
        })
    })?;
    if best.len() < 3 {
        return None;
    }
    let mut x0 = i32::MAX;
    let mut y0 = i32::MAX;
    let mut x1 = i32::MIN;
    let mut y1 = i32::MIN;
    for &idx in best {
        let r = rects[idx];
        x0 = x0.min(r.x);
        y0 = y0.min(r.y);
        x1 = x1.max(r.x + r.w);
        y1 = y1.max(r.y + r.h);
    }
    Some([
        x0 as f32 - cell_pitch,
        y0 as f32 - cell_pitch,
        x1 as f32 + cell_pitch,
        y1 as f32 + cell_pitch,
    ])
}

#[inline]
pub fn slot_in_search_bound(rect: RectI, bound: Option<[f32; 4]>) -> bool {
    let Some([bx0, by0, bx1, by1]) = bound else {
        return true;
    };
    let cx = rect.cx();
    let cy = rect.cy();
    cx >= bx0 && cx <= bx1 && cy >= by0 && cy <= by1
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    fn draw_synthetic_grid(cols: usize, rows: usize, cell: u32, ox: u32, oy: u32, w: u32, h: u32) -> RgbImage {
        let mut img = RgbImage::from_pixel(w, h, Rgb([10, 12, 16]));
        // Draw dark navy cell interiors with bright gold/grey grid borders
        for r in 0..rows {
            for c in 0..cols {
                let x0 = ox + c as u32 * cell;
                let y0 = oy + r as u32 * cell;
                for y in (y0 + 1)..(y0 + cell).min(h) {
                    for x in (x0 + 1)..(x0 + cell).min(w) {
                        img.put_pixel(x, y, Rgb([14, 18, 46]));
                    }
                }
            }
        }
        // Horizontal border lines
        for r in 0..=rows {
            let y = oy + r as u32 * cell;
            if y < h {
                for x in ox..(ox + cols as u32 * cell).min(w) {
                    img.put_pixel(x, y, Rgb([92, 84, 72]));
                }
            }
        }
        // Vertical border lines
        for c in 0..=cols {
            let x = ox + c as u32 * cell;
            if x < w {
                for y in oy..(oy + rows as u32 * cell).min(h) {
                    img.put_pixel(x, y, Rgb([92, 84, 72]));
                }
            }
        }
        img
    }

    #[test]
    fn detects_synthetic_12x12_regular_and_24x24_quad_stash_tabs() {
        // 12x12 Regular Stash Tab at 1440p (cell = 68px)
        let img12 = draw_synthetic_grid(12, 12, 68, 24, 180, 1920, 1440);
        let grid12 = detect_uniform_grid(&img12, (0.0, 0.08, 0.55, 0.92), 6, 6)
            .expect("should detect 12x12 regular stash grid");
        assert_eq!(grid12.kind, "regular_12x12");
        assert_eq!(grid12.cols, 12);
        assert_eq!(grid12.rows, 12);
        assert!((grid12.cell_w - 68).abs() <= 1);

        // 24x24 Quad Stash Tab at 1440p (cell = 34px) - MUST NOT alias to 12x12!
        let img24 = draw_synthetic_grid(24, 24, 34, 24, 180, 1920, 1440);
        let grid24 = detect_uniform_grid(&img24, (0.0, 0.08, 0.55, 0.92), 6, 6)
            .expect("should detect 24x24 quad stash grid");
        assert_eq!(grid24.kind, "quad_24x24");
        assert_eq!(grid24.cols, 24);
        assert_eq!(grid24.rows, 24);
        assert!((grid24.cell_w - 34).abs() <= 1);
    }

    #[test]
    fn reward_grid_cluster_drops_detached_scenery_false_positive() {
        // 4 real items in a reward grid around x=800..1020, y=300..520
        // plus 1 isolated scenery false positive at x=80, y=200 worth 500 Ex!
        let rects = vec![
            RectI::new(800, 300, 72, 72),
            RectI::new(874, 300, 72, 72),
            RectI::new(800, 374, 72, 72),
            RectI::new(874, 374, 144, 144),
            RectI::new(80, 200, 72, 72), // detached scenery fire orb
        ];
        let totals = vec![10.0, 25.0, 5.0, 40.0, 1500.0];
        let mask = reward_grid_cluster_mask(&rects, &totals);
        assert_eq!(mask, vec![true, true, true, true, false]);
    }

    #[test]
    fn three_color_slot_bg_mask_and_integral_match_exact() {
        let mut img = RgbImage::from_pixel(100, 100, Rgb([10, 10, 10]));
        // Navy patch 20x20
        for y in 10..30 {
            for x in 10..30 {
                img.put_pixel(x, y, Rgb([14, 18, 52]));
            }
        }
        // Dark-red reward patch 20x20
        for y in 40..60 {
            for x in 10..30 {
                img.put_pixel(x, y, Rgb([45, 5, 5]));
            }
        }
        // Unique-brown patch 20x20
        for y in 70..90 {
            for x in 10..30 {
                img.put_pixel(x, y, Rgb([68, 42, 20]));
            }
        }
        let ii = ImageIntegrals::build(&img);
        assert!((ii.slot_bg_fraction(RectI::new(10, 10, 20, 20)) - 1.0).abs() < 1e-4);
        assert!((ii.slot_bg_fraction(RectI::new(10, 40, 20, 20)) - 1.0).abs() < 1e-4);
        assert!((ii.slot_bg_fraction(RectI::new(10, 70, 20, 20)) - 1.0).abs() < 1e-4);
        assert!(ii.slot_bg_fraction(RectI::new(60, 60, 20, 20)) < 1e-4);
    }
}
