use super::calc::{enrich_anoint_recommendations, enrich_rune_recommendations};
use super::gear_skills::{parse_poe2_gem_clipboard, sanitize_skill_groups};
use super::state_hud::{
    art_cache_filename, build_hud_sweep_payload, merge_guide_overlay_into_atlas,
    sanitize_copy_text, validate_art_proxy_url,
};
use super::tools::resolve_drop_unit_ex;
use super::trade::{
    build_fallback_poe2_leagues, extract_raw_item_mod_lines, is_market_fit_ok,
    match_wanted_mods_on_lines, normalize_market_slot, rank_market_upgrade_candidates,
    MarketUpgradeFilterOpts,
};
use super::*;
use crate::chat_macros;
use crate::guide_pack::BUNDLED_ARC_GUIDE_ID;
use crate::pob_engine::{
    PoBEngineHandle, PobAnointRankResult, PobBatchCompareRequest, PobBatchItemInput, PobGemInput,
    PobRuneAdvisorResult, PobSkillGroupInput, PobSlotDelta, ShopperWantedMod,
    Trade2UpgradeCandidate,
};
use crate::state::{
    AppConfig, AppPaths, HudState, LiveState, LogParserContext, PriceCache, PriceHistoryEntry,
};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::Utc;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use std::sync::atomic::{
    AtomicBool, AtomicI64, AtomicU16, AtomicU32, AtomicU64, AtomicUsize, Ordering,
};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tower::ServiceExt;

async fn call_json(router: &Router, method: Method, uri: &str, body: Option<Value>) -> Value {
    let mut req_b = Request::builder().method(method).uri(uri);
    let req_body = if let Some(v) = body {
        req_b = req_b.header("content-type", "application/json");
        Body::from(v.to_string())
    } else {
        Body::empty()
    };
    let resp = router
        .clone()
        .oneshot(req_b.body(req_body).unwrap())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK, "non-200 on {uri}");
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).expect("valid json response")
}

