//! HTTP API routes for Tab 5: Omen Craft Studio (v9.0).
//! Bridges cached PoB2 catalogs/pools, native Rust Emulator/Calculator/Simulator/Recombinator,
//! warm PoB2 live build comparison (<15ms), live Trade 2 Instant Buyout comparison, and Craft Stash.

use crate::craft_sim::{
    apply_craft_action, apply_item_edit, apply_unveil_choice, build_method_catalog,
    build_omen_catalog, compute_local_stats, evaluate_recombinator_with_pools, load_craft_stash,
    run_craft_simulation, run_goal_calculator, save_craft_stash, CraftCalculateRequest,
    CraftEditRequest, CraftEmulateRequest, CraftGoalCondition, CraftGoalGroup, CraftGoalSpec,
    CraftItemState, CraftPriceTable, CraftRecombineRequest, CraftSimulateRequest, CraftStashEntry,
    FastRng,
};
use crate::http_api::current_league;
use crate::paths::craft_stash_path;
use crate::pob_engine::{
    build_equipment_filter_defaults, build_pseudo_mods_for_item, build_rare_price_check_query,
    match_item_mods_to_trade2, sync_live_to_pob, CraftBaseEntry, CraftStudioModPool,
    PobCraftParseRequest, PobCraftPoolRequest, PobItemCompareRequest, Trade2SelectedMod,
};
use crate::pricing::{ensure_price_cache, lookup_currency_ex_sync};
use crate::state::SharedRuntime;
use axum::extract::{Path as AxumPath, State};
use axum::Json;
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;

fn build_price_table(rt: &SharedRuntime) -> CraftPriceTable {
    let mut table = CraftPriceTable {
        divine_ex: 300.0,
        prices_ex: HashMap::new(),
    };
    let Ok(cache) = rt.price_cache.read() else {
        return table;
    };
    if cache.divine_price > 0.0 && cache.divine_price.is_finite() {
        table.divine_ex = cache.divine_price;
    }
    for (k, rec) in &cache.by_name {
        if rec.current_price > 0.0 && rec.current_price.is_finite() {
            table.prices_ex.insert(k.to_lowercase(), rec.current_price);
        }
    }
    // Resolve canonical method & omen currency names through pricing.rs alias resolver
    for m in build_method_catalog() {
        if let Some(px) = lookup_currency_ex_sync(&cache, &m.currency_name) {
            table.prices_ex.insert(m.currency_name.to_lowercase(), px);
        }
    }
    for o in build_omen_catalog() {
        if let Some(px) = lookup_currency_ex_sync(&cache, &o.name) {
            table.prices_ex.insert(o.name.to_lowercase(), px);
        }
    }
    for extra in [
        "Preserved Jawbone",
        "Ancient Jawbone",
        "Gnawed Jawbone",
        "Preserved Rib",
        "Ancient Rib",
        "Gnawed Rib",
        "Preserved Collarbone",
        "Ancient Collarbone",
        "Gnawed Collarbone",
        "Preserved Cranium",
        "Omen of Recombination",
    ] {
        if let Some(px) = lookup_currency_ex_sync(&cache, extra) {
            table.prices_ex.insert(extra.to_lowercase(), px);
        }
    }
    table
}

fn find_base_and_pool(
    rt: &SharedRuntime,
    base_name: &str,
    item_level: u32,
    include_pob_impact: bool,
    slot_name: Option<String>,
) -> Result<(Option<CraftBaseEntry>, CraftStudioModPool), String> {
    let catalog = rt
        .pob_engine
        .get_craft_base_catalog(Duration::from_secs(10))?;
    let base_entry = catalog
        .bases
        .into_iter()
        .find(|b| b.name.eq_ignore_ascii_case(base_name));
    let pool = rt.pob_engine.get_craft_mod_pool(
        PobCraftPoolRequest {
            base_name: base_name.to_string(),
            item_level: item_level.clamp(1, 100),
            include_pob_impact,
            slot_name,
        },
        Duration::from_secs(15),
    )?;
    if !pool.ok {
        return Err(pool
            .error
            .unwrap_or_else(|| "Unable to load mod pool".to_string()));
    }
    Ok((base_entry, pool))
}

