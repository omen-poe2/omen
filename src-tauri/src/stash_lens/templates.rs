//! Template icon downloader, disk cache, and pure-Rust feature vectorizers
//! for Omen Stash & Reward Lens.
//!
//! - Downloads missing icons concurrently (16 in-flight, 8s timeout) into
//!   `%APPDATA%\Omen\lens-cache\icons\<sha256_prefix>.webp`.
//! - Persists precomputed feature vectors atomically in
//!   `%APPDATA%\Omen\lens-cache\templates_v1.bin` for `<20ms` cold loads.

use crate::paths::lens_cache_dir;
use crate::state::{write_file_atomic, AppRuntime, LensIconCatalogEntry};
use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use image::imageops::{resize, FilterType};
use image::{Rgb, RgbImage, RgbaImage};
use once_cell::sync::Lazy;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::sync::Semaphore;

pub const TEMPLATE_SIZE: usize = 32;
pub const FULL_VEC_LEN: usize = TEMPLATE_SIZE * TEMPLATE_SIZE * 3; // 3072
pub const COARSE_SIZE: usize = 16;
pub const COARSE_VEC_LEN: usize = COARSE_SIZE * COARSE_SIZE; // 256
pub const UNIQUE_FULL_SIZE: usize = 48;
pub const UNIQUE_FULL_LEN: usize = UNIQUE_FULL_SIZE * UNIQUE_FULL_SIZE * 3; // 6912
pub const UNIQUE_COARSE_SIZE: usize = 24;
pub const UNIQUE_COARSE_LEN: usize = UNIQUE_COARSE_SIZE * UNIQUE_COARSE_SIZE * 3; // 1728

pub const STACKABLE_BG: [u8; 3] = [24, 20, 16];
pub const NAVY_BG: [u8; 3] = [8, 10, 38];

const CACHE_MAGIC: &[u8; 8] = b"OMENLNS1";
const CACHE_VERSION: u32 = 1;
const USER_AGENT: &str = concat!("Omen-PoE2-Companion/", env!("CARGO_PKG_VERSION"));

static FULL_MASK: Lazy<([bool; FULL_VEC_LEN], f32)> = Lazy::new(|| {
    let mut mask = [true; FULL_VEC_LEN];
    let mut count = 0usize;
    for y in 0..TEMPLATE_SIZE {
        for x in 0..TEMPLATE_SIZE {
            let keep = !((y < 11 && x < 13) || (y >= 23 && x >= 21));
            let base = (y * TEMPLATE_SIZE + x) * 3;
            mask[base] = keep;
            mask[base + 1] = keep;
            mask[base + 2] = keep;
            if keep {
                count += 3;
            }
        }
    }
    (mask, count as f32)
});

static COARSE_MASK: Lazy<([bool; COARSE_VEC_LEN], f32)> = Lazy::new(|| {
    let mut mask = [true; COARSE_VEC_LEN];
    let mut count = 0usize;
    for y in 0..COARSE_SIZE {
        for x in 0..COARSE_SIZE {
            let keep = !((y < 6 && x < 7) || (y >= 12 && x >= 11));
            mask[y * COARSE_SIZE + x] = keep;
            if keep {
                count += 1;
            }
        }
    }
    (mask, count as f32)
});

static GEM_WEIGHTS: Lazy<([f32; FULL_VEC_LEN], f32)> = Lazy::new(|| {
    let mut ww = [0.0f32; FULL_VEC_LEN];
    let mut sum = 0.0f32;
    let numeral_y = (TEMPLATE_SIZE as f32 * 0.65) as usize; // 20
    let corner_y = TEMPLATE_SIZE / 4; // 8
    let corner_x = TEMPLATE_SIZE / 3; // 10
    for y in 0..TEMPLATE_SIZE {
        for x in 0..TEMPLATE_SIZE {
            let w = if y >= numeral_y || (y < corner_y && x < corner_x) {
                0.0f32
            } else if x < TEMPLATE_SIZE / 2 {
                2.0f32
            } else {
                1.0f32
            };
            let base = (y * TEMPLATE_SIZE + x) * 3;
            ww[base] = w;
            ww[base + 1] = w;
            ww[base + 2] = w;
            if w > 0.0 {
                sum += w * 3.0;
            }
        }
    }
    (ww, sum)
});

#[derive(Debug, Clone)]
pub struct StackableTemplate {
    pub name: String,
    pub category: String,
    pub icon_url: String,
    pub coarse_vec: [f32; COARSE_VEC_LEN],
    pub full_vec: [f32; FULL_VEC_LEN],
}

#[derive(Debug, Clone)]
pub struct UniqueTemplate {
    pub name: String,
    pub base_type: String,
    pub category: String,
    pub icon_url: String,
    pub footprint: (u8, u8),
    pub coarse24: Vec<f32>, // 1728 floats
    pub full48: Vec<f32>,   // 6912 floats
}

#[derive(Debug, Clone)]
pub struct LensTemplateIndex {
    pub league: String,
    pub manifest_hash: String,
    pub stackables: Vec<StackableTemplate>,
    pub uniques_by_fp: HashMap<(u8, u8), Vec<UniqueTemplate>>,
    pub uncut_gems: Vec<(String, [f32; FULL_VEC_LEN])>,
}

impl LensTemplateIndex {
    pub fn empty(league: impl Into<String>) -> Self {
        Self {
            league: league.into(),
            manifest_hash: String::new(),
            stackables: Vec::new(),
            uniques_by_fp: HashMap::new(),
            uncut_gems: Vec::new(),
        }
    }

    pub fn stackable_count(&self) -> usize {
        self.stackables.len()
    }

