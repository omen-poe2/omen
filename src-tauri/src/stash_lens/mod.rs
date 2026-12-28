//! Native Rust Stash & Reward Lens vision engine for Omen v8.8.0.
//!
//! 100% GGG ToS-compliant: operates strictly on manual user-supplied screenshots
//! (pasted or uploaded via the Omen UI). Zero Win32 screen capture, zero Windows
//! OCR, zero Python, zero OpenCV, zero process memory reading.

pub mod detect;
pub mod digits;
pub mod matcher;
pub mod templates;

pub use templates::{sync_templates, try_load_cached_index, LensRuntimeState, LensTemplateIndex};

use crate::pricing::{
    build_trade2_url, format_human_price, format_total_human_price, lookup_currency_ex_sync,
};
use crate::stash_lens::detect::{
    detect_inventory_slots, detect_slots, detect_uniform_grid, estimate_cropped_scale,
    rect_overlap, ImageIntegrals, FULL_IMAGE_REGION, STASH_GEOMETRY, STASH_REGION,
};
use crate::stash_lens::matcher::{
    scan_reward_window, scan_slots_core, MatchedSlot, PanelMatchOutcome,
};
use crate::state::{AppRuntime, PriceCache, PriceItemRecord};
use image::RgbImage;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::time::Instant;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LensStatusResponse {
    pub ok: bool,
    pub ready: bool,
    pub syncing: bool,
    pub sync_done: usize,
    pub sync_total: usize,
    pub template_count: usize,
    pub stackable_count: usize,
    pub unique_count: usize,
    pub league: String,
    pub divine_price: f64,
    pub chaos_per_div: f64,
    pub last_error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LensScanRequest {
    pub image_base64: String,
    #[serde(default)]
    pub mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LensBestPick {
    pub id: String,
    pub panel: String,
    pub name: String,
    pub count: u32,
    pub total_ex: f64,
    pub total_div: f64,
    pub price_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LensSlotItem {
    pub id: String,
    pub panel: String,
    pub name: String,
    pub base_type: String,
    pub category: String,
    pub is_unique: bool,
    pub count: u32,
    pub unit_ex: f64,
    pub unit_chaos: f64,
    pub unit_div: f64,
    pub total_ex: f64,
    pub total_chaos: f64,
    pub total_div: f64,
    pub price_label: String,
    pub unit_price_label: String,
    pub tier: String,
    pub is_best_pick: bool,
    pub score: f32,
    pub rect_px: [u32; 4],
    pub rect_norm: [f64; 4],
    pub icon_url: String,
    pub trade_url: String,
    pub change_7d_pct: Option<f64>,
    pub volume: Option<u64>,
    pub build_relevant: bool,
    pub build_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LensAggregatedItem {
    pub name: String,
    pub category: String,
    pub is_unique: bool,
    pub count: u32,
    pub unit_ex: f64,
    pub total_ex: f64,
    pub total_div: f64,
    pub price_label: String,
    pub icon_url: String,
    pub trade_url: String,
    pub change_7d_pct: Option<f64>,
    pub build_relevant: bool,
    pub build_note: Option<String>,
    pub slot_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LensScanResponse {
    pub ok: bool,
    pub elapsed_ms: u64,
    pub image_width: u32,
    pub image_height: u32,
    pub mode: String,
    pub detected_scene: String,
    pub league: String,
    pub divine_price: f64,
    pub chaos_per_div: f64,
    pub template_count: usize,
    pub occupied_cells: usize,
    pub matched_cells: usize,
    pub unmatched_cells: usize,
    pub stash_total_ex: f64,
    pub stash_total_div: f64,
    pub stash_total_label: String,
    pub inventory_total_ex: f64,
    pub inventory_total_div: f64,
    pub inventory_total_label: String,
    pub reward_total_ex: f64,
    pub reward_total_div: f64,
    pub reward_total_label: String,
    pub grand_total_ex: f64,
    pub grand_total_div: f64,
    pub grand_total_label: String,
    pub best_pick: Option<LensBestPick>,
    pub items: Vec<LensSlotItem>,
    pub aggregated: Vec<LensAggregatedItem>,
    pub warnings: Vec<String>,
}

/// Snapshot of the player's live/target PoB2 build for zero-cost build-relevance tagging.
#[derive(Debug, Clone, Default)]
pub struct BuildRelevanceContext {
    pub target_uniques: HashSet<String>,
    pub equipped_uniques: HashSet<String>,
    pub anoint_emotions: HashSet<String>,
    pub target_runes: HashSet<String>,
}

fn emotion_stem(raw: &str) -> Option<&'static str> {
    let mut s = raw.trim().to_ascii_lowercase();
    for prefix in [
        "diluted liquid ",
        "concentrated liquid ",
        "potent liquid ",
        "distilled ",
        "liquid ",
    ] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.trim().to_string();
            break;
        }
    }
    match s.as_str() {
        "ire" => Some("ire"),
        "guilt" => Some("guilt"),
        "greed" => Some("greed"),
        "paranoia" => Some("paranoia"),
        "envy" => Some("envy"),
        "disgust" => Some("disgust"),
        "despair" => Some("despair"),
        "fear" => Some("fear"),
        "suffering" => Some("suffering"),
        "isolation" => Some("isolation"),
        "melancholy" => Some("melancholy"),
        "ferocity" => Some("ferocity"),
        "contempt" => Some("contempt"),
        _ => None,
    }
}

impl BuildRelevanceContext {
    pub fn from_runtime(rt: &AppRuntime) -> Self {
        let mut ctx = Self::default();

        // 1. Equipped uniques from cached PoB2 character sheet
        if let Some(sheet) = rt.pob_engine.cached_sheet() {
            for slot in sheet.equipped_slots.values() {
                if slot.rarity.eq_ignore_ascii_case("unique") && !slot.name.trim().is_empty() {
                    ctx.equipped_uniques
                        .insert(slot.name.trim().to_ascii_lowercase());
                }
            }
        }

        // 2. Live equipped gear & target PoB2 import
        if let Ok(live) = rt.live.read() {
            for gear in live.equipped_gear.values() {
                let rar = gear
                    .get("rarity")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if rar.eq_ignore_ascii_case("unique") {
                    if let Some(name) = gear
                        .get("name")
                        .or_else(|| gear.get("title"))
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        ctx.equipped_uniques.insert(name.to_ascii_lowercase());
                    }
                }
            }

            if let Some(ref target) = live.target_pob_import {
                if let Some(arr) = target.get("targetItems").and_then(|v| v.as_array()) {
                    for it in arr {
                        let rar = it.get("rarity").and_then(|v| v.as_str()).unwrap_or("");
                        if rar.eq_ignore_ascii_case("unique") {
                            if let Some(title) = it
                                .get("title")
                                .or_else(|| it.get("name"))
                                .and_then(|v| v.as_str())
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                            {
                                ctx.target_uniques.insert(title.to_ascii_lowercase());
                            }
                        }
                        if let Some(runes) = it.get("runes").and_then(|v| v.as_array()) {
                            for r in runes {
                                if let Some(rs) = r.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                                    ctx.target_runes.insert(rs.to_ascii_lowercase());
                                }
                            }
                        }
                    }
                }
                if let Some(jmap) = target.get("targetJewels").and_then(|v| v.as_object()) {
                    for it in jmap.values() {
                        let rar = it.get("rarity").and_then(|v| v.as_str()).unwrap_or("");
                        if rar.eq_ignore_ascii_case("unique") {
                            if let Some(title) = it
                                .get("title")
                                .or_else(|| it.get("name"))
                                .and_then(|v| v.as_str())
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                            {
                                ctx.target_uniques.insert(title.to_ascii_lowercase());
                            }
                        }
                    }
                }
            }
        }

        // 3. Active guide pack BiS / budget Amulet anoint emotions
        if let Ok(guide_opt) = rt.active_guide.read() {
            if let Some(ref guide) = *guide_opt {
                for anoint_opt in [&guide.tree.bis_anoint, &guide.tree.budget_anoint] {
                    if let Some(anoint) = anoint_opt {
                        for oil in &anoint.oils {
                            if let Some(stem) = emotion_stem(oil) {
                                ctx.anoint_emotions.insert(stem.to_string());
                            }
                        }
                    }
                }
            }
        }

        ctx
    }

    pub fn evaluate(&self, name: &str, is_unique: bool) -> (bool, Option<String>) {
        let lo = name.trim().to_ascii_lowercase();
        if lo.is_empty() {
            return (false, None);
        }
        if is_unique {
            if self.target_uniques.contains(&lo) {
                return (true, Some("In Target Build".to_string()));
            }
            if self.equipped_uniques.contains(&lo) {
                return (true, Some("Equipped Unique".to_string()));
            }
        }
        if let Some(stem) = emotion_stem(&lo) {
            if self.anoint_emotions.contains(stem) {
                return (true, Some("Anoint Emotion".to_string()));
            }
        }
        if self.target_runes.contains(&lo) {
            return (true, Some("Target Build Socketable".to_string()));
        }
        if is_high_value_craft_or_core(&lo) {
            return (true, Some("High-Value Craft / Core".to_string()));
        }
        (false, None)
    }
}

