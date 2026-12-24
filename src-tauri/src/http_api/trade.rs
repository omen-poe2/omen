use super::current_league;
use crate::pob_engine::trade2::{
    build_default_price_check_selection, build_rare_price_check_query_with_options,
    Trade2PriceCheckOptions,
};
use crate::pob_engine::{
    build_equipment_filter_defaults, build_pseudo_mods_for_item, build_shopper_trade2_query,
    build_weighted_upgrade_query, compute_slot_priority_advisor, fetch_live_trade2_listings,
    fetch_upgrade_candidates_for_query, item_type_to_trade_category, match_item_mods_to_trade2,
    parse_shopper_prompt, slot_name_to_default_trade_category, sync_live_to_pob,
    PobBatchCompareRequest, PobBatchCompareResult, PobBatchItemInput, PobItemCompareRequest,
    PobParsedItemInfo, PobSlotDelta, PobSlotWeightsRequest, ShopperWantedMod,
    Trade2EquipmentFilterDefault, Trade2EquipmentFilters, Trade2MatchedMod, Trade2QueryOptions,
    Trade2SelectedMod, Trade2StatCatalog, Trade2UpgradeCandidate,
};
use crate::pricing::{
    ensure_price_cache, get_economy_rates_with_force, lookup_item_price_with_stack,
};
use crate::state::{AppRuntime, PriceHistoryEntry, SharedRuntime};
use axum::extract::{Query, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::time::Duration;

static POE2_LEAGUES_CACHE: once_cell::sync::Lazy<
    std::sync::Mutex<Option<(std::time::Instant, Vec<String>)>>,
> = once_cell::sync::Lazy::new(|| std::sync::Mutex::new(None));

pub(super) fn build_fallback_poe2_leagues(auto_league: &str) -> Vec<String> {
    let base = auto_league.trim();
    let base_lo = base.to_ascii_lowercase();
    let challenge = if base.is_empty()
        || base_lo == "standard"
        || base_lo == "hardcore"
        || base_lo.starts_with("hc ")
        || base_lo.starts_with("hardcore ")
        || base_lo.starts_with("ssf ")
    {
        "Conquerors of Wraeclast"
    } else {
        base
    };
    vec![
        challenge.to_string(),
        format!("Hardcore {}", challenge),
        format!("SSF {}", challenge),
        format!("HC SSF {}", challenge),
        "Standard".to_string(),
        "Hardcore".to_string(),
    ]
}

async fn fetch_all_poe2_leagues_cached(
    client: &reqwest::Client,
    auto_league: &str,
) -> Vec<String> {
    if let Ok(guard) = POE2_LEAGUES_CACHE.lock() {
        if let Some((ts, ref list)) = *guard {
            if ts.elapsed() < Duration::from_secs(900) && !list.is_empty() {
                return list.clone();
            }
        }
    }

    let mut fetched: Vec<String> = Vec::new();
    if let Ok(resp) = client
        .get("https://www.pathofexile.com/api/trade2/data/leagues")
        .header(
            "User-Agent",
            concat!("Omen-PoE2-Companion/", env!("CARGO_PKG_VERSION")),
        )
        .header("Accept", "application/json")
        .timeout(Duration::from_secs(3))
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(val) = resp.json::<Value>().await {
                if let Some(arr) = val.get("result").and_then(|v| v.as_array()) {
                    let mut seen = HashSet::new();
                    for entry in arr {
                        let realm = entry.get("realm").and_then(|v| v.as_str()).unwrap_or("poe2");
                        if !realm.eq_ignore_ascii_case("poe2") {
                            continue;
                        }
                        let id = entry.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
                        if !id.is_empty() && seen.insert(id.to_ascii_lowercase()) {
                            fetched.push(id.to_string());
                        }
                    }
                }
            }
        }
    }

    if !fetched.is_empty() {
        if let Ok(mut guard) = POE2_LEAGUES_CACHE.lock() {
            *guard = Some((std::time::Instant::now(), fetched.clone()));
        }
        return fetched;
    }

    build_fallback_poe2_leagues(auto_league)
}

pub(super) async fn api_league(State(rt): State<SharedRuntime>) -> Json<Value> {
    ensure_price_cache(&rt, false).await;
    let active_league = rt.active_league();
    let league_override = rt.configured_league_override();
    let c = rt.price_cache.read().unwrap();
    Json(json!({
        "ok": c.loaded,
        "league": active_league,
        "leagueOverride": league_override,
        "divinePrice": c.divine_price,
        "chaosDivinePrice": c.chaos_divine_price,
        "itemCount": c.item_count,
        "error": c.error
    }))
}