    /// Number of unique item templates (counting each normal/desat pair as 1 unique entry).
    pub fn unique_count(&self) -> usize {
        self.uniques_by_fp
            .values()
            .map(|v| (v.len() + 1) / 2)
            .sum()
    }

    pub fn total_count(&self) -> usize {
        self.stackable_count() + self.unique_count() + self.uncut_gems.len()
    }
}

/// Shared runtime state held on `AppRuntime` for template indexing & sync progress.
pub struct LensRuntimeState {
    pub index: RwLock<Option<Arc<LensTemplateIndex>>>,
    pub syncing: AtomicBool,
    pub sync_done: AtomicUsize,
    pub sync_total: AtomicUsize,
    pub last_error: RwLock<String>,
    pub sync_lock: tokio::sync::Mutex<()>,
}

impl LensRuntimeState {
    pub fn new() -> Self {
        Self {
            index: RwLock::new(None),
            syncing: AtomicBool::new(false),
            sync_done: AtomicUsize::new(0),
            sync_total: AtomicUsize::new(0),
            last_error: RwLock::new(String::new()),
            sync_lock: tokio::sync::Mutex::new(()),
        }
    }

    pub fn current_index(&self) -> Option<Arc<LensTemplateIndex>> {
        self.index.read().ok().and_then(|g| g.clone())
    }

    pub fn is_ready(&self) -> bool {
        self.current_index()
            .map(|idx| idx.total_count() > 0)
            .unwrap_or(false)
    }
}

impl Default for LensRuntimeState {
    fn default() -> Self {
        Self::new()
    }
}

/// Decode a PoE item cell footprint `(w, h)` from a `web.poecdn.com` icon URL.
///
/// PoE CDN URLs embed base64url JSON metadata like `[25,14,{"f":...,"w":2,"h":3}]`.
/// Exchange stackable icons (`assets.poe.ninja`) have no such segment and default to `(1, 1)`.
pub fn decode_poecdn_footprint(url: &str) -> (u8, u8) {
    for seg in url.split('/') {
        let trimmed = seg.trim();
        if trimmed.len() < 8 {
            continue;
        }
        let no_pad = trimmed.trim_end_matches('=');
        let decoded = URL_SAFE_NO_PAD
            .decode(no_pad)
            .or_else(|_| URL_SAFE.decode(trimmed));
        let Ok(bytes) = decoded else {
            continue;
        };
        let Ok(val) = serde_json::from_slice::<Value>(&bytes) else {
            continue;
        };
        if let Some(arr) = val.as_array() {
            for part in arr {
                if let Some(obj) = part.as_object() {
                    if let (Some(w), Some(h)) = (
                        obj.get("w").and_then(|v| v.as_u64()),
                        obj.get("h").and_then(|v| v.as_u64()),
                    ) {
                        if (1..=4).contains(&w) && (1..=4).contains(&h) {
                            return (w as u8, h as u8);
                        }
                    }
                }
            }
        }
    }
    (1, 1)
}

/// Alpha-composite an RGBA icon onto a solid RGB background.
pub fn composite_rgba(rgba: &RgbaImage, bg: [u8; 3]) -> RgbImage {
    let (w, h) = rgba.dimensions();
    let mut out = RgbImage::new(w, h);
    for (p_in, p_out) in rgba.pixels().zip(out.pixels_mut()) {
        let [r, g, b, a] = p_in.0;
        let af = a as u16;
        let inv = 255u16 - af;
        let nr = ((r as u16 * af + bg[0] as u16 * inv + 127) / 255) as u8;
        let ng = ((g as u16 * af + bg[1] as u16 * inv + 127) / 255) as u8;
        let nb = ((b as u16 * af + bg[2] as u16 * inv + 127) / 255) as u8;
        *p_out = Rgb([nr, ng, nb]);
    }
    out
}

/// 50%-desaturated copy matching Pillow `ImageEnhance.Color(img).enhance(0.5)`.
pub fn desaturate_50(img: &RgbImage) -> RgbImage {
    let (w, h) = img.dimensions();
    let mut out = RgbImage::new(w, h);
    for (p_in, p_out) in img.pixels().zip(out.pixels_mut()) {
        let [r, g, b] = p_in.0;
        let gray = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
        let nr = ((r as f32 + gray) * 0.5).round().clamp(0.0, 255.0) as u8;
        let ng = ((g as f32 + gray) * 0.5).round().clamp(0.0, 255.0) as u8;
        let nb = ((b as f32 + gray) * 0.5).round().clamp(0.0, 255.0) as u8;
        *p_out = Rgb([nr, ng, nb]);
    }
    out
}

/// Repaint dark-red reward slot background pixels to dark navy `(8, 10, 38)`.
#[inline]
pub fn normalize_red_bg_pixel(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    if r >= 25.0 && r < 95.0 && g < 40.0 && b < 40.0 && r > g + 18.0 && r > b + 18.0 {
        (8.0, 10.0, 38.0)
    } else {
        (r, g, b)
    }
}

#[inline]
pub fn apply_full_mask_unit(raw: &mut [f32; FULL_VEC_LEN]) {
    let (mask, count) = &*FULL_MASK;
    let mut sum = 0.0f32;
    for i in 0..FULL_VEC_LEN {
        if mask[i] {
            sum += raw[i];
        } else {
            raw[i] = 0.0;
        }
    }
    let mean = sum / *count;
    let mut norm_sq = 0.0f32;
    for i in 0..FULL_VEC_LEN {
        if mask[i] {
            let v = raw[i] - mean;
            raw[i] = v;
            norm_sq += v * v;
        }
    }
    let norm = norm_sq.sqrt();
    if norm > 1e-9 {
        let inv = 1.0 / norm;
        for v in raw.iter_mut() {
            *v *= inv;
        }
    }
}