fn is_high_value_craft_or_core(name_lo: &str) -> bool {
    matches!(
        name_lo,
        "divine orb"
            | "mirror of kalandra"
            | "fracturing orb"
            | "hinekora's lock"
            | "perfect jeweller's orb"
            | "orb of annulment"
            | "omen of whittling"
            | "omen of corruption"
    ) || name_lo.starts_with("omen of sinistral ")
        || name_lo.starts_with("omen of dextral ")
}

/// Build the current status payload for `GET /api/lens/status` & `POST /api/lens/sync-templates`.
pub fn build_status_response(rt: &AppRuntime) -> LensStatusResponse {
    // Opportunistically warm from disk cache if not loaded yet (non-blocking fast path <20ms)
    let _ = try_load_cached_index(rt);

    let idx_opt = rt.lens_state.current_index();
    let (template_count, stackable_count, unique_count) = idx_opt
        .as_ref()
        .map(|i| (i.total_count(), i.stackable_count(), i.unique_count()))
        .unwrap_or((0, 0, 0));

    let syncing = rt.lens_state.syncing.load(Ordering::SeqCst);
    let sync_done = rt.lens_state.sync_done.load(Ordering::Relaxed);
    let sync_total = rt.lens_state.sync_total.load(Ordering::Relaxed);
    let last_error = rt
        .lens_state
        .last_error
        .read()
        .map(|s| s.clone())
        .unwrap_or_default();

    let (league, divine_price, chaos_per_div) = rt
        .price_cache
        .read()
        .map(|pc| {
            let lg = if !pc.league.trim().is_empty() {
                pc.league.clone()
            } else {
                rt.active_league()
            };
            let dp = if pc.divine_price > 0.5 {
                pc.divine_price
            } else {
                300.0
            };
            let cpd = if pc.chaos_divine_price > 0.5 {
                pc.chaos_divine_price
            } else {
                20.0
            };
            (lg, dp, cpd)
        })
        .unwrap_or_else(|_| (rt.active_league(), 300.0, 20.0));

    LensStatusResponse {
        ok: true,
        ready: template_count > 0,
        syncing,
        sync_done,
        sync_total,
        template_count,
        stackable_count,
        unique_count,
        league,
        divine_price,
        chaos_per_div,
        last_error,
    }
}

