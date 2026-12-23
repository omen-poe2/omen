//! Trade 2 query builders (weighted sum, public market scanner, price check, unique URL)
//! and PoB2 Slot Priority / Unique Enrichment advisors.

use super::catalog::Trade2StatCatalog;
use super::matching::is_invalid_1_0_explicit_mod_for_category;
use super::{
    item_type_to_trade_category, percent_encode, EnrichedUniqueAdvisorResult,
    EnrichedUniqueRecommendation, SlotPriorityAdvisorResult, SlotPriorityEntry,
    Trade2EquipmentFilterDefault, Trade2EquipmentFilters, Trade2GeneratedQuery,
    Trade2MatchedMod, Trade2MinMax, Trade2PriceCheckOptions, Trade2QueryOptions,
    Trade2SelectedMod,
};
use crate::pob_engine::types::{
    PobCharacterSheet, PobParsedItemInfo, PobSlotWeightsRequest, PobSlotWeightsResult,
    PobUniqueAdvisorResult,
};
use crate::pob_engine::worker::PoBEngineHandle;
use crate::state::PriceCache;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

/// Builds an official `pathofexile.com/trade2` Weighted Sum upgrade search query & URL
/// directly from PoB2's real marginal stat weights (`PobSlotWeightsResult`), strictly respecting
/// GGG's 200-point complexity budget and validating every stat ID against `trade2_stats.json`.
pub fn build_weighted_upgrade_query(
    weights: &PobSlotWeightsResult,
    league: &str,
    opts: &Trade2QueryOptions,
) -> Trade2GeneratedQuery {
    let catalog = Trade2StatCatalog::global();
    let status_opt = opts.status.as_deref().unwrap_or("securable");

    // GGG Trade 2 complexity budget: 200 max; baseline 54 (weight group) + 4 (type_filters) = 58
    let mut budget: i32 = 200 - 54 - 4;
    let mut filters = Map::new();

    // L1 fix: build type_filters independently so `non_unique_only` still applies even if category is empty
    let mut tf = Map::new();
    if !weights.trade_api_category.is_empty() {
        tf.insert(
            "category".to_string(),
            json!({ "option": weights.trade_api_category }),
        );
    }
    if opts.non_unique_only {
        tf.insert("rarity".to_string(), json!({ "option": "nonunique" }));
    }
    if !tf.is_empty() {
        filters.insert("type_filters".to_string(), json!({ "filters": tf }));
    }

    if let Some(max_lvl) = opts.max_level.filter(|&l| l > 0 && l < 100) {
        budget -= 3;
        filters.insert(
            "req_filters".to_string(),
            json!({ "disabled": false, "filters": { "lvl": { "max": max_lvl } } }),
        );
    }

    if let Some(max_p) = opts.max_price.filter(|&p| p > 0) {
        budget -= 3;
        // M4 fix: omit "option" when max_price_currency is None/empty so Trade 2 uses Exalted Orb Equivalent!
        let price_obj = match opts.max_price_currency.as_deref().filter(|s| !s.is_empty()) {
            Some(cur) => json!({ "option": cur, "max": max_p }),
            None => json!({ "max": max_p }),
        };
        filters.insert(
            "trade_filters".to_string(),
            json!({ "filters": { "price": price_obj } }),
        );
    }

    if opts.exclude_corrupted {
        budget -= 3;
        filters.insert(
            "misc_filters".to_string(),
            json!({ "disabled": false, "filters": { "corrupted": { "option": "false" } } }),
        );
    }

    let mut weight_filters: Vec<Value> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut top_sum: f64 = 0.0;

    for w in &weights.weights {
        if budget < 12 || weight_filters.len() >= 28 {
            break;
        }
        // M1 fix: guard finite floats AND check `rounded_w.abs() >= 0.01` BEFORE deducting budget or inserting seen_ids!
        if !w.total_gain_pct.is_finite()
            || !w.weight_per_point.is_finite()
            || !w.test_val.is_finite()
        {
            continue;
        }
        if w.total_gain_pct <= 0.05 || w.weight_per_point.abs() < 0.0001 {
            continue;
        }
        let rounded_w = (w.weight_per_point * 100.0).round() / 100.0;
        if rounded_w.abs() < 0.01 {
            continue;
        }
        if !catalog.valid_ids.is_empty() && !catalog.is_valid_stat_id(&w.stat_id) {
            continue;
        }
        if is_invalid_1_0_explicit_mod_for_category(&weights.trade_api_category, &w.stat_id) {
            continue;
        }
        if !seen_ids.insert(w.stat_id.clone()) {
            continue;
        }
        budget -= 4;
        if weight_filters.len() < 3 {
            // Signed product is always positive (negative test_val * negative weight_per_point > 0)
            top_sum += (w.test_val * rounded_w).max(0.0);
        }
        weight_filters.push(json!({
            "id": w.stat_id,
            "value": { "weight": rounded_w }
        }));
    }

    let min_w = opts
        .min_weight
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or_else(|| ((top_sum * 0.35).round()).max(1.0));

    let stats_arr = if !weight_filters.is_empty() {
        vec![json!({
            "type": "weight",
            "value": { "min": min_w },
            "filters": weight_filters
        })]
    } else {
        vec![json!({ "type": "and", "filters": [] })]
    };

    let sort_obj = if !weight_filters.is_empty() {
        json!({ "statgroup.0": "desc" })
    } else {
        json!({ "price": "asc" })
    };

    let mut query_inner = Map::new();
    query_inner.insert("status".to_string(), json!({ "option": status_opt }));
    if let Some(bt) = opts.base_type.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        query_inner.insert("type".to_string(), json!(bt));
    }
    query_inner.insert("filters".to_string(), Value::Object(filters));
    query_inner.insert("stats".to_string(), Value::Array(stats_arr));

    let query_json = json!({
        "query": Value::Object(query_inner),
        "sort": sort_obj
    });

    let encoded_league = percent_encode(league);
    let encoded_q = percent_encode(&query_json.to_string());
    let url = format!(
        "https://www.pathofexile.com/trade2/search/poe2/{}?q={}",
        encoded_league, encoded_q
    );

    Trade2GeneratedQuery {
        url,
        query_json,
        filter_count: weight_filters.len(),
        complexity_used: (200 - budget).max(0) as usize,
        trade_api_category: weights.trade_api_category.clone(),
    }
}