#[inline]
pub fn apply_coarse_mask_unit(raw: &mut [f32; COARSE_VEC_LEN]) {
    let (mask, count) = &*COARSE_MASK;
    let mut sum = 0.0f32;
    for i in 0..COARSE_VEC_LEN {
        if mask[i] {
            sum += raw[i];
        } else {
            raw[i] = 0.0;
        }
    }
    let mean = sum / *count;
    let mut norm_sq = 0.0f32;
    for i in 0..COARSE_VEC_LEN {
        if mask[i] {
            let v = raw[i] - mean;
            raw[i] = v;
            norm_sq += v * v;
        }
    }
    let norm = norm_sq.sqrt();
    if norm > 1e-9 {
        let inv = 1.0 / norm;
        for v in raw.iter_mut() {
            *v *= inv;
        }
    }
}

/// 32x32 RGB bicubic corner-masked unit vector.
pub fn rgb_to_full_vec(img: &RgbImage) -> [f32; FULL_VEC_LEN] {
    let small = resize(
        img,
        TEMPLATE_SIZE as u32,
        TEMPLATE_SIZE as u32,
        FilterType::CatmullRom,
    );
    let mut vec = [0.0f32; FULL_VEC_LEN];
    for (i, &b) in small.as_raw().iter().enumerate() {
        vec[i] = b as f32;
    }
    apply_full_mask_unit(&mut vec);
    vec
}

/// 16x16 grayscale bicubic corner-masked unit vector.
pub fn rgb_to_coarse_vec(img: &RgbImage) -> [f32; COARSE_VEC_LEN] {
    let small = resize(
        img,
        COARSE_SIZE as u32,
        COARSE_SIZE as u32,
        FilterType::CatmullRom,
    );
    let mut vec = [0.0f32; COARSE_VEC_LEN];
    let raw = small.as_raw();
    for i in 0..COARSE_VEC_LEN {
        let base = i * 3;
        vec[i] = 0.299 * raw[base] as f32
            + 0.587 * raw[base + 1] as f32
            + 0.114 * raw[base + 2] as f32;
    }
    apply_coarse_mask_unit(&mut vec);
    vec
}

/// Compute BOTH 32x32 full RGB vector and 16x16 coarse gray vector from a single
/// 32x32 bicubic resize (2x2 block mean for coarse).
pub fn rgb_to_full_and_coarse(img: &RgbImage) -> ([f32; FULL_VEC_LEN], [f32; COARSE_VEC_LEN]) {
    let small = resize(
        img,
        TEMPLATE_SIZE as u32,
        TEMPLATE_SIZE as u32,
        FilterType::CatmullRom,
    );
    let raw = small.as_raw();
    let mut full = [0.0f32; FULL_VEC_LEN];
    for (i, &b) in raw.iter().enumerate() {
        full[i] = b as f32;
    }
    let mut coarse = [0.0f32; COARSE_VEC_LEN];
    for cy in 0..COARSE_SIZE {
        for cx in 0..COARSE_SIZE {
            let mut acc = 0.0f32;
            for dy in 0..2 {
                let y = cy * 2 + dy;
                for dx in 0..2 {
                    let x = cx * 2 + dx;
                    let base = (y * TEMPLATE_SIZE + x) * 3;
                    acc += 0.299 * raw[base] as f32
                        + 0.587 * raw[base + 1] as f32
                        + 0.114 * raw[base + 2] as f32;
                }
            }
            coarse[cy * COARSE_SIZE + cx] = acc * 0.25;
        }
    }
    apply_full_mask_unit(&mut full);
    apply_coarse_mask_unit(&mut coarse);
    (full, coarse)
}

/// Gamma `sqrt(RGB)` + dark-red bg normalized unit vector at arbitrary square size (`24` or `48`).
fn rgb_to_unique_vec_sized(img: &RgbImage, size: usize) -> Vec<f32> {
    let small = resize(img, size as u32, size as u32, FilterType::Triangle);
    let raw = small.as_raw();
    let n = size * size * 3;
    let mut vec = vec![0.0f32; n];
    let mut sum = 0.0f32;
    for i in (0..n).step_by(3) {
        let (r, g, b) = normalize_red_bg_pixel(raw[i] as f32, raw[i + 1] as f32, raw[i + 2] as f32);
        let sr = r.max(0.0).sqrt();
        let sg = g.max(0.0).sqrt();
        let sb = b.max(0.0).sqrt();
        vec[i] = sr;
        vec[i + 1] = sg;
        vec[i + 2] = sb;
        sum += sr + sg + sb;
    }
    let mean = sum / n as f32;
    let mut norm_sq = 0.0f32;
    for v in &mut vec {
        *v -= mean;
        norm_sq += *v * *v;
    }
    let norm = norm_sq.sqrt();
    if norm > 1e-9 {
        let inv = 1.0 / norm;
        for v in &mut vec {
            *v *= inv;
        }
    }
    vec
}

pub fn rgb_to_unique_vec48(img: &RgbImage) -> Vec<f32> {
    rgb_to_unique_vec_sized(img, UNIQUE_FULL_SIZE)
}

pub fn rgb_to_unique_vec24(img: &RgbImage) -> Vec<f32> {
    rgb_to_unique_vec_sized(img, UNIQUE_COARSE_SIZE)
}