pub(super) async fn api_craft_catalog(State(rt): State<SharedRuntime>) -> Json<Value> {
    let st = rt.pob_engine.status();
    if !st.ready {
        return Json(json!({
            "ok": false,
            "ready": false,
            "error": st.error.unwrap_or_else(|| "PoB2 engine is still booting".to_string())
        }));
    }
    ensure_price_cache(&rt, false).await;
    let prices = build_price_table(&rt);
    let rt_bg = rt.clone();
    let res = tokio::task::spawn_blocking(move || {
        rt_bg
            .pob_engine
            .get_craft_base_catalog(Duration::from_secs(10))
    })
    .await
    .map_err(|e| format!("join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok(cat) => Json(json!({
            "ok": cat.ok,
            "gamePatch": cat.game_patch,
            "weightSource": cat.weight_source,
            "weightCount": cat.weight_count,
            "overrideCount": cat.override_count,
            "bases": cat.bases,
            "essences": cat.essences,
            "methods": build_method_catalog(),
            "omens": build_omen_catalog(),
            "divineEx": prices.divine_ex,
            "pricesEx": prices.prices_ex,
        })),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CraftPoolBody {
    base_name: String,
    #[serde(default = "default_ilvl")]
    item_level: u32,
    #[serde(default = "default_true")]
    include_pob_impact: bool,
    #[serde(default)]
    slot_name: Option<String>,
}

fn default_ilvl() -> u32 {
    82
}
fn default_true() -> bool {
    true
}