/// Builds a 100% GGG ToS-safe **unauthenticated (logged-out)** public Trade 2 API search query
/// for the On-Demand Market Upgrade Scanner (v5.2.3).
///
/// GGG's unauthenticated API rejects `type: "weight"` queries with HTTP 400 (`code: 2`,
/// "Query is too complex. Logging in will increase this limit."). Using a compact `type: "count"`
/// group over the top 6 highest-impact PoB2 stat IDs (`min: 2`) plus attack-weapon `dps: desc`
/// (or budget-bounded `price: desc`) stays comfortably inside guest complexity limits with ZERO
/// `POESESSID` or cookies while returning the strongest candidates for local PoB2 batch simulation!
pub fn build_public_market_upgrade_query(
    weights: &PobSlotWeightsResult,
    league: &str,
    opts: &Trade2QueryOptions,
) -> Trade2GeneratedQuery {
    let catalog = Trade2StatCatalog::global();
    let status_opt = opts.status.as_deref().unwrap_or("securable");

    let mut filters = Map::new();
    let mut tf = Map::new();
    if !weights.trade_api_category.is_empty() {
        tf.insert(
            "category".to_string(),
            json!({ "option": weights.trade_api_category }),
        );
    }
    if opts.non_unique_only {
        tf.insert("rarity".to_string(), json!({ "option": "nonunique" }));
    }
    if !tf.is_empty() {
        filters.insert("type_filters".to_string(), json!({ "filters": tf }));
    }

    if let Some(max_lvl) = opts.max_level.filter(|&l| l > 0 && l < 100) {
        filters.insert(
            "req_filters".to_string(),
            json!({ "disabled": false, "filters": { "lvl": { "max": max_lvl } } }),
        );
    }

    let has_budget = opts.max_price.filter(|&p| p > 0).is_some();
    if let Some(max_p) = opts.max_price.filter(|&p| p > 0) {
        let price_obj = match opts.max_price_currency.as_deref().filter(|s| !s.is_empty()) {
            Some(cur) => json!({ "option": cur, "max": max_p }),
            None => json!({ "max": max_p }),
        };
        filters.insert(
            "trade_filters".to_string(),
            json!({ "filters": { "price": price_obj } }),
        );
    }

    if opts.exclude_corrupted {
        filters.insert(
            "misc_filters".to_string(),
            json!({ "disabled": false, "filters": { "corrupted": { "option": "false" } } }),
        );
    }

    let mut count_filters: Vec<Value> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();
    for w in &weights.weights {
        if count_filters.len() >= 6 {
            break;
        }
        if !w.total_gain_pct.is_finite() || w.total_gain_pct <= 0.05 {
            continue;
        }
        if !catalog.valid_ids.is_empty() && !catalog.is_valid_stat_id(&w.stat_id) {
            continue;
        }
        if is_invalid_1_0_explicit_mod_for_category(&weights.trade_api_category, &w.stat_id) {
            continue;
        }
        if !seen_ids.insert(w.stat_id.clone()) {
            continue;
        }
        count_filters.push(json!({ "id": w.stat_id }));
    }

    let stats_arr = if !count_filters.is_empty() {
        let min_cnt = if count_filters.len() >= 3 { 2 } else { 1 };
        vec![json!({
            "type": "count",
            "value": { "min": min_cnt },
            "filters": count_filters
        })]
    } else {
        vec![json!({ "type": "and", "filters": [] })]
    };

    let cat_lo = weights.trade_api_category.to_ascii_lowercase();
    let is_attack_weapon = cat_lo.starts_with("weapon.")
        && !matches!(
            cat_lo.as_str(),
            "weapon.wand" | "weapon.sceptre" | "weapon.staff" | "weapon.rod"
        );
    let sort_obj = if opts.sort_price_asc {
        json!({ "price": "asc" })
    } else if is_attack_weapon {
        json!({ "dps": "desc" })
    } else if has_budget {
        json!({ "price": "desc" })
    } else {
        json!({ "price": "asc" })
    };

    let mut query_inner = Map::new();
    query_inner.insert("status".to_string(), json!({ "option": status_opt }));
    if let Some(bt) = opts.base_type.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        query_inner.insert("type".to_string(), json!(bt));
    }
    query_inner.insert("filters".to_string(), Value::Object(filters));
    query_inner.insert("stats".to_string(), Value::Array(stats_arr));

    let query_json = json!({
        "query": Value::Object(query_inner),
        "sort": sort_obj
    });

    let encoded_league = percent_encode(league);
    let encoded_q = percent_encode(&query_json.to_string());
    let url = format!(
        "https://www.pathofexile.com/trade2/search/poe2/{}?q={}",
        encoded_league, encoded_q
    );

    Trade2GeneratedQuery {
        url,
        query_json,
        filter_count: count_filters.len(),
        complexity_used: 8 + count_filters.len() * 4,
        trade_api_category: weights.trade_api_category.clone(),
    }
}