#[tokio::test]
async fn pass5_http_calc_endpoints_end_to_end() {
    let tmp = std::env::temp_dir().join(format!(
        "arc-overdrive-http-test-{}",
        std::process::id()
    ));
    let _ = std::fs::create_dir_all(&tmp);

    let mut live = LiveState::default();
    live.character.name = "Cnvert".into();
    live.character.class = "Mercenary".into();
    live.character.level = 39;
    live.character.allocated_count = Some(47);
    live.character.asc_allocated_count = 4;
    live.location.area_code = "G3_1".into();
    live.achievements_seen = vec!["FRAct1Complete".into(), "FRAct2Complete".into()];
    live.checked_bonuses = vec!["a1_beira".into(), "a1_freythorn".into(), "a3_ignagduk".into()];
    live.equipped_gear.insert(
        "Weapon".into(),
        json!({
            "raw": "Item Class: Crossbows\nRarity: Rare\nStorm Bolt\nDyad Crossbow\n--------\nPhysical Damage: 46-95\nAttacks per Second: 1.85\n--------\nItem Level: 36\n--------\n85% increased Physical Damage\n15% increased Attack Speed\n+2 to Level of all Projectile Skills\n"
        }),
    );

    let engine = PoBEngineHandle::spawn(None);
    engine
        .wait_until_ready(Duration::from_secs(20))
        .expect("PoB2 engine boot");

    let mut init_cfg = AppConfig::default();
    init_cfg.active_guide_id = Some(BUNDLED_ARC_GUIDE_ID.to_string());
    let rt: SharedRuntime = Arc::new(AppRuntime {
        paths: AppPaths {
            app_data_dir: tmp.clone(),
            config_path: tmp.join("config.json"),
            state_path: tmp.join("state.json"),
            poe2_docs_dir: tmp.clone(),
            build_planner_dir: tmp.clone(),
            ini_path: tmp.join("poe2_production_Config.ini"),
            overrides_path: tmp.join("overrides.filter"),
            resource_dir: tmp.clone(),
        },
        config: RwLock::new(init_cfg),
        client_log: RwLock::new(None),
        live: RwLock::new(live),
        hud: RwLock::new(HudState::default()),
        price_cache: RwLock::new(PriceCache::default()),
        parser_ctx: Mutex::new(LogParserContext::default()),
        last_written_sig: Mutex::new(String::new()),
        pending_actions: Mutex::new(Vec::new()),
        browser_clip_queue: Mutex::new(Vec::new()),
        popup_item_raw: RwLock::new(None),
        active_whisper: RwLock::new(None),
        whisper_seq: AtomicU64::new(0),
        ctrl_d_in_flight: AtomicBool::new(false),
        last_ctrl_d_clip_seq: AtomicU32::new(0),
        last_browser_hud_ms: AtomicI64::new(0),
        regex_index: AtomicUsize::new(0),
        api_port: AtomicU16::new(8765),
        http_client: reqwest::Client::new(),
        node_names: once_cell::sync::OnceCell::new(),
        pob_engine: engine.clone(),
        pob_config: RwLock::new(None),
        tree_atlas_cache: RwLock::new(None),
        last_scanned_skill_group: RwLock::new(None),
        fresh_skill_scan: AtomicBool::new(false),
        state_rev: AtomicU64::new(0),
        sweep_seq: AtomicU64::new(0),
        sweep_last_event: Mutex::new(None),
        sweep_recalc_pending: AtomicBool::new(false),
        sweep_last_capture_ms: AtomicU64::new(0),
        clipboard_pob_candidate: Mutex::new(None),
        whisper_queue: Mutex::new(Vec::new()),
        active_league_cache: RwLock::new(None),
        oauth_pending_login: Mutex::new(None),
        pob_watcher: Mutex::new(crate::pob_watcher::PobWatcherState::new_custom_only()),
        clip_hash_reset_pending: AtomicBool::new(false),
        sweep_ring_toggle: AtomicBool::new(false),
        last_scanned_skill_sockets: AtomicU32::new(0),
        session_ledger: RwLock::new(crate::roi_tracker::SessionLedger::default()),
        active_guide: RwLock::new(None),
        macro_registry: crate::win32_bridge::new_dynamic_macro_registry(),
        macro_cooldowns: Mutex::new(crate::chat_macros::MacroCooldownTracker::new()),
        last_f10_press_ms: AtomicI64::new(0),
        sweep_charm_cursor: AtomicUsize::new(0),
        sweep_jewel_cursor: AtomicUsize::new(0),
        lens_state: std::sync::Arc::new(crate::stash_lens::LensRuntimeState::new()),
    });
    rt.reload_active_guide();
    rt.sync_macro_registry_from_config();

    let router = build_router(rt.clone());

    // 1. /api/calc/status
    let st = call_json(&router, Method::GET, "/api/calc/status", None).await;
    assert_eq!(st["ok"], true);
    assert_eq!(st["ready"], true);
    assert!(st["tradeStatCount"].as_u64().unwrap_or(0) >= 9000);

    // 2. /api/calc/character
    let ch = call_json(&router, Method::GET, "/api/calc/character", None).await;
    assert_eq!(ch["ok"], true);
    assert!(ch["sheet"]["metrics"]["combinedDps"].as_f64().unwrap_or(0.0) > 100.0);
    assert_eq!(ch["sheet"]["config"]["autoResistancePenalty"], true);
    assert_eq!(ch["sheet"]["config"]["resistancePenalty"], -20);

    // 3. /api/calc/config (toggle Onslaught + explicit -60% penalty, verify M2 no frozen quest mods/enemyLevel, then reset)
    let cfg = call_json(
        &router,
        Method::POST,
        "/api/calc/config",
        Some(json!({ "onslaught": true, "resistancePenalty": -60 })),
    )
    .await;
    assert_eq!(cfg["ok"], true);
    assert_eq!(cfg["sheet"]["config"]["onslaught"], true);
    assert_eq!(cfg["sheet"]["config"]["autoResistancePenalty"], false);
    assert_eq!(cfg["sheet"]["config"]["resistancePenalty"], -60);
    {
        let stored = rt.pob_config.read().unwrap().clone().expect("pob_config stored");
        assert!(stored.custom_mods.is_empty(), "M2: derived quest mods must NOT be frozen into pob_config");
        assert!(stored.enemy_level.is_none(), "M2: derived enemy_level must NOT be frozen into pob_config");
    }

    let cfg_reset = call_json(
        &router,
        Method::POST,
        "/api/calc/config",
        Some(json!({ "reset": true })),
    )
    .await;
    assert_eq!(cfg_reset["ok"], true);
    assert_eq!(cfg_reset["sheet"]["config"]["autoResistancePenalty"], true);
    assert_eq!(cfg_reset["sheet"]["config"]["resistancePenalty"], -20);

    // 4. /api/calc/compare + /api/calc/trade-url
    let sample_gloves = "Item Class: Gloves\nRarity: Rare\nIdle Hands\nBolstered Mitts\n--------\nArmour: 48\nEvasion Rating: 52\n--------\nItem Level: 35\n--------\n+55 to maximum Life\n12% increased Attack Speed\n+28% to Cold Resistance\nAdds 6 to 11 Physical Damage to Attacks\n";
    let cmp = call_json(
        &router,
        Method::POST,
        "/api/calc/compare",
        Some(json!({ "rawText": sample_gloves })),
    )
    .await;
    assert_eq!(cmp["ok"], true);
    assert_eq!(cmp["compare"]["bestSlot"], "Gloves");
    assert!(cmp["compare"]["best"]["clearDpsPct"].as_f64().unwrap_or(0.0) > 0.0);
    assert!(cmp["matchedMods"].as_array().unwrap().len() >= 3);
    assert!(cmp["defaultTradeUrl"].as_str().unwrap_or("").starts_with("https://www.pathofexile.com/trade2/search/poe2/"));

    let turl = call_json(
        &router,
        Method::POST,
        "/api/calc/trade-url",
        Some(json!({
            "parsedItem": cmp["compare"]["parsedItem"],
            "selectedMods": [
                { "statId": cmp["matchedMods"][0]["statId"], "min": cmp["matchedMods"][0]["minRelaxed"] }
            ],
            "equipmentFilters": { "ev": { "min": 45 } },
            "includeBaseType": false
        })),
    )
    .await;
    assert_eq!(turl["ok"], true);
    assert_eq!(turl["filterCount"], 2);
    assert_eq!(
        turl["queryJson"]["query"]["filters"]["equipment_filters"]["filters"]["ev"]["min"],
        json!(45.0)
    );
    assert!(cmp["equipmentDefaults"].as_array().unwrap().iter().any(|d| d["key"] == "ar"));

    // 4b. Pass 2 endpoints: extended combat config, rune advisor, anoint ranker, node power, live skills + Ctrl+C gem!
    let ext_cfg = call_json(
        &router,
        Method::POST,
        "/api/calc/config",
        Some(json!({
            "rage": 30,
            "enemyArmourBroken": true,
            "tailwindStacks": 10,
            "useFrenzyCharges": true,
            "frenzyCharges": 3,
            "enemyLightningExposure": true
        })),
    )
    .await;
    assert_eq!(ext_cfg["ok"], true);
    assert_eq!(ext_cfg["sheet"]["config"]["rage"], 30);
    assert_eq!(ext_cfg["sheet"]["config"]["enemyArmourBroken"], true);
    assert_eq!(ext_cfg["sheet"]["config"]["tailwindStacks"], 10);
    assert_eq!(ext_cfg["sheet"]["config"]["useFrenzyCharges"], true);
    assert_eq!(ext_cfg["sheet"]["config"]["enemyLightningExposure"], true);
    let _ = call_json(&router, Method::POST, "/api/calc/config", Some(json!({ "reset": true }))).await;

    let rune_adv = call_json(&router, Method::GET, "/api/calc/advisor/runes?mode=balanced&limit=8", None).await;
    assert_eq!(rune_adv["ok"], true);
    assert!(rune_adv["advisor"]["evaluatedCount"].as_u64().unwrap_or(0) > 0);

    let anoint_adv = call_json(&router, Method::GET, "/api/calc/advisor/anoints?mode=balanced&limit=8", None).await;
    assert_eq!(anoint_adv["ok"], true);
    assert!(anoint_adv["advisor"]["evaluatedCount"].as_u64().unwrap_or(0) >= 300);

    let np_res = call_json(&router, Method::GET, "/api/calc/tree/node-power?mode=balanced&limit=30", None).await;
    assert_eq!(np_res["ok"], true);
    assert!(!np_res["power"]["nodes"].as_array().unwrap().is_empty());

    let sk_get = call_json(&router, Method::GET, "/api/calc/skills", None).await;
    assert_eq!(sk_get["ok"], true);
    assert_eq!(sk_get["customActive"], false);
    assert!(!sk_get["skills"].as_array().unwrap().is_empty());

    // Ctrl+C Gem scanner with REAL PoE 2 Requirements:\nLevel: 58 block (CRITICAL-1 regression!)
    let gem_raw = "Item Class: Skill Gems\nRarity: Gem\nRapid Shot\n--------\nAttack, Projectile, Fire, Crossbow\nLevel: 14 (Max)\nQuality: +14% (augmented)\n--------\nRequirements:\nLevel: 58\nStr: 65\nDex: 65\n--------\nCorrupted\n";
    let sk_gem = call_json(
        &router,
        Method::POST,
        "/api/calc/skills",
        Some(json!({ "parseGemRaw": gem_raw })),
    )
    .await;
    assert_eq!(sk_gem["ok"], true);
    assert_eq!(sk_gem["customActive"], true);
    assert_eq!(sk_gem["parsedGem"]["name"], "Rapid Shot");
    assert_eq!(sk_gem["parsedGem"]["level"], 14, "CRITICAL-1: Requirements Level: 58 MUST NOT overwrite gem Level: 14!");
    assert_eq!(sk_gem["parsedGem"]["quality"], 14);

    // Unleveled Support Gem with Requirements:\nLevel: 26 must parse level=0, is_support=true!
    let sup_parsed = parse_poe2_gem_clipboard(
        "Item Class: Support Gems\nRarity: Gem\nMartial Tempo\n--------\nSupport, Attack\n--------\nRequirements:\nLevel: 26\nDex: 32\n",
    )
    .expect("support gem parse");
    assert_eq!(sup_parsed.name, "Martial Tempo");
    assert_eq!(sup_parsed.level, 0, "CRITICAL-1: Support gem without Level: property must NOT adopt Requirements Level!");
    assert!(sup_parsed.is_support);

    // Uncut Skill Gem must be rejected cleanly!
    assert!(parse_poe2_gem_clipboard(
        "Item Class: Uncut Skill Gems\nRarity: Currency\nUncut Skill Gem\n--------\nLevel: 14\n"
    ).is_err());

    // CRITICAL-2 regression: End-to-end Ctrl+Alt+C Prismatic Ring with rolled implicit +(7-10)% & explicit rolls!
    let ctrl_alt_c_ring = "Item Class: Rings\nRarity: Rare\nPrismatic Band\nPrismatic Ring\n--------\nItem Level: 75\n--------\n{ Implicit Modifier — Elemental, Resistance }\n+10(7-10)% to all Elemental Resistances (implicit)\n--------\n{ Prefix Modifier \"Vigorous\" (Tier: 2) — Life }\n+68(60-69) to maximum Life\n{ Suffix Modifier \"of the Magma\" (Tier: 2) — Elemental, Fire, Resistance }\n+35(31-35)% to Fire Resistance\n{ Suffix Modifier \"of the Gorilla\" (Tier: 3) — Attribute }\n+24(21-25) to Strength\n";
    let cmp_alt = call_json(
        &router,
        Method::POST,
        "/api/calc/compare",
        Some(json!({ "rawText": ctrl_alt_c_ring })),
    )
    .await;
    assert_eq!(cmp_alt["ok"], true);
    let alt_pseudos = cmp_alt["pseudoMods"].as_array().expect("pseudoMods array");
    let p_ele = alt_pseudos
        .iter()
        .find(|m| m["statId"] == "pseudo.pseudo_total_elemental_resistance")
        .expect("CRITICAL-2: Ctrl+Alt+C implicit +10(7-10)% all ele res MUST feed pseudo_total_elemental_resistance!");
    assert_eq!(
        p_ele["value"].as_f64(),
        Some(65.0),
        "CRITICAL-2: 10*3 + 35 = 65% total ele res (not 35% dropped or 7*3+35=56% tier-min!), got {:?}",
        p_ele
    );
    let p_life = alt_pseudos
        .iter()
        .find(|m| m["statId"] == "pseudo.pseudo_total_life")
        .expect("CRITICAL-2: Ctrl+Alt+C Life + Str MUST feed pseudo_total_life!");
    assert_eq!(p_life["value"].as_f64(), Some(116.0), "68 + 24*2 = 116 total life");

    let sk_reset = call_json(&router, Method::POST, "/api/calc/skills", Some(json!({ "reset": true }))).await;
    assert_eq!(sk_reset["ok"], true);
    assert_eq!(sk_reset["customActive"], false);

    // 5. /api/calc/slot-weights
    let sw = call_json(&router, Method::GET, "/api/calc/slot-weights?slot=Gloves&mode=balanced", None).await;
    assert_eq!(sw["ok"], true);
    assert!(!sw["weights"]["weights"].as_array().unwrap().is_empty());
    assert!(sw["tradeQuery"]["url"].as_str().unwrap_or("").contains("trade2/search/poe2/"));

    // 6. /api/calc/advisor/slots
    let adv = call_json(&router, Method::GET, "/api/calc/advisor/slots?mode=balanced&maxPrice=15", None).await;
    assert_eq!(adv["ok"], true);
    assert!(!adv["advisor"]["slots"].as_array().unwrap().is_empty());

    // 7. /api/calc/export-pob
    let exp = call_json(&router, Method::POST, "/api/calc/export-pob", None).await;
    assert_eq!(exp["ok"], true);
    assert!(exp["shareCode"].as_str().unwrap_or("").len() > 20);

    // 8. /api/hud protects real PoB2 weaknessNote from legacy browser overwrite, enforces baseStateRev race guard,
    //    never clobbers equippedGear/equippedXbow/checkedBonuses, and /api/gear/equip handles authoritative equip/clear!
    let cur_rev_8 = rt.current_state_rev();
    assert!(cur_rev_8 > 0, "stateRev should already be > 0 after skill mutations");
    let st_rev_check = call_json(&router, Method::GET, "/api/state", None).await;
    assert_eq!(st_rev_check["stateRev"].as_u64(), Some(cur_rev_8), "P0-2: GET /api/state must inject stateRev");

    // Missing or stale baseStateRev when stateRev > 0 MUST set staleRejected=true and reject state writes!
    let hud_no_rev = call_json(
        &router,
        Method::POST,
        "/api/hud",
        Some(json!({
            "level": 99,
            "equippedXbow": { "raw": "Item Class: Crossbows\nRarity: Rare\nStale NoRev\nDyad Crossbow\n" },
            "equippedGear": {}
        })),
    )
    .await;
    assert_eq!(hud_no_rev["staleRejected"], true, "P0-2: missing baseStateRev with stateRev > 0 must be staleRejected");
    assert_eq!(rt.live.read().unwrap().character.level, 39, "P0-2: stale /api/hud must NOT overwrite character.level");
    assert!(rt.live.read().unwrap().equipped_xbow.is_none(), "P0-2: missing baseStateRev must NOT overwrite equippedXbow");
    assert!(rt.live.read().unwrap().equipped_gear.contains_key("Weapon"), "P0-2: missing baseStateRev must NOT overwrite equippedGear");

    let hud_old_rev = call_json(
        &router,
        Method::POST,
        "/api/hud",
        Some(json!({
            "baseStateRev": cur_rev_8.saturating_sub(1),
            "level": 99,
            "equippedXbow": { "raw": "Item Class: Crossbows\nRarity: Rare\nStale OldRev\nDyad Crossbow\n" },
            "equippedGear": {}
        })),
    )
    .await;
    assert_eq!(hud_old_rev["staleRejected"], true, "P0-2: stale baseStateRev must be staleRejected");
    assert_eq!(rt.live.read().unwrap().character.level, 39);
    assert!(rt.live.read().unwrap().equipped_xbow.is_none(), "P0-2: stale baseStateRev must NOT overwrite equippedXbow");

    // Even with fresh baseStateRev, POST /api/hud must NOT clobber equippedGear, equippedXbow, or checkedBonuses,
    // and must NOT overwrite real PoB2 weaknessNote!
    let hud_fresh = call_json(
        &router,
        Method::POST,
        "/api/hud",
        Some(json!({
            "baseStateRev": cur_rev_8,
            "weaknessNote": "Fake ilvl outdated warning",
            "checkedBonuses": [],
            "equippedXbow": { "raw": "Item Class: Crossbows\nRarity: Rare\nGhost\nDyad Crossbow\n" },
            "equippedGear": {}
        })),
    )
    .await;
    assert_eq!(hud_fresh["staleRejected"], false);
    assert!(rt.live.read().unwrap().equipped_gear.contains_key("Weapon"), "v8.5.0: /api/hud must NOT clobber equipped_gear");
    assert!(rt.live.read().unwrap().equipped_xbow.is_none(), "v8.5.0: /api/hud must NOT overwrite equipped_xbow");
    assert_eq!(rt.live.read().unwrap().checked_bonuses.len(), 3, "v8.5.0: /api/hud must NOT clobber checked_bonuses");

    // Authoritative POST /api/gear/equip sets equipped_xbow & clearAll clears Weapon without ghost resurrection!
    let eq_ghost = call_json(
        &router,
        Method::POST,
        "/api/gear/equip",
        Some(json!({
            "raw": "Item Class: Crossbows\nRarity: Rare\nGhost\nDyad Crossbow\n"
        })),
    )
    .await;
    assert_eq!(eq_ghost["ok"], true);
    assert!(rt.live.read().unwrap().equipped_xbow.is_some());
    let eq_clr_all = call_json(
        &router,
        Method::POST,
        "/api/gear/equip",
        Some(json!({ "clearAll": true })),
    )
    .await;
    assert_eq!(eq_clr_all["ok"], true);
    assert_eq!(eq_clr_all["cleared"], true);
    assert!(rt.live.read().unwrap().equipped_xbow.is_none(), "C2: clearAll must clear live.equipped_xbow");
    assert!(rt.live.read().unwrap().equipped_gear.is_empty(), "C2: clearAll must clear live.equipped_gear");
    let cleared_sync = call_json(&router, Method::POST, "/api/calc/sync", None).await;
    assert_eq!(cleared_sync["ok"], true);
    assert!(cleared_sync["sheet"]["equippedSlots"]["Weapon 1"].is_null(), "C2: ghost weapon must not linger in PoB2");

    let hud = call_json(&router, Method::GET, "/api/hud", None).await;
    assert!(!hud["weaknessNote"].as_str().unwrap_or("").contains("Fake ilvl"));
    assert!(hud["pobSummary"].as_str().unwrap_or("").contains("DPS"));

    // 9. v5.2 Pass 1: /api/tree exports full multi-class PoE 2 1.0 atlas merged with ARC Overdrive guide!
    let tree_v = call_json(&router, Method::GET, "/api/tree", None).await;
    assert_eq!(tree_v["ok"], true);
    assert_eq!(tree_v["fullAtlas"], true);
    assert_eq!(tree_v["treeVersion"], "1_0");
    assert_eq!(tree_v["mercStartKey"], "50986");
    assert_eq!(tree_v["gemlingStartKey"], "55536");
    assert!(tree_v["bisAnoint"].is_object());
    let t_nodes = tree_v["nodes"].as_array().expect("nodes array");
    let t_edges = tree_v["edges"].as_array().expect("edges array");
    let t_classes = tree_v["classes"].as_array().expect("classes array");
    let t_groups = tree_v["groups"].as_array().expect("groups array");
    assert!(t_nodes.len() >= 3000, "Full PoE 2 1.0 atlas must have >= 3000 nodes, got {}", t_nodes.len());
    assert!(t_edges.len() >= 3500, "Full PoE 2 1.0 atlas must have >= 3500 edges, got {}", t_edges.len());
    assert!(t_classes.len() >= 6, "Must export all PoE 2 classes, got {}", t_classes.len());
    assert!(
        t_groups.iter().all(|g| g["radii"].as_array().map(|a| !a.is_empty()).unwrap_or(false)),
        "Gate #1 Fix #5: empty-orbit groups must be omitted"
    );
    assert!(
        t_edges.iter().any(|e| e.get("cx").is_some() && e.get("cy").is_some()),
        "Full atlas must preserve curved orbital arc centers (cx/cy)"
    );
    let merged_build_count = t_nodes.iter().filter(|n| n.get("build").is_some()).count();
    assert_eq!(merged_build_count, 151, "All 151 ARC Overdrive v2.2 build nodes must merge cleanly");
    assert_eq!(tree_v["mainCount"], 103);
    assert_eq!(tree_v["ws1Count"], 20);
    assert_eq!(tree_v["ws2Count"], 20);
    assert_eq!(tree_v["ascCount"], 8);
    assert_eq!(tree_v["bisAnoint"]["name"], "Grace of the Ancestors");
    let asc_set: std::collections::HashSet<&str> = t_nodes
        .iter()
        .filter_map(|n| n["asc"].as_str())
        .filter(|s| !s.is_empty())
        .collect();
    assert!(asc_set.len() >= 12, "Full atlas must include >= 12 PoE 2 ascendancies, got {}", asc_set.len());
    // Gate #1 Fix #3: Verify Abyssal Lich `replaces` and Gemling `internalId` metadata!
    let all_ascs: Vec<&Value> = t_classes
        .iter()
        .filter_map(|c| c["ascendancies"].as_array())
        .flatten()
        .collect();
    assert!(
        all_ascs.iter().any(|a| a["name"] == "Abyssal Lich" && a["replaces"] == "Lich"),
        "Abyssal Lich must export replaces='Lich'"
    );
    assert!(
        all_ascs.iter().any(|a| a["name"] == "Gemling Legionnaire" && a["internalId"] == "Mercenary3"),
        "Gemling Legionnaire must export internalId='Mercenary3'"
    );

    // 10. v5.2 Pass 2: /api/pob/update-status + hot-reload bundle smoke test!
    let upd_st = call_json(&router, Method::GET, "/api/pob/update-status", None).await;
    assert_eq!(upd_st["ok"], true);
    assert_eq!(upd_st["reloadGen"], 0);
    assert!(upd_st["tradeStatCount"].as_u64().unwrap_or(0) >= 9000);
    assert_eq!(upd_st["bundledAvailable"], true);

    // Trigger a live hot-reload against the active bundle and verify reloadGen increments & caches rebuild cleanly
    let eq_reload = call_json(
        &router,
        Method::POST,
        "/api/gear/equip",
        Some(json!({
            "raw": "Item Class: Crossbows\nRarity: Rare\nReload Test Bow\nDyad Crossbow\n--------\nPhysical Damage: 35-65\nAttacks per Second: 1.85\n--------\n85% increased Physical Damage\nAdds 10 to 20 Lightning Damage\n"
        })),
    )
    .await;
    assert_eq!(eq_reload["ok"], true);
    let eng_clone = engine.clone();
    let reloaded = tokio::task::spawn_blocking(move || {
        eng_clone.reload_bundle(None, Duration::from_secs(20))
    })
    .await
    .unwrap()
    .expect("hot reload_bundle must succeed");
    assert_eq!(reloaded.reload_gen, 1, "reloadGen must increment after hot-reload");
    if let Ok(mut tc) = rt.tree_atlas_cache.write() {
        *tc = None;
    }
    let st_after = call_json(&router, Method::GET, "/api/calc/status", None).await;
    assert_eq!(st_after["reloadGen"], 1);
    let ch_after = call_json(&router, Method::GET, "/api/calc/character", None).await;
    assert_eq!(ch_after["ok"], true);
    assert!(ch_after["sheet"]["metrics"]["combinedDps"].as_f64().unwrap_or(0.0) > 100.0);
    let tree_after = call_json(&router, Method::GET, "/api/tree", None).await;
    assert_eq!(tree_after["fullAtlas"], true);

    // 11. v5.2 Pass 3: Offline end-to-end Market Upgrade Scanner (Trade 2 JSON -> PoB2 Batch Sim -> Scope Filtering)!
    use crate::pob_engine::reconstruct_poe2_item_text_from_trade_json;
    let glove_in_scope = json!({
        "identified": true,
        "rarity": "Rare",
        "name": "Tempest Grip",
        "typeLine": "Bolstered Mitts",
        "ilvl": 40,
        "sockets": [{ "group": 0, "type": "rune" }],
        "properties": [
            { "name": "Armour", "values": [["58", 0]] },
            { "name": "Evasion Rating", "values": [["64", 0]] }
        ],
        "requirements": [{ "name": "Level", "values": [["41", 0]] }],
        "explicitMods": [
            "+65 to maximum Life",
            "16% increased Attack Speed",
            "Adds 8 to 15 [Lightning|Lightning Damage] to Attacks",
            "+32% to [Cold|Cold Resistance]"
        ]
    });
    let glove_over_level = json!({
        "identified": true,
        "rarity": "Rare",
        "name": "Endgame Mitts",
        "typeLine": "Bolstered Mitts",
        "ilvl": 78,
        "requirements": [{ "name": "Level", "values": [["62", 0]] }],
        "explicitMods": ["+95 to maximum Life", "20% increased Attack Speed"]
    });
    let glove_over_budget = json!({
        "identified": true,
        "rarity": "Rare",
        "name": "Expensive Mitts",
        "typeLine": "Bolstered Mitts",
        "ilvl": 44,
        "requirements": [{ "name": "Level", "values": [["38", 0]] }],
        "explicitMods": ["+70 to maximum Life", "15% increased Attack Speed"]
    });

    let cands = vec![
        Trade2UpgradeCandidate {
            id: "c_ok".into(),
            item_raw: reconstruct_poe2_item_text_from_trade_json(&glove_in_scope).unwrap(),
            item_name: "Tempest Grip Bolstered Mitts".into(),
            base_type: "Bolstered Mitts".into(),
            rarity: "Rare".into(),
            price: 8.0,
            currency: "exalted".into(),
            display: "8 ex".into(),
            exalted_equiv: Some(8.0),
            indexed_at: String::new(),
            age_label: "5m ago".into(),
            seller: "TraderA".into(),
            account_name: "TraderA#1111".into(),
            instant_buyout: true,
            listing_method: "buyout".into(),
            whisper: String::new(),
            buyout_fee: Some(1200),
            corrupted: false,
            ilvl: 40,
            req_level: 41,
            sockets: 1,
            icon_url: None,
            ..Default::default()
        },
        Trade2UpgradeCandidate {
            id: "c_hi_lvl".into(),
            item_raw: reconstruct_poe2_item_text_from_trade_json(&glove_over_level).unwrap(),
            item_name: "Endgame Mitts Bolstered Mitts".into(),
            base_type: "Bolstered Mitts".into(),
            rarity: "Rare".into(),
            price: 5.0,
            currency: "exalted".into(),
            display: "5 ex".into(),
            exalted_equiv: Some(5.0),
            indexed_at: String::new(),
            age_label: "2m ago".into(),
            seller: "TraderB".into(),
            account_name: "TraderB#2222".into(),
            instant_buyout: true,
            listing_method: "buyout".into(),
            whisper: String::new(),
            buyout_fee: Some(1000),
            corrupted: false,
            ilvl: 78,
            req_level: 62,
            sockets: 0,
            icon_url: None,
            ..Default::default()
        },
        Trade2UpgradeCandidate {
            id: "c_expensive".into(),
            item_raw: reconstruct_poe2_item_text_from_trade_json(&glove_over_budget).unwrap(),
            item_name: "Expensive Mitts Bolstered Mitts".into(),
            base_type: "Bolstered Mitts".into(),
            rarity: "Rare".into(),
            price: 90.0,
            currency: "exalted".into(),
            display: "90 ex".into(),
            exalted_equiv: Some(90.0),
            indexed_at: String::new(),
            age_label: "1m ago".into(),
            seller: "TraderC".into(),
            account_name: "TraderC#3333".into(),
            instant_buyout: false,
            listing_method: String::new(),
            whisper: "@TraderC Hi, I would like to buy your Expensive Mitts".into(),
            buyout_fee: None,
            corrupted: false,
            ilvl: 44,
            req_level: 38,
            sockets: 0,
            icon_url: None,
            ..Default::default()
        },
        Trade2UpgradeCandidate {
            id: "c_unpriced".into(),
            item_raw: reconstruct_poe2_item_text_from_trade_json(&glove_over_budget).unwrap(),
            item_name: "Unpriced Mitts Bolstered Mitts".into(),
            base_type: "Bolstered Mitts".into(),
            rarity: "Rare".into(),
            price: 0.0,
            currency: String::new(),
            display: "Unpriced".into(),
            exalted_equiv: None,
            indexed_at: String::new(),
            age_label: "1m ago".into(),
            seller: "TraderD".into(),
            account_name: "TraderD#4444".into(),
            instant_buyout: false,
            listing_method: String::new(),
            whisper: String::new(),
            buyout_fee: None,
            corrupted: false,
            ilvl: 44,
            req_level: 38,
            sockets: 0,
            icon_url: None,
            ..Default::default()
        },
    ];

    let batch_items: Vec<PobBatchItemInput> = cands
        .iter()
        .map(|c| PobBatchItemInput {
            id: c.id.clone(),
            raw_text: c.item_raw.clone(),
        })
        .collect();
    let eng_b = engine.clone();
    let batch_out = tokio::task::spawn_blocking(move || {
        eng_b.compare_items_batch(
            PobBatchCompareRequest {
                slot_name: Some("Gloves".into()),
                mode: "balanced".into(),
                simulate_fair_sockets: false,
                auto_max_quality: None,
                items: batch_items,
            },
            Duration::from_secs(15),
        )
    })
    .await
    .unwrap()
    .expect("batch compare must succeed");
    assert_eq!(batch_out.evaluated_count, 4);

    // Scope: Lv 39 char, upcoming Level Cap <= 44 (+5), Budget <= 15 Ex, Min Gain >= 3%, Require Fit = true
    // Gate #3 C2: c_unpriced MUST be filtered out when max_price_ex is set!
    let (ranked, filtered_out) = rank_market_upgrade_candidates(
        &cands,
        &batch_out,
        &MarketUpgradeFilterOpts {
            char_level: 39,
            max_req_level: Some(44),
            max_price_ex: Some(15.0),
            min_gain_pct: 3.0,
            require_fit: true,
            sort_by: "gain",
            wanted_mods: &[],
        },
    );
    assert_eq!(ranked.len(), 1, "Only c_ok is within Level <= 44 and priced <= 15ex");
    assert_eq!(filtered_out, 3);
    assert_eq!(ranked[0].id, "c_ok");
    assert_eq!(ranked[0].levels_away, 2, "Req Lv 41 on Lv 39 char = 2 levels away");
    assert!(ranked[0].fit_ok, "Upcoming Lv 41 item within cap must STILL pass fitOk!");
    assert!(ranked[0].mode_gain_pct >= 3.0);
    assert!(ranked[0].gain_per_exalt.unwrap_or(0.0) > 0.0);

    // Gate #3 M2: Inactive Ring 3 MUST fail cleanly BEFORE hitting Trade 2!
    let ring3_res = call_json(
        &router,
        Method::POST,
        "/api/calc/market-upgrades",
        Some(json!({ "slot": "Ring 3", "mode": "balanced" })),
    )
    .await;
    assert_eq!(ring3_res["ok"], false);
    assert!(
        ring3_res["error"].as_str().unwrap_or("").to_ascii_lowercase().contains("not unlocked")
            || ring3_res["error"].as_str().unwrap_or("").to_ascii_lowercase().contains("inactive"),
        "Inactive Ring 3 must return clear error before live Trade 2 call, got {:?}",
        ring3_res
    );

    // 13. v5.2.1 Regression: Clear & Scan Real Gems + Sequential Support Linking + Zero Crossbow Shot Duplication!
    let clr_res = call_json(
        &router,
        Method::POST,
        "/api/calc/skills",
        Some(json!({ "clearForScan": true })),
    )
    .await;
    assert_eq!(clr_res["ok"], true);
    assert_eq!(clr_res["freshScan"], true);
    assert_eq!(clr_res["skills"].as_array().map(|a| a.len()), Some(0));

    // Copying a support before any skill during fresh scan must explain clearly
    let sup_first = call_json(
        &router,
        Method::POST,
        "/api/calc/skills",
        Some(json!({ "parseGemRaw": "Item Class: Support Gems\nRarity: Gem\nRapid Attacks I\n--------\nAttack" })),
    )
    .await;
    assert_eq!(sup_first["ok"], false);

    // Scan Rapid Shot Lv10 (Sockets: G G G) -> Group 0 with ZERO phantom guide supports & ZERO Crossbow Shot
    let g1 = call_json(
        &router,
        Method::POST,
        "/api/calc/skills",
        Some(json!({ "parseGemRaw": "Item Class: Skill Gems\nRarity: Gem\nRapid Shot\n--------\nLevel: 10\n--------\nSockets: G G G \n" })),
    )
    .await;
    assert_eq!(g1["ok"], true);
    assert_eq!(g1["parsedGem"]["socketCount"], 3);
    let sk1 = g1["skills"].as_array().expect("skills array");
    assert_eq!(sk1.len(), 1, "Fresh scan must have ONLY Rapid Shot (zero phantom guide gems or Crossbow Shot!), got {:?}", sk1);
    assert_eq!(sk1[0]["gems"].as_array().unwrap().len(), 1);

    // Link Rapid Attacks I -> attaches to Group 0 (Rapid Shot)
    let s1 = call_json(
        &router,
        Method::POST,
        "/api/calc/skills",
        Some(json!({ "parseGemRaw": "Item Class: Support Gems\nRarity: Gem\nRapid Attacks I\n--------\nSupport" })),
    )
    .await;
    assert_eq!(s1["ok"], true);
    assert_eq!(s1["parsedGem"]["groupIndex"], 0);
    assert_eq!(s1["skills"][0]["gems"].as_array().unwrap().len(), 2);

    // Scan Shockburst Shards Lv10 -> Group 1 (role = boss)
    let g2 = call_json(
        &router,
        Method::POST,
        "/api/calc/skills",
        Some(json!({ "parseGemRaw": "Item Class: Skill Gems\nRarity: Gem\nShockburst Shards\n--------\nLevel: 10\n--------\nSockets: G G \n" })),
    )
    .await;
    assert_eq!(g2["ok"], true);
    assert_eq!(g2["parsedGem"]["groupIndex"], 1);
    assert_eq!(g2["skills"].as_array().unwrap().len(), 2);

    // Link Rapid Attacks I again -> MUST attach to Group 1 (Shockburst Shards), NOT hijack Group 0!
    let s2 = call_json(
        &router,
        Method::POST,
        "/api/calc/skills",
        Some(json!({ "parseGemRaw": "Item Class: Support Gems\nRarity: Gem\nRapid Attacks I\n--------\nSupport" })),
    )
    .await;
    assert_eq!(s2["ok"], true);
    assert_eq!(s2["parsedGem"]["groupIndex"], 1);
    assert_eq!(s2["skills"][1]["gems"].as_array().unwrap().len(), 2);

    // Scan Herald of Thunder Lv10 (Item Class: Skill Gems + Reservation: 30 Spirit) -> Group 2, isSpirit=true
    let g3 = call_json(
        &router,
        Method::POST,
        "/api/calc/skills",
        Some(json!({ "parseGemRaw": "Item Class: Skill Gems\nRarity: Gem\nHerald of Thunder\n--------\nBuff, Persistent\nLevel: 10\nReservation: 30 Spirit\n--------\nSockets: G G \n" })),
    )
    .await;
    assert_eq!(g3["ok"], true);
    assert_eq!(g3["parsedGem"]["isSpirit"], true);
    assert_eq!(g3["parsedGem"]["groupIndex"], 2);
    let sk3 = g3["skills"].as_array().unwrap();
    assert_eq!(sk3.len(), 3, "Must have exactly 3 real groups (zero Crossbow Shot duplicates!), got {:?}", sk3);
    for grp in sk3 {
        assert!(
            !grp["gems"].as_array().unwrap().iter().any(|gm| gm["name"] == "Crossbow Shot"),
            "Weapon-granted Crossbow Shot must never leak into sheet.skills!"
        );
    }

    // 14. v5.2.2 Regression: /api/calc/gems returns full PoE 2 Skill, Spirit & Support gem catalog
    let gems_res = call_json(&router, Method::GET, "/api/calc/gems", None).await;
    assert_eq!(gems_res["ok"], true);
    let g_arr = gems_res["gems"].as_array().expect("gems array");
    assert!(g_arr.len() >= 300, "Expected >=300 real PoE 2 gems in catalog, got {}", g_arr.len());
    assert!(g_arr.iter().any(|g| g["name"] == "Rapid Shot" && g["isSupport"] == false));
    assert!(g_arr.iter().any(|g| g["name"] == "Rapid Attacks I" && g["isSupport"] == true));
    assert!(g_arr.iter().any(|g| g["name"] == "Herald of Thunder" && g["isSpirit"] == true));

    // =====================================================================
    // 15. v6.0 Wave 2 End-to-End Regression Suite (All 7 Deliverables!)
    // =====================================================================

    // 15a. Authoritative POST /api/gear/equip + warning line stripping + canonical slot map + Undo
    let warn_helm = "Item Class: Helmets\nRarity: Rare\nYou cannot use this item. Its stats will be ignored\nStorm Crown\nHooded Mask\n--------\nItem Level: 45\n--------\n+75 to maximum Life\n+30% to Cold Resistance\n";
    let eq1 = call_json(
        &router,
        Method::POST,
        "/api/gear/equip",
        Some(json!({ "raw": warn_helm })),
    )
    .await;
    assert_eq!(eq1["ok"], true);
    assert_eq!(eq1["slot"], "Helm");
    assert_eq!(eq1["itemName"], "Storm Crown");
    assert_eq!(eq1["prevRaw"], "");
    let rev_after_eq1 = eq1["stateRev"].as_u64().unwrap_or(0);
    assert!(rev_after_eq1 > 0);

    // Replace Helm via explicit "Helmet" alias -> maps cleanly to "Helm" and returns prevRaw!
    let helm2 = "Item Class: Helmets\nRarity: Rare\nIron Visor\nHooded Mask\n--------\n+90 to maximum Life\n";
    let eq2 = call_json(
        &router,
        Method::POST,
        "/api/gear/equip",
        Some(json!({ "raw": helm2, "slot": "Helmet" })),
    )
    .await;
    assert_eq!(eq2["ok"], true);
    assert_eq!(eq2["slot"], "Helm");
    assert_eq!(eq2["itemName"], "Iron Visor");
    assert!(eq2["prevRaw"].as_str().unwrap_or("").contains("Storm Crown"));
    assert!(!eq2["prevRaw"].as_str().unwrap_or("").contains("You cannot use this item"));

    // Undo Helm swap restores Storm Crown!
    let eq_undo = call_json(
        &router,
        Method::POST,
        "/api/gear/equip",
        Some(json!({ "raw": eq2["prevRaw"], "slot": "Helm", "undo": true })),
    )
    .await;
    assert_eq!(eq_undo["ok"], true);
    assert_eq!(eq_undo["itemName"], "Storm Crown");

    // 15b. parse_poe2_gem_clipboard strips "You cannot use this item..." warning cleanly!
    let unusable_gem = "Item Class: Skill Gems\nRarity: Gem\nYou cannot use this item. Its stats will be ignored\nShockburst Shards\n--------\nAttack, Projectile, Lightning\nLevel: 12\nQuality: +20%\n--------\nRequirements:\nLevel: 52\n";
    let parsed_unusable = parse_poe2_gem_clipboard(unusable_gem).expect("strip unusable warning on gem");
    assert_eq!(parsed_unusable.name, "Shockburst Shards");
    assert_eq!(parsed_unusable.level, 12);
    assert_eq!(parsed_unusable.quality, 20);

    // 15c. gem_base_family in-place support upgrade + targetGroup linking!
    assert_eq!(gem_base_family("Rapid Attacks I"), "rapid attacks");
    assert_eq!(gem_base_family("Rapid Attacks II"), "rapid attacks");
    assert_eq!(gem_base_family("Double Barrel III"), "double barrel");
    assert_eq!(gem_base_family("Efficiency IV"), "efficiency");
    assert_eq!(gem_base_family("Vitality"), "vitality");

    // Upgrade Rapid Attacks I -> Rapid Attacks II specifically on "Rapid Shot" via targetGroup!
    let sup_upg = call_json(
        &router,
        Method::POST,
        "/api/calc/skills",
        Some(json!({
            "parseGemRaw": "Item Class: Support Gems\nRarity: Gem\nRapid Attacks II\n--------\nSupport",
            "targetGroup": "Rapid Shot"
        })),
    )
    .await;
    assert_eq!(sup_upg["ok"], true);
    assert_eq!(sup_upg["parsedGem"]["groupIndex"], 0);
    let rs_gems = sup_upg["skills"][0]["gems"].as_array().unwrap();
    assert_eq!(rs_gems.len(), 2, "Rapid Attacks II must replace Rapid Attacks I in-place (not duplicate!)");
    assert!(
        rs_gems.iter().any(|g| g["name"] == "Rapid Attacks II"),
        "Expected Rapid Attacks II in Rapid Shot group, got {:?}",
        rs_gems
    );
    assert!(
        !rs_gems.iter().any(|g| g["name"] == "Rapid Attacks I"),
        "Old Rapid Attacks I must be replaced in-place"
    );

    // 15d. Rust-owned F6 Guided Sweep Engine: toggle ON, gear + dup + gem + PoB candidate + combat auto-pause!
    let scan_on = call_json(
        &router,
        Method::POST,
        "/api/action",
        Some(json!({ "action": "toggle_scan_mode", "value": true })),
    )
    .await;
    assert_eq!(scan_on["ok"], true);
    assert_eq!(scan_on["scanMode"], true);

    let boots_raw = "Item Class: Boots\nRarity: Rare\nWind Striders\nEmbossed Boots\n--------\n30% increased Movement Speed\n+65 to maximum Life\n";
    assert!(crate::log_parser::process_clipboard_text(&rt, boots_raw));
    assert!(rt.sweep_recalc_pending.load(Ordering::SeqCst));
    let hud_sweep = call_json(&router, Method::GET, "/api/hud", None).await;
    assert_eq!(hud_sweep["sweep"]["active"], true);
    assert_eq!(hud_sweep["sweep"]["lastEvent"]["kind"], "gear");
    assert_eq!(hud_sweep["sweep"]["lastEvent"]["slot"], "Boots");
    assert!(hud_sweep["pob"]["clearDps"].as_f64().unwrap_or(0.0) > 0.0);
    assert!(hud_sweep["pob"]["fireRes"].is_i64());
    assert!(hud_sweep["pob"]["spiritFree"].is_i64());

    // Duplicate copy during F6 scan emits kind: "dup" feedback!
    assert!(!crate::log_parser::process_clipboard_text(&rt, boots_raw));
    let hud_dup = call_json(&router, Method::GET, "/api/hud", None).await;
    assert_eq!(hud_dup["sweep"]["lastEvent"]["kind"], "dup");

    // PoB2 URL copied to clipboard stores candidate WITHOUT overwriting live.pob_import!
    assert!(!crate::log_parser::process_clipboard_text(&rt, "https://pobb.in/AbCdEf1234"));
    let sync_st = call_json(&router, Method::GET, "/api/sync/status", None).await;
    assert_eq!(sync_st["ok"], true);
    assert_eq!(sync_st["activeProfile"], "arc_v2_merc");
    assert_eq!(sync_st["clipboardPobCandidate"]["kind"], "url");
    assert_eq!(sync_st["clipboardPobCandidate"]["raw"], "https://pobb.in/AbCdEf1234");
    assert!(rt.live.read().unwrap().pob_import.is_none());

    let dism = call_json(&router, Method::POST, "/api/clipboard-pob/dismiss", None).await;
    assert_eq!(dism["ok"], true);
    assert!(rt.clipboard_pob_candidate.lock().unwrap().is_none());

    // Entering a combat zone via Client.txt auto-pauses F6 Scan Mode!
    let combat_log = "2026/04/10 14:00:00 12345 [INFO Client 1] : You have entered Jungle Ruins.\n";
    assert!(crate::log_parser::update_state_from_log_text(&rt, combat_log, false));
    assert!(!rt.hud.read().unwrap().scan_mode, "F6 Scan Mode must auto-pause in combat zone!");
    assert!(rt.hud.read().unwrap().toast_text.contains("auto-paused"));

    // 15e. Profile-aware v2.0 level-up alerts (ZERO stale v1.0 traps!) + live whisper queue pop-by-seq!
    let lvl_log = "2026/04/10 14:05:00 12345 [INFO Client 1] : Cnvert (Gemling Legionnaire) is now level 41\n\
                   2026/04/10 14:05:05 12345 [INFO Client 1] @From BuyerOne: Hi, I would like to buy your ring\n\
                   2026/04/10 14:05:08 12345 [INFO Client 1] @From BuyerTwo: Hi, I would like to buy your boots\n";
    assert!(crate::log_parser::update_state_from_log_text(&rt, lvl_log, false));
    let ms_body = rt.hud.read().unwrap().milestone_body.clone();
    assert!(ms_body.contains("Emergency Reload") && ms_body.contains("Cooldown Recovery I"));
    assert!(!ms_body.contains("Streamlined Rounds") && !ms_body.contains("Falcon Technique"));

    let wh_get = call_json(&router, Method::GET, "/api/whisper-bar", None).await;
    assert_eq!(wh_get["ok"], true);
    assert_eq!(wh_get["whispers"].as_array().map(|a| a.len()), Some(2));
    let first_seq = wh_get["whispers"][0]["seq"].as_u64().unwrap();
    let wh_pop = call_json(
        &router,
        Method::POST,
        "/api/whisper-bar",
        Some(json!({ "seq": first_seq })),
    )
    .await;
    assert_eq!(wh_pop["ok"], true);
    assert_eq!(wh_pop["remaining"], 1);
    let wh_get2 = call_json(&router, Method::GET, "/api/whisper-bar", None).await;
    assert_eq!(wh_get2["whispers"].as_array().map(|a| a.len()), Some(1));
    assert_eq!(wh_get2["whisper"]["from"], "BuyerTwo");

    // 15f. Single-source GET /api/gem-advice (ARC v2.0 + Freeform universal + POST /api/profile)
    let adv_arc = call_json(&router, Method::GET, "/api/gem-advice?kind=skill&tier=9&level=39", None).await;
    assert_eq!(adv_arc["ok"], true);
    assert_eq!(adv_arc["profile"], "arc_v2_merc");
    assert!(adv_arc["advice"].as_str().unwrap_or("").contains("Shockburst Shards"));
    assert!(adv_arc["advice"].as_str().unwrap_or("").contains("20%Q FIRST"));
    assert!(adv_arc["bossTip"].as_str().unwrap_or("").contains("Galvanic Rounds"));

    let prof_set = call_json(
        &router,
        Method::POST,
        "/api/profile",
        Some(json!({ "activeProfile": "freeform" })),
    )
    .await;
    assert_eq!(prof_set["ok"], true);
    assert_eq!(prof_set["activeProfile"], "freeform");

    let adv_free = call_json(&router, Method::GET, "/api/gem-advice?kind=support&tier=3&level=39", None).await;
    assert_eq!(adv_free["ok"], true);
    assert_eq!(adv_free["profile"], "freeform");
    assert!(adv_free["advice"].as_str().unwrap_or("").contains("Cost Multipliers"));
    let _ = call_json(&router, Method::POST, "/api/profile", Some(json!({ "activeProfile": null }))).await;

    // 15g. Official GGG OAuth endpoints (ToS guard rejects "pob", accepts valid ID, clean status/logout)
    let oa_st0 = call_json(&router, Method::GET, "/api/oauth/status", None).await;
    assert_eq!(oa_st0["ok"], true);
    assert_eq!(oa_st0["configured"], false);

    let oa_spoof = call_json(
        &router,
        Method::POST,
        "/api/oauth/config",
        Some(json!({ "clientId": "pob" })),
    )
    .await;
    assert_eq!(oa_spoof["ok"], false, "GGG ToS guard must reject spoofed client_id 'pob'!");

    let oa_ok = call_json(
        &router,
        Method::POST,
        "/api/oauth/config",
        Some(json!({ "clientId": "arc_overdrive_test_client" })),
    )
    .await;
    assert_eq!(oa_ok["ok"], true);
    assert_eq!(oa_ok["configured"], true);
    assert_eq!(oa_ok["clientId"], "arc_overdrive_test_client");

    let oa_out = call_json(&router, Method::POST, "/api/oauth/logout", None).await;
    assert_eq!(oa_out["ok"], true);

    // 15h. PoB2 Local Watcher + /api/pob/import-file + /api/import/character-json
    let watch_dir = tmp.join("watch_builds");
    let _ = std::fs::create_dir_all(&watch_dir);
    let sample_char_json = json!({
        "character": {
            "name": "JsonHero",
            "class": "Ranger",
            "league": "Conquerors of Wraeclast",
            "level": 55,
            "equipment": [],
            "passives": { "hashes": [] },
            "skills": []
        }
    });
    let char_json_path = watch_dir.join("poe_api_response.json");
    std::fs::write(&char_json_path, sample_char_json.to_string()).unwrap();

    let w_post = call_json(
        &router,
        Method::POST,
        "/api/pob/watcher",
        Some(json!({ "enabled": true, "customPath": watch_dir.to_string_lossy() })),
    )
    .await;
    assert_eq!(w_post["ok"], true);
    assert_eq!(w_post["enabled"], true);

    let imp_file = call_json(
        &router,
        Method::POST,
        "/api/pob/import-file",
        Some(json!({ "path": char_json_path.to_string_lossy() })),
    )
    .await;
    assert_eq!(imp_file["ok"], true, "import-file poe_api_response.json failed: {:?}", imp_file);
    assert_eq!(imp_file["name"], "JsonHero");
    assert_eq!(imp_file["level"], 55);

    // POST /api/pob-import routes GGG character JSON directly to import_character_json!
    let imp_direct = call_json(
        &router,
        Method::POST,
        "/api/pob-import",
        Some(json!({ "code": sample_char_json.to_string() })),
    )
    .await;
    assert_eq!(imp_direct["ok"], true);
    assert_eq!(imp_direct["engine"], "pob2-character-json");
    assert_eq!(imp_direct["name"], "JsonHero");

    // 15i. Pass 2 Remediation Regression Checks (CORS allowlist, Charm1/Jewel2-4 aliases, popup dynamic league fallback)
    assert!(is_allowed_local_cors_origin("tauri://localhost"));
    assert!(is_allowed_local_cors_origin("https://tauri.localhost"));
    assert!(is_allowed_local_cors_origin("http://tauri.localhost"));
    assert!(is_allowed_local_cors_origin("http://127.0.0.1"));
    assert!(is_allowed_local_cors_origin("http://localhost"));
    assert!(is_allowed_local_cors_origin("http://127.0.0.1:8765"));
    assert!(is_allowed_local_cors_origin("http://localhost:1420"));
    assert!(!is_allowed_local_cors_origin("https://evil.example.com"));
    assert!(!is_allowed_local_cors_origin("http://localhost.evil.com"));
    assert!(!is_allowed_local_cors_origin("http://127.0.0.1:8765@evil.com"));
    assert!(!is_allowed_local_cors_origin("http://localhost:0"));

    // P1-2: Legacy "Charms" key purged when writing "Charm1"; Jewel2-4 aliases purge stale spaced keys!
    {
        let mut lv = rt.live.write().unwrap();
        lv.equipped_gear.insert(
            "Charms".into(),
            json!({ "raw": "Item Class: Charms\nRarity: Magic\nOld Thawing Charm\n" }),
        );
        lv.equipped_gear.insert(
            "Jewel 2".into(),
            json!({ "raw": "Item Class: Jewels\nRarity: Rare\nOld Ruby\nRuby\n" }),
        );
    }
    let charm_out = equip_gear_sync(
        &rt,
        Some("Item Class: Charms\nRarity: Magic\nNew Thawing Charm\n"),
        Some("Charm1"),
        false,
        false,
    )
    .expect("Charm1 equip must succeed");
    assert_eq!(charm_out.slot, "Charm1");
    assert!(charm_out.prev_raw.contains("Old Thawing Charm"));
    {
        let lv = rt.live.read().unwrap();
        assert!(!lv.equipped_gear.contains_key("Charms"), "P1-2: stale Charms key must be purged on Charm1 equip");
        assert!(lv.equipped_gear.contains_key("Charm1"));
    }
    let j2_out = equip_gear_sync(
        &rt,
        Some("Item Class: Jewels\nRarity: Rare\nNew Emerald\nEmerald\n"),
        Some("Jewel 2"),
        false,
        false,
    )
    .expect("Jewel2 equip must succeed");
    assert_eq!(j2_out.slot, "Jewel2");
    assert!(j2_out.prev_raw.contains("Old Ruby"));
    {
        let lv = rt.live.read().unwrap();
        assert!(!lv.equipped_gear.contains_key("Jewel 2"), "P1-2: stale 'Jewel 2' key must be purged");
        assert!(lv.equipped_gear.contains_key("Jewel2"));
    }

    // P2: api_popup_item falls back to rt.active_league() when price_cache.league is empty!
    {
        if let Ok(mut pc) = rt.price_cache.write() {
            pc.league.clear();
            pc.loaded = false;
        }
        if let Ok(mut lg) = rt.active_league_cache.write() {
            *lg = Some("Dynamic Test League".to_string());
        }
    }
    let pop_res = call_json(&router, Method::GET, "/api/popup-item", None).await;
    assert_eq!(pop_res["league"], "Dynamic Test League");

    // =====================================================================
    // 16. Omen v7.0 Wave 2B End-to-End Integration Suite (All 6 Deliverables!)
    // =====================================================================

    // Warm price_cache deterministically so all pricing/craft/ROI tests run 100% offline!
    {
        let mut pc = rt.price_cache.write().unwrap();
        pc.loaded = true;
        pc.loaded_at = Some(Utc::now());
        pc.league = "Conquerors of Wraeclast".to_string();
        pc.divine_price = 300.0;
        pc.chaos_divine_price = 20.0;
        let entries = [
            ("Exalted Orb", "currency", 1.0),
            ("Greater Exalted Orb", "currency", 2.0),
            ("Perfect Exalted Orb", "currency", 6.0),
            ("Chaos Orb", "currency", 15.0),
            ("Divine Orb", "currency", 300.0),
            ("Omen of Homogenising Exaltation", "omen", 10.5),
            ("Omen of Sinistral Exaltation", "omen", 8.0),
            ("Omen of Dextral Exaltation", "omen", 8.0),
            ("Omen of Greater Exaltation", "omen", 5.0),
            ("Omen of Whittling", "omen", 25.0),
            ("Preserved Jawbone", "currency", 12.0),
            ("Waystone (Tier 15)", "waystone", 3.5),
        ];
        for (nm, cat, px) in entries {
            let rec = crate::state::PriceItemRecord {
                name: nm.to_string(),
                text: nm.to_string(),
                current_price: px,
                category_api_id: cat.to_string(),
                icon_url: String::new(),
                item_id: None,
                chaos_price: (px / 15.0 * 100.0).round() / 100.0,
                divine_price: (px / 300.0 * 1000.0).round() / 1000.0,
                sparkline_7d: vec![px * 0.95, px * 0.98, px],
                change_7d_pct: Some(5.3),
                volume: Some(1200),
                source: "poe2scout".to_string(),
            };
            pc.by_name.insert(nm.to_ascii_lowercase(), rec.clone());
            pc.by_text.insert(nm.to_ascii_lowercase(), rec);
        }
        pc.item_count = entries.len();
    }

    // 16a. Feature #1: POST /api/calc/craft-analysis (live currency pricing enrichment!) + /api/calc/craft-preview
    let craft_xbow = "Item Class: Crossbows\nRarity: Rare\nStorm Bolt\nIntricate Crossbow\n--------\nPhysical Damage: 85-160\nAttacks per Second: 1.65\n--------\nItem Level: 82\n--------\n{ Prefix Modifier \"Cruel\" (Tier: 2) — Damage, Physical }\n135(135-154)% increased Physical Damage\n{ Suffix Modifier \"of Celebration\" (Tier: 2) — Attack, Speed }\n22(20-22)% increased Attack Speed\n{ Suffix Modifier \"of the Fox\" (Tier: 3) — Attribute }\n+22(21-25) to Dexterity\n";
    let craft_res = call_json(
        &router,
        Method::POST,
        "/api/calc/craft-analysis",
        Some(json!({ "rawText": craft_xbow, "mode": "quick" })),
    )
    .await;
    assert_eq!(craft_res["ok"], true, "craft-analysis failed: {:?}", craft_res);
    assert_eq!(craft_res["craftable"], true);
    let actions = craft_res["actions"].as_array().expect("actions array");
    assert!(!actions.is_empty(), "craft-analysis must return craft actions");
    let exalt_act = actions
        .iter()
        .find(|a| {
            a["currencyItems"]
                .as_array()
                .map(|arr| arr.iter().any(|c| c == "Exalted Orb"))
                .unwrap_or(false)
        })
        .expect("Exalted Orb craft action must exist");
    assert!(exalt_act["costEx"].as_f64().unwrap_or(0.0) >= 1.0, "costEx must be enriched: {:?}", exalt_act);
    assert!(exalt_act["costDiv"].as_f64().unwrap_or(0.0) > 0.0);
    assert!(exalt_act["priceBreakdown"].as_array().map(|a| !a.is_empty()).unwrap_or(false));

    let groups = craft_res["groups"].as_array().expect("groups array");
    assert!(!groups.is_empty());
    let first_mod_id = groups[0]["topModId"].as_str().unwrap_or("").to_string();
    let first_mod_text = groups[0]["topText"].as_str().unwrap_or("").to_string();
    let prev_res = call_json(
        &router,
        Method::POST,
        "/api/calc/craft-preview",
        Some(json!({
            "rawText": craft_xbow,
            "modId": first_mod_id,
            "modText": first_mod_text
        })),
    )
    .await;
    assert_eq!(prev_res["ok"], true, "craft-preview failed: {:?}", prev_res);

    // 16b. Feature #2: Waystone Profile, Interactive Regex, Evaluate + 90s ROI correlation
    let ws_prof = call_json(&router, Method::GET, "/api/waystone/profile", None).await;
    assert_eq!(ws_prof["ok"], true);
    assert_eq!(ws_prof["profile"]["mods"].as_array().map(|a| a.len()), Some(17));
    assert!(ws_prof["profile"]["waystoneRegex"]["charCount"].as_u64().unwrap_or(99) <= 50);
    assert_eq!(ws_prof["profile"]["waystoneRegex"]["valid"], true);

    let ws_upd = call_json(
        &router,
        Method::POST,
        "/api/waystone/profile",
        Some(json!({
            "preset": "strict_hc",
            "overrides": { "temp_chains": "brick" },
            "wantMods": ["pack_size"],
            "regexBudget": 50,
            "f10RegexSlots": [{ "name": "Boss Rush", "mode": "waystones", "text": "\"pack si\"" }]
        })),
    )
    .await;
    assert_eq!(ws_upd["ok"], true);
    assert_eq!(ws_upd["profile"]["preset"], "strict_hc");
    assert_eq!(ws_upd["f10RegexSlots"].as_array().map(|a| a.len()), Some(1));

    let ws_rx = call_json(
        &router,
        Method::POST,
        "/api/waystone/regex",
        Some(json!({ "mode": "waystones", "budget": 250 })),
    )
    .await;
    assert_eq!(ws_rx["ok"], true);
    assert_eq!(ws_rx["budget"], 250);
    assert_eq!(ws_rx["valid"], true);
    // Must NOT overwrite saved 50-char budget
    assert_eq!(rt.config.read().unwrap().waystone_profile.regex_budget, 50);

    let brick_ws = "Item Class: Waystones\nRarity: Rare\nDoom Spire\nWaystone (Tier 15)\n--------\nWaystone Tier: 15\nWaystone Drop Chance: +180%\nMonster Pack Size: +24%\n--------\nPlayers are Cursed with Temporal Chains\n";
    let ws_eval = call_json(
        &router,
        Method::POST,
        "/api/waystone/evaluate",
        Some(json!({ "rawText": brick_ws })),
    )
    .await;
    assert_eq!(ws_eval["ok"], true);
    assert_eq!(ws_eval["itemKind"], "waystone");
    assert_eq!(ws_eval["verdict"], "BRICK");
    assert_eq!(ws_eval["tier"], 15);
    assert!(
        rt.session_ledger.read().unwrap().pending_waystone.is_none(),
        "BRICK Waystones must NOT pollute pending_waystone ROI correlation!"
    );

    let safe_ws = "Item Class: Waystones\nRarity: Rare\nCalm Spire\nWaystone (Tier 15)\n--------\nWaystone Tier: 15\nWaystone Drop Chance: +180%\nMonster Pack Size: +24%\n--------\n24% increased Monster Pack Size\n";
    let safe_eval = call_json(
        &router,
        Method::POST,
        "/api/waystone/evaluate",
        Some(json!({ "rawText": safe_ws })),
    )
    .await;
    assert_eq!(safe_eval["ok"], true);
    assert_eq!(safe_eval["itemKind"], "waystone");
    assert_eq!(safe_eval["verdict"], "SAFE");
    assert_eq!(safe_eval["tier"], 15);
    assert!(
        rt.session_ledger.read().unwrap().pending_waystone.as_ref().map(|p| p.tier) == Some(15),
        "Inspecting a SAFE T15 Waystone must record pending_waystone for 90s ROI auto-correlation!"
    );

    let tablet_raw = "Item Class: Tablet\nRarity: Magic\nBreach Precursor Tablet\n--------\nUses Remaining: 10\n--------\n10% increased Quantity of Items found in your Maps\n";
    let tab_eval = call_json(
        &router,
        Method::POST,
        "/api/waystone/evaluate",
        Some(json!({ "rawText": tablet_raw })),
    )
    .await;
    assert_eq!(tab_eval["ok"], true);
    assert_eq!(tab_eval["itemKind"], "tablet");
    assert_eq!(tab_eval["isTablet"], true);

    // 16c. Phase 0 Context-Smart F10 (cycle_regex)
    {
        let mut lv = rt.live.write().unwrap();
        lv.character.level = 22;
        lv.character.vendor_check_pending = false;
        lv.location.zone = "Clearfell Encampment".to_string();
        lv.location.area_code = "G1_town".to_string();
    }
    rt.last_f10_press_ms.store(0, Ordering::SeqCst);
    let f10_1 = call_json(&router, Method::POST, "/api/action", Some(json!({ "action": "cycle_regex" }))).await;
    assert_eq!(f10_1["ok"], true);
    assert_eq!(f10_1["index"], 0, "Town < Lv65 first F10 must select Slot 0 (Vendor Regex)");
    assert!(f10_1["text"].as_str().unwrap().chars().count() <= 50);

    // Double-tap within 4s advances to Slot 1 (Safe Waystones), triple-tap to Slot 2 (Salvage)
    let f10_2 = call_json(&router, Method::POST, "/api/action", Some(json!({ "action": "cycle_regex" }))).await;
    assert_eq!(f10_2["index"], 1);
    let f10_3 = call_json(&router, Method::POST, "/api/action", Some(json!({ "action": "cycle_regex" }))).await;
    assert_eq!(f10_3["index"], 2);
    assert_eq!(f10_3["text"], "\"lity:|kets:\"");

    // Idle > 4s in Endgame Hideout (Lv 82, !vendor_pending) -> Slot 1 (Safe Waystones)
    {
        let mut lv = rt.live.write().unwrap();
        lv.character.level = 82;
        lv.character.vendor_check_pending = false;
        lv.location.zone = "Shoreline Hideout".to_string();
        lv.location.area_code = "HideoutShoreline".to_string();
    }
    rt.last_f10_press_ms.store(AppRuntime::now_ms() - 10_000, Ordering::SeqCst);
    let f10_end = call_json(&router, Method::POST, "/api/action", Some(json!({ "action": "cycle_regex" }))).await;
    assert_eq!(f10_end["index"], 1, "Hideout >= Lv65 idle F10 must select Slot 1 (Waystone Regex)");

    // With vendor_check_pending = true and idle > 4s -> resets to Slot 0 and clears flag!
    rt.live.write().unwrap().character.vendor_check_pending = true;
    rt.last_f10_press_ms.store(AppRuntime::now_ms() - 10_000, Ordering::SeqCst);
    let f10_vp = call_json(&router, Method::POST, "/api/action", Some(json!({ "action": "cycle_regex" }))).await;
    assert_eq!(f10_vp["index"], 0);
    assert!(!rt.live.read().unwrap().character.vendor_check_pending);

    // 16d. Feature #3: Economy Stack Pricing & Map ROI Ledger
    let px_stack = call_json(
        &router,
        Method::GET,
        "/api/price?name=Exalted%20Orb&rarity=Currency&itemClass=Stackable%20Currency&stack=14",
        None,
    )
    .await;
    assert_eq!(px_stack["found"], true);
    assert_eq!(px_stack["stackQty"], 14);
    assert_eq!(px_stack["stackEx"], 14.0);

    let econ_rates = call_json(&router, Method::GET, "/api/economy/rates?category=currency", None).await;
    assert_eq!(econ_rates["ok"], true);

    let drop_res = call_json(
        &router,
        Method::POST,
        "/api/roi/log-drop",
        Some(json!({ "itemName": "Divine Orb", "qty": 1, "source": "ctrl_d" })),
    )
    .await;
    assert_eq!(drop_res["ok"], true);
    assert_eq!(drop_res["drop"]["totalEx"], 300.0);
    let drop_id = drop_res["drop"]["id"].as_u64().unwrap();

    let stage_add = call_json(
        &router,
        Method::POST,
        "/api/roi/dump-stage",
        Some(json!({ "action": "add", "key": "chaos_10", "itemName": "Chaos Orb", "qty": 10 })),
    )
    .await;
    assert_eq!(stage_add["ok"], true);
    assert_eq!(stage_add["added"], true);

    let stage_commit = call_json(
        &router,
        Method::POST,
        "/api/roi/dump-stage",
        Some(json!({ "action": "commit" })),
    )
    .await;
    assert_eq!(stage_commit["ok"], true);
    assert_eq!(stage_commit["committedCount"], 1);
    assert_eq!(stage_commit["summary"]["totalLootEx"], 450.0);

    let cost_res = call_json(
        &router,
        Method::POST,
        "/api/roi/map-cost",
        Some(json!({ "costEx": 4.5, "setDefault": true })),
    )
    .await;
    assert_eq!(cost_res["ok"], true);
    assert_eq!(cost_res["defaultMapCostEx"], 4.5);

    let del_drop = call_json(&router, Method::DELETE, &format!("/api/roi/drop/{}", drop_id), None).await;
    assert_eq!(del_drop["ok"], true);
    assert_eq!(del_drop["removed"], true);
    assert_eq!(del_drop["summary"]["totalLootEx"], 150.0);

    let roi_sess = call_json(&router, Method::GET, "/api/roi/session", None).await;
    assert_eq!(roi_sess["ok"], true);
    assert_eq!(roi_sess["defaultMapCostEx"], 4.5);

    let roi_rst = call_json(&router, Method::POST, "/api/roi/reset-session", None).await;
    assert_eq!(roi_rst["ok"], true);
    assert_eq!(roi_rst["summary"]["totalLootEx"], 0.0);

    // 16e. Feature #4: Portable Community Guide Packs & Safe Chat Macros
    let g_list = call_json(&router, Method::GET, "/api/guides", None).await;
    assert_eq!(g_list["ok"], true);
    assert!(g_list["guides"].as_array().unwrap().iter().any(|g| g["id"] == BUNDLED_ARC_GUIDE_ID));

    let g_exp = call_json(
        &router,
        Method::POST,
        "/api/guides/export",
        Some(json!({ "name": "Exported Test Build", "author": "QA" })),
    )
    .await;
    assert_eq!(g_exp["ok"], true);
    assert_eq!(g_exp["guide"]["schemaVersion"], 1);
    assert!(g_exp["filename"].as_str().unwrap_or("").ends_with(".guide.json"));

    let custom_guide_json = json!({
        "schemaVersion": 1,
        "id": "ice_monk_test_pack",
        "name": "Ice Strike Monk Test",
        "author": "CommunityQA",
        "class": { "baseClass": "Monk", "ascendancy": "Invoker", "tags": ["Cold", "Quarterstaff"] },
        "tree": {
            "passives": [
                { "id": "node_50986", "nodeId": 50986, "weaponSet": 0, "minLevel": 1, "maxLevel": 100, "note": "Monk Start Node" }
            ]
        },
        "gemAdvice": {
            "skill": [{ "maxLevel": 100, "text": "Cut Ice Strike + Tempest Bell first!" }]
        }
    });
    let g_imp = call_json(
        &router,
        Method::POST,
        "/api/guides/import",
        Some(json!({ "json": custom_guide_json.to_string(), "select": true })),
    )
    .await;
    assert_eq!(g_imp["ok"], true, "guide import failed: {:?}", g_imp);
    assert_eq!(g_imp["activeGuideId"], "ice_monk_test_pack");

    let g_act = call_json(&router, Method::GET, "/api/guides/active", None).await;
    assert_eq!(g_act["ok"], true);
    assert_eq!(g_act["guide"]["id"], "ice_monk_test_pack");

    // Active community guide powers Uncut Gem advice AND tree overlay!
    let g_gem = call_json(&router, Method::GET, "/api/gem-advice?kind=skill&level=50", None).await;
    assert_eq!(g_gem["ok"], true);
    assert_eq!(g_gem["guideId"], "ice_monk_test_pack");
    assert!(g_gem["advice"].as_str().unwrap_or("").contains("Ice Strike"));

    let g_tree = call_json(&router, Method::GET, "/api/tree", None).await;
    assert_eq!(g_tree["activeGuideId"], "ice_monk_test_pack");
    assert_eq!(g_tree["guidePassives"].as_array().map(|a| a.len()), Some(1));

    // Selecting null switches cleanly to freeform
    let g_sel_none = call_json(&router, Method::POST, "/api/guides/select", Some(json!({ "id": null }))).await;
    assert_eq!(g_sel_none["ok"], true);
    assert_eq!(g_sel_none["activeProfile"], "freeform");
    assert!(g_sel_none["activeGuideId"].is_null());

    // Deleting bundled guide fails; deleting custom guide succeeds!
    let g_del_bundled = call_json(&router, Method::DELETE, &format!("/api/guides/{}", BUNDLED_ARC_GUIDE_ID), None).await;
    assert_eq!(g_del_bundled["ok"], false);
    let g_del_user = call_json(&router, Method::DELETE, "/api/guides/ice_monk_test_pack", None).await;
    assert_eq!(g_del_user["ok"], true);

    // Chat Macros GET + POST validation guardrails
    let m_get = call_json(&router, Method::GET, "/api/macros", None).await;
    assert_eq!(m_get["ok"], true);
    assert_eq!(m_get["macros"].as_array().map(|a| a.len()), Some(8));

    let m_bad = call_json(
        &router,
        Method::POST,
        "/api/macros",
        Some(json!({
            "macros": [{
                "id": "bad",
                "label": "Bad",
                "hotkey": "F1",
                "template": "/remaining",
                "enabled": true,
                "builtin": false
            }]
        })),
    )
    .await;
    assert_eq!(m_bad["ok"], false, "Reserved F1 hotkey MUST be rejected");

    let m_bad_cmd = call_json(
        &router,
        Method::POST,
        "/api/macros",
        Some(json!({
            "macros": [{
                "id": "bad_cmd",
                "label": "Chain",
                "hotkey": "F2",
                "template": "/remaining; /deaths",
                "enabled": true,
                "builtin": false
            }]
        })),
    )
    .await;
    assert_eq!(m_bad_cmd["ok"], false, "Chained ';' command MUST be rejected");

    let mut valid_macros = chat_macros::default_chat_macros();
    valid_macros[1].enabled = true; // Enable F2 /remaining
    let m_ok = call_json(
        &router,
        Method::POST,
        "/api/macros",
        Some(json!({ "macros": valid_macros })),
    )
    .await;
    assert_eq!(m_ok["ok"], true);
    assert_eq!(m_ok["activeBindings"], 2);

    // 16f. Phase 0: mirrorToInspector, Charm/Jewel LRU rotation, pob_auto_watch_explicit, /api/config & /api/state
    let gear_len_before = rt.live.read().unwrap().equipped_gear.len();
    let cmp_mirror = call_json(
        &router,
        Method::POST,
        "/api/calc/compare",
        Some(json!({ "rawText": sample_gloves, "mirrorToInspector": true })),
    )
    .await;
    assert_eq!(cmp_mirror["ok"], true);
    {
        let lv = rt.live.read().unwrap();
        assert_eq!(lv.equipped_gear.len(), gear_len_before, "mirrorToInspector must NOT mutate equipped_gear");
        let eval_item = lv.last_evaluated_item.as_ref().expect("last_evaluated_item populated");
        assert_eq!(eval_item["mirroredFromCtrlD"], true);
        assert!(eval_item["raw"].as_str().unwrap_or("").contains("Idle Hands"));
    }

    // Charm & Jewel F6 sweep LRU rotation when all slots are occupied!
    for n in 1..=3 {
        let _ = equip_gear_sync(
            &rt,
            Some(&format!("Item Class: Charms\nRarity: Magic\nSeed Charm {}\n", n)),
            Some(&format!("Charm{}", n)),
            false,
            true,
        )
        .unwrap();
    }
    rt.sweep_charm_cursor.store(0, Ordering::SeqCst);
    let c_rot1 = equip_gear_sync(&rt, Some("Item Class: Charms\nRarity: Magic\nRot Charm A\n"), None, false, true).unwrap();
    let c_rot2 = equip_gear_sync(&rt, Some("Item Class: Charms\nRarity: Magic\nRot Charm B\n"), None, false, true).unwrap();
    let c_rot3 = equip_gear_sync(&rt, Some("Item Class: Charms\nRarity: Magic\nRot Charm C\n"), None, false, true).unwrap();
    let c_rot4 = equip_gear_sync(&rt, Some("Item Class: Charms\nRarity: Magic\nRot Charm D\n"), None, false, true).unwrap();
    assert_eq!((c_rot1.slot.as_str(), c_rot2.slot.as_str(), c_rot3.slot.as_str(), c_rot4.slot.as_str()), ("Charm1", "Charm2", "Charm3", "Charm1"));

    for n in 1..=4 {
        let _ = equip_gear_sync(
            &rt,
            Some(&format!("Item Class: Jewels\nRarity: Rare\nSeed Jewel {}\nRuby\n", n)),
            Some(&format!("Jewel{}", n)),
            false,
            true,
        )
        .unwrap();
    }
    rt.sweep_jewel_cursor.store(0, Ordering::SeqCst);
    let j_rot1 = equip_gear_sync(&rt, Some("Item Class: Jewels\nRarity: Rare\nRot J1\nRuby\n"), None, false, true).unwrap();
    let j_rot2 = equip_gear_sync(&rt, Some("Item Class: Jewels\nRarity: Rare\nRot J2\nRuby\n"), None, false, true).unwrap();
    let j_rot3 = equip_gear_sync(&rt, Some("Item Class: Jewels\nRarity: Rare\nRot J3\nRuby\n"), None, false, true).unwrap();
    let j_rot4 = equip_gear_sync(&rt, Some("Item Class: Jewels\nRarity: Rare\nRot J4\nRuby\n"), None, false, true).unwrap();
    let j_rot5 = equip_gear_sync(&rt, Some("Item Class: Jewels\nRarity: Rare\nRot J5\nRuby\n"), None, false, true).unwrap();
    assert_eq!(
        (j_rot1.slot.as_str(), j_rot2.slot.as_str(), j_rot3.slot.as_str(), j_rot4.slot.as_str(), j_rot5.slot.as_str()),
        ("Jewel1", "Jewel2", "Jewel3", "Jewel4", "Jewel1")
    );

    // pob_auto_watch_explicit flag persisted when user toggles watcher
    let w_off = call_json(&router, Method::POST, "/api/pob/watcher", Some(json!({ "enabled": false }))).await;
    assert_eq!(w_off["ok"], true);
    assert_eq!(w_off["enabled"], false);
    assert_eq!(w_off["explicit"], true);
    assert!(rt.config.read().unwrap().pob_auto_watch_explicit);

    // /api/config & /api/state include activeGuideId, waystoneProfile, defaultMapCostEx
    let cfg_get = call_json(&router, Method::GET, "/api/config", None).await;
    assert_eq!(cfg_get["ok"], true);
    assert!(cfg_get.get("activeGuideId").is_some());
    assert!(cfg_get["waystoneProfile"].is_object());
    assert_eq!(cfg_get["defaultMapCostEx"], 4.5);

    let st_v7 = call_json(&router, Method::GET, "/api/state", None).await;
    assert_eq!(st_v7["activeProfile"], "freeform");
    assert!(st_v7.get("activeGuideId").is_some());
    assert!(st_v7["waystoneProfile"].is_object());
    assert_eq!(st_v7["defaultMapCostEx"], 4.5);

    engine.shutdown();
    let _ = std::fs::remove_dir_all(&tmp);
}