#[inline]
fn round2(v: f64) -> f64 {
    if v.is_finite() {
        (v * 100.0).round() / 100.0
    } else {
        0.0
    }
}

#[inline]
fn round4(v: f64) -> f64 {
    if v.is_finite() {
        (v * 10000.0).round() / 10000.0
    } else {
        0.0
    }
}

#[inline]
fn round_unit_ex(v: f64) -> f64 {
    if !v.is_finite() || v <= 0.0 {
        0.0
    } else if v < 1.0 {
        round4(v)
    } else {
        round2(v)
    }
}

fn lookup_price_record<'a>(cache: &'a PriceCache, name: &str) -> (f64, Option<&'a PriceItemRecord>) {
    let key = name.trim().to_ascii_lowercase();
    let rec = cache.by_name.get(&key).or_else(|| cache.by_text.get(&key));
    let ex = lookup_currency_ex_sync(cache, name)
        .or_else(|| rec.map(|r| r.current_price).filter(|v| v.is_finite() && *v > 0.0))
        .unwrap_or(0.0);
    (ex, rec)
}

fn classify_tier(total_ex: f64, div_rate: f64, chaos_per_div: f64) -> &'static str {
    if total_ex >= div_rate {
        "jackpot"
    } else {
        let ex_per_chaos = div_rate / chaos_per_div.max(1.0);
        if total_ex >= ex_per_chaos * 5.0 {
            "high"
        } else if total_ex >= ex_per_chaos {
            "mid"
        } else {
            "low"
        }
    }
}

fn normalize_mode(raw: Option<&str>) -> &'static str {
    match raw.unwrap_or("auto").trim().to_ascii_lowercase().as_str() {
        "stash" => "stash",
        "inventory" | "inv" => "inventory",
        "reward" | "favours" | "ritual" => "reward",
        "all" => "all",
        _ => "auto",
    }
}