/// Assembles the default checked mod list (including `pseudo_total_elemental_resistance`, capped at 5)
/// and default equipment filters (including extra corrupted `rune_sockets`) for an item's default price check.
pub fn build_default_price_check_selection(
    matched: &[Trade2MatchedMod],
    pseudos: &[Trade2MatchedMod],
    eq_defaults: &[Trade2EquipmentFilterDefault],
) -> (Vec<Trade2SelectedMod>, Option<Trade2EquipmentFilters>) {
    let mut selected: Vec<Trade2SelectedMod> = Vec::new();
    for m in pseudos.iter().chain(matched.iter()) {
        if !m.default_checked || selected.len() >= 5 {
            continue;
        }
        if m.bound_is_max {
            selected.push(Trade2SelectedMod {
                stat_id: m.stat_id.clone(),
                min: None,
                max: m.max_relaxed.or(m.max_exact),
            });
        } else {
            selected.push(Trade2SelectedMod {
                stat_id: m.stat_id.clone(),
                min: m.min_relaxed.or(m.min_exact),
                max: None,
            });
        }
    }

    let mut eq = Trade2EquipmentFilters::default();
    let mut has_eq = false;
    for d in eq_defaults {
        if !d.default_checked {
            continue;
        }
        if d.key == "rune_sockets" {
            eq.rune_sockets = Some(Trade2MinMax {
                min: Some(d.min_exact),
                max: None,
            });
            has_eq = true;
        }
    }

    (selected, has_eq.then_some(eq))
}