pub(super) async fn api_leagues_get(State(rt): State<SharedRuntime>) -> Json<Value> {
    let active_league = rt.active_league();
    let league_override = rt.configured_league_override();
    let auto_league = rt.auto_detected_league();
    let mut leagues = fetch_all_poe2_leagues_cached(&rt.http_client, &auto_league).await;
    if !active_league.is_empty()
        && !leagues
            .iter()
            .any(|l| l.eq_ignore_ascii_case(&active_league))
    {
        leagues.insert(0, active_league.clone());
    }
    Json(json!({
        "ok": true,
        "activeLeague": active_league,
        "leagueOverride": league_override,
        "leagues": leagues
    }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct LeaguePostBody {
    #[serde(default)]
    league: Option<String>,
}

pub(super) async fn api_league_post(
    State(rt): State<SharedRuntime>,
    Json(body): Json<LeaguePostBody>,
) -> Json<Value> {
    let raw = body.league.unwrap_or_default();
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(80)
        .collect();
    let new_override = if cleaned.is_empty() || cleaned.eq_ignore_ascii_case("auto") {
        None
    } else {
        Some(cleaned)
    };

    if let Ok(mut cfg) = rt.config.write() {
        cfg.league_override = new_override.clone();
    }
    rt.save_config();

    let effective_league = rt.active_league();
    if let Ok(mut pc) = rt.price_cache.write() {
        pc.loaded = false;
        pc.loaded_at = None;
        pc.league = effective_league.clone();
        pc.divine_price = 0.0;
        pc.chaos_divine_price = 0.0;
        pc.by_name.clear();
        pc.by_text.clear();
        pc.history_lru.clear();
        pc.item_count = 0;
        pc.error.clear();
    }
    if let Ok(mut lv) = rt.live.write() {
        lv.league = effective_league.clone();
    }
    rt.bump_state_rev();
    rt.save_live_state(true);

    Json(json!({
        "ok": true,
        "league": effective_league,
        "leagueOverride": new_override
    }))
}

#[derive(Deserialize)]
pub(super) struct PriceQuery {
    name: Option<String>,
    #[serde(rename = "type")]
    base_type: Option<String>,
    rarity: Option<String>,
    #[serde(rename = "itemClass")]
    item_class: Option<String>,
    #[serde(default)]
    stack: Option<u32>,
}

pub(super) async fn api_price(State(rt): State<SharedRuntime>, Query(q): Query<PriceQuery>) -> Json<Value> {
    let res = lookup_item_price_with_stack(
        &rt,
        q.name.as_deref().unwrap_or(""),
        q.base_type.as_deref().unwrap_or(""),
        q.rarity.as_deref().unwrap_or(""),
        q.item_class.as_deref().unwrap_or(""),
        q.stack.unwrap_or(1).max(1),
    )
    .await;
    Json(res)
}

#[derive(Deserialize, Default)]
pub(super) struct EconomyRatesQuery {
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    force: Option<String>,
}

pub(super) async fn api_economy_rates(
    State(rt): State<SharedRuntime>,
    Query(q): Query<EconomyRatesQuery>,
) -> Json<Value> {
    let cat = q.category.as_deref().unwrap_or("all");
    let force = q
        .force
        .as_deref()
        .map(|s| s == "1" || s.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    Json(get_economy_rates_with_force(&rt, cat, force).await)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CalcTradeUrlBody {
    #[serde(default, alias = "item")]
    parsed_item: Option<PobParsedItemInfo>,
    #[serde(default)]
    raw_text: Option<String>,
    #[serde(default)]
    selected_mods: Vec<Trade2SelectedMod>,
    #[serde(default)]
    equipment_filters: Option<Trade2EquipmentFilters>,
    #[serde(default)]
    include_base_type: bool,
    #[serde(default)]
    league: Option<String>,
    #[serde(default)]
    status_mode: Option<String>,
    #[serde(default)]
    corrupted: Option<bool>,
    #[serde(default)]
    sanctified: Option<bool>,
    #[serde(default)]
    ilvl_min: Option<u32>,
    #[serde(default)]
    quality_min: Option<u32>,
    #[serde(default)]
    any_explicit: Option<bool>,
}

impl CalcTradeUrlBody {
    fn price_check_options(&self) -> Trade2PriceCheckOptions {
        Trade2PriceCheckOptions {
            status_mode: self.status_mode.clone(),
            corrupted: self.corrupted,
            sanctified: self.sanctified,
            ilvl_min: self.ilvl_min,
            quality_min: self.quality_min,
            any_explicit: self.any_explicit,
        }
    }
}

async fn resolve_trade_url_inputs(
    rt: &SharedRuntime,
    body: &CalcTradeUrlBody,
) -> Result<
    (
        PobParsedItemInfo,
        Vec<Trade2SelectedMod>,
        Option<Trade2EquipmentFilters>,
        Vec<Trade2MatchedMod>,
        Vec<Trade2MatchedMod>,
        Vec<Trade2EquipmentFilterDefault>,
    ),
    String,
> {
    let parsed = if let Some(ref p) = body.parsed_item {
        p.clone()
    } else if let Some(ref raw) = body.raw_text {
        let cleaned = super::strip_unusable_warning(raw);
        let trimmed = cleaned.trim();
        if trimmed.is_empty() {
            return Err("rawText is empty".to_string());
        }
        let rt_bg = rt.clone();
        let raw_owned = trimmed.to_string();
        let cmp = tokio::task::spawn_blocking(move || {
            sync_live_to_pob(&rt_bg, false)?;
            rt_bg.pob_engine.compare_item(
                PobItemCompareRequest {
                    raw_text: raw_owned,
                    slot_name: None,
                    simulate_fair_sockets: false,
                },
                Duration::from_secs(10),
            )
        })
        .await
        .map_err(|e| format!("parse join error: {e}"))?
        .map_err(|e| format!("item parse error: {e}"))?;
        cmp.parsed_item
            .ok_or_else(|| cmp.error.unwrap_or_else(|| "Failed to parse rawText item".to_string()))?
    } else {
        return Err("Either parsedItem or rawText is required".to_string());
    };

    let mut matched = match_item_mods_to_trade2(&parsed);
    let pseudos = build_pseudo_mods_for_item(&parsed);
    let eq_defaults = build_equipment_filter_defaults(&parsed);
    // Align individual ele res defaultChecked with pseudo_total_elemental_resistance rule
    if pseudos
        .iter()
        .any(|p| p.default_checked && p.stat_id == "pseudo.pseudo_total_elemental_resistance")
    {
        for m in &mut matched {
            let lo = m.trade_text.to_ascii_lowercase();
            if lo.contains("fire resistance")
                || lo.contains("cold resistance")
                || lo.contains("lightning resistance")
                || lo.contains("all elemental resistances")
            {
                m.default_checked = false;
            }
        }
    }

    let (selected_mods, eq_filters) = if !body.selected_mods.is_empty() || body.equipment_filters.is_some() || body.parsed_item.is_some() {
        (body.selected_mods.clone(), body.equipment_filters.clone())
    } else {
        build_default_price_check_selection(&matched, &pseudos, &eq_defaults)
    };

    Ok((parsed, selected_mods, eq_filters, matched, pseudos, eq_defaults))
}

pub(super) async fn api_calc_trade_url(
    State(rt): State<SharedRuntime>,
    Json(body): Json<CalcTradeUrlBody>,
) -> Json<Value> {
    let league = body
        .league
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| current_league(&rt));
    let mut opts = body.price_check_options();
    let (parsed_item, selected_mods, eq_filters, matched_mods, pseudo_mods, eq_defaults) =
        match resolve_trade_url_inputs(&rt, &body).await {
            Ok(v) => v,
            Err(e) => return Json(json!({ "ok": false, "error": e })),
        };
    // Default uncorrupted rawText price-check queries to corrupted=false unless caller explicitly set corrupted
    if body.parsed_item.is_none() && opts.corrupted.is_none() && !parsed_item.corrupted {
        opts.corrupted = Some(false);
    }
    let include_base_type = body.include_base_type;

    let res = tokio::task::spawn_blocking(move || {
        build_rare_price_check_query_with_options(
            &parsed_item,
            &selected_mods,
            eq_filters.as_ref(),
            &league,
            include_base_type,
            &opts,
        )
    })
    .await;

    match res {
        Ok(q) => Json(json!({
            "ok": true,
            "url": q.url,
            "queryJson": q.query_json,
            "filterCount": q.filter_count,
            "complexityUsed": q.complexity_used,
            "tradeApiCategory": q.trade_api_category,
            "matchedMods": matched_mods,
            "pseudoMods": pseudo_mods,
            "equipmentDefaults": eq_defaults
        })),
        Err(e) => Json(json!({ "ok": false, "error": format!("trade url error: {e}") })),
    }
}

pub(super) async fn api_calc_trade_listings(
    State(rt): State<SharedRuntime>,
    Json(body): Json<CalcTradeUrlBody>,
) -> Json<Value> {
    // MEDIUM-4 fix: warm price cache BEFORE resolving league & building Trade 2 query URL!
    ensure_price_cache(&rt, false).await;
    let league = body
        .league
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| current_league(&rt));
    let league_q = league.clone();
    let mut opts = body.price_check_options();
    let (parsed_item, selected_mods, eq_filters, _, _, _) =
        match resolve_trade_url_inputs(&rt, &body).await {
            Ok(v) => v,
            Err(e) => return Json(json!({ "ok": false, "error": e })),
        };
    // Default uncorrupted rawText price-check queries to corrupted=false unless caller explicitly set corrupted
    if body.parsed_item.is_none() && opts.corrupted.is_none() && !parsed_item.corrupted {
        opts.corrupted = Some(false);
    }
    let hist_name = if !parsed_item.title.is_empty() {
        parsed_item.title.clone()
    } else {
        parsed_item.name.clone()
    };
    let hist_base = parsed_item.base_name.clone();
    let hist_rarity = parsed_item.rarity.clone();
    let include_base_type = body.include_base_type;

    let query_res = tokio::task::spawn_blocking(move || {
        build_rare_price_check_query_with_options(
            &parsed_item,
            &selected_mods,
            eq_filters.as_ref(),
            &league_q,
            include_base_type,
            &opts,
        )
    })
    .await;

    let q = match query_res {
        Ok(q) => q,
        Err(e) => {
            return Json(json!({ "ok": false, "error": format!("trade query build error: {e}") }))
        }
    };

    let price_snapshot = rt.price_cache.read().map(|c| c.clone()).unwrap_or_default();
    let res = fetch_live_trade2_listings(
        &rt.http_client,
        &league,
        &q.query_json,
        &q.url,
        &price_snapshot,
    )
    .await;

    if res.ok && (!hist_name.trim().is_empty() || !hist_base.trim().is_empty()) {
        let first_icon = res.listings.iter().find_map(|l| l.icon_url.clone());
        let now_ms = AppRuntime::now_ms();
        let entry_id = body
            .raw_text
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|raw| format!("fp:{}:{now_ms}", super::calc::item_mod_fingerprint(raw)))
            .unwrap_or_default();
        rt.record_price_history(PriceHistoryEntry {
            id: entry_id,
            ts_ms: now_ms,
            name: hist_name,
            base_name: hist_base,
            rarity: hist_rarity,
            slot_name: String::new(),
            icon_url: first_icon,
            verdict: String::new(),
            clear_dps_pct: 0.0,
            ehp_pct: 0.0,
            fast_ex: res.fast_ex,
            fair_ex: res.fair_ex,
            high_ex: res.high_ex,
            fair_display: res.fair_display.clone().or_else(|| res.median_price_display.clone()),
            confidence: res.confidence.clone(),
            fair_tag: res.fair_tag.clone(),
            trade_url: res.trade_url.clone(),
            listing_count: res.listings.len(),
        });
    }

    Json(serde_json::to_value(res).unwrap_or_else(|_| json!({ "ok": false, "error": "serialization error" })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SlotWeightsQuery {
    slot: String,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    max_price: Option<u32>,
    #[serde(default)]
    item_category: Option<String>,
}

pub(super) async fn api_calc_slot_weights(
    State(rt): State<SharedRuntime>,
    Query(q): Query<SlotWeightsQuery>,
) -> Json<Value> {
    if q.slot.trim().is_empty() {
        return Json(json!({ "ok": false, "error": "Missing slot parameter" }));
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
    let mode = q.mode.unwrap_or_else(|| "balanced".to_string());
    let rt_bg = rt.clone();

    let res = tokio::task::spawn_blocking(move || {
        let sheet = sync_live_to_pob(&rt_bg, false)?;
        let weights = rt_bg.pob_engine.compute_slot_weights(
            PobSlotWeightsRequest {
                slot_name: q.slot,
                mode,
                item_category: q.item_category,
                max_mods: Some(36),
            },
            Duration::from_secs(20),
        )?;
        let trade_query = build_weighted_upgrade_query(
            &weights,
            &league,
            &Trade2QueryOptions {
                max_level: Some(sheet.level),
                max_price: q.max_price,
                max_price_currency: None,
                status: Some("securable".to_string()),
                min_weight: None,
                non_unique_only: true,
                ..Default::default()
            },
        );
        Ok::<_, String>((weights, trade_query))
    })
    .await
    .map_err(|e| format!("spawn_blocking join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok((weights, trade_query)) => Json(json!({
            "ok": weights.error.is_none(),
            "ready": true,
            "weights": weights,
            "tradeQuery": trade_query
        })),
        Err(err) => Json(json!({ "ok": false, "ready": true, "error": err })),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct AdvisorSlotsQuery {
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    max_price: Option<u32>,
}

pub(super) async fn api_calc_advisor_slots(
    State(rt): State<SharedRuntime>,
    Query(q): Query<AdvisorSlotsQuery>,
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

    let league = current_league(&rt);
    let mode = q.mode.unwrap_or_else(|| "balanced".to_string());
    let rt_bg = rt.clone();

    let res = tokio::task::spawn_blocking(move || {
        let sheet = sync_live_to_pob(&rt_bg, false)?;
        compute_slot_priority_advisor(&rt_bg.pob_engine, &sheet, &league, &mode, q.max_price)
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
pub(super) struct MarketUpgradesBody {
    #[serde(default)]
    prompt: Option<String>,
    #[serde(default)]
    slot: Option<String>,
    #[serde(default)]
    item_category: Option<String>,
    #[serde(default)]
    base_type: Option<String>,
    #[serde(default)]
    unique_name: Option<String>,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    max_price: Option<f64>,
    #[serde(default)]
    max_price_currency: Option<String>,
    #[serde(default, alias = "maxBudgetEx")]
    max_price_ex: Option<f64>,
    #[serde(default)]
    max_req_level: Option<u32>,
    #[serde(default)]
    min_gain_pct: Option<f64>,
    #[serde(default)]
    require_fit: Option<bool>,
    #[serde(default)]
    fair_sockets: Option<bool>,
    #[serde(default)]
    non_unique_only: Option<bool>,
    #[serde(default)]
    instant_buyout_only: Option<bool>,
    #[serde(default)]
    exclude_corrupted: Option<bool>,
    #[serde(default)]
    party_mode: Option<bool>,
    #[serde(default)]
    sort_by: Option<String>,
    #[serde(default)]
    max_candidates: Option<usize>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct MarketUpgradeRankedItem {
    pub(super) id: String,
    pub(super) item_name: String,
    pub(super) base_type: String,
    pub(super) rarity: String,
    pub(super) slot_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) icon_url: Option<String>,
    pub(super) price: f64,
    pub(super) currency: String,
    pub(super) price_display: String,
    pub(super) exalted_equiv: Option<f64>,
    pub(super) age_label: String,
    pub(super) seller: String,
    pub(super) account_name: String,
    pub(super) instant_buyout: bool,
    pub(super) whisper: String,
    pub(super) item_raw: String,
    pub(super) shopper_verdict: String,
    pub(super) matched_wanted_count: usize,
    pub(super) total_wanted_count: usize,
    pub(super) matched_wanted_labels: Vec<String>,
    pub(super) corrupted: bool,
    pub(super) ilvl: u32,
    pub(super) req_level: u32,
    pub(super) levels_away: u32,
    pub(super) sockets: u32,
    pub(super) mode_gain_pct: f64,
    pub(super) gain_per_exalt: Option<f64>,
    pub(super) verdict: String,
    pub(super) clear_dps_pct: f64,
    pub(super) clear_dps_delta: f64,
    pub(super) boss_dps_pct: Option<f64>,
    pub(super) ehp_pct: f64,
    pub(super) ehp_delta: f64,
    pub(super) worst_max_hit_pct: f64,
    pub(super) worst_max_hit_delta: i64,
    pub(super) life_delta: i64,
    pub(super) es_delta: i64,
    pub(super) spirit_delta: i64,
    pub(super) fire_res_delta: i64,
    pub(super) cold_res_delta: i64,
    pub(super) light_res_delta: i64,
    pub(super) chaos_res_delta: i64,
    pub(super) fit_ok: bool,
    pub(super) warnings: Vec<String>,
    pub(super) fair_sockets_added: Vec<String>,
    pub(super) key_mods: Vec<String>,
}

pub(super) struct MarketUpgradeFilterOpts<'a> {
    pub(super) char_level: u32,
    pub(super) max_req_level: Option<u32>,
    pub(super) max_price_ex: Option<f64>,
    pub(super) min_gain_pct: f64,
    pub(super) require_fit: bool,
    pub(super) sort_by: &'a str,
    pub(super) wanted_mods: &'a [ShopperWantedMod],
}

fn strip_leading_pob_tags(line: &str) -> (&str, bool) {
    let mut s = line.trim();
    let mut has_rune_tag = false;
    while s.starts_with('{') {
        let Some(close_idx) = s.find('}') else {
            break;
        };
        if s[1..close_idx].trim().eq_ignore_ascii_case("rune") {
            has_rune_tag = true;
        }
        s = s[close_idx + 1..].trim_start();
    }
    (s, has_rune_tag)
}

fn is_pob_footer_flag(l_lo: &str) -> bool {
    matches!(
        l_lo,
        "corrupted" | "twice corrupted" | "sanctified" | "mirrored" | "unidentified"
    )
}

fn is_pob_header_or_metadata_line(l_lo: &str) -> bool {
    l_lo.starts_with("rarity:")
        || l_lo.starts_with("item class:")
        || l_lo.starts_with("item level:")
        || l_lo.starts_with("levelreq:")
        || l_lo.starts_with("requires:")
        || l_lo.starts_with("requires level")
        || l_lo.starts_with("quality:")
        || l_lo.starts_with("quality (")
        || l_lo.starts_with("sockets:")
        || l_lo.starts_with("rune:")
        || l_lo.starts_with("unique id:")
        || l_lo.starts_with("crafted:")
        || l_lo.starts_with("prefix:")
        || l_lo.starts_with("suffix:")
        || l_lo.starts_with("implicits:")
        || l_lo.starts_with("armour:")
        || l_lo.starts_with("armourbasepercentile:")
        || l_lo.starts_with("evasion:")
        || l_lo.starts_with("evasion rating:")
        || l_lo.starts_with("evasionbasepercentile:")
        || l_lo.starts_with("energy shield:")
        || l_lo.starts_with("energyshieldbasepercentile:")
        || l_lo.starts_with("runic ward:")
        || l_lo.starts_with("ward:")
        || l_lo.starts_with("wardbasepercentile:")
        || l_lo.starts_with("block chance:")
        || l_lo.starts_with("chance to block:")
        || l_lo.starts_with("physical damage:")
        || l_lo.starts_with("elemental damage:")
        || l_lo.starts_with("chaos damage:")
        || l_lo.starts_with("fire damage:")
        || l_lo.starts_with("cold damage:")
        || l_lo.starts_with("lightning damage:")
        || l_lo.starts_with("critical hit chance:")
        || l_lo.starts_with("critical strike chance:")
        || l_lo.starts_with("attacks per second:")
        || l_lo.starts_with("reload time:")
        || l_lo.starts_with("charm slots:")
        || l_lo.starts_with("talisman tier:")
        || l_lo.starts_with("spirit:")
        || l_lo.starts_with("bonded:")
        || l_lo.starts_with("radius:")
        || l_lo.starts_with("limited to:")
        || l_lo.starts_with("variant:")
        || l_lo.starts_with("selected variant:")
        || l_lo.starts_with("has alt variant")
        || l_lo.starts_with("league:")
        || l_lo.starts_with("catalyst:")
        || l_lo.starts_with("catalystquality:")
        || l_lo.starts_with("desecrated prefix")
        || l_lo.starts_with("desecrated suffix")
        || l_lo.starts_with("note:")
        || l_lo.starts_with("place into")
}

pub(super) fn extract_raw_item_mod_lines(item_raw: &str) -> Vec<String> {
    if !item_raw.contains("--------") {
        let raw_lines: Vec<&str> = item_raw
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        let implicits_idx = raw_lines
            .iter()
            .position(|l| l.to_ascii_lowercase().starts_with("implicits:"));
        let mut mods = Vec::new();
        let mut skip_header_name_lines: usize = 0;

        let slice = if let Some(idx) = implicits_idx {
            &raw_lines[idx + 1..]
        } else {
            &raw_lines[..]
        };

        for l in slice {
            let l_lo = l.to_ascii_lowercase();
            if implicits_idx.is_none() && l_lo.starts_with("rarity:") {
                let rar = l_lo.trim_start_matches("rarity:").trim();
                skip_header_name_lines = if rar == "normal" || rar == "magic" { 1 } else { 2 };
                continue;
            }
            if is_pob_footer_flag(&l_lo) {
                break;
            }
            if is_pob_header_or_metadata_line(&l_lo) {
                skip_header_name_lines = 0;
                continue;
            }
            if skip_header_name_lines > 0 {
                skip_header_name_lines -= 1;
                continue;
            }
            let (clean, has_rune_tag) = strip_leading_pob_tags(l);
            if has_rune_tag || clean.is_empty() {
                continue;
            }
            let clean_lo = clean.to_ascii_lowercase();
            if is_pob_footer_flag(&clean_lo) || is_pob_header_or_metadata_line(&clean_lo) {
                continue;
            }
            mods.push(clean.to_string());
        }
        return mods;
    }

    let sections: Vec<&str> = item_raw.split("--------").collect();
    let mut mods = Vec::new();
    for sec in sections.iter().skip(1) {
        let lines: Vec<&str> = sec
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .collect();
        if lines.is_empty() {
            continue;
        }
        let first_lo = lines[0].to_ascii_lowercase();
        if first_lo.starts_with("requires")
            || first_lo.starts_with("item level")
            || first_lo.starts_with("sockets")
            || first_lo.starts_with("quality")
            || first_lo.starts_with("physical damage")
            || first_lo.starts_with("elemental damage")
            || first_lo.starts_with("chaos damage:")
            || first_lo.starts_with("fire damage:")
            || first_lo.starts_with("cold damage:")
            || first_lo.starts_with("lightning damage:")
            || first_lo.starts_with("critical hit")
            || first_lo.starts_with("attacks per second")
            || first_lo.starts_with("reload time")
            || first_lo.starts_with("armour:")
            || first_lo.starts_with("evasion")
            || first_lo.starts_with("energy shield:")
            || first_lo.starts_with("runic ward:")
            || first_lo.starts_with("block chance:")
            || first_lo.starts_with("chance to block:")
            || first_lo.starts_with("charm slots:")
            || first_lo.starts_with("talisman tier:")
            || first_lo.starts_with("spirit:")
            || first_lo.starts_with("bonded:")
            || first_lo.starts_with("desecrated prefix")
            || first_lo.starts_with("desecrated suffix")
            || first_lo == "corrupted"
            || first_lo == "twice corrupted"
            || first_lo == "sanctified"
            || first_lo == "mirrored"
            || first_lo == "unidentified"
        {
            continue;
        }
        for l in lines {
            let l_lo = l.to_ascii_lowercase();
            if l_lo == "corrupted"
                || l_lo == "twice corrupted"
                || l_lo == "sanctified"
                || l_lo == "mirrored"
                || l_lo.starts_with("desecrated prefix")
                || l_lo.starts_with("desecrated suffix")
                || l_lo.starts_with("talisman tier:")
                || l_lo.starts_with("bonded:")
                || l.starts_with("Note:")
                || l.starts_with("Place into")
            {
                continue;
            }
            mods.push(l.to_string());
        }
    }
    mods
}

pub(super) fn match_wanted_mods_on_lines(
    mod_lines: &[String],
    wanted_mods: &[ShopperWantedMod],
    trade_api_category: &str,
) -> (usize, Vec<String>) {
    if wanted_mods.is_empty() {
        return (0, Vec::new());
    }
    let catalog = Trade2StatCatalog::global();
    let cat_opt = (!trade_api_category.is_empty()).then_some(trade_api_category);
    let mut matched_ids: HashSet<String> = HashSet::new();
    let mut matched_labels: Vec<String> = Vec::new();

    for line in mod_lines {
        let (stripped_tags, _) = strip_leading_pob_tags(line);
        let mut clean = stripped_tags.trim();
        loop {
            let next = clean
                .trim_end_matches("(implicit)")
                .trim_end_matches("(fractured)")
                .trim_end_matches("(crafted)")
                .trim_end_matches("(desecrated)")
                .trim_end_matches("(rune)")
                .trim_end_matches("(enchant)")
                .trim_end_matches("(mutated)")
                .trim_end_matches("(augmented)")
                .trim();
            if next.len() == clean.len() {
                break;
            }
            clean = next;
        }
        if clean.is_empty() {
            continue;
        }
        let clean_lo = clean.to_ascii_lowercase();
        for wm in wanted_mods {
            if matched_ids.contains(&wm.stat_id) {
                continue;
            }
            let direct_hit = if wm.stat_id == "pseudo.pseudo_total_elemental_resistance" {
                !clean_lo.contains("minion")
                    && !clean_lo.contains("allies")
                    && (clean_lo.contains("to fire resistance")
                        || clean_lo.contains("to cold resistance")
                        || clean_lo.contains("to lightning resistance")
                        || clean_lo.contains("to all elemental resistances")
                        || (clean_lo.contains(" and ")
                            && clean_lo.contains("resistance")
                            && (clean_lo.contains("fire")
                                || clean_lo.contains("cold")
                                || clean_lo.contains("lightning"))))
            } else {
                catalog
                    .find_stat(clean, "explicit", false, None, cat_opt)
                    .map(|(e, _)| e.id == wm.stat_id)
                    .unwrap_or(false)
                    || catalog
                        .find_stat(clean, "explicit", true, None, cat_opt)
                        .map(|(e, _)| e.id == wm.stat_id)
                        .unwrap_or(false)
                    || catalog
                        .find_stat(clean, "implicit", false, None, cat_opt)
                        .map(|(e, _)| {
                            e.id.split('.').nth(1) == wm.stat_id.split('.').nth(1)
                        })
                        .unwrap_or(false)
            };
            if direct_hit {
                matched_ids.insert(wm.stat_id.clone());
                matched_labels.push(wm.label.clone());
            }
        }
    }
    (matched_ids.len(), matched_labels)
}

#[allow(clippy::too_many_arguments)]
fn build_self_shopper_verdict(
    cand: &Trade2UpgradeCandidate,
    mode_gain_pct: f64,
    clear_dps_pct: f64,
    boss_dps_pct: Option<f64>,
    ehp_pct: f64,
    life_delta: i64,
    es_delta: i64,
    spirit_delta: i64,
    fire_res_delta: i64,
    cold_res_delta: i64,
    light_res_delta: i64,
    chaos_res_delta: i64,
    levels_away: u32,
    fit_ok: bool,
    verdict: &str,
    matched_labels: &[String],
    total_wanted: usize,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    let trade_tag = if cand.instant_buyout {
        format!("Instant Buy {}", cand.display)
    } else {
        format!("Whisper {}", cand.display)
    };
    parts.push(trade_tag);

    if total_wanted > 0 && !matched_labels.is_empty() {
        parts.push(format!(
            "Hits {}/{}: {}",
            matched_labels.len(),
            total_wanted,
            matched_labels.iter().take(3).cloned().collect::<Vec<_>>().join(", ")
        ));
    }

    let mut perf: Vec<String> = Vec::new();
    if clear_dps_pct.abs() >= 0.5 {
        perf.push(format!("{:+.1}% DPS", clear_dps_pct));
    }
    if let Some(boss) = boss_dps_pct.filter(|v| v.is_finite() && v.abs() >= 0.5) {
        perf.push(format!("{:+.1}% Boss", boss));
    }
    if ehp_pct.abs() >= 0.5 {
        perf.push(format!("{:+.1}% eHP", ehp_pct));
    }
    if !perf.is_empty() {
        parts.push(perf.join(" / "));
    } else if mode_gain_pct.abs() >= 0.2 {
        parts.push(format!("{:+.1}% score", mode_gain_pct));
    }

    let mut gains: Vec<String> = Vec::new();
    if cold_res_delta >= 8 { gains.push(format!("+{}% Cold", cold_res_delta)); }
    if fire_res_delta >= 8 { gains.push(format!("+{}% Fire", fire_res_delta)); }
    if light_res_delta >= 8 { gains.push(format!("+{}% Light", light_res_delta)); }
    if chaos_res_delta >= 5 { gains.push(format!("+{}% Chaos", chaos_res_delta)); }
    if spirit_delta >= 5 { gains.push(format!("+{} Spirit", spirit_delta)); }
    if life_delta >= 20 { gains.push(format!("+{} Life", life_delta)); }
    if es_delta >= 25 { gains.push(format!("+{} ES", es_delta)); }
    if !gains.is_empty() {
        parts.push(gains.into_iter().take(3).collect::<Vec<_>>().join(", "));
    }

    if !fit_ok {
        parts.push("BLOCKED (Needs Req/Fit)".to_string());
    } else if levels_away > 0 {
        parts.push(format!("Needs +{} lvl", levels_away));
    } else if verdict.eq_ignore_ascii_case("BLOCKED") {
        parts.push("BLOCKED (Needs Req/Fit)".to_string());
    } else {
        parts.push("Equip Now".to_string());
    }
    parts.join(" · ")
}

fn rank_party_shopper_candidates(
    candidates: &[Trade2UpgradeCandidate],
    slot_name: &str,
    trade_api_category: &str,
    char_level: u32,
    max_req_level: Option<u32>,
    max_price_ex: Option<f64>,
    wanted_mods: &[ShopperWantedMod],
) -> (Vec<MarketUpgradeRankedItem>, usize) {
    let mut ranked = Vec::new();
    let mut filtered_out = 0usize;

    for cand in candidates {
        if let Some(max_lvl) = max_req_level {
            if cand.req_level > max_lvl {
                filtered_out += 1;
                continue;
            }
        }
        if let Some(budget_ex) = max_price_ex {
            match cand.exalted_equiv {
                Some(ex) if ex <= budget_ex * 1.02 => {}
                _ => {
                    filtered_out += 1;
                    continue;
                }
            }
        }

        let mod_lines = extract_raw_item_mod_lines(&cand.item_raw);
        let (matched_cnt, matched_labels) =
            match_wanted_mods_on_lines(&mod_lines, wanted_mods, trade_api_category);
        let match_pct = if wanted_mods.is_empty() {
            100.0
        } else {
            ((matched_cnt as f64 / wanted_mods.len() as f64) * 100.0).round()
        };

        let trade_tag = if cand.instant_buyout {
            format!("Instant Buy {}", cand.display)
        } else {
            format!("Whisper {}", cand.display)
        };
        let mut verdict_parts = vec![trade_tag];
        if !wanted_mods.is_empty() {
            if !matched_labels.is_empty() {
                verdict_parts.push(format!(
                    "Matches {}/{}: {}",
                    matched_cnt,
                    wanted_mods.len(),
                    matched_labels.iter().take(3).cloned().collect::<Vec<_>>().join(", ")
                ));
            } else {
                verdict_parts.push("Matches Trade 2 filter".to_string());
            }
        }
        if cand.req_level > 0 {
            verdict_parts.push(format!("Req Lv {}", cand.req_level));
        }
        if cand.corrupted {
            verdict_parts.push("Corrupted".to_string());
        }
        let shopper_verdict = verdict_parts.join(" · ");

        ranked.push(MarketUpgradeRankedItem {
            id: cand.id.clone(),
            item_name: cand.item_name.clone(),
            base_type: cand.base_type.clone(),
            rarity: cand.rarity.clone(),
            slot_name: slot_name.to_string(),
            icon_url: cand.icon_url.clone(),
            price: cand.price,
            currency: cand.currency.clone(),
            price_display: cand.display.clone(),
            exalted_equiv: cand.exalted_equiv,
            age_label: cand.age_label.clone(),
            seller: cand.seller.clone(),
            account_name: cand.account_name.clone(),
            instant_buyout: cand.instant_buyout,
            whisper: cand.whisper.clone(),
            item_raw: cand.item_raw.clone(),
            shopper_verdict,
            matched_wanted_count: matched_cnt,
            total_wanted_count: wanted_mods.len(),
            matched_wanted_labels: matched_labels,
            corrupted: cand.corrupted,
            ilvl: cand.ilvl,
            req_level: cand.req_level,
            levels_away: cand.req_level.saturating_sub(char_level),
            sockets: cand.sockets,
            mode_gain_pct: match_pct,
            gain_per_exalt: None,
            verdict: "CUSTOM".to_string(),
            clear_dps_pct: 0.0,
            clear_dps_delta: 0.0,
            boss_dps_pct: None,
            ehp_pct: 0.0,
            ehp_delta: 0.0,
            worst_max_hit_pct: 0.0,
            worst_max_hit_delta: 0,
            life_delta: 0,
            es_delta: 0,
            spirit_delta: 0,
            fire_res_delta: 0,
            cold_res_delta: 0,
            light_res_delta: 0,
            chaos_res_delta: 0,
            fit_ok: true,
            warnings: Vec::new(),
            fair_sockets_added: Vec::new(),
            key_mods: mod_lines.into_iter().take(6).collect(),
        });
    }

    ranked.sort_by(|a, b| {
        b.matched_wanted_count
            .cmp(&a.matched_wanted_count)
            .then_with(|| {
                let pa = a.exalted_equiv.unwrap_or(f64::MAX);
                let pb = b.exalted_equiv.unwrap_or(f64::MAX);
                pa.partial_cmp(&pb).unwrap_or(std::cmp::Ordering::Equal)
            })
    });

    (ranked, filtered_out)
}

pub(super) fn normalize_market_slot(raw: Option<&str>) -> Result<String, String> {
    let s = raw.unwrap_or("Weapon 1").trim();
    if s.is_empty() {
        return Ok("Weapon 1".to_string());
    }
    let lo = s.to_ascii_lowercase();
    let normalized = match lo.as_str() {
        "weapon 1" | "weapon1" | "weapon" | "mainhand" | "crossbow" | "bow" | "staff" | "wand"
        | "quarterstaff" | "quarterstaves" | "warstaff" | "spear" | "mace" | "sword" | "axe"
        | "flail" | "dagger" | "claw" | "talisman" | "trap" => "Weapon 1",
        "weapon 2" | "weapon2" | "offhand" | "shield" | "shields" | "tower shield"
        | "tower shields" | "crest shield" | "crest shields" | "targe" | "targes" | "quiver"
        | "quivers" | "focus" | "foci" | "sceptre" | "buckler" | "bucklers" => "Weapon 2",
        "weapon 1 swap" | "weapon1swap" | "weapon swap" | "weapon swap 1" | "swap 1"
        | "mainhand swap" => "Weapon 1 Swap",
        "weapon 2 swap" | "weapon2swap" | "weapon swap 2" | "swap 2" | "offhand swap" => {
            "Weapon 2 Swap"
        }
        "helmet" | "helm" | "head" => "Helmet",
        "body armour" | "bodyarmour" | "body" | "chest" | "armour" => "Body Armour",
        "gloves" | "hands" => "Gloves",
        "boots" | "feet" => "Boots",
        "amulet" | "neck" => "Amulet",
        "ring 1" | "ring1" | "ring" => "Ring 1",
        "ring 2" | "ring2" => "Ring 2",
        "ring 3" | "ring3" => "Ring 3",
        "belt" | "waist" => "Belt",
        "flask" | "flasks" | "flask 1" | "flask1" | "life flask" => "Flask 1",
        "flask 2" | "flask2" | "mana flask" => "Flask 2",
        "charm" | "charms" | "charm 1" | "charm1" => "Charm 1",
        "charm 2" | "charm2" => "Charm 2",
        "charm 3" | "charm3" => "Charm 3",
        "jewel" | "jewels" => "Jewel",
        _ => {
            if let Some(rest) = lo.strip_prefix("jewel") {
                let id = rest.trim();
                if !id.is_empty()
                    && id
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                {
                    return Ok(format!("Jewel {}", id));
                }
            }
            return Err(format!("Unsupported market scan slot: '{s}'"));
        }
    };
    Ok(normalized.to_string())
}

/// Checks whether a candidate fits the character's attributes, Spirit, resist cap, main skill,
/// offhand setup, and (when `!allow_upcoming_level`) character level requirement using structured
/// PoB2 `PobSlotDelta` blocker flags plus fallback warning string checks.
pub(super) fn is_market_fit_ok(delta: &PobSlotDelta, allow_upcoming_level: bool) -> bool {
    if delta.has_attr_blocker
        || delta.has_spirit_blocker
        || delta.has_mana_blocker
        || delta.breaks_resist_cap
        || delta.unequips_offhand
        || delta.disables_main_skill
    {
        return false;
    }
    if !allow_upcoming_level && delta.has_level_blocker {
        return false;
    }
    if delta.verdict.eq_ignore_ascii_case("BLOCKED")
        && !(allow_upcoming_level && delta.has_level_blocker)
    {
        return false;
    }
    for w in &delta.warnings {
        let lo = w.to_ascii_lowercase();
        if lo.starts_with("short -")
            || lo.contains("spirit shortfall")
            || lo.contains("drops spirit")
            || lo.contains("unequips")
            || lo.contains("disables")
            || lo.contains("breaks resist")
            || (lo.contains("breaks ") && lo.contains("resistance"))
            || lo.contains("limited to ")
            || lo.contains("augment limit")
            || lo.contains("cannot survive")
            || lo.contains("cannot equip")
            || (!allow_upcoming_level && lo.contains("requires level"))
        {
            return false;
        }
    }
    true
}

/// Filters and ranks PoB2-simulated Trade 2 candidates strictly by real PoB2 gain, level cap,
/// budget, and Stat/Spirit fit (ZERO `ilvl` scoring or sorting bias).
pub(super) fn rank_market_upgrade_candidates(
    candidates: &[Trade2UpgradeCandidate],
    batch: &PobBatchCompareResult,
    opts: &MarketUpgradeFilterOpts<'_>,
) -> (Vec<MarketUpgradeRankedItem>, usize) {
    let mut cand_map: HashMap<&str, &Trade2UpgradeCandidate> = HashMap::with_capacity(candidates.len());
    for c in candidates {
        cand_map.insert(c.id.as_str(), c);
    }

    let mut ranked = Vec::new();
    let mut filtered_out = 0usize;

    for ev in &batch.results {
        let Some(cand) = cand_map.get(ev.id.as_str()) else {
            continue;
        };
        if !ev.ok {
            filtered_out += 1;
            continue;
        }
        let Some(ref delta) = ev.delta else {
            filtered_out += 1;
            continue;
        };

        let effective_req_lvl = ev
            .parsed_item
            .as_ref()
            .map(|p| p.requirements.level.max(cand.req_level))
            .unwrap_or(cand.req_level);

        if let Some(max_lvl) = opts.max_req_level {
            if effective_req_lvl > max_lvl {
                filtered_out += 1;
                continue;
            }
        }

        // Gate #3 C2: When user specifies a budget, reject BOTH over-budget AND unpriced/unknown-currency listings!
        if let Some(budget_ex) = opts.max_price_ex {
            match cand.exalted_equiv {
                Some(ex) if ex <= budget_ex * 1.02 => {}
                _ => {
                    filtered_out += 1;
                    continue;
                }
            }
        }

        let allow_upcoming_level = opts
            .max_req_level
            .map(|m| m > opts.char_level)
            .unwrap_or(false);
        let fit_ok = is_market_fit_ok(delta, allow_upcoming_level);
        if opts.require_fit && !fit_ok {
            filtered_out += 1;
            continue;
        }

        if !ev.mode_gain_pct.is_finite()
            || ev.mode_gain_pct < opts.min_gain_pct
            || (opts.min_gain_pct >= 0.0 && ev.mode_gain_pct <= 0.0)
        {
            filtered_out += 1;
            continue;
        }

        let gain_per_exalt = cand.exalted_equiv.filter(|&ex| ex > 0.0).map(|ex| {
            let v = ev.mode_gain_pct / ex.max(0.5);
            (v * 100.0).round() / 100.0
        });

        let mut fair_sockets_added: Vec<String> = Vec::new();
        if let Some(ref fc) = ev.fair_compare {
            if fc.added_quality > 0 {
                fair_sockets_added.push(format!("+{}% Quality", fc.added_quality));
            }
            let mut rune_counts: Vec<(String, usize)> = Vec::new();
            for r in &fc.added_runes {
                let trimmed = r.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if let Some(entry) = rune_counts.iter_mut().find(|(name, _)| name == trimmed) {
                    entry.1 += 1;
                } else {
                    rune_counts.push((trimmed.to_string(), 1));
                }
            }
            let rune_prefix = if fc.replaced_pre_socketed {
                "Re-socket "
            } else {
                ""
            };
            for (rune_name, count) in rune_counts {
                if count > 1 {
                    fair_sockets_added.push(format!("{rune_prefix}{count}× {rune_name}"));
                } else {
                    fair_sockets_added.push(format!("{rune_prefix}{rune_name}"));
                }
            }
            if let Some(ref anoint) = fc.copied_anoint {
                let nm = anoint.trim();
                if !nm.is_empty() {
                    fair_sockets_added.push(format!("Anoint: {nm}"));
                }
            }
            if let Some(ref cat) = fc.copied_catalyst {
                let ct = cat.trim();
                if !ct.is_empty() {
                    let q = fc.simulated_catalyst_quality;
                    if q > 0 {
                        fair_sockets_added.push(format!("+{q}% {ct} Catalyst"));
                    } else {
                        fair_sockets_added.push(format!("{ct} Catalyst"));
                    }
                }
            }
        }

        let all_mod_lines: Vec<String> = ev
            .parsed_item
            .as_ref()
            .map(|p| {
                p.mod_lines
                    .iter()
                    .filter(|m| {
                        !m.category.eq_ignore_ascii_case("rune")
                            && (!m.category.eq_ignore_ascii_case("enchant")
                                || m.line.starts_with("Allocates "))
                    })
                    .map(|m| m.line.clone())
                    .collect()
            })
            .unwrap_or_else(|| extract_raw_item_mod_lines(&cand.item_raw));

        let trade_cat_for_item = ev
            .parsed_item
            .as_ref()
            .map(|p| item_type_to_trade_category(&p.item_type, &p.sub_type))
            .unwrap_or("");
        let (matched_wanted_count, matched_wanted_labels) =
            match_wanted_mods_on_lines(&all_mod_lines, opts.wanted_mods, trade_cat_for_item);
        let key_mods: Vec<String> = all_mod_lines.into_iter().take(6).collect();
        let levels_away = effective_req_lvl.saturating_sub(opts.char_level);
        let shopper_verdict = build_self_shopper_verdict(
            cand,
            ev.mode_gain_pct,
            delta.clear_dps_pct,
            delta.boss_dps_pct,
            delta.ehp_pct,
            delta.life_delta,
            delta.es_delta,
            delta.spirit_delta,
            delta.fire_res_delta,
            delta.cold_res_delta,
            delta.light_res_delta,
            delta.chaos_res_delta,
            levels_away,
            fit_ok,
            &delta.verdict,
            &matched_wanted_labels,
            opts.wanted_mods.len(),
        );

        ranked.push(MarketUpgradeRankedItem {
            id: cand.id.clone(),
            item_name: cand.item_name.clone(),
            base_type: cand.base_type.clone(),
            rarity: cand.rarity.clone(),
            slot_name: ev.slot_name.clone(),
            icon_url: cand.icon_url.clone(),
            price: cand.price,
            currency: cand.currency.clone(),
            price_display: cand.display.clone(),
            exalted_equiv: cand.exalted_equiv,
            age_label: cand.age_label.clone(),
            seller: cand.seller.clone(),
            account_name: cand.account_name.clone(),
            instant_buyout: cand.instant_buyout,
            whisper: cand.whisper.clone(),
            item_raw: cand.item_raw.clone(),
            shopper_verdict,
            matched_wanted_count,
            total_wanted_count: opts.wanted_mods.len(),
            matched_wanted_labels,
            corrupted: cand.corrupted,
            ilvl: cand.ilvl,
            req_level: effective_req_lvl,
            levels_away,
            sockets: cand.sockets,
            mode_gain_pct: ev.mode_gain_pct,
            gain_per_exalt,
            verdict: delta.verdict.clone(),
            clear_dps_pct: delta.clear_dps_pct,
            clear_dps_delta: delta.clear_dps_delta,
            boss_dps_pct: delta.boss_dps_pct,
            ehp_pct: delta.ehp_pct,
            ehp_delta: delta.ehp_delta,
            worst_max_hit_pct: delta.worst_max_hit_pct,
            worst_max_hit_delta: delta.worst_max_hit_delta,
            life_delta: delta.life_delta,
            es_delta: delta.es_delta,
            spirit_delta: delta.spirit_delta,
            fire_res_delta: delta.fire_res_delta,
            cold_res_delta: delta.cold_res_delta,
            light_res_delta: delta.light_res_delta,
            chaos_res_delta: delta.chaos_res_delta,
            fit_ok,
            warnings: delta.warnings.clone(),
            fair_sockets_added,
            key_mods,
        });
    }

    if opts.sort_by.eq_ignore_ascii_case("value") {
        ranked.sort_by(|a, b| {
            let va = a.gain_per_exalt.unwrap_or(-1.0);
            let vb = b.gain_per_exalt.unwrap_or(-1.0);
            vb.partial_cmp(&va)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    b.mode_gain_pct
                        .partial_cmp(&a.mode_gain_pct)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        });
    } else {
        ranked.sort_by(|a, b| {
            b.mode_gain_pct
                .partial_cmp(&a.mode_gain_pct)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    let pa = a.exalted_equiv.unwrap_or(f64::MAX);
                    let pb = b.exalted_equiv.unwrap_or(f64::MAX);
                    pa.partial_cmp(&pb).unwrap_or(std::cmp::Ordering::Equal)
                })
        });
    }

    (ranked, filtered_out)
}

/// Strictly user-triggered, 100% GGG ToS-safe On-Demand Smart Item Shopper (v7.1.0).
/// Supports plain-English natural-language shopping prompts, Instant Buyout Only (`securable`)
/// by default, PoE 2 `1.0` slot-disambiguated stat filters, Smart Auto-Relaxation,
/// Party / Ally / Custom Item Shop mode, and live embedded PoB2 LuaJIT batch simulation!
pub(super) async fn api_calc_market_upgrades(
    State(rt): State<SharedRuntime>,
    Json(body): Json<MarketUpgradesBody>,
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

    let fallback_slot = match normalize_market_slot(body.slot.as_deref()) {
        Ok(s) => s,
        Err(e) => return Json(json!({ "ok": false, "ready": true, "error": e })),
    };

    ensure_price_cache(&rt, false).await;
    let league = current_league(&rt);
    let price_snapshot = rt.price_cache.read().map(|c| c.clone()).unwrap_or_default();
    let div_ex = if price_snapshot.divine_price > 1.0 {
        price_snapshot.divine_price
    } else {
        300.0
    };
    let chaos_per_div = if price_snapshot.chaos_divine_price > 0.5 {
        price_snapshot.chaos_divine_price
    } else {
        20.0
    };

    // Step 1a: Sync live character sheet (state-hash memoized <1ms no-op) to get level + equipped weapon categories
    let rt_sync = rt.clone();
    let sheet = match tokio::task::spawn_blocking(move || sync_live_to_pob(&rt_sync, false))
        .await
        .map_err(|e| format!("spawn_blocking join error: {e}"))
        .and_then(|r| r)
    {
        Ok(s) => s,
        Err(err) => return Json(json!({ "ok": false, "ready": true, "error": err })),
    };
    let char_level = sheet.level;

    let eq_wep1_cat = sheet
        .equipped_slots
        .get("Weapon 1")
        .map(|it| item_type_to_trade_category(&it.item_type, &it.sub_type))
        .filter(|s| !s.is_empty());
    let eq_wep2_cat = sheet
        .equipped_slots
        .get("Weapon 2")
        .map(|it| item_type_to_trade_category(&it.item_type, &it.sub_type))
        .filter(|s| !s.is_empty());

    // Step 1b: Parse natural-language prompt (if provided) and merge cleanly with explicit UI controls
    let prompt_str = body.prompt.as_deref().unwrap_or("").trim().to_string();
    let parsed_intent = if !prompt_str.is_empty() {
        Some(parse_shopper_prompt(
            &prompt_str,
            &fallback_slot,
            char_level,
            div_ex,
            chaos_per_div,
            eq_wep1_cat,
            eq_wep2_cat,
        ))
    } else {
        None
    };

    let slot = parsed_intent
        .as_ref()
        .filter(|p| p.slot_explicit)
        .map(|p| p.slot.clone())
        .unwrap_or(fallback_slot);

    let mode = parsed_intent
        .as_ref()
        .and_then(|p| p.mode.clone())
        .unwrap_or_else(|| {
            match body
                .mode
                .as_deref()
                .unwrap_or("balanced")
                .trim()
                .to_ascii_lowercase()
                .as_str()
            {
                "dps" | "max_dps" => "dps".to_string(),
                "survival" | "ehp" => "survival".to_string(),
                _ => "balanced".to_string(),
            }
        });

    let wanted_mods: Vec<ShopperWantedMod> = parsed_intent
        .as_ref()
        .map(|p| p.wanted_mods.clone())
        .unwrap_or_default();

    let instant_buyout_only = match parsed_intent.as_ref() {
        Some(p) if !p.instant_buyout_only => false,
        _ => body.instant_buyout_only.unwrap_or(true),
    };
    let status_opt = if instant_buyout_only {
        "securable".to_string()
    } else {
        "available".to_string()
    };

    let unique_name = parsed_intent
        .as_ref()
        .and_then(|p| p.unique_name.clone())
        .or_else(|| {
            body.unique_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
        });
    let min_spirit = parsed_intent.as_ref().and_then(|p| p.min_spirit);

    let exclude_corrupted = body.exclude_corrupted.unwrap_or(false)
        || parsed_intent
            .as_ref()
            .map(|p| p.exclude_corrupted)
            .unwrap_or(false);
    let non_unique_only = if unique_name.is_some() {
        false
    } else {
        match parsed_intent.as_ref() {
            Some(p) if !p.non_unique_only => false,
            _ => body.non_unique_only.unwrap_or(true),
        }
    };
    let party_mode = body.party_mode.unwrap_or(false)
        || parsed_intent.as_ref().map(|p| p.party_mode).unwrap_or(false);
    let party_reason = parsed_intent
        .as_ref()
        .and_then(|p| p.party_reason.clone())
        .or_else(|| {
            if party_mode {
                Some("Custom / Ally Shop (ranked by requested 1.0 mods & buyout value)".to_string())
            } else {
                None
            }
        });

    let base_type = parsed_intent
        .as_ref()
        .and_then(|p| p.base_type.clone())
        .or_else(|| {
            body.base_type
                .as_deref()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
        });

    let item_cat_opt = parsed_intent
        .as_ref()
        .and_then(|p| p.item_category.clone())
        .or_else(|| {
            body.item_category
                .as_deref()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
        });

    let max_req_level = match parsed_intent.as_ref() {
        Some(p) if p.level_explicit => p.max_req_level,
        _ => body.max_req_level.filter(|&l| l > 0 && l <= 100),
    };

    let sort_price_asc = parsed_intent
        .as_ref()
        .map(|p| p.sort_price_asc)
        .unwrap_or(false)
        || body
            .sort_by
            .as_deref()
            .map(|s| s.eq_ignore_ascii_case("value"))
            .unwrap_or(false);
    let sort_by = parsed_intent
        .as_ref()
        .and_then(|p| p.sort_by.clone())
        .unwrap_or_else(|| {
            body.sort_by
                .as_deref()
                .unwrap_or("gain")
                .trim()
                .to_ascii_lowercase()
        });

    // When the user explicitly requested specific mods or a specific Unique (e.g. "unique:\"Ingenuity\""),
    // never silently hide valid matches just because raw DPS dipped slightly!
    let raw_min_gain = body
        .min_gain_pct
        .filter(|v| v.is_finite())
        .unwrap_or(1.0)
        .clamp(-100.0, 500.0);
    let min_gain_pct = if unique_name.is_some() {
        raw_min_gain.min(-100.0)
    } else if !wanted_mods.is_empty() || min_spirit.is_some() {
        raw_min_gain.min(-15.0)
    } else {
        raw_min_gain
    };

    let require_fit = if unique_name.is_some() {
        false
    } else {
        body.require_fit.unwrap_or(true)
    };
    let fair_sockets = body.fair_sockets.unwrap_or(false);
    let max_candidates = body.max_candidates.unwrap_or(10).clamp(1, 10);

    // Budget precedence: prompt explicit budget > body.max_price_ex > body.max_price
    // Allow endgame budgets up to 1,000,000 Ex (5-500+ Divines without silent capping!)
    let (trade_max_price, trade_price_cur, budget_ex) =
        if let Some(pex) = parsed_intent.as_ref().and_then(|p| p.max_price_ex) {
            let ex_clamped = pex.clamp(1.0, 1_000_000.0);
            (Some(ex_clamped.ceil() as u32), None, Some(ex_clamped))
        } else if let Some(ex) = body.max_price_ex.filter(|v| v.is_finite() && *v > 0.0) {
            let ex_clamped = ex.clamp(1.0, 1_000_000.0);
            (Some(ex_clamped.ceil() as u32), None, Some(ex_clamped))
        } else if let Some(mp) = body.max_price.filter(|v| v.is_finite() && *v > 0.0) {
            let cur_lo = body
                .max_price_currency
                .as_deref()
                .unwrap_or("exalted")
                .trim()
                .to_ascii_lowercase();
            let ex_val = if cur_lo == "divine" || cur_lo == "div" {
                mp.clamp(0.05, 5_000.0) * div_ex
            } else if cur_lo == "chaos" || cur_lo == "c" {
                mp.clamp(0.5, 500_000.0) * (div_ex / chaos_per_div)
            } else {
                mp.clamp(1.0, 1_000_000.0)
            };
            let ex_clamped = ex_val.clamp(1.0, 1_000_000.0);
            (Some(ex_clamped.ceil() as u32), None, Some(ex_clamped))
        } else {
            (None, None, None)
        };

    // Build effective Filter Pills summarizing the exact live query sent to GGG Trade 2
    let mut active_filter_pills: Vec<String> = Vec::new();
    active_filter_pills.push(if instant_buyout_only {
        "Instant Buyout Only".to_string()
    } else {
        "Instant + Whisper".to_string()
    });
    if party_mode {
        active_filter_pills.push("Ally / Custom Shop".to_string());
    }
    if let Some(ref uname) = unique_name {
        active_filter_pills.push(format!("Unique: {}", uname));
    } else if let Some(ref bt) = base_type {
        active_filter_pills.push(bt.clone());
    } else if let Some(ref ic) = item_cat_opt {
        active_filter_pills.push(ic.clone());
    } else {
        active_filter_pills.push(slot.clone());
    }
    if let Some(lvl) = max_req_level {
        active_filter_pills.push(format!("<= Lv {lvl}"));
    } else {
        active_filter_pills.push("Any Level".to_string());
    }
    if let Some(bex) = budget_ex {
        active_filter_pills.push(format!("<= {:.0} Ex", bex));
    }
    if exclude_corrupted {
        active_filter_pills.push("Uncorrupted".to_string());
    }
    if unique_name.is_none() && !non_unique_only {
        active_filter_pills.push("+Uniques".to_string());
    }
    if let Some(sp) = min_spirit {
        active_filter_pills.push(format!("Spirit >= {:.0}", sp));
    }
    for wm in &wanted_mods {
        if let Some(v) = wm.min {
            active_filter_pills.push(format!("{} >= {:.0}", wm.label, v));
        } else if let Some(v) = wm.max {
            active_filter_pills.push(format!("{} <= {:.0}", wm.label, v));
        } else {
            active_filter_pills.push(wm.label.clone());
        }
    }

    let tight_scope = budget_ex.map(|b| b <= 50.0).unwrap_or(false)
        || max_req_level.map(|l| l <= 65).unwrap_or(false);
    let min_weight_opt = if tight_scope { Some(0.1) } else { None };
    let query_opts = Trade2QueryOptions {
        max_price: trade_max_price,
        max_price_currency: trade_price_cur,
        max_level: max_req_level,
        min_weight: min_weight_opt,
        status: Some(status_opt),
        non_unique_only,
        exclude_corrupted,
        base_type: base_type.clone(),
        unique_name: unique_name.clone(),
        min_spirit,
        sort_price_asc,
    };

    let is_utility_or_jewel_slot = {
        let sl_lo = slot.to_ascii_lowercase();
        sl_lo == "jewel"
            || sl_lo.starts_with("jewel ")
            || sl_lo.starts_with("flask")
            || sl_lo.starts_with("charm")
    };

    // PARTY / ALLY / CUSTOM SHOP MODE (plus Jewel / Flask / Charm direct shop):
    // bypass own-character PoB2 slot weights & slot lock!
    if party_mode || is_utility_or_jewel_slot {
        let trade_cat = parsed_intent
            .as_ref()
            .and_then(|p| p.trade_api_category.clone())
            .or_else(|| {
                item_cat_opt
                    .as_deref()
                    .map(|c| item_type_to_trade_category(c, ""))
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
            })
            .or_else(|| {
                let d = slot_name_to_default_trade_category(&slot);
                (!d.is_empty()).then_some(d.to_string())
            })
            .unwrap_or_default();

        if unique_name.is_none() && trade_cat.is_empty() && base_type.is_none() {
            return Json(json!({
                "ok": false,
                "ready": true,
                "error": format!("Specify an item type (e.g. Rattling Sceptre, Wand, Chest, Boots) for Ally / Custom Shop")
            }));
        }

        let query = build_shopper_trade2_query(&trade_cat, &wanted_mods, None, &league, &query_opts);
        let fetched = fetch_upgrade_candidates_for_query(
            &rt.http_client,
            &league,
            &query.query_json,
            &query.url,
            &price_snapshot,
            max_candidates,
        )
        .await;

        if !fetched.ok {
            return Json(json!({
                "ok": false,
                "ready": true,
                "slot": slot,
                "mode": mode,
                "partyMode": party_mode,
                "directShop": is_utility_or_jewel_slot,
                "partyReason": party_reason,
                "instantBuyoutOnly": instant_buyout_only,
                "filterPills": active_filter_pills,
                "parsedIntent": parsed_intent,
                "relaxedNote": fetched.relaxed_note,
                "league": fetched.league,
                "charLevel": char_level,
                "maxReqLevel": max_req_level,
                "maxPriceEx": budget_ex,
                "searchId": fetched.search_id,
                "tradeUrl": fetched.trade_url,
                "totalMatches": fetched.total,
                "fetchedCount": 0,
                "evaluatedCount": 0,
                "filteredOutCount": 0,
                "cached": fetched.cached,
                "rateLimited": fetched.rate_limited,
                "retryAfterSec": fetched.retry_after_sec,
                "results": [],
                "error": fetched.error
            }));
        }

        let (ranked, filtered_out) = rank_party_shopper_candidates(
            &fetched.candidates,
            &slot,
            &trade_cat,
            char_level,
            max_req_level,
            budget_ex,
            &wanted_mods,
        );

        return Json(json!({
            "ok": true,
            "ready": true,
            "slot": slot,
            "mode": mode,
            "partyMode": party_mode,
            "directShop": is_utility_or_jewel_slot,
            "partyReason": party_reason,
            "instantBuyoutOnly": instant_buyout_only,
            "filterPills": active_filter_pills,
            "parsedIntent": parsed_intent,
            "relaxedNote": fetched.relaxed_note,
            "league": fetched.league,
            "charLevel": char_level,
            "maxReqLevel": max_req_level,
            "maxPriceEx": budget_ex,
            "minGainPct": 0.0,
            "requireFit": false,
            "fairSockets": false,
            "searchId": fetched.search_id,
            "tradeUrl": fetched.trade_url,
            "totalMatches": fetched.total,
            "fetchedCount": fetched.candidates.len(),
            "evaluatedCount": fetched.candidates.len(),
            "filteredOutCount": filtered_out,
            "cached": fetched.cached,
            "rateLimited": false,
            "retryAfterSec": Value::Null,
            "calcMs": 0,
            "results": ranked
        }));
    }

    // SELF UPGRADE MODE: If explicit Unique target (e.g. unique:"Ingenuity"), build direct Trade 2
    // Unique query without rare-only PoB2 slot weights; otherwise compute PoB2 marginal stat weights!
    let query = if unique_name.is_some() {
        let trade_cat = parsed_intent
            .as_ref()
            .and_then(|p| p.trade_api_category.clone())
            .or_else(|| {
                let d = slot_name_to_default_trade_category(&slot);
                (!d.is_empty()).then_some(d.to_string())
            })
            .unwrap_or_default();
        build_shopper_trade2_query(&trade_cat, &wanted_mods, None, &league, &query_opts)
    } else {
        let rt_w = rt.clone();
        let slot_w = slot.clone();
        let mode_w = mode.clone();
        let league_w = league.clone();
        let wanted_w = wanted_mods.clone();
        let query_opts_w = query_opts.clone();
        let weight_res = tokio::task::spawn_blocking(move || {
            let weights = rt_w.pob_engine.compute_slot_weights(
                PobSlotWeightsRequest {
                    slot_name: slot_w,
                    mode: mode_w,
                    item_category: item_cat_opt,
                    max_mods: Some(44),
                },
                Duration::from_secs(20),
            )?;
            if let Some(ref w_err) = weights.error {
                return Err(w_err.clone());
            }
            let mut query = build_shopper_trade2_query(
                &weights.trade_api_category,
                &wanted_w,
                Some(&weights),
                &league_w,
                &query_opts_w,
            );
            if wanted_w.is_empty() && query_opts_w.min_spirit.is_none() {
                let browser_weighted = build_weighted_upgrade_query(&weights, &league_w, &query_opts_w);
                if !browser_weighted.url.is_empty() {
                    query.url = browser_weighted.url;
                }
            }
            Ok::<_, String>((weights, query))
        })
        .await
        .map_err(|e| format!("spawn_blocking join error: {e}"))
        .and_then(|r| r);

        let (weights, query) = match weight_res {
            Ok(v) => v,
            Err(err) => return Json(json!({ "ok": false, "ready": true, "error": err })),
        };

        if weights.trade_api_category.is_empty() {
            return Json(json!({
                "ok": false,
                "ready": true,
                "error": format!("No Trade 2 equipment category mapped for slot '{slot}'")
            }));
        }
        query
    };

    // Step 2: Public rate-limited Trade 2 search + single batched fetch (<= 10 listings)
    let fetched = fetch_upgrade_candidates_for_query(
        &rt.http_client,
        &league,
        &query.query_json,
        &query.url,
        &price_snapshot,
        max_candidates,
    )
    .await;

    if !fetched.ok {
        return Json(json!({
            "ok": false,
            "ready": true,
            "slot": slot,
            "mode": mode,
            "partyMode": false,
            "directShop": false,
            "instantBuyoutOnly": instant_buyout_only,
            "filterPills": active_filter_pills,
            "parsedIntent": parsed_intent,
            "relaxedNote": fetched.relaxed_note,
            "league": fetched.league,
            "charLevel": char_level,
            "maxReqLevel": max_req_level,
            "maxPriceEx": budget_ex,
            "minGainPct": min_gain_pct,
            "requireFit": require_fit,
            "fairSockets": fair_sockets,
            "searchId": fetched.search_id,
            "tradeUrl": fetched.trade_url,
            "totalMatches": fetched.total,
            "fetchedCount": 0,
            "evaluatedCount": 0,
            "filteredOutCount": 0,
            "cached": fetched.cached,
            "rateLimited": fetched.rate_limited,
            "retryAfterSec": fetched.retry_after_sec,
            "results": [],
            "error": fetched.error
        }));
    }

    if fetched.candidates.is_empty() {
        return Json(json!({
            "ok": true,
            "ready": true,
            "slot": slot,
            "mode": mode,
            "partyMode": false,
            "directShop": false,
            "instantBuyoutOnly": instant_buyout_only,
            "filterPills": active_filter_pills,
            "parsedIntent": parsed_intent,
            "relaxedNote": fetched.relaxed_note,
            "league": fetched.league,
            "charLevel": char_level,
            "maxReqLevel": max_req_level,
            "maxPriceEx": budget_ex,
            "minGainPct": min_gain_pct,
            "requireFit": require_fit,
            "fairSockets": fair_sockets,
            "searchId": fetched.search_id,
            "tradeUrl": fetched.trade_url,
            "totalMatches": fetched.total,
            "fetchedCount": 0,
            "evaluatedCount": 0,
            "filteredOutCount": 0,
            "cached": fetched.cached,
            "rateLimited": false,
            "retryAfterSec": Value::Null,
            "calcMs": 0,
            "results": []
        }));
    }

    // Step 3: Batch-simulate all reconstructed Trade 2 candidates inside embedded PoB2 LuaJIT!
    let batch_items: Vec<PobBatchItemInput> = fetched
        .candidates
        .iter()
        .map(|c| PobBatchItemInput {
            id: c.id.clone(),
            raw_text: c.item_raw.clone(),
        })
        .collect();
    let rt_sim = rt.clone();
    let slot_sim = slot.clone();
    let mode_sim = mode.clone();
    let sim_timeout = if fair_sockets {
        Duration::from_secs(30)
    } else {
        Duration::from_secs(15)
    };
    let batch_res = tokio::task::spawn_blocking(move || {
        rt_sim.pob_engine.compare_items_batch(
            PobBatchCompareRequest {
                slot_name: Some(slot_sim),
                mode: mode_sim,
                simulate_fair_sockets: fair_sockets,
                items: batch_items,
            },
            sim_timeout,
        )
    })
    .await
    .map_err(|e| format!("spawn_blocking join error: {e}"))
    .and_then(|r| r);

    let batch = match batch_res {
        Ok(b) => b,
        Err(err) => {
            return Json(json!({
                "ok": false,
                "ready": true,
                "slot": slot,
                "mode": mode,
                "partyMode": false,
                "directShop": false,
                "instantBuyoutOnly": instant_buyout_only,
                "filterPills": active_filter_pills,
                "parsedIntent": parsed_intent,
                "relaxedNote": fetched.relaxed_note,
                "league": fetched.league,
                "tradeUrl": fetched.trade_url,
                "totalMatches": fetched.total,
                "error": err
            }));
        }
    };

    // Step 4: Filter & rank strictly by real PoB2 gain, level cap, budget, and Stat/Spirit fit
    let (ranked, filtered_out) = rank_market_upgrade_candidates(
        &fetched.candidates,
        &batch,
        &MarketUpgradeFilterOpts {
            char_level,
            max_req_level,
            max_price_ex: budget_ex,
            min_gain_pct,
            require_fit,
            sort_by: &sort_by,
            wanted_mods: &wanted_mods,
        },
    );

    Json(json!({
        "ok": true,
        "ready": true,
        "slot": slot,
        "mode": mode,
        "partyMode": false,
        "instantBuyoutOnly": instant_buyout_only,
        "filterPills": active_filter_pills,
        "parsedIntent": parsed_intent,
        "relaxedNote": fetched.relaxed_note,
        "league": fetched.league,
        "charLevel": char_level,
        "maxReqLevel": max_req_level,
        "maxPriceEx": budget_ex,
        "minGainPct": min_gain_pct,
        "requireFit": require_fit,
        "fairSockets": fair_sockets,
        "searchId": fetched.search_id,
        "tradeUrl": fetched.trade_url,
        "totalMatches": fetched.total,
        "fetchedCount": fetched.candidates.len(),
        "evaluatedCount": batch.evaluated_count,
        "filteredOutCount": filtered_out,
        "cached": fetched.cached,
        "rateLimited": false,
        "retryAfterSec": Value::Null,
        "calcMs": batch.calc_ms,
        "results": ranked
    }))
}

/// One-shot official GGG Trade 2 active PoE 2 challenge league fetcher.
/// Returns the active softcore challenge league ID (e.g. `"Conquerors of Wraeclast"`) or `None` on failure.
pub async fn fetch_active_poe2_league(client: &reqwest::Client) -> Option<String> {
    let resp = client
        .get("https://www.pathofexile.com/api/trade2/data/leagues")
        .header("User-Agent", concat!("Omen-PoE2-Companion/", env!("CARGO_PKG_VERSION")))
        .header("Accept", "application/json")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    let arr = val.get("result").and_then(|v| v.as_array())?;
    for entry in arr {
        let realm = entry.get("realm").and_then(|v| v.as_str()).unwrap_or("poe2");
        if !realm.eq_ignore_ascii_case("poe2") {
            continue;
        }
        let id = entry.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
        if id.is_empty() {
            continue;
        }
        let lo = id.to_ascii_lowercase();
        if lo == "standard"
            || lo == "hardcore"
            || lo.starts_with("hc ")
            || lo.contains("hardcore")
            || lo.contains("ssf")
            || lo.contains("solo self-found")
        {
            continue;
        }
        return Some(id.to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v860_normalize_market_slot_singular_shield_and_quarterstaff_aliases() {
        assert_eq!(normalize_market_slot(Some("Tower Shield")).unwrap(), "Weapon 2");
        assert_eq!(normalize_market_slot(Some("Tower Shields")).unwrap(), "Weapon 2");
        assert_eq!(normalize_market_slot(Some("Crest Shield")).unwrap(), "Weapon 2");
        assert_eq!(normalize_market_slot(Some("Crest Shields")).unwrap(), "Weapon 2");
        assert_eq!(normalize_market_slot(Some("Targe")).unwrap(), "Weapon 2");
        assert_eq!(normalize_market_slot(Some("Targes")).unwrap(), "Weapon 2");
        assert_eq!(normalize_market_slot(Some("Quarterstaff")).unwrap(), "Weapon 1");
        assert_eq!(normalize_market_slot(Some("Quarterstaves")).unwrap(), "Weapon 1");
    }
}
