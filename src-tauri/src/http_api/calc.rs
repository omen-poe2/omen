use super::current_league;
use super::gear_skills::{parse_item_header_meta, strip_unusable_warning};
use super::trade::is_market_fit_ok;
use crate::pob_engine::trade2::{
    build_default_price_check_selection, build_rare_price_check_query_with_options,
    compute_unlock_steps_for_candidate, diagnose_build_issues_with_gear, evaluate_candidate_fixes,
    is_elemental_resist_mod, Trade2PriceCheckOptions, UnlockStep,
};
use crate::pob_engine::{
    build_character_input_from_live, build_equipment_filter_defaults, build_pseudo_mods_for_item,
    build_rare_price_check_query, build_shopper_trade2_query, enrich_unique_recommendations,
    fetch_live_trade2_listings, fetch_upgrade_candidates_for_query, format_pob_weakness_note,
    match_item_mods_to_trade2, sync_live_to_pob, CraftActionEv, PobAnointRankRequest,
    PobAnointRankResult, PobBatchCompareRequest, PobBatchItemInput, PobCombatConfig,
    PobCraftAnalysisRequest, PobCraftAnalysisResult, PobCraftPreviewRequest,
    PobItemCompareRequest, PobMultiCompareItemInput, PobMultiCompareRequest, PobNodePowerRequest,
    PobRuneAdvisorRequest, PobRuneAdvisorResult, PobSlotWeightsRequest, PobUniqueAdvisorRequest,
    Trade2QueryOptions, Trade2StatCatalog,
};
use crate::pricing::{
    build_trade2_url, canonical_emotion_display_name, ensure_price_cache,
    lookup_currency_ex_sync, lookup_item_price,
};
use crate::state::{AppRuntime, PriceHistoryEntry, SharedRuntime};
use axum::extract::{Query, State};
use axum::Json;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

// =========================================================================
// EMBEDDED PATH OF BUILDING 2 CALCULATION & TRADE 2 ENDPOINTS (/api/calc/*)
// =========================================================================

pub(super) async fn api_calc_status(State(rt): State<SharedRuntime>) -> Json<Value> {
    let st = rt.pob_engine.status();
    let has_sheet = rt.pob_engine.cached_sheet().is_some()
        || rt
            .live
            .read()
            .ok()
            .map(|l| l.pob_calc.is_some())
            .unwrap_or(false);
    let trade_stat_count = tokio::task::spawn_blocking(|| Trade2StatCatalog::global().total_entries)
        .await
        .unwrap_or(0);

    Json(json!({
        "ok": true,
        "ready": st.ready,
        "booting": st.booting,
        "error": st.error,
        "bootMs": st.boot_ms,
        "pobCommit": st.pob_commit,
        "treeVersion": st.tree_version,
        "stateHash": st.state_hash,
        "totalCalcs": st.total_calcs,
        "compareCacheEntries": st.compare_cache_entries,
        "lastCalcMs": st.last_calc_ms,
        "reloadGen": st.reload_gen,
        "usingUserOverride": st.using_user_override,
        "tradeStatCount": trade_stat_count,
        "hasSheet": has_sheet
    }))
}

pub(super) async fn api_calc_character(State(rt): State<SharedRuntime>) -> Json<Value> {
    let st = rt.pob_engine.status();
    if !st.ready {
        let fallback_sheet = rt.live.read().ok().and_then(|l| l.pob_calc.clone());
        let weakness = fallback_sheet
            .as_ref()
            .map(format_pob_weakness_note)
            .unwrap_or_default();
        return Json(json!({
            "ok": fallback_sheet.is_some(),
            "ready": false,
            "booting": st.booting,
            "error": st.error,
            "sheet": fallback_sheet,
            "weaknessNote": weakness,
            "engineStatus": st
        }));
    }

    let rt_bg = rt.clone();
    let sheet_res = tokio::task::spawn_blocking(move || sync_live_to_pob(&rt_bg, false))
        .await
        .map_err(|e| format!("spawn_blocking join error: {e}"))
        .and_then(|r| r);

    match sheet_res {
        Ok(sheet) => {
            let weakness = format_pob_weakness_note(&sheet);
            let st_now = rt.pob_engine.status();
            Json(json!({
                "ok": true,
                "ready": true,
                "booting": false,
                "sheet": sheet,
                "weaknessNote": weakness,
                "config": sheet.config,
                "engineStatus": st_now
            }))
        }
        Err(err) => Json(json!({
            "ok": false,
            "ready": st.ready,
            "booting": st.booting,
            "error": err,
            "engineStatus": st
        })),
    }
}

pub(super) async fn api_calc_sync(State(rt): State<SharedRuntime>) -> Json<Value> {
    let st = rt.pob_engine.status();
    if !st.ready {
        return Json(json!({
            "ok": false,
            "ready": false,
            "booting": st.booting,
            "error": st.error.unwrap_or_else(|| "PoB2 engine is still booting".to_string())
        }));
    }
    let rt_bg = rt.clone();
    let res = tokio::task::spawn_blocking(move || sync_live_to_pob(&rt_bg, true))
        .await
        .map_err(|e| format!("spawn_blocking join error: {e}"))
        .and_then(|r| r);

    match res {
        Ok(sheet) => {
            let weakness = format_pob_weakness_note(&sheet);
            Json(json!({
                "ok": true,
                "ready": true,
                "sheet": sheet,
                "weaknessNote": weakness
            }))
        }
        Err(err) => Json(json!({ "ok": false, "ready": true, "error": err })),
    }
}