/// Builds an Exiled Exchange 2-style `type: "and"` price-check query & URL
/// for BOTH Rare/Magic items AND Unique items (`name` + `type`, no `nonunique` on Uniques, C3!),
/// with optional official PoE 2 `equipment_filters` (`dps`/`pdps`/`edps`/`aps`/`crit`/`ar`/`ev`/`es`/`block`/`rune_sockets`)!
pub fn build_rare_price_check_query(
    parsed: &PobParsedItemInfo,
    selected_mods: &[Trade2SelectedMod],
    equipment_filters: Option<&Trade2EquipmentFilters>,
    league: &str,
    include_base_type: bool,
) -> Trade2GeneratedQuery {
    build_rare_price_check_query_with_options(
        parsed,
        selected_mods,
        equipment_filters,
        league,
        include_base_type,
        &Trade2PriceCheckOptions::default(),
    )
}

/// Extended price-check query builder supporting `statusMode` (`"securable"` default vs `"available"`),
/// `misc_filters` (`corrupted`, `sanctified`, `ilvl`, `quality`), and `anyExplicit` rewriting of
/// `fractured.*`/`desecrated.*` stat IDs to `explicit.*` for broader finished-rare comps.
pub fn build_rare_price_check_query_with_options(
    parsed: &PobParsedItemInfo,
    selected_mods: &[Trade2SelectedMod],
    equipment_filters: Option<&Trade2EquipmentFilters>,
    league: &str,
    include_base_type: bool,
    opts: &Trade2PriceCheckOptions,
) -> Trade2GeneratedQuery {
    let catalog = Trade2StatCatalog::global();
    let trade_cat = item_type_to_trade_category(&parsed.item_type, &parsed.sub_type);
    let is_unique = parsed.rarity.eq_ignore_ascii_case("UNIQUE")
        || parsed.rarity.eq_ignore_ascii_case("RELIC");

    let mut filters = Map::new();
    let mut tf = Map::new();
    if !trade_cat.is_empty() && !is_unique {
        tf.insert("category".to_string(), json!({ "option": trade_cat }));
    }
    if is_unique {
        tf.insert("rarity".to_string(), json!({ "option": "unique" }));
    } else {
        tf.insert("rarity".to_string(), json!({ "option": "nonunique" }));
    }
    if !tf.is_empty() {
        filters.insert("type_filters".to_string(), json!({ "filters": tf }));
    }

    let mut eq_filter_count = 0usize;
    if let Some(eq) = equipment_filters {
        let eq_map = eq.to_filter_map();
        eq_filter_count = eq_map.len();
        if !eq_map.is_empty() {
            filters.insert(
                "equipment_filters".to_string(),
                json!({
                    "disabled": false,
                    "filters": Value::Object(eq_map)
                }),
            );
        }
    }

    let mut misc_map = Map::new();
    if let Some(corrupted) = opts.corrupted {
        misc_map.insert(
            "corrupted".to_string(),
            json!({ "option": if corrupted { "true" } else { "false" } }),
        );
    }
    if let Some(sanctified) = opts.sanctified {
        misc_map.insert(
            "sanctified".to_string(),
            json!({ "option": if sanctified { "true" } else { "false" } }),
        );
    }
    if let Some(ilvl_min) = opts.ilvl_min.filter(|&v| v > 0) {
        misc_map.insert("ilvl".to_string(), json!({ "min": ilvl_min }));
    }
    if let Some(quality_min) = opts.quality_min.filter(|&v| v > 0) {
        misc_map.insert("quality".to_string(), json!({ "min": quality_min }));
    }
    let misc_filter_count = misc_map.len();
    if !misc_map.is_empty() {
        filters.insert(
            "misc_filters".to_string(),
            json!({
                "disabled": false,
                "filters": Value::Object(misc_map)
            }),
        );
    }

    let any_explicit = opts.any_explicit.unwrap_or(false);
    let mut merged_mods: Vec<(String, Option<f64>, Option<f64>)> = Vec::new();
    let mut seen_idx: HashMap<String, usize> = HashMap::new();
    for m in selected_mods {
        let eff_stat_id = if any_explicit {
            if let Some(rest) = m
                .stat_id
                .strip_prefix("fractured.")
                .or_else(|| m.stat_id.strip_prefix("desecrated."))
            {
                let rewritten = format!("explicit.{rest}");
                if catalog.valid_ids.is_empty() || catalog.is_valid_stat_id(&rewritten) {
                    rewritten
                } else {
                    m.stat_id.clone()
                }
            } else {
                m.stat_id.clone()
            }
        } else {
            m.stat_id.clone()
        };
        if !catalog.valid_ids.is_empty() && !catalog.is_valid_stat_id(&eff_stat_id) {
            continue;
        }
        let add_min = m.min.filter(|v| v.is_finite());
        let add_max = m.max.filter(|v| v.is_finite());
        if let Some(&idx) = seen_idx.get(&eff_stat_id) {
            if let Some(mn) = add_min {
                let prev = merged_mods[idx].1.unwrap_or(0.0);
                merged_mods[idx].1 = Some(((prev + mn) * 100.0).round() / 100.0);
            }
            if let Some(mx) = add_max {
                let prev = merged_mods[idx].2.unwrap_or(0.0);
                merged_mods[idx].2 = Some(((prev + mx) * 100.0).round() / 100.0);
            }
            continue;
        }
        if merged_mods.len() >= 12 {
            continue;
        }
        seen_idx.insert(eff_stat_id.clone(), merged_mods.len());
        merged_mods.push((eff_stat_id, add_min, add_max));
    }

    let and_filters: Vec<Value> = merged_mods
        .into_iter()
        .map(|(eff_stat_id, min_opt, max_opt)| {
            let mut val_map = Map::new();
            if let Some(mn) = min_opt {
                val_map.insert("min".to_string(), json!(mn));
            }
            if let Some(mx) = max_opt {
                val_map.insert("max".to_string(), json!(mx));
            }
            json!({
                "id": eff_stat_id,
                "value": Value::Object(val_map)
            })
        })
        .collect();

    let status_opt = match opts
        .status_mode
        .as_deref()
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("available") => "available",
        Some("online") => "online",
        Some("onlineleague") => "onlineleague",
        Some("any") => "any",
        _ => "securable",
    };

    let mut query_body = Map::new();
    query_body.insert("status".to_string(), json!({ "option": status_opt }));
    if is_unique {
        let u_name = if !parsed.title.is_empty() {
            &parsed.title
        } else {
            &parsed.name
        };
        if !u_name.is_empty() {
            query_body.insert("name".to_string(), json!(u_name));
        }
        if !parsed.base_name.is_empty() {
            query_body.insert("type".to_string(), json!(parsed.base_name));
        }
    } else if include_base_type && !parsed.base_name.is_empty() {
        query_body.insert("type".to_string(), json!(parsed.base_name));
    }
    query_body.insert("filters".to_string(), Value::Object(filters));
    query_body.insert(
        "stats".to_string(),
        json!([{ "type": "and", "filters": and_filters }]),
    );

    let query_json = json!({
        "query": Value::Object(query_body),
        "sort": { "price": "asc" }
    });

    let url = format!(
        "https://www.pathofexile.com/trade2/search/poe2/{}?q={}",
        percent_encode(league),
        percent_encode(&query_json.to_string())
    );

    Trade2GeneratedQuery {
        url,
        query_json,
        filter_count: and_filters.len() + eq_filter_count + misc_filter_count,
        complexity_used: 8 + and_filters.len() * 4 + (eq_filter_count + misc_filter_count) * 3,
        trade_api_category: trade_cat.to_string(),
    }
}