/// Derive 24x24 unique vector directly by 2x2 block-averaging a 48x48 unique vector
/// (matches Exalt Eye's `_unique24_matrix_t`).
fn unique48_to_24(v48: &[f32]) -> Vec<f32> {
    let mut v24 = vec![0.0f32; UNIQUE_COARSE_LEN];
    let mut sum = 0.0f32;
    for cy in 0..UNIQUE_COARSE_SIZE {
        for cx in 0..UNIQUE_COARSE_SIZE {
            let dst = (cy * UNIQUE_COARSE_SIZE + cx) * 3;
            for c in 0..3 {
                let mut acc = 0.0f32;
                for dy in 0..2 {
                    let y = cy * 2 + dy;
                    for dx in 0..2 {
                        let x = cx * 2 + dx;
                        acc += v48[(y * UNIQUE_FULL_SIZE + x) * 3 + c];
                    }
                }
                let val = acc * 0.25;
                v24[dst + c] = val;
                sum += val;
            }
        }
    }
    let mean = sum / UNIQUE_COARSE_LEN as f32;
    let mut norm_sq = 0.0f32;
    for v in &mut v24 {
        *v -= mean;
        norm_sq += *v * *v;
    }
    let norm = norm_sq.sqrt();
    if norm > 1e-9 {
        let inv = 1.0 / norm;
        for v in &mut v24 {
            *v *= inv;
        }
    }
    v24
}

/// Weighted 32x32 RGB vector for Uncut Gem matching (bottom 35% numeral band masked,
/// top-left count corner masked, left half weighted 2x).
pub fn rgb_to_gem_vec(img: &RgbImage) -> [f32; FULL_VEC_LEN] {
    let small = resize(
        img,
        TEMPLATE_SIZE as u32,
        TEMPLATE_SIZE as u32,
        FilterType::Triangle,
    );
    let raw = small.as_raw();
    let (ww, ww_sum) = &*GEM_WEIGHTS;
    let mut vec = [0.0f32; FULL_VEC_LEN];
    let mut sum = 0.0f32;
    for i in 0..FULL_VEC_LEN {
        let w = ww[i];
        if w > 0.0 {
            let v = raw[i] as f32 * w;
            vec[i] = v;
            sum += v;
        }
    }
    let mean = sum / *ww_sum;
    let mut norm_sq = 0.0f32;
    for i in 0..FULL_VEC_LEN {
        let w = ww[i];
        if w > 0.0 {
            let v = vec[i] - mean * w;
            vec[i] = v;
            norm_sq += v * v;
        }
    }
    let norm = norm_sq.sqrt();
    if norm > 1e-9 {
        let inv = 1.0 / norm;
        for v in &mut vec {
            *v *= inv;
        }
    }
    vec
}