pub(super) async fn api_craft_pool(
    State(rt): State<SharedRuntime>,
    Json(body): Json<CraftPoolBody>,
) -> Json<Value> {
    let st = rt.pob_engine.status();
    if !st.ready {
        return Json(json!({ "ok": false, "ready": false, "error": "PoB2 engine is still booting" }));
    }
    let rt_bg = rt.clone();
    let res = tokio::task::spawn_blocking(move || {
        if body.include_pob_impact {
            let _ = sync_live_to_pob(&rt_bg, false);
        }
        let (base_entry, pool) = find_base_and_pool(
            &rt_bg,
            &body.base_name,
            body.item_level,
            body.include_pob_impact,
            body.slot_name,
        )?;
        let (max_p, max_s) = if pool.max_prefixes == 0 && pool.max_suffixes == 0 {
            (3, 3)
        } else {
            (pool.max_prefixes, pool.max_suffixes)
        };
        let fresh_item = base_entry.as_ref().map(|b| {
            CraftItemState::from_base(b, pool.item_level, max_p, max_s)
        });
        let fresh_stats = fresh_item
            .as_ref()
            .map(|it| compute_local_stats(it, base_entry.as_ref()));
        let fresh_raw = fresh_item
            .as_ref()
            .map(|it| it.to_poe2_item_text(base_entry.as_ref(), false));
        Ok::<_, String>(json!({
            "ok": true,
            "base": base_entry,
            "pool": pool,
            "freshItem": fresh_item,
            "freshLocalStats": fresh_stats,
            "freshRawText": fresh_raw,
        }))
    })
    .await
    .map_err(|e| format!("join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok(v) => Json(v),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CraftParseBody {
    #[serde(alias = "raw")]
    raw_text: String,
    #[serde(default = "default_true")]
    include_pob_impact: bool,
}

pub(super) async fn api_craft_parse(
    State(rt): State<SharedRuntime>,
    Json(body): Json<CraftParseBody>,
) -> Json<Value> {
    if body.raw_text.trim().is_empty() {
        return Json(json!({ "ok": false, "error": "Empty item text" }));
    }
    let st = rt.pob_engine.status();
    if !st.ready {
        return Json(json!({ "ok": false, "ready": false, "error": "PoB2 engine is still booting" }));
    }
    let rt_bg = rt.clone();
    let res = tokio::task::spawn_blocking(move || {
        if body.include_pob_impact {
            let _ = sync_live_to_pob(&rt_bg, false);
        }
        let parsed = rt_bg.pob_engine.parse_craft_item(
            PobCraftParseRequest {
                raw_text: body.raw_text,
            },
            Duration::from_secs(10),
        )?;
        if !parsed.ok {
            return Err(parsed
                .error
                .unwrap_or_else(|| "Unable to parse PoE 2 item".to_string()));
        }
        let (base_entry, pool) = find_base_and_pool(
            &rt_bg,
            &parsed.base_name,
            parsed.item_level.max(1),
            body.include_pob_impact,
            None,
        )?;
        let item = CraftItemState::from_parsed(&parsed, Some(&pool));
        let local_stats = compute_local_stats(&item, base_entry.as_ref());
        let raw_text = item.to_poe2_item_text(base_entry.as_ref(), false);
        let raw_text_advanced = item.to_poe2_item_text(base_entry.as_ref(), true);
        Ok::<_, String>(json!({
            "ok": true,
            "parsed": parsed,
            "base": base_entry,
            "pool": pool,
            "item": item,
            "localStats": local_stats,
            "rawText": raw_text,
            "rawTextAdvanced": raw_text_advanced,
        }))
    })
    .await
    .map_err(|e| format!("join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok(v) => Json(v),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

pub(super) async fn api_craft_emulate(
    State(rt): State<SharedRuntime>,
    Json(req): Json<CraftEmulateRequest>,
) -> Json<Value> {
    if !rt.pob_engine.status().ready {
        return Json(json!({ "ok": false, "error": "PoB2 engine is still booting" }));
    }
    ensure_price_cache(&rt, false).await;
    let prices = build_price_table(&rt);
    let rt_bg = rt.clone();
    let res = tokio::task::spawn_blocking(move || {
        let (base_entry, pool) = find_base_and_pool(
            &rt_bg,
            &req.item.base_name,
            req.item.item_level.max(1),
            false,
            None,
        )?;
        let mut rng = req
            .seed
            .map(FastRng::from_seed)
            .unwrap_or_else(FastRng::from_entropy);
        let outcome = apply_craft_action(
            &req.item,
            &req.action,
            &req.omens,
            req.param.as_deref(),
            req.bypass_limits,
            base_entry.as_ref(),
            &pool,
            &prices,
            &mut rng,
        );
        Ok::<_, String>(serde_json::to_value(outcome).unwrap_or_else(|_| json!({"ok": false})))
    })
    .await
    .map_err(|e| format!("join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok(v) => Json(v),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CraftUnveilBody {
    item: CraftItemState,
    #[serde(default)]
    choice_index: Option<usize>,
    #[serde(default)]
    reroll: bool,
    #[serde(default)]
    seed: Option<u64>,
}

pub(super) async fn api_craft_unveil(
    State(rt): State<SharedRuntime>,
    Json(body): Json<CraftUnveilBody>,
) -> Json<Value> {
    if !rt.pob_engine.status().ready {
        return Json(json!({ "ok": false, "error": "PoB2 engine is still booting" }));
    }
    let prices = build_price_table(&rt);
    let rt_bg = rt.clone();
    let res = tokio::task::spawn_blocking(move || {
        let (base_entry, pool) = find_base_and_pool(
            &rt_bg,
            &body.item.base_name,
            body.item.item_level.max(1),
            false,
            None,
        )?;
        let mut rng = body
            .seed
            .map(FastRng::from_seed)
            .unwrap_or_else(FastRng::from_entropy);
        let outcome = apply_unveil_choice(
            &body.item,
            body.choice_index,
            body.reroll,
            base_entry.as_ref(),
            &pool,
            &prices,
            &mut rng,
        );
        Ok::<_, String>(serde_json::to_value(outcome).unwrap_or_else(|_| json!({"ok": false})))
    })
    .await
    .map_err(|e| format!("join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok(v) => Json(v),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

pub(super) async fn api_craft_edit(
    State(rt): State<SharedRuntime>,
    Json(req): Json<CraftEditRequest>,
) -> Json<Value> {
    if !rt.pob_engine.status().ready {
        return Json(json!({ "ok": false, "error": "PoB2 engine is still booting" }));
    }
    let prices = build_price_table(&rt);
    let rt_bg = rt.clone();
    let res = tokio::task::spawn_blocking(move || {
        let (base_entry, pool) = find_base_and_pool(
            &rt_bg,
            &req.item.base_name,
            req.item.item_level.max(1),
            false,
            None,
        )?;
        let outcome = apply_item_edit(&req, base_entry.as_ref(), &pool, &prices);
        Ok::<_, String>(serde_json::to_value(outcome).unwrap_or_else(|_| json!({"ok": false})))
    })
    .await
    .map_err(|e| format!("join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok(v) => Json(v),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CraftEvalBody {
    item: CraftItemState,
    #[serde(default)]
    slot_name: Option<String>,
}

/// Fast `<15ms` live PoB2 build comparison + Trade 2 instant search URL for the Craft Studio item.
pub(super) async fn api_craft_eval(
    State(rt): State<SharedRuntime>,
    Json(body): Json<CraftEvalBody>,
) -> Json<Value> {
    if !rt.pob_engine.status().ready {
        return Json(json!({ "ok": false, "ready": false, "error": "PoB2 engine is still booting" }));
    }
    let league = current_league(&rt);
    let rt_bg = rt.clone();
    let res = tokio::task::spawn_blocking(move || {
        let _ = sync_live_to_pob(&rt_bg, false);
        let catalog = rt_bg
            .pob_engine
            .get_craft_base_catalog(Duration::from_secs(10))?;
        let base_entry = catalog
            .bases
            .into_iter()
            .find(|b| b.name.eq_ignore_ascii_case(&body.item.base_name));
        let raw_text = body.item.to_poe2_item_text(base_entry.as_ref(), false);
        let cmp = rt_bg.pob_engine.compare_item(
            PobItemCompareRequest {
                raw_text: raw_text.clone(),
                slot_name: body.slot_name,
                simulate_fair_sockets: true,
            },
            Duration::from_secs(10),
        )?;

        let mut trade_url = String::new();
        if let Some(ref parsed) = cmp.parsed_item {
            let matched = match_item_mods_to_trade2(parsed);
            let pseudos = build_pseudo_mods_for_item(parsed);
            let eq_defs = build_equipment_filter_defaults(parsed);
            let selected: Vec<Trade2SelectedMod> = matched
                .iter()
                .take(4)
                .map(|m| Trade2SelectedMod {
                    stat_id: m.stat_id.clone(),
                    min: m.min_relaxed.or(m.min_exact),
                    max: m.max_relaxed.or(m.max_exact),
                })
                .collect();
            let _ = (pseudos, eq_defs);
            let q = build_rare_price_check_query(parsed, &selected, None, &league, false);
            trade_url = q.url;
        }

        let local_stats = compute_local_stats(&body.item, base_entry.as_ref());
        Ok::<_, String>(json!({
            "ok": true,
            "rawText": raw_text,
            "localStats": local_stats,
            "compare": cmp,
            "tradeUrl": trade_url,
        }))
    })
    .await
    .map_err(|e| format!("join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok(v) => Json(v),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

pub(super) async fn api_craft_calculate(
    State(rt): State<SharedRuntime>,
    Json(req): Json<CraftCalculateRequest>,
) -> Json<Value> {
    if !rt.pob_engine.status().ready {
        return Json(json!({ "ok": false, "error": "PoB2 engine is still booting" }));
    }
    ensure_price_cache(&rt, false).await;
    let prices = build_price_table(&rt);
    let rt_bg = rt.clone();
    let res = tokio::task::spawn_blocking(move || {
        let (base_entry, pool) = find_base_and_pool(
            &rt_bg,
            &req.item.base_name,
            req.item.item_level.max(1),
            true,
            None,
        )?;
        let out = run_goal_calculator(&req, base_entry.as_ref(), &pool, &prices);
        Ok::<_, String>(serde_json::to_value(out).unwrap_or_else(|_| json!({"ok": false})))
    })
    .await
    .map_err(|e| format!("join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok(v) => Json(v),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CraftAutoTargetBody {
    base_name: String,
    #[serde(default = "default_ilvl")]
    item_level: u32,
    #[serde(default = "default_target_count")]
    top_n: usize,
    #[serde(default = "default_max_tier")]
    max_tier_rank: u32,
    #[serde(default)]
    slot_name: Option<String>,
}

fn default_target_count() -> usize {
    3
}
fn default_max_tier() -> u32 {
    3
}

/// Omen-Exclusive: Auto-populates Calculator Goal groups straight from live PoB2 mod impact!
pub(super) async fn api_craft_auto_target(
    State(rt): State<SharedRuntime>,
    Json(body): Json<CraftAutoTargetBody>,
) -> Json<Value> {
    if !rt.pob_engine.status().ready {
        return Json(json!({ "ok": false, "error": "PoB2 engine is still booting" }));
    }
    let rt_bg = rt.clone();
    let res = tokio::task::spawn_blocking(move || {
        let _ = sync_live_to_pob(&rt_bg, false);
        let (_, pool) = find_base_and_pool(
            &rt_bg,
            &body.base_name,
            body.item_level,
            true,
            body.slot_name,
        )?;
        let mut ranked: Vec<_> = pool
            .groups
            .iter()
            .filter(|g| g.pool == "normal" && g.max_delta_score > 0.25)
            .collect();
        ranked.sort_by(|a, b| {
            b.max_delta_score
                .partial_cmp(&a.max_delta_score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let top_n = body.top_n.clamp(1, 5);
        let max_tier = body.max_tier_rank.clamp(1, 5);
        let mut conds = Vec::new();
        let mut labels = Vec::new();
        for g in ranked.into_iter().take(top_n) {
            conds.push(CraftGoalCondition {
                cond_type: "mod_group".to_string(),
                group: g.group.clone(),
                kind: Some(g.kind.clone()),
                max_tier_rank: Some(max_tier),
                ..Default::default()
            });
            labels.push(json!({
                "group": g.group,
                "kind": g.kind,
                "topText": g.top_text,
                "deltaDpsPct": g.max_delta_dps_pct,
                "deltaEhpPct": g.max_delta_ehp_pct,
                "deltaScore": g.max_delta_score,
            }));
        }
        let goal = CraftGoalSpec {
            groups: vec![CraftGoalGroup {
                op: if conds.len() >= 2 { "count".to_string() } else { "and".to_string() },
                min_matches: if conds.len() >= 2 { Some(1) } else { None },
                conditions: conds,
            }],
        };
        Ok::<_, String>(json!({
            "ok": true,
            "pobScored": pool.pob_scored,
            "goal": goal,
            "picked": labels,
        }))
    })
    .await
    .map_err(|e| format!("join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok(v) => Json(v),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

pub(super) async fn api_craft_simulate(
    State(rt): State<SharedRuntime>,
    Json(req): Json<CraftSimulateRequest>,
) -> Json<Value> {
    if !rt.pob_engine.status().ready {
        return Json(json!({ "ok": false, "error": "PoB2 engine is still booting" }));
    }
    ensure_price_cache(&rt, false).await;
    let prices = build_price_table(&rt);
    let rt_bg = rt.clone();
    let res = tokio::task::spawn_blocking(move || {
        let (base_entry, pool) = find_base_and_pool(
            &rt_bg,
            &req.recipe.base_name,
            req.recipe.item_level.max(1),
            true,
            None,
        )?;
        let out = run_craft_simulation(&req, base_entry.as_ref(), &pool, &prices);
        Ok::<_, String>(serde_json::to_value(out).unwrap_or_else(|_| json!({"ok": false})))
    })
    .await
    .map_err(|e| format!("join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok(v) => Json(v),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

pub(super) async fn api_craft_recombine(
    State(rt): State<SharedRuntime>,
    Json(req): Json<CraftRecombineRequest>,
) -> Json<Value> {
    if !rt.pob_engine.status().ready {
        return Json(json!({ "ok": false, "error": "PoB2 engine is still booting" }));
    }
    ensure_price_cache(&rt, false).await;
    let prices = build_price_table(&rt);
    let rt_bg = rt.clone();
    let res = tokio::task::spawn_blocking(move || {
        let same_base = req.item_b.base_name.is_empty()
            || req.item_a.base_name.eq_ignore_ascii_case(&req.item_b.base_name);
        let pool_a_ilvl = if same_base {
            req.item_a.item_level.max(req.item_b.item_level).max(1)
        } else {
            req.item_a.item_level.max(1)
        };
        let (_, pool_a) = find_base_and_pool(
            &rt_bg,
            &req.item_a.base_name,
            pool_a_ilvl,
            false,
            None,
        )?;
        let pool_b = if !same_base {
            find_base_and_pool(
                &rt_bg,
                &req.item_b.base_name,
                req.item_b.item_level.max(1),
                false,
                None,
            )
            .ok()
            .map(|(_, p)| p)
        } else {
            None
        };
        let out = evaluate_recombinator_with_pools(&req, &pool_a, pool_b.as_ref(), &prices);
        Ok::<_, String>(serde_json::to_value(out).unwrap_or_else(|_| json!({"ok": false})))
    })
    .await
    .map_err(|e| format!("join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok(v) => Json(v),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

pub(super) async fn api_craft_stash_get(State(rt): State<SharedRuntime>) -> Json<Value> {
    let path = craft_stash_path(&rt.paths);
    let stash = load_craft_stash(&path);
    Json(json!({ "ok": true, "items": stash.items }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CraftStashSaveBody {
    #[serde(default)]
    id: Option<String>,
    label: String,
    #[serde(default)]
    notes: String,
    item: CraftItemState,
}

pub(super) async fn api_craft_stash_save(
    State(rt): State<SharedRuntime>,
    Json(body): Json<CraftStashSaveBody>,
) -> Json<Value> {
    let path = craft_stash_path(&rt.paths);
    let mut stash = load_craft_stash(&path);
    let id = body.id.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| {
        format!("cs_{}", Utc::now().timestamp_millis())
    });
    let raw_text = body.item.to_poe2_item_text(None, false);
    let local_stats = compute_local_stats(&body.item, None);
    let entry = CraftStashEntry {
        id: id.clone(),
        label: body.label.trim().chars().take(80).collect(),
        notes: body.notes.trim().chars().take(240).collect(),
        saved_at: Utc::now().to_rfc3339(),
        item: body.item,
        raw_text,
        local_stats,
    };
    if let Some(existing) = stash.items.iter_mut().find(|e| e.id == id) {
        *existing = entry.clone();
    } else {
        stash.items.insert(0, entry.clone());
        stash.items.truncate(100);
    }
    match save_craft_stash(&path, &stash) {
        Ok(()) => Json(json!({ "ok": true, "entry": entry, "items": stash.items })),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

pub(super) async fn api_craft_stash_delete(
    State(rt): State<SharedRuntime>,
    AxumPath(id): AxumPath<String>,
) -> Json<Value> {
    let path = craft_stash_path(&rt.paths);
    let mut stash = load_craft_stash(&path);
    let before = stash.items.len();
    stash.items.retain(|e| e.id != id);
    if stash.items.len() == before {
        return Json(json!({ "ok": false, "error": "Stash item not found" }));
    }
    match save_craft_stash(&path, &stash) {
        Ok(()) => Json(json!({ "ok": true, "items": stash.items })),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}