/// Builds an official PoE 2 Trade 2 search URL for a specific Unique item sorted by price ascending.
pub fn build_unique_search_url(name: &str, base_name: &str, league: &str) -> String {
    let mut query_body = Map::new();
    query_body.insert("status".to_string(), json!({ "option": "securable" }));
    query_body.insert("name".to_string(), json!(name));
    if !base_name.is_empty() {
        query_body.insert("type".to_string(), json!(base_name));
    }
    query_body.insert("stats".to_string(), json!([{ "type": "and", "filters": [] }]));

    let payload = json!({
        "query": Value::Object(query_body),
        "sort": { "price": "asc" }
    });
    format!(
        "https://www.pathofexile.com/trade2/search/poe2/{}?q={}",
        percent_encode(league),
        percent_encode(&payload.to_string())
    )
}

fn mode_weights(mode: &str) -> (f64, f64, f64) {
    match mode.to_ascii_lowercase().as_str() {
        "dps" | "max_dps" => (1.8, 0.25, 0.15),
        "survival" | "ehp" => (0.25, 1.5, 1.2),
        _ => (1.0, 0.85, 0.55),
    }
}

/// Ranks every active gear slot by REAL PoB2 relative upgrade headroom (comparing realistic attainable rare rolls
/// vs currently equipped item in the SAME `% over blank` denominator with mode-matched weights, C1!),
/// with ZERO `ilvl` penalties, graceful per-slot error recovery (M5), and live Trade 2 Weighted Sum URLs!
pub fn compute_slot_priority_advisor(
    engine: &PoBEngineHandle,
    sheet: &PobCharacterSheet,
    league: &str,
    mode: &str,
    max_price: Option<u32>,
) -> Result<SlotPriorityAdvisorResult, String> {
    if !engine.status().ready {
        return Err("PoB2 engine is not ready".to_string());
    }
    let t0 = Instant::now();
    let mut core_slots = vec![
        "Weapon 1",
        "Weapon 2",
        "Helmet",
        "Body Armour",
        "Gloves",
        "Boots",
        "Amulet",
        "Ring 1",
        "Ring 2",
        "Belt",
    ];
    // Include Ring 3 dynamically if Unseen Hand is active on this character (L6)
    if sheet.equipped_slots.contains_key("Ring 3") {
        core_slots.push("Ring 3");
    }

    let query_opts = Trade2QueryOptions {
        max_level: Some(sheet.level),
        max_price,
        max_price_currency: None, // Exalted Orb Equivalent across all currencies (M4)
        status: Some("securable".to_string()),
        min_weight: None,
        non_unique_only: true,
        ..Default::default()
    };

    let (w_dps, w_ehp, w_max) = mode_weights(mode);

    let worst_type = sheet.metrics.worst_max_hit_type.clone();
    let worst_val = sheet.metrics.worst_max_hit;
    let worst_bottleneck = format!(
        "{} Max Hit {} (F{}/C{}/L{}/Ch{})",
        worst_type,
        worst_val,
        sheet.metrics.fire_res,
        sheet.metrics.cold_res,
        sheet.metrics.light_res,
        sheet.metrics.chaos_res
    );

    let mut entries: Vec<SlotPriorityEntry> = Vec::new();
    let mut last_err: Option<String> = None;

    for slot in core_slots {
        let w_res = match engine.compute_slot_weights(
            PobSlotWeightsRequest {
                slot_name: slot.to_string(),
                mode: mode.to_string(),
                item_category: None,
                max_mods: Some(36),
            },
            Duration::from_secs(20),
        ) {
            Ok(r) => r,
            Err(e) => {
                // Fail fast only if worker disconnected; otherwise gracefully skip timed-out/failed slot (M5)
                if e.contains("disconnected") || e.contains("shutting down") {
                    return Err(e);
                }
                last_err = Some(e);
                continue;
            }
        };

        if w_res.error.is_some() || w_res.weights.is_empty() {
            continue;
        }

        // Display-friendly current slot contribution (% lost if slot unequipped)
        let cur_dps_contrib = (-w_res.blank_delta_dps_pct).max(0.0);
        let cur_ehp_contrib = (-w_res.blank_delta_ehp_pct).max(0.0);

        // C1 fix: Symmetric `% over blank` comparison with exact mode weights!
        // `realistic_over_blank` sums the top 4 attainable midpoint rare rolls over blank base;
        // `current_over_blank` measures what the currently equipped item ALREADY provides over blank base.
        // Dividing `(realistic - current) / (100 + current)` gives the TRUE % upgrade over your live character!
        let realistic_over_blank: f64 = w_res
            .weights
            .iter()
            .take(4)
            .map(|w| w.total_gain_pct.max(0.0))
            .sum();
        let current_over_blank = (w_res.equipped_over_blank_dps_pct.max(0.0) * w_dps)
            + (w_res.equipped_over_blank_ehp_pct.max(0.0) * w_ehp)
            + (w_res.equipped_over_blank_max_hit_pct.max(0.0) * w_max);
        let raw_delta = (realistic_over_blank - current_over_blank).max(0.0);
        let relative_upgrade_pct = (raw_delta / (100.0 + current_over_blank.max(0.0))) * 100.0;
        let empty_bonus = if w_res.equipped_name == "(Empty)" {
            15.0
        } else {
            0.0
        };
        let headroom = relative_upgrade_pct + empty_bonus;

        let top_names: Vec<String> = w_res
            .weights
            .iter()
            .take(3)
            .map(|w| {
                let short = w
                    .text
                    .replace("#% increased ", "+%")
                    .replace("#% to ", "+%")
                    .replace("Adds # to # ", "+Flat ")
                    .replace("# to maximum ", "+");
                format!("{} ({:+.1}%)", short, w.total_gain_pct)
            })
            .collect();

        let reason = if w_res.equipped_name == "(Empty)" {
            format!("Empty slot — huge free stats: {}", top_names.join(", "))
        } else {
            format!(
                "Best rolls: {} (current slot adds +{:.1}% DPS / +{:.1}% eHP)",
                top_names.join(", "),
                cur_dps_contrib,
                cur_ehp_contrib
            )
        };

        let generated = build_weighted_upgrade_query(&w_res, league, &query_opts);
        entries.push(SlotPriorityEntry {
            rank: 0,
            slot_name: slot.to_string(),
            equipped_name: w_res.equipped_name,
            item_category: w_res.item_category,
            trade_api_category: w_res.trade_api_category,
            headroom_score: (headroom * 10.0).round() / 10.0,
            current_dps_contribution_pct: (cur_dps_contrib * 10.0).round() / 10.0,
            current_ehp_contribution_pct: (cur_ehp_contrib * 10.0).round() / 10.0,
            reason,
            top_mods: w_res.weights.into_iter().take(6).collect(),
            trade_url: generated.url,
            trade_query_json: generated.query_json,
        });
    }

    if entries.is_empty() {
        if let Some(err) = last_err {
            return Err(err);
        }
    }

    entries.sort_by(|a, b| {
        b.headroom_score
            .partial_cmp(&a.headroom_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for (idx, e) in entries.iter_mut().enumerate() {
        e.rank = idx + 1;
    }

    Ok(SlotPriorityAdvisorResult {
        mode: mode.to_string(),
        league: league.to_string(),
        worst_bottleneck,
        slots: entries,
        calc_ms: t0.elapsed().as_millis() as u64,
    })
}

/// Enriches PoB2-simulated Unique recommendations with live `poe2scout` prices and Trade 2 search URLs (M6).
pub fn enrich_unique_recommendations(
    sim: PobUniqueAdvisorResult,
    price_cache: &PriceCache,
    league: &str,
) -> EnrichedUniqueAdvisorResult {
    let div_rate = if price_cache.divine_price > 0.0 {
        price_cache.divine_price
    } else {
        300.0
    };
    let recs = sim
        .recommendations
        .into_iter()
        .map(|mut u| {
            let name_key = u.name.trim().to_lowercase();
            let full_key = format!("{} {}", u.name.trim(), u.base_name.trim()).to_lowercase();
            let rec_price = price_cache
                .by_name
                .get(&name_key)
                .or_else(|| price_cache.by_text.get(&name_key))
                .or_else(|| price_cache.by_name.get(&full_key))
                .or_else(|| price_cache.by_text.get(&full_key))
                .map(|r| r.current_price);
            let (price_exalted, price_divine, price_display, cost_ex, cost_div) = match rec_price {
                Some(ex) if ex.is_finite() && ex >= div_rate => {
                    let dv_disp = (ex / div_rate * 10.0).round() / 10.0;
                    let ex_r = (ex * 10.0).round() / 10.0;
                    let dv_exact = (ex / div_rate * 1000.0).round() / 1000.0;
                    (
                        Some(ex_r),
                        Some(dv_disp),
                        format!("{dv_disp:.1} div"),
                        Some(ex_r),
                        Some(dv_exact),
                    )
                }
                Some(ex) if ex.is_finite() && ex >= 1.0 => {
                    let ex_r = (ex * 100.0).round() / 100.0;
                    let dv_exact = (ex / div_rate * 1000.0).round() / 1000.0;
                    (
                        Some(ex.round()),
                        None,
                        format!("{:.0} ex", ex.round()),
                        Some(ex_r),
                        Some(dv_exact),
                    )
                }
                Some(ex) if ex.is_finite() && ex > 0.0 => {
                    let ex_r = (ex * 100.0).round() / 100.0;
                    let ex_disp = (ex * 10.0).round() / 10.0;
                    let dv_exact = (ex / div_rate * 1000.0).round() / 1000.0;
                    (
                        Some(ex_disp),
                        None,
                        format!("{ex_disp:.1} ex"),
                        Some(ex_r),
                        Some(dv_exact),
                    )
                }
                _ => (None, None, "Check Trade".to_string(), None, None),
            };
            let gain = if u.composite_score > 0.0 {
                u.composite_score
            } else {
                u.clear_dps_pct
            };
            u.cost_ex = cost_ex;
            u.cost_div = cost_div;
            u.gain_per_exalt = cost_ex
                .filter(|&ex| ex > 0.0 && gain > 0.0)
                .map(|ex| ((gain / ex.max(0.5)) * 100.0).round() / 100.0);
            // Keep base.trade_url None so EnrichedUniqueRecommendation.trade_url is the sole serialized `tradeUrl` key
            u.trade_url = None;
            let trade_url = build_unique_search_url(&u.name, &u.base_name, league);
            EnrichedUniqueRecommendation {
                base: u,
                price_exalted,
                price_divine,
                price_display,
                trade_url,
            }
        })
        .collect();

    EnrichedUniqueAdvisorResult {
        league: league.to_string(),
        evaluated_count: sim.evaluated_count,
        upgrade_count: sim.upgrade_count,
        recommendations: recs,
        calc_ms: sim.calc_ms,
    }
}
