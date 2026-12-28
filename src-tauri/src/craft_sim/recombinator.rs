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

/// PoE 2 `1.0` Recombinator formula calibrated to in-game Recombinator UI weights:
/// Lower empirical spawn weight (e.g. T1 Phys `25` vs common `1000`) scales down
/// transfer probability smoothly via `p_mod = clamp(0.18 + 0.54 * (w / (w + 220))^0.65, 0.14, 0.72)`,
/// combined multiplicatively with multi-mod synergy penalty and Lucky Omen `1 - (1 - p)^2`.
pub fn evaluate_recombinator(
    req: &CraftRecombineRequest,
    pool: &CraftStudioModPool,
    prices: &CraftPriceTable,
) -> CraftRecombineResponse {
    if req.selected_mod_ids_a.is_empty() && req.selected_mod_ids_b.is_empty() {
        return CraftRecombineResponse {
            ok: false,
            error: Some("Select at least 1 modifier from Item A or Item B to recombine.".to_string()),
            ..Default::default()
        };
    }

    let mut details = Vec::new();
    let mut warnings = Vec::new();
    let mut selected_prefixes = 0usize;
    let mut selected_suffixes = 0usize;
    let mut seen_groups = std::collections::HashSet::new();

    let mut push_side = |item: &CraftItemState, ids: &[String], side: &str| {
        for mid in ids {
            if let Some(af) = item.affixes.iter().find(|a| a.mod_id == *mid) {
                if !af.group.is_empty() && !seen_groups.insert(af.group.clone()) {
                    warnings.push(format!("Conflict: Both items selected mod group '{}' — cannot coexist on output!", af.group));
                }
                if af.kind.eq_ignore_ascii_case("Prefix") {
                    selected_prefixes += 1;
                } else {
                    selected_suffixes += 1;
                }
                let w = find_tier_in_pool(pool, mid)
                    .map(|(_, t)| t.weight)
                    .unwrap_or(500.0)
                    .max(10.0);
                let single_p = (0.16 + 0.56 * (w / (w + 220.0)).powf(0.65)).clamp(0.12, 0.72);
                if w <= 100.0 {
                    warnings.push(format!(
                        "Low-Weight T1 Trap ({}): weight {:.0} heavily reduces transfer odds — consider pairing with a high-weight common mod or Omen of Recombination.",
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

    push_side(&req.item_a, &req.selected_mod_ids_a, "A");
    push_side(&req.item_b, &req.selected_mod_ids_b, "B");

    if details.is_empty() {
        return CraftRecombineResponse {
            ok: false,
            error: Some("Selected modifiers were not found on Item A / Item B.".to_string()),
            ..Default::default()
        };
    }

    if selected_prefixes > req.item_a.max_prefixes as usize {
        warnings.push("Selected more Prefixes than the base item allows.".to_string());
    }
    if selected_suffixes > req.item_a.max_suffixes as usize {
        warnings.push("Selected more Suffixes than the base item allows.".to_string());
    }
    if !req.item_a.base_name.eq_ignore_ascii_case(&req.item_b.base_name) {
        warnings.push(format!(
            "Mixed Bases ({} vs {}) — 50% chance to lose preferred base!",
            req.item_a.base_name, req.item_b.base_name
        ));
    }

    let mut raw_p = 1.0f64;
    for d in &details {
        raw_p *= (d.single_transfer_pct / 100.0).clamp(0.05, 0.95);
    }
    // Slight bonus when combining exactly 2 mods (1 from A + 1 from B) matching in-game PoE 2 feel
    if details.len() == 2 && !req.selected_mod_ids_a.is_empty() && !req.selected_mod_ids_b.is_empty() {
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