fn scan_stash_panel(
    img: &RgbImage,
    integrals: &ImageIntegrals,
    index: &LensTemplateIndex,
    is_cropped: bool,
) -> (PanelMatchOutcome, &'static str) {
    let grid_region = if is_cropped {
        FULL_IMAGE_REGION
    } else {
        (0.0, 0.08, 0.54, 0.92)
    };
    let slot_region = if is_cropped {
        FULL_IMAGE_REGION
    } else {
        STASH_REGION
    };
    let scale_override = if is_cropped {
        Some(estimate_cropped_scale(img.width(), img.height()))
    } else {
        None
    };

    // 1. Check for Regular 12x12 or Quad 24x24 uniform stash grid first
    let uniform_opt = detect_uniform_grid(img, grid_region, 6, 6);
    let mut uniform_res: Option<(PanelMatchOutcome, &'static str)> = None;
    if let Some(grid) = uniform_opt {
        if grid.kind == "quad_24x24" || grid.kind == "regular_12x12" || grid.cols >= 10 {
            let cells = grid.cells();
            let res = scan_slots_core(
                img,
                integrals,
                &cells,
                index,
                false,
                is_cropped,
                true,
                &[],
                &[],
                None,
            );
            let label = if grid.kind == "quad_24x24" {
                "quad_stash"
            } else {
                "regular_stash"
            };
            uniform_res = Some((res, label));
        }
    }

    // If a Quad 24x24 or Regular 12x12 grid matched items cleanly, return it directly
    if let Some((ref res, label)) = uniform_res {
        if label == "quad_stash" && (res.slots.len() >= 1 || res.occupied_cells >= 3) {
            return uniform_res.unwrap();
        }
        if res.slots.len() >= 3 {
            return uniform_res.unwrap();
        }
    }

    // 2. Special Stash Tab detection (Currency, Essence, Skill Gem, Ritual, Augment, Breach, Delirium, Unique)
    let special_slots = detect_slots(integrals, slot_region, STASH_GEOMETRY, scale_override, false);
    let special_res = scan_slots_core(
        img,
        integrals,
        &special_slots,
        index,
        false,
        is_cropped,
        true,
        &[],
        &[],
        None,
    );

    if let Some((ures, ulabel)) = uniform_res {
        if ures.slots.len() > special_res.slots.len() {
            return (ures, ulabel);
        }
    }

    (special_res, "stash")
}

/// Full end-to-end pure-Rust Stash / Inventory / Reward Lens scan on an in-memory `RgbImage`.
pub fn scan_image(
    img: &RgbImage,
    mode_opt: Option<&str>,
    index: &LensTemplateIndex,
    price_cache: &PriceCache,
    active_league: &str,
    build_ctx: &BuildRelevanceContext,
) -> LensScanResponse {
    let t0 = Instant::now();
    let width = img.width();
    let height = img.height();
    let mode = normalize_mode(mode_opt);
    let is_cropped = (width as f32 / height.max(1) as f32) < 1.35;

    let league = if !price_cache.league.trim().is_empty() {
        price_cache.league.clone()
    } else if !index.league.trim().is_empty() {
        index.league.clone()
    } else {
        active_league.to_string()
    };
    let div_rate = if price_cache.divine_price.is_finite() && price_cache.divine_price > 0.5 {
        price_cache.divine_price
    } else {
        300.0
    };
    let chaos_per_div =
        if price_cache.chaos_divine_price.is_finite() && price_cache.chaos_divine_price > 0.5 {
            price_cache.chaos_divine_price
        } else {
            20.0
        };
    let ex_per_chaos = div_rate / chaos_per_div;

    let mut warnings: Vec<String> = Vec::new();
    if index.total_count() == 0 {
        warnings.push("Template index is empty; run Sync Templates before scanning.".to_string());
    }
    if width < 120 || height < 120 {
        warnings.push("Screenshot resolution is very small; recognition accuracy may be reduced.".to_string());
    }

    let integrals = ImageIntegrals::build(img);
    let price_fn = |name: &str| -> f64 { lookup_price_record(price_cache, name).0 };

    let mut panel_results: Vec<(&'static str, PanelMatchOutcome)> = Vec::new();
    let mut scene_tags: Vec<&'static str> = Vec::new();

    match mode {
        "inventory" => {
            let (inv_slots, _anchored) = detect_inventory_slots(img, &integrals, is_cropped);
            let inv_res = scan_slots_core(
                img,
                &integrals,
                &inv_slots,
                index,
                false,
                is_cropped,
                true,
                &[],
                &[],
                None,
            );
            if !inv_res.slots.is_empty() || inv_res.occupied_cells > 0 {
                scene_tags.push("inventory");
            }
            panel_results.push(("inventory", inv_res));
        }
        "stash" => {
            let (st_res, label) = scan_stash_panel(img, &integrals, index, is_cropped);
            if !st_res.slots.is_empty() || st_res.occupied_cells > 0 {
                scene_tags.push(label);
            }
            panel_results.push(("stash", st_res));
        }
        "reward" => {
            let rw_res = scan_reward_window(img, &integrals, index, is_cropped, price_fn);
            if !rw_res.slots.is_empty() || rw_res.occupied_cells > 0 {
                scene_tags.push("reward");
            }
            panel_results.push(("reward", rw_res));
        }
        _ => {
            // "auto" or "all"
            if is_cropped {
                // Check cropped Inventory panel first (bottom-half 12x5 grid)
                let cropped_inv_grid = detect_uniform_grid(img, (0.0, 0.45, 1.0, 0.96), 10, 4)
                    .filter(|g| g.cols >= 10 && g.cols <= 14 && g.rows >= 4 && g.rows <= 6);
                if let Some(grid) = cropped_inv_grid {
                    let cells = grid.cells();
                    let inv_res = scan_slots_core(
                        img,
                        &integrals,
                        &cells,
                        index,
                        false,
                        true,
                        true,
                        &[],
                        &[],
                        None,
                    );
                    if !inv_res.slots.is_empty() || inv_res.occupied_cells >= 2 {
                        scene_tags.push("inventory");
                        panel_results.push(("inventory", inv_res));
                    }
                }

                if panel_results.is_empty() {
                    let (st_res, st_label) = scan_stash_panel(img, &integrals, index, true);
                    let need_reward_probe = st_res.slots.len() < 5 && st_label == "stash";
                    if need_reward_probe {
                        let rw_res = scan_reward_window(img, &integrals, index, true, price_fn);
                        if rw_res.slots.len() > st_res.slots.len() {
                            if !rw_res.slots.is_empty() || rw_res.occupied_cells > 0 {
                                scene_tags.push("reward");
                            }
                            panel_results.push(("reward", rw_res));
                        } else {
                            if !st_res.slots.is_empty() || st_res.occupied_cells > 0 {
                                scene_tags.push(st_label);
                            }
                            panel_results.push(("stash", st_res));
                        }
                    } else {
                        if !st_res.slots.is_empty() || st_res.occupied_cells > 0 {
                            scene_tags.push(st_label);
                        }
                        panel_results.push(("stash", st_res));
                    }
                }
            } else {
                // Full-screen (16:9 / 21:9): scan Inventory (right) + Stash/Reward (left/center) in parallel
                let (inv_out, left_out) = std::thread::scope(|s| {
                    let inv_handle = s.spawn(|| {
                        let (inv_slots, anchored) = detect_inventory_slots(img, &integrals, false);
                        if inv_slots.is_empty() {
                            return None;
                        }
                        let res = scan_slots_core(
                            img,
                            &integrals,
                            &inv_slots,
                            index,
                            false,
                            false,
                            true,
                            &[],
                            &[],
                            None,
                        );
                        if anchored && res.occupied_cells >= 1 {
                            Some(res)
                        } else if res.slots.len() >= 2 {
                            Some(res)
                        } else {
                            None
                        }
                    });

                    let left_handle = s.spawn(|| {
                        let (st_res, st_label) = scan_stash_panel(img, &integrals, index, false);
                        let strong_stash = (st_label == "quad_stash" && st_res.slots.len() >= 1)
                            || (st_label == "regular_stash" && st_res.slots.len() >= 3)
                            || st_res.slots.len() >= 4;

                        if strong_stash && mode != "all" {
                            return vec![("stash", st_label, st_res)];
                        }

                        let rw_res = scan_reward_window(img, &integrals, index, false, price_fn);
                        if mode == "all" {
                            let mut out = Vec::new();
                            if !st_res.slots.is_empty() {
                                out.push(("stash", st_label, st_res));
                            }
                            if !rw_res.slots.is_empty() {
                                out.push(("reward", "reward", rw_res));
                            }
                            out
                        } else if rw_res.slots.len() > st_res.slots.len()
                            || (rw_res.slots.len() == st_res.slots.len() && !rw_res.slots.is_empty())
                        {
                            vec![("reward", "reward", rw_res)]
                        } else if !st_res.slots.is_empty() || st_res.occupied_cells > 0 {
                            vec![("stash", st_label, st_res)]
                        } else {
                            Vec::new()
                        }
                    });

                    (inv_handle.join().ok().flatten(), left_handle.join().unwrap_or_default())
                });

                for (panel_name, scene_label, outcome) in left_out {
                    if !outcome.slots.is_empty() || outcome.occupied_cells > 0 {
                        scene_tags.push(scene_label);
                    }
                    panel_results.push((panel_name, outcome));
                }
                if let Some(inv_res) = inv_out {
                    if !inv_res.slots.is_empty() || inv_res.occupied_cells > 0 {
                        scene_tags.push("inventory");
                    }
                    panel_results.push(("inventory", inv_res));
                }
            }
        }
    }

    // Deduplicate cross-panel overlapping rects (e.g. "all" mode) keeping highest score
    let mut flat_slots: Vec<(&'static str, MatchedSlot)> = Vec::new();
    let mut occupied_cells = 0usize;
    let mut unmatched_cells = 0usize;
    for (panel, outcome) in panel_results {
        occupied_cells += outcome.occupied_cells;
        unmatched_cells += outcome.unmatched_cells;
        for slot in outcome.slots {
            if let Some(pos) = flat_slots
                .iter()
                .position(|(_, existing)| rect_overlap(existing.rect, slot.rect) > 0.45)
            {
                if slot.score > flat_slots[pos].1.score {
                    flat_slots[pos] = (panel, slot);
                }
            } else {
                flat_slots.push((panel, slot));
            }
        }
    }

    // Build priced `LensSlotItem` records
    let w_f = width.max(1) as f64;
    let h_f = height.max(1) as f64;
    let mut items: Vec<LensSlotItem> = Vec::with_capacity(flat_slots.len());
    let mut stash_total_ex = 0.0f64;
    let mut inventory_total_ex = 0.0f64;
    let mut reward_total_ex = 0.0f64;

    for (idx, (panel, slot)) in flat_slots.into_iter().enumerate() {
        let (raw_unit_ex, rec_opt) = lookup_price_record(price_cache, &slot.name);
        let count = slot.count.max(1);
        let raw_total_ex = raw_unit_ex * count as f64;

        let unit_ex = round_unit_ex(raw_unit_ex);
        let unit_div = round4(raw_unit_ex / div_rate);
        let unit_chaos = round2(raw_unit_ex / ex_per_chaos);
        let total_ex = round2(raw_total_ex);
        let total_div = round4(raw_total_ex / div_rate);
        let total_chaos = round2(raw_total_ex / ex_per_chaos);

        let unit_price_label = format_human_price(raw_unit_ex, div_rate, chaos_per_div);
        let price_label = format_human_price(raw_total_ex, div_rate, chaos_per_div);
        let tier = classify_tier(raw_total_ex, div_rate, chaos_per_div).to_string();

        let icon_url = if !slot.icon_url.is_empty() {
            slot.icon_url
        } else {
            rec_opt.map(|r| r.icon_url.clone()).unwrap_or_default()
        };
        let rarity = if slot.is_unique { "Unique" } else { "Currency" };
        let trade_url = build_trade2_url(&league, &slot.name, &slot.base_type, rarity, &slot.category);
        let change_7d_pct = rec_opt.and_then(|r| r.change_7d_pct);
        let volume = rec_opt.and_then(|r| r.volume);
        let (build_relevant, build_note) = build_ctx.evaluate(&slot.name, slot.is_unique);

        match panel {
            "stash" => stash_total_ex += raw_total_ex,
            "inventory" => inventory_total_ex += raw_total_ex,
            "reward" => reward_total_ex += raw_total_ex,
            _ => {}
        }

        let rect_px = slot.rect.to_u32_arr();
        let rect_norm = [
            round4(rect_px[0] as f64 / w_f),
            round4(rect_px[1] as f64 / h_f),
            round4(rect_px[2] as f64 / w_f),
            round4(rect_px[3] as f64 / h_f),
        ];

        items.push(LensSlotItem {
            id: format!("slot-{}-{}", panel, idx + 1),
            panel: panel.to_string(),
            name: slot.name,
            base_type: slot.base_type,
            category: slot.category,
            is_unique: slot.is_unique,
            count,
            unit_ex,
            unit_chaos,
            unit_div,
            total_ex,
            total_chaos,
            total_div,
            price_label,
            unit_price_label,
            tier,
            is_best_pick: false,
            score: (slot.score * 1000.0).round() / 1000.0,
            rect_px,
            rect_norm,
            icon_url,
            trade_url,
            change_7d_pct,
            volume,
            build_relevant,
            build_note,
        });
    }

    // Sort items by total value descending, then score descending
    items.sort_by(|a, b| {
        b.total_ex
            .partial_cmp(&a.total_ex)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal))
            .then_with(|| a.name.cmp(&b.name))
    });

    // Identify Best Pick: highest value item in reward panel (if any priced), else overall highest
    let has_priced_reward = items.iter().any(|i| i.panel == "reward" && i.total_ex > 0.0);
    let best_idx = items
        .iter()
        .enumerate()
        .filter(|(_, i)| i.total_ex > 0.0 && (!has_priced_reward || i.panel == "reward"))
        .max_by(|(_, a), (_, b)| {
            a.total_ex
                .partial_cmp(&b.total_ex)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(idx, _)| idx);

    let best_pick = best_idx.map(|bi| {
        items[bi].is_best_pick = true;
        let it = &items[bi];
        LensBestPick {
            id: it.id.clone(),
            panel: it.panel.clone(),
            name: it.name.clone(),
            count: it.count,
            total_ex: it.total_ex,
            total_div: it.total_div,
            price_label: it.price_label.clone(),
        }
    });

    // Aggregate items by display name
    let mut agg_map: HashMap<String, LensAggregatedItem> = HashMap::new();
    for it in &items {
        let key = it.name.to_ascii_lowercase();
        agg_map
            .entry(key)
            .and_modify(|e| {
                e.count = e.count.saturating_add(it.count);
                e.total_ex = round2(e.total_ex + it.total_ex);
                e.total_div = round4(e.total_ex / div_rate);
                e.price_label = format_human_price(e.total_ex, div_rate, chaos_per_div);
                e.slot_ids.push(it.id.clone());
                if e.icon_url.is_empty() && !it.icon_url.is_empty() {
                    e.icon_url = it.icon_url.clone();
                }
                if !e.build_relevant && it.build_relevant {
                    e.build_relevant = true;
                    e.build_note = it.build_note.clone();
                }
            })
            .or_insert_with(|| LensAggregatedItem {
                name: it.name.clone(),
                category: it.category.clone(),
                is_unique: it.is_unique,
                count: it.count,
                unit_ex: it.unit_ex,
                total_ex: it.total_ex,
                total_div: it.total_div,
                price_label: it.price_label.clone(),
                icon_url: it.icon_url.clone(),
                trade_url: it.trade_url.clone(),
                change_7d_pct: it.change_7d_pct,
                build_relevant: it.build_relevant,
                build_note: it.build_note.clone(),
                slot_ids: vec![it.id.clone()],
            });
    }
    let mut aggregated: Vec<LensAggregatedItem> = agg_map.into_values().collect();
    aggregated.sort_by(|a, b| {
        b.total_ex
            .partial_cmp(&a.total_ex)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.name.cmp(&b.name))
    });

    let matched_cells = items.len();
    let grand_total_ex = stash_total_ex + inventory_total_ex + reward_total_ex;
    let detected_scene = if scene_tags.is_empty() {
        "empty".to_string()
    } else {
        scene_tags.join("+")
    };

    let elapsed_ms = t0.elapsed().as_millis() as u64;

    LensScanResponse {
        ok: true,
        elapsed_ms,
        image_width: width,
        image_height: height,
        mode: mode.to_string(),
        detected_scene,
        league,
        divine_price: div_rate,
        chaos_per_div,
        template_count: index.total_count(),
        occupied_cells: occupied_cells.max(matched_cells),
        matched_cells,
        unmatched_cells,
        stash_total_ex: round2(stash_total_ex),
        stash_total_div: round4(stash_total_ex / div_rate),
        stash_total_label: if stash_total_ex > 0.0 {
            format_total_human_price(stash_total_ex, div_rate, chaos_per_div)
        } else {
            String::new()
        },
        inventory_total_ex: round2(inventory_total_ex),
        inventory_total_div: round4(inventory_total_ex / div_rate),
        inventory_total_label: if inventory_total_ex > 0.0 {
            format_total_human_price(inventory_total_ex, div_rate, chaos_per_div)
        } else {
            String::new()
        },
        reward_total_ex: round2(reward_total_ex),
        reward_total_div: round4(reward_total_ex / div_rate),
        reward_total_label: if reward_total_ex > 0.0 {
            format_total_human_price(reward_total_ex, div_rate, chaos_per_div)
        } else {
            String::new()
        },
        grand_total_ex: round2(grand_total_ex),
        grand_total_div: round4(grand_total_ex / div_rate),
        grand_total_label: if grand_total_ex > 0.0 {
            format_total_human_price(grand_total_ex, div_rate, chaos_per_div)
        } else {
            "0 Ex".to_string()
        },
        best_pick,
        items,
        aggregated,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stash_lens::detect::{detect_inventory_slots, detect_slots, ImageIntegrals};
    use crate::stash_lens::digits::{detect_orb_tier_strokes, read_stack_count, read_uncut_gem_level};
    use crate::stash_lens::matcher::{cell_occupied, compute_cell_stats, crop_rgb};
    use std::path::Path;

    #[test]
    fn build_relevance_tags_target_equipped_anoint_and_craft_items() {
        let mut ctx = BuildRelevanceContext::default();
        ctx.target_uniques.insert("astramentis".to_string());
        ctx.equipped_uniques.insert("ingenuity".to_string());
        ctx.anoint_emotions.insert("isolation".to_string());
        ctx.target_runes.insert("soul core of azcapa".to_string());

        assert_eq!(
            ctx.evaluate("Astramentis", true),
            (true, Some("In Target Build".to_string()))
        );
        assert_eq!(
            ctx.evaluate("Ingenuity", true),
            (true, Some("Equipped Unique".to_string()))
        );
        assert_eq!(
            ctx.evaluate("Concentrated Liquid Isolation", false),
            (true, Some("Anoint Emotion".to_string()))
        );
        assert_eq!(
            ctx.evaluate("Distilled Isolation", false),
            (true, Some("Anoint Emotion".to_string()))
        );
        assert_eq!(
            ctx.evaluate("Soul Core of Azcapa", false),
            (true, Some("Target Build Socketable".to_string()))
        );
        assert_eq!(
            ctx.evaluate("Omen of Whittling", false),
            (true, Some("High-Value Craft / Core".to_string()))
        );
        assert_eq!(
            ctx.evaluate("Divine Orb", false),
            (true, Some("High-Value Craft / Core".to_string()))
        );
        assert_eq!(ctx.evaluate("Scroll of Wisdom", false), (false, None));
    }

    #[test]
    fn real_screenshot_detection_and_speed_smoke() {
        let fixtures_root = Path::new(
            r"C:\Users\KyleD\.gemini\antigravity\brain\11709a5c-615c-401c-985c-caac2d0febec\scratch\exalt-eye",
        );
        if !fixtures_root.is_dir() {
            println!("[stash_lens smoke] Exalt Eye fixture folder not present in this environment; skipping.");
            return;
        }

        // 1. omen_favours_clean.png (1720x720 full 21:9 Ritual Favours + Inventory!)
        let favours_path = fixtures_root.join("tests").join("fixtures").join("omen_favours_clean.png");
        if favours_path.is_file() {
            let img = image::open(&favours_path).expect("load omen_favours_clean.png").to_rgb8();
            let t0 = Instant::now();
            let integrals = ImageIntegrals::build(&img);
            let (inv_slots, inv_anchored) = detect_inventory_slots(&img, &integrals, false);
            let rw_slots = detect_slots(
                &integrals,
                detect::REWARD_REGION,
                detect::REWARD_GEOMETRY_PRIMARY,
                None,
                true,
            );
            let detect_ms = t0.elapsed().as_millis();

            assert!(inv_anchored, "omen_favours_clean.png inventory anchor must lock!");
            assert_eq!(inv_slots.len(), 60, "inventory must produce exact 12x5 = 60 slots");
            assert!(
                rw_slots.len() >= 10,
                "expected >= 10 Ritual Favours candidate slots, got {}",
                rw_slots.len()
            );

            // Inspect stack counts, uncut gem Roman levels, and orb tier strokes on real inventory cells!
            let mut read_counts: Vec<(usize, u32)> = Vec::new();
            let mut gem_levels: Vec<(usize, u8)> = Vec::new();
            let mut orb_tiers: Vec<(usize, u8)> = Vec::new();
            let mut occ_inv = 0usize;
            for (i, &r) in inv_slots.iter().enumerate() {
                if let Some(cell) = crop_rgb(&img, r) {
                    let st = compute_cell_stats(&cell);
                    if cell_occupied(st, cell.width(), cell.height()) {
                        occ_inv += 1;
                        if let Some(c) = read_stack_count(&cell) {
                            if c > 1 {
                                read_counts.push((i, c));
                            }
                        }
                        if let Some(lv) = read_uncut_gem_level(&cell) {
                            gem_levels.push((i, lv));
                        }
                        let tr = detect_orb_tier_strokes(&cell);
                        if tr > 0 {
                            orb_tiers.push((i, tr));
                        }
                    }
                }
            }
            println!(
                "[smoke] omen_favours_clean.png ({}x{}): detect={}ms, inv_anchored={}, inv_occ={}/60, rw_slots={}, counts={:?}, gem_levels={:?}, orb_tiers={:?}",
                img.width(),
                img.height(),
                detect_ms,
                inv_anchored,
                occ_inv,
                rw_slots.len(),
                read_counts,
                gem_levels,
                orb_tiers
            );
            assert!(occ_inv >= 25, "expected >=25 occupied inventory cells, got {}", occ_inv);
            assert!(detect_ms < 500, "detection must be <500ms, got {}ms", detect_ms);
        }

        // 2. docs/stash-scan.jpg (880x1060 cropped Currency Stash tab!)
        let stash_path = fixtures_root.join("docs").join("stash-scan.jpg");
        if stash_path.is_file() {
            let img = image::open(&stash_path).expect("load stash-scan.jpg").to_rgb8();
            let t0 = Instant::now();
            let integrals = ImageIntegrals::build(&img);
            let scale = estimate_cropped_scale(img.width(), img.height());
            let slots = detect_slots(&integrals, FULL_IMAGE_REGION, STASH_GEOMETRY, Some(scale), false);
            let detect_ms = t0.elapsed().as_millis();

            let mut stack_reads: Vec<u32> = Vec::new();
            for &r in &slots {
                if let Some(cell) = crop_rgb(&img, r) {
                    if let Some(v) = read_stack_count(&cell) {
                        if v > 1 {
                            stack_reads.push(v);
                        }
                    }
                }
            }
            println!(
                "[smoke] stash-scan.jpg ({}x{}, scale={:.2}): detect={}ms, slots={}, stack_reads={:?}",
                img.width(),
                img.height(),
                scale,
                detect_ms,
                slots.len(),
                stack_reads
            );
            assert!(slots.len() >= 18, "expected >=18 currency stash slots, got {}", slots.len());
            assert!(
                stack_reads.len() >= 8,
                "expected >=8 multi-digit stack reads on stash-scan.jpg, got {:?}",
                stack_reads
            );
            assert!(detect_ms < 500, "stash-scan detect must be <500ms, got {}ms", detect_ms);
        }

        // 3. docs/assets/inventory-scan.jpg (880x1230 cropped Inventory panel!)
        let inv_path = fixtures_root.join("docs").join("assets").join("inventory-scan.jpg");
        if inv_path.is_file() {
            let img = image::open(&inv_path).expect("load inventory-scan.jpg").to_rgb8();
            let t0 = Instant::now();
            let integrals = ImageIntegrals::build(&img);
            let (slots, grid_locked) = detect_inventory_slots(&img, &integrals, true);
            let detect_ms = t0.elapsed().as_millis();
            let mut occ = 0usize;
            let mut counts: Vec<u32> = Vec::new();
            for &r in &slots {
                if let Some(cell) = crop_rgb(&img, r) {
                    let st = compute_cell_stats(&cell);
                    if cell_occupied(st, cell.width(), cell.height()) {
                        occ += 1;
                        if let Some(c) = read_stack_count(&cell) {
                            if c > 1 {
                                counts.push(c);
                            }
                        }
                    }
                }
            }
            println!(
                "[smoke] inventory-scan.jpg ({}x{}): detect={}ms, grid_locked={}, slots={}, occ={}, counts={:?}",
                img.width(),
                img.height(),
                detect_ms,
                grid_locked,
                slots.len(),
                occ,
                counts
            );
            assert!(slots.len() >= 20, "expected cropped inventory slots, got {}", slots.len());
            assert!(occ >= 15, "expected >=15 occupied inventory slots, got {}", occ);
            assert!(detect_ms < 500, "inventory-scan detect must be <500ms, got {}ms", detect_ms);
        }

        // 4. docs/hero-scan.jpg (2200x921 full 21:9 Stash + Inventory!)
        let hero_path = fixtures_root.join("docs").join("hero-scan.jpg");
        if hero_path.is_file() {
            let img = image::open(&hero_path).expect("load hero-scan.jpg").to_rgb8();
            let t0 = Instant::now();
            let integrals = ImageIntegrals::build(&img);
            let (inv_slots, inv_locked) = detect_inventory_slots(&img, &integrals, false);
            let stash_slots = detect_slots(&integrals, STASH_REGION, STASH_GEOMETRY, None, false);
            let detect_ms = t0.elapsed().as_millis();
            println!(
                "[smoke] hero-scan.jpg ({}x{}): detect={}ms, inv_locked={}, inv_slots={}, stash_slots={}",
                img.width(),
                img.height(),
                detect_ms,
                inv_locked,
                inv_slots.len(),
                stash_slots.len()
            );
            assert!(inv_locked, "hero-scan.jpg inventory anchor should lock");
            assert!(stash_slots.len() >= 18, "hero-scan.jpg stash slots >= 18, got {}", stash_slots.len());
            assert!(detect_ms < 500, "hero-scan detect must be <500ms, got {}ms", detect_ms);
        }
    }
}
