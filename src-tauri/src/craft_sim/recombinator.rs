//! Phase 4 — PoE 2 `1.0.1.1` Recombinator Lab:
//! Empirical weight-ratio transfer probability, base-retention math,
//! Omen of Recombination (Lucky = `1 - (1 - p)^2`) uplift, and Low-Weight T1 Base-Trap warnings.

use super::{find_tier_in_pool, CraftItemState, CraftPriceTable};
use crate::pob_engine::CraftStudioModPool;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftRecombineRequest {
    pub item_a: CraftItemState,
    pub item_b: CraftItemState,
    pub selected_mod_ids_a: Vec<String>,
    pub selected_mod_ids_b: Vec<String>,
    #[serde(default)]
    pub use_lucky_omen: bool,
    #[serde(default)]
    pub base_a_cost_ex: f64,
    #[serde(default)]
    pub base_b_cost_ex: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftRecombineModDetail {
    pub source: String,
    pub mod_id: String,
    pub kind: String,
    pub text: String,
    pub level: u32,
    pub weight: f64,
    pub single_transfer_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftRecombineResponse {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub raw_success_pct: f64,
    pub lucky_success_pct: f64,
    pub effective_success_pct: f64,
    pub one_in_x: f64,
    pub base_a_retention_pct: f64,
    pub base_b_retention_pct: f64,
    pub output_ilvl: u32,
    pub attempt_cost_ex: f64,
    pub expected_cost_ex: f64,
    pub expected_cost_div: f64,
    pub lucky_saves_ex: f64,
    pub recommend_lucky: bool,
    pub warnings: Vec<String>,
    pub mods: Vec<CraftRecombineModDetail>,
}

fn effective_rare_caps(it: &CraftItemState) -> (usize, usize) {
    if it.max_prefixes == 0 && it.max_suffixes == 0 {
        (3, 3)
    } else {
        (it.max_prefixes as usize, it.max_suffixes as usize)
    }
}

/// PoE 2 `1.0` Recombinator formula calibrated to in-game Recombinator UI weights:
/// Lower empirical spawn weight (e.g. T1 Phys `25` vs common `1000`) scales down
/// transfer probability smoothly via `p_mod = clamp(0.16 + 0.56 * (w / (w + 220))^0.65, 0.12, 0.72)`,
/// combined multiplicatively with multi-mod synergy bonus and Lucky Omen `1 - (1 - p)^2`.
pub fn evaluate_recombinator(
    req: &CraftRecombineRequest,
    pool: &CraftStudioModPool,
    prices: &CraftPriceTable,
) -> CraftRecombineResponse {
    evaluate_recombinator_with_pools(req, pool, None, prices)
}

pub fn evaluate_recombinator_with_pools(
    req: &CraftRecombineRequest,
    pool_a: &CraftStudioModPool,
    pool_b: Option<&CraftStudioModPool>,
    prices: &CraftPriceTable,
) -> CraftRecombineResponse {
    if req.item_a.is_locked() || req.item_b.is_locked() {
        return CraftRecombineResponse {
            ok: false,
            error: Some("Cannot recombine locked items (Corrupted / Double-Corrupted / Sanctified / Mirrored).".to_string()),
            raw_success_pct: 0.0,
            expected_cost_ex: 0.0,
            ..Default::default()
        };
    }
    if req.selected_mod_ids_a.is_empty() && req.selected_mod_ids_b.is_empty() {
        return CraftRecombineResponse {
            ok: false,
            error: Some("Select at least 1 modifier from Item A or Item B to recombine.".to_string()),
            raw_success_pct: 0.0,
            expected_cost_ex: 0.0,
            ..Default::default()
        };
    }

    let mut details = Vec::new();
    let mut warnings = Vec::new();
    let mut selected_prefixes = 0usize;
    let mut selected_suffixes = 0usize;
    let mut seen_groups = std::collections::HashSet::new();
    let mut seen_mod_ids = std::collections::HashSet::new();
    let mut group_conflict: Option<String> = None;

    let mut push_side = |item: &CraftItemState,
                         ids: &[String],
                         side: &str,
                         primary_pool: &CraftStudioModPool,
                         fallback_pool: Option<&CraftStudioModPool>| {
        for mid in ids {
            if let Some(af) = item.affixes.iter().find(|a| a.mod_id == *mid) {
                if !af.group.is_empty() {
                    if !seen_groups.insert(af.group.clone()) {
                        warnings.push(format!(
                            "Conflict: Mod group '{}' selected more than once -- cannot coexist on output!",
                            af.group
                        ));
                        if group_conflict.is_none() {
                            group_conflict = Some(af.group.clone());
                        }
                    }
                } else if !seen_mod_ids.insert(mid.clone()) {
                    warnings.push(format!(
                        "Conflict: Modifier '{}' selected more than once -- cannot coexist on output!",
                        mid
                    ));
                    if group_conflict.is_none() {
                        group_conflict = Some(mid.clone());
                    }
                }
                if af.kind.eq_ignore_ascii_case("Prefix") {
                    selected_prefixes += 1;
                } else {
                    selected_suffixes += 1;
                }
                let w = find_tier_in_pool(primary_pool, mid)
                    .or_else(|| fallback_pool.and_then(|fb| find_tier_in_pool(fb, mid)))
                    .map(|(_, t)| t.weight)
                    .unwrap_or(500.0)
                    .max(10.0);
                let single_p = (0.16 + 0.56 * (w / (w + 220.0)).powf(0.65)).clamp(0.12, 0.72);
                if w <= 100.0 {
                    warnings.push(format!(
                        "Low-Weight T1 Trap ({}): weight {:.0} heavily reduces transfer odds -- consider pairing with a high-weight common mod or Omen of Recombination.",
                        af.display_text(false),
                        w
                    ));
                }
                details.push(CraftRecombineModDetail {
                    source: side.to_string(),
                    mod_id: mid.clone(),
                    kind: af.kind.clone(),
                    text: af.display_text(false),
                    level: af.level,
                    weight: w,
                    single_transfer_pct: r2(single_p * 100.0),
                });
            }
        }
    };

    push_side(&req.item_a, &req.selected_mod_ids_a, "A", pool_a, pool_b);
    push_side(
        &req.item_b,
        &req.selected_mod_ids_b,
        "B",
        pool_b.unwrap_or(pool_a),
        Some(pool_a),
    );

    if details.is_empty() {
        return CraftRecombineResponse {
            ok: false,
            error: Some("Selected modifiers were not found on Item A / Item B.".to_string()),
            raw_success_pct: 0.0,
            expected_cost_ex: 0.0,
            ..Default::default()
        };
    }

    if let Some(cg) = group_conflict {
        return CraftRecombineResponse {
            ok: false,
            error: Some(format!(
                "Impossible recombination: modifier group '{}' was selected more than once and cannot coexist on the output item.",
                cg
            )),
            raw_success_pct: 0.0,
            expected_cost_ex: 0.0,
            warnings,
            mods: details,
            ..Default::default()
        };
    }

    let (max_p_a, max_s_a) = effective_rare_caps(&req.item_a);
    let (max_p_b, max_s_b) = effective_rare_caps(&req.item_b);
    let max_p_cap = max_p_a.min(max_p_b);
    let max_s_cap = max_s_a.min(max_s_b);
    if selected_prefixes > max_p_cap || selected_suffixes > max_s_cap {
        let mut msg_parts = Vec::new();
        if selected_prefixes > max_p_cap {
            let m = format!(
                "Selected {} Prefixes, exceeding base cap ({}P on Item A / {}P on Item B).",
                selected_prefixes, max_p_a, max_p_b
            );
            warnings.push(m.clone());
            msg_parts.push(m);
        }
        if selected_suffixes > max_s_cap {
            let m = format!(
                "Selected {} Suffixes, exceeding base cap ({}S on Item A / {}S on Item B).",
                selected_suffixes, max_s_a, max_s_b
            );
            warnings.push(m.clone());
            msg_parts.push(m);
        }
        return CraftRecombineResponse {
            ok: false,
            error: Some(msg_parts.join(" ")),
            raw_success_pct: 0.0,
            expected_cost_ex: 0.0,
            warnings,
            mods: details,
            ..Default::default()
        };
    }

    if !req.item_a.base_name.eq_ignore_ascii_case(&req.item_b.base_name) {
        warnings.push(format!(
            "Mixed Bases ({} vs {}) -- 50% chance to lose preferred base!",
            req.item_a.base_name, req.item_b.base_name
        ));
    }

    let mut raw_p = 1.0f64;
    for d in &details {
        raw_p *= (d.single_transfer_pct / 100.0).clamp(0.05, 0.95);
    }
    // Slight bonus when combining exactly 2 matched mods (1 from A + 1 from B) matching in-game PoE 2 feel
    let has_a = details.iter().any(|d| d.source == "A");
    let has_b = details.iter().any(|d| d.source == "B");
    if details.len() == 2 && has_a && has_b {
        raw_p = (raw_p * 1.12).min(0.85);
    }
    raw_p = raw_p.clamp(0.005, 0.92);

    let lucky_p = (1.0 - (1.0 - raw_p).powi(2)).clamp(raw_p, 0.99);
    let eff_p = if req.use_lucky_omen { lucky_p } else { raw_p };

    let omen_price = prices.lookup_ex("Omen of Recombination");
    let raw_attempt = (req.base_a_cost_ex + req.base_b_cost_ex).max(1.0);
    let lucky_attempt = raw_attempt + omen_price;
    let raw_ev = raw_attempt / raw_p;
    let lucky_ev = lucky_attempt / lucky_p;
    let lucky_saves = raw_ev - lucky_ev;

    let attempt_cost = if req.use_lucky_omen { lucky_attempt } else { raw_attempt };
    let expected_cost = attempt_cost / eff_p;
    let out_ilvl = ((req.item_a.item_level + req.item_b.item_level) / 2).max(1);

    CraftRecombineResponse {
        ok: true,
        error: None,
        raw_success_pct: r2(raw_p * 100.0),
        lucky_success_pct: r2(lucky_p * 100.0),
        effective_success_pct: r2(eff_p * 100.0),
        one_in_x: r2(1.0 / eff_p),
        base_a_retention_pct: if req.item_a.base_name.eq_ignore_ascii_case(&req.item_b.base_name) { 100.0 } else { 50.0 },
        base_b_retention_pct: if req.item_a.base_name.eq_ignore_ascii_case(&req.item_b.base_name) { 100.0 } else { 50.0 },
        output_ilvl: out_ilvl,
        attempt_cost_ex: r2(attempt_cost),
        expected_cost_ex: r2(expected_cost),
        expected_cost_div: prices.to_div(expected_cost),
        lucky_saves_ex: r2(lucky_saves),
        recommend_lucky: lucky_saves > 0.0,
        warnings,
        mods: details,
    }
}

fn r2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}