fn icon_cache_filename(url: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(url.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(20);
    for b in &digest[..10] {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{:02x}", b);
    }
    format!("{}.webp", hex)
}

fn compute_manifest_hash(league: &str, entries: &[LensIconCatalogEntry]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"omen-lens-templates-v1|");
    hasher.update(league.as_bytes());
    for e in entries {
        hasher.update(b"|");
        hasher.update(e.key.as_bytes());
        hasher.update(b":");
        hasher.update(e.name.as_bytes());
        hasher.update(b":");
        hasher.update(e.category.as_bytes());
        hasher.update(b":");
        hasher.update(if e.is_unique { b"U" } else { b"S" });
        hasher.update(b":");
        hasher.update(e.icon_url.as_bytes());
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(32);
    for b in &digest[..16] {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{:02x}", b);
    }
    hex
}

fn write_str(buf: &mut Vec<u8>, s: &str) {
    let b = s.as_bytes();
    buf.extend_from_slice(&(b.len() as u32).to_le_bytes());
    buf.extend_from_slice(b);
}

fn read_str(data: &[u8], pos: &mut usize) -> Option<String> {
    if *pos + 4 > data.len() {
        return None;
    }
    let len = u32::from_le_bytes(data[*pos..*pos + 4].try_into().ok()?) as usize;
    *pos += 4;
    if *pos + len > data.len() {
        return None;
    }
    let s = std::str::from_utf8(&data[*pos..*pos + len]).ok()?.to_string();
    *pos += len;
    Some(s)
}

fn read_u32(data: &[u8], pos: &mut usize) -> Option<u32> {
    if *pos + 4 > data.len() {
        return None;
    }
    let v = u32::from_le_bytes(data[*pos..*pos + 4].try_into().ok()?);
    *pos += 4;
    Some(v)
}

fn write_f32_slice(buf: &mut Vec<u8>, slice: &[f32]) {
    buf.reserve(slice.len() * 4);
    for &v in slice {
        buf.extend_from_slice(&v.to_le_bytes());
    }
}

fn read_f32_vec(data: &[u8], pos: &mut usize, count: usize) -> Option<Vec<f32>> {
    let byte_len = count.checked_mul(4)?;
    if *pos + byte_len > data.len() {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    let mut p = *pos;
    for _ in 0..count {
        let v = f32::from_le_bytes(data[p..p + 4].try_into().ok()?);
        out.push(v);
        p += 4;
    }
    *pos = p;
    Some(out)
}

pub fn save_index_binary(path: &std::path::Path, idx: &LensTemplateIndex) -> Result<(), String> {
    let mut buf = Vec::with_capacity(4 * 1024 * 1024);
    buf.extend_from_slice(CACHE_MAGIC);
    buf.extend_from_slice(&CACHE_VERSION.to_le_bytes());
    write_str(&mut buf, &idx.league);
    write_str(&mut buf, &idx.manifest_hash);

    buf.extend_from_slice(&(idx.stackables.len() as u32).to_le_bytes());
    for st in &idx.stackables {
        write_str(&mut buf, &st.name);
        write_str(&mut buf, &st.category);
        write_str(&mut buf, &st.icon_url);
        write_f32_slice(&mut buf, &st.coarse_vec);
        write_f32_slice(&mut buf, &st.full_vec);
    }

    let total_uniques: usize = idx.uniques_by_fp.values().map(|v| v.len()).sum();
    buf.extend_from_slice(&(total_uniques as u32).to_le_bytes());
    let mut fps: Vec<(u8, u8)> = idx.uniques_by_fp.keys().copied().collect();
    fps.sort();
    for fp in fps {
        if let Some(list) = idx.uniques_by_fp.get(&fp) {
            for u in list {
                write_str(&mut buf, &u.name);
                write_str(&mut buf, &u.base_type);
                write_str(&mut buf, &u.category);
                write_str(&mut buf, &u.icon_url);
                buf.push(u.footprint.0);
                buf.push(u.footprint.1);
                write_f32_slice(&mut buf, &u.coarse24);
                write_f32_slice(&mut buf, &u.full48);
            }
        }
    }

    buf.extend_from_slice(&(idx.uncut_gems.len() as u32).to_le_bytes());
    for (gtype, vec) in &idx.uncut_gems {
        write_str(&mut buf, gtype);
        write_f32_slice(&mut buf, vec);
    }

    write_file_atomic(path, &buf).map_err(|e| format!("Failed to save template cache: {e}"))
}

pub fn load_index_binary(
    path: &std::path::Path,
    expected_league: Option<&str>,
    expected_hash: Option<&str>,
) -> Option<LensTemplateIndex> {
    let data = std::fs::read(path).ok()?;
    if data.len() < 12 || &data[0..8] != CACHE_MAGIC {
        return None;
    }
    let mut pos = 8usize;
    let ver = read_u32(&data, &mut pos)?;
    if ver != CACHE_VERSION {
        return None;
    }
    let league = read_str(&data, &mut pos)?;
    let manifest_hash = read_str(&data, &mut pos)?;
    if let Some(el) = expected_league {
        if !league.eq_ignore_ascii_case(el) {
            return None;
        }
    }
    if let Some(eh) = expected_hash {
        if manifest_hash != eh {
            return None;
        }
    }

    let n_stack = read_u32(&data, &mut pos)? as usize;
    if n_stack > 20_000 {
        return None;
    }
    let mut stackables = Vec::with_capacity(n_stack);
    for _ in 0..n_stack {
        let name = read_str(&data, &mut pos)?;
        let category = read_str(&data, &mut pos)?;
        let icon_url = read_str(&data, &mut pos)?;
        let coarse_v = read_f32_vec(&data, &mut pos, COARSE_VEC_LEN)?;
        let full_v = read_f32_vec(&data, &mut pos, FULL_VEC_LEN)?;
        let mut coarse_vec = [0.0f32; COARSE_VEC_LEN];
        coarse_vec.copy_from_slice(&coarse_v);
        let mut full_vec = [0.0f32; FULL_VEC_LEN];
        full_vec.copy_from_slice(&full_v);
        stackables.push(StackableTemplate {
            name,
            category,
            icon_url,
            coarse_vec,
            full_vec,
        });
    }

    let n_uniques = read_u32(&data, &mut pos)? as usize;
    if n_uniques > 30_000 {
        return None;
    }
    let mut uniques_by_fp: HashMap<(u8, u8), Vec<UniqueTemplate>> = HashMap::new();
    for _ in 0..n_uniques {
        let name = read_str(&data, &mut pos)?;
        let base_type = read_str(&data, &mut pos)?;
        let category = read_str(&data, &mut pos)?;
        let icon_url = read_str(&data, &mut pos)?;
        if pos + 2 > data.len() {
            return None;
        }
        let fp = (data[pos], data[pos + 1]);
        pos += 2;
        let coarse24 = read_f32_vec(&data, &mut pos, UNIQUE_COARSE_LEN)?;
        let full48 = read_f32_vec(&data, &mut pos, UNIQUE_FULL_LEN)?;
        uniques_by_fp.entry(fp).or_default().push(UniqueTemplate {
            name,
            base_type,
            category,
            icon_url,
            footprint: fp,
            coarse24,
            full48,
        });
    }

    let n_gems = read_u32(&data, &mut pos)? as usize;
    if n_gems > 16 {
        return None;
    }
    let mut uncut_gems = Vec::with_capacity(n_gems);
    for _ in 0..n_gems {
        let gtype = read_str(&data, &mut pos)?;
        let gv = read_f32_vec(&data, &mut pos, FULL_VEC_LEN)?;
        let mut arr = [0.0f32; FULL_VEC_LEN];
        arr.copy_from_slice(&gv);
        uncut_gems.push((gtype, arr));
    }

    Some(LensTemplateIndex {
        league,
        manifest_hash,
        stackables,
        uniques_by_fp,
        uncut_gems,
    })
}

fn uncut_gem_kind(name: &str) -> Option<&'static str> {
    let lo = name.trim().to_ascii_lowercase();
    if lo.starts_with("uncut skill gem") {
        Some("Skill")
    } else if lo.starts_with("uncut spirit gem") {
        Some("Spirit")
    } else if lo.starts_with("uncut support gem") {
        Some("Support")
    } else {
        None
    }
}

enum BuiltItem {
    Stackable(StackableTemplate),
    UniquePair((u8, u8), UniqueTemplate, UniqueTemplate),
    UncutGem(String, [f32; FULL_VEC_LEN]),
}

fn build_index_from_files(
    league: String,
    manifest_hash: String,
    jobs: Vec<(LensIconCatalogEntry, PathBuf)>,
) -> LensTemplateIndex {
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 8);
    let chunk_size = (jobs.len() + threads - 1) / threads;
    let mut results: Vec<Vec<BuiltItem>> = Vec::with_capacity(threads);

    std::thread::scope(|s| {
        let mut handles = Vec::new();
        for chunk in jobs.chunks(chunk_size.max(1)) {
            handles.push(s.spawn(move || {
                let mut local = Vec::with_capacity(chunk.len());
                for (entry, path) in chunk {
                    let Ok(bytes) = std::fs::read(path) else {
                        continue;
                    };
                    if bytes.is_empty() {
                        continue;
                    }
                    let Ok(dyn_img) = image::load_from_memory(&bytes) else {
                        continue;
                    };
                    let rgba = dyn_img.to_rgba8();
                    if rgba.width() < 4 || rgba.height() < 4 {
                        continue;
                    }

                    if let Some(gem_kind) = uncut_gem_kind(&entry.name) {
                        let comp = composite_rgba(&rgba, NAVY_BG);
                        let gvec = rgb_to_gem_vec(&comp);
                        local.push(BuiltItem::UncutGem(gem_kind.to_string(), gvec));
                        continue;
                    }

                    if entry.is_unique {
                        let fp = decode_poecdn_footprint(&entry.icon_url);
                        let comp = composite_rgba(&rgba, NAVY_BG);
                        let full48 = rgb_to_unique_vec48(&comp);
                        let coarse24 = unique48_to_24(&full48);

                        let desat = desaturate_50(&comp);
                        let d_full48 = rgb_to_unique_vec48(&desat);
                        let d_coarse24 = unique48_to_24(&d_full48);

                        let normal = UniqueTemplate {
                            name: entry.name.clone(),
                            base_type: entry.base_type.clone(),
                            category: entry.category.clone(),
                            icon_url: entry.icon_url.clone(),
                            footprint: fp,
                            coarse24,
                            full48,
                        };
                        let dimmed = UniqueTemplate {
                            name: entry.name.clone(),
                            base_type: entry.base_type.clone(),
                            category: entry.category.clone(),
                            icon_url: entry.icon_url.clone(),
                            footprint: fp,
                            coarse24: d_coarse24,
                            full48: d_full48,
                        };
                        local.push(BuiltItem::UniquePair(fp, normal, dimmed));

                        // Also index 1x1 UniqueTablets as stackables so stash scans pick them up directly
                        if fp == (1, 1) && entry.category.eq_ignore_ascii_case("UniqueTablets") {
                            let bg_comp = composite_rgba(&rgba, STACKABLE_BG);
                            let full_vec = rgb_to_full_vec(&bg_comp);
                            let coarse_vec = rgb_to_coarse_vec(&bg_comp);
                            local.push(BuiltItem::Stackable(StackableTemplate {
                                name: entry.name.clone(),
                                category: entry.category.clone(),
                                icon_url: entry.icon_url.clone(),
                                coarse_vec,
                                full_vec,
                            }));
                        }
                    } else {
                        let fp = decode_poecdn_footprint(&entry.icon_url);
                        if fp != (1, 1) {
                            continue;
                        }
                        let comp = composite_rgba(&rgba, STACKABLE_BG);
                        let full_vec = rgb_to_full_vec(&comp);
                        let coarse_vec = rgb_to_coarse_vec(&comp);
                        local.push(BuiltItem::Stackable(StackableTemplate {
                            name: entry.name.clone(),
                            category: entry.category.clone(),
                            icon_url: entry.icon_url.clone(),
                            coarse_vec,
                            full_vec,
                        }));
                    }
                }
                local
            }));
        }
        for h in handles {
            if let Ok(v) = h.join() {
                results.push(v);
            }
        }
    });

    let mut stackables = Vec::new();
    let mut uniques_by_fp: HashMap<(u8, u8), Vec<UniqueTemplate>> = HashMap::new();
    let mut uncut_gems: Vec<(String, [f32; FULL_VEC_LEN])> = Vec::new();
    let mut seen_gem_kinds: HashSet<String> = HashSet::new();

    for batch in results {
        for item in batch {
            match item {
                BuiltItem::Stackable(st) => stackables.push(st),
                BuiltItem::UniquePair(fp, a, b) => {
                    let list = uniques_by_fp.entry(fp).or_default();
                    list.push(a);
                    list.push(b);
                }
                BuiltItem::UncutGem(kind, vec) => {
                    if seen_gem_kinds.insert(kind.clone()) {
                        uncut_gems.push((kind, vec));
                    }
                }
            }
        }
    }

    stackables.sort_by(|a, b| a.name.cmp(&b.name));
    for list in uniques_by_fp.values_mut() {
        // Preserve adjacent normal/desat pairs grouped by name
        list.sort_by(|a, b| a.name.cmp(&b.name));
    }
    uncut_gems.sort_by(|a, b| a.0.cmp(&b.0));

    LensTemplateIndex {
        league,
        manifest_hash,
        stackables,
        uniques_by_fp,
        uncut_gems,
    }
}

