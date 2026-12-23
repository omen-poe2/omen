use super::active_class_and_weapon;
use super::gear_skills::strip_unusable_warning;
use crate::chat_macros;
use crate::guide_pack::{
    GuidePack, GuideRegistry, StarterGuideExportInput, BUNDLED_ARC_GUIDE_ID,
};
use crate::pob_engine::{sync_live_to_pob, PobImportedSkillGroup};
use crate::pricing::lookup_currency_ex_sync;
use crate::state::{AppRuntime, F10RegexSlot, SharedRuntime};
use crate::waystone::{self, DangerTier, WaystoneProfileConfig};
use axum::extract::{Path, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;

// =========================================================================
// OMEN v7.0 — AUTO-POB2 WAYSTONE DANGER & 50/250 STASH REGEX (/api/waystone/*)
// =========================================================================

fn want_catalog_json() -> Value {
    let items: Vec<Value> = waystone::WANT_MOD_CATALOG
        .iter()
        .map(|w| {
            json!({
                "id": w.id,
                "label": w.label,
                "token50": w.token_50,
                "token250": w.token_250
            })
        })
        .collect();
    Value::Array(items)
}

pub(super) async fn api_waystone_profile_get(State(rt): State<SharedRuntime>) -> Json<Value> {
    let snap = rt.build_waystone_snapshot();
    let (profile, f10_slots) = rt
        .config
        .read()
        .map(|c| (c.waystone_profile.clone(), c.f10_regex_slots.clone()))
        .unwrap_or_default();
    let (class_name, weapon_type) = active_class_and_weapon(&rt);
    let summary = waystone::build_profile_summary(
        &snap,
        &profile,
        &class_name,
        weapon_type.as_deref(),
    );

    Json(json!({
        "ok": true,
        "profile": summary,
        "f10RegexSlots": f10_slots,
        "config": profile,
        "wantCatalog": want_catalog_json()
    }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct WaystoneProfilePostBody {
    #[serde(default)]
    preset: Option<String>,
    #[serde(default)]
    overrides: Option<HashMap<String, String>>,
    #[serde(default)]
    want_mods: Option<Vec<String>>,
    #[serde(default)]
    regex_budget: Option<u16>,
    #[serde(default)]
    f10_regex_slots: Option<Vec<F10RegexSlot>>,
    #[serde(default)]
    remove_index: Option<usize>,
    #[serde(default)]
    clear_all: Option<bool>,
}

pub(super) async fn api_waystone_profile_post(
    State(rt): State<SharedRuntime>,
    Json(body): Json<WaystoneProfilePostBody>,
) -> Json<Value> {
    let (updated_profile, updated_slots) = {
        let mut cfg = rt.config.write().unwrap();

        if let Some(preset) = body.preset {
            let trimmed = preset.trim();
            if !trimmed.is_empty() {
                cfg.waystone_profile.preset = trimmed.to_string();
            }
        }

        if let Some(overrides) = body.overrides {
            let mut clean_map = HashMap::new();
            for (k, v) in overrides {
                let key = k.trim().to_string();
                if key.is_empty() {
                    continue;
                }
                if let Some(tier) = DangerTier::parse_override(&v) {
                    let norm_val = match tier {
                        DangerTier::Brick => "brick",
                        DangerTier::Dangerous => "warn",
                        DangerTier::Caution => "caution",
                        DangerTier::Safe => "safe",
                    };
                    clean_map.insert(key, norm_val.to_string());
                }
            }
            cfg.waystone_profile.overrides = clean_map;
        }

        if let Some(want_mods) = body.want_mods {
            let mut seen = std::collections::HashSet::new();
            let mut clean_wants = Vec::new();
            for w in want_mods {
                let trimmed = w.trim().to_string();
                if !trimmed.is_empty() && seen.insert(trimmed.to_ascii_lowercase()) {
                    clean_wants.push(trimmed);
                    if clean_wants.len() >= 24 {
                        break;
                    }
                }
            }
            cfg.waystone_profile.want_mods = clean_wants;
        }

        if let Some(budget) = body.regex_budget {
            cfg.waystone_profile.regex_budget = if budget == 0 {
                50
            } else if budget >= 250 {
                250
            } else {
                budget.max(20)
            };
        }

        if let Some(slots) = body.f10_regex_slots {
            let mut clean_slots = Vec::new();
            for s in slots.into_iter().take(6) {
                let txt = s.text.trim().to_string();
                if txt.is_empty() {
                    continue;
                }
                clean_slots.push(F10RegexSlot {
                    name: s.name.trim().chars().take(48).collect(),
                    mode: s.mode.trim().chars().take(24).collect(),
                    text: txt.chars().take(250).collect(),
                });
            }
            cfg.f10_regex_slots = clean_slots;
        }
        if body.clear_all == Some(true) {
            cfg.f10_regex_slots.clear();
        } else if let Some(idx) = body.remove_index {
            if idx < cfg.f10_regex_slots.len() {
                cfg.f10_regex_slots.remove(idx);
            }
        }

        (cfg.waystone_profile.clone(), cfg.f10_regex_slots.clone())
    };

    rt.save_config();
    rt.bump_state_rev();

    let snap = rt.build_waystone_snapshot();
    let (class_name, weapon_type) = active_class_and_weapon(&rt);
    let summary = waystone::build_profile_summary(
        &snap,
        &updated_profile,
        &class_name,
        weapon_type.as_deref(),
    );

    Json(json!({
        "ok": true,
        "profile": summary,
        "f10RegexSlots": updated_slots,
        "config": updated_profile,
        "wantCatalog": want_catalog_json()
    }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct WaystoneF10PinBody {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    remove_index: Option<usize>,
    #[serde(default)]
    clear_all: Option<bool>,
    #[serde(default)]
    f10_regex_slots: Option<Vec<F10RegexSlot>>,
}

pub(super) async fn api_waystone_f10_pin(
    State(rt): State<SharedRuntime>,
    Json(body): Json<WaystoneF10PinBody>,
) -> Json<Value> {
    let res: Result<Vec<F10RegexSlot>, (String, Vec<F10RegexSlot>)> = (|| {
        let mut cfg = rt.config.write().unwrap();

        if body.clear_all == Some(true) {
            cfg.f10_regex_slots.clear();
            return Ok(cfg.f10_regex_slots.clone());
        }

        if let Some(idx) = body.remove_index {
            if idx >= cfg.f10_regex_slots.len() {
                return Err((
                    format!("F10 regex slot index {} out of range", idx),
                    cfg.f10_regex_slots.clone(),
                ));
            }
            cfg.f10_regex_slots.remove(idx);
            return Ok(cfg.f10_regex_slots.clone());
        }

        if let Some(slots) = body.f10_regex_slots {
            let mut clean_slots = Vec::new();
            for s in slots.into_iter().take(6) {
                let txt = s.text.trim().to_string();
                if txt.is_empty() {
                    continue;
                }
                clean_slots.push(F10RegexSlot {
                    name: s.name.trim().chars().take(48).collect(),
                    mode: s.mode.trim().chars().take(24).collect(),
                    text: txt.chars().take(250).collect(),
                });
            }
            cfg.f10_regex_slots = clean_slots;
            return Ok(cfg.f10_regex_slots.clone());
        }

        if let Some(txt) = body.text.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let clean_txt: String = txt.chars().take(250).collect();
            let clean_name: String = body
                .name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Pinned Regex")
                .chars()
                .take(48)
                .collect();
            let clean_mode: String = body
                .mode
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("waystones")
                .chars()
                .take(24)
                .collect();

            cfg.f10_regex_slots.retain(|s| s.text != clean_txt);
            if cfg.f10_regex_slots.len() >= 6 {
                cfg.f10_regex_slots.remove(0);
            }
            cfg.f10_regex_slots.push(F10RegexSlot {
                name: clean_name,
                mode: clean_mode,
                text: clean_txt,
            });
            return Ok(cfg.f10_regex_slots.clone());
        }

        Err((
            "Provide text, f10RegexSlots, removeIndex, or clearAll=true".to_string(),
            cfg.f10_regex_slots.clone(),
        ))
    })();

    match res {
        Ok(updated_slots) => {
            rt.save_config();
            rt.bump_state_rev();
            Json(json!({
                "ok": true,
                "f10RegexSlots": updated_slots
            }))
        }
        Err((err, slots)) => Json(json!({
            "ok": false,
            "error": err,
            "f10RegexSlots": slots
        })),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct WaystoneEvaluateBody {
    #[serde(alias = "raw")]
    raw_text: String,
    #[serde(default)]
    log_inspect: Option<bool>,
}

pub(super) async fn api_waystone_evaluate(
    State(rt): State<SharedRuntime>,
    Json(body): Json<WaystoneEvaluateBody>,
) -> Json<Value> {
    let cleaned_raw = strip_unusable_warning(&body.raw_text);
    if cleaned_raw.trim().is_empty() {
        return Json(json!({ "ok": false, "error": "Empty item text" }));
    }

    let snap = rt.build_waystone_snapshot();
    let (profile, default_map_cost_ex) = rt
        .config
        .read()
        .map(|c| (c.waystone_profile.clone(), c.default_map_cost_ex))
        .unwrap_or_else(|_| (WaystoneProfileConfig::default(), 2.0));

    let eval = waystone::evaluate_waystone_or_tablet(&cleaned_raw, &snap, &profile);

    if eval.item_kind == "waystone"
        && !eval.verdict.eq_ignore_ascii_case("BRICK")
        && body.log_inspect.unwrap_or(true)
    {
        let tier = if eval.tier > 0 { eval.tier } else { 1 };
        let cost_ex = rt
            .price_cache
            .read()
            .ok()
            .and_then(|cache| {
                lookup_currency_ex_sync(&cache, &eval.base_type)
                    .or_else(|| {
                        lookup_currency_ex_sync(&cache, &format!("Waystone (Tier {})", tier))
                    })
                    .or_else(|| lookup_currency_ex_sync(&cache, &eval.name))
            })
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or_else(|| {
                if default_map_cost_ex.is_finite() && default_map_cost_ex >= 0.0 {
                    default_map_cost_ex
                } else {
                    0.0
                }
            });

        let ws_name = if !eval.name.trim().is_empty() {
            eval.name.clone()
        } else {
            format!("Waystone (Tier {})", tier)
        };
        let mods_summary = format!(
            "T{} · {} · +{}% Drop · +{}% Pack · {}B/{}W",
            tier,
            eval.verdict,
            eval.waystone_drop_pct,
            eval.pack_size_pct,
            eval.brick_mods.len(),
            eval.warn_mods.len()
        );

        if let Ok(mut ledger) = rt.session_ledger.write() {
            ledger.record_waystone_inspect(
                ws_name,
                tier,
                cost_ex,
                mods_summary,
                AppRuntime::now_ms(),
            );
        }
        rt.save_session_ledger();
    }

    let mut val = serde_json::to_value(&eval).unwrap_or_else(|_| json!({}));
    if let Some(obj) = val.as_object_mut() {
        obj.insert("ok".to_string(), json!(true));
    }
    Json(val)
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct WaystoneRegexBody {
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    budget: Option<u16>,
    #[serde(default)]
    preset: Option<String>,
    #[serde(default)]
    overrides: Option<HashMap<String, String>>,
    #[serde(default)]
    want_mods: Option<Vec<String>>,
}

pub(super) async fn api_waystone_regex(
    State(rt): State<SharedRuntime>,
    Json(body): Json<WaystoneRegexBody>,
) -> Json<Value> {
    let mut ephemeral = rt
        .config
        .read()
        .map(|c| c.waystone_profile.clone())
        .unwrap_or_default();

    if let Some(preset) = body.preset {
        let trimmed = preset.trim();
        if !trimmed.is_empty() {
            ephemeral.preset = trimmed.to_string();
        }
    }
    if let Some(overrides) = body.overrides {
        let mut clean = HashMap::new();
        for (k, v) in overrides {
            let key = k.trim().to_string();
            if !key.is_empty() && DangerTier::parse_override(&v).is_some() {
                clean.insert(key, v);
            }
        }
        ephemeral.overrides = clean;
    }
    if let Some(want_mods) = body.want_mods {
        ephemeral.want_mods = want_mods
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .take(24)
            .collect();
    }
    let budget = body
        .budget
        .filter(|&b| b > 0)
        .unwrap_or_else(|| ephemeral.normalized_budget());
    ephemeral.regex_budget = budget;

    let snap = rt.build_waystone_snapshot();
    let (class_name, weapon_type) = active_class_and_weapon(&rt);
    let mode = body.mode.as_deref().unwrap_or("waystones");
    let compiled = waystone::compile_stash_regex(
        mode,
        &ephemeral,
        &snap,
        &class_name,
        weapon_type.as_deref(),
        budget,
    );

    let mut val = serde_json::to_value(&compiled).unwrap_or_else(|_| json!({}));
    if let Some(obj) = val.as_object_mut() {
        obj.insert("ok".to_string(), json!(true));
        obj.insert("regex".to_string(), json!(compiled));
    }
    Json(val)
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct WaystoneBatchBody {
    #[serde(default)]
    items: Vec<String>,
    #[serde(default)]
    preset: Option<String>,
    #[serde(default)]
    overrides: Option<HashMap<String, String>>,
    #[serde(default)]
    want_mods: Option<Vec<String>>,
    #[serde(default)]
    dedupe: Option<bool>,
    #[serde(default)]
    log_inspect: Option<bool>,
}

pub(super) async fn api_waystone_batch(
    State(rt): State<SharedRuntime>,
    Json(body): Json<WaystoneBatchBody>,
) -> Json<Value> {
    let (mut ephemeral, default_map_cost_ex) = rt
        .config
        .read()
        .map(|c| (c.waystone_profile.clone(), c.default_map_cost_ex))
        .unwrap_or_else(|_| (WaystoneProfileConfig::default(), 2.0));

    if let Some(preset) = body.preset {
        let trimmed = preset.trim();
        if !trimmed.is_empty() {
            ephemeral.preset = trimmed.to_string();
        }
    }
    if let Some(overrides) = body.overrides {
        for (k, v) in overrides {
            let key = k.trim().to_string();
            if key.is_empty() {
                continue;
            }
            if let Some(tier) = DangerTier::parse_override(&v) {
                let norm_val = match tier {
                    DangerTier::Brick => "brick",
                    DangerTier::Dangerous => "warn",
                    DangerTier::Caution => "caution",
                    DangerTier::Safe => "safe",
                };
                ephemeral.overrides.insert(key, norm_val.to_string());
            }
        }
    }
    if let Some(want_mods) = body.want_mods {
        let mut seen = std::collections::HashSet::new();
        let mut clean_wants = Vec::new();
        for w in want_mods {
            let trimmed = w.trim().to_string();
            if !trimmed.is_empty() && seen.insert(trimmed.to_ascii_lowercase()) {
                clean_wants.push(trimmed);
                if clean_wants.len() >= 24 {
                    break;
                }
            }
        }
        ephemeral.want_mods = clean_wants;
    }

    let cleaned_items: Vec<String> = body
        .items
        .iter()
        .map(|raw| strip_unusable_warning(raw))
        .collect();

    let snap = rt.build_waystone_snapshot();
    let (class_name, weapon_type) = active_class_and_weapon(&rt);
    let dedupe = body.dedupe.unwrap_or(true);
    let batch = waystone::evaluate_waystone_batch(
        &cleaned_items,
        &snap,
        &ephemeral,
        &class_name,
        weapon_type.as_deref(),
        dedupe,
    );

    if body.log_inspect.unwrap_or(false) {
        let mut logged_any = false;
        let now_ms = AppRuntime::now_ms();
        let fallback_cost = if default_map_cost_ex.is_finite() && default_map_cost_ex >= 0.0 {
            default_map_cost_ex
        } else {
            0.0
        };
        for item in &batch.items {
            let eval = &item.eval;
            if eval.item_kind != "waystone" || eval.verdict.eq_ignore_ascii_case("BRICK") {
                continue;
            }
            let tier = if eval.tier > 0 { eval.tier } else { 1 };
            let cost_ex = rt
                .price_cache
                .read()
                .ok()
                .and_then(|cache| {
                    lookup_currency_ex_sync(&cache, &eval.base_type)
                        .or_else(|| {
                            lookup_currency_ex_sync(&cache, &format!("Waystone (Tier {})", tier))
                        })
                        .or_else(|| lookup_currency_ex_sync(&cache, &eval.name))
                })
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(fallback_cost);
            let ws_name = if !eval.name.trim().is_empty() {
                eval.name.clone()
            } else {
                format!("Waystone (Tier {})", tier)
            };
            let mods_summary = format!(
                "T{} · {} · +{}% Drop · +{}% Pack · {}B/{}W",
                tier,
                eval.verdict,
                eval.waystone_drop_pct,
                eval.pack_size_pct,
                eval.brick_mods.len(),
                eval.warn_mods.len()
            );
            if let Ok(mut ledger) = rt.session_ledger.write() {
                ledger.record_waystone_inspect(ws_name, tier, cost_ex, mods_summary, now_ms);
                logged_any = true;
            }
        }
        if logged_any {
            rt.save_session_ledger();
        }
    }

    Json(
        serde_json::to_value(&batch)
            .unwrap_or_else(|_| json!({ "ok": false, "error": "serialization error" })),
    )
}

// =========================================================================
// OMEN v7.0 — ZERO-SCRAPE MAP-RUN PROFIT & ROI TRACKER (/api/roi/*)
// =========================================================================

fn infer_drop_category(item_name: &str, explicit_cat: Option<&str>) -> String {
    if let Some(c) = explicit_cat.map(str::trim).filter(|s| !s.is_empty()) {
        return c.to_ascii_lowercase();
    }
    let lo = item_name.trim().to_ascii_lowercase();
    if lo.contains("soul core") {
        "soul_core".to_string()
    } else if lo.contains("rune") || lo.contains("idol") {
        "rune".to_string()
    } else if lo.contains("omen") {
        "omen".to_string()
    } else if lo.contains("essence") {
        "essence".to_string()
    } else if lo.contains("distilled") || lo.contains("liquid") {
        "emotion".to_string()
    } else if lo.contains("fragment")
        || lo.contains("splinter")
        || lo.contains("simulacrum")
        || lo.contains("breachstone")
        || lo.contains("logbook")
        || lo.contains("tablet")
        || lo.contains("waystone")
    {
        "fragment".to_string()
    } else if lo.contains("orb") || lo.contains("mirror") || lo.contains("shard") {
        "currency".to_string()
    } else {
        "other".to_string()
    }
}

fn current_divine_price_sync(rt: &AppRuntime) -> f64 {
    rt.price_cache
        .read()
        .ok()
        .map(|c| c.divine_price)
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(300.0)
}

pub(super) fn resolve_drop_unit_ex(
    rt: &AppRuntime,
    item_name: &str,
    qty: u32,
    unit_ex_opt: Option<f64>,
    total_ex_opt: Option<f64>,
) -> f64 {
    // When qty > 1 and caller supplied a positive total_ex (e.g. 300 splinters = 1.20 Ex),
    // derive exact unrounded unit_ex = total_ex / qty so fractional-Exalt stacks never drift.
    if qty > 1 {
        if let Some(t) = total_ex_opt {
            if t.is_finite() && t > 0.0 {
                let derived = t / (qty as f64);
                if derived.is_finite() && derived > 0.0 {
                    return derived;
                }
            }
        }
    }
    if let Some(u) = unit_ex_opt {
        if u.is_finite() && u > 0.0 {
            return u;
        }
    }
    if let Some(t) = total_ex_opt {
        if t.is_finite() && t > 0.0 {
            let derived = t / (qty.max(1) as f64);
            if derived.is_finite() && derived >= 0.0 {
                return derived;
            }
        }
    }
    if let Ok(cache) = rt.price_cache.read() {
        if let Some(px) = lookup_currency_ex_sync(&cache, item_name) {
            if px.is_finite() && px >= 0.0 {
                return px;
            }
        }
        if item_name.eq_ignore_ascii_case("exalted orb") {
            return 1.0;
        }
        if item_name.eq_ignore_ascii_case("divine orb") {
            return if cache.divine_price.is_finite() && cache.divine_price > 0.0 {
                cache.divine_price
            } else {
                300.0
            };
        }
    }
    0.0
}

pub(super) async fn api_roi_session(State(rt): State<SharedRuntime>) -> Json<Value> {
    let divine_price = current_divine_price_sync(&rt);
    let default_map_cost_ex = rt
        .config
        .read()
        .map(|c| c.default_map_cost_ex)
        .unwrap_or(2.0);
    let summary = rt
        .session_ledger
        .read()
        .map(|l| l.compute_summary(divine_price, AppRuntime::now_ms()))
        .unwrap_or_else(|_| {
            crate::roi_tracker::SessionLedger::default()
                .compute_summary(divine_price, AppRuntime::now_ms())
        });

    let mut val = serde_json::to_value(&summary).unwrap_or_else(|_| json!({}));
    if let Some(obj) = val.as_object_mut() {
        obj.insert("ok".to_string(), json!(true));
        obj.insert("defaultMapCostEx".to_string(), json!(default_map_cost_ex));
    }
    Json(val)
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct RoiLogDropBody {
    #[serde(default)]
    item_name: String,
    #[serde(default)]
    qty: Option<u32>,
    #[serde(default)]
    unit_ex: Option<f64>,
    #[serde(default)]
    total_ex: Option<f64>,
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    source: Option<String>,
}

pub(super) async fn api_roi_log_drop(
    State(rt): State<SharedRuntime>,
    Json(body): Json<RoiLogDropBody>,
) -> Json<Value> {
    let item_name = body.item_name.trim().to_string();
    if item_name.is_empty() {
        return Json(json!({ "ok": false, "error": "Missing itemName" }));
    }
    let qty = body.qty.unwrap_or(1).max(1);
    let unit_ex = resolve_drop_unit_ex(&rt, &item_name, qty, body.unit_ex, body.total_ex);
    let category = infer_drop_category(&item_name, body.category.as_deref());
    let source = body
        .source
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("manual")
        .to_string();

    let divine_price = current_divine_price_sync(&rt);
    let now_ms = AppRuntime::now_ms();
    let (drop_rec, summary) = {
        let mut ledger = rt.session_ledger.write().unwrap();
        let rec = ledger.log_drop(item_name, qty, unit_ex, category, source, now_ms);
        let sum = ledger.compute_summary(divine_price, now_ms);
        (rec, sum)
    };
    rt.save_session_ledger();

    Json(json!({
        "ok": true,
        "drop": drop_rec,
        "summary": summary
    }))
}

pub(super) async fn api_roi_delete_drop(
    State(rt): State<SharedRuntime>,
    Path(id): Path<u64>,
) -> Json<Value> {
    let divine_price = current_divine_price_sync(&rt);
    let now_ms = AppRuntime::now_ms();
    let (removed, summary) = {
        let mut ledger = rt.session_ledger.write().unwrap();
        let rem = ledger.delete_drop(id);
        let sum = ledger.compute_summary(divine_price, now_ms);
        (rem, sum)
    };
    if removed {
        rt.save_session_ledger();
    }

    Json(json!({
        "ok": true,
        "removed": removed,
        "summary": summary
    }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct RoiMapCostBody {
    #[serde(default)]
    run_id: Option<u64>,
    #[serde(default)]
    cost_ex: f64,
    #[serde(default)]
    set_default: bool,
}

pub(super) async fn api_roi_map_cost(
    State(rt): State<SharedRuntime>,
    Json(body): Json<RoiMapCostBody>,
) -> Json<Value> {
    if !body.cost_ex.is_finite() || body.cost_ex < 0.0 {
        return Json(json!({ "ok": false, "error": "costEx must be a finite number >= 0" }));
    }
    let clean_cost = (body.cost_ex * 100.0).round() / 100.0;

    if body.set_default {
        if let Ok(mut cfg) = rt.config.write() {
            cfg.default_map_cost_ex = clean_cost;
        }
        rt.save_config();
    }

    let divine_price = current_divine_price_sync(&rt);
    let now_ms = AppRuntime::now_ms();
    let (updated, summary) = {
        let mut ledger = rt.session_ledger.write().unwrap();
        let upd = if body.run_id.is_some() || !body.set_default {
            ledger.set_run_cost(body.run_id, clean_cost)
        } else {
            false
        };
        let sum = ledger.compute_summary(divine_price, now_ms);
        (upd, sum)
    };
    if updated {
        rt.save_session_ledger();
    }

    let default_map_cost_ex = rt
        .config
        .read()
        .map(|c| c.default_map_cost_ex)
        .unwrap_or(clean_cost);

    Json(json!({
        "ok": true,
        "updated": updated,
        "defaultMapCostEx": default_map_cost_ex,
        "summary": summary
    }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct RoiDumpStageBody {
    #[serde(default)]
    action: String,
    #[serde(default)]
    key: Option<String>,
    #[serde(default)]
    item_name: Option<String>,
    #[serde(default)]
    qty: Option<u32>,
    #[serde(default)]
    unit_ex: Option<f64>,
    #[serde(default)]
    category: Option<String>,
}

pub(super) async fn api_roi_dump_stage(
    State(rt): State<SharedRuntime>,
    Json(body): Json<RoiDumpStageBody>,
) -> Json<Value> {
    let action = body.action.trim().to_ascii_lowercase();
    let divine_price = current_divine_price_sync(&rt);
    let now_ms = AppRuntime::now_ms();

    match action.as_str() {
        "add" => {
            let item_name = body
                .item_name
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .to_string();
            if item_name.is_empty() {
                return Json(json!({ "ok": false, "error": "Missing itemName for dump-stage add" }));
            }
            let qty = body.qty.unwrap_or(1).max(1);
            let unit_ex = resolve_drop_unit_ex(&rt, &item_name, qty, body.unit_ex, None);
            let category = infer_drop_category(&item_name, body.category.as_deref());
            let key = body
                .key
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .unwrap_or_else(|| format!("{}|{}|{}", item_name.to_ascii_lowercase(), qty, now_ms));

            let (added, summary) = {
                let mut ledger = rt.session_ledger.write().unwrap();
                let a = ledger.stage_dump_item(key, item_name, qty, unit_ex, category, now_ms);
                let sum = ledger.compute_summary(divine_price, now_ms);
                (a, sum)
            };
            if added {
                rt.save_session_ledger();
            }
            Json(json!({
                "ok": true,
                "action": "add",
                "added": added,
                "summary": summary
            }))
        }
        "commit" => {
            let (committed, summary) = {
                let mut ledger = rt.session_ledger.write().unwrap();
                let c = ledger.commit_dump_stage(now_ms);
                let sum = ledger.compute_summary(divine_price, now_ms);
                (c, sum)
            };
            rt.save_session_ledger();
            Json(json!({
                "ok": true,
                "action": "commit",
                "committedCount": committed.len(),
                "committed": committed,
                "summary": summary
            }))
        }
        "clear" => {
            let summary = {
                let mut ledger = rt.session_ledger.write().unwrap();
                ledger.clear_dump_stage();
                ledger.compute_summary(divine_price, now_ms)
            };
            rt.save_session_ledger();
            Json(json!({
                "ok": true,
                "action": "clear",
                "summary": summary
            }))
        }
        _ => Json(json!({
            "ok": false,
            "error": "Unsupported dump-stage action (expected 'add', 'commit', or 'clear')"
        })),
    }
}

pub(super) async fn api_roi_reset_session(State(rt): State<SharedRuntime>) -> Json<Value> {
    let divine_price = current_divine_price_sync(&rt);
    let summary = {
        let mut ledger = rt.session_ledger.write().unwrap();
        ledger.reset_session();
        ledger.compute_summary(divine_price, AppRuntime::now_ms())
    };
    if let Ok(mut ctx) = rt.parser_ctx.lock() {
        ctx.active_combat_accum_sec = 0;
        ctx.active_combat_deaths = 0;
        ctx.instance_resumed_at = chrono::Utc::now();
        if ctx.active_combat_paused {
            ctx.active_combat_tile_hash.clear();
        }
    }
    rt.save_session_ledger();

    Json(json!({
        "ok": true,
        "summary": summary
    }))
}

// =========================================================================
// OMEN v7.0 — PORTABLE COMMUNITY GUIDE PACKS (/api/guides/*)
// =========================================================================

pub(super) async fn api_guides_list(State(rt): State<SharedRuntime>) -> Json<Value> {
    let guides_dir = crate::paths::guides_dir(&rt.paths);
    let guides = GuideRegistry::load_all(&guides_dir);
    let active_guide_id = rt.config.read().ok().and_then(|c| c.active_guide_id.clone());
    Json(json!({
        "ok": true,
        "activeGuideId": active_guide_id,
        "guides": guides
    }))
}

fn guide_target_skills_and_bundle(
    guide: Option<&GuidePack>,
) -> (Vec<PobImportedSkillGroup>, Value) {
    let Some(g) = guide else {
        return (Vec::new(), Value::Null);
    };
    if g.pob_share_code.trim().is_empty() {
        return (Vec::new(), Value::Null);
    }
    let bundle = crate::pob::extract_target_bundle_from_share_code_sync(&g.pob_share_code);
    if bundle.is_null() {
        return (Vec::new(), Value::Null);
    }
    let skills = bundle
        .get("skills")
        .and_then(|v| serde_json::from_value::<Vec<PobImportedSkillGroup>>(v.clone()).ok())
        .unwrap_or_default();
    (skills, bundle)
}

pub(super) async fn api_guides_active(State(rt): State<SharedRuntime>) -> Json<Value> {
    let active_guide_id = rt.config.read().ok().and_then(|c| c.active_guide_id.clone());
    let guide = rt.active_guide_clone();
    let (target_skills, target_bundle) = guide_target_skills_and_bundle(guide.as_ref());
    Json(json!({
        "ok": true,
        "activeGuideId": active_guide_id,
        "guide": guide,
        "targetSkills": target_skills,
        "targetBundle": target_bundle
    }))
}

pub(super) async fn api_guides_import(
    State(rt): State<SharedRuntime>,
    Json(body): Json<Value>,
) -> Json<Value> {
    let (raw_bytes, select) = if let Some(raw_str) = body.get("json").and_then(|v| v.as_str()) {
        (
            raw_str.as_bytes().to_vec(),
            body.get("select").and_then(|v| v.as_bool()).unwrap_or(false),
        )
    } else if let Some(g_obj) = body.get("guide").filter(|v| v.is_object()) {
        (
            serde_json::to_vec(g_obj).unwrap_or_default(),
            body.get("select").and_then(|v| v.as_bool()).unwrap_or(false),
        )
    } else if body.is_object() {
        (serde_json::to_vec(&body).unwrap_or_default(), false)
    } else {
        return Json(json!({ "ok": false, "error": "Expected guide JSON payload" }));
    };

    let guides_dir = crate::paths::guides_dir(&rt.paths);
    let guide = match GuideRegistry::import_guide_json(&raw_bytes, &guides_dir) {
        Ok(g) => g,
        Err(err) => return Json(json!({ "ok": false, "error": err })),
    };

    if select {
        let new_profile = if guide.id == BUNDLED_ARC_GUIDE_ID {
            "arc_v2_merc".to_string()
        } else {
            format!("guide:{}", guide.id)
        };
        if let Ok(mut cfg) = rt.config.write() {
            cfg.active_guide_id = Some(guide.id.clone());
            cfg.active_profile = Some(new_profile.clone());
        }
        rt.save_config();
        rt.reload_active_guide();
        if let Ok(mut tc) = rt.tree_atlas_cache.write() {
            *tc = None;
        }
        let rev = rt.bump_state_rev();
        if rt.pob_engine.status().ready {
            let rt_bg = rt.clone();
            let _ = tokio::task::spawn_blocking(move || sync_live_to_pob(&rt_bg, true)).await;
        }
        let (target_skills, target_bundle) = guide_target_skills_and_bundle(Some(&guide));
        return Json(json!({
            "ok": true,
            "selected": true,
            "activeGuideId": guide.id,
            "activeProfile": new_profile,
            "guide": guide,
            "targetSkills": target_skills,
            "targetBundle": target_bundle,
            "stateRev": rev
        }));
    }

    Json(json!({
        "ok": true,
        "selected": false,
        "guide": guide
    }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct GuideSelectBody {
    #[serde(default)]
    id: Option<String>,
}

pub(super) async fn api_guides_select(
    State(rt): State<SharedRuntime>,
    Json(body): Json<GuideSelectBody>,
) -> Json<Value> {
    let cleaned_id = body
        .id
        .as_deref()
        .map(str::trim)
        .filter(|s| {
            !s.is_empty()
                && !s.eq_ignore_ascii_case("none")
                && !s.eq_ignore_ascii_case("freeform")
        })
        .map(String::from);

    if let Some(ref gid) = cleaned_id {
        let guides_dir = crate::paths::guides_dir(&rt.paths);
        if GuideRegistry::load_by_id(gid, &guides_dir).is_none() {
            return Json(json!({
                "ok": false,
                "error": format!("Guide pack '{}' not found", gid)
            }));
        }
    }

    let new_profile = match cleaned_id.as_deref() {
        Some(id) if id == BUNDLED_ARC_GUIDE_ID => "arc_v2_merc".to_string(),
        Some(other) => format!("guide:{}", other),
        None => "freeform".to_string(),
    };

    if let Ok(mut cfg) = rt.config.write() {
        cfg.active_guide_id = cleaned_id.clone();
        cfg.active_profile = Some(new_profile.clone());
    }
    rt.save_config();
    rt.reload_active_guide();
    if let Ok(mut tc) = rt.tree_atlas_cache.write() {
        *tc = None;
    }
    let rev = rt.bump_state_rev();

    if rt.pob_engine.status().ready {
        let rt_bg = rt.clone();
        let _ = tokio::task::spawn_blocking(move || sync_live_to_pob(&rt_bg, true)).await;
    }

    let guide = rt.active_guide_clone();
    let (target_skills, target_bundle) = guide_target_skills_and_bundle(guide.as_ref());
    Json(json!({
        "ok": true,
        "activeGuideId": cleaned_id,
        "activeProfile": new_profile,
        "guide": guide,
        "targetSkills": target_skills,
        "targetBundle": target_bundle,
        "stateRev": rev
    }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct GuideExportBody {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    source_url: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    tags: Option<Vec<String>>,
}

pub(super) async fn api_guides_export(
    State(rt): State<SharedRuntime>,
    raw_body: axum::body::Bytes,
) -> Json<Value> {
    let body: GuideExportBody = if raw_body.iter().all(|b| b.is_ascii_whitespace()) {
        GuideExportBody::default()
    } else {
        serde_json::from_slice(&raw_body).unwrap_or_default()
    };

    let sheet_opt = rt
        .pob_engine
        .cached_sheet()
        .or_else(|| rt.live.read().ok().and_then(|l| l.pob_calc.clone()));

    let (base_class, ascendancy, level, active_skills, passive_ids, passive_node_ids, mut tags, mut notes, imported_code) = {
        let live = rt.live.read().unwrap();
        let cls = sheet_opt
            .as_ref()
            .map(|s| s.class_name.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| live.character.class.clone());
        let asc = sheet_opt
            .as_ref()
            .map(|s| s.ascendancy_name.clone())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                live.pob_import.as_ref().and_then(|v| {
                    v.get("ascendClassName")
                        .and_then(|a| a.as_str())
                        .filter(|s| !s.trim().is_empty())
                        .or_else(|| {
                            v.get("ascendancyName")
                                .and_then(|a| a.as_str())
                                .filter(|s| !s.trim().is_empty())
                        })
                        .map(String::from)
                })
            })
            .unwrap_or_default();
        let lvl = live.character.level.max(1);

        let mut skills: Vec<String> = Vec::new();
        if let Some(ref sh) = sheet_opt {
            for grp in &sh.skills {
                if !grp.enabled {
                    continue;
                }
                let nm = if !grp.label.trim().is_empty() {
                    grp.label.trim().to_string()
                } else {
                    grp.gems
                        .first()
                        .map(|g| g.name.trim().to_string())
                        .unwrap_or_default()
                };
                if !nm.is_empty() && !skills.iter().any(|s| s.eq_ignore_ascii_case(&nm)) {
                    skills.push(nm);
                }
            }
        } else if let Some(ref csk) = live.custom_skills {
            for grp in csk {
                if !grp.enabled {
                    continue;
                }
                if let Some(gm) = grp.gems.first() {
                    let nm = gm.name.trim().to_string();
                    if !nm.is_empty() && !skills.iter().any(|s| s.eq_ignore_ascii_case(&nm)) {
                        skills.push(nm);
                    }
                }
            }
        }

        let mut p_str_ids: Vec<String> = Vec::new();
        let mut p_num_ids: Vec<u32> = Vec::new();
        let mut seen_num = std::collections::HashSet::new();
        let mut seen_str = std::collections::HashSet::new();

        for raw_id in &live.character.allocated_node_ids {
            let trimmed = raw_id.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(nid) = trimmed.parse::<u32>() {
                if seen_num.insert(nid) {
                    p_num_ids.push(nid);
                }
            } else if seen_str.insert(trimmed.to_string()) {
                p_str_ids.push(trimmed.to_string());
            }
        }

        if let Some(ref imp) = live.pob_import {
            if let Some(nodes_arr) = imp.get("nodes").and_then(|v| v.as_array()) {
                for nv in nodes_arr {
                    if let Some(n) = nv.as_u64().and_then(|x| u32::try_from(x).ok()) {
                        if seen_num.insert(n) {
                            p_num_ids.push(n);
                        }
                    } else if let Some(s) = nv.as_str() {
                        if let Ok(n) = s.trim().parse::<u32>() {
                            if seen_num.insert(n) {
                                p_num_ids.push(n);
                            }
                        }
                    }
                }
            }
        }

        let mut inferred_tags = Vec::new();
        if let Some(wep) = sheet_opt
            .as_ref()
            .and_then(|s| s.equipped_slots.get("Weapon 1"))
            .map(|sl| sl.item_type.trim().to_string())
            .filter(|s| !s.is_empty())
        {
            inferred_tags.push(wep);
        }
        if !asc.trim().is_empty() {
            inferred_tags.push(asc.clone());
        } else if !cls.trim().is_empty() {
            inferred_tags.push(cls.clone());
        }

        let gear_slots: Vec<String> = live.equipped_gear.keys().cloned().collect();
        let default_notes = if !gear_slots.is_empty() {
            format!(
                "Exported from live Lv {} {} ({} equipped gear slots).",
                lvl,
                if asc.is_empty() { &cls } else { &asc },
                gear_slots.len()
            )
        } else {
            String::new()
        };

        let imp_code = live
            .pob_import
            .as_ref()
            .and_then(|v| v.get("code").and_then(|c| c.as_str()))
            .unwrap_or("")
            .to_string();

        (
            cls,
            asc,
            lvl,
            skills,
            p_str_ids,
            p_num_ids,
            inferred_tags,
            default_notes,
            imp_code,
        )
    };

    if let Some(user_tags) = body.tags {
        let clean: Vec<String> = user_tags
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .take(10)
            .collect();
        if !clean.is_empty() {
            tags = clean;
        }
    }
    if let Some(user_notes) = body.notes.filter(|s| !s.trim().is_empty()) {
        notes = user_notes;
    }

    let pob_share_code = if rt.pob_engine.status().ready {
        let eng = rt.pob_engine.clone();
        tokio::task::spawn_blocking(move || eng.export_build(true, Duration::from_secs(4)))
            .await
            .ok()
            .and_then(|r| r.ok())
            .and_then(|exp| exp.share_code)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(imported_code)
    } else {
        imported_code
    };

    let input = StarterGuideExportInput {
        id: body.id.unwrap_or_default(),
        name: body.name.unwrap_or_default(),
        author: body.author.unwrap_or_default(),
        base_class,
        ascendancy,
        level,
        tags,
        source_url: body.source_url.unwrap_or_default(),
        pob_share_code,
        description: body.description.unwrap_or_default(),
        active_skills,
        passive_ids,
        passive_node_ids,
        notes,
    };

    match GuideRegistry::export_starter_guide(input) {
        Ok(guide) => {
            let filename = format!("{}.guide.json", guide.id);
            Json(json!({
                "ok": true,
                "filename": filename,
                "guide": guide
            }))
        }
        Err(err) => Json(json!({ "ok": false, "error": err })),
    }
}

pub(super) async fn api_guides_delete(
    State(rt): State<SharedRuntime>,
    Path(id): Path<String>,
) -> Json<Value> {
    let guides_dir = crate::paths::guides_dir(&rt.paths);
    if let Err(err) = GuideRegistry::delete_user_guide(&id, &guides_dir) {
        return Json(json!({ "ok": false, "error": err }));
    }

    let mut was_active = false;
    if let Ok(mut cfg) = rt.config.write() {
        if cfg.active_guide_id.as_deref() == Some(id.as_str()) {
            cfg.active_guide_id = None;
            if cfg.active_profile.as_deref() == Some(format!("guide:{}", id).as_str()) {
                cfg.active_profile = Some("freeform".to_string());
            }
            was_active = true;
        }
    }
    let state_rev = if was_active {
        rt.save_config();
        rt.reload_active_guide();
        if let Ok(mut tc) = rt.tree_atlas_cache.write() {
            *tc = None;
        }
        rt.bump_state_rev()
    } else {
        rt.current_state_rev()
    };

    Json(json!({
        "ok": true,
        "deletedId": id,
        "wasActive": was_active,
        "stateRev": state_rev
    }))
}

// =========================================================================
// OMEN v7.0 — SAFE 1-KEY CHAT QOL MACROS (/api/macros/*)
// =========================================================================

pub(super) async fn api_macros_get(State(rt): State<SharedRuntime>) -> Json<Value> {
    let macros = rt
        .config
        .read()
        .map(|c| c.chat_macros.clone())
        .unwrap_or_else(|_| chat_macros::default_chat_macros());
    Json(json!({
        "ok": true,
        "macros": macros,
        "maxMacros": chat_macros::MAX_CHAT_MACROS,
        "cooldownMs": chat_macros::MACRO_COOLDOWN_MS
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct MacrosPostBody {
    macros: Vec<chat_macros::ChatMacroSlot>,
}

pub(super) async fn api_macros_post(
    State(rt): State<SharedRuntime>,
    Json(body): Json<MacrosPostBody>,
) -> Json<Value> {
    let bindings = match chat_macros::validate_macro_list(&body.macros) {
        Ok(b) => b,
        Err(err) => return Json(json!({ "ok": false, "error": err })),
    };

    if let Ok(mut cfg) = rt.config.write() {
        cfg.chat_macros = body.macros.clone();
    }
    rt.save_config();
    rt.sync_macro_registry_from_config();

    Json(json!({
        "ok": true,
        "macros": body.macros,
        "activeBindings": bindings.len()
    }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct MacroTriggerBody {
    #[serde(default)]
    slot_index: Option<usize>,
    #[serde(default)]
    id: Option<String>,
}

pub(super) async fn api_macros_trigger(
    State(rt): State<SharedRuntime>,
    Json(body): Json<MacroTriggerBody>,
) -> Json<Value> {
    let idx = if let Some(i) = body.slot_index {
        i
    } else if let Some(ref target_id) = body.id {
        let needle = target_id.trim();
        let found = rt.config.read().ok().and_then(|c| {
            c.chat_macros
                .iter()
                .position(|m| m.id.eq_ignore_ascii_case(needle))
        });
        match found {
            Some(i) => i,
            None => {
                return Json(json!({
                    "ok": false,
                    "error": format!("Chat macro '{}' not found", needle)
                }));
            }
        }
    } else {
        return Json(json!({ "ok": false, "error": "Missing slotIndex or id" }));
    };

    let rt_bg = rt.clone();
    let res = tokio::task::spawn_blocking(move || rt_bg.trigger_chat_macro(idx))
        .await
        .map_err(|e| format!("spawn_blocking error: {e}"))
        .and_then(|r| r);

    match res {
        Ok(sent) => Json(json!({ "ok": true, "slotIndex": idx, "sent": sent })),
        Err(err) => Json(json!({ "ok": false, "slotIndex": idx, "error": err })),
    }
}