#[tokio::test]
async fn v720_multiclass_dehardcoding_and_1_0_api_regressions() {
    let tmp = std::env::temp_dir().join(format!(
        "omen-v720-api-test-{}",
        Utc::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    let _ = std::fs::create_dir_all(&tmp);
    let engine = crate::pob_engine::PoBEngineHandle::spawn(Some(tmp.join("no-bundle")));
    let rt: SharedRuntime = std::sync::Arc::new(AppRuntime {
        paths: crate::state::AppPaths {
            app_data_dir: tmp.clone(),
            resource_dir: tmp.clone(),
            poe2_docs_dir: tmp.clone(),
            build_planner_dir: tmp.clone(),
            ini_path: tmp.join("ini"),
            overrides_path: tmp.join("overrides.filter"),
            config_path: tmp.join("config.json"),
            state_path: tmp.join("state.json"),
        },
        client_log: std::sync::RwLock::new(None),
        config: std::sync::RwLock::new(crate::state::AppConfig::default()),
        live: std::sync::RwLock::new(crate::state::LiveState::default()),
        hud: std::sync::RwLock::new(crate::state::HudState::default()),
        price_cache: std::sync::RwLock::new(crate::state::PriceCache::default()),
        pending_actions: std::sync::Mutex::new(Vec::new()),
        browser_clip_queue: std::sync::Mutex::new(Vec::new()),
        parser_ctx: std::sync::Mutex::new(crate::state::LogParserContext::default()),
        last_written_sig: std::sync::Mutex::new(String::new()),
        regex_index: std::sync::atomic::AtomicUsize::new(0),
        api_port: std::sync::atomic::AtomicU16::new(8765),
        last_browser_hud_ms: std::sync::atomic::AtomicI64::new(0),
        popup_item_raw: std::sync::RwLock::new(None),
        active_whisper: std::sync::RwLock::new(None),
        whisper_seq: std::sync::atomic::AtomicU64::new(0),
        ctrl_d_in_flight: std::sync::atomic::AtomicBool::new(false),
        last_ctrl_d_clip_seq: std::sync::atomic::AtomicU32::new(0),
        node_names: once_cell::sync::OnceCell::new(),
        http_client: reqwest::Client::new(),
        pob_engine: engine.clone(),
        pob_config: std::sync::RwLock::new(None),
        tree_atlas_cache: std::sync::RwLock::new(None),
        last_scanned_skill_group: std::sync::RwLock::new(None),
        fresh_skill_scan: std::sync::atomic::AtomicBool::new(false),
        state_rev: std::sync::atomic::AtomicU64::new(0),
        sweep_seq: std::sync::atomic::AtomicU64::new(0),
        sweep_last_event: std::sync::Mutex::new(None),
        sweep_recalc_pending: std::sync::atomic::AtomicBool::new(false),
        sweep_last_capture_ms: std::sync::atomic::AtomicU64::new(0),
        clipboard_pob_candidate: std::sync::Mutex::new(None),
        whisper_queue: std::sync::Mutex::new(Vec::new()),
        active_league_cache: std::sync::RwLock::new(None),
        oauth_pending_login: std::sync::Mutex::new(None),
        pob_watcher: std::sync::Mutex::new(
            crate::pob_watcher::PobWatcherState::new_custom_only(),
        ),
        clip_hash_reset_pending: std::sync::atomic::AtomicBool::new(false),
        sweep_ring_toggle: std::sync::atomic::AtomicBool::new(false),
        last_scanned_skill_sockets: std::sync::atomic::AtomicU32::new(0),
        session_ledger: std::sync::RwLock::new(crate::roi_tracker::SessionLedger::default()),
        active_guide: std::sync::RwLock::new(None),
        macro_registry: crate::win32_bridge::new_dynamic_macro_registry(),
        macro_cooldowns: std::sync::Mutex::new(chat_macros::MacroCooldownTracker::new()),
        last_f10_press_ms: std::sync::atomic::AtomicI64::new(0),
        sweep_charm_cursor: std::sync::atomic::AtomicUsize::new(0),
        sweep_jewel_cursor: std::sync::atomic::AtomicUsize::new(0),
        lens_state: std::sync::Arc::new(crate::stash_lens::LensRuntimeState::new()),
    });
    let router = build_router(rt.clone());

    // 1. Fresh freeform install: load_active_build returns ok:false and /api/tree strips ARC overlay!
    let bld = call_json(&router, Method::GET, "/api/build", None).await;
    assert_eq!(bld["ok"], false);
    let tree_free = call_json(&router, Method::GET, "/api/tree", None).await;
    assert_eq!(tree_free["buildName"], "");
    assert_eq!(tree_free["mainCount"], 0);
    assert!(tree_free.get("bisAnoint").is_none() || tree_free["bisAnoint"].is_null());
    if let Some(nodes) = tree_free["nodes"].as_array() {
        assert!(
            nodes.iter().all(|n| n.get("build").is_none()),
            "Freeform /api/tree must NEVER stamp ARC build nodes!"
        );
    }

    // 2. merge_guide_overlay_into_atlas with active_guide=None & active_build=None clears all ARC metadata
    let synth_atlas = crate::pob_engine::PobTreeAtlas {
        ok: true,
        full_atlas: true,
        tree_version: "1_0".into(),
        min_x: 0.0,
        max_x: 100.0,
        min_y: 0.0,
        max_y: 100.0,
        build_name: "Stale".into(),
        main_count: 101,
        ws1_count: 19,
        ws2_count: 20,
        asc_count: 8,
        bis_anoint: Some(json!({ "name": "Crushing Verdict" })),
        merc_start_key: String::new(),
        gemling_start_key: String::new(),
        classes: vec![],
        nodes: vec![crate::pob_engine::PobTreeNode {
            key: "50986".into(),
            id: "mercenary_start".into(),
            name: "Mercenary".into(),
            kind: "start".into(),
            asc: String::new(),
            classes_start: vec!["Mercenary".into()],
            x: 0.0,
            y: 0.0,
            stats: vec![],
            recipe: vec![],
            glyph: String::new(),
            group: String::new(),
            switch_options: None,
            build: Some(json!({ "order": 1 })),
            ..Default::default()
        }],
        edges: vec![],
        groups: vec![],
        export_ms: 0,
        error: None,
    };
    let static_arc = include_bytes!("../../resources/poe2_build_tree.json");
    let clean_atlas = merge_guide_overlay_into_atlas(synth_atlas, static_arc, None, None);
    assert!(clean_atlas.build_name.is_empty());
    assert_eq!(clean_atlas.main_count, 0);
    assert_eq!(clean_atlas.ws1_count, 0);
    assert_eq!(clean_atlas.ws2_count, 0);
    assert_eq!(clean_atlas.asc_count, 0);
    assert!(clean_atlas.bis_anoint.is_none());
    assert!(clean_atlas.nodes[0].build.is_none());

    // 3. active_class_and_weapon does NOT treat PoB2's boot placeholder "Mercenary" as user class
    {
        let mut lv = rt.live.write().unwrap();
        lv.character.class.clear();
        lv.pob_import = None;
        lv.pob_calc = Some(crate::pob_engine::PobCharacterSheet {
            class_name: "Mercenary".into(),
            ascendancy_name: String::new(),
            level: 1,
            tree_version: "1_0".into(),
            allocated_passives: 0,
            allocated_ascendancy: 0,
            clear_skill_name: String::new(),
            boss_skill_name: None,
            boss_dps: None,
            boss_dps_single_frag: None,
            boss_pulse_dps: None,
            boss_proj_count: None,
            boss_dps_merged: None,
            metrics: Default::default(),
            equipped_slots: Default::default(),
            active_slots: Vec::new(),
            weapon_2_locked: false,
            skills: Vec::new(),
            config: Default::default(),
            sync_ms: 0,
        });
    }
    let (acls, _) = active_class_and_weapon(&rt);
    assert!(acls.is_empty(), "Must not leak PoB2 boot placeholder Mercenary, got {acls}");

    // 4. api_gem_advice: 0/0 Spirit does NOT fire 0-Headroom warning!
    let gem0 = call_json(&router, Method::GET, "/api/gem-advice?kind=skill&level=5", None).await;
    assert_eq!(gem0["ok"], true);
    assert!(
        !gem0["warning"].as_str().unwrap_or("").contains("0-Headroom"),
        "0/0 Spirit must NOT trigger bogus 0-Headroom warning, got {:?}",
        gem0["warning"]
    );

    // 5. F6 Guided Sweep HUD dynamically includes Weapon 2 when !weapon_2_locked & gates equipped_xbow to Mercenary
    {
        let mut lv = rt.live.write().unwrap();
        lv.character.class = "Witch".into();
        lv.equipped_xbow = Some(json!({ "name": "Stale Xbow", "raw": "Item Class: Crossbows\nRarity: Rare\nStale Xbow\n" }));
    }
    let sheet_unlocked = rt.live.read().unwrap().pob_calc.clone();
    let sweep = build_hud_sweep_payload(&rt, true, sheet_unlocked.as_ref());
    let sweep_slots = sweep["slots"].as_array().unwrap();
    assert!(sweep_slots.iter().any(|s| s["key"] == "Weapon 2"), "Unlocked offhand must show Weapon 2 in F6 Sweep");
    let w1_slot = sweep_slots.iter().find(|s| s["key"] == "Weapon 1").unwrap();
    assert_eq!(w1_slot["filled"], false, "Non-Mercenary must NOT fall back to stale equipped_xbow");

    // 6. equip_gear_sync: 2H weapon clears incompatible Weapon2, Bow keeps Quiver, 1.0 slots work cleanly!
    let focus = "Item Class: Foci\nRarity: Rare\nArcane Orb\nTwig Focus\n--------\nEnergy Shield: 30\n";
    let quiver = "Item Class: Quivers\nRarity: Rare\nKeen Quiver\nBroadhead Quiver\n--------\nAdds 4 to 8 Physical Damage to Attacks\n";
    let bow = "Item Class: Bows\nRarity: Rare\nWind Arc\nDualstring Bow\n--------\nPhysical Damage: 30-60\n";
    let trap = "Item Class: Traps\nRarity: Rare\nIron Snare\nBasket Trap\n--------\nPhysical Damage: 20-40\n";
    let _ = equip_gear_sync(&rt, Some(focus), None, false, false).unwrap();
    assert!(rt.live.read().unwrap().equipped_gear.contains_key("Weapon2"));
    // Equipping 2H Trap clears Focus in Weapon2!
    let trap_out = equip_gear_sync(&rt, Some(trap), None, false, false).unwrap();
    assert_eq!(trap_out.slot, "Weapon");
    assert!(!rt.live.read().unwrap().equipped_gear.contains_key("Weapon2"), "2H Trap must clear incompatible Focus");
    // Equipping Quiver then Bow KEEPS Quiver!
    let _ = equip_gear_sync(&rt, Some(quiver), None, false, false).unwrap();
    let _ = equip_gear_sync(&rt, Some(bow), None, false, false).unwrap();
    assert!(rt.live.read().unwrap().equipped_gear.contains_key("Weapon2"), "Bow must KEEP Quiver in Weapon2");
    // Equipping Focus then Bow CLEARS Focus!
    let _ = equip_gear_sync(&rt, Some(focus), None, false, false).unwrap();
    let _ = equip_gear_sync(&rt, Some(bow), None, false, false).unwrap();
    assert!(!rt.live.read().unwrap().equipped_gear.contains_key("Weapon2"), "Bow must CLEAR Focus in Weapon2");
    // Transcendent Arm, Transcendent Leg, Prospero's Coin, Charm 4..6, Jewel 5!
    let arm_out = equip_gear_sync(&rt, Some("Item Class: Transcendent Limbs\nRarity: Magic\nCombat Arm\n"), None, false, false).unwrap();
    assert_eq!(arm_out.slot, "Arm1");
    let leg_out = equip_gear_sync(&rt, Some("Item Class: Transcendent Limbs\nRarity: Magic\nSprinters Leg\n"), None, false, false).unwrap();
    assert_eq!(leg_out.slot, "Leg1");
    let coin_out = equip_gear_sync(&rt, Some("Item Class: Prospero's Coins\nRarity: Normal\nProspero's Coin\n"), None, false, false).unwrap();
    assert_eq!(coin_out.slot, "Prospero's Coin 1");
    let c6_out = equip_gear_sync(&rt, Some("Item Class: Charms\nRarity: Magic\nThawing Charm\n"), Some("Charm 6"), false, false).unwrap();
    assert_eq!(c6_out.slot, "Charm6");
    let j5_out = equip_gear_sync(&rt, Some("Item Class: Jewels\nRarity: Rare\nRuby\n"), Some("Jewel 5"), false, false).unwrap();
    assert_eq!(j5_out.slot, "Jewel5");

    // 7. is_market_fit_ok enforces structured blocker flags cleanly (while allowing legal 2H swaps whose post-unequip metrics pass)!
    let base_ok = PobSlotDelta { verdict: "UPGRADE".into(), ..Default::default() };
    assert!(is_market_fit_ok(&base_ok, false));
    let mut d = base_ok.clone(); d.has_level_blocker = true;
    assert!(!is_market_fit_ok(&d, false));
    assert!(is_market_fit_ok(&d, true));
    let mut d = base_ok.clone(); d.has_attr_blocker = true;
    assert!(!is_market_fit_ok(&d, true));
    let mut d = base_ok.clone(); d.has_spirit_blocker = true;
    assert!(!is_market_fit_ok(&d, true));
    let mut d = base_ok.clone(); d.has_mana_blocker = true;
    assert!(!is_market_fit_ok(&d, true));
    let mut d = base_ok.clone(); d.breaks_resist_cap = true;
    assert!(!is_market_fit_ok(&d, true));
    let mut d = base_ok.clone(); d.unequips_offhand = true;
    assert!(is_market_fit_ok(&d, true), "Legal 2H upgrade with clean post-unequip metrics must pass");
    d.breaks_resist_cap = true;
    assert!(!is_market_fit_ok(&d, true), "2H swap that breaks resist cap on offhand drop must be rejected");
    let mut d = base_ok.clone(); d.disables_main_skill = true;
    assert!(!is_market_fit_ok(&d, true));
    let mut d = base_ok.clone(); d.verdict = "BLOCKED".into();
    assert!(!is_market_fit_ok(&d, false));

    // 8. extract_raw_item_mod_lines skips 1.0 metadata & match_wanted_mods strips (rune)/(mutated)/(augmented)
    let raw_10 = "Item Class: Shields\nRarity: Rare\nAegis\nTower Shield\n--------\nRunic Ward: 120\nChance to Block: 28%\n--------\nCharm Slots: 2\n--------\nChaos Damage: 10-20\n--------\nTalisman Tier: 3\n--------\n+75 to maximum Life (mutated)\n+30% to Cold Resistance (rune) (augmented)\nDesecrated Prefix\nSanctified\nTwice Corrupted\nBonded: Yes\n";
    let extracted = extract_raw_item_mod_lines(raw_10);
    assert_eq!(extracted.len(), 2, "Expected only the 2 real mod lines, got {:?}", extracted);
    let (cnt, _) = match_wanted_mods_on_lines(
        &extracted,
        &[
            ShopperWantedMod { stat_id: "explicit.stat_3299347043".into(), label: "Life".into(), min: None, max: None, raw_term: "life".into() },
            ShopperWantedMod { stat_id: "explicit.stat_4220027924".into(), label: "Cold Res".into(), min: None, max: None, raw_term: "cold res".into() },
        ],
        "armour.shield",
    );
    assert_eq!(cnt, 2, "Both (mutated) and (rune) (augmented) mod lines must match cleanly");

    // 9. sanitize_skill_groups strips PoE 2 1.0 default attacks
    let sanitized = sanitize_skill_groups(vec![
        PobSkillGroupInput {
            label: String::new(), role: String::new(), enabled: true, include_in_full_dps: false, weapon_set: 0,
            gems: vec![PobGemInput { name: "Sword Slash".into(), ..Default::default() }],
        },
        PobSkillGroupInput {
            label: String::new(), role: String::new(), enabled: true, include_in_full_dps: false, weapon_set: 0,
            gems: vec![PobGemInput { name: "Dagger Stab".into(), ..Default::default() }],
        },
        PobSkillGroupInput {
            label: String::new(), role: String::new(), enabled: true, include_in_full_dps: false, weapon_set: 0,
            gems: vec![PobGemInput { name: "Spear Throw".into(), ..Default::default() }],
        },
        PobSkillGroupInput {
            label: String::new(), role: String::new(), enabled: true, include_in_full_dps: false, weapon_set: 0,
            gems: vec![PobGemInput { name: "Ice Strike".into(), ..Default::default() }],
        },
    ]);
    assert_eq!(sanitized.len(), 1);
    assert_eq!(sanitized[0].gems[0].name, "Ice Strike");

    // 10. Pass-3 regressions: Warstaff->Quarterstaff, keystone-unlocked offhands, is_market_fit_ok fallback blockers, api_gem_advice imported guide!
    {
        let mut lv = rt.live.write().unwrap();
        if let Some(ref mut sh) = lv.pob_calc {
            sh.weapon_2_locked = false;
            sh.equipped_slots.insert(
                "Weapon 1".into(),
                crate::pob_engine::PobEquippedSlotSummary {
                    name: "Storm Pillar".into(),
                    base_name: "Gothic Quarterstaff".into(),
                    rarity: "RARE".into(),
                    item_level: 70,
                    item_type: "Staff".into(),
                    sub_type: "Warstaff".into(),
                    sockets: 0,
                    runes: Vec::new(),
                    ..Default::default()
                },
            );
        }
    }
    let (_, wep_warstaff) = active_class_and_weapon(&rt);
    assert_eq!(wep_warstaff.as_deref(), Some("Quarterstaff"));
    {
        let mut lv = rt.live.write().unwrap();
        if let Some(ref mut sh) = lv.pob_calc {
            if let Some(sl) = sh.equipped_slots.get_mut("Weapon 1") {
                sl.sub_type.clear();
            }
        }
        lv.equipped_gear.insert(
            "Weapon".into(),
            json!({ "itemClass": "Quarterstaves", "name": "Storm Pillar" }),
        );
    }
    let (_, wep_ic_qstaff) = active_class_and_weapon(&rt);
    assert_eq!(wep_ic_qstaff.as_deref(), Some("Quarterstaff"));

    // Keystone-unlocked 2H pairings preserved when !weapon_2_locked
    let staff = "Item Class: Staves\nRarity: Rare\nRunic Rod\nAshen Staff\n--------\n";
    let talisman = "Item Class: Talismans\nRarity: Rare\nPrimal Claw\nBear Talisman\n--------\n";
    let sceptre = "Item Class: Sceptres\nRarity: Rare\nBone Sceptre\nRattling Sceptre\n--------\n";
    let wand = "Item Class: Wands\nRarity: Rare\nSpark Wand\nAttuned Wand\n--------\n";
    let mace2h = "Item Class: Two Hand Maces\nRarity: Rare\nTitan Maul\nFelled Greatclub\n--------\n";
    let shield = "Item Class: Tower Shields\nRarity: Rare\nIron Bulwark\nSplintered Tower Shield\n--------\n";
    let _ = equip_gear_sync(&rt, Some(focus), None, false, false).unwrap();
    let _ = equip_gear_sync(&rt, Some(staff), None, false, false).unwrap();
    assert!(rt.live.read().unwrap().equipped_gear.contains_key("Weapon2"), "Staves + Focus must be preserved when !weapon_2_locked");
    let _ = equip_gear_sync(&rt, Some(sceptre), Some("Weapon2"), false, false).unwrap();
    let _ = equip_gear_sync(&rt, Some(talisman), None, false, false).unwrap();
    assert!(rt.live.read().unwrap().equipped_gear.contains_key("Weapon2"), "Talismans + Sceptre must be preserved when !weapon_2_locked");
    let _ = equip_gear_sync(&rt, Some(wand), Some("Weapon2"), false, false).unwrap();
    let _ = equip_gear_sync(&rt, Some(bow), None, false, false).unwrap();
    assert!(rt.live.read().unwrap().equipped_gear.contains_key("Weapon2"), "Bows + Wand must be preserved when !weapon_2_locked");
    let _ = equip_gear_sync(&rt, Some(shield), Some("Weapon2"), false, false).unwrap();
    let _ = equip_gear_sync(&rt, Some(mace2h), None, false, false).unwrap();
    assert!(rt.live.read().unwrap().equipped_gear.contains_key("Weapon2"), "2H Martial + Shield must be preserved when !weapon_2_locked");

    // is_market_fit_ok blocks Limit-1, Unreserved-Life-0, Cannot equip, and Breaks X Resistance even with allow_upcoming_level=true
    for warn_msg in [
        "Limited to 1 — already equipped in Ring 1",
        "Cannot survive: Unreserved Life drops to 0",
        "Cannot equip: short -15 Int for this item",
        "Breaks Fire Resistance cap (75% -> 45%)",
    ] {
        let mut bad = PobSlotDelta {
            verdict: "BLOCKED".into(),
            has_level_blocker: true,
            warnings: vec![warn_msg.to_string()],
            ..Default::default()
        };
        assert!(
            !is_market_fit_ok(&bad, true),
            "allow_upcoming_level must NEVER pass warning: {warn_msg}"
        );
        bad.verdict = "UPGRADE".into();
        assert!(
            !is_market_fit_ok(&bad, true),
            "warning fallback must block even non-BLOCKED verdict: {warn_msg}"
        );
    }

    // api_gem_advice retains custom non-ARC guide for "imported" but clears for "freeform" (and clears bundled ARC on "imported")
    let custom_guide = json!({
        "schemaVersion": 1,
        "id": "custom_pass3_witch",
        "name": "Custom Witch Guide",
        "author": "QA",
        "class": { "baseClass": "Witch", "ascendancy": "Infernalist", "tags": ["Minions"] },
        "gemAdvice": {
            "skill": [{ "maxLevel": 100, "text": "Custom Witch skill tip" }],
            "spirit": [{ "maxLevel": 100, "text": "Custom Witch spirit tip" }],
            "support": [{ "maxLevel": 100, "text": "Custom Witch support tip" }],
            "bossTip": [{ "maxLevel": 100, "text": "Custom Witch boss tip" }]
        }
    });
    let imp_g = call_json(
        &router,
        Method::POST,
        "/api/guides/import",
        Some(json!({ "json": custom_guide.to_string(), "select": true })),
    )
    .await;
    assert_eq!(imp_g["ok"], true);
    let ga_imp = call_json(&router, Method::GET, "/api/gem-advice?kind=skill&level=25&profile=imported", None).await;
    assert_eq!(ga_imp["guideId"], "custom_pass3_witch");
    assert!(ga_imp["skill"].as_str().unwrap_or("").contains("Custom Witch skill tip"));
    let ga_free = call_json(&router, Method::GET, "/api/gem-advice?kind=skill&level=25&profile=freeform", None).await;
    assert!(ga_free["guideId"].is_null());
    // Bundled ARC guide must NOT leak onto an imported character!
    {
        let gdir = crate::paths::guides_dir(&rt.paths);
        if let Some(arc_pack) = crate::guide_pack::GuideRegistry::load_by_id(BUNDLED_ARC_GUIDE_ID, &gdir) {
            if let Ok(mut ag) = rt.active_guide.write() {
                *ag = Some(arc_pack);
            }
        }
    }
    let ga_imp_arc = call_json(&router, Method::GET, "/api/gem-advice?kind=skill&level=25&profile=imported", None).await;
    assert!(ga_imp_arc["guideId"].is_null(), "Bundled ARC guide must NOT leak onto profile=imported");

    engine.shutdown();
    let _ = std::fs::remove_dir_all(&tmp);
}


#[tokio::test]
async fn remediation_b_send_chat_craft_handoff_roi_fraction_and_guide_export_ascendancy() {
    let tmp = std::env::temp_dir().join(format!(
        "omen-remediation-b-test-{}",
        Utc::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    let _ = std::fs::create_dir_all(&tmp);
    let engine = crate::pob_engine::PoBEngineHandle::spawn(Some(tmp.join("no-bundle")));
    let rt: SharedRuntime = std::sync::Arc::new(AppRuntime {
        paths: crate::state::AppPaths {
            app_data_dir: tmp.clone(),
            resource_dir: tmp.clone(),
            poe2_docs_dir: tmp.clone(),
            build_planner_dir: tmp.clone(),
            ini_path: tmp.join("ini"),
            overrides_path: tmp.join("overrides.filter"),
            config_path: tmp.join("config.json"),
            state_path: tmp.join("state.json"),
        },
        client_log: std::sync::RwLock::new(None),
        config: std::sync::RwLock::new(crate::state::AppConfig::default()),
        live: std::sync::RwLock::new(crate::state::LiveState::default()),
        hud: std::sync::RwLock::new(crate::state::HudState::default()),
        price_cache: std::sync::RwLock::new(crate::state::PriceCache::default()),
        pending_actions: std::sync::Mutex::new(Vec::new()),
        browser_clip_queue: std::sync::Mutex::new(Vec::new()),
        parser_ctx: std::sync::Mutex::new(crate::state::LogParserContext::default()),
        last_written_sig: std::sync::Mutex::new(String::new()),
        regex_index: std::sync::atomic::AtomicUsize::new(0),
        api_port: std::sync::atomic::AtomicU16::new(8765),
        last_browser_hud_ms: std::sync::atomic::AtomicI64::new(0),
        popup_item_raw: std::sync::RwLock::new(None),
        active_whisper: std::sync::RwLock::new(None),
        whisper_seq: std::sync::atomic::AtomicU64::new(0),
        ctrl_d_in_flight: std::sync::atomic::AtomicBool::new(false),
        last_ctrl_d_clip_seq: std::sync::atomic::AtomicU32::new(0),
        node_names: once_cell::sync::OnceCell::new(),
        http_client: reqwest::Client::new(),
        pob_engine: engine.clone(),
        pob_config: std::sync::RwLock::new(None),
        tree_atlas_cache: std::sync::RwLock::new(None),
        last_scanned_skill_group: std::sync::RwLock::new(None),
        fresh_skill_scan: std::sync::atomic::AtomicBool::new(false),
        state_rev: std::sync::atomic::AtomicU64::new(0),
        sweep_seq: std::sync::atomic::AtomicU64::new(0),
        sweep_last_event: std::sync::Mutex::new(None),
        sweep_recalc_pending: std::sync::atomic::AtomicBool::new(false),
        sweep_last_capture_ms: std::sync::atomic::AtomicU64::new(0),
        clipboard_pob_candidate: std::sync::Mutex::new(None),
        whisper_queue: std::sync::Mutex::new(Vec::new()),
        active_league_cache: std::sync::RwLock::new(None),
        oauth_pending_login: std::sync::Mutex::new(None),
        pob_watcher: std::sync::Mutex::new(
            crate::pob_watcher::PobWatcherState::new_custom_only(),
        ),
        clip_hash_reset_pending: std::sync::atomic::AtomicBool::new(false),
        sweep_ring_toggle: std::sync::atomic::AtomicBool::new(false),
        last_scanned_skill_sockets: std::sync::atomic::AtomicU32::new(0),
        session_ledger: std::sync::RwLock::new(crate::roi_tracker::SessionLedger::default()),
        active_guide: std::sync::RwLock::new(None),
        macro_registry: crate::win32_bridge::new_dynamic_macro_registry(),
        macro_cooldowns: std::sync::Mutex::new(chat_macros::MacroCooldownTracker::new()),
        last_f10_press_ms: std::sync::atomic::AtomicI64::new(0),
        sweep_charm_cursor: std::sync::atomic::AtomicUsize::new(0),
        sweep_jewel_cursor: std::sync::atomic::AtomicUsize::new(0),
        lens_state: std::sync::Arc::new(crate::stash_lens::LensRuntimeState::new()),
    });
    let router = build_router(rt.clone());

    // 1. GET /api/state exposes activeProfile (clean universal freeform on fresh install)
    let st = call_json(&router, Method::GET, "/api/state", None).await;
    assert_eq!(st["activeProfile"], "freeform");

    // 2. POST /api/action open_craft_lab queues into GET /api/actions
    let act_res = call_json(
        &router,
        Method::POST,
        "/api/action",
        Some(json!({
            "action": "open_craft_lab",
            "rawText": "Item Class: Crossbows\nRarity: Rare\nTest Bow\n",
            "slotName": "Weapon 1",
            "focus": false
        })),
    )
    .await;
    assert_eq!(act_res["ok"], true);
    let acts = call_json(&router, Method::GET, "/api/actions", None).await;
    let arr = acts["actions"].as_array().expect("actions array");
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["action"], "open_craft_lab");
    assert_eq!(arr[0]["slotName"], "Weapon 1");
    assert!(arr[0]["rawText"].as_str().unwrap_or("").contains("Test Bow"));

    // 3. POST /api/send-chat validates commands and enforces >= 600ms cooldown
    let bad_global = call_json(
        &router,
        Method::POST,
        "/api/send-chat",
        Some(json!({ "command": "/global 1 buy gold" })),
    )
    .await;
    assert_eq!(bad_global["ok"], false);
    assert!(bad_global["error"].as_str().unwrap_or("").contains("allowlist"));

    let bad_chain = call_json(
        &router,
        Method::POST,
        "/api/send-chat",
        Some(json!({ "command": "@Buyer hi; /kick me" })),
    )
    .await;
    assert_eq!(bad_chain["ok"], false);

    // First valid command passes validation and records __send_chat__ cooldown
    let first_ok_cmd = call_json(
        &router,
        Method::POST,
        "/api/send-chat",
        Some(json!({ "command": "/invite BuyerOne" })),
    )
    .await;
    assert!(
        first_ok_cmd.get("cooldownRemainingMs").is_none(),
        "First valid command must not be throttled: {:?}",
        first_ok_cmd
    );

    // Immediate second valid command MUST hit >= 600ms cooldown
    let throttled = call_json(
        &router,
        Method::POST,
        "/api/send-chat",
        Some(json!({ "command": "@BuyerOne Thanks, GL!" })),
    )
    .await;
    assert_eq!(throttled["ok"], false);
    assert!(throttled["cooldownRemainingMs"].as_u64().unwrap_or(0) > 0);

    // 4. resolve_drop_unit_ex derives exact unrounded 1.20 / 300 = 0.004 Ex when qty > 1 & totalEx supplied
    let derived_unit = resolve_drop_unit_ex(&rt, "Breach Splinter", 300, Some(0.01), Some(1.20));
    assert!(
        (derived_unit - 0.004).abs() < 1e-9,
        "Expected exact 0.004 unit_ex for 300x = 1.20 Ex, got {}",
        derived_unit
    );

    // 5. POST /api/guides/export reads ascendClassName from live.pob_import when pob_calc is None
    {
        let mut lv = rt.live.write().unwrap();
        lv.character.class = "Witch".to_string();
        lv.pob_calc = None;
        lv.pob_import = Some(json!({
            "className": "Witch",
            "ascendClassName": "Infernalist"
        }));
    }
    let exp = call_json(
        &router,
        Method::POST,
        "/api/guides/export",
        Some(json!({ "name": "Demon Form Starter", "author": "QA" })),
    )
    .await;
    assert_eq!(exp["ok"], true);
    assert_eq!(exp["guide"]["class"]["ascendancy"], "Infernalist");

    // 6. POST /api/roi/map-cost skips saving ledger when updated == false (no active/matching run)
    let ledger_file = crate::paths::ledger_path(&rt.paths);
    assert!(!ledger_file.exists());
    let no_upd = call_json(
        &router,
        Method::POST,
        "/api/roi/map-cost",
        Some(json!({ "runId": 99999, "costEx": 3.0, "setDefault": false })),
    )
    .await;
    assert_eq!(no_upd["ok"], true);
    assert_eq!(no_upd["updated"], false);
    assert!(!ledger_file.exists(), "Unchanged map-cost must NOT write session ledger to disk");

    // 7. POST /api/pob-target decodes target PoB2 XML read-only WITHOUT touching live.pob_import!
    let target_xml = r#"<PathOfBuilding2><Build level="72" className="Witch" ascendClassName="Infernalist"/><Tree activeSpec="1"><Spec title="Minion Endgame" nodes="101,102,103,104"/></Tree></PathOfBuilding2>"#;
    let t_res = call_json(
        &router,
        Method::POST,
        "/api/pob-target",
        Some(json!({ "code": target_xml })),
    )
    .await;
    assert_eq!(t_res["ok"], true, "POST /api/pob-target failed: {t_res}");
    assert_eq!(t_res["className"], "Witch");
    assert_eq!(t_res["nodeCount"], 4);
    {
        let lv = rt.live.read().unwrap();
        assert!(lv.target_pob_import.is_some());
        assert_eq!(
            lv.pob_import.as_ref().and_then(|v| v["className"].as_str()),
            Some("Witch"),
            "Existing live.pob_import must stay intact"
        );
    }
    let t_clr = call_json(
        &router,
        Method::POST,
        "/api/pob-target",
        Some(json!({ "clear": true })),
    )
    .await;
    assert_eq!(t_clr["ok"], true);
    assert_eq!(t_clr["cleared"], true);
    assert!(rt.live.read().unwrap().target_pob_import.is_none());

    // 8. v7.0.4: Custom community guide pack (Witch/Infernalist with "asc_*" node IDs) accurately separates
    // main vs ascendancy passives in merge_guide_overlay_into_atlas AND survives POST /api/profile("imported")!
    let inf_guide_json = json!({
        "schemaVersion": 1,
        "id": "infernalist_v704_test",
        "name": "Infernalist Spectre Test",
        "author": "QA",
        "class": { "baseClass": "Witch", "ascendancy": "Infernalist", "tags": ["Minions"] },
        "tree": {
            "bisAnoint": { "name": "Warlord Leader", "oils": ["Fear", "Fear", "Paranoia"] },
            "passives": [
                { "id": "witch_n4739", "nodeId": 4739, "weaponSet": 0, "minLevel": 1, "maxLevel": 100, "note": "Main 1" },
                { "id": "witch_n51184", "nodeId": 51184, "weaponSet": 0, "minLevel": 3, "maxLevel": 100, "note": "Raw Destruction" },
                { "id": "asc_life_1", "nodeId": 7793, "weaponSet": 0, "minLevel": 22, "maxLevel": 100, "note": "Small Life" },
                { "id": "asc_altered_flesh", "nodeId": 18348, "weaponSet": 0, "minLevel": 22, "maxLevel": 100, "note": "Altered Flesh" }
            ]
        }
    });
    let inf_imp = call_json(
        &router,
        Method::POST,
        "/api/guides/import",
        Some(json!({ "json": inf_guide_json.to_string(), "select": true })),
    )
    .await;
    assert_eq!(inf_imp["ok"], true, "Infernalist guide import failed: {inf_imp}");
    assert_eq!(inf_imp["activeGuideId"], "infernalist_v704_test");

    // Importing a character profile MUST NOT wipe the active custom guide pack!
    let prof_imp = call_json(
        &router,
        Method::POST,
        "/api/profile",
        Some(json!({ "activeProfile": "imported" })),
    )
    .await;
    assert_eq!(prof_imp["ok"], true);
    assert_eq!(
        prof_imp["activeGuideId"], "infernalist_v704_test",
        "Importing a character must preserve active custom guide pack"
    );

    // Verify merge_guide_overlay_into_atlas separates main_count=2 and asc_count=2 with isAsc=true on asc nodes
    let synth_atlas = crate::pob_engine::PobTreeAtlas {
        ok: true,
        full_atlas: true,
        tree_version: "0_4".into(),
        min_x: 0.0,
        max_x: 100.0,
        min_y: 0.0,
        max_y: 100.0,
        build_name: String::new(),
        main_count: 0,
        ws1_count: 0,
        ws2_count: 0,
        asc_count: 0,
        bis_anoint: None,
        merc_start_key: String::new(),
        gemling_start_key: String::new(),
        classes: vec![],
        nodes: vec![
            crate::pob_engine::PobTreeNode {
                key: "4739".into(), id: "witch_4739".into(), name: "Minion Dmg".into(),
                kind: "small".into(), asc: String::new(), classes_start: vec![],
                x: 0.0, y: 0.0, stats: vec![], recipe: vec![],
                glyph: String::new(), group: String::new(), switch_options: None, build: None,
                ..Default::default()
            },
            crate::pob_engine::PobTreeNode {
                key: "51184".into(), id: "witch_51184".into(), name: "Raw Destruction".into(),
                kind: "notable".into(), asc: String::new(), classes_start: vec![],
                x: 10.0, y: 0.0, stats: vec![], recipe: vec![],
                glyph: String::new(), group: String::new(), switch_options: None, build: None,
                ..Default::default()
            },
            crate::pob_engine::PobTreeNode {
                key: "7793".into(), id: "inf_7793".into(), name: "Maximum Life".into(),
                kind: "small".into(), asc: "Infernalist".into(), classes_start: vec![],
                x: 0.0, y: 10.0, stats: vec![], recipe: vec![],
                glyph: String::new(), group: String::new(), switch_options: None, build: None,
                ..Default::default()
            },
            crate::pob_engine::PobTreeNode {
                key: "18348".into(), id: "inf_18348".into(), name: "Altered Flesh".into(),
                kind: "notable".into(), asc: "Infernalist".into(), classes_start: vec![],
                x: 10.0, y: 10.0, stats: vec![], recipe: vec![],
                glyph: String::new(), group: String::new(), switch_options: None, build: None,
                ..Default::default()
            },
        ],
        edges: vec![],
        groups: vec![],
        export_ms: 0,
        error: None,
    };
    let pack = rt.active_guide_clone().expect("active custom guide loaded");
    let merged = merge_guide_overlay_into_atlas(synth_atlas, b"{}", None, Some(&pack));
    assert_eq!(merged.main_count, 2, "Expected 2 main passives");
    assert_eq!(merged.asc_count, 2, "Expected 2 ascendancy passives");
    let n_main = merged.nodes.iter().find(|n| n.key == "51184").unwrap();
    assert_eq!(n_main.build.as_ref().unwrap()["isAsc"], false);
    assert_eq!(n_main.build.as_ref().unwrap()["order"], 2);
    let n_asc = merged.nodes.iter().find(|n| n.key == "18348").unwrap();
    assert_eq!(n_asc.build.as_ref().unwrap()["isAsc"], true);
    assert_eq!(n_asc.build.as_ref().unwrap()["order"], 2);
    assert_eq!(merged.bis_anoint.as_ref().unwrap()["name"], "Warlord Leader");

    engine.shutdown();
    let _ = std::fs::remove_dir_all(&tmp);
}


#[tokio::test]
async fn v740_market_slots_advisor_pricing_f10_unpin_and_league_override() {
    // 1. normalize_market_slot accepts Jewel, Flask, Charm & Weapon Swap cleanly
    assert_eq!(normalize_market_slot(Some("jewel")).unwrap(), "Jewel");
    assert_eq!(normalize_market_slot(Some("Jewels")).unwrap(), "Jewel");
    assert_eq!(normalize_market_slot(Some("Jewel 26725")).unwrap(), "Jewel 26725");
    assert_eq!(normalize_market_slot(Some("flask")).unwrap(), "Flask 1");
    assert_eq!(normalize_market_slot(Some("Flask 2")).unwrap(), "Flask 2");
    assert_eq!(normalize_market_slot(Some("charm")).unwrap(), "Charm 1");
    assert_eq!(normalize_market_slot(Some("Charm 3")).unwrap(), "Charm 3");
    assert_eq!(normalize_market_slot(Some("weapon swap")).unwrap(), "Weapon 1 Swap");
    assert_eq!(normalize_market_slot(Some("Weapon 2 Swap")).unwrap(), "Weapon 2 Swap");

    // 2. Live PriceCache enrichment on Runes & Anoints (with Distilled / Liquid / bare Emotions!)
    let mut pc = crate::state::PriceCache::default();
    pc.loaded = true;
    pc.divine_price = 300.0;
    let mk = |name: &str, px: f64| crate::state::PriceItemRecord {
        name: name.to_string(),
        text: name.to_string(),
        current_price: px,
        category_api_id: "currency".to_string(),
        icon_url: String::new(),
        item_id: None,
        chaos_price: px / 15.0,
        divine_price: px / 300.0,
        sparkline_7d: Vec::new(),
        change_7d_pct: None,
        volume: Some(50),
        source: "poe2scout".to_string(),
    };
    pc.by_name.insert("greater iron rune".into(), mk("Greater Iron Rune", 12.0));
    pc.by_name.insert("concentrated liquid isolation".into(), mk("Concentrated Liquid Isolation", 300.0));
    pc.by_name.insert("liquid despair".into(), mk("Liquid Despair", 20.0));
    pc.by_name.insert("distilled fear".into(), mk("Distilled Fear", 80.0));

    let mut rune_adv = PobRuneAdvisorResult {
        error: None,
        mode: "dps".into(),
        evaluated_count: 1,
        recommendations: vec![crate::pob_engine::PobRuneRecommendation {
            slot_name: "Weapon 1".into(),
            equipped_name: "Crossbow".into(),
            rune_name: "Greater Iron Rune".into(),
            augment_type: "Rune".into(),
            level_req: 50,
            mod_summary: "25% increased Physical Damage".into(),
            is_empty_socket: true,
            needs_artificer_orb: false,
            replaces_rune: None,
            clear_dps_pct: 6.0,
            boss_dps_pct: None,
            ehp_pct: 0.0,
            worst_max_hit_delta: 0,
            composite_score: 6.0,
            mana_warning: None,
            cost_ex: None,
            cost_div: None,
            gain_per_exalt: None,
            trade_url: None,
        }],
        calc_ms: 5,
        cached: false,
    };
    enrich_rune_recommendations(&mut rune_adv, &pc, "Conquerors of Wraeclast");
    let rr = &rune_adv.recommendations[0];
    assert_eq!(rr.cost_ex, Some(12.0));
    assert_eq!(rr.cost_div, Some(0.04));
    assert_eq!(rr.gain_per_exalt, Some(0.5));
    assert!(rr.trade_url.as_deref().unwrap_or("").contains("trade2/search/poe2/Conquerors"));

    let mut anoint_adv = PobAnointRankResult {
        error: None,
        mode: "dps".into(),
        evaluated_count: 1,
        recommendations: vec![crate::pob_engine::PobAnointRecommendation {
            node_id: 55,
            name: "Test Notable".into(),
            stats: vec!["+15% Damage".into()],
            recipe: vec![
                "Distilled Fear".into(),
                "Despair".into(),
                "Liquid Isolation".into(),
            ],
            clear_dps_pct: 10.0,
            boss_dps_pct: None,
            ehp_pct: 0.0,
            worst_max_hit_delta: 0,
            composite_score: 10.0,
            mana_warning: None,
            cost_ex: None,
            cost_div: None,
            gain_per_exalt: None,
            trade_url: None,
        }],
        calc_ms: 5,
        cached: false,
        ..Default::default()
    };
    enrich_anoint_recommendations(&mut anoint_adv, &pc, "Conquerors of Wraeclast");
    let ar = &anoint_adv.recommendations[0];
    assert_eq!(ar.cost_ex, Some(400.0)); // 80 + 20 + 300
    assert_eq!(ar.cost_div, Some(1.333));
    assert_eq!(ar.gain_per_exalt, Some(0.03)); // 10.0 / 400.0 = 0.025 -> rounded 0.03
    assert!(ar.trade_url.as_deref().unwrap_or("").contains("Concentrated"));

    // 3. HTTP endpoints: POST /api/waystone/f10-pin (pin, removeIndex, clearAll) + POST /api/league override
    let tmp = std::env::temp_dir().join(format!(
        "omen-v740-http-test-{}",
        Utc::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    std::fs::create_dir_all(&tmp).expect("mkdir");
    let engine = crate::pob_engine::PoBEngineHandle::spawn(Some(tmp.join("no-bundle")));
    let rt = std::sync::Arc::new(crate::state::AppRuntime {
        paths: crate::state::AppPaths {
            app_data_dir: tmp.clone(),
            resource_dir: tmp.clone(),
            poe2_docs_dir: tmp.clone(),
            build_planner_dir: tmp.clone(),
            ini_path: tmp.join("ini.ini"),
            overrides_path: tmp.join("ov.filter"),
            config_path: tmp.join("config.json"),
            state_path: tmp.join("state.json"),
        },
        client_log: std::sync::RwLock::new(None),
        config: std::sync::RwLock::new(crate::state::AppConfig::default()),
        live: std::sync::RwLock::new(crate::state::LiveState::default()),
        hud: std::sync::RwLock::new(crate::state::HudState::default()),
        price_cache: std::sync::RwLock::new(pc),
        pending_actions: std::sync::Mutex::new(Vec::new()),
        browser_clip_queue: std::sync::Mutex::new(Vec::new()),
        parser_ctx: std::sync::Mutex::new(crate::state::LogParserContext::default()),
        last_written_sig: std::sync::Mutex::new(String::new()),
        regex_index: std::sync::atomic::AtomicUsize::new(0),
        api_port: std::sync::atomic::AtomicU16::new(8765),
        last_browser_hud_ms: std::sync::atomic::AtomicI64::new(0),
        popup_item_raw: std::sync::RwLock::new(None),
        active_whisper: std::sync::RwLock::new(None),
        whisper_seq: std::sync::atomic::AtomicU64::new(0),
        ctrl_d_in_flight: std::sync::atomic::AtomicBool::new(false),
        last_ctrl_d_clip_seq: std::sync::atomic::AtomicU32::new(0),
        node_names: once_cell::sync::OnceCell::new(),
        http_client: reqwest::Client::new(),
        pob_engine: engine.clone(),
        pob_config: std::sync::RwLock::new(None),
        tree_atlas_cache: std::sync::RwLock::new(None),
        last_scanned_skill_group: std::sync::RwLock::new(None),
        fresh_skill_scan: std::sync::atomic::AtomicBool::new(false),
        state_rev: std::sync::atomic::AtomicU64::new(0),
        sweep_seq: std::sync::atomic::AtomicU64::new(0),
        sweep_last_event: std::sync::Mutex::new(None),
        sweep_recalc_pending: std::sync::atomic::AtomicBool::new(false),
        sweep_last_capture_ms: std::sync::atomic::AtomicU64::new(0),
        clipboard_pob_candidate: std::sync::Mutex::new(None),
        whisper_queue: std::sync::Mutex::new(Vec::new()),
        active_league_cache: std::sync::RwLock::new(Some("Conquerors of Wraeclast".into())),
        oauth_pending_login: std::sync::Mutex::new(None),
        pob_watcher: std::sync::Mutex::new(
            crate::pob_watcher::PobWatcherState::new_custom_only(),
        ),
        clip_hash_reset_pending: std::sync::atomic::AtomicBool::new(false),
        sweep_ring_toggle: std::sync::atomic::AtomicBool::new(false),
        last_scanned_skill_sockets: std::sync::atomic::AtomicU32::new(0),
        session_ledger: std::sync::RwLock::new(crate::roi_tracker::SessionLedger::default()),
        active_guide: std::sync::RwLock::new(None),
        macro_registry: crate::win32_bridge::new_dynamic_macro_registry(),
        macro_cooldowns: std::sync::Mutex::new(chat_macros::MacroCooldownTracker::new()),
        last_f10_press_ms: std::sync::atomic::AtomicI64::new(0),
        sweep_charm_cursor: std::sync::atomic::AtomicUsize::new(0),
        sweep_jewel_cursor: std::sync::atomic::AtomicUsize::new(0),
        lens_state: std::sync::Arc::new(crate::stash_lens::LensRuntimeState::new()),
    });
    let router = build_router(rt.clone());

    // Pin two F10 slots, unpin index 0, then clearAll
    let pin1 = call_json(
        &router,
        Method::POST,
        "/api/waystone/f10-pin",
        Some(json!({ "name": "Map Safe", "mode": "waystones", "text": "\"!temp\"" })),
    )
    .await;
    assert_eq!(pin1["ok"], true);
    assert_eq!(pin1["f10RegexSlots"].as_array().map(|a| a.len()), Some(1));

    let pin2 = call_json(
        &router,
        Method::POST,
        "/api/waystone/f10-pin",
        Some(json!({ "name": "Vendor", "mode": "vendor", "text": "\"move\"" })),
    )
    .await;
    assert_eq!(pin2["f10RegexSlots"].as_array().map(|a| a.len()), Some(2));

    let unpin = call_json(
        &router,
        Method::POST,
        "/api/waystone/f10-pin",
        Some(json!({ "removeIndex": 0 })),
    )
    .await;
    assert_eq!(unpin["ok"], true);
    assert_eq!(unpin["f10RegexSlots"].as_array().map(|a| a.len()), Some(1));
    assert_eq!(unpin["f10RegexSlots"][0]["name"], "Vendor");

    let cleared = call_json(
        &router,
        Method::POST,
        "/api/waystone/f10-pin",
        Some(json!({ "clearAll": true })),
    )
    .await;
    assert_eq!(cleared["ok"], true);
    assert_eq!(cleared["f10RegexSlots"].as_array().map(|a| a.len()), Some(0));

    // POST /api/league sets override, persists config, invalidates price_cache, updates live.league
    let set_lg = call_json(
        &router,
        Method::POST,
        "/api/league",
        Some(json!({ "league": "Standard" })),
    )
    .await;
    assert_eq!(set_lg["ok"], true);
    assert_eq!(set_lg["league"], "Standard");
    assert_eq!(set_lg["leagueOverride"], "Standard");
    assert_eq!(rt.active_league(), "Standard");
    assert_eq!(rt.live.read().unwrap().league, "Standard");
    assert!(!rt.price_cache.read().unwrap().loaded);
    let cfg_disk: crate::state::AppConfig =
        serde_json::from_str(&std::fs::read_to_string(&rt.paths.config_path).unwrap())
            .unwrap();
    assert_eq!(cfg_disk.league_override.as_deref(), Some("Standard"));

    // POST /api/league with "auto" clears override and restores auto-detected league
    let auto_lg = call_json(
        &router,
        Method::POST,
        "/api/league",
        Some(json!({ "league": "auto" })),
    )
    .await;
    assert_eq!(auto_lg["ok"], true);
    assert_eq!(auto_lg["league"], "Conquerors of Wraeclast");
    assert!(auto_lg["leagueOverride"].is_null());

    // Check /api/status uses CARGO_PKG_VERSION
    let status = call_json(&router, Method::GET, "/api/status", None).await;
    assert_eq!(
        status["version"],
        concat!(env!("CARGO_PKG_VERSION"), "-omen-pob2")
    );

    // Verify fallback PoE 2 league list includes SC/HC/SSF/HC SSF + Standard/Hardcore
    let fb_leagues = build_fallback_poe2_leagues("Conquerors of Wraeclast");
    assert_eq!(
        fb_leagues,
        vec![
            "Conquerors of Wraeclast",
            "Hardcore Conquerors of Wraeclast",
            "SSF Conquerors of Wraeclast",
            "HC SSF Conquerors of Wraeclast",
            "Standard",
            "Hardcore",
        ]
    );

    // Verify POST /api/overrides propagates write IO errors instead of silently ignoring
    std::fs::create_dir_all(&rt.paths.overrides_path).expect("create dir at overrides_path to trigger write error");
    let ov_err = call_json(
        &router,
        Method::POST,
        "/api/overrides",
        Some(json!({ "tieredAndCrafting": true, "humanRhoaV2": false })),
    )
    .await;
    assert_eq!(ov_err["ok"], false, "IO error on overrides write must return ok:false");
    assert!(ov_err["error"].as_str().map(|s| !s.is_empty()).unwrap_or(false));

    engine.shutdown();
    let _ = std::fs::remove_dir_all(&tmp);
}


#[tokio::test]
async fn v800_copy_text_price_history_and_art_proxy_ssrf_guard() {
    let tmp = std::env::temp_dir().join(format!(
        "omen-v800-http-test-{}",
        Utc::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    std::fs::create_dir_all(&tmp).expect("mkdir");
    let engine = crate::pob_engine::PoBEngineHandle::spawn(Some(tmp.join("no-bundle")));
    let rt: SharedRuntime = std::sync::Arc::new(crate::state::AppRuntime {
        paths: crate::state::AppPaths {
            app_data_dir: tmp.clone(),
            resource_dir: tmp.clone(),
            poe2_docs_dir: tmp.clone(),
            build_planner_dir: tmp.clone(),
            ini_path: tmp.join("ini.ini"),
            overrides_path: tmp.join("ov.filter"),
            config_path: tmp.join("config.json"),
            state_path: tmp.join("state.json"),
        },
        client_log: std::sync::RwLock::new(None),
        config: std::sync::RwLock::new(crate::state::AppConfig::default()),
        live: std::sync::RwLock::new(crate::state::LiveState::default()),
        hud: std::sync::RwLock::new(crate::state::HudState::default()),
        price_cache: std::sync::RwLock::new(crate::state::PriceCache::default()),
        pending_actions: std::sync::Mutex::new(Vec::new()),
        browser_clip_queue: std::sync::Mutex::new(Vec::new()),
        parser_ctx: std::sync::Mutex::new(crate::state::LogParserContext::default()),
        last_written_sig: std::sync::Mutex::new(String::new()),
        regex_index: std::sync::atomic::AtomicUsize::new(0),
        api_port: std::sync::atomic::AtomicU16::new(8765),
        last_browser_hud_ms: std::sync::atomic::AtomicI64::new(0),
        popup_item_raw: std::sync::RwLock::new(None),
        active_whisper: std::sync::RwLock::new(None),
        whisper_seq: std::sync::atomic::AtomicU64::new(0),
        ctrl_d_in_flight: std::sync::atomic::AtomicBool::new(false),
        last_ctrl_d_clip_seq: std::sync::atomic::AtomicU32::new(0),
        node_names: once_cell::sync::OnceCell::new(),
        http_client: reqwest::Client::new(),
        pob_engine: engine.clone(),
        pob_config: std::sync::RwLock::new(None),
        tree_atlas_cache: std::sync::RwLock::new(None),
        last_scanned_skill_group: std::sync::RwLock::new(None),
        fresh_skill_scan: std::sync::atomic::AtomicBool::new(false),
        state_rev: std::sync::atomic::AtomicU64::new(0),
        sweep_seq: std::sync::atomic::AtomicU64::new(0),
        sweep_last_event: std::sync::Mutex::new(None),
        sweep_recalc_pending: std::sync::atomic::AtomicBool::new(false),
        sweep_last_capture_ms: std::sync::atomic::AtomicU64::new(0),
        clipboard_pob_candidate: std::sync::Mutex::new(None),
        whisper_queue: std::sync::Mutex::new(Vec::new()),
        active_league_cache: std::sync::RwLock::new(Some("Conquerors of Wraeclast".into())),
        oauth_pending_login: std::sync::Mutex::new(None),
        pob_watcher: std::sync::Mutex::new(
            crate::pob_watcher::PobWatcherState::new_custom_only(),
        ),
        clip_hash_reset_pending: std::sync::atomic::AtomicBool::new(false),
        sweep_ring_toggle: std::sync::atomic::AtomicBool::new(false),
        last_scanned_skill_sockets: std::sync::atomic::AtomicU32::new(0),
        session_ledger: std::sync::RwLock::new(crate::roi_tracker::SessionLedger::default()),
        active_guide: std::sync::RwLock::new(None),
        macro_registry: crate::win32_bridge::new_dynamic_macro_registry(),
        macro_cooldowns: std::sync::Mutex::new(chat_macros::MacroCooldownTracker::new()),
        last_f10_press_ms: std::sync::atomic::AtomicI64::new(0),
        sweep_charm_cursor: std::sync::atomic::AtomicUsize::new(0),
        sweep_jewel_cursor: std::sync::atomic::AtomicUsize::new(0),
        lens_state: std::sync::Arc::new(crate::stash_lens::LensRuntimeState::new()),
    });
    let router = build_router(rt.clone());

    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    // 1. POST /api/copy-text: strips \r/\n/control chars, rejects empty and > 256 chars with 400,
    //    and returns either 200 { ok: true, copied } (interactive desktop) or 500 { ok: false } (headless WinStation).
    assert_eq!(
        sanitize_copy_text("  ~b/o 15 exalted\r\n\x07 "),
        Ok("~b/o 15 exalted".to_string())
    );
    let ok_req = Request::builder()
        .method(Method::POST)
        .uri("/api/copy-text")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "text": "  ~b/o 15 exalted\r\n\x07 " }).to_string()))
        .unwrap();
    let ok_resp = router.clone().oneshot(ok_req).await.unwrap();
    let ok_status = ok_resp.status();
    let ok_body: Value = serde_json::from_slice(
        &ok_resp.into_body().collect().await.unwrap().to_bytes(),
    )
    .unwrap();
    if ok_status == StatusCode::OK {
        assert_eq!(ok_body["ok"], true);
        assert_eq!(ok_body["copied"], "~b/o 15 exalted");
    } else {
        assert_eq!(ok_status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(ok_body["ok"], false);
        assert_eq!(ok_body["error"], "Clipboard write failed");
    }

    let empty_req = Request::builder()
        .method(Method::POST)
        .uri("/api/copy-text")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "text": "  \r\n  " }).to_string()))
        .unwrap();
    let empty_resp = router.clone().oneshot(empty_req).await.unwrap();
    assert_eq!(empty_resp.status(), StatusCode::BAD_REQUEST);

    let long_req = Request::builder()
        .method(Method::POST)
        .uri("/api/copy-text")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "text": "a".repeat(257) }).to_string()))
        .unwrap();
    let long_resp = router.clone().oneshot(long_req).await.unwrap();
    assert_eq!(long_resp.status(), StatusCode::BAD_REQUEST);

    // 2. GET /api/price-history: newest-first, merges compare + price check, caps at 40 entries
    rt.record_price_history(PriceHistoryEntry {
        id: "cmp-1".into(),
        ts_ms: 1000,
        name: "Doom Siege".into(),
        base_name: "Bombard Crossbow".into(),
        rarity: "RARE".into(),
        slot_name: "Weapon 1".into(),
        verdict: "UPGRADE".into(),
        clear_dps_pct: 14.2,
        ehp_pct: 2.1,
        trade_url: "https://www.pathofexile.com/trade2/search/poe2/test".into(),
        ..Default::default()
    });
    rt.record_price_history(PriceHistoryEntry {
        id: "pc-1".into(),
        ts_ms: 2000,
        name: "Doom Siege".into(),
        base_name: "Bombard Crossbow".into(),
        rarity: "RARE".into(),
        fast_ex: Some(12.0),
        fair_ex: Some(15.0),
        high_ex: Some(20.0),
        fair_display: Some("15 ex".into()),
        confidence: Some("high".into()),
        fair_tag: Some("~b/o 15 exalted".into()),
        listing_count: 8,
        ..Default::default()
    });
    let ph1 = call_json(&router, Method::GET, "/api/price-history", None).await;
    assert_eq!(ph1["ok"], true);
    let items = ph1["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "Same item compare + price check must merge cleanly");
    assert_eq!(items[0]["verdict"], "UPGRADE");
    assert_eq!(items[0]["fairEx"], 15.0);
    assert_eq!(items[0]["fairTag"], "~b/o 15 exalted");
    assert_eq!(items[0]["listingCount"], 8);

    for i in 0..45 {
        rt.record_price_history(PriceHistoryEntry {
            id: format!("item-{i}"),
            ts_ms: 3000 + i as i64,
            name: format!("Item {i}"),
            base_name: "Sapphire Ring".into(),
            rarity: "RARE".into(),
            ..Default::default()
        });
    }
    let ph_cap = call_json(&router, Method::GET, "/api/price-history", None).await;
    let cap_items = ph_cap["items"].as_array().unwrap();
    assert_eq!(cap_items.len(), 40, "Price history must cap strictly at 40 entries");
    assert_eq!(cap_items[0]["name"], "Item 44", "Price history must be newest-first");

    // 3. GET /api/art/proxy: strict SSRF allowlist rejection (ALL disallowed URLs -> 400!)
    for bad_url in [
        "http://127.0.0.1/x.png",
        "http://localhost:8765/api/state.png",
        "https://evil.com/x.png",
        "https://web.poecdn.com@evil.com/x.png",
        "https://web.poecdn.com/../secret.png",
        "https://web.poecdn.com/gen/item.svg",
        "https://cdn.poe2db.tw/other/x.png",
        "https://cdn.poe2db.tw/image/item.webp%00.txt",
        "",
    ] {
        let uri = format!("/api/art/proxy?url={}", urlencoding::encode(bad_url));
        let req = Request::builder()
            .method(Method::GET)
            .uri(&uri)
            .body(Body::empty())
            .unwrap();
        let resp = router.clone().oneshot(req).await.unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::BAD_REQUEST,
            "SSRF guard MUST reject disallowed art URL: {bad_url}"
        );
    }

    // Valid allowlisted URL served instantaneously from local disk cache with 7-day Cache-Control!
    let valid_url = "https://web.poecdn.com/gen/image/test_crossbow.png?v=1";
    let (v_url, ext, _) = validate_art_proxy_url(valid_url).expect("valid allowlisted URL");
    let cache_dir = rt.paths.app_data_dir.join("art-cache");
    std::fs::create_dir_all(&cache_dir).unwrap();
    let fake_png = b"\x89PNG\r\n\x1a\nFAKEPNGDATA";
    std::fs::write(cache_dir.join(art_cache_filename(&v_url, ext)), fake_png).unwrap();

    let hit_req = Request::builder()
        .method(Method::GET)
        .uri(&format!("/api/art/proxy?url={}", urlencoding::encode(valid_url)))
        .body(Body::empty())
        .unwrap();
    let hit_resp = router.clone().oneshot(hit_req).await.unwrap();
    assert_eq!(hit_resp.status(), StatusCode::OK);
    assert_eq!(
        hit_resp.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()),
        Some("image/png")
    );
    assert_eq!(
        hit_resp.headers().get(header::CACHE_CONTROL).and_then(|v| v.to_str().ok()),
        Some("public, max-age=604800")
    );
    let served = hit_resp.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&served[..], fake_png);

    // 4. POST /api/trade2/price-check-query alias works identically to /api/calc/trade-url (no 404!)
    let pcq = call_json(
        &router,
        Method::POST,
        "/api/trade2/price-check-query",
        Some(json!({
            "parsedItem": {
                "name": "Storm Band",
                "title": "Storm Band",
                "baseName": "Sapphire Ring",
                "rarity": "RARE",
                "itemType": "Ring",
                "itemLevel": 80
            },
            "selectedMods": [],
            "statusMode": "securable",
            "corrupted": false
        })),
    )
    .await;
    assert_eq!(pcq["ok"], true);
    assert_eq!(pcq["queryJson"]["query"]["status"]["option"], "securable");
    assert_eq!(
        pcq["queryJson"]["query"]["filters"]["misc_filters"]["filters"]["corrupted"]["option"],
        "false"
    );

    engine.shutdown();
    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn v810_starter_builds_multistage_buy_vs_craft_and_batch_waystone() {
    let tmp = std::env::temp_dir().join(format!(
        "omen-v810-http-test-{}",
        Utc::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    std::fs::create_dir_all(&tmp).expect("mkdir");
    let engine = crate::pob_engine::PoBEngineHandle::spawn(None);
    for _ in 0..200 {
        if engine.status().ready {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(engine.status().ready, "PoB2 engine must boot cleanly");

    let rt: SharedRuntime = std::sync::Arc::new(crate::state::AppRuntime {
        paths: crate::state::AppPaths {
            app_data_dir: tmp.clone(),
            resource_dir: tmp.clone(),
            poe2_docs_dir: tmp.clone(),
            build_planner_dir: tmp.clone(),
            ini_path: tmp.join("ini.ini"),
            overrides_path: tmp.join("ov.filter"),
            config_path: tmp.join("config.json"),
            state_path: tmp.join("state.json"),
        },
        client_log: std::sync::RwLock::new(None),
        config: std::sync::RwLock::new(crate::state::AppConfig::default()),
        live: std::sync::RwLock::new(crate::state::LiveState::default()),
        hud: std::sync::RwLock::new(crate::state::HudState::default()),
        price_cache: std::sync::RwLock::new(crate::state::PriceCache::default()),
        pending_actions: std::sync::Mutex::new(Vec::new()),
        browser_clip_queue: std::sync::Mutex::new(Vec::new()),
        parser_ctx: std::sync::Mutex::new(crate::state::LogParserContext::default()),
        last_written_sig: std::sync::Mutex::new(String::new()),
        regex_index: std::sync::atomic::AtomicUsize::new(0),
        api_port: std::sync::atomic::AtomicU16::new(8765),
        last_browser_hud_ms: std::sync::atomic::AtomicI64::new(0),
        popup_item_raw: std::sync::RwLock::new(None),
        active_whisper: std::sync::RwLock::new(None),
        whisper_seq: std::sync::atomic::AtomicU64::new(0),
        ctrl_d_in_flight: std::sync::atomic::AtomicBool::new(false),
        last_ctrl_d_clip_seq: std::sync::atomic::AtomicU32::new(0),
        node_names: once_cell::sync::OnceCell::new(),
        http_client: reqwest::Client::new(),
        pob_engine: engine.clone(),
        pob_config: std::sync::RwLock::new(None),
        tree_atlas_cache: std::sync::RwLock::new(None),
        last_scanned_skill_group: std::sync::RwLock::new(None),
        fresh_skill_scan: std::sync::atomic::AtomicBool::new(false),
        state_rev: std::sync::atomic::AtomicU64::new(0),
        sweep_seq: std::sync::atomic::AtomicU64::new(0),
        sweep_last_event: std::sync::Mutex::new(None),
        sweep_recalc_pending: std::sync::atomic::AtomicBool::new(false),
        sweep_last_capture_ms: std::sync::atomic::AtomicU64::new(0),
        clipboard_pob_candidate: std::sync::Mutex::new(None),
        whisper_queue: std::sync::Mutex::new(Vec::new()),
        active_league_cache: std::sync::RwLock::new(Some("Conquerors of Wraeclast".into())),
        oauth_pending_login: std::sync::Mutex::new(None),
        pob_watcher: std::sync::Mutex::new(
            crate::pob_watcher::PobWatcherState::new_custom_only(),
        ),
        clip_hash_reset_pending: std::sync::atomic::AtomicBool::new(false),
        sweep_ring_toggle: std::sync::atomic::AtomicBool::new(false),
        last_scanned_skill_sockets: std::sync::atomic::AtomicU32::new(0),
        session_ledger: std::sync::RwLock::new(crate::roi_tracker::SessionLedger::default()),
        active_guide: std::sync::RwLock::new(None),
        macro_registry: crate::win32_bridge::new_dynamic_macro_registry(),
        macro_cooldowns: std::sync::Mutex::new(chat_macros::MacroCooldownTracker::new()),
        last_f10_press_ms: std::sync::atomic::AtomicI64::new(0),
        sweep_charm_cursor: std::sync::atomic::AtomicUsize::new(0),
        sweep_jewel_cursor: std::sync::atomic::AtomicUsize::new(0),
        lens_state: std::sync::Arc::new(crate::stash_lens::LensRuntimeState::new()),
    });
    let router = build_router(rt.clone());

    // 1. GET /api/starter-builds returns all 30 curated builds across all 10 PoE 2 1.0.1 classes (all 20 bundled guides linked)
    let list_all = call_json(&router, Method::GET, "/api/starter-builds", None).await;
    assert_eq!(list_all["ok"], true);
    assert_eq!(list_all["count"].as_u64().unwrap_or(0), 30);
    let list_duelist = call_json(&router, Method::GET, "/api/starter-builds?class=Duelist", None).await;
    assert_eq!(list_duelist["ok"], true);
    assert!(list_duelist["count"].as_u64().unwrap_or(0) >= 1);
    assert!(list_duelist["builds"][0]["stages"]["specs"].as_array().unwrap().len() >= 3);

    // 2. POST /api/starter-builds/apply (mode=target + stage 1) sets Target Build non-destructively!
    let applied_target = call_json(
        &router,
        Method::POST,
        "/api/starter-builds/apply",
        Some(json!({
            "id": "duelist_knight_eviscerate",
            "mode": "target",
            "selectSpecIndex": 1,
            "selectSkillSetId": "1"
        })),
    )
    .await;
    assert_eq!(applied_target["ok"], true, "starter target apply failed: {applied_target}");
    assert_eq!(applied_target["mode"], "target");
    assert_eq!(applied_target["target"]["activeSpecIndex"], 1);
    assert!(applied_target["target"]["nodes"].as_array().unwrap().len() >= 40);

    // 2b. POST /api/starter-builds/apply (mode=character + stage 2) loads My Character + stage switch!
    let applied_char = call_json(
        &router,
        Method::POST,
        "/api/starter-builds/apply",
        Some(json!({
            "id": "shadow_assassin_eclipse_blade",
            "mode": "character",
            "selectSpecIndex": 2,
            "selectSkillSetId": "2"
        })),
    )
    .await;
    assert_eq!(applied_char["ok"], true, "starter character apply failed: {applied_char}");
    assert_eq!(applied_char["mode"], "character");
    assert_eq!(applied_char["character"]["activeSpecIndex"], 2);
    // Switch character stage to spec 3 without re-pasting code
    let switched = call_json(
        &router,
        Method::POST,
        "/api/pob-import",
        Some(json!({
            "selectSpecIndex": 3,
            "selectSkillSetId": "3"
        })),
    )
    .await;
    assert_eq!(switched["ok"], true, "character stage switch failed: {switched}");
    assert_eq!(switched["activeSpecIndex"], 3);

    // 3. POST /api/waystone/batch evaluates mixed Normal/Magic/Bricked maps + Tablet with <=50c brick-only regex
    let normal_ws = "Item Class: Waystones\nRarity: Normal\nWaystone (Tier 15)\n--------\nWaystone Tier: 15\n--------\nItem Level: 80";
    let magic_ws = "Item Class: Waystones\nRarity: Magic\nBountiful Waystone (Tier 15)\n--------\nWaystone Tier: 15\nWaystone Drop Chance: +115% (augmented)\n--------\nItem Level: 80\n--------\n18% increased Pack Size";
    let brick_ws = "Item Class: Waystones\nRarity: Rare\nDoomed Passage\nWaystone (Tier 15)\n--------\nWaystone Tier: 15\nWaystone Drop Chance: +220% (augmented)\n--------\nItem Level: 81\n--------\n-14% maximum Player Resistances\nMonsters deal 28% of Damage as Extra Chaos\nPlayers are Cursed with Elemental Weakness";
    let tablet = "Item Class: Tablet\nRarity: Magic\nBreach Precursor Tablet\n--------\n5 uses remaining\n--------\nItem Level: 80\n--------\nAreas contain an additional Breach";
    let ws_batch = call_json(
        &router,
        Method::POST,
        "/api/waystone/batch",
        Some(json!({
            "items": [normal_ws, magic_ws, brick_ws, tablet],
            "preset": "strict_hc",
            "dedupe": true,
            "logInspect": false
        })),
    )
    .await;
    assert_eq!(ws_batch["ok"], true, "waystone batch failed: {ws_batch}");
    assert_eq!(ws_batch["summary"]["total"], 4, "batch total mismatch: {ws_batch}");
    assert!(
        ws_batch["summary"]["brick"].as_u64().unwrap_or(0) >= 1,
        "expected >=1 brick under strict_hc: {ws_batch}"
    );
    assert_eq!(ws_batch["items"][0]["craftAdvice"]["action"], "ALCHEMY_OR_REGAL");
    assert_eq!(ws_batch["items"][1]["craftAdvice"]["action"], "REGAL_EXALT");
    let b_regex = ws_batch["batchOnlyRegex50"]["part1"].as_str().unwrap_or("");
    assert!(b_regex.len() <= 50, "batchOnlyRegex50 exceeded 50 chars: {b_regex}");
    assert!(b_regex.starts_with("!\""), "batchOnlyRegex50 must be negated PoE 2 regex: {b_regex}");

    // 4. POST /api/calc/craft-analysis returns deterministic buyVsCraft verdict offline
    let craft_item = "Item Class: Gloves\nRarity: Rare\nStorm Grips\nBolstered Mitts\n--------\nItem Level: 80\n--------\n+75 to maximum Life\n12% increased Attack Speed\n+32% to Cold Resistance";
    let craft_res = call_json(
        &router,
        Method::POST,
        "/api/calc/craft-analysis",
        Some(json!({
            "rawText": craft_item,
            "mode": "quick",
            "marketFairEx": 25.0,
            "marketUpgradeEx": 12.0,
            "marketUpgradeDpsPct": 8.0
        })),
    )
    .await;
    assert_eq!(craft_res["ok"], true, "craft-analysis failed: {craft_res}");
    assert!(
        craft_res["buyVsCraft"]["verdict"].as_str().is_some(),
        "craft-analysis MUST include buyVsCraft verdict: {craft_res}"
    );

    // 4b. v8.5.0: POST /api/calc/buy-vs-craft with caller-supplied currentMarketFairEx + band fields
    //     passes ALL band fields through cleanly with ZERO Trade 2 HTTP calls and ZERO price_history re-recording!
    let ph_len_before = rt.get_price_history().len();
    let bvc_band_url = "https://www.pathofexile.com/trade2/search/poe2/TestLeague/band99";
    let bvc_res = call_json(
        &router,
        Method::POST,
        "/api/calc/buy-vs-craft",
        Some(json!({
            "rawText": craft_item,
            "mode": "quick",
            "includeUpgradeComp": false,
            "currentMarketFairEx": 35.5,
            "currentMarketFastEx": 28.0,
            "currentMarketHighEx": 48.25,
            "currentMarketConfidence": "high",
            "currentMarketListingCount": 14,
            "currentMarketTradeUrl": bvc_band_url
        })),
    )
    .await;
    assert_eq!(bvc_res["ok"], true, "buy-vs-craft failed: {bvc_res}");
    assert!(bvc_res["marketError"].is_null(), "Caller-supplied market comp must skip Trade 2 HTTP: {bvc_res}");
    assert_eq!(bvc_res["currentMarket"]["fairEx"], 35.5);
    assert_eq!(bvc_res["currentMarket"]["fastEx"], 28.0);
    assert_eq!(bvc_res["currentMarket"]["highEx"], 48.25);
    assert_eq!(bvc_res["currentMarket"]["confidence"], "high");
    assert_eq!(bvc_res["currentMarket"]["listingCount"], 14);
    assert_eq!(bvc_res["currentMarket"]["tradeUrl"], bvc_band_url);
    assert_eq!(bvc_res["buyVsCraft"]["liveMarketUsed"], true);
    assert_eq!(bvc_res["buyVsCraft"]["currentItemMarket"]["fairEx"], 35.5);
    assert_eq!(bvc_res["buyVsCraft"]["currentItemMarket"]["fastEx"], 28.0);
    assert_eq!(bvc_res["buyVsCraft"]["currentItemMarket"]["highEx"], 48.25);
    assert_eq!(bvc_res["buyVsCraft"]["currentItemMarket"]["confidence"], "high");
    assert_eq!(bvc_res["buyVsCraft"]["currentItemMarket"]["listingCount"], 14);
    assert_eq!(bvc_res["buyVsCraft"]["currentItemMarket"]["tradeUrl"], bvc_band_url);
    assert_eq!(
        rt.get_price_history().len(),
        ph_len_before,
        "Caller-supplied currentMarketFairEx must NOT re-record into price_history!"
    );

    engine.shutdown();
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn v830_trade_mod_extract_shopper_prompts_and_fit_guards() {
    // 1. PoB2-native separator-free Trade 2 reconstructed text must extract implicits + explicits, skip {rune}, and match dual-res!
    let pob2_native = "Rarity: RARE\nStorm Coil\nGold Ring\nItem Level: 78\nQuality: 20\nSockets: S\nRune: Greater Iron Rune\nImplicits: 1\n{implicit}+12% to Fire and Cold Resistances\n{rune}+14 to Strength\n{fractured}+78 to maximum Life\n+32% to Lightning Resistance\nCorrupted\n";
    let mods = extract_raw_item_mod_lines(pob2_native);
    assert!(
        mods.iter().any(|l| l.contains("+12% to Fire and Cold Resistances")),
        "PoB2-native implicit must be extracted, got {:?}",
        mods
    );
    assert!(
        mods.iter().any(|l| l.contains("+78 to maximum Life")),
        "PoB2-native fractured explicit must be extracted, got {:?}",
        mods
    );
    assert!(
        !mods.iter().any(|l| l.contains("+14 to Strength")),
        "{{rune}} line must be excluded from raw mod extraction, got {:?}",
        mods
    );
    assert!(
        !mods.iter().any(|l| l.contains("Item Level:") || l.contains("Corrupted") || l.contains("Implicits:")),
        "Header/footer lines must never leak into mod lines, got {:?}",
        mods
    );
    let wanted = vec![
        ShopperWantedMod {
            stat_id: "pseudo.pseudo_total_elemental_resistance".to_string(),
            label: "Ele Res".to_string(),
            min: None,
            max: None,
            raw_term: "ele res".to_string(),
        },
        ShopperWantedMod {
            stat_id: "explicit.stat_3299347043".to_string(),
            label: "maximum Life".to_string(),
            min: Some(60.0),
            max: None,
            raw_term: "life".to_string(),
        },
    ];
    let (matched_cnt, matched_labels) = match_wanted_mods_on_lines(&mods, &wanted, "accessory.ring");
    assert_eq!(
        matched_cnt,
        2,
        "Both dual-res pseudo and fractured life must match on PoB2-native text, got {:?}",
        matched_labels
    );

    // 2. parse_shopper_prompt 1H/2H Mace & plural Quarterstaves disambiguation
    let p_1h = crate::pob_engine::parse_shopper_prompt("1h mace with phys and attack speed under 50ex", "Weapon 1", 70, 300.0, 20.0, None, None);
    assert_eq!(p_1h.trade_api_category.as_deref(), Some("weapon.onemace"));
    let p_2h = crate::pob_engine::parse_shopper_prompt("2h mace with +5 melee skills", "Weapon 1", 70, 300.0, 20.0, None, None);
    assert_eq!(p_2h.trade_api_category.as_deref(), Some("weapon.twomace"));
    let p_qs = crate::pob_engine::parse_shopper_prompt("quarterstaves with crit and phys", "Weapon 1", 70, 300.0, 20.0, None, None);
    assert_eq!(p_qs.trade_api_category.as_deref(), Some("weapon.warstaff"));

    // 3. is_market_fit_ok rejects has_mana_blocker
    let mut delta = PobSlotDelta::default();
    delta.verdict = "UPGRADE".to_string();
    assert!(is_market_fit_ok(&delta, false));
    delta.has_mana_blocker = true;
    assert!(!is_market_fit_ok(&delta, false), "has_mana_blocker must fail is_market_fit_ok!");
}

#[test]
fn v840_persistence_gem_tags_and_buy_vs_craft_regression_guards() {
    // 1. P0-1: load_persisted_state preserves target_pob_import & character.level across restart
    let tmp = std::env::temp_dir().join(format!(
        "omen-v840-persist-test-{}",
        std::process::id()
    ));
    let _ = std::fs::create_dir_all(&tmp);
    let state_path = tmp.join("arc_live_state.json");
    let mut ls = LiveState::default();
    ls.character.level = 77;
    ls.target_pob_import = Some(json!({
        "ok": true,
        "className": "Mercenary",
        "ascendClassName": "Gemling Legionnaire",
        "nodes": ["50986", "55536"]
    }));
    std::fs::write(&state_path, serde_json::to_string_pretty(&ls).unwrap()).unwrap();
    let paths = AppPaths {
        app_data_dir: tmp.clone(),
        config_path: tmp.join("config.json"),
        state_path: state_path.clone(),
        poe2_docs_dir: tmp.clone(),
        build_planner_dir: tmp.clone(),
        ini_path: tmp.join("poe2_production_Config.ini"),
        overrides_path: tmp.join("overrides.filter"),
        resource_dir: tmp.clone(),
    };
    let restored = crate::paths::load_persisted_state(&paths);
    assert_eq!(restored.character.level, 77, "character.level must survive app restart!");
    assert!(
        restored.target_pob_import.is_some(),
        "target_pob_import must survive app restart!"
    );
    let _ = std::fs::remove_dir_all(&tmp);

    // 2. P0-3: parse_poe2_gem_clipboard parses tags AFTER the post-name `--------` separator
    let mark_raw = "Item Class: Skill Gems\nRarity: Gem\nVoltaic Mark\n--------\nMark, Lightning, Duration\nLevel: 14\n--------\nRequirements:\nLevel: 58\n";
    let parsed_mark = parse_poe2_gem_clipboard(mark_raw).expect("parse Voltaic Mark");
    assert_eq!(parsed_mark.name, "Voltaic Mark");
    assert_eq!(parsed_mark.level, 14);
    assert!(
        parsed_mark.is_spirit,
        "Mark tag after `--------` separator must be parsed (not skipped by dead expect_tags branch)!"
    );

    // 3. P1-2: compute_buy_vs_craft_verdict uses 1.0 attempts on deterministic Essences & never leaks Whittling brickWarning onto Exalt slams
    let mut craft = crate::pob_engine::PobCraftAnalysisResult::default();
    craft.ok = true;
    craft.craftable = true;
    craft.whittling_target = Some(crate::pob_engine::CraftWhittlingTarget {
        kind: "Suffix".to_string(),
        text: "+3 to Level of all Projectile Skills".to_string(),
        level: 36,
        brick_warning: true,
        brick_reason: Some("Low-ilvl +3 Proj would be whittled".to_string()),
        ..Default::default()
    });
    craft.actions = vec![crate::pob_engine::CraftActionEv {
        id: "exalt_slam".to_string(),
        name: "Exalted Orb".to_string(),
        category: "currency".to_string(),
        currency_items: vec!["Exalted Orb".to_string()],
        ev_dps_pct: 4.5,
        ev_ehp_pct: 1.5,
        ev_score: 5.0,
        hit_chance_pct: 35.0,
        cost_ex: Some(1.0),
        cost_div: Some(0.003),
        ev_per_exalt: Some(5.0),
        ..Default::default()
    }];
    let mkt = crate::http_api::calc::MarketCompSnapshot {
        fair_ex: 30.0,
        fast_ex: Some(25.0),
        high_ex: Some(40.0),
        confidence: "high".to_string(),
        listing_count: 6,
        trade_url: None,
    };
    let v_exalt = crate::http_api::calc::compute_buy_vs_craft_verdict(&craft, Some(&mkt), None, 300.0);
    assert_eq!(
        v_exalt["brickWarning"], false,
        "Safe additive Exalt slam must NOT inherit Whittling brickWarning! got {v_exalt}"
    );
    assert_eq!(v_exalt["verdict"], "CRAFT", "Safe +EV Exalt slam must remain CRAFT, got {v_exalt}");

    craft.actions = vec![crate::pob_engine::CraftActionEv {
        id: "essence_haste".to_string(),
        name: "Greater Essence of Haste".to_string(),
        category: "essence".to_string(),
        currency_items: vec!["Greater Essence of Haste".to_string()],
        ev_dps_pct: 2.0,
        ev_ehp_pct: 0.0,
        ev_score: 0.8,
        hit_chance_pct: 0.0,
        pool_size: 1,
        cost_ex: Some(3.0),
        cost_div: Some(0.01),
        ev_per_exalt: Some(0.267),
        ..Default::default()
    }];
    let v_ess = crate::http_api::calc::compute_buy_vs_craft_verdict(&craft, Some(&mkt), None, 300.0);
    assert_eq!(
        v_ess["expectedAttempts"].as_f64(),
        Some(1.0),
        "Deterministic 1-shot Essence must NEVER blow up to 200 attempts! got {v_ess}"
    );
}

#[tokio::test]
async fn v850_bonuses_batch_gear_pob_nodes_and_hud_isolation() {
    let tmp = std::env::temp_dir().join(format!(
        "omen-v850-http-test-{}",
        Utc::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    std::fs::create_dir_all(&tmp).expect("mkdir");
    let engine = PoBEngineHandle::spawn(Some(tmp.join("no-bundle")));
    let rt: SharedRuntime = Arc::new(AppRuntime {
        paths: AppPaths {
            app_data_dir: tmp.clone(),
            resource_dir: tmp.clone(),
            poe2_docs_dir: tmp.clone(),
            build_planner_dir: tmp.clone(),
            ini_path: tmp.join("ini.ini"),
            overrides_path: tmp.join("ov.filter"),
            config_path: tmp.join("config.json"),
            state_path: tmp.join("state.json"),
        },
        client_log: RwLock::new(None),
        config: RwLock::new(AppConfig::default()),
        live: RwLock::new(LiveState::default()),
        hud: RwLock::new(HudState::default()),
        price_cache: RwLock::new(PriceCache::default()),
        pending_actions: Mutex::new(Vec::new()),
        browser_clip_queue: Mutex::new(Vec::new()),
        parser_ctx: Mutex::new(LogParserContext::default()),
        last_written_sig: Mutex::new(String::new()),
        regex_index: AtomicUsize::new(0),
        api_port: AtomicU16::new(8765),
        last_browser_hud_ms: AtomicI64::new(0),
        popup_item_raw: RwLock::new(None),
        active_whisper: RwLock::new(None),
        whisper_seq: AtomicU64::new(0),
        ctrl_d_in_flight: AtomicBool::new(false),
        last_ctrl_d_clip_seq: AtomicU32::new(0),
        node_names: once_cell::sync::OnceCell::new(),
        http_client: reqwest::Client::new(),
        pob_engine: engine.clone(),
        pob_config: RwLock::new(None),
        tree_atlas_cache: RwLock::new(None),
        last_scanned_skill_group: RwLock::new(None),
        fresh_skill_scan: AtomicBool::new(false),
        state_rev: AtomicU64::new(0),
        sweep_seq: AtomicU64::new(0),
        sweep_last_event: Mutex::new(None),
        sweep_recalc_pending: AtomicBool::new(false),
        sweep_last_capture_ms: AtomicU64::new(0),
        clipboard_pob_candidate: Mutex::new(None),
        whisper_queue: Mutex::new(Vec::new()),
        active_league_cache: RwLock::new(Some("Conquerors of Wraeclast".into())),
        oauth_pending_login: Mutex::new(None),
        pob_watcher: Mutex::new(crate::pob_watcher::PobWatcherState::new_custom_only()),
        clip_hash_reset_pending: AtomicBool::new(false),
        sweep_ring_toggle: AtomicBool::new(false),
        last_scanned_skill_sockets: AtomicU32::new(0),
        session_ledger: RwLock::new(crate::roi_tracker::SessionLedger::default()),
        active_guide: RwLock::new(None),
        macro_registry: crate::win32_bridge::new_dynamic_macro_registry(),
        macro_cooldowns: Mutex::new(chat_macros::MacroCooldownTracker::new()),
        last_f10_press_ms: AtomicI64::new(0),
        sweep_charm_cursor: AtomicUsize::new(0),
        sweep_jewel_cursor: AtomicUsize::new(0),
        lens_state: std::sync::Arc::new(crate::stash_lens::LensRuntimeState::new()),
    });
    let router = build_router(rt.clone());

    // 1. POST /api/bonuses: toggle, add, reset, preserving auto-checked bonuses on toggle, bumping stateRev
    {
        let mut lv = rt.live.write().unwrap();
        lv.auto_checked_bonuses = vec!["a1_beira".to_string()];
        lv.checked_bonuses = vec!["a1_beira".to_string()];
    }
    let rev0 = rt.current_state_rev();

    let b_tog_on = call_json(
        &router,
        Method::POST,
        "/api/bonuses",
        Some(json!({ "toggle": { "id": "a1_lute", "checked": true } })),
    )
    .await;
    assert_eq!(b_tog_on["ok"], true);
    let rev1 = b_tog_on["stateRev"].as_u64().unwrap();
    assert!(rev1 > rev0, "POST /api/bonuses toggle on must bump stateRev");
    let chk1 = b_tog_on["checkedBonuses"].as_array().unwrap();
    assert!(chk1.iter().any(|v| v == "a1_beira"), "Auto-checked a1_beira must be preserved on toggle");
    assert!(chk1.iter().any(|v| v == "a1_lute"));
    assert_eq!(rt.live.read().unwrap().auto_checked_bonuses, vec!["a1_beira".to_string()]);

    let b_tog_off = call_json(
        &router,
        Method::POST,
        "/api/bonuses",
        Some(json!({ "toggle": { "id": "a1_lute", "checked": false } })),
    )
    .await;
    assert_eq!(b_tog_off["ok"], true);
    let rev2 = b_tog_off["stateRev"].as_u64().unwrap();
    assert!(rev2 > rev1, "POST /api/bonuses toggle off must bump stateRev");
    let chk2 = b_tog_off["checkedBonuses"].as_array().unwrap();
    assert_eq!(chk2.len(), 1);
    assert_eq!(chk2[0], "a1_beira");
    assert_eq!(rt.live.read().unwrap().auto_checked_bonuses, vec!["a1_beira".to_string()]);

    let b_add = call_json(
        &router,
        Method::POST,
        "/api/bonuses",
        Some(json!({ "add": ["a2_kabala", "a1_beira", "a3_silverfist"] })),
    )
    .await;
    assert_eq!(b_add["ok"], true);
    let rev3 = b_add["stateRev"].as_u64().unwrap();
    assert!(rev3 > rev2, "POST /api/bonuses add must bump stateRev");
    let chk3 = b_add["checkedBonuses"].as_array().unwrap();
    assert_eq!(chk3.len(), 3, "add must deduplicate a1_beira: {b_add}");
    assert!(chk3.iter().any(|v| v == "a2_kabala"));
    assert!(chk3.iter().any(|v| v == "a3_silverfist"));

    let b_reset = call_json(
        &router,
        Method::POST,
        "/api/bonuses",
        Some(json!({ "reset": true })),
    )
    .await;
    assert_eq!(b_reset["ok"], true);
    let rev4 = b_reset["stateRev"].as_u64().unwrap();
    assert!(rev4 > rev3, "POST /api/bonuses reset must bump stateRev");
    assert!(b_reset["checkedBonuses"].as_array().unwrap().is_empty());
    assert!(rt.live.read().unwrap().checked_bonuses.is_empty());
    assert!(rt.live.read().unwrap().auto_checked_bonuses.is_empty());

    // 2. POST /api/gear/equip: atomic batch, rollback on invalid entry, clearAll preserving pob_import.equippedGearRaw,
    //    and single-slot clear still purging that slot from pob_import.equippedGearRaw!
    let imported_helm = "Item Class: Helmets\nRarity: Rare\nImported Crown\nHooded Mask\n--------\n+70 to maximum Life\n";
    let imported_boots = "Item Class: Boots\nRarity: Rare\nImported Greaves\nEmbossed Boots\n--------\n25% increased Movement Speed\n";
    {
        let mut lv = rt.live.write().unwrap();
        lv.pob_import = Some(json!({
            "ok": true,
            "className": "Mercenary",
            "nodes": ["50986", "55536"],
            "equippedGearRaw": {
                "Helm": imported_helm,
                "Boots": imported_boots
            }
        }));
    }

    let helm_raw = "Item Class: Helmets\nRarity: Rare\nBatch Visor\nHooded Mask\n--------\n+85 to maximum Life\n";
    let boots_raw = "Item Class: Boots\nRarity: Rare\nBatch Striders\nEmbossed Boots\n--------\n30% increased Movement Speed\n";
    let xbow_raw = "Item Class: Crossbows\nRarity: Rare\nBatch Repeater\nDyad Crossbow\n--------\nPhysical Damage: 50-100\n";
    let rev_before_batch = rt.current_state_rev();
    let eq_batch = call_json(
        &router,
        Method::POST,
        "/api/gear/equip",
        Some(json!({
            "batch": [
                { "slot": "Helm", "raw": helm_raw },
                { "slot": "Boots", "raw": boots_raw },
                { "slot": "Weapon", "raw": xbow_raw }
            ]
        })),
    )
    .await;
    assert_eq!(eq_batch["ok"], true, "batch equip failed: {eq_batch}");
    assert_eq!(eq_batch["count"], 3);
    assert_eq!(
        eq_batch["stateRev"].as_u64(),
        Some(rev_before_batch + 1),
        "Atomic batch must bump stateRev exactly once"
    );
    assert!(eq_batch["equippedGear"]["Helm"].is_object());
    assert!(eq_batch["equippedGear"]["Boots"].is_object());
    assert!(eq_batch["equippedGear"]["Weapon"].is_object());
    assert!(rt.live.read().unwrap().equipped_xbow.is_some());

    // Invalid item in batch rolls back atomically without bumping stateRev or leaving partial state!
    let rev_before_bad_batch = rt.current_state_rev();
    let gloves_raw = "Item Class: Gloves\nRarity: Rare\nRollback Mitts\nBolstered Mitts\n--------\n+50 to maximum Life\n";
    let eq_bad_batch = call_json(
        &router,
        Method::POST,
        "/api/gear/equip",
        Some(json!({
            "batch": [
                { "slot": "Gloves", "raw": gloves_raw },
                { "slot": "NotARealSlot999", "raw": gloves_raw }
            ]
        })),
    )
    .await;
    assert_eq!(eq_bad_batch["ok"], false);
    assert_eq!(rt.current_state_rev(), rev_before_bad_batch);
    assert!(!rt.live.read().unwrap().equipped_gear.contains_key("Gloves"));

    // clearAll: true clears equipped_gear & equipped_xbow while PRESERVING live.pob_import.equippedGearRaw!
    let eq_clr_all = call_json(
        &router,
        Method::POST,
        "/api/gear/equip",
        Some(json!({ "clearAll": true })),
    )
    .await;
    assert_eq!(eq_clr_all["ok"], true);
    assert_eq!(eq_clr_all["cleared"], true);
    assert!(eq_clr_all["stateRev"].as_u64().unwrap() > rev_before_bad_batch);
    {
        let lv = rt.live.read().unwrap();
        assert!(lv.equipped_gear.is_empty());
        assert!(lv.equipped_xbow.is_none());
        let raw_map = lv.pob_import.as_ref().unwrap()["equippedGearRaw"]
            .as_object()
            .unwrap();
        assert!(
            raw_map.contains_key("Helm") && raw_map.contains_key("Boots"),
            "clearAll MUST preserve pob_import.equippedGearRaw! got {raw_map:?}"
        );
    }

    // Single-slot clear STILL purges that slot from pob_import.equippedGearRaw!
    let eq_clr_helm = call_json(
        &router,
        Method::POST,
        "/api/gear/equip",
        Some(json!({ "slot": "Helm", "raw": "" })),
    )
    .await;
    assert_eq!(eq_clr_helm["ok"], true);
    assert_eq!(eq_clr_helm["slot"], "Helm");
    assert_eq!(eq_clr_helm["cleared"], true);
    {
        let lv = rt.live.read().unwrap();
        let raw_map = lv.pob_import.as_ref().unwrap()["equippedGearRaw"]
            .as_object()
            .unwrap();
        assert!(!raw_map.contains_key("Helm"), "Single-slot clear must purge Helm from pob_import.equippedGearRaw");
        assert!(raw_map.contains_key("Boots"), "Single-slot clear must keep unrelated Boots in pob_import.equippedGearRaw");
    }

    // 3. POST /api/pob-import/nodes supports ascAllocatedCount (both with nodes and standalone, clamping negatives)
    let nodes_res = call_json(
        &router,
        Method::POST,
        "/api/pob-import/nodes",
        Some(json!({ "nodes": ["50986", "55536", "12345"], "ascAllocatedCount": 6 })),
    )
    .await;
    assert_eq!(nodes_res["ok"], true);
    assert_eq!(nodes_res["nodeCount"], 3);
    assert_eq!(nodes_res["ascAllocatedCount"], 6);
    assert_eq!(rt.live.read().unwrap().character.asc_allocated_count, 6);
    assert_eq!(rt.live.read().unwrap().character.allocated_node_ids.len(), 3);

    // Standalone ascAllocatedCount update preserves existing nodes
    let asc_only = call_json(
        &router,
        Method::POST,
        "/api/pob-import/nodes",
        Some(json!({ "ascAllocatedCount": 8 })),
    )
    .await;
    assert_eq!(asc_only["ok"], true);
    assert_eq!(asc_only["nodeCount"], 3);
    assert_eq!(asc_only["ascAllocatedCount"], 8);
    assert_eq!(rt.live.read().unwrap().character.allocated_node_ids.len(), 3);
    assert_eq!(rt.live.read().unwrap().character.asc_allocated_count, 8);

    // Negative ascAllocatedCount clamps cleanly to 0
    let asc_neg = call_json(
        &router,
        Method::POST,
        "/api/pob-import/nodes",
        Some(json!({ "ascAllocatedCount": -4 })),
    )
    .await;
    assert_eq!(asc_neg["ok"], true);
    assert_eq!(asc_neg["ascAllocatedCount"], 0);
    assert_eq!(rt.live.read().unwrap().character.asc_allocated_count, 0);

    // 4. POST /api/hud MUST NOT clobber checked_bonuses, equipped_gear, equipped_xbow, allocated_node_ids, or pob_import.nodes
    let _ = call_json(
        &router,
        Method::POST,
        "/api/bonuses",
        Some(json!({ "add": ["a1_beira", "a1_freythorn"] })),
    )
    .await;
    let _ = call_json(
        &router,
        Method::POST,
        "/api/gear/equip",
        Some(json!({ "raw": xbow_raw })),
    )
    .await;
    let fresh_rev = rt.current_state_rev();
    let hud_res = call_json(
        &router,
        Method::POST,
        "/api/hud",
        Some(json!({
            "baseStateRev": fresh_rev,
            "zone": "Ogham Manor",
            "stepLabel": "Act 1 Boss",
            "gearSummary": { "equippedCount": 1 },
            "checkedBonuses": [],
            "equippedGear": {},
            "equippedXbow": null,
            "allocatedNodeIds": ["99999"],
            "pobImportNodes": ["99999"]
        })),
    )
    .await;
    assert_eq!(hud_res["ok"], true);
    assert_eq!(hud_res["staleRejected"], false);
    assert_eq!(rt.hud.read().unwrap().zone, "Ogham Manor");
    assert_eq!(rt.hud.read().unwrap().step_label, "Act 1 Boss");
    {
        let lv = rt.live.read().unwrap();
        assert_eq!(lv.gear_summary.as_ref().unwrap()["equippedCount"], 1);
        assert_eq!(lv.checked_bonuses, vec!["a1_beira".to_string(), "a1_freythorn".to_string()]);
        assert!(lv.equipped_gear.contains_key("Weapon"));
        assert!(lv.equipped_xbow.is_some());
        assert_eq!(lv.character.allocated_node_ids, vec!["50986".to_string(), "55536".to_string(), "12345".to_string()]);
        assert_eq!(
            lv.pob_import.as_ref().unwrap()["nodes"].as_array().unwrap().len(),
            3,
            "POST /api/hud must NOT clobber pob_import.nodes"
        );
    }

    // Stale baseStateRev on POST /api/hud is still rejected
    let stale_hud = call_json(
        &router,
        Method::POST,
        "/api/hud",
        Some(json!({
            "baseStateRev": fresh_rev.saturating_sub(1),
            "gearSummary": { "equippedCount": 99 }
        })),
    )
    .await;
    assert_eq!(stale_hud["staleRejected"], true);
    assert_eq!(rt.live.read().unwrap().gear_summary.as_ref().unwrap()["equippedCount"], 1);

    engine.shutdown();
    let _ = std::fs::remove_dir_all(&tmp);
}