pub(super) async fn api_calc_config(State(rt): State<SharedRuntime>, Json(body): Json<Value>) -> Json<Value> {
    let reset = body.get("reset").and_then(|v| v.as_bool()).unwrap_or(false);

    if reset {
        if let Ok(mut cfg) = rt.pob_config.write() {
            *cfg = None;
        }
        if let Ok(mut live) = rt.live.write() {
            live.pob_config = None;
        }
    } else {
        // Start from current user override, or seed cleanly from live computed config WITHOUT
        // freezing derived quest custom_mods or current-zone enemy_level into permanent overrides (M2!)
        let mut next_cfg: PobCombatConfig = match rt.pob_config.read().ok().and_then(|g| g.clone()) {
            Some(existing) => existing,
            None => {
                let mut base = rt
                    .live
                    .read()
                    .ok()
                    .and_then(|l| {
                        l.pob_calc
                            .as_ref()
                            .map(|s| s.config.clone())
                            .or_else(|| Some(build_character_input_from_live(&l, None, None).config))
                    })
                    .unwrap_or_default();
                base.custom_mods.clear();
                base.imported_config_inputs.clear();
                base.enemy_level = None;
                base
            }
        };

        if let Some(auto_rp) = body.get("autoResistancePenalty").and_then(|v| v.as_bool()) {
            next_cfg.auto_resistance_penalty = auto_rp;
        }
        if let Some(rp) = body.get("resistancePenalty").and_then(|v| v.as_i64()) {
            next_cfg.resistance_penalty = rp.clamp(-60, 0) as i32;
            if body.get("autoResistancePenalty").is_none() {
                next_cfg.auto_resistance_penalty = false;
            }
        }
        if let Some(boss) = body.get("enemyIsBoss").and_then(|v| v.as_str()) {
            let valid = match boss {
                "None" | "Boss" | "Pinnacle" | "Uber" => boss,
                _ => "None",
            };
            next_cfg.enemy_is_boss = valid.to_string();
        }
        if let Some(v) = body.get("enemyLevel") {
            if v.is_null() {
                next_cfg.enemy_level = None;
            } else if let Some(n) = v.as_u64() {
                next_cfg.enemy_level = if n > 0 { Some(n.clamp(1, 100) as u32) } else { None };
            }
        }
        if let Some(dist) = body.get("enemyDistance").and_then(|v| v.as_u64()) {
            next_cfg.enemy_distance = dist.clamp(0, 200) as u32;
        }
        if let Some(b) = body.get("fullMana").and_then(|v| v.as_bool()) {
            next_cfg.full_mana = b;
        }
        if let Some(b) = body.get("onslaught").and_then(|v| v.as_bool()) {
            next_cfg.onslaught = b;
        }
        if let Some(b) = body.get("leeching").and_then(|v| v.as_bool()) {
            next_cfg.leeching = b;
        }
        if let Some(b) = body.get("enemyShocked").and_then(|v| v.as_bool()) {
            next_cfg.enemy_shocked = b;
        }
        if let Some(b) = body.get("enemyBlinded").and_then(|v| v.as_bool()) {
            next_cfg.enemy_blinded = b;
        }
        if let Some(b) = body.get("moving").and_then(|v| v.as_bool()) {
            next_cfg.moving = b;
        }
        // Extended PoE 2 combat mechanics (v5.1)
        if let Some(b) = body.get("useFrenzyCharges").and_then(|v| v.as_bool()) {
            next_cfg.use_frenzy_charges = b;
        }
        if let Some(v) = body.get("frenzyCharges") {
            if v.is_null() {
                next_cfg.frenzy_charges = None;
            } else if let Some(n) = v.as_u64() {
                next_cfg.frenzy_charges = if n > 0 { Some(n.clamp(1, 15) as u32) } else { None };
            }
        }
        if let Some(b) = body.get("usePowerCharges").and_then(|v| v.as_bool()) {
            next_cfg.use_power_charges = b;
        }
        if let Some(v) = body.get("powerCharges") {
            if v.is_null() {
                next_cfg.power_charges = None;
            } else if let Some(n) = v.as_u64() {
                next_cfg.power_charges = if n > 0 { Some(n.clamp(1, 15) as u32) } else { None };
            }
        }
        if let Some(b) = body.get("useEnduranceCharges").and_then(|v| v.as_bool()) {
            next_cfg.use_endurance_charges = b;
        }
        if let Some(v) = body.get("enduranceCharges") {
            if v.is_null() {
                next_cfg.endurance_charges = None;
            } else if let Some(n) = v.as_u64() {
                next_cfg.endurance_charges = if n > 0 { Some(n.clamp(1, 15) as u32) } else { None };
            }
        }
        if let Some(v) = body.get("rage") {
            if v.is_null() {
                next_cfg.rage = None;
            } else if let Some(n) = v.as_u64() {
                next_cfg.rage = if n > 0 { Some(n.clamp(1, 100) as u32) } else { None };
            }
        }
        if let Some(v) = body.get("shockEffect") {
            if v.is_null() {
                next_cfg.shock_effect = None;
            } else if let Some(n) = v.as_u64() {
                next_cfg.shock_effect = if n > 0 { Some(n.clamp(1, 100) as u32) } else { None };
            }
        }
        if let Some(b) = body.get("enemyFireExposure").and_then(|v| v.as_bool()) {
            next_cfg.enemy_fire_exposure = b;
        }
        if let Some(b) = body.get("enemyColdExposure").and_then(|v| v.as_bool()) {
            next_cfg.enemy_cold_exposure = b;
        }
        if let Some(b) = body.get("enemyLightningExposure").and_then(|v| v.as_bool()) {
            next_cfg.enemy_lightning_exposure = b;
        }
        if let Some(b) = body.get("enemyArmourBroken").and_then(|v| v.as_bool()) {
            next_cfg.enemy_armour_broken = b;
        }
        if let Some(v) = body.get("tailwindStacks") {
            if v.is_null() {
                next_cfg.tailwind_stacks = None;
            } else if let Some(n) = v.as_u64() {
                next_cfg.tailwind_stacks = if n > 0 { Some(n.clamp(1, 10) as u32) } else { None };
            }
        }
        if let Some(b) = body.get("arcaneSurge").and_then(|v| v.as_bool()) {
            next_cfg.arcane_surge = b;
        }
        let mut edited_custom_mods = false;
        if let Some(cm_val) = body.get("customMods") {
            if let Some(arr) = cm_val.as_array() {
                edited_custom_mods = true;
                next_cfg.custom_mods = arr
                    .iter()
                    .filter_map(|v| v.as_str().map(|s| s.trim().chars().take(200).collect::<String>()))
                    .filter(|s| !s.is_empty())
                    .take(64)
                    .collect();
            } else if let Some(s) = cm_val.as_str() {
                edited_custom_mods = true;
                next_cfg.custom_mods = s
                    .lines()
                    .map(|l| l.trim().chars().take(200).collect::<String>())
                    .filter(|l| !l.is_empty())
                    .take(64)
                    .collect();
            }
        }

        if let Ok(mut cfg) = rt.pob_config.write() {
            *cfg = Some(next_cfg.clone());
        }
        if let Ok(mut live) = rt.live.write() {
            if edited_custom_mods {
                if let Some(imp_obj) = live.pob_import.as_mut().and_then(|v| v.as_object_mut()) {
                    if next_cfg.custom_mods.is_empty() {
                        imp_obj.remove("customMods");
                    } else {
                        imp_obj.insert(
                            "customMods".to_string(),
                            json!(next_cfg.custom_mods.join("\n")),
                        );
                    }
                }
            }
            live.pob_config = Some(next_cfg);
        }
    }

    if !rt.pob_engine.status().ready {
        rt.save_live_state(true);
        let cfg = rt.pob_config.read().ok().and_then(|g| g.clone());
        return Json(json!({ "ok": true, "ready": false, "config": cfg, "reset": reset }));
    }

    let rt_bg = rt.clone();
    let res = tokio::task::spawn_blocking(move || {
        let sheet = sync_live_to_pob(&rt_bg, true)?;
        rt_bg.save_live_state(true);
        Ok::<_, String>(sheet)
    })
    .await
    .map_err(|e| format!("spawn_blocking join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok(sheet) => {
            let weakness = format_pob_weakness_note(&sheet);
            Json(json!({
                "ok": true,
                "ready": true,
                "reset": reset,
                "sheet": sheet,
                "config": sheet.config,
                "weaknessNote": weakness
            }))
        }
        Err(err) => Json(json!({ "ok": false, "error": err })),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CalcCompareBody {
    #[serde(alias = "raw")]
    raw_text: String,
    #[serde(default)]
    slot_name: Option<String>,
    #[serde(default)]
    simulate_fair_sockets: Option<bool>,
    #[serde(default)]
    mirror_to_inspector: bool,
}

pub(super) async fn api_calc_compare(
    State(rt): State<SharedRuntime>,
    Json(body): Json<CalcCompareBody>,
) -> Json<Value> {
    let cleaned_raw = strip_unusable_warning(&body.raw_text);
    if cleaned_raw.trim().is_empty() {
        return Json(json!({ "ok": false, "error": "Empty item text" }));
    }
    let st = rt.pob_engine.status();
    if !st.ready {
        return Json(json!({
            "ok": false,
            "ready": false,
            "booting": st.booting,
            "error": st.error.unwrap_or_else(|| "PoB2 engine is still booting".to_string())
        }));
    }

    let league = current_league(&rt);
    let rt_bg = rt.clone();
    let league_bg = league.clone();
    let raw_for_price = cleaned_raw.clone();
    let mirror_to_inspector = body.mirror_to_inspector;
    let req = PobItemCompareRequest {
        raw_text: cleaned_raw,
        slot_name: body.slot_name,
        simulate_fair_sockets: body.simulate_fair_sockets.unwrap_or(true),
    };

    let equipped_gear_raw = rt
        .live
        .read()
        .ok()
        .map(|l| build_character_input_from_live(&l, None, None).equipped_gear)
        .unwrap_or_default();

    let calc_res = tokio::task::spawn_blocking(move || {
        // State-hash memoized (<1ms no-op when unchanged) so cleared imports or gear swaps never serve stale sheets (LOW-3)
        let sheet = sync_live_to_pob(&rt_bg, false)?;
        let cmp = rt_bg
            .pob_engine
            .compare_item(req, Duration::from_secs(12))?;
        let unlock_steps: Vec<UnlockStep> = if let Some(ref best) = cmp.best {
            let fit_ok = is_market_fit_ok(best, false);
            if !fit_ok || best.breaks_resist_cap || best.verdict.eq_ignore_ascii_case("BLOCKED") {
                compute_unlock_steps_for_candidate(
                    &sheet,
                    Some(&equipped_gear_raw),
                    &[best.slot_name.as_str()],
                    best,
                    &best.after_metrics,
                    fit_ok,
                    false,
                )
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };
        let (matched_mods, pseudo_mods, eq_defaults, default_trade_url, default_filter_count) =
            if let Some(ref parsed) = cmp.parsed_item {
                let matched = match_item_mods_to_trade2(parsed);
                let pseudos = build_pseudo_mods_for_item(parsed);
                let eq_defs = build_equipment_filter_defaults(parsed);
                let (selected, eq_filters_opt) =
                    build_default_price_check_selection(&matched, &pseudos, &eq_defs);
                let q = build_rare_price_check_query(
                    parsed,
                    &selected,
                    eq_filters_opt.as_ref(),
                    &league_bg,
                    false,
                );
                (matched, pseudos, eq_defs, q.url, q.filter_count)
            } else {
                (Vec::new(), Vec::new(), Vec::new(), String::new(), 0)
            };
        Ok::<_, String>((
            cmp,
            unlock_steps,
            matched_mods,
            pseudo_mods,
            eq_defaults,
            default_trade_url,
            default_filter_count,
        ))
    })
    .await
    .map_err(|e| format!("spawn_blocking join error: {e}"))
    .and_then(|r| r);

    match calc_res {
        Ok((cmp, unlock_steps, matched_mods, pseudo_mods, eq_defaults, default_trade_url, default_filter_count)) => {
            // Gate #5 C3: Always price non-equippable bulk items (Currency, Runes, Soul Cores, Omens,
            // Distilled Emotions, Tablets, Fragments) even when PoB2 returns parsed_item: None!
            let price = if let Some(ref p) = cmp.parsed_item {
                let lookup_name = if !p.title.is_empty() { &p.title } else { &p.name };
                lookup_item_price(&rt, lookup_name, &p.base_name, &p.rarity, &p.item_type).await
            } else {
                let mut item_class = "";
                let mut rarity = "";
                let mut header_lines: Vec<&str> = Vec::new();
                for ln in raw_for_price.lines() {
                    let t = ln.trim();
                    if t.starts_with("--------") {
                        break;
                    }
                    if let Some(rest) = t.strip_prefix("Item Class:") {
                        item_class = rest.trim();
                    } else if let Some(rest) = t.strip_prefix("Rarity:") {
                        rarity = rest.trim();
                    } else if !t.is_empty() {
                        header_lines.push(t);
                    }
                }
                let name = header_lines.first().copied().unwrap_or("");
                let base = header_lines.get(1).copied().unwrap_or(name);
                if !name.is_empty() {
                    lookup_item_price(&rt, name, base, rarity, item_class).await
                } else {
                    json!({ "found": false, "label": "Check Trade 2", "league": league })
                }
            };
            let resolved_trade_url = if default_trade_url.is_empty() {
                price["tradeUrl"].as_str().unwrap_or("").to_string()
            } else {
                default_trade_url
            };

            // Phase 0: Mirror Ctrl+D item cleanly into Tab 4 Inspector without mutating equipped_gear!
            if mirror_to_inspector {
                let best_slot = cmp.best_slot.clone().unwrap_or_default();
                let best_verdict = cmp
                    .best
                    .as_ref()
                    .map(|b| b.verdict.clone())
                    .unwrap_or_default();
                let best_dps_pct = cmp
                    .best
                    .as_ref()
                    .map(|b| b.clear_dps_pct)
                    .unwrap_or(0.0);
                let best_ehp_pct = cmp.best.as_ref().map(|b| b.ehp_pct).unwrap_or(0.0);

                let mirrored = if let Some(ref p) = cmp.parsed_item {
                    let display_name = if !p.title.is_empty()
                        && !p.base_name.is_empty()
                        && p.title != p.base_name
                    {
                        format!("{} {}", p.title, p.base_name)
                    } else if !p.name.is_empty() {
                        p.name.clone()
                    } else {
                        p.base_name.clone()
                    };
                    let headline = if !best_verdict.is_empty() {
                        format!(
                            "{} ({:+.1}% DPS / {:+.1}% eHP)",
                            best_verdict, best_dps_pct, best_ehp_pct
                        )
                    } else {
                        display_name.clone()
                    };
                    let detail = if !best_slot.is_empty() {
                        format!("Ctrl+D Inspector · {}", best_slot)
                    } else {
                        "Ctrl+D Inspector".to_string()
                    };
                    json!({
                        "displayName": display_name,
                        "name": if !p.title.is_empty() { &p.title } else { &p.name },
                        "base": p.base_name,
                        "itemClass": p.item_type,
                        "rarity": p.rarity,
                        "slot": best_slot,
                        "ilvl": p.item_level,
                        "totalDps": p.weapon.as_ref().map(|w| w.total_dps).unwrap_or(0.0),
                        "physDps": p.weapon.as_ref().map(|w| w.phys_dps).unwrap_or(0.0),
                        "eleDps": p.weapon.as_ref().map(|w| w.ele_dps).unwrap_or(0.0),
                        "aps": p.weapon.as_ref().map(|w| w.attack_rate).unwrap_or(0.0),
                        "headline": headline,
                        "detail": detail,
                        "raw": raw_for_price,
                        "verdict": best_verdict,
                        "clearDpsPct": best_dps_pct,
                        "ehpPct": best_ehp_pct,
                        "mirroredFromCtrlD": true,
                        "mirroredAt": Utc::now().to_rfc3339()
                    })
                } else {
                    let meta = parse_item_header_meta(&raw_for_price);
                    json!({
                        "displayName": meta.name,
                        "name": meta.name,
                        "base": meta.base,
                        "itemClass": meta.item_class,
                        "rarity": meta.rarity,
                        "slot": best_slot,
                        "ilvl": meta.item_level,
                        "headline": meta.name,
                        "detail": "Ctrl+D Inspector",
                        "raw": raw_for_price,
                        "mirroredFromCtrlD": true,
                        "mirroredAt": Utc::now().to_rfc3339()
                    })
                };

                if let Ok(mut live) = rt.live.write() {
                    live.last_evaluated_item = Some(mirrored);
                }
                rt.bump_state_rev();
                rt.save_live_state(false);
            }

            // Auto-record session price-check history entry (newest first, max 40)
            {
                let (h_name, h_base, h_rarity) = if let Some(ref p) = cmp.parsed_item {
                    let nm = if !p.title.is_empty() {
                        p.title.clone()
                    } else {
                        p.name.clone()
                    };
                    (nm, p.base_name.clone(), p.rarity.clone())
                } else {
                    let meta = parse_item_header_meta(&raw_for_price);
                    (meta.name, meta.base, meta.rarity)
                };
                if !h_name.trim().is_empty() || !h_base.trim().is_empty() {
                    let p_found = price.get("found").and_then(|v| v.as_bool()).unwrap_or(false);
                    let p_ex = if p_found {
                        price
                            .get("exalted")
                            .or_else(|| price.get("priceExalted"))
                            .and_then(|v| v.as_f64())
                            .filter(|v| v.is_finite() && *v > 0.0)
                    } else {
                        None
                    };
                    let p_disp = if p_found {
                        price
                            .get("label")
                            .and_then(|v| v.as_str())
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(String::from)
                    } else {
                        None
                    };
                    let p_icon = price
                        .get("iconUrl")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| s.starts_with("https://"))
                        .map(String::from);
                    let now_ms = AppRuntime::now_ms();
                    let fp = item_mod_fingerprint(&raw_for_price);
                    rt.record_price_history(PriceHistoryEntry {
                        id: format!("fp:{fp}:{now_ms}"),
                        ts_ms: now_ms,
                        name: h_name,
                        base_name: h_base,
                        rarity: h_rarity,
                        slot_name: cmp.best_slot.clone().unwrap_or_default(),
                        icon_url: p_icon,
                        verdict: cmp
                            .best
                            .as_ref()
                            .map(|b| b.verdict.clone())
                            .unwrap_or_default(),
                        clear_dps_pct: cmp
                            .best
                            .as_ref()
                            .map(|b| b.clear_dps_pct)
                            .unwrap_or(0.0),
                        ehp_pct: cmp.best.as_ref().map(|b| b.ehp_pct).unwrap_or(0.0),
                        fast_ex: p_ex,
                        fair_ex: p_ex,
                        high_ex: p_ex,
                        fair_display: p_disp,
                        confidence: p_ex.map(|_| "high".to_string()),
                        fair_tag: None,
                        trade_url: resolved_trade_url.clone(),
                        listing_count: 0,
                    });
                }
            }

            let ok = cmp.error.is_none();
            Json(json!({
                "ok": ok,
                "ready": true,
                "error": &cmp.error,
                "compare": cmp,
                "unlockSteps": unlock_steps,
                "matchedMods": matched_mods,
                "pseudoMods": pseudo_mods,
                "equipmentDefaults": eq_defaults,
                "defaultTradeUrl": resolved_trade_url,
                "defaultFilterCount": default_filter_count,
                "price": price,
                "league": league
            }))
        }
        Err(err) => Json(json!({ "ok": false, "ready": true, "error": err })),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CompareCartItemBody {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    slot_name: Option<String>,
    #[serde(alias = "raw")]
    raw_text: String,
    #[serde(default)]
    price_ex: Option<f64>,
    #[serde(default)]
    price_div: Option<f64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CompareCartBody {
    items: Vec<CompareCartItemBody>,
    #[serde(default)]
    fair_sockets: Option<bool>,
    #[serde(default)]
    auto_max_quality: Option<bool>,
}

/// Offline Virtual Multi-Slot Swap Cart simulation (`POST /api/calc/compare-cart`, v8.8.0):
/// Simulates up to 12 pinned gear slots simultaneously in ONE non-destructive PoB2 LuaJIT pass
/// and runs deterministic Build-Issue Diff + remaining 2-Step Unlock planning across unpinned slots.
pub(super) async fn api_calc_compare_cart(
    State(rt): State<SharedRuntime>,
    Json(body): Json<CompareCartBody>,
) -> Json<Value> {
    if body.items.is_empty() {
        return Json(json!({ "ok": false, "ready": true, "error": "Virtual Cart is empty" }));
    }
    let st = rt.pob_engine.status();
    if !st.ready {
        return Json(json!({
            "ok": false,
            "ready": false,
            "booting": st.booting,
            "error": st.error.unwrap_or_else(|| "PoB2 engine is still booting".to_string())
        }));
    }

    ensure_price_cache(&rt, false).await;
    let div_ex = rt
        .price_cache
        .read()
        .ok()
        .map(|c| {
            if c.divine_price.is_finite() && c.divine_price > 1.0 {
                c.divine_price
            } else {
                300.0
            }
        })
        .unwrap_or(300.0);

    let mut price_by_id: std::collections::HashMap<String, Option<f64>> =
        std::collections::HashMap::new();
    let mut multi_items = Vec::with_capacity(body.items.len().min(12));
    for item in body.items.into_iter().take(12) {
        let cleaned = strip_unusable_warning(&item.raw_text);
        if cleaned.trim().is_empty() {
            continue;
        }
        let eff_id = item
            .id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| (multi_items.len() + 1).to_string());
        let item_ex = item
            .price_ex
            .filter(|v| v.is_finite() && *v > 0.0)
            .or_else(|| {
                item.price_div
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .map(|dv| dv * div_ex)
            });
        price_by_id.insert(eff_id.clone(), item_ex);
        multi_items.push(PobMultiCompareItemInput {
            id: Some(eff_id),
            slot_name: item.slot_name,
            raw_text: cleaned,
        });
    }
    if multi_items.is_empty() {
        return Json(json!({ "ok": false, "ready": true, "error": "No valid item text in Virtual Cart" }));
    }

    let fair_sockets = body.fair_sockets.unwrap_or(true);
    let auto_max_quality = body.auto_max_quality.unwrap_or(fair_sockets);
    let equipped_gear_raw = rt
        .live
        .read()
        .ok()
        .map(|l| build_character_input_from_live(&l, None, None).equipped_gear)
        .unwrap_or_default();
    let rt_bg = rt.clone();
    let req = PobMultiCompareRequest {
        simulate_fair_sockets: fair_sockets,
        auto_max_quality: Some(auto_max_quality),
        items: multi_items,
    };

    let res = tokio::task::spawn_blocking(move || {
        let sheet = sync_live_to_pob(&rt_bg, false)?;
        let multi = rt_bg
            .pob_engine
            .compare_items_multi(req, Duration::from_secs(20))?;
        let diag = diagnose_build_issues_with_gear(&sheet, Some(&equipped_gear_raw));
        let (evaluation, unlock_steps, fit_ok) = if let Some(ref delta) = multi.delta {
            let fit = is_market_fit_ok(delta, false);
            let eval = evaluate_candidate_fixes(
                &sheet,
                &diag,
                &delta.slot_name,
                delta,
                &delta.after_metrics,
                delta.composite_score,
                fit,
                "",
            );
            let excluded_owned: Vec<String> = multi
                .items
                .iter()
                .filter(|it| it.ok && !it.slot_name.is_empty())
                .map(|it| it.slot_name.clone())
                .collect();
            let excluded_refs: Vec<&str> = excluded_owned.iter().map(String::as_str).collect();
            let steps = if !fit
                || delta.breaks_resist_cap
                || eval.status.eq_ignore_ascii_case("BREAKS")
            {
                compute_unlock_steps_for_candidate(
                    &sheet,
                    Some(&equipped_gear_raw),
                    &excluded_refs,
                    delta,
                    &delta.after_metrics,
                    fit,
                    false,
                )
            } else {
                Vec::new()
            };
            (Some(eval), steps, fit)
        } else {
            (None, Vec::new(), false)
        };
        Ok::<_, String>((multi, evaluation, unlock_steps, fit_ok))
    })
    .await
    .map_err(|e| format!("spawn_blocking join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok((multi, evaluation, unlock_steps, fit_ok)) => {
            // Sum cart prices strictly over final applied winning entries (`ok == true`, deduped per slot)
            let mut final_slot_ids: std::collections::HashMap<String, String> =
                std::collections::HashMap::new();
            for it in &multi.items {
                if !it.ok || it.slot_name.trim().is_empty() {
                    continue;
                }
                final_slot_ids.insert(it.slot_name.trim().to_ascii_lowercase(), it.id.clone());
            }
            let mut total_ex = 0.0_f64;
            let mut priced_count = 0usize;
            for winner_id in final_slot_ids.values() {
                if let Some(Some(ex)) = price_by_id.get(winner_id) {
                    if ex.is_finite() && *ex > 0.0 {
                        total_ex += *ex;
                        priced_count += 1;
                    }
                }
            }
            let total_ex_out = if priced_count > 0 { Some(round2(total_ex)) } else { None };
            let total_div_out = if priced_count > 0 { Some(round2(total_ex / div_ex)) } else { None };
            Json(json!({
                "ok": multi.ok,
                "ready": true,
                "error": multi.error,
                "appliedCount": multi.applied_count,
                "pricedCount": priced_count,
                "items": multi.items,
                "delta": multi.delta,
                "baseMetrics": multi.base_metrics,
                "fitOk": fit_ok,
                "evaluation": evaluation,
                "unlockSteps": unlock_steps,
                "totalEx": total_ex_out,
                "totalDiv": total_div_out,
                "divRate": round2(div_ex),
                "calcMs": multi.calc_ms
            }))
        }
        Err(err) => Json(json!({ "ok": false, "ready": true, "error": err })),
    }
}

#[inline]
fn finite_f64(v: f64, fallback: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

#[inline]
fn round2(v: f64) -> f64 {
    let c = finite_f64(v, 0.0);
    (c * 100.0).round() / 100.0
}

#[inline]
fn round3(v: f64) -> f64 {
    let c = finite_f64(v, 0.0);
    (c * 1000.0).round() / 1000.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct MarketCompSnapshot {
    pub fair_ex: f64,
    pub fast_ex: Option<f64>,
    pub high_ex: Option<f64>,
    pub confidence: String,
    pub listing_count: usize,
    pub trade_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct BuyUpgradeCompSnapshot {
    pub cost_ex: f64,
    pub delta_dps_pct: f64,
    pub delta_ehp_pct: f64,
    pub score_per_ex: f64,
    pub item_name: String,
    pub trade_url: Option<String>,
}

/// Enriches a [`PobCraftAnalysisResult`]'s action, essence, bloodvial, and emotion costs
/// with live Exalted / Divine rates from `rt.price_cache`, returning the active `div_rate`.
pub(super) fn enrich_craft_analysis_prices(
    rt: &AppRuntime,
    result: &mut PobCraftAnalysisResult,
) -> f64 {
    let mut div_rate = 300.0;
    if let Ok(cache) = rt.price_cache.read() {
        if cache.divine_price.is_finite() && cache.divine_price > 1.0 {
            div_rate = cache.divine_price;
        }

        for action in &mut result.actions {
            if action.currency_items.is_empty() {
                continue;
            }
            let mut total_ex = 0.0f64;
            let mut all_found = true;
            let mut breakdown: Vec<String> = Vec::with_capacity(action.currency_items.len());

            for item_name in &action.currency_items {
                let px_opt = lookup_currency_ex_sync(&cache, item_name).or_else(|| {
                    if item_name.eq_ignore_ascii_case("exalted orb") {
                        Some(1.0)
                    } else if item_name.eq_ignore_ascii_case("divine orb") {
                        Some(div_rate)
                    } else {
                        None
                    }
                });
                match px_opt {
                    Some(px) if px.is_finite() && px >= 0.0 => {
                        total_ex += px;
                        breakdown.push(format!("{}: {:.1} Ex", item_name, px));
                    }
                    _ => {
                        all_found = false;
                        breakdown.push(format!("{}: ? Ex", item_name));
                    }
                }
            }

            action.price_breakdown = Some(json!(breakdown));
            if all_found && total_ex.is_finite() && total_ex >= 0.0 {
                let cost_ex = (total_ex * 100.0).round() / 100.0;
                let cost_div = ((cost_ex / div_rate) * 1000.0).round() / 1000.0;
                action.cost_ex = Some(cost_ex);
                action.cost_div = Some(cost_div);
                if cost_ex > 0.0 && action.ev_score.is_finite() {
                    let ratio = action.ev_score / cost_ex.max(0.5);
                    if ratio.is_finite() {
                        action.ev_per_exalt = Some((ratio * 1000.0).round() / 1000.0);
                    }
                }
            }
        }

        // Also enrich full-mode essence/bloodvial/emotion detail lists with live Exalt & Divine costs
        for list in [
            &mut result.essences,
            &mut result.bloodvials,
            &mut result.emotions,
        ] {
            for entry in list.iter_mut() {
                if let Some(nm) = entry.get("name").and_then(|v| v.as_str()).map(String::from) {
                    if let Some(px) = lookup_currency_ex_sync(&cache, &nm) {
                        if px.is_finite() && px >= 0.0 {
                            let cost_ex = (px * 100.0).round() / 100.0;
                            let cost_div = ((cost_ex / div_rate) * 1000.0).round() / 1000.0;
                            if let Some(obj) = entry.as_object_mut() {
                                obj.insert("costEx".to_string(), json!(cost_ex));
                                obj.insert("costDiv".to_string(), json!(cost_div));
                                if let Some(ev) = obj
                                    .get("evScore")
                                    .or_else(|| obj.get("deltaScore"))
                                    .and_then(|v| v.as_f64())
                                {
                                    if cost_ex > 0.0 && ev.is_finite() {
                                        let ratio = ev / cost_ex.max(0.5);
                                        if ratio.is_finite() {
                                            obj.insert(
                                                "evPerExalt".to_string(),
                                                json!((ratio * 1000.0).round() / 1000.0),
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    div_rate
}

/// Deterministic offline Smart Buy vs. Craft verdict engine (zero HTTP calls, finite-guarded floats).
pub(super) fn compute_buy_vs_craft_verdict(
    craft: &PobCraftAnalysisResult,
    current_market: Option<&MarketCompSnapshot>,
    upgrade_comp: Option<&BuyUpgradeCompSnapshot>,
    div_rate: f64,
) -> Value {
    let safe_div_rate = if div_rate.is_finite() && div_rate > 1.0 {
        div_rate
    } else {
        300.0
    };

    let best_action: Option<&CraftActionEv> = craft
        .actions
        .iter()
        .filter(|a| a.ev_per_exalt.map(|v| v.is_finite() && v > 0.0).unwrap_or(false))
        .max_by(|a, b| {
            let va = a.ev_per_exalt.unwrap_or(0.0);
            let vb = b.ev_per_exalt.unwrap_or(0.0);
            va.partial_cmp(&vb)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    finite_f64(a.ev_score, f64::NEG_INFINITY)
                        .partial_cmp(&finite_f64(b.ev_score, f64::NEG_INFINITY))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| {
                    finite_f64(a.hit_chance_pct, 0.0)
                        .partial_cmp(&finite_f64(b.hit_chance_pct, 0.0))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        })
        .or_else(|| {
            craft
                .actions
                .iter()
                .filter(|a| a.ev_score.is_finite())
                .max_by(|a, b| {
                    a.ev_score
                        .partial_cmp(&b.ev_score)
                        .unwrap_or(std::cmp::Ordering::Equal)
                        .then_with(|| {
                            finite_f64(a.hit_chance_pct, 0.0)
                                .partial_cmp(&finite_f64(b.hit_chance_pct, 0.0))
                                .unwrap_or(std::cmp::Ordering::Equal)
                        })
                })
        });

    let single_step_cost_ex = best_action
        .and_then(|a| a.cost_ex)
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or(0.0);
    let hit_chance_pct = best_action
        .map(|a| finite_f64(a.hit_chance_pct, 0.0).clamp(0.0, 100.0))
        .unwrap_or(0.0);
    let is_rare_item = craft.rarity.eq_ignore_ascii_case("RARE");
    let is_deterministic_action = best_action
        .map(|a| {
            let is_essence =
                a.category.eq_ignore_ascii_case("essence") || a.id.starts_with("essence_");
            let is_emotion =
                a.category.eq_ignore_ascii_case("emotion") || a.id.starts_with("emotion_");
            if is_essence {
                let name_lo = a.name.to_ascii_lowercase();
                let removes_random = a
                    .warning
                    .as_deref()
                    .map(|w| w.to_ascii_lowercase().contains("removes 1 random"))
                    .unwrap_or(false);
                !is_rare_item
                    && !removes_random
                    && !name_lo.starts_with("perfect essence")
                    && !a.brick_warning
            } else if is_emotion {
                true
            } else {
                a.pool_size == 1 && !a.brick_warning
            }
        })
        .unwrap_or(false);
    let expected_attempts = if best_action.is_none() {
        0.0
    } else if is_deterministic_action {
        1.0
    } else if hit_chance_pct <= 0.0 {
        0.0
    } else {
        (100.0 / hit_chance_pct.clamp(0.5, 100.0)).min(200.0)
    };
    let expected_hit_cost_ex: Option<f64> = if expected_attempts <= 0.0 {
        None
    } else {
        Some(finite_f64(single_step_cost_ex * expected_attempts, 0.0).max(0.0))
    };
    let zero_hit_non_det = best_action.is_some() && !is_deterministic_action && hit_chance_pct <= 0.0;
    let ev_dps_pct = best_action
        .map(|a| finite_f64(a.ev_dps_pct, 0.0))
        .unwrap_or(0.0);
    let ev_ehp_pct = best_action
        .map(|a| finite_f64(a.ev_ehp_pct, 0.0))
        .unwrap_or(0.0);
    let ev_score = best_action
        .map(|a| finite_f64(a.ev_score, 0.0))
        .unwrap_or(0.0);
    let best_ev_per_ex = if single_step_cost_ex > 0.0 {
        finite_f64(ev_score / single_step_cost_ex.max(0.5), 0.0)
    } else {
        best_action
            .and_then(|a| a.ev_per_exalt)
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
    };

    let is_whittling_or_chaos = best_action
        .map(|a| {
            a.category.eq_ignore_ascii_case("chaos") || a.id.starts_with("whittling_")
        })
        .unwrap_or(false);
    let brick_warning = best_action.map(|a| a.brick_warning).unwrap_or(false)
        || (is_whittling_or_chaos
            && craft
                .whittling_target
                .as_ref()
                .map(|w| w.brick_warning)
                .unwrap_or(false));
    let brick_reason = best_action
        .and_then(|a| a.warning.clone())
        .or_else(|| {
            if is_whittling_or_chaos {
                craft
                    .whittling_target
                    .as_ref()
                    .and_then(|w| w.brick_reason.clone())
            } else {
                None
            }
        });

    let clean_market: Option<MarketCompSnapshot> = current_market
        .filter(|m| m.fair_ex.is_finite() && m.fair_ex > 0.0)
        .map(|m| MarketCompSnapshot {
            fair_ex: round2(m.fair_ex),
            fast_ex: m.fast_ex.filter(|v| v.is_finite() && *v > 0.0).map(round2),
            high_ex: m.high_ex.filter(|v| v.is_finite() && *v > 0.0).map(round2),
            confidence: if m.confidence.trim().is_empty() {
                "medium".to_string()
            } else {
                m.confidence.clone()
            },
            listing_count: m.listing_count,
            trade_url: m.trade_url.clone(),
        });

    // Normalize Buy upgrade score/Ex on Craft's exact formula: `(delta_dps_pct + 0.35 * delta_ehp_pct) / cost_ex.max(0.5)`
    let clean_upgrade: Option<BuyUpgradeCompSnapshot> = upgrade_comp
        .filter(|u| u.cost_ex.is_finite() && u.cost_ex > 0.0)
        .map(|u| {
            let d_dps = finite_f64(u.delta_dps_pct, 0.0);
            let d_ehp = finite_f64(u.delta_ehp_pct, 0.0);
            let unified_score = if d_dps.abs() > 1e-9 || d_ehp.abs() > 1e-9 {
                d_dps + 0.35 * d_ehp
            } else {
                finite_f64(u.score_per_ex, 0.0) * u.cost_ex.max(0.5)
            };
            let norm_score_per_ex = finite_f64(unified_score / u.cost_ex.max(0.5), 0.0);
            BuyUpgradeCompSnapshot {
                cost_ex: round2(u.cost_ex),
                delta_dps_pct: round2(d_dps),
                delta_ehp_pct: round2(d_ehp),
                score_per_ex: round3(norm_score_per_ex),
                item_name: u.item_name.clone(),
                trade_url: u.trade_url.clone(),
            }
        });

    let live_market_used = clean_market.is_some() || clean_upgrade.is_some();

    let craft_vs_buy_ratio = expected_hit_cost_ex
        .filter(|&c| c > 0.0)
        .and_then(|exp_cost| {
            if let Some(ref u) = clean_upgrade {
                (u.cost_ex > 0.0).then(|| round2(exp_cost / u.cost_ex))
            } else if let Some(ref m) = clean_market {
                (m.fair_ex > 0.0).then(|| round2(exp_cost / m.fair_ex))
            } else {
                None
            }
        });

    let exp_cost_label = match expected_hit_cost_ex {
        Some(c) if c > 0.0 => format!("~{:.0} Ex expected", c),
        Some(_) if single_step_cost_ex <= 0.0 => "price unavailable".to_string(),
        _ => "unreliable (0% hit odds)".to_string(),
    };
    let exp_attempts_label = if expected_attempts > 0.0 {
        format!(
            "~{:.1} attempts ({:.1}% hit odds, {})",
            expected_attempts, hit_chance_pct, exp_cost_label
        )
    } else {
        format!("{:.1}% hit odds ({})", hit_chance_pct, exp_cost_label)
    };

    let brick_suffix = if brick_warning {
        match brick_reason.as_deref() {
            Some(r) if !r.trim().is_empty() => format!(" Risk warning: {}.", r.trim()),
            _ => " Risk warning: craft step carries brick risk on an existing high-value mod."
                .to_string(),
        }
    } else {
        String::new()
    };

    let action_name = best_action
        .map(|a| a.name.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("best craft step");

    let (verdict, confidence, headline, rationale) = if !craft.craftable {
        let lock_txt = craft
            .lock_reason
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("item is locked from further currency crafting");
        let market_note = clean_market
            .as_ref()
            .map(|m| format!(" Current market comp is ~{:.0} Ex.", m.fair_ex))
            .unwrap_or_default();
        (
            "LOCKED_BUY",
            "high",
            "Item cannot be crafted — compare or buy on Trade 2".to_string(),
            format!("Locked ({}).{} Use Trade 2 to compare or buy a direct upgrade.", lock_txt, market_note),
        )
    } else if let Some(buy_comp) = clean_upgrade.as_ref() {
        if expected_hit_cost_ex
            .map(|c| c > 0.0 && c > buy_comp.cost_ex * 1.20)
            .unwrap_or(false)
            || (single_step_cost_ex > 0.0 && buy_comp.score_per_ex > best_ev_per_ex.max(0.0) * 1.35)
            || (ev_score <= 0.0 && buy_comp.score_per_ex > 0.0)
            || (!is_deterministic_action && hit_chance_pct < 8.0)
        {
            let conf = if expected_hit_cost_ex
                .map(|c| c > 0.0 && c > buy_comp.cost_ex * 1.50)
                .unwrap_or(false)
                || (!is_deterministic_action && hit_chance_pct < 8.0)
            {
                "high"
            } else {
                "medium"
            };
            let headline = format!(
                "Cheaper to buy a stronger upgrade (~{:.0} Ex) than craft ({})",
                buy_comp.cost_ex, exp_cost_label
            );
            let rationale = format!(
                "{} offers {:+.1}% DPS / {:+.1}% eHP for ~{:.0} Ex ({:.2} score/Ex), while {} averages {}.{}",
                buy_comp.item_name,
                buy_comp.delta_dps_pct,
                buy_comp.delta_ehp_pct,
                buy_comp.cost_ex,
                buy_comp.score_per_ex,
                action_name,
                exp_attempts_label,
                brick_suffix
            );
            ("BUY", conf, headline, rationale)
        } else if !brick_warning
            && ev_score > 0.0
            && (expected_hit_cost_ex
                .map(|c| c > 0.0 && c <= buy_comp.cost_ex * 0.85)
                .unwrap_or(false)
                || (hit_chance_pct >= 20.0
                    && clean_market
                        .as_ref()
                        .map(|m| single_step_cost_ex > 0.0 && single_step_cost_ex <= m.fair_ex * 0.35)
                        .unwrap_or(false)))
        {
            let headline = format!(
                "Craft step is +EV (~{:.1} Ex per attempt, {:.0}% hit odds)",
                single_step_cost_ex, hit_chance_pct
            );
            let comp_note = format!(
                " Expected hit cost ({} over ~{:.1} attempts) beats buying {} (~{:.0} Ex).",
                exp_cost_label, expected_attempts, buy_comp.item_name, buy_comp.cost_ex
            );
            let rationale = format!(
                "{} averages {:+.1}% DPS / {:+.1}% eHP (EV score {:.2}) with {:.1}% positive hit odds.{}{}",
                action_name, ev_dps_pct, ev_ehp_pct, ev_score, hit_chance_pct, comp_note, brick_suffix
            );
            ("CRAFT", "high", headline, rationale)
        } else if let Some(m) = clean_market
            .as_ref()
            .filter(|m| m.fair_ex >= 15.0 && (brick_warning || ev_score <= 0.05))
        {
            let conf = if m.confidence.eq_ignore_ascii_case("high") {
                "high"
            } else {
                "medium"
            };
            let headline = format!(
                "Sell as-is (~{:.0} Ex) and buy an upgrade instead of risking craft currency",
                m.fair_ex
            );
            let rationale = if brick_warning {
                format!(
                    "{} carries high brick risk on a ~{:.0} Ex item; sell as-is and buy a finished upgrade like {} (~{:.0} Ex).{}",
                    action_name, m.fair_ex, buy_comp.item_name, buy_comp.cost_ex, brick_suffix
                )
            } else {
                format!(
                    "Current item trades near ~{:.0} Ex while {} adds negligible EV (score {:.2}); sell as-is and buy an upgrade.{}",
                    m.fair_ex, action_name, ev_score, brick_suffix
                )
            };
            ("SELL_AND_BUY", conf, headline, rationale)
        } else if let Some(m) = clean_market.as_ref().filter(|m| {
            m.fair_ex >= 20.0 && (ev_score <= 0.5 || (!is_deterministic_action && hit_chance_pct < 12.0))
        }) {
            let conf = if m.confidence.eq_ignore_ascii_case("high") {
                "high"
            } else {
                "medium"
            };
            let headline = format!(
                "Sell as-is (~{:.0} Ex) and buy an upgrade instead of risking craft currency",
                m.fair_ex
            );
            let rationale = format!(
                "Current item trades near ~{:.0} Ex, whereas {} only yields EV score {:.2} at {:.1}% hit odds ({}).{}",
                m.fair_ex, action_name, ev_score, hit_chance_pct, exp_cost_label, brick_suffix
            );
            ("SELL_AND_BUY", conf, headline, rationale)
        } else {
            let hl = format!(
                "Close call (~{:.1} Ex per attempt, {:.0}% hit odds) — craft selectively or hold currency",
                single_step_cost_ex, hit_chance_pct
            );
            let rat = format!(
                "{} averages {:+.1}% DPS / {:+.1}% eHP ({}) with no overwhelming edge over Trade 2 comps.{}",
                action_name, ev_dps_pct, ev_ehp_pct, exp_cost_label, brick_suffix
            );
            ("HOLD_OR_CRAFT", "medium", hl, rat)
        }
    } else if let Some(m) = clean_market.as_ref().filter(|m| m.fair_ex >= 5.0) {
        if brick_warning && m.fair_ex >= 15.0 {
            let conf = if m.confidence.eq_ignore_ascii_case("high") {
                "high"
            } else {
                "medium"
            };
            let headline = format!(
                "Sell as-is (~{:.0} Ex) — avoid bricking and buy an upgrade",
                m.fair_ex
            );
            let rationale = format!(
                "{} risks bricking a core affix on a ~{:.0} Ex item; sell as-is and buy a stronger upgrade on Trade 2.{}",
                action_name, m.fair_ex, brick_suffix
            );
            ("SELL_AND_BUY", conf, headline, rationale)
        } else if ev_score <= 0.05 && m.fair_ex >= 15.0 {
            let conf = if m.confidence.eq_ignore_ascii_case("high") {
                "high"
            } else {
                "medium"
            };
            let headline = format!(
                "Sell as-is (~{:.0} Ex) and buy an upgrade instead of crafting",
                m.fair_ex
            );
            let rationale = format!(
                "{} adds negligible craft EV ({:+.1}% DPS / {:+.1}% eHP, score {:.2}) relative to this item's ~{:.0} Ex market value; sell as-is and buy a better roll.{}",
                action_name, ev_dps_pct, ev_ehp_pct, ev_score, m.fair_ex, brick_suffix
            );
            ("SELL_AND_BUY", conf, headline, rationale)
        } else if ev_score <= 0.05 {
            let headline = format!(
                "Cheaper to buy — low craft EV vs ~{:.0} Ex market comp",
                m.fair_ex
            );
            let rationale = format!(
                "{} adds near-zero EV ({:+.1}% DPS / {:+.1}% eHP, {:.1}% hit odds) against ~{:.0} Ex comps; buying a stronger piece beats slamming.{}",
                action_name, ev_dps_pct, ev_ehp_pct, hit_chance_pct, m.fair_ex, brick_suffix
            );
            ("BUY", "medium", headline, rationale)
        } else if zero_hit_non_det
            || expected_hit_cost_ex
                .map(|c| c > 0.0 && c > m.fair_ex * 1.15)
                .unwrap_or(false)
        {
            let exceeds_150 = expected_hit_cost_ex
                .map(|c| c > m.fair_ex * 1.50)
                .unwrap_or(zero_hit_non_det);
            if m.fair_ex >= 25.0 && hit_chance_pct < 28.0 {
                let conf = if m.confidence.eq_ignore_ascii_case("high") || exceeds_150 {
                    "high"
                } else {
                    "medium"
                };
                let headline = format!(
                    "Sell as-is (~{:.0} Ex) and buy an upgrade instead of risking craft currency",
                    m.fair_ex
                );
                let rationale = format!(
                    "Expected hit cost ({}) exceeds this item's ~{:.0} Ex market value; sell as-is and buy better.{}",
                    exp_attempts_label, m.fair_ex, brick_suffix
                );
                ("SELL_AND_BUY", conf, headline, rationale)
            } else {
                let conf = if exceeds_150 { "high" } else { "medium" };
                let headline = format!(
                    "Cheaper to buy (~{:.0} Ex comp) than craft ({})",
                    m.fair_ex, exp_cost_label
                );
                let rationale = format!(
                    "{} averages {} against ~{:.0} Ex Trade 2 comps — buying beats burning currency.{}",
                    action_name, exp_attempts_label, m.fair_ex, brick_suffix
                );
                ("BUY", conf, headline, rationale)
            }
        } else if !brick_warning
            && (expected_hit_cost_ex
                .map(|c| c > 0.0 && c <= m.fair_ex * 0.78 && ev_score >= 0.35)
                .unwrap_or(false)
                || (single_step_cost_ex > 0.0
                    && single_step_cost_ex <= m.fair_ex.max(20.0) * 0.25
                    && ev_score >= 0.75
                    && hit_chance_pct >= 25.0))
        {
            let conf = if hit_chance_pct >= 35.0 || is_deterministic_action {
                "high"
            } else {
                "medium"
            };
            let headline = format!(
                "Craft step is +EV (~{:.1} Ex per attempt, {:.0}% hit odds)",
                single_step_cost_ex, hit_chance_pct
            );
            let rationale = format!(
                "{} averages {:+.1}% DPS / {:+.1}% eHP (EV score {:.2}) with {:.1}% hit odds ({}) relative to ~{:.0} Ex market comp.",
                action_name,
                ev_dps_pct,
                ev_ehp_pct,
                ev_score,
                hit_chance_pct,
                exp_cost_label,
                m.fair_ex
            );
            ("CRAFT", conf, headline, rationale)
        } else if m.fair_ex >= 20.0
            && (ev_score <= 0.5 || (!is_deterministic_action && hit_chance_pct < 12.0))
        {
            let conf = if m.confidence.eq_ignore_ascii_case("high") {
                "high"
            } else {
                "medium"
            };
            let headline = format!(
                "Sell as-is (~{:.0} Ex) and buy an upgrade instead of risking craft currency",
                m.fair_ex
            );
            let rationale = format!(
                "Current item trades near ~{:.0} Ex, whereas {} only yields EV score {:.2} at {:.1}% hit odds ({}).{}",
                m.fair_ex, action_name, ev_score, hit_chance_pct, exp_cost_label, brick_suffix
            );
            ("SELL_AND_BUY", conf, headline, rationale)
        } else {
            let hl = format!(
                "Close call (~{:.1} Ex per attempt, {:.0}% hit odds) — craft selectively or hold currency",
                single_step_cost_ex, hit_chance_pct
            );
            let rat = format!(
                "{} averages {:+.1}% DPS / {:+.1}% eHP ({}) with no overwhelming edge over ~{:.0} Ex Trade 2 comps.{}",
                action_name, ev_dps_pct, ev_ehp_pct, exp_cost_label, m.fair_ex, brick_suffix
            );
            ("HOLD_OR_CRAFT", "medium", hl, rat)
        }
    } else if let Some(m) = clean_market.as_ref() {
        if !brick_warning
            && ev_score > 0.0
            && hit_chance_pct >= 20.0
            && single_step_cost_ex > 0.0
            && single_step_cost_ex <= m.fair_ex * 0.35
        {
            let conf = if hit_chance_pct >= 35.0 { "high" } else { "medium" };
            let headline = format!(
                "Craft step is +EV (~{:.1} Ex per attempt, {:.0}% hit odds)",
                single_step_cost_ex, hit_chance_pct
            );
            let rationale = format!(
                "{} averages {:+.1}% DPS / {:+.1}% eHP (EV score {:.2}) with {:.1}% positive hit odds. Single attempt ({:.1} Ex) is low relative to current item value (~{:.0} Ex).",
                action_name,
                ev_dps_pct,
                ev_ehp_pct,
                ev_score,
                hit_chance_pct,
                single_step_cost_ex,
                m.fair_ex
            );
            ("CRAFT", conf, headline, rationale)
        } else {
            let hl = format!(
                "Close call (~{:.1} Ex per attempt, {:.0}% hit odds) — craft selectively or hold currency",
                single_step_cost_ex, hit_chance_pct
            );
            let rat = format!(
                "{} averages {:+.1}% DPS / {:+.1}% eHP ({}) with no overwhelming edge over Trade 2 comps.{}",
                action_name, ev_dps_pct, ev_ehp_pct, exp_cost_label, brick_suffix
            );
            ("HOLD_OR_CRAFT", "medium", hl, rat)
        }
    } else {
        let hl = if best_action.is_some() && ev_score > 0.0 {
            format!(
                "Craft EV {:+.1}% DPS / {:+.1}% eHP ({:.0}% hit odds) — click Check Market Comp to compare buying",
                ev_dps_pct, ev_ehp_pct, hit_chance_pct
            )
        } else {
            "Marginal craft EV — click Check Market Comp to compare selling or buying on Trade 2"
                .to_string()
        };
        let rat = format!(
            "Offline estimate for {}: ~{:.1} Ex/attempt, {}. Click Check Market Comp to pull live Trade 2 pricing.{}",
            action_name,
            single_step_cost_ex,
            exp_attempts_label,
            brick_suffix
        );
        ("HOLD_OR_CRAFT", "low", hl, rat)
    };

    let best_craft_action_json = best_action.map(|a| {
        json!({
            "id": a.id,
            "name": a.name,
            "category": a.category,
            "currencyItems": a.currency_items,
            "costEx": a.cost_ex.filter(|v| v.is_finite()).map(round2),
            "costDiv": a.cost_div.filter(|v| v.is_finite()).map(round3),
            "evDpsPct": round2(finite_f64(a.ev_dps_pct, 0.0)),
            "evEhpPct": round2(finite_f64(a.ev_ehp_pct, 0.0)),
            "evScore": round2(finite_f64(a.ev_score, 0.0)),
            "evPerExalt": a.ev_per_exalt.filter(|v| v.is_finite()).map(round3),
            "hitChancePct": round2(finite_f64(a.hit_chance_pct, 0.0).clamp(0.0, 100.0)),
            "brickWarning": a.brick_warning,
            "warning": a.warning,
        })
    });

    json!({
        "verdict": verdict,
        "confidence": confidence,
        "headline": headline,
        "rationale": rationale,
        "divRate": round2(safe_div_rate),
        "chaosRate": round2(safe_div_rate / 20.0),
        "singleStepCostEx": round2(single_step_cost_ex),
        "expectedAttempts": round2(expected_attempts),
        "expectedHitCostEx": expected_hit_cost_ex.map(round2),
        "hitChancePct": round2(hit_chance_pct),
        "evDpsPct": round2(ev_dps_pct),
        "evEhpPct": round2(ev_ehp_pct),
        "evScore": round2(ev_score),
        "brickWarning": brick_warning,
        "brickReason": brick_reason,
        "bestCraftAction": best_craft_action_json,
        "currentItemMarket": clean_market,
        "buyUpgradeComp": clean_upgrade,
        "craftVsBuyRatio": craft_vs_buy_ratio,
        "liveMarketUsed": live_market_used
    })
}

/// Computes a deterministic 64-bit FNV-1a fingerprint over normalized lines of a raw PoE 2 item
/// so post-craft Rare items with the same name/base never collide with stale pre-craft market comps.
pub(super) fn item_mod_fingerprint(raw_text: &str) -> String {
    let cleaned = strip_unusable_warning(raw_text);
    let mut hash: u64 = 0xcbf29ce484222325;
    for line in cleaned.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        for b in t.as_bytes() {
            hash ^= u64::from(b.to_ascii_lowercase());
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash ^= u64::from(b'\n');
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn lookup_recent_price_history_comp(
    rt: &AppRuntime,
    raw_text: &str,
    craft: &PobCraftAnalysisResult,
) -> Option<MarketCompSnapshot> {
    let meta = parse_item_header_meta(raw_text);
    let key_name = meta.name.trim().to_ascii_lowercase();
    let key_base = if !meta.base.trim().is_empty() {
        meta.base.trim().to_ascii_lowercase()
    } else {
        craft.base_name.trim().to_ascii_lowercase()
    };
    let key_rar = if !meta.rarity.trim().is_empty() {
        meta.rarity.trim().to_ascii_lowercase()
    } else {
        craft.rarity.trim().to_ascii_lowercase()
    };
    if key_name.is_empty() && key_base.is_empty() {
        return None;
    }

    let cur_fp = item_mod_fingerprint(raw_text);
    let now_ms = AppRuntime::now_ms();
    const MAX_AGE_MS: i64 = 30 * 60 * 1000;
    for entry in rt.get_price_history() {
        let Some(fair_ex) = entry.fair_ex.filter(|v| v.is_finite() && *v > 0.0) else {
            continue;
        };
        if entry.ts_ms > 0 && now_ms.saturating_sub(entry.ts_ms) > MAX_AGE_MS {
            continue;
        }
        let e_name = entry.name.trim().to_ascii_lowercase();
        let e_base = entry.base_name.trim().to_ascii_lowercase();
        let e_rar = entry.rarity.trim().to_ascii_lowercase();

        let rarity_ok = key_rar.is_empty() || e_rar.is_empty() || e_rar == key_rar;
        if !rarity_ok {
            continue;
        }

        let exact_match = !key_name.is_empty()
            && e_name == key_name
            && (key_base.is_empty() || e_base.is_empty() || e_base == key_base);
        let unique_match = key_rar == "unique"
            && !key_name.is_empty()
            && (e_name == key_name || e_base == key_name);
        let matched = if key_rar == "unique" {
            exact_match || unique_match
        } else {
            exact_match
                && AppRuntime::extract_price_history_fp(&entry.id) == Some(cur_fp.as_str())
        };
        if matched {
            return Some(MarketCompSnapshot {
                fair_ex,
                fast_ex: entry.fast_ex.filter(|v| v.is_finite() && *v > 0.0),
                high_ex: entry.high_ex.filter(|v| v.is_finite() && *v > 0.0),
                confidence: entry
                    .confidence
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "medium".to_string()),
                listing_count: entry.listing_count,
                trade_url: (!entry.trade_url.trim().is_empty()).then(|| entry.trade_url.clone()),
            });
        }
    }
    None
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CalcCraftAnalysisBody {
    #[serde(alias = "raw")]
    raw_text: String,
    #[serde(default)]
    slot_name: Option<String>,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    market_fair_ex: Option<f64>,
    #[serde(default)]
    market_fast_ex: Option<f64>,
    #[serde(default)]
    market_high_ex: Option<f64>,
    #[serde(default)]
    market_confidence: Option<String>,
    #[serde(default)]
    market_listing_count: Option<usize>,
    #[serde(default)]
    market_trade_url: Option<String>,
    #[serde(default)]
    market_upgrade_ex: Option<f64>,
    #[serde(default)]
    market_upgrade_dps_pct: Option<f64>,
    #[serde(default)]
    market_upgrade_ehp_pct: Option<f64>,
}

pub(super) async fn api_calc_craft_analysis(
    State(rt): State<SharedRuntime>,
    Json(body): Json<CalcCraftAnalysisBody>,
) -> Json<Value> {
    let cleaned_raw = strip_unusable_warning(&body.raw_text);
    if cleaned_raw.trim().is_empty() {
        return Json(json!({ "ok": false, "error": "Empty item text" }));
    }
    let st = rt.pob_engine.status();
    if !st.ready {
        return Json(json!({
            "ok": false,
            "ready": false,
            "booting": st.booting,
            "error": st.error.unwrap_or_else(|| "PoB2 engine is still booting".to_string())
        }));
    }

    let mode = match body
        .mode
        .as_deref()
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("full") => "full".to_string(),
        _ => "quick".to_string(),
    };

    let raw_for_history = cleaned_raw.clone();
    let req = PobCraftAnalysisRequest {
        raw_text: cleaned_raw,
        slot_name: body.slot_name,
        mode,
    };

    let rt_bg = rt.clone();
    let calc_res = tokio::task::spawn_blocking(move || {
        sync_live_to_pob(&rt_bg, false)?;
        rt_bg.pob_engine.analyze_craft(req, Duration::from_secs(10))
    })
    .await
    .map_err(|e| format!("spawn_blocking join error: {e}"))
    .and_then(|r| r);

    let mut result = match calc_res {
        Ok(r) => r,
        Err(err) => return Json(json!({ "ok": false, "ready": true, "error": err })),
    };

    // Non-blocking if price cache is already warm within 15m TTL
    ensure_price_cache(&rt, false).await;

    let div_rate = enrich_craft_analysis_prices(&rt, &mut result);

    let current_market: Option<MarketCompSnapshot> = body
        .market_fair_ex
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(|fair_ex| MarketCompSnapshot {
            fair_ex,
            fast_ex: body.market_fast_ex.filter(|v| v.is_finite() && *v > 0.0),
            high_ex: body.market_high_ex.filter(|v| v.is_finite() && *v > 0.0),
            confidence: body
                .market_confidence
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "medium".to_string()),
            listing_count: body.market_listing_count.unwrap_or(0),
            trade_url: body
                .market_trade_url
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from),
        })
        .or_else(|| lookup_recent_price_history_comp(&rt, &raw_for_history, &result));

    let upgrade_comp: Option<BuyUpgradeCompSnapshot> = body
        .market_upgrade_ex
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(|cost_ex| {
            let delta_dps_pct = body
                .market_upgrade_dps_pct
                .filter(|v| v.is_finite())
                .unwrap_or(0.0);
            let delta_ehp_pct = body
                .market_upgrade_ehp_pct
                .filter(|v| v.is_finite())
                .unwrap_or(0.0);
            let comp_score = delta_dps_pct + 0.35 * delta_ehp_pct;
            let score_per_ex = finite_f64(comp_score / cost_ex.max(0.5), 0.0);
            BuyUpgradeCompSnapshot {
                cost_ex,
                delta_dps_pct,
                delta_ehp_pct,
                score_per_ex,
                item_name: "Market Upgrade Comp".to_string(),
                trade_url: None,
            }
        });

    let ex_per_chaos = rt
        .price_cache
        .read()
        .ok()
        .map(|c| {
            let d = if c.divine_price.is_finite() && c.divine_price > 1.0 {
                c.divine_price
            } else {
                300.0
            };
            let cpd = if c.chaos_divine_price.is_finite() && c.chaos_divine_price > 0.5 {
                c.chaos_divine_price
            } else {
                20.0
            };
            round2(d / cpd)
        })
        .unwrap_or_else(|| round2(div_rate / 20.0));

    let mut buy_vs_craft = compute_buy_vs_craft_verdict(
        &result,
        current_market.as_ref(),
        upgrade_comp.as_ref(),
        div_rate,
    );
    if let Some(bvc_obj) = buy_vs_craft.as_object_mut() {
        bvc_obj.insert("chaosRate".to_string(), json!(ex_per_chaos));
    }

    let ok_flag = result.ok && result.error.is_none();
    let mut val = serde_json::to_value(&result).unwrap_or_else(|_| json!({}));
    if let Some(obj) = val.as_object_mut() {
        obj.insert("ok".to_string(), json!(ok_flag));
        obj.insert("ready".to_string(), json!(true));
        obj.insert("chaosRate".to_string(), json!(ex_per_chaos));
        obj.insert("buyVsCraft".to_string(), buy_vs_craft);
    }
    Json(val)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CalcBuyVsCraftBody {
    #[serde(alias = "raw")]
    raw_text: String,
    #[serde(default)]
    slot_name: Option<String>,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    budget_ex: Option<f64>,
    #[serde(default)]
    league: Option<String>,
    #[serde(default)]
    include_upgrade_comp: Option<bool>,
    #[serde(default, alias = "marketFairEx")]
    current_market_fair_ex: Option<f64>,
    #[serde(default, alias = "marketFastEx")]
    current_market_fast_ex: Option<f64>,
    #[serde(default, alias = "marketHighEx")]
    current_market_high_ex: Option<f64>,
    #[serde(default, alias = "marketConfidence")]
    current_market_confidence: Option<String>,
    #[serde(default, alias = "marketListingCount")]
    current_market_listing_count: Option<usize>,
    #[serde(default, alias = "marketTradeUrl")]
    current_market_trade_url: Option<String>,
}

/// Strictly explicit-click Smart Buy vs. Craft Advisor endpoint.
/// Never auto-called on passive `Ctrl+C`; uses public Trade 2 listings (45s LRU cache + rate limit).
pub(super) async fn api_calc_buy_vs_craft(
    State(rt): State<SharedRuntime>,
    Json(body): Json<CalcBuyVsCraftBody>,
) -> Json<Value> {
    let cleaned_raw = strip_unusable_warning(&body.raw_text);
    if cleaned_raw.trim().is_empty() {
        return Json(json!({ "ok": false, "error": "Empty item text" }));
    }
    let st = rt.pob_engine.status();
    if !st.ready {
        return Json(json!({
            "ok": false,
            "ready": false,
            "booting": st.booting,
            "error": st.error.unwrap_or_else(|| "PoB2 engine is still booting".to_string())
        }));
    }

    let mode = match body
        .mode
        .as_deref()
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("quick") => "quick".to_string(),
        _ => "full".to_string(),
    };

    let req = PobCraftAnalysisRequest {
        raw_text: cleaned_raw.clone(),
        slot_name: body.slot_name.clone(),
        mode,
    };

    let rt_bg = rt.clone();
    let calc_res = tokio::task::spawn_blocking(move || {
        sync_live_to_pob(&rt_bg, false)?;
        rt_bg.pob_engine.analyze_craft(req, Duration::from_secs(10))
    })
    .await
    .map_err(|e| format!("spawn_blocking join error: {e}"))
    .and_then(|r| r);

    let mut craft = match calc_res {
        Ok(r) => r,
        Err(err) => return Json(json!({ "ok": false, "ready": true, "error": err })),
    };

    ensure_price_cache(&rt, false).await;
    let div_rate = enrich_craft_analysis_prices(&rt, &mut craft);

    let league = body
        .league
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| current_league(&rt));
    let price_snapshot = rt.price_cache.read().map(|c| c.clone()).unwrap_or_default();

    // Step 1: Current item live market comp (unless caller supplied currentMarketFairEx)
    let mut market_error: Option<String> = None;
    let mut market_rate_limited = false;
    let mut market_retry_after_sec: Option<u64> = None;
    let current_market: Option<MarketCompSnapshot> = if let Some(fair) = body
        .current_market_fair_ex
        .filter(|v| v.is_finite() && *v > 0.0)
    {
        Some(MarketCompSnapshot {
            fair_ex: round2(fair),
            fast_ex: body
                .current_market_fast_ex
                .filter(|v| v.is_finite() && *v > 0.0)
                .map(round2),
            high_ex: body
                .current_market_high_ex
                .filter(|v| v.is_finite() && *v > 0.0)
                .map(round2),
            confidence: body
                .current_market_confidence
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .unwrap_or_else(|| "user".to_string()),
            listing_count: body.current_market_listing_count.unwrap_or(0),
            trade_url: body
                .current_market_trade_url
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from),
        })
    } else {
        let pob_q = rt.pob_engine.clone();
        let raw_q = cleaned_raw.clone();
        let slot_q = body.slot_name.clone();
        let league_q = league.clone();
        let query_build = tokio::task::spawn_blocking(move || {
            let cmp = pob_q.compare_item(
                PobItemCompareRequest {
                    raw_text: raw_q,
                    slot_name: slot_q,
                    simulate_fair_sockets: false,
                },
                Duration::from_secs(10),
            )?;
            let parsed = cmp
                .parsed_item
                .ok_or_else(|| cmp.error.unwrap_or_else(|| "Failed to parse item".to_string()))?;
            let mut matched = match_item_mods_to_trade2(&parsed);
            let pseudos = build_pseudo_mods_for_item(&parsed);
            let eq_defaults = build_equipment_filter_defaults(&parsed);
            if pseudos
                .iter()
                .any(|p| p.default_checked && p.stat_id == "pseudo.pseudo_total_elemental_resistance")
            {
                for m in &mut matched {
                    if is_elemental_resist_mod(m) {
                        m.default_checked = false;
                    }
                }
            }
            let (selected_mods, eq_filters) =
                build_default_price_check_selection(&matched, &pseudos, &eq_defaults);
            let opts = Trade2PriceCheckOptions {
                status_mode: Some("securable".to_string()),
                corrupted: if !parsed.corrupted { Some(false) } else { None },
                ..Default::default()
            };
            let q = build_rare_price_check_query_with_options(
                &parsed,
                &selected_mods,
                eq_filters.as_ref(),
                &league_q,
                false,
                &opts,
            );
            Ok::<_, String>((parsed, q))
        })
        .await
        .ok()
        .and_then(|r| r.ok());

        if let Some((parsed_item, q)) = query_build {
            let live_res = fetch_live_trade2_listings(
                &rt.http_client,
                &league,
                &q.query_json,
                &q.url,
                &price_snapshot,
            )
            .await;

            if live_res.ok {
                let hist_name = if !parsed_item.title.is_empty() {
                    parsed_item.title.clone()
                } else {
                    parsed_item.name.clone()
                };
                if !hist_name.trim().is_empty() || !parsed_item.base_name.trim().is_empty() {
                    let first_icon = live_res.listings.iter().find_map(|l| l.icon_url.clone());
                    let now_ms = AppRuntime::now_ms();
                    let fp = item_mod_fingerprint(&cleaned_raw);
                    rt.record_price_history(PriceHistoryEntry {
                        id: format!("fp:{fp}:{now_ms}"),
                        ts_ms: now_ms,
                        name: hist_name,
                        base_name: parsed_item.base_name.clone(),
                        rarity: parsed_item.rarity.clone(),
                        slot_name: craft.slot_name.clone().unwrap_or_default(),
                        icon_url: first_icon,
                        verdict: String::new(),
                        clear_dps_pct: 0.0,
                        ehp_pct: 0.0,
                        fast_ex: live_res.fast_ex,
                        fair_ex: live_res.fair_ex,
                        high_ex: live_res.high_ex,
                        fair_display: live_res
                            .fair_display
                            .clone()
                            .or_else(|| live_res.median_price_display.clone()),
                        confidence: live_res.confidence.clone(),
                        fair_tag: live_res.fair_tag.clone(),
                        trade_url: live_res.trade_url.clone(),
                        listing_count: live_res.listings.len(),
                    });
                }

                let fast_ex = live_res
                    .fast_ex
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .map(round2);
                let high_ex = live_res
                    .high_ex
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .map(round2);
                let confidence = live_res
                    .confidence
                    .clone()
                    .unwrap_or_else(|| "low".to_string());
                let listing_count = live_res.listings.len();
                let trade_url = (!live_res.trade_url.trim().is_empty())
                    .then(|| live_res.trade_url.clone());

                let snap = live_res
                    .fair_ex
                    .or(live_res.median_ex)
                    .or(live_res.min_ex)
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .map(|fair_ex| MarketCompSnapshot {
                        fair_ex: round2(fair_ex),
                        fast_ex,
                        high_ex,
                        confidence,
                        listing_count,
                        trade_url,
                    });
                if snap.is_none() {
                    market_error = Some(
                        live_res
                            .error
                            .clone()
                            .unwrap_or_else(|| "No comparable Trade 2 listings matched this item.".to_string()),
                    );
                }
                snap
            } else {
                market_rate_limited = live_res.rate_limited;
                market_retry_after_sec = live_res.retry_after_sec;
                market_error = live_res.error.clone().or_else(|| {
                    Some(if live_res.rate_limited {
                        "Trade 2 rate limit reached — wait a few seconds and retry.".to_string()
                    } else {
                        "Live Trade 2 market comp unavailable.".to_string()
                    })
                });
                None
            }
        } else {
            market_error = Some("Could not build Trade 2 query for this item.".to_string());
            None
        }
    };

    // Step 2: Optional live upgrade comp when explicitly requested (includeUpgradeComp=true)
    let mut buy_upgrade_comp: Option<BuyUpgradeCompSnapshot> = None;
    if body.include_upgrade_comp.unwrap_or(false) {
        let target_slot_opt = body
            .slot_name
            .as_deref()
            .or(craft.slot_name.as_deref())
            .and_then(|s| super::trade::normalize_market_slot(Some(s)).ok());
        if let Some(target_slot) = target_slot_opt {
            let budget_ex = body
                .budget_ex
                .filter(|v| v.is_finite() && *v > 0.0)
                .map(|v| v.clamp(1.0, 1_000_000.0))
                .or_else(|| {
                    current_market
                        .as_ref()
                        .map(|m| (m.fair_ex * 2.0).clamp(10.0, 50_000.0))
                });
            let budget_u32 = budget_ex.map(|b| b.ceil() as u32);
            let rt_u = rt.clone();
            let slot_u = target_slot.clone();
            let league_u = league.clone();

            let upg_query_res = tokio::task::spawn_blocking(move || {
                let sheet = sync_live_to_pob(&rt_u, false)?;
                let char_level = sheet.level;
                let weights = rt_u.pob_engine.compute_slot_weights(
                    PobSlotWeightsRequest {
                        slot_name: slot_u,
                        mode: "balanced".to_string(),
                        item_category: None,
                        max_mods: Some(36),
                        jewel_base: None,
                    },
                    Duration::from_secs(15),
                )?;
                if weights.error.is_some() || weights.trade_api_category.is_empty() {
                    return Err("No trade category for slot".to_string());
                }
                let q = build_shopper_trade2_query(
                    &weights.trade_api_category,
                    &[],
                    Some(&weights),
                    &league_u,
                    &Trade2QueryOptions {
                        max_price: budget_u32,
                        max_level: Some(char_level),
                        status: Some("securable".to_string()),
                        non_unique_only: true,
                        exclude_corrupted: false,
                        sort_price_asc: false,
                        ..Default::default()
                    },
                );
                Ok::<_, String>((char_level, q))
            })
            .await
            .ok()
            .and_then(|r| r.ok());

            if let Some((char_level, uq)) = upg_query_res {
                let fetched = fetch_upgrade_candidates_for_query(
                    &rt.http_client,
                    &league,
                    &uq.query_json,
                    &uq.url,
                    &price_snapshot,
                    6,
                )
                .await;
                if fetched.ok && !fetched.candidates.is_empty() {
                    let batch_items: Vec<PobBatchItemInput> = fetched
                        .candidates
                        .iter()
                        .map(|c| PobBatchItemInput {
                            id: c.id.clone(),
                            raw_text: c.item_raw.clone(),
                        })
                        .collect();
                    let rt_sim = rt.clone();
                    let slot_sim = target_slot.clone();
                    let batch_opt = tokio::task::spawn_blocking(move || {
                        rt_sim.pob_engine.compare_items_batch(
                            PobBatchCompareRequest {
                                slot_name: Some(slot_sim),
                                mode: "balanced".to_string(),
                                simulate_fair_sockets: false,
                                auto_max_quality: None,
                                items: batch_items,
                            },
                            Duration::from_secs(12),
                        )
                    })
                    .await
                    .ok()
                    .and_then(|r| r.ok());

                    if let Some(batch) = batch_opt {
                        let (ranked, _) = super::trade::rank_market_upgrade_candidates(
                            &fetched.candidates,
                            &batch,
                            &super::trade::MarketUpgradeFilterOpts {
                                char_level,
                                max_req_level: Some(char_level),
                                max_price_ex: budget_ex,
                                min_gain_pct: 0.5,
                                require_fit: true,
                                sort_by: "value",
                                wanted_mods: &[],
                            },
                        );
                        if let Some(best) = ranked.first() {
                            if let Some(cost_ex) =
                                best.exalted_equiv.filter(|v| v.is_finite() && *v > 0.0)
                            {
                                let d_dps = finite_f64(best.clear_dps_pct, 0.0);
                                let d_ehp = finite_f64(best.ehp_pct, 0.0);
                                let score_per_ex =
                                    finite_f64((d_dps + 0.35 * d_ehp) / cost_ex.max(0.5), 0.0);
                                let item_name = if !best.item_name.trim().is_empty() {
                                    best.item_name.clone()
                                } else {
                                    best.base_type.clone()
                                };
                                buy_upgrade_comp = Some(BuyUpgradeCompSnapshot {
                                    cost_ex: round2(cost_ex),
                                    delta_dps_pct: round2(d_dps),
                                    delta_ehp_pct: round2(d_ehp),
                                    score_per_ex: round3(score_per_ex),
                                    item_name,
                                    trade_url: (!fetched.trade_url.trim().is_empty())
                                        .then(|| fetched.trade_url.clone()),
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    let ex_per_chaos = {
        let d = if price_snapshot.divine_price.is_finite() && price_snapshot.divine_price > 1.0 {
            price_snapshot.divine_price
        } else {
            div_rate
        };
        let cpd =
            if price_snapshot.chaos_divine_price.is_finite() && price_snapshot.chaos_divine_price > 0.5 {
                price_snapshot.chaos_divine_price
            } else {
                20.0
            };
        round2(d / cpd)
    };
    let mut buy_vs_craft = compute_buy_vs_craft_verdict(
        &craft,
        current_market.as_ref(),
        buy_upgrade_comp.as_ref(),
        div_rate,
    );
    if let Some(bvc_obj) = buy_vs_craft.as_object_mut() {
        bvc_obj.insert("chaosRate".to_string(), json!(ex_per_chaos));
    }

    let ok_flag = craft.ok && craft.error.is_none();
    Json(json!({
        "ok": ok_flag,
        "ready": true,
        "chaosRate": ex_per_chaos,
        "craft": craft,
        "currentMarket": current_market,
        "buyUpgradeComp": buy_upgrade_comp,
        "buyVsCraft": buy_vs_craft,
        "marketError": market_error,
        "rateLimited": market_rate_limited,
        "retryAfterSec": market_retry_after_sec
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CalcCraftPreviewBody {
    #[serde(alias = "raw")]
    raw_text: String,
    #[serde(default)]
    slot_name: Option<String>,
    #[serde(default)]
    mod_id: String,
    #[serde(default)]
    mod_text: String,
}

pub(super) async fn api_calc_craft_preview(
    State(rt): State<SharedRuntime>,
    Json(body): Json<CalcCraftPreviewBody>,
) -> Json<Value> {
    let cleaned_raw = strip_unusable_warning(&body.raw_text);
    if cleaned_raw.trim().is_empty() {
        return Json(json!({ "ok": false, "error": "Empty item text" }));
    }
    if body.mod_id.trim().is_empty() && body.mod_text.trim().is_empty() {
        return Json(json!({ "ok": false, "error": "Missing modId or modText" }));
    }
    let st = rt.pob_engine.status();
    if !st.ready {
        return Json(json!({
            "ok": false,
            "ready": false,
            "booting": st.booting,
            "error": st.error.unwrap_or_else(|| "PoB2 engine is still booting".to_string())
        }));
    }

    let req = PobCraftPreviewRequest {
        raw_text: cleaned_raw,
        slot_name: body.slot_name,
        mod_id: body.mod_id,
        mod_text: body.mod_text,
    };

    let rt_bg = rt.clone();
    let res = tokio::task::spawn_blocking(move || {
        sync_live_to_pob(&rt_bg, false)?;
        rt_bg
            .pob_engine
            .preview_craft_mod(req, Duration::from_secs(10))
    })
    .await
    .map_err(|e| format!("spawn_blocking join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok(preview) => Json(serde_json::to_value(preview).unwrap_or_else(|_| json!({ "ok": false }))),
        Err(err) => Json(json!({ "ok": false, "ready": true, "error": err })),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct AdvisorUniquesQuery {
    #[serde(default)]
    slot: Option<String>,
    #[serde(default)]
    max_level: Option<u32>,
    #[serde(default)]
    limit: Option<u32>,
    #[serde(default)]
    mode: Option<String>,
}

pub(super) async fn api_calc_advisor_uniques(
    State(rt): State<SharedRuntime>,
    Query(q): Query<AdvisorUniquesQuery>,
) -> Json<Value> {
    let st = rt.pob_engine.status();
    if !st.ready {
        return Json(json!({
            "ok": false,
            "ready": false,
            "booting": st.booting,
            "error": st.error.unwrap_or_else(|| "PoB2 engine is still booting".to_string())
        }));
    }

    // Ensure poe2scout Exalted/Divine prices are warm (non-blocking async)
    ensure_price_cache(&rt, false).await;
    let league = current_league(&rt);
    let price_snapshot = rt.price_cache.read().map(|c| c.clone()).unwrap_or_default();
    let rt_bg = rt.clone();

    let res = tokio::task::spawn_blocking(move || {
        let sheet = sync_live_to_pob(&rt_bg, false)?;
        let sim = rt_bg.pob_engine.simulate_uniques(
            PobUniqueAdvisorRequest {
                slot_name: q.slot.filter(|s| !s.trim().is_empty()),
                max_level: Some(q.max_level.unwrap_or(sheet.level)),
                limit: Some(q.limit.unwrap_or(18).clamp(1, 50)),
                mode: q.mode.filter(|s| !s.trim().is_empty()),
            },
            Duration::from_secs(25),
        )?;
        Ok::<_, String>(enrich_unique_recommendations(sim, &price_snapshot, &league))
    })
    .await
    .map_err(|e| format!("spawn_blocking join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok(advisor) => Json(json!({ "ok": true, "ready": true, "advisor": advisor })),
        Err(err) => Json(json!({ "ok": false, "ready": true, "error": err })),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct AdvisorRunesQuery {
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    slot: Option<String>,
    #[serde(default)]
    limit: Option<u32>,
}

pub(super) fn enrich_rune_recommendations(
    advisor: &mut PobRuneAdvisorResult,
    price_cache: &crate::state::PriceCache,
    league: &str,
) {
    let div_rate = if price_cache.divine_price.is_finite() && price_cache.divine_price > 1.0 {
        price_cache.divine_price
    } else {
        300.0
    };
    let artificer_ex_opt = lookup_currency_ex_sync(price_cache, "Artificer's Orb")
        .filter(|v| v.is_finite() && *v > 0.0);
    for rec in &mut advisor.recommendations {
        if let Some(rune_ex) = lookup_currency_ex_sync(price_cache, &rec.rune_name)
            .filter(|v| v.is_finite() && *v > 0.0)
        {
            let total_ex_opt = if rec.needs_artificer_orb {
                artificer_ex_opt.map(|art| rune_ex + art)
            } else {
                Some(rune_ex)
            };
            if let Some(ex) = total_ex_opt {
                let ex_r = if ex < 1.0 {
                    (ex * 10000.0).round() / 10000.0
                } else {
                    (ex * 100.0).round() / 100.0
                };
                let div_r = (ex / div_rate * 1000.0).round() / 1000.0;
                rec.cost_ex = Some(ex_r);
                rec.cost_div = Some(div_r);
                let gain = if rec.composite_score > 0.0 {
                    rec.composite_score
                } else {
                    rec.clear_dps_pct
                };
                if gain.is_finite() && gain > 0.0 {
                    rec.gain_per_exalt = Some(((gain / ex.max(0.5)) * 100.0).round() / 100.0);
                }
            }
        }
        let item_cls = if rec.augment_type.trim().is_empty() {
            "Socketable"
        } else {
            rec.augment_type.as_str()
        };
        rec.trade_url = Some(build_trade2_url(
            league,
            &rec.rune_name,
            "",
            "Currency",
            item_cls,
        ));
    }
}

fn emotion_tier_rank(name: &str) -> u8 {
    let lo = name.trim().to_ascii_lowercase();
    if lo.contains("isolation") {
        13
    } else if lo.contains("suffering") {
        12
    } else if lo.contains("fear") {
        11
    } else if lo.contains("contempt") {
        10
    } else if lo.contains("ferocity") {
        9
    } else if lo.contains("melancholy") {
        8
    } else if lo.contains("despair") {
        7
    } else if lo.contains("disgust") {
        6
    } else if lo.contains("envy") {
        5
    } else if lo.contains("paranoia") {
        4
    } else if lo.contains("greed") {
        3
    } else if lo.contains("guilt") {
        2
    } else if lo.contains("ire") {
        1
    } else {
        0
    }
}

pub(super) fn enrich_anoint_recommendations(
    advisor: &mut PobAnointRankResult,
    price_cache: &crate::state::PriceCache,
    league: &str,
) {
    let div_rate = if price_cache.divine_price.is_finite() && price_cache.divine_price > 1.0 {
        price_cache.divine_price
    } else {
        300.0
    };
    for rec in &mut advisor.recommendations {
        let mut sum_ex = 0.0_f64;
        let mut found_count = 0usize;
        let mut priciest_em: Option<(f64, &str)> = None;
        let mut highest_tier_em: Option<(u8, &str)> = None;

        for em in &rec.recipe {
            let tier = emotion_tier_rank(em);
            if highest_tier_em.map(|(t, _)| tier > t).unwrap_or(true) {
                highest_tier_em = Some((tier, em.as_str()));
            }
            if let Some(px) =
                lookup_currency_ex_sync(price_cache, em).filter(|v| v.is_finite() && *v > 0.0)
            {
                sum_ex += px;
                found_count += 1;
                if priciest_em.map(|(p, _)| px > p).unwrap_or(true) {
                    priciest_em = Some((px, em.as_str()));
                }
            }
        }

        if !rec.recipe.is_empty() && found_count == rec.recipe.len() && sum_ex > 0.0 {
            let ex_r = if sum_ex < 1.0 {
                (sum_ex * 10000.0).round() / 10000.0
            } else {
                (sum_ex * 100.0).round() / 100.0
            };
            let div_r = (sum_ex / div_rate * 1000.0).round() / 1000.0;
            rec.cost_ex = Some(ex_r);
            rec.cost_div = Some(div_r);
            let gain = if rec.composite_score > 0.0 {
                rec.composite_score
            } else {
                rec.clear_dps_pct
            };
            if gain > 0.0 {
                rec.gain_per_exalt = Some(((gain / sum_ex.max(0.5)) * 100.0).round() / 100.0);
            }
        }

        if let Some(target_em) = priciest_em
            .map(|(_, s)| s)
            .or_else(|| highest_tier_em.map(|(_, s)| s))
        {
            let canonical = canonical_emotion_display_name(target_em);
            rec.trade_url = Some(build_trade2_url(
                league,
                &canonical,
                "",
                "Currency",
                "Delirium",
            ));
        }
    }
}

pub(super) async fn api_calc_advisor_runes(
    State(rt): State<SharedRuntime>,
    Query(q): Query<AdvisorRunesQuery>,
) -> Json<Value> {
    let st = rt.pob_engine.status();
    if !st.ready {
        return Json(json!({
            "ok": false,
            "ready": false,
            "booting": st.booting,
            "error": st.error.unwrap_or_else(|| "PoB2 engine is still booting".to_string())
        }));
    }

    ensure_price_cache(&rt, false).await;
    let league = current_league(&rt);
    let price_snapshot = rt.price_cache.read().map(|c| c.clone()).unwrap_or_default();

    let rt_bg = rt.clone();
    let req = PobRuneAdvisorRequest {
        mode: q.mode.unwrap_or_else(|| "balanced".to_string()),
        slot_name: q.slot.filter(|s| !s.trim().is_empty()),
        limit: Some(q.limit.unwrap_or(20).clamp(1, 40)),
    };

    let res = tokio::task::spawn_blocking(move || {
        sync_live_to_pob(&rt_bg, false)?;
        let mut advisor = rt_bg.pob_engine.recommend_runes(req, Duration::from_secs(25))?;
        enrich_rune_recommendations(&mut advisor, &price_snapshot, &league);
        Ok::<_, String>(advisor)
    })
    .await
    .map_err(|e| format!("spawn_blocking join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok(advisor) => Json(json!({
            "ok": advisor.error.is_none(),
            "ready": true,
            "advisor": advisor
        })),
        Err(err) => Json(json!({ "ok": false, "ready": true, "error": err })),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct AdvisorAnointsQuery {
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    limit: Option<u32>,
}

pub(super) async fn api_calc_advisor_anoints(
    State(rt): State<SharedRuntime>,
    Query(q): Query<AdvisorAnointsQuery>,
) -> Json<Value> {
    let st = rt.pob_engine.status();
    if !st.ready {
        return Json(json!({
            "ok": false,
            "ready": false,
            "booting": st.booting,
            "error": st.error.unwrap_or_else(|| "PoB2 engine is still booting".to_string())
        }));
    }

    ensure_price_cache(&rt, false).await;
    let league = current_league(&rt);
    let price_snapshot = rt.price_cache.read().map(|c| c.clone()).unwrap_or_default();

    let rt_bg = rt.clone();
    let req = PobAnointRankRequest {
        mode: q.mode.unwrap_or_else(|| "balanced".to_string()),
        limit: Some(q.limit.unwrap_or(20).clamp(1, 50)),
    };

    let res = tokio::task::spawn_blocking(move || {
        sync_live_to_pob(&rt_bg, false)?;
        let mut advisor = rt_bg.pob_engine.rank_anoints(req, Duration::from_secs(30))?;
        enrich_anoint_recommendations(&mut advisor, &price_snapshot, &league);
        Ok::<_, String>(advisor)
    })
    .await
    .map_err(|e| format!("spawn_blocking join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok(advisor) => Json(json!({
            "ok": advisor.error.is_none(),
            "ready": true,
            "advisor": advisor
        })),
        Err(err) => Json(json!({ "ok": false, "ready": true, "error": err })),
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct NodePowerQuery {
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    limit: Option<u32>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct NodePowerBody {
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    limit: Option<u32>,
    #[serde(default)]
    node_ids: Vec<u32>,
    #[serde(default)]
    string_ids: Vec<String>,
}

async fn run_node_power(rt: SharedRuntime, req: PobNodePowerRequest) -> Json<Value> {
    let st = rt.pob_engine.status();
    if !st.ready {
        return Json(json!({
            "ok": false,
            "ready": false,
            "booting": st.booting,
            "error": st.error.unwrap_or_else(|| "PoB2 engine is still booting".to_string())
        }));
    }

    let rt_bg = rt.clone();
    let res = tokio::task::spawn_blocking(move || {
        sync_live_to_pob(&rt_bg, false)?;
        rt_bg
            .pob_engine
            .compute_node_power(req, Duration::from_secs(20))
    })
    .await
    .map_err(|e| format!("spawn_blocking join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok(power) => Json(json!({
            "ok": power.error.is_none(),
            "ready": true,
            "power": power
        })),
        Err(err) => Json(json!({ "ok": false, "ready": true, "error": err })),
    }
}

pub(super) async fn api_calc_tree_node_power_get(
    State(rt): State<SharedRuntime>,
    Query(q): Query<NodePowerQuery>,
) -> Json<Value> {
    run_node_power(
        rt,
        PobNodePowerRequest {
            mode: q.mode.unwrap_or_else(|| "balanced".to_string()),
            limit: Some(q.limit.unwrap_or(120).clamp(1, 300)),
            node_ids: Vec::new(),
            string_ids: Vec::new(),
        },
    )
    .await
}

pub(super) async fn api_calc_tree_node_power_post(
    State(rt): State<SharedRuntime>,
    Json(body): Json<NodePowerBody>,
) -> Json<Value> {
    let mut node_ids = body.node_ids;
    node_ids.truncate(200);
    let mut string_ids = body.string_ids;
    string_ids.truncate(200);
    run_node_power(
        rt,
        PobNodePowerRequest {
            mode: body.mode.unwrap_or_else(|| "balanced".to_string()),
            limit: Some(body.limit.unwrap_or(120).clamp(1, 300)),
            node_ids,
            string_ids,
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_craft_with_action(
        craftable: bool,
        cost_ex: f64,
        hit_chance_pct: f64,
        ev_dps_pct: f64,
        ev_ehp_pct: f64,
        ev_score: f64,
    ) -> PobCraftAnalysisResult {
        let ev_per_exalt = if cost_ex > 0.0 && ev_score.is_finite() {
            Some((ev_score / cost_ex * 1000.0).round() / 1000.0)
        } else {
            None
        };
        PobCraftAnalysisResult {
            ok: true,
            craftable,
            lock_reason: (!craftable).then(|| "Corrupted".to_string()),
            actions: vec![CraftActionEv {
                id: "exalt_slam".to_string(),
                name: "Exalted Orb".to_string(),
                category: "currency".to_string(),
                currency_items: vec!["Exalted Orb".to_string()],
                ev_dps_pct,
                ev_ehp_pct,
                ev_score,
                hit_chance_pct,
                cost_ex: Some(cost_ex),
                cost_div: Some(cost_ex / 300.0),
                ev_per_exalt,
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn v810_buy_vs_craft_verdicts_cover_all_five_branches_and_nan_guards() {
        // 1. LOCKED_BUY
        let locked = sample_craft_with_action(false, 1.0, 25.0, 4.0, 2.0, 5.0);
        let v_locked = compute_buy_vs_craft_verdict(&locked, None, None, 300.0);
        assert_eq!(v_locked["verdict"], "LOCKED_BUY");
        assert_eq!(v_locked["liveMarketUsed"], false);

        // 2. BUY (expected hit cost 200 Ex >> upgrade comp 40 Ex)
        let exp_craft = sample_craft_with_action(true, 20.0, 10.0, 3.0, 1.0, 3.5);
        let buy_comp = BuyUpgradeCompSnapshot {
            cost_ex: 40.0,
            delta_dps_pct: 9.0,
            delta_ehp_pct: 4.0,
            score_per_ex: 0.275,
            item_name: "Storm Volley Crossbow".to_string(),
            trade_url: Some("https://www.pathofexile.com/trade2/search/poe2/Test".to_string()),
        };
        let v_buy = compute_buy_vs_craft_verdict(&exp_craft, None, Some(&buy_comp), 300.0);
        assert_eq!(v_buy["verdict"], "BUY");
        assert_eq!(v_buy["liveMarketUsed"], true);
        assert!(v_buy["expectedHitCostEx"].as_f64().unwrap() > 150.0);
        assert!(v_buy["craftVsBuyRatio"].as_f64().unwrap() > 1.2);

        // 3. CRAFT (+EV, 35% hit odds, 2 Ex step <= 35% of 40 Ex market comp)
        let good_craft = sample_craft_with_action(true, 2.0, 35.0, 5.5, 2.0, 6.5);
        let mkt = MarketCompSnapshot {
            fair_ex: 40.0,
            fast_ex: Some(30.0),
            high_ex: Some(55.0),
            confidence: "high".to_string(),
            listing_count: 8,
            trade_url: None,
        };
        let v_craft = compute_buy_vs_craft_verdict(&good_craft, Some(&mkt), None, 300.0);
        assert_eq!(v_craft["verdict"], "CRAFT");
        assert_eq!(v_craft["liveMarketUsed"], true);

        // 4. SELL_AND_BUY (fair_ex >= 20 Ex and low EV / low hit odds)
        let weak_craft = sample_craft_with_action(true, 10.0, 6.0, 0.2, 0.1, 0.25);
        let v_sell = compute_buy_vs_craft_verdict(&weak_craft, Some(&mkt), None, 300.0);
        assert_eq!(v_sell["verdict"], "SELL_AND_BUY");

        // 5. HOLD_OR_CRAFT (offline, no market comp yet)
        let v_hold = compute_buy_vs_craft_verdict(&good_craft, None, None, 300.0);
        assert_eq!(v_hold["verdict"], "HOLD_OR_CRAFT");
        assert_eq!(v_hold["liveMarketUsed"], false);
        assert!(v_hold["rationale"]
            .as_str()
            .unwrap()
            .contains("Check Market Comp"));

        // 6. NaN / Infinity safety — output JSON must never contain nulls for finite numeric fields
        let mut nan_craft = sample_craft_with_action(true, f64::NAN, f64::INFINITY, f64::NAN, f64::NEG_INFINITY, f64::NAN);
        nan_craft.actions[0].ev_per_exalt = Some(f64::INFINITY);
        let v_nan = compute_buy_vs_craft_verdict(&nan_craft, None, None, f64::NAN);
        assert!(v_nan["divRate"].as_f64().unwrap().is_finite());
        assert!(v_nan["singleStepCostEx"].as_f64().unwrap().is_finite());
        assert!(v_nan["expectedAttempts"].as_f64().unwrap().is_finite());
        assert!(
            v_nan["expectedHitCostEx"].is_null()
                || v_nan["expectedHitCostEx"]
                    .as_f64()
                    .map(|v| v.is_finite())
                    .unwrap_or(false)
        );
        assert!(v_nan["hitChancePct"].as_f64().unwrap().is_finite());
        assert!(v_nan["evDpsPct"].as_f64().unwrap().is_finite());
        assert!(v_nan["evEhpPct"].as_f64().unwrap().is_finite());
        assert!(v_nan["evScore"].as_f64().unwrap().is_finite());
    }

    #[test]
    fn v850_buy_vs_craft_ssot_harmonized_market_only_and_brick_guards() {
        let mkt_40 = MarketCompSnapshot {
            fair_ex: 40.0,
            fast_ex: Some(32.0),
            high_ex: Some(52.0),
            confidence: "high".to_string(),
            listing_count: 11,
            trade_url: Some("https://www.pathofexile.com/trade2/search/poe2/Test/abc".to_string()),
        };

        // 1. Brick warning on valuable item (>= 15 Ex) MUST return SELL_AND_BUY, NEVER CRAFT!
        let mut brick_craft = sample_craft_with_action(true, 2.0, 45.0, 6.0, 2.0, 7.0);
        brick_craft.actions[0].category = "chaos".to_string();
        brick_craft.actions[0].brick_warning = true;
        brick_craft.actions[0].warning = Some("Whittling targets +3 Projectile Skills".to_string());
        let v_brick_hi = compute_buy_vs_craft_verdict(&brick_craft, Some(&mkt_40), None, 300.0);
        assert_eq!(v_brick_hi["verdict"], "SELL_AND_BUY");
        assert_eq!(v_brick_hi["brickWarning"], true);

        // 2. Brick warning on sub-15 Ex item MUST STILL NEVER recommend CRAFT!
        let mkt_10 = MarketCompSnapshot {
            fair_ex: 10.0,
            fast_ex: Some(8.0),
            high_ex: Some(13.0),
            confidence: "medium".to_string(),
            listing_count: 4,
            trade_url: None,
        };
        let v_brick_lo = compute_buy_vs_craft_verdict(&brick_craft, Some(&mkt_10), None, 300.0);
        assert_ne!(v_brick_lo["verdict"], "CRAFT", "Active brickWarning must block CRAFT: {v_brick_lo}");

        // 3. Negligible craft upside (ev_score <= 0.05) on valuable item (>= 15 Ex) -> SELL_AND_BUY
        let zero_ev = sample_craft_with_action(true, 1.0, 30.0, 0.03, 0.02, 0.04);
        let v_zero_hi = compute_buy_vs_craft_verdict(&zero_ev, Some(&mkt_40), None, 300.0);
        assert_eq!(v_zero_hi["verdict"], "SELL_AND_BUY");

        // 4. expected_hit_cost_ex > fair_ex * 1.15:
        //    - fair_ex >= 25 && hit < 28% -> SELL_AND_BUY
        let costly_low_hit = sample_craft_with_action(true, 15.0, 20.0, 3.0, 1.0, 3.5);
        let v_costly_sell = compute_buy_vs_craft_verdict(&costly_low_hit, Some(&mkt_40), None, 300.0);
        assert_eq!(v_costly_sell["verdict"], "SELL_AND_BUY");

        //    - hit >= 28% (even if fair_ex >= 25) -> BUY
        let costly_hi_hit = sample_craft_with_action(true, 20.0, 35.0, 3.0, 1.0, 3.5);
        let v_costly_buy = compute_buy_vs_craft_verdict(&costly_hi_hit, Some(&mkt_40), None, 300.0);
        assert_eq!(v_costly_buy["verdict"], "BUY");

        //    - fair_ex < 25 && expected_hit_cost_ex > fair_ex * 1.15 -> BUY
        let mkt_18 = MarketCompSnapshot {
            fair_ex: 18.0,
            fast_ex: Some(15.0),
            high_ex: Some(22.0),
            confidence: "medium".to_string(),
            listing_count: 5,
            trade_url: None,
        };
        let v_mid_buy = compute_buy_vs_craft_verdict(&costly_low_hit, Some(&mkt_18), None, 300.0);
        assert_eq!(v_mid_buy["verdict"], "BUY");

        // 5. Low single-step entry cost (<= max(20, fair_ex) * 0.25) with ev_score >= 0.75 & hit >= 25% -> CRAFT
        //    (expected_hit_cost = 4.0 * (100/28) = 14.29 Ex, between 0.78*15=11.7 and 1.15*15=17.25)
        let low_step = sample_craft_with_action(true, 4.0, 28.0, 1.0, 0.5, 1.25);
        let mkt_15 = MarketCompSnapshot {
            fair_ex: 15.0,
            fast_ex: Some(12.0),
            high_ex: Some(18.0),
            confidence: "medium".to_string(),
            listing_count: 6,
            trade_url: None,
        };
        let v_step_craft = compute_buy_vs_craft_verdict(&low_step, Some(&mkt_15), None, 300.0);
        assert_eq!(v_step_craft["verdict"], "CRAFT");
        // Market band fields pass cleanly through currentItemMarket
        assert_eq!(v_step_craft["currentItemMarket"]["fastEx"], 12.0);
        assert_eq!(v_step_craft["currentItemMarket"]["highEx"], 18.0);
        assert_eq!(v_step_craft["currentItemMarket"]["listingCount"], 6);

        // 6. Brick warning also blocks clean_upgrade CRAFT branch!
        let buy_comp = BuyUpgradeCompSnapshot {
            cost_ex: 60.0,
            delta_dps_pct: 5.0,
            delta_ehp_pct: 2.0,
            score_per_ex: 0.10,
            item_name: "Safe Upgrade".to_string(),
            trade_url: None,
        };
        let v_upg_brick = compute_buy_vs_craft_verdict(&brick_craft, Some(&mkt_40), Some(&buy_comp), 300.0);
        assert_ne!(v_upg_brick["verdict"], "CRAFT", "Brick warning must block CRAFT even with clean_upgrade: {v_upg_brick}");
    }
}