/// Try to warm-load `templates_v1.bin` from disk without network I/O (takes `<20ms`).
pub fn try_load_cached_index(rt: &AppRuntime) -> Option<Arc<LensTemplateIndex>> {
    if let Some(existing) = rt.lens_state.current_index() {
        if existing.total_count() > 0 {
            return Some(existing);
        }
    }
    let cache_dir = lens_cache_dir(&rt.paths);
    let bin_path = cache_dir.join("templates_v1.bin");
    if !bin_path.is_file() {
        return None;
    }
    let active_league = rt.active_league();
    let loaded = load_index_binary(&bin_path, Some(&active_league), None)?;
    if loaded.total_count() == 0 {
        return None;
    }
    let arc = Arc::new(loaded);
    if let Ok(mut g) = rt.lens_state.index.write() {
        *g = Some(arc.clone());
    }
    Some(arc)
}

/// Ensure the template index is synchronized with `PriceCache.icon_catalog` and cached on disk.
pub async fn sync_templates(rt: &AppRuntime, force: bool) -> Result<Arc<LensTemplateIndex>, String> {
    let _guard = rt.lens_state.sync_lock.lock().await;

    let need_price_refresh = force
        || rt
            .price_cache
            .read()
            .map(|pc| !pc.loaded || pc.icon_catalog.is_empty())
            .unwrap_or(true);
    if need_price_refresh {
        crate::pricing::ensure_price_cache(rt, force).await;
    }

    let (league, mut entries): (String, Vec<LensIconCatalogEntry>) = {
        let pc = rt
            .price_cache
            .read()
            .map_err(|_| "Price cache lock poisoned".to_string())?;
        let lg = if !pc.league.trim().is_empty() {
            pc.league.clone()
        } else {
            rt.active_league()
        };
        let list = pc
            .icon_catalog
            .values()
            .filter(|e| !e.icon_url.trim().is_empty() && !e.name.trim().is_empty())
            .cloned()
            .collect();
        (lg, list)
    };

    if entries.is_empty() {
        // Fallback: use previously cached disk index for this league if offline
        if let Some(cached) = try_load_cached_index(rt) {
            return Ok(cached);
        }
        let msg = "Icon catalog is empty; check internet connection and retry sync.".to_string();
        if let Ok(mut e) = rt.lens_state.last_error.write() {
            *e = msg.clone();
        }
        return Err(msg);
    }

    // Deduplicate identical (name, icon_url) and collapse multiple uncut gem levels to 1 per kind
    entries.sort_by(|a, b| a.key.cmp(&b.key).then_with(|| a.name.cmp(&b.name)));
    let mut deduped: Vec<LensIconCatalogEntry> = Vec::with_capacity(entries.len());
    let mut seen_pair: HashSet<(String, String)> = HashSet::new();
    let mut seen_gem: HashSet<&'static str> = HashSet::new();
    for e in entries {
        if let Some(gk) = uncut_gem_kind(&e.name) {
            if !seen_gem.insert(gk) {
                continue;
            }
        }
        if seen_pair.insert((e.name.to_ascii_lowercase(), e.icon_url.clone())) {
            deduped.push(e);
        }
    }

    let manifest_hash = compute_manifest_hash(&league, &deduped);

    if !force {
        if let Some(existing) = rt.lens_state.current_index() {
            if existing.league.eq_ignore_ascii_case(&league)
                && existing.manifest_hash == manifest_hash
                && existing.total_count() > 0
            {
                return Ok(existing);
            }
        }
    }

    let cache_dir = lens_cache_dir(&rt.paths);
    let icons_dir = cache_dir.join("icons");
    let _ = std::fs::create_dir_all(&icons_dir);
    let bin_path = cache_dir.join("templates_v1.bin");

    if !force && bin_path.is_file() {
        let bin_clone = bin_path.clone();
        let lg_clone = league.clone();
        let hash_clone = manifest_hash.clone();
        let loaded_opt = tokio::task::spawn_blocking(move || {
            load_index_binary(&bin_clone, Some(&lg_clone), Some(&hash_clone))
        })
        .await
        .ok()
        .flatten();
        if let Some(loaded) = loaded_opt {
            if loaded.total_count() > 0 {
                let arc = Arc::new(loaded);
                if let Ok(mut g) = rt.lens_state.index.write() {
                    *g = Some(arc.clone());
                }
                if let Ok(mut e) = rt.lens_state.last_error.write() {
                    e.clear();
                }
                return Ok(arc);
            }
        }
    }

    let total = deduped.len();
    rt.lens_state.syncing.store(true, Ordering::SeqCst);
    rt.lens_state.sync_total.store(total, Ordering::SeqCst);
    rt.lens_state.sync_done.store(0, Ordering::SeqCst);
    if let Ok(mut e) = rt.lens_state.last_error.write() {
        e.clear();
    }

    let mut ready_jobs: Vec<(LensIconCatalogEntry, PathBuf)> = Vec::with_capacity(total);
    let mut to_download: Vec<(LensIconCatalogEntry, PathBuf)> = Vec::new();
    let mut seen_files: HashSet<PathBuf> = HashSet::new();

    for entry in deduped {
        let fname = icon_cache_filename(&entry.icon_url);
        let path = icons_dir.join(fname);
        let exists_nonempty = std::fs::metadata(&path)
            .map(|m| m.is_file() && m.len() > 0)
            .unwrap_or(false);
        if exists_nonempty {
            ready_jobs.push((entry, path));
            rt.lens_state.sync_done.fetch_add(1, Ordering::Relaxed);
        } else if seen_files.insert(path.clone()) {
            to_download.push((entry, path));
        } else {
            // Same icon URL already queued by another entry; include in build jobs after download
            ready_jobs.push((entry, path));
            rt.lens_state.sync_done.fetch_add(1, Ordering::Relaxed);
        }
    }

    if !to_download.is_empty() {
        let sem = Arc::new(Semaphore::new(16));
        let mut join_set = tokio::task::JoinSet::new();

        for (entry, path) in to_download {
            let sem_c = sem.clone();
            let client = rt.http_client.clone();
            let url = entry.icon_url.clone();
            let state_c = rt.lens_state.clone();
            join_set.spawn(async move {
                let _permit = sem_c.acquire().await.ok()?;
                let resp = client
                    .get(&url)
                    .header("User-Agent", USER_AGENT)
                    .timeout(Duration::from_secs(8))
                    .send()
                    .await;
                let ok_bytes = match resp {
                    Ok(r) if r.status().is_success() => r.bytes().await.ok(),
                    _ => None,
                };
                state_c.sync_done.fetch_add(1, Ordering::Relaxed);
                let bytes = ok_bytes?;
                if bytes.is_empty() {
                    return None;
                }
                if std::fs::write(&path, &bytes).is_ok() {
                    Some((entry, path))
                } else {
                    None
                }
            });
        }

        while let Some(res) = join_set.join_next().await {
            if let Ok(Some(job)) = res {
                ready_jobs.push(job);
            }
        }
    }

    let lg_build = league.clone();
    let hash_build = manifest_hash.clone();
    let bin_save = bin_path.clone();
    let built_res = tokio::task::spawn_blocking(move || {
        let index = build_index_from_files(lg_build, hash_build, ready_jobs);
        if index.total_count() > 0 {
            let _ = save_index_binary(&bin_save, &index);
        }
        index
    })
    .await;

    rt.lens_state.syncing.store(false, Ordering::SeqCst);

    match built_res {
        Ok(index) if index.total_count() > 0 => {
            let arc = Arc::new(index);
            if let Ok(mut g) = rt.lens_state.index.write() {
                *g = Some(arc.clone());
            }
            Ok(arc)
        }
        Ok(_) => {
            let msg = "No icon templates could be built from downloaded files.".to_string();
            if let Ok(mut e) = rt.lens_state.last_error.write() {
                *e = msg.clone();
            }
            Err(msg)
        }
        Err(e) => {
            let msg = format!("Template builder worker failed: {e}");
            if let Ok(mut err) = rt.lens_state.last_error.write() {
                *err = msg.clone();
            }
            Err(msg)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_poecdn_footprints_accurately() {
        // [25, 14, {"f": "Art/2DItems/Armours/BodyArmours/Unique", "w": 2, "h": 3}]
        let b64_2x3 = URL_SAFE_NO_PAD.encode(r#"[25,14,{"f":"Art/2DItems/Body","w":2,"h":3}]"#);
        let url_2x3 = format!("https://web.poecdn.com/gen/image/{}/abc123/Item.png", b64_2x3);
        assert_eq!(decode_poecdn_footprint(&url_2x3), (2, 3));

        // 1x2 Flask
        let b64_1x2 = URL_SAFE_NO_PAD.encode(r#"[25,14,{"f":"Art/Flask","w":1,"h":2}]"#);
        let url_1x2 = format!("https://web.poecdn.com/gen/image/{}/Flask.png", b64_1x2);
        assert_eq!(decode_poecdn_footprint(&url_1x2), (1, 2));

        // Exchange stackable URL has no base64 JSON segment -> (1, 1)
        assert_eq!(
            decode_poecdn_footprint("https://assets.poe.ninja/poe2/image/currency/divine.webp"),
            (1, 1)
        );
    }

    #[test]
    fn binary_cache_roundtrip_preserves_vectors_and_metadata() {
        let dir = std::env::temp_dir().join(format!(
            "omen_lens_bin_test_{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("templates_v1.bin");

        let mut img = RgbImage::from_pixel(64, 64, Rgb([24, 20, 16]));
        for y in 16..48 {
            for x in 16..48 {
                img.put_pixel(x, y, Rgb([210, 170, 60]));
            }
        }
        let full_vec = rgb_to_full_vec(&img);
        let coarse_vec = rgb_to_coarse_vec(&img);
        let u48 = rgb_to_unique_vec48(&img);
        let u24 = unique48_to_24(&u48);
        let gvec = rgb_to_gem_vec(&img);

        let mut uniques_by_fp = HashMap::new();
        uniques_by_fp.insert(
            (2, 2),
            vec![UniqueTemplate {
                name: "Grip of Winter".to_string(),
                base_type: "Furtive Wraps".to_string(),
                category: "UniqueArmours".to_string(),
                icon_url: "https://web.poecdn.com/test.png".to_string(),
                footprint: (2, 2),
                coarse24: u24.clone(),
                full48: u48.clone(),
            }],
        );

        let idx = LensTemplateIndex {
            league: "Conquerors of Wraeclast".to_string(),
            manifest_hash: "deadbeef1234".to_string(),
            stackables: vec![StackableTemplate {
                name: "Divine Orb".to_string(),
                category: "Currency".to_string(),
                icon_url: "https://assets.poe.ninja/divine.webp".to_string(),
                coarse_vec,
                full_vec,
            }],
            uniques_by_fp,
            uncut_gems: vec![("Skill".to_string(), gvec)],
        };

        save_index_binary(&path, &idx).unwrap();
        let loaded = load_index_binary(&path, Some("Conquerors of Wraeclast"), Some("deadbeef1234"))
            .expect("binary reload");
        assert_eq!(loaded.stackables.len(), 1);
        assert_eq!(loaded.stackables[0].name, "Divine Orb");
        assert_eq!(loaded.uniques_by_fp[&(2, 2)][0].name, "Grip of Winter");
        assert_eq!(loaded.uncut_gems[0].0, "Skill");
        assert!((loaded.stackables[0].full_vec[500] - full_vec[500]).abs() < 1e-6);

        // Wrong hash must reject cache
        assert!(load_index_binary(&path, Some("Conquerors of Wraeclast"), Some("wrong")).is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
