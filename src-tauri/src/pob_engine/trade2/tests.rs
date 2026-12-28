use super::matching::should_prefer_local;
use super::*;
use crate::pob_engine::live_sync::build_character_input_from_live;
use crate::pob_engine::types::*;
use crate::pob_engine::worker::PoBEngineHandle;
use crate::state::LiveState;
use serde_json::json;
use std::time::Duration;

#[test]
fn gate4_regression_c2_c3_c4_m1_m2_m3_m4() {
    let catalog = Trade2StatCatalog::global();
    assert!(catalog.total_entries >= 9000);

    // C2 + M3: Placeholder-aligned scalar extraction & fixed-digit disambiguation!
    let tricky_item = PobParsedItemInfo {
        name: "Hand of Wisdom and Action".into(),
        title: "Hand of Wisdom and Action".into(),
        base_name: "Furtive Wraps".into(),
        rarity: "UNIQUE".into(),
        item_type: "Gloves".into(),
        sub_type: String::new(),
        item_level: 80,
        quality: 0,
        corrupted: false,
        sockets: 0,
        runes: Vec::new(),
        requirements: Default::default(),
        weapon: None,
        armour: None,
        mod_lines: vec![
            // Fixed-digit per-10 Dex vs per-20 Dex (C2 + M3)
            PobParsedModLine {
                line: "3% increased Attack Speed per 20 Dexterity".into(),
                category: "explicit".into(),
                parsed: true,
                ..Default::default()
            },
            // `# to #` + trailing `per 20 Intelligence` (C2)
            PobParsedModLine {
                line: "Adds 1 to 10 Lightning Damage to Attacks per 20 Intelligence".into(),
                category: "explicit".into(),
                parsed: true,
                ..Default::default()
            },
            // Zero-placeholder stat with embedded number 60 (C2: must return value = None!)
            PobParsedModLine {
                line: "When you kill a Rare monster, you gain its Modifiers for 60 seconds".into(),
                category: "explicit".into(),
                parsed: true,
                ..Default::default()
            },
            // Inverse `reduced` stat -> matches `increased` with negated `max` bound (C4!)
            PobParsedModLine {
                line: "20% reduced Attribute Requirements".into(),
                category: "explicit".into(),
                parsed: true,
                ..Default::default()
            },
            // Plural Charm Slots (C4!)
            PobParsedModLine {
                line: "Has 2 Charm Slots".into(),
                category: "implicit".into(),
                parsed: true,
                ..Default::default()
            },
            // Singular "an additional Arrow" (C4!)
            PobParsedModLine {
                line: "Bow Attacks fire an additional Arrow".into(),
                category: "explicit".into(),
                parsed: true,
                ..Default::default()
            },
            // Negative resist relaxation (C4: -10% -> relaxed -12%, not -10%!)
            PobParsedModLine {
                line: "-10% to all Elemental Resistances".into(),
                category: "explicit".into(),
                parsed: true,
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let matched = match_item_mods_to_trade2(&tricky_item);
    for m in &matched {
        println!("  Gate4 matched: id={} text='{}' val={:?} inv={} min={:?}/{:?} max={:?}/{:?}", m.stat_id, m.trade_text, m.value, m.inverted, m.min_exact, m.min_relaxed, m.max_exact, m.max_relaxed);
    }

    // Verify per-20 Dex picked `per 20 Dexterity` (NOT per 10!) with value 3.0 (NOT (3+20)/2=11.5!)
    let dex_mod = matched.iter().find(|m| m.raw_line.contains("per 20 Dexterity")).expect("per 20 Dexterity must match");
    assert!(dex_mod.trade_text.contains("per 20 Dexterity"), "M3: must disambiguate per 20 vs per 10 Dexterity (got {})", dex_mod.trade_text);
    assert_eq!(dex_mod.value, Some(3.0), "C2: scalar must be 3.0, not average of 3 and 20!");

    // Verify `# to # ... per 20 Intelligence` gets midpoint (1+10)/2 = 5.5!
    let int_mod = matched.iter().find(|m| m.raw_line.contains("per 20 Intelligence")).expect("per 20 Int must match");
    assert_eq!(int_mod.value, Some(5.5), "C2: midpoint of 1 to 10 must be 5.5!");

    // Verify zero-placeholder Headhunter line has value == None!
    let hh_mod = matched.iter().find(|m| m.raw_line.contains("60 seconds")).expect("Headhunter mod must match");
    assert_eq!(hh_mod.value, None, "C2: 0-placeholder stat must NOT extract bogus value 60!");

    // Verify inverse `20% reduced Attribute Requirements` -> inverted=true, bound_is_max=true, max_exact=-20, max_relaxed=-17!
    let inv_mod = matched.iter().find(|m| m.raw_line.contains("Attribute Requirements")).expect("C4: reduced Attribute Requirements must match via antonym swap");
    assert!(inv_mod.inverted && inv_mod.bound_is_max);
    assert_eq!(inv_mod.max_exact, Some(-20.0));
    assert_eq!(inv_mod.max_relaxed, Some(-17.0));

    // Verify plural `Has 2 Charm Slots` and singular `an additional Arrow`!
    let charm_mod = matched.iter().find(|m| m.raw_line.contains("Charm Slots")).expect("C4: Has 2 Charm Slots must match");
    assert_eq!(charm_mod.value, Some(2.0));
    let arrow_mod = matched.iter().find(|m| m.raw_line.contains("an additional Arrow")).expect("C4: an additional Arrow must match");
    assert_eq!(arrow_mod.value, Some(1.0));

    // Verify negative resist relaxation (-10 -> -12)!
    let neg_res = matched.iter().find(|m| m.raw_line.contains("-10%")).expect("-10% all res must match");
    assert_eq!(neg_res.min_exact, Some(-10.0));
    assert_eq!(neg_res.min_relaxed, Some(-12.0));

    // C3: Unique item price-check query MUST include `name` + `type` and `rarity: unique` (NOT `nonunique`!)
    let uq = build_rare_price_check_query(&tricky_item, &[], None, "Conquerors of Wraeclast", false);
    assert_eq!(uq.query_json["query"]["name"], json!("Hand of Wisdom and Action"));
    assert_eq!(uq.query_json["query"]["type"], json!("Furtive Wraps"));
    assert_eq!(uq.query_json["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"], json!("unique"));

    // M2: Unlabeled local weapon Crit (`stat_2375316951`) vs global Crit (`stat_587431675`)!
    let crit_weapon = PobParsedItemInfo {
        name: "Crit Xbow".into(),
        title: "Crit Xbow".into(),
        base_name: "Bombard Crossbow".into(),
        rarity: "RARE".into(),
        item_type: "Crossbow".into(),
        item_level: 75,
        weapon: Some(PobParsedWeaponInfo {
            total_dps: 400.0,
            phys_dps: 400.0,
            ele_dps: 0.0,
            chaos_dps: 0.0,
            attack_rate: 1.6,
            crit_chance: 6.5,
        }),
        mod_lines: vec![PobParsedModLine {
            line: "25% increased Critical Hit Chance".into(),
            category: "explicit".into(),
            parsed: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    let cw_matched = match_item_mods_to_trade2(&crit_weapon);
    assert_eq!(
        cw_matched[0].stat_id, "explicit.stat_2375316951",
        "M2: Weapon Critical Hit Chance must match local stat_2375316951!"
    );

    // Pass 2: Equipment filter defaults + Pseudo stat combiners + equipment_filters JSON emission!
    let eq_defs = build_equipment_filter_defaults(&crit_weapon);
    assert!(eq_defs.iter().any(|d| d.key == "dps" && d.min_exact == 400.0 && d.min_relaxed == 340.0));
    assert!(eq_defs.iter().any(|d| d.key == "aps" && (d.value - 1.6).abs() < 0.01));
    assert!(eq_defs.iter().any(|d| d.key == "crit" && (d.value - 6.5).abs() < 0.01));

    let eq_filters = Trade2EquipmentFilters {
        dps: Some(Trade2MinMax { min: Some(340.0), max: None }),
        aps: Some(Trade2MinMax { min: Some(1.4), max: None }),
        ..Default::default()
    };
    let eq_q = build_rare_price_check_query(&crit_weapon, &[], Some(&eq_filters), "Conquerors of Wraeclast", false);
    assert_eq!(eq_q.query_json["query"]["filters"]["equipment_filters"]["filters"]["dps"]["min"], json!(340.0));
    assert_eq!(eq_q.query_json["query"]["filters"]["equipment_filters"]["filters"]["aps"]["min"], json!(1.4));
    assert_eq!(eq_q.filter_count, 2);

    let pseudo_ring = PobParsedItemInfo {
        name: "Tri-Res Band".into(),
        title: "Tri-Res Band".into(),
        base_name: "Prismatic Ring".into(),
        rarity: "RARE".into(),
        item_type: "Ring".into(),
        item_level: 72,
        mod_lines: vec![
            PobParsedModLine { line: "+10% to all Elemental Resistances".into(), category: "implicit".into(), parsed: true, ..Default::default() },
            PobParsedModLine { line: "+32% to Fire Resistance".into(), category: "explicit".into(), parsed: true, ..Default::default() },
            PobParsedModLine { line: "+28% to Cold and Lightning Resistances".into(), category: "explicit".into(), parsed: true, ..Default::default() },
            PobParsedModLine { line: "+19% to Chaos Resistance".into(), category: "explicit".into(), parsed: true, ..Default::default() },
            PobParsedModLine { line: "+65 to maximum Life".into(), category: "explicit".into(), parsed: true, ..Default::default() },
            PobParsedModLine { line: "+25 to Strength".into(), category: "explicit".into(), parsed: true, ..Default::default() },
            PobParsedModLine { line: "+20 to Dexterity".into(), category: "explicit".into(), parsed: true, ..Default::default() },
            // Rune line must NOT inflate pseudo totals!
            PobParsedModLine { line: "+12% to Fire Resistance".into(), category: "rune".into(), parsed: true, ..Default::default() },
        ],
        ..Default::default()
    };
    let pseudos = build_pseudo_mods_for_item(&pseudo_ring);
    let p_ele = pseudos.iter().find(|p| p.stat_id == "pseudo.pseudo_total_elemental_resistance").expect("pseudo ele res");
    // 10*3 + 32 + 28*2 = 118%
    assert_eq!(p_ele.value, Some(118.0));
    let p_res = pseudos.iter().find(|p| p.stat_id == "pseudo.pseudo_total_resistance").expect("pseudo total res");
    assert_eq!(p_res.value, Some(137.0));
    let p_life = pseudos.iter().find(|p| p.stat_id == "pseudo.pseudo_total_life").expect("pseudo total life");
    // 65 + 25*2 = 115
    assert_eq!(p_life.value, Some(115.0));
    let p_attr = pseudos.iter().find(|p| p.stat_id == "pseudo.pseudo_total_attributes").expect("pseudo total attrs");
    assert_eq!(p_attr.value, Some(45.0));
}

#[test]
fn pass4_trade2_catalog_mod_matcher_and_overcap_zero_weight_validation() {
    let catalog = Trade2StatCatalog::global();
    assert!(catalog.total_entries >= 9000);

    let handle = PoBEngineHandle::spawn(None);
    handle
        .wait_until_ready(Duration::from_secs(30))
        .expect("PoB2 engine must boot");

    // 1. Overcap Fire Res (75%+30 overcap) -> 0 weight; Uncapped Cold (-60%) -> HIGH weight;
    //    AND mirror-tier Crossbow vs Empty Ring 1 -> Empty Ring MUST beat mirror Crossbow (C1 fix!)!
    let mut live = LiveState::default();
    live.character.name = "MirrorXbowTester".into();
    live.character.class = "Gemling Legionnaire".into();
    live.character.level = 70;
    live.location.area_code = "Map_T5".into();
    live.location.area_level = Some(70);
    live.achievements_seen = vec!["FRAct6Complete".into()];
    live.custom_skills = Some(vec![PobSkillGroupInput {
        label: "Rapid Shot".into(),
        role: "clear".into(),
        enabled: true,
        include_in_full_dps: true,
        weapon_set: 0,
        gems: vec![PobGemInput {
            name: "Rapid Shot".into(),
            game_id: None,
            level: 17,
            quality: 0,
            enabled: true,
            count: 1,
            ..Default::default()
        }],
    }]);
    live.equipped_gear.insert(
        "Weapon".into(),
        json!({ "raw": "Item Class: Crossbows\nRarity: Rare\nMirror Doom\nBombard Crossbow\n--------\nItem Level: 84\n--------\n40% increased Physical Damage (rune)\n--------\n179% increased Physical Damage\nAdds 45 to 90 Physical Damage\nAdds 30 to 120 Lightning Damage\n25% increased Attack Speed\n+6 to Level of all Projectile Skills" }),
    );
    live.equipped_gear.insert(
        "BodyArmour".into(),
        json!({ "raw": "Item Class: Body Armours\nRarity: Rare\nFire Wall\nWaxed Jacket\n--------\nItem Level: 70\n--------\n+90 to maximum Life\n+45% to Fire Resistance\n+45% to Lightning Resistance" }),
    );
    live.equipped_gear.insert(
        "Helmet".into(),
        json!({ "raw": "Item Class: Helmets\nRarity: Rare\nFire Crown\nHooded Mask\n--------\nItem Level: 70\n--------\n+80 to maximum Life\n+45% to Fire Resistance\n+45% to Lightning Resistance" }),
    );
    live.equipped_gear.insert(
        "Boots".into(),
        json!({ "raw": "Item Class: Boots\nRarity: Rare\nFire Steps\nEmbossed Boots\n--------\nItem Level: 70\n--------\n25% increased Movement Speed\n+45% to Fire Resistance\n+45% to Lightning Resistance" }),
    );
    live.equipped_gear.insert(
        "Belt".into(),
        json!({ "raw": "Item Class: Belts\nRarity: Rare\nFire Sash\nLinen Belt\n--------\nItem Level: 70\n--------\n+70 to maximum Life\n+45% to Fire Resistance\n+30% to Lightning Resistance" }),
    );

    let input = build_character_input_from_live(&live, None, None);
    let sheet = handle
        .sync_character(input, true, Duration::from_secs(15))
        .expect("sync must succeed");
    assert_eq!(sheet.metrics.fire_res, 75);
    assert!(sheet.metrics.fire_res_over_cap >= 30);
    assert_eq!(sheet.metrics.cold_res, -60);

    let ring_w = handle
        .compute_slot_weights(
            PobSlotWeightsRequest {
                slot_name: "Ring 1".to_string(),
                mode: "survival".to_string(),
                item_category: None,
                max_mods: Some(60),
                jewel_base: None,
            },
            Duration::from_secs(20),
        )
        .expect("Ring 1 survival weights must succeed");

    assert!(
        ring_w
            .weights
            .iter()
            .any(|w| w.stat_id == "explicit.stat_4220027924" && w.total_gain_pct > 20.0),
        "Uncapped -60% Cold Res MUST have high weight"
    );
    assert!(
        !ring_w.weights.iter().any(|w| w.stat_id == "explicit.stat_3372524247"),
        "Overcapped Fire Res MUST have 0 weight"
    );

    // Verify M4: Exalted Equivalent omits "option" when max_price_currency is None!
    let w_query = build_weighted_upgrade_query(
        &ring_w,
        "Conquerors of Wraeclast",
        &Trade2QueryOptions {
            max_level: Some(70),
            max_price: Some(50),
            max_price_currency: None,
            status: Some("securable".into()),
            min_weight: None,
            non_unique_only: true,
            ..Default::default()
        },
    );
    assert!(w_query.complexity_used <= 200);
    assert_eq!(w_query.query_json["sort"]["statgroup.0"], json!("desc"));
    assert!(
        w_query.query_json["query"]["filters"]["trade_filters"]["filters"]["price"]
            .get("option")
            .is_none(),
        "M4: max_price_currency: None must omit option for Exalted Orb Equivalent!"
    );

    // C1 verification: With a mirror-tier Crossbow and EMPTY Ring 1/2/Gloves/Amulet,
    // Weapon 1 MUST NOT steal #1 priority over empty slots!
    let advisor = compute_slot_priority_advisor(
        &handle,
        &sheet,
        "Conquerors of Wraeclast",
        "balanced",
        Some(50),
    )
    .expect("slot priority advisor must succeed");
    println!(
        "C1 Mirror Crossbow vs Empty Slots Advisor ({} ms): {:?}",
        advisor.calc_ms,
        advisor
            .slots
            .iter()
            .map(|s| (s.rank, &s.slot_name, s.headroom_score, &s.equipped_name))
            .collect::<Vec<_>>()
    );
    assert_ne!(
        advisor.slots[0].slot_name, "Weapon 1",
        "C1: Mirror-tier Crossbow MUST NOT rank #1 ahead of empty Ring/Gloves/Amulet slots!"
    );

    // C6 verification: Bow with EMPTY Weapon 2 MUST probe Quiver (NOT falsely report Weapon 2 blocked!)
    let mut bow_live = live.clone();
    bow_live.equipped_gear.insert(
        "Weapon".into(),
        json!({ "raw": "Item Class: Bows\nRarity: Rare\nWind Bow\nShortbow\n--------\nItem Level: 70\n--------\n100% increased Physical Damage" }),
    );
    let bow_input = build_character_input_from_live(&bow_live, None, None);
    handle
        .sync_character(bow_input, true, Duration::from_secs(15))
        .expect("Bow sync must succeed");
    let quiver_w = handle
        .compute_slot_weights(
            PobSlotWeightsRequest {
                slot_name: "Weapon 2".to_string(),
                mode: "balanced".to_string(),
                item_category: None,
                max_mods: Some(25),
                jewel_base: None,
            },
            Duration::from_secs(20),
        )
        .expect("C6: Empty Weapon 2 on Bow build must probe Quiver cleanly!");
    println!(
        "C6 Bow Empty Weapon 2 probe: cat={} api={} tested={} weights={} err={:?}",
        quiver_w.item_category,
        quiver_w.trade_api_category,
        quiver_w.tested_mods,
        quiver_w.weights.len(),
        quiver_w.error
    );
    assert!(quiver_w.error.is_none());
    assert_eq!(quiver_w.item_category, "Quiver");
    assert_eq!(quiver_w.trade_api_category, "armour.quiver");

    handle.shutdown();
}

#[test]
fn v708_more_spell_damage_slot_disambiguation_and_dead_mod_guard() {
    let catalog = Trade2StatCatalog::global();
    assert!(catalog.total_entries >= 9000);

    let mk_caster = |item_type: &str, base: &str, mods: Vec<(&str, &str, bool, bool, bool)>| PobParsedItemInfo {
        name: format!("Test {item_type}"),
        title: format!("Test {item_type}"),
        base_name: base.into(),
        rarity: "RARE".into(),
        item_type: item_type.into(),
        item_level: 78,
        mod_lines: mods
            .into_iter()
            .map(|(line, cat, frac, craft, desc)| PobParsedModLine {
                line: line.into(),
                category: cat.into(),
                fractured: frac,
                crafted: craft,
                desecrated: desc,
                parsed: true,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };

    // 1. Wand -> explicit.stat_586295982 (NOT Staff stat_2886964002!)
    let wand = mk_caster(
        "Wand",
        "Attuned Wand",
        vec![
            ("48% more Spell Damage", "explicit", false, false, false),
            ("Gain 24% of Damage as Extra Cold Damage", "explicit", false, false, false),
            ("+3 to Level of all Cold Spell Skills", "explicit", false, false, false),
            ("22% increased Cast Speed", "explicit", false, false, false),
        ],
    );
    let wm = match_item_mods_to_trade2(&wand);
    let wand_more = wm
        .iter()
        .find(|m| m.raw_line == "48% more Spell Damage")
        .expect("Wand more Spell Damage must match");
    assert_eq!(
        wand_more.stat_id, "explicit.stat_586295982",
        "Wand must map #% more Spell Damage to stat_586295982!"
    );
    assert_eq!(wand_more.value, Some(48.0));
    assert!(wand_more.default_checked, "#% more Spell Damage must default-check!");
    let wand_extra = wm
        .iter()
        .find(|m| m.raw_line.contains("as Extra Cold Damage"))
        .expect("Gain as Extra Cold must match");
    assert!(wand_extra.default_checked, "Gain as Extra Damage must default-check!");

    // Fractured & Desecrated variants on Wand also resolve to stat_586295982
    let wand_frac = mk_caster(
        "Wand",
        "Attuned Wand",
        vec![
            ("48% more Spell Damage", "explicit", true, false, false),
            ("24% more Spell Damage", "explicit", false, false, true),
        ],
    );
    let wfm = match_item_mods_to_trade2(&wand_frac);
    assert_eq!(wfm[0].stat_id, "fractured.stat_586295982");
    assert_eq!(wfm[1].stat_id, "desecrated.stat_586295982");

    // 2. Staff -> explicit.stat_2886964002 (and fractured.stat_2886964002)
    let staff = mk_caster(
        "Staff",
        "Chiming Staff",
        vec![
            ("82% more Spell Damage", "explicit", false, false, false),
            ("35% more Spell Damage", "explicit", true, false, false),
        ],
    );
    let sm = match_item_mods_to_trade2(&staff);
    assert_eq!(
        sm[0].stat_id, "explicit.stat_2886964002",
        "Staff must map #% more Spell Damage to stat_2886964002!"
    );
    assert_eq!(sm[0].value, Some(82.0));
    assert!(sm[0].default_checked);
    assert_eq!(sm[1].stat_id, "fractured.stat_2886964002");

    // 3. Focus -> explicit.stat_3217704906 (and crafted.stat_3217704906)
    let focus = mk_caster(
        "Focus",
        "Attuned Focus",
        vec![
            ("18% more Spell Damage", "explicit", false, false, false),
            ("15% more Spell Damage", "explicit", false, true, false),
            ("+1 to Level of all Spell Skills", "explicit", false, false, false),
        ],
    );
    let fm = match_item_mods_to_trade2(&focus);
    assert_eq!(
        fm[0].stat_id, "explicit.stat_3217704906",
        "Focus must map #% more Spell Damage to stat_3217704906!"
    );
    assert_eq!(fm[0].value, Some(18.0));
    assert!(fm[0].default_checked);
    assert_eq!(fm[1].stat_id, "crafted.stat_3217704906");

    // 4. Dead 1.0 mod & cross-slot guard in weighted + public count queries
    assert!(is_invalid_1_0_explicit_mod_for_category("weapon.wand", "explicit.stat_2974417149"));
    assert!(is_invalid_1_0_explicit_mod_for_category("weapon.wand", "explicit.stat_2886964002"));
    assert!(is_invalid_1_0_explicit_mod_for_category("weapon.wand", "explicit.stat_3217704906"));
    assert!(!is_invalid_1_0_explicit_mod_for_category("weapon.wand", "explicit.stat_586295982"));
    assert!(!is_invalid_1_0_explicit_mod_for_category("weapon.wand", "rune.stat_2974417149"));
    assert!(!is_invalid_1_0_explicit_mod_for_category("weapon.wand", "enchant.stat_2974417149"));
    assert!(is_invalid_1_0_explicit_mod_for_category("accessory.ring", "explicit.stat_3489782002"));
    assert!(!is_invalid_1_0_explicit_mod_for_category("accessory.amulet", "explicit.stat_3489782002"));

    let mk_w = |id: &str, text: &str, gain: f64| PobStatWeight {
        stat_id: id.into(),
        text: text.into(),
        test_val: 30.0,
        total_gain_pct: gain,
        weight_per_point: gain / 3.0,
        dps_pct: gain,
        ehp_pct: 0.0,
        worst_max_hit_pct: 0.0,
    };
    let dirty_wand_weights = PobSlotWeightsResult {
        slot_name: "Weapon 1".into(),
        item_category: "Wand".into(),
        trade_api_category: "weapon.wand".into(),
        mode: "dps".into(),
        tested_mods: 5,
        equipped_name: "Test Wand".into(),
        blank_delta_dps_pct: -20.0,
        blank_delta_ehp_pct: 0.0,
        equipped_over_blank_dps_pct: 25.0,
        equipped_over_blank_ehp_pct: 0.0,
        equipped_over_blank_max_hit_pct: 0.0,
        slot_free_str: None,
        slot_free_dex: None,
        slot_free_int: None,
        recommended_jewel_base: None,
        weights: vec![
            mk_w("explicit.stat_2974417149", "#% increased Spell Damage", 45.0),
            mk_w("explicit.stat_2886964002", "#% more Spell Damage", 40.0),
            mk_w("explicit.stat_3217704906", "#% more Spell Damage", 35.0),
            mk_w("explicit.stat_586295982", "#% more Spell Damage", 30.0),
            mk_w("explicit.stat_2891184298", "#% increased Cast Speed", 20.0),
        ],
        calc_ms: 10,
        cached: false,
        error: None,
        ..Default::default()
    };
    let opts = Trade2QueryOptions::default();
    let pub_q = build_public_market_upgrade_query(&dirty_wand_weights, "Conquerors of Wraeclast", &opts);
    let pub_ids: Vec<&str> = pub_q.query_json["query"]["stats"][0]["filters"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|f| f["id"].as_str())
        .collect();
    assert_eq!(pub_ids, vec!["explicit.stat_586295982", "explicit.stat_2891184298"]);
    let w_q = build_weighted_upgrade_query(&dirty_wand_weights, "Conquerors of Wraeclast", &opts);
    let w_ids: Vec<&str> = w_q.query_json["query"]["stats"][0]["filters"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|f| f["id"].as_str())
        .collect();
    assert_eq!(w_ids, vec!["explicit.stat_586295982", "explicit.stat_2891184298"]);
}

#[test]
fn v708_live_pob2_caster_wand_staff_focus_ring_1_0_weights() {
    let handle = PoBEngineHandle::spawn(None);
    handle
        .wait_until_ready(Duration::from_secs(30))
        .expect("PoB2 engine must boot");

    let mut live = LiveState::default();
    live.character.name = "FrostMage10Tester".into();
    live.character.class = "Stormweaver".into();
    live.character.level = 65;
    live.location.area_code = "Map_T1".into();
    live.location.area_level = Some(65);
    live.achievements_seen = vec!["FRAct6Complete".into()];
    live.custom_skills = Some(vec![PobSkillGroupInput {
        label: "Spark".into(),
        role: "clear".into(),
        enabled: true,
        include_in_full_dps: true,
        weapon_set: 0,
        gems: vec![PobGemInput {
            name: "Spark".into(),
            game_id: None,
            level: 16,
            quality: 0,
            enabled: true,
            count: 1,
            ..Default::default()
        }],
    }]);
    live.equipped_gear.insert(
        "Weapon".into(),
        json!({ "raw": "Item Class: Wands\nRarity: Rare\nStarter Twig\nAttuned Wand\n--------\nItem Level: 50\n--------\n25% more Spell Damage\n10% increased Cast Speed" }),
    );
    live.equipped_gear.insert(
        "Weapon2".into(),
        json!({ "raw": "Item Class: Foci\nRarity: Rare\nStarter Focus\nTwig Focus\n--------\nItem Level: 50\n--------\n12% more Spell Damage\n+15% to Fire Resistance" }),
    );

    let input = build_character_input_from_live(&live, None, None);
    handle
        .sync_character(input, true, Duration::from_secs(15))
        .expect("Caster sync must succeed");

    // 1. Wand (max_mods=36 like Slot Priority Advisor!) MUST include stat_586295982 and ZERO dead/cross-slot mods
    let wand_w = handle
        .compute_slot_weights(
            PobSlotWeightsRequest {
                slot_name: "Weapon 1".into(),
                mode: "dps".into(),
                item_category: None,
                max_mods: Some(36),
                jewel_base: None,
            },
            Duration::from_secs(20),
        )
        .expect("Wand weights must succeed");
    assert!(wand_w.error.is_none());
    assert_eq!(wand_w.trade_api_category, "weapon.wand");
    assert!(
        wand_w.weights.iter().any(|w| w.stat_id == "explicit.stat_586295982" && w.total_gain_pct > 5.0),
        "Wand MUST test & rank explicit.stat_586295982 (#% more Spell Damage), got: {:?}",
        wand_w.weights.iter().take(10).map(|w| (&w.stat_id, &w.text, w.total_gain_pct)).collect::<Vec<_>>()
    );
    for forbidden in [
        "explicit.stat_2974417149", // legacy % increased Spell Damage (weight=0)
        "explicit.stat_2886964002", // Staff more Spell Damage
        "explicit.stat_3217704906", // Focus more Spell Damage
        "explicit.stat_3141070085", // Bloodmarked % increased Elemental Damage
    ] {
        assert!(
            !wand_w.weights.iter().any(|w| w.stat_id == forbidden),
            "Wand weights must NOT contain dead/non-natural/cross-slot {forbidden}"
        );
    }

    // 2. Staff override (max_mods=36) MUST include stat_2886964002 and ZERO dead/cross-slot mods
    let staff_w = handle
        .compute_slot_weights(
            PobSlotWeightsRequest {
                slot_name: "Weapon 1".into(),
                mode: "dps".into(),
                item_category: Some("Staff".into()),
                max_mods: Some(36),
                jewel_base: None,
            },
            Duration::from_secs(20),
        )
        .expect("Staff weights must succeed");
    assert!(staff_w.error.is_none());
    assert_eq!(staff_w.trade_api_category, "weapon.staff");
    assert!(
        staff_w.weights.iter().any(|w| w.stat_id == "explicit.stat_2886964002" && w.total_gain_pct > 5.0),
        "Staff MUST test & rank explicit.stat_2886964002 (#% more Spell Damage), got: {:?}",
        staff_w.weights.iter().take(10).map(|w| (&w.stat_id, &w.text, w.total_gain_pct)).collect::<Vec<_>>()
    );
    for forbidden in [
        "explicit.stat_2974417149",
        "explicit.stat_586295982",
        "explicit.stat_3217704906",
        "explicit.stat_2473828449",
    ] {
        assert!(
            !staff_w.weights.iter().any(|w| w.stat_id == forbidden),
            "Staff weights must NOT contain dead/non-natural/cross-slot {forbidden}"
        );
    }

    // 3. Focus (max_mods=36) MUST include stat_3217704906 AND cap +Spell Skills test_val at +1 (natural cap!)
    let focus_w = handle
        .compute_slot_weights(
            PobSlotWeightsRequest {
                slot_name: "Weapon 2".into(),
                mode: "dps".into(),
                item_category: None,
                max_mods: Some(36),
                jewel_base: None,
            },
            Duration::from_secs(20),
        )
        .expect("Focus weights must succeed");
    assert!(focus_w.error.is_none());
    assert_eq!(focus_w.trade_api_category, "armour.focus");
    assert!(
        focus_w.weights.iter().any(|w| w.stat_id == "explicit.stat_3217704906" && w.total_gain_pct > 3.0),
        "Focus MUST test & rank explicit.stat_3217704906 (#% more Spell Damage), got: {:?}",
        focus_w.weights.iter().take(10).map(|w| (&w.stat_id, &w.text, w.total_gain_pct)).collect::<Vec<_>>()
    );
    if let Some(spell_lvl) = focus_w.weights.iter().find(|w| w.stat_id == "explicit.stat_124131830") {
        assert!(
            spell_lvl.test_val <= 1.0,
            "Focus natural +Spell Skills must cap at +1 (not Essence-only +2!), got test_val={}",
            spell_lvl.test_val
        );
    }
    for forbidden in [
        "explicit.stat_2974417149",
        "explicit.stat_2886964002",
        "explicit.stat_586295982",
    ] {
        assert!(
            !focus_w.weights.iter().any(|w| w.stat_id == forbidden),
            "Focus weights must NOT contain dead/cross-slot {forbidden}"
        );
    }

    // 4. Ring (max_mods=36) MUST NOT include dead flat ES (3489782002) or GenesisTree-only +1 Spell (124131830) / % Spell Dmg (2974417149)
    let ring_w = handle
        .compute_slot_weights(
            PobSlotWeightsRequest {
                slot_name: "Ring 1".into(),
                mode: "dps".into(),
                item_category: None,
                max_mods: Some(36),
                jewel_base: None,
            },
            Duration::from_secs(20),
        )
        .expect("Ring weights must succeed");
    assert!(ring_w.error.is_none());
    for forbidden in [
        "explicit.stat_3489782002", // dead flat ES on Ring
        "explicit.stat_124131830",  // GenesisTree-only +1 Spell on Ring
        "explicit.stat_2974417149", // GenesisTree-only % increased Spell Damage on Ring
    ] {
        assert!(
            !ring_w.weights.iter().any(|w| w.stat_id == forbidden),
            "Ring weights must NOT contain dead/GenesisTree-only {forbidden}"
        );
    }
    assert!(
        ring_w.weights.iter().any(|w| w.stat_id == "explicit.stat_2891184298"),
        "Ring DPS weights for caster must include natural Cast Speed (stat_2891184298)"
    );

    handle.shutdown();
}

#[test]
fn v709_exhaustive_1_0_trade2_craft_gems_and_passives_regressions() {
    let catalog = Trade2StatCatalog::global();
    assert!(catalog.total_entries >= 9000);

    let mk_item = |item_type: &str, base: &str, has_armour: bool, mods: Vec<(&str, &str, bool)>| PobParsedItemInfo {
        name: format!("Test {item_type}"),
        title: format!("Test {item_type}"),
        base_name: base.into(),
        rarity: "RARE".into(),
        item_type: item_type.into(),
        item_level: 82,
        armour: if has_armour {
            Some(PobParsedArmourInfo {
                armour: 0,
                evasion: 0,
                energy_shield: 120,
                ward: 0,
                block_chance: 0.0,
            })
        } else {
            None
        },
        mod_lines: mods
            .into_iter()
            .map(|(line, cat, desc)| PobParsedModLine {
                line: line.into(),
                category: cat.into(),
                desecrated: desc,
                parsed: true,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };

    // 1. Runic Ward: Rare Verisium Armour & Amulet use explicit.stat_3336230913 (AlloyMaximumRunicWard);
    //    Unique Armour uses explicit.stat_774059442; Runes use rune.stat_774059442.
    let ward_chest = mk_item("Body Armour", "Waxed Jacket", true, vec![("+120 to maximum Runic Ward", "explicit", false)]);
    let mut ward_unique_chest = ward_chest.clone();
    ward_unique_chest.rarity = "UNIQUE".into();
    let ward_amu = mk_item("Amulet", "Lunar Amulet", false, vec![("+42 to maximum Runic Ward", "explicit", false)]);
    assert_eq!(match_item_mods_to_trade2(&ward_chest)[0].stat_id, "explicit.stat_3336230913");
    assert_eq!(match_item_mods_to_trade2(&ward_unique_chest)[0].stat_id, "explicit.stat_774059442");
    assert_eq!(match_item_mods_to_trade2(&ward_amu)[0].stat_id, "explicit.stat_3336230913");

    // 2. #% more Spell Fire Damage: Wand (1727490735) vs Staff (2819922232)
    let fire_wand = mk_item("Wand", "Attuned Wand", false, vec![("54% more Spell Fire Damage", "explicit", false)]);
    let fire_staff = mk_item("Staff", "Chiming Staff", false, vec![("58% more Spell Fire Damage", "explicit", false)]);
    assert_eq!(match_item_mods_to_trade2(&fire_wand)[0].stat_id, "explicit.stat_1727490735");
    assert_eq!(match_item_mods_to_trade2(&fire_staff)[0].stat_id, "explicit.stat_2819922232");

    // 3. Crossbow T1/T2/T3 plural explicit mods & Desecrated/Rune plurals
    let xbow = mk_item(
        "Crossbow",
        "Intricate Crossbow",
        false,
        vec![
            ("Loads 2 additional bolts", "explicit", false),
            ("Grenade Skills have +2 Cooldown Uses", "explicit", false),
        ],
    );
    let xm = match_item_mods_to_trade2(&xbow);
    assert_eq!(xm.len(), 2, "Both Crossbow plural mods must match: {:?}", xm);
    assert_eq!(xm[0].stat_id, "explicit.stat_1967051901");
    assert_eq!(xm[1].stat_id, "explicit.stat_2250681686");
    assert_eq!(xm[1].value, Some(2.0));

    let desec_boots = mk_item(
        "Boots",
        "Embossed Boots",
        true,
        vec![("+0.4 metres to Dodge Roll distance", "explicit", true)],
    );
    let dbm = match_item_mods_to_trade2(&desec_boots);
    assert_eq!(dbm[0].stat_id, "desecrated.stat_258119672");

    let desec_belt = mk_item(
        "Belt",
        "Linen Belt",
        false,
        vec![("Charms gain 0.15 charges per Second", "explicit", true)],
    );
    let dlm = match_item_mods_to_trade2(&desec_belt);
    assert_eq!(dlm[0].stat_id, "desecrated.stat_185580205");

    // 4. Spirit cost coverage for 1.0 Skeletal Minions, Metagems, and Spirit Supports
    use crate::pob_engine::live_sync::{spirit_cost_for_skill_id, support_spirit_cost_for_id};
    assert_eq!(spirit_cost_for_skill_id("Skeletal Sniper"), Some(90));
    assert_eq!(spirit_cost_for_skill_id("Skeletal Frost Mage"), Some(120));
    assert_eq!(spirit_cost_for_skill_id("Skeletal Brute"), Some(165));
    assert_eq!(spirit_cost_for_skill_id("Barrier Invocation"), Some(30));
    assert_eq!(spirit_cost_for_skill_id("Dead Ringer"), Some(100));
    assert_eq!(support_spirit_cost_for_id("Seraph's Heart"), (45, 1.0));
    assert_eq!(support_spirit_cost_for_id("Catha's Brilliance"), (0, 1.25));
    assert_eq!(support_spirit_cost_for_id("Healing Runes"), (10, 1.0));

    // 5. Live PoB2 engine verification:
    //    (a) Ambiguous 1.0 gem names ("Skeletal Sniper", "Elemental Penetration", "Unleash" Support) resolve cleanly!
    //    (b) list_gems() has Unleash as Support (NOT overwritten by Staff Active Unleash!) and zero item-only duplicates!
    //    (c) Ring & Belt Craft Analyzer strips genesis_tree_* tags (no +1 Spell on Ring, no flat ES on Belt)!
    //    (d) Critical Spell Damage Bonus (stat_274716455) is tested & ranked in Wand DPS weights!
    let handle = PoBEngineHandle::spawn(None);
    handle
        .wait_until_ready(Duration::from_secs(30))
        .expect("PoB2 engine must boot");

    let gem_cat = handle.list_gems(Duration::from_secs(10)).expect("list_gems must succeed");
    assert!(
        gem_cat.gems.iter().any(|g| g.name == "Unleash" && g.is_support),
        "list_gems() must include Unleash as a Support gem (never clobbered by Staff Unleash!)"
    );
    assert!(
        gem_cat.gems.iter().any(|g| g.name == "Skeletal Sniper" && !g.is_support),
        "list_gems() must include Skeletal Sniper active gem"
    );
    assert!(
        gem_cat.gems.iter().any(|g| g.name == "Elemental Penetration" && g.is_support),
        "list_gems() must include Elemental Penetration support gem"
    );

    let mut live = LiveState::default();
    live.character.name = "V709Tester".into();
    live.character.class = "Infernalist".into();
    live.character.level = 68;
    live.location.area_code = "Map_T1".into();
    live.location.area_level = Some(68);
    live.achievements_seen = vec!["FRAct6Complete".into()];
    live.custom_skills = Some(vec![
        PobSkillGroupInput {
            label: "Skeletal Sniper".into(),
            role: "clear".into(),
            enabled: true,
            include_in_full_dps: true,
            weapon_set: 0,
            gems: vec![
                PobGemInput { name: "Skeletal Sniper".into(), game_id: None, level: 16, quality: 0, enabled: true, count: 1, ..Default::default() },
                PobGemInput { name: "Elemental Penetration".into(), game_id: None, level: 1, quality: 0, enabled: true, count: 1, ..Default::default() },
            ],
        },
        PobSkillGroupInput {
            label: "Spark".into(),
            role: "boss".into(),
            enabled: true,
            include_in_full_dps: false,
            weapon_set: 0,
            gems: vec![
                PobGemInput { name: "Spark".into(), game_id: None, level: 16, quality: 0, enabled: true, count: 1, ..Default::default() },
                PobGemInput { name: "Unleash".into(), game_id: None, level: 1, quality: 0, enabled: true, count: 1, ..Default::default() },
            ],
        },
    ]);
    let input = build_character_input_from_live(&live, None, None);
    let sheet = handle
        .sync_character(input, true, Duration::from_secs(15))
        .expect("V709 sync with ambiguous gem names must succeed");
    assert_eq!(sheet.clear_skill_name, "Skeletal Sniper", "Skeletal Sniper must bind cleanly without ambiguous-gem failure!");
    assert!(sheet.metrics.combined_dps > 0.0, "Skeletal Sniper DPS must be > 0 (got {})", sheet.metrics.combined_dps);

    // Ring Craft Analyzer must NOT offer genesis_tree_caster +1 Spell Skills or Minion Damage on normal Exalt!
    let ring_craft = handle
        .analyze_craft(
            PobCraftAnalysisRequest {
                raw_text: "Item Class: Rings\nRarity: Rare\nTest Band\nSapphire Ring\n--------\nItem Level: 75\n--------\n+25% to Cold Resistance (implicit)\n--------\n+70 to maximum Life\n+30% to Fire Resistance".into(),
                slot_name: Some("Ring 1".into()),
                mode: "quick".into(),
            },
            Duration::from_secs(15),
        )
        .expect("Ring craft analysis must succeed");
    assert!(
        !ring_craft.groups.iter().any(|g| g.can_exalt && (g.top_text.contains("Level of all Spell Skills") || g.top_text.contains("Minions deal"))),
        "Normal Ring craft pool must NOT include genesis_tree_caster/minion mods!"
    );

    // Belt Craft Analyzer must NOT offer genesis_tree_caster flat Energy Shield on normal Exalt!
    let belt_craft = handle
        .analyze_craft(
            PobCraftAnalysisRequest {
                raw_text: "Item Class: Belts\nRarity: Rare\nTest Sash\nLinen Belt\n--------\nItem Level: 75\n--------\n+70 to maximum Life\n+30% to Fire Resistance".into(),
                slot_name: Some("Belt".into()),
                mode: "quick".into(),
            },
            Duration::from_secs(15),
        )
        .expect("Belt craft analysis must succeed");
    assert!(
        !belt_craft.groups.iter().any(|g| g.can_exalt && g.top_text.contains("to maximum Energy Shield")),
        "Normal Belt craft pool must NOT include genesis_tree_caster flat Energy Shield!"
    );

    handle.shutdown();
}

#[test]
fn v710_shopper_prompt_parser_and_query_builder() {
    let catalog = Trade2StatCatalog::global();
    assert!(catalog.total_entries >= 9000);

    // 1. Kyle's chest request: Instant Buyout default, Body Armour, Cold Res + Life + Flat Spirit, <= 10ex
    let p1 = parse_shopper_prompt(
        "instant buy chest with cold res, life and spirit under 10ex",
        "Weapon 1",
        57,
        300.0,
        20.0,
        Some("weapon.crossbow"),
        None,
    );
    assert!(p1.instant_buyout_only);
    assert!(!p1.party_mode);
    assert_eq!(p1.slot, "Body Armour");
    assert_eq!(p1.trade_api_category.as_deref(), Some("armour.chest"));
    assert_eq!(p1.max_price_ex, Some(10.0));
    assert!(p1.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_4220027924")); // Cold Res
    assert!(p1.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_3299347043")); // Max Life
    assert!(p1.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_3981240776")); // Flat Spirit (Chest)

    let q1 = build_shopper_trade2_query(
        p1.trade_api_category.as_deref().unwrap_or(""),
        &p1.wanted_mods,
        None,
        "Conquerors of Wraeclast",
        &Trade2QueryOptions {
            max_level: Some(57),
            max_price: Some(10),
            status: Some("securable".into()),
            non_unique_only: true,
            ..Default::default()
        },
    );
    assert_eq!(q1.query_json["query"]["status"]["option"], json!("securable"));
    assert_eq!(q1.query_json["query"]["filters"]["req_filters"]["filters"]["lvl"]["max"], json!(57));
    assert_eq!(q1.query_json["query"]["filters"]["trade_filters"]["filters"]["price"]["max"], json!(10));
    assert_eq!(q1.query_json["query"]["stats"][0]["type"], json!("and"));
    assert_eq!(q1.filter_count, 3);

    // 2. Compound res + uncorrupted helmet: "fix my cold and chaos res on helmet under 15ex no corrupt"
    let p2 = parse_shopper_prompt(
        "fix my cold and chaos res on helmet under 15ex no corrupt",
        "Weapon 1",
        57,
        300.0,
        20.0,
        Some("weapon.crossbow"),
        None,
    );
    assert_eq!(p2.slot, "Helmet");
    assert!(p2.exclude_corrupted);
    assert_eq!(p2.max_price_ex, Some(15.0));
    assert!(p2.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_4220027924")); // Cold Res
    assert!(p2.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_2923486259")); // Chaos Res
    let q2 = build_shopper_trade2_query(
        p2.trade_api_category.as_deref().unwrap_or(""),
        &p2.wanted_mods,
        None,
        "Conquerors of Wraeclast",
        &Trade2QueryOptions {
            exclude_corrupted: p2.exclude_corrupted,
            status: Some("securable".into()),
            non_unique_only: true,
            ..Default::default()
        },
    );
    assert_eq!(q2.query_json["query"]["filters"]["misc_filters"]["filters"]["corrupted"]["option"], json!("false"));

    // 3. Party/Ally Shopping: "+3 minion rattling sceptre with ally damage under 5ex for friend"
    let p3 = parse_shopper_prompt(
        "+3 minion rattling sceptre with ally damage under 5ex for friend",
        "Weapon 1",
        57,
        300.0,
        20.0,
        Some("weapon.crossbow"),
        None,
    );
    assert!(p3.party_mode, "Rattling Sceptre for friend must trigger Ally / Custom mode!");
    assert_eq!(p3.base_type.as_deref(), Some("Rattling Sceptre"));
    assert_eq!(p3.trade_api_category.as_deref(), Some("weapon.sceptre"));
    assert_eq!(p3.max_price_ex, Some(5.0));
    let minion_mod = p3.wanted_mods.iter().find(|m| m.stat_id == "explicit.stat_2162097452").expect("+Minion Skills");
    assert_eq!(minion_mod.min, Some(3.0));
    assert!(p3.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_1798257884")); // Allies % Damage
    let q3 = build_shopper_trade2_query(
        p3.trade_api_category.as_deref().unwrap_or(""),
        &p3.wanted_mods,
        None,
        "Conquerors of Wraeclast",
        &Trade2QueryOptions {
            base_type: p3.base_type.clone(),
            max_price: Some(5),
            status: Some("securable".into()),
            non_unique_only: true,
            ..Default::default()
        },
    );
    assert_eq!(q3.query_json["query"]["type"], json!("Rattling Sceptre"));

    // 4. PoE 2 1.0 Caster Wand disambiguation: 40% more spell damage (586295982!), +3 cold spell, cast speed, 0.5 div
    let p4 = parse_shopper_prompt(
        "wand with 40% more spell damage, +3 cold spell and cast speed under 0.5 div",
        "Weapon 1",
        72,
        300.0,
        20.0,
        Some("weapon.crossbow"),
        None,
    );
    assert!(p4.party_mode, "Wand requested by Crossbow Merc must auto-activate Custom / Ally Shop!");
    assert_eq!(p4.trade_api_category.as_deref(), Some("weapon.wand"));
    assert_eq!(p4.max_price_ex, Some(150.0));
    let wand_more = p4.wanted_mods.iter().find(|m| m.stat_id == "explicit.stat_586295982").expect("Wand more Spell Damage 586295982");
    assert_eq!(wand_more.min, Some(40.0));
    let cold_lvl = p4.wanted_mods.iter().find(|m| m.stat_id == "explicit.stat_2254480358").expect("+3 Cold Spell");
    assert_eq!(cold_lvl.min, Some(3.0));
    assert!(p4.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_2891184298")); // Cast Speed
    assert!(!p4.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_124131830"), "Must NOT double-add +All Spell Skills when +Cold Spell matched!");

    // 5. Boots auto-inference + cheapest value sort + whisper opt-in
    let p5 = parse_shopper_prompt(
        "cheapest 25% move speed and 30% fire res lv 55 include whispers",
        "Weapon 1",
        57,
        300.0,
        20.0,
        Some("weapon.crossbow"),
        None,
    );
    assert!(!p5.instant_buyout_only);
    assert_eq!(p5.slot, "Boots");
    assert_eq!(p5.max_req_level, Some(55));
    assert!(p5.sort_price_asc);
    let ms_mod = p5.wanted_mods.iter().find(|m| m.stat_id == "explicit.stat_2250533757").expect("Move Speed");
    assert_eq!(ms_mod.min, Some(25.0));
    let fire_mod = p5.wanted_mods.iter().find(|m| m.stat_id == "explicit.stat_3372524247").expect("Fire Res");
    assert_eq!(fire_mod.min, Some(30.0));

    // 6. Crossbow move penalty (inverted max: -20!) + Ring flat ES guard (1.0 dead mod excluded!)
    let p6 = parse_shopper_prompt(
        "crossbow with 20% reduced move penalty and +4 proj under 20ex",
        "Weapon 1",
        60,
        300.0,
        20.0,
        Some("weapon.crossbow"),
        None,
    );
    assert!(!p6.party_mode);
    let pen = p6.wanted_mods.iter().find(|m| m.stat_id == "explicit.stat_2590797182").expect("Move Penalty");
    assert_eq!(pen.max, Some(-20.0));
    let proj = p6.wanted_mods.iter().find(|m| m.stat_id == "explicit.stat_1202301673").expect("+Proj");
    assert_eq!(proj.min, Some(4.0));

    let p7 = parse_shopper_prompt(
        "ring with energy shield and cold res",
        "Ring 1",
        60,
        300.0,
        20.0,
        Some("weapon.crossbow"),
        None,
    );
    assert!(!p7.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_3489782002"), "Dead 1.0 flat ES on Ring must NEVER be added!");
    assert!(p7.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_4220027924"));

    // 7. v7.2.0: Evasion Shield -> armour.buckler + Trap/Sword/Axe/Jewel/Charm/Flask shopper rules
    assert_eq!(item_type_to_trade_category("Shield", "Evasion"), "armour.buckler");
    assert_eq!(item_type_to_trade_category("Shield", "Armour"), "armour.shield");
    let p_trap = parse_shopper_prompt("trap with crit chance under 10ex", "Weapon 1", 60, 300.0, 20.0, None, None);
    assert_eq!(p_trap.trade_api_category.as_deref(), Some("weapon.trap"));
    let p_sword = parse_shopper_prompt("two hand sword with phys under 10ex", "Weapon 1", 60, 300.0, 20.0, None, None);
    assert_eq!(p_sword.trade_api_category.as_deref(), Some("weapon.twosword"));
    let p_axe = parse_shopper_prompt("axe with attack speed under 10ex", "Weapon 1", 60, 300.0, 20.0, None, None);
    assert_eq!(p_axe.trade_api_category.as_deref(), Some("weapon.oneaxe"));
    let p_jwl = parse_shopper_prompt("jewel with life under 5ex", "Weapon 1", 60, 300.0, 20.0, None, None);
    assert_eq!(p_jwl.trade_api_category.as_deref(), Some("jewel"));
    let p_charm = parse_shopper_prompt("charm under 5ex", "Weapon 1", 60, 300.0, 20.0, None, None);
    assert_eq!(p_charm.slot, "Charm 1");
    let p_flask = parse_shopper_prompt("mana flask under 5ex", "Weapon 1", 60, 300.0, 20.0, None, None);
    assert_eq!(p_flask.trade_api_category.as_deref(), Some("flask.mana"));
}

#[test]
fn v740_shopper_unique_name_and_sceptre_spirit_filters() {
    let catalog = Trade2StatCatalog::global();
    assert!(catalog.total_entries >= 9000);

    // 1. Explicit unique:"Ingenuity" -> query.name="Ingenuity", rarity="unique", omits rare-only count fallback!
    let p_ing = parse_shopper_prompt(
        r#"unique:"Ingenuity" under 10 div"#,
        "Belt",
        90,
        300.0,
        20.0,
        Some("weapon.crossbow"),
        None,
    );
    assert_eq!(p_ing.unique_name.as_deref(), Some("Ingenuity"));
    assert!(!p_ing.non_unique_only);
    assert_eq!(p_ing.max_price_ex, Some(3000.0));
    assert!(p_ing.wanted_mods.is_empty());

    let dummy_weights = PobSlotWeightsResult {
        slot_name: "Belt".into(),
        item_category: "Belt".into(),
        trade_api_category: "accessory.belt".into(),
        mode: "balanced".into(),
        tested_mods: 2,
        equipped_name: "Test Belt".into(),
        blank_delta_dps_pct: 0.0,
        blank_delta_ehp_pct: 0.0,
        equipped_over_blank_dps_pct: 0.0,
        equipped_over_blank_ehp_pct: 0.0,
        equipped_over_blank_max_hit_pct: 0.0,
        slot_free_str: None,
        slot_free_dex: None,
        slot_free_int: None,
        recommended_jewel_base: None,
        weights: vec![PobStatWeight {
            stat_id: "explicit.stat_3299347043".into(),
            text: "# to maximum Life".into(),
            test_val: 100.0,
            total_gain_pct: 12.0,
            weight_per_point: 0.12,
            dps_pct: 0.0,
            ehp_pct: 12.0,
            worst_max_hit_pct: 12.0,
        }],
        calc_ms: 5,
        cached: false,
        error: None,
        ..Default::default()
    };
    let q_ing = build_shopper_trade2_query(
        "accessory.belt",
        &p_ing.wanted_mods,
        Some(&dummy_weights),
        "Conquerors of Wraeclast",
        &Trade2QueryOptions {
            unique_name: p_ing.unique_name.clone(),
            max_price: Some(3000),
            status: Some("securable".into()),
            non_unique_only: p_ing.non_unique_only,
            ..Default::default()
        },
    );
    assert_eq!(q_ing.query_json["query"]["name"], json!("Ingenuity"));
    assert_eq!(
        q_ing.query_json["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"],
        json!("unique")
    );
    assert_eq!(q_ing.query_json["query"]["stats"][0]["type"], json!("and"));
    assert_eq!(
        q_ing.query_json["query"]["stats"][0]["filters"].as_array().map(|a| a.len()),
        Some(0),
        "Unique query without explicit mods must NOT inject rare-only weight/count mod filters!"
    );

    // Multi-word quoted & unquoted unique tokens
    let p_morior = parse_shopper_prompt(
        r#"unique:"Morior Invictus" with cold res under 500 div"#,
        "Body Armour",
        92,
        300.0,
        20.0,
        None,
        None,
    );
    assert_eq!(p_morior.unique_name.as_deref(), Some("Morior Invictus"));
    assert_eq!(p_morior.max_price_ex, Some(150_000.0));
    assert!(p_morior.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_4220027924"));

    let p_unquoted = parse_shopper_prompt("unique:Headhunter", "Belt", 90, 300.0, 20.0, None, None);
    assert_eq!(p_unquoted.unique_name.as_deref(), Some("Headhunter"));

    // 2. Sceptre Spirit equipment filter (both shopper query & build_equipment_filter_defaults!)
    let p_scep = parse_shopper_prompt(
        "rattling sceptre with 160 spirit and +3 minion under 20ex",
        "Weapon 2",
        80,
        300.0,
        20.0,
        Some("weapon.sceptre"),
        None,
    );
    assert_eq!(p_scep.base_type.as_deref(), Some("Rattling Sceptre"));
    assert_eq!(p_scep.min_spirit, Some(160.0));
    assert!(
        !p_scep.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_3984865854"),
        "Total Sceptre Spirit >= 100 should use equipment_filters.spirit, not impossible % Spirit >= 160!"
    );

    // Non-ASCII UTF-8 safety around spirit token (em-dash + >= sign must never panic and must extract 120!)
    let p_utf8 = parse_shopper_prompt(
        "sceptre — ≥120 spirit under 50ex",
        "Weapon 2",
        80,
        300.0,
        20.0,
        Some("weapon.sceptre"),
        None,
    );
    assert_eq!(p_utf8.min_spirit, Some(120.0));
    assert_eq!(p_utf8.max_price_ex, Some(50.0));
    let q_scep = build_shopper_trade2_query(
        p_scep.trade_api_category.as_deref().unwrap_or(""),
        &p_scep.wanted_mods,
        None,
        "Conquerors of Wraeclast",
        &Trade2QueryOptions {
            base_type: p_scep.base_type.clone(),
            min_spirit: p_scep.min_spirit,
            max_price: Some(20),
            status: Some("securable".into()),
            non_unique_only: true,
            ..Default::default()
        },
    );
    assert_eq!(
        q_scep.query_json["query"]["filters"]["equipment_filters"]["filters"]["spirit"]["min"],
        json!(160.0)
    );

    let parsed_sceptre = PobParsedItemInfo {
        name: "Spirit Stick".into(),
        title: "Spirit Stick".into(),
        base_name: "Rattling Sceptre".into(),
        rarity: "RARE".into(),
        item_type: "Sceptre".into(),
        item_level: 80,
        spirit_value: 165,
        ..Default::default()
    };
    let scep_defs = build_equipment_filter_defaults(&parsed_sceptre);
    let sp_def = scep_defs
        .iter()
        .find(|d| d.key == "spirit")
        .expect("Sceptre equipment filter defaults must include spirit");
    assert_eq!(sp_def.min_exact, 165.0);
    assert_eq!(sp_def.min_relaxed, 140.0);

    let parsed_solar = PobParsedItemInfo {
        name: "Radiant Neck".into(),
        title: "Radiant Neck".into(),
        base_name: "Solar Amulet".into(),
        rarity: "RARE".into(),
        item_type: "Amulet".into(),
        item_level: 80,
        mod_lines: vec![
            PobParsedModLine {
                line: "+15 to Spirit".into(),
                category: "implicit".into(),
                parsed: true,
                ..Default::default()
            },
            PobParsedModLine {
                line: "+45 to Spirit".into(),
                category: "explicit".into(),
                parsed: true,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let solar_defs = build_equipment_filter_defaults(&parsed_solar);
    assert!(solar_defs.iter().any(|d| d.key == "spirit" && d.min_exact == 60.0));
}

#[test]
fn v800_duplicate_stat_sum_discrete_clamping_defaults_and_misc_filters() {
    let catalog = Trade2StatCatalog::global();
    assert!(catalog.total_entries >= 9000);

    // 1. Pure + Hybrid same-stat_id summation (165% + 72% = 237% Physical Damage -> min_relaxed 201)
    let phys_xbow = PobParsedItemInfo {
        name: "Viper Siege".into(),
        title: "Viper Siege".into(),
        base_name: "Bombard Crossbow".into(),
        rarity: "RARE".into(),
        item_type: "Crossbow".into(),
        item_level: 82,
        sockets: 3,
        weapon: Some(PobParsedWeaponInfo {
            total_dps: 620.0,
            phys_dps: 620.0,
            ele_dps: 0.0,
            chaos_dps: 0.0,
            attack_rate: 1.7,
            crit_chance: 7.5,
        }),
        mod_lines: vec![
            PobParsedModLine {
                line: "165% increased Physical Damage".into(),
                category: "explicit".into(),
                parsed: true,
                ..Default::default()
            },
            PobParsedModLine {
                line: "72% increased Physical Damage".into(),
                category: "explicit".into(),
                parsed: true,
                ..Default::default()
            },
            PobParsedModLine {
                line: "+5 to Level of all Projectile Skills".into(),
                category: "explicit".into(),
                parsed: true,
                ..Default::default()
            },
            PobParsedModLine {
                line: "Leeches 5% of Physical Damage as Mana".into(),
                category: "explicit".into(),
                parsed: true,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let xbow_matched = match_item_mods_to_trade2(&phys_xbow);
    let phys_mod = xbow_matched
        .iter()
        .find(|m| m.stat_id == "explicit.stat_1509134228")
        .expect("summed Physical Damage must match");
    assert_eq!(phys_mod.value, Some(237.0), "165% + 72% must sum to 237%");
    assert_eq!(phys_mod.min_exact, Some(237.0));
    assert_eq!(phys_mod.min_relaxed, Some(201.0));
    assert!(phys_mod.default_checked);

    // +5 Projectile Skills must keep exact min = 5 (NEVER 4!)
    let proj_mod = xbow_matched
        .iter()
        .find(|m| m.raw_line.contains("Projectile Skills"))
        .expect("+5 Projectile Skills must match");
    assert_eq!(proj_mod.min_relaxed, Some(5.0));
    assert!(proj_mod.default_checked);

    // Physical Damage leech must NOT force prefer_local = true
    assert!(!should_prefer_local(&phys_xbow, "Leeches 5% of Physical Damage as Mana"));

    // 3-socket 2H Crossbow auto-checks rune_sockets
    let xbow_eq = build_equipment_filter_defaults(&phys_xbow);
    let sock_def = xbow_eq
        .iter()
        .find(|d| d.key == "rune_sockets")
        .expect("3-socket crossbow must expose rune_sockets");
    assert!(sock_def.default_checked);

    // 2. Discrete +1 Skills, 35%/30%/25%/20% Movement Speed breakpoints, and fractional < 10 crit
    let boots_and_focus = PobParsedItemInfo {
        name: "Windstep".into(),
        title: "Windstep".into(),
        base_name: "Embossed Boots".into(),
        rarity: "RARE".into(),
        item_type: "Boots".into(),
        item_level: 80,
        sockets: 2,
        armour: Some(PobParsedArmourInfo {
            armour: 0,
            evasion: 180,
            energy_shield: 0,
            ward: 0,
            block_chance: 0.0,
        }),
        mod_lines: vec![
            PobParsedModLine {
                line: "35% increased Movement Speed".into(),
                category: "explicit".into(),
                parsed: true,
                ..Default::default()
            },
            PobParsedModLine {
                line: "+1 to Level of all Spell Skills".into(),
                category: "explicit".into(),
                parsed: true,
                ..Default::default()
            },
            PobParsedModLine {
                line: "+2.5% to Critical Hit Chance".into(),
                category: "explicit".into(),
                parsed: true,
                ..Default::default()
            },
            PobParsedModLine {
                line: "12% increased Block chance".into(),
                category: "explicit".into(),
                parsed: true,
                ..Default::default()
            },
            PobParsedModLine {
                line: "25% increased Energy Shield Recharge Rate".into(),
                category: "explicit".into(),
                parsed: true,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let bf_matched = match_item_mods_to_trade2(&boots_and_focus);
    let ms_mod = bf_matched.iter().find(|m| m.raw_line.contains("Movement Speed")).unwrap();
    assert_eq!(ms_mod.min_relaxed, Some(35.0), "35% MS must snap to 35");
    let plus1_mod = bf_matched.iter().find(|m| m.raw_line.contains("Level of all Spell Skills")).unwrap();
    assert_eq!(plus1_mod.min_relaxed, Some(1.0), "+1 Skills must NEVER drop to 0");
    let frac_crit = bf_matched.iter().find(|m| m.raw_line.contains("+2.5%")).unwrap();
    assert_eq!(frac_crit.min_relaxed, Some(2.1), "+2.5% crit must round down to 2.1, not truncate to 2");

    // Block chance on Boots & ES Recharge Rate must NOT force local
    let blk_mod = bf_matched.iter().find(|m| m.raw_line.contains("Block chance")).unwrap();
    assert_eq!(blk_mod.stat_id, "explicit.stat_4147897060", "Block chance on Boots must pick global stat");
    assert!(!should_prefer_local(&boots_and_focus, "25% increased Energy Shield Recharge Rate"));
    // 2-socket Boots (normal max 1) auto-checks rune_sockets
    let boots_eq = build_equipment_filter_defaults(&boots_and_focus);
    assert!(boots_eq.iter().any(|d| d.key == "rune_sockets" && d.default_checked));

    // 3. High-value defaults: Rarity, Mana, Allocates enchant checked; +9 Life, low res, armour break, ally junk unchecked;
    //    2+ ele resists swap to pseudo_total_elemental_resistance and cap total auto-checked <= 5!
    let rich_amulet = PobParsedItemInfo {
        name: "Doom Locket".into(),
        title: "Doom Locket".into(),
        base_name: "Stellar Amulet".into(),
        rarity: "RARE".into(),
        item_type: "Amulet".into(),
        item_level: 81,
        mod_lines: vec![
            PobParsedModLine {
                line: "Allocates Doomsayer".into(),
                category: "enchant".into(),
                parsed: true,
                ..Default::default()
            },
            PobParsedModLine {
                line: "26% increased Rarity of Items found".into(),
                category: "explicit".into(),
                parsed: true,
                ..Default::default()
            },
            PobParsedModLine {
                line: "+95 to maximum Mana".into(),
                category: "explicit".into(),
                parsed: true,
                ..Default::default()
            },
            PobParsedModLine {
                line: "+9 to maximum Life".into(),
                category: "explicit".into(),
                parsed: true,
                ..Default::default()
            },
            PobParsedModLine {
                line: "+32% to Fire Resistance".into(),
                category: "explicit".into(),
                parsed: true,
                ..Default::default()
            },
            PobParsedModLine {
                line: "+30% to Cold Resistance".into(),
                category: "explicit".into(),
                parsed: true,
                ..Default::default()
            },
            PobParsedModLine {
                line: "25% increased Armour Break Duration".into(),
                category: "explicit".into(),
                parsed: true,
                ..Default::default()
            },
            PobParsedModLine {
                line: "Allies in your Presence have +140 to Accuracy Rating".into(),
                category: "explicit".into(),
                parsed: true,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let amu_matched = match_item_mods_to_trade2(&rich_amulet);
    let amu_pseudos = build_pseudo_mods_for_item(&rich_amulet);
    assert!(amu_matched.iter().any(|m| m.raw_line == "Allocates Doomsayer" && m.default_checked));
    assert!(amu_matched.iter().any(|m| m.raw_line.contains("Rarity of Items found") && m.default_checked));
    assert!(amu_matched.iter().any(|m| m.raw_line.contains("maximum Mana") && m.default_checked));
    assert!(amu_matched.iter().any(|m| m.raw_line == "+9 to maximum Life" && !m.default_checked));
    assert!(amu_matched.iter().any(|m| m.raw_line.contains("Armour Break") && !m.default_checked));
    assert!(amu_matched.iter().any(|m| m.raw_line.contains("Accuracy Rating") && !m.default_checked));
    // Individual Fire & Cold res must be unchecked in favor of pseudo_total_elemental_resistance!
    assert!(amu_matched.iter().any(|m| m.raw_line.contains("Fire Resistance") && !m.default_checked));
    assert!(amu_matched.iter().any(|m| m.raw_line.contains("Cold Resistance") && !m.default_checked));
    assert!(amu_pseudos.iter().any(|p| p.stat_id == "pseudo.pseudo_total_elemental_resistance" && p.default_checked));

    let (def_sel, _) = build_default_price_check_selection(&amu_matched, &amu_pseudos, &[]);
    assert!(def_sel.len() <= 5, "Default selection must cap at <= 5 mods");
    assert!(def_sel.iter().any(|s| s.stat_id == "pseudo.pseudo_total_elemental_resistance"));

    // 4. misc_filters (corrupted, sanctified, ilvl, quality), statusMode ("securable" default), and anyExplicit rewrite!
    let opts = Trade2PriceCheckOptions {
        status_mode: None, // defaults to "securable"
        corrupted: Some(false),
        sanctified: Some(true),
        ilvl_min: Some(80),
        quality_min: Some(20),
        any_explicit: Some(true),
    };
    let q = build_rare_price_check_query_with_options(
        &rich_amulet,
        &[
            Trade2SelectedMod {
                stat_id: "fractured.stat_3917489142".into(),
                min: Some(22.0),
                max: None,
            },
            Trade2SelectedMod {
                stat_id: "desecrated.stat_1050105434".into(),
                min: Some(80.0),
                max: None,
            },
        ],
        None,
        "Conquerors of Wraeclast",
        false,
        &opts,
    );
    assert_eq!(q.query_json["query"]["status"]["option"], json!("securable"));
    let misc = &q.query_json["query"]["filters"]["misc_filters"]["filters"];
    assert_eq!(misc["corrupted"]["option"], json!("false"));
    assert_eq!(misc["sanctified"]["option"], json!("true"));
    assert_eq!(misc["ilvl"]["min"], json!(80));
    assert_eq!(misc["quality"]["min"], json!(20));
    let stat_ids: Vec<&str> = q.query_json["query"]["stats"][0]["filters"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|f| f["id"].as_str())
        .collect();
    assert_eq!(stat_ids, vec!["explicit.stat_3917489142", "explicit.stat_1050105434"]);
}

#[test]
fn v840_trade2_shopper_budget_flask_ally_ward_and_any_explicit_summation() {
    let catalog = Trade2StatCatalog::global();
    assert!(catalog.total_entries >= 9000);

    // P4 P1-1: "30 chaos res under 15ex" picks 15ex, NOT 30 chaos!
    let p_chaos = parse_shopper_prompt(
        "ring with 30 chaos res under 15ex",
        "Ring 1",
        80,
        300.0,
        20.0,
        None,
        None,
    );
    assert_eq!(p_chaos.max_price_ex, Some(15.0));
    assert!(p_chaos.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_2923486259"));

    // P4 P1-2: Life/Mana flasks must NOT inject +Max Life or +Max Mana explicit mods!
    let p_lflask = parse_shopper_prompt("life flask under 10ex", "Flask 1", 70, 300.0, 20.0, None, None);
    assert!(!p_lflask.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_3299347043"));
    let p_mflask = parse_shopper_prompt("mana flask under 10ex", "Flask 2", 70, 300.0, 20.0, None, None);
    assert!(!p_mflask.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_1050105434"));

    // P4 P1-3: Belt ES uses global stat_3489782002; Jewel ES uses stat_2482852589; Rare Runic Ward uses stat_3336230913
    let p_belt_es = parse_shopper_prompt("belt with 40 energy shield", "Belt", 80, 300.0, 20.0, None, None);
    assert!(p_belt_es.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_3489782002"));
    let p_jewel_es = parse_shopper_prompt("jewel with 15 es", "Jewel 1", 80, 300.0, 20.0, None, None);
    assert!(p_jewel_es.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_2482852589"));
    let p_ward_chest = parse_shopper_prompt("chest with 120 runic ward", "Body Armour", 80, 300.0, 20.0, None, None);
    assert!(p_ward_chest.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_3336230913"));

    // P4 P1-4: Sceptre ally cast speed & ally ele res must NOT contaminate player cast speed / total ele res;
    //          "+3 lvl minion skills" must NOT set max_req_level = char_level + 3!
    let p_sceptre = parse_shopper_prompt(
        "sceptre with +3 lvl minion skills, ally cast speed and ally ele res under 20ex",
        "Weapon 2",
        80,
        300.0,
        20.0,
        None,
        None,
    );
    assert_eq!(p_sceptre.max_req_level, None);
    assert!(p_sceptre.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_289128254"));
    assert!(!p_sceptre.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_2891184298"));
    assert!(p_sceptre.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_3850614073"));
    assert!(!p_sceptre.wanted_mods.iter().any(|m| m.stat_id == "pseudo.pseudo_total_elemental_resistance"));

    // P4 P1-5: anyExplicit sums fractured + explicit into same explicit.stat_* bound
    let dummy_xbow = PobParsedItemInfo {
        name: "Fractured Bow".into(),
        title: "Fractured Bow".into(),
        base_name: "Bombard Crossbow".into(),
        rarity: "RARE".into(),
        item_type: "Crossbow".into(),
        ..Default::default()
    };
    let q_sum = build_rare_price_check_query_with_options(
        &dummy_xbow,
        &[
            Trade2SelectedMod {
                stat_id: "fractured.stat_1509134228".into(),
                min: Some(140.0),
                max: None,
            },
            Trade2SelectedMod {
                stat_id: "explicit.stat_1509134228".into(),
                min: Some(55.0),
                max: None,
            },
        ],
        None,
        "Conquerors of Wraeclast",
        false,
        &Trade2PriceCheckOptions {
            any_explicit: Some(true),
            ..Default::default()
        },
    );
    let filters = q_sum.query_json["query"]["stats"][0]["filters"].as_array().unwrap();
    assert_eq!(filters.len(), 1);
    assert_eq!(filters[0]["id"], json!("explicit.stat_1509134228"));
    assert_eq!(filters[0]["value"]["min"], json!(195.0));

    // P4 P2-5: Dead 1.0 stat_2768835289, securable unique URL, and Runic Ward equipment filter
    assert!(is_invalid_1_0_explicit_mod_for_category("weapon.wand", "explicit.stat_2768835289"));
    assert!(is_invalid_1_0_explicit_mod_for_category("weapon.staff", "explicit.stat_2768835289"));
    assert!(is_invalid_1_0_explicit_mod_for_category("armour.focus", "explicit.stat_2768835289"));

    let u_url = build_unique_search_url("Headhunter", "Heavy Belt", "Conquerors of Wraeclast");
    assert!(u_url.contains("securable"), "Unique search URL must default to securable: {u_url}");

    let ward_item = PobParsedItemInfo {
        name: "Verisium Plate".into(),
        title: "Verisium Plate".into(),
        base_name: "Verisium Plate".into(),
        rarity: "RARE".into(),
        item_type: "Body Armour".into(),
        armour: Some(PobParsedArmourInfo {
            armour: 200,
            evasion: 0,
            energy_shield: 0,
            ward: 140,
            block_chance: 0.0,
        }),
        ..Default::default()
    };
    let eq_defs = build_equipment_filter_defaults(&ward_item);
    assert!(eq_defs.iter().any(|d| d.key == "ward" && d.min_exact == 140.0));
    let eq_w = Trade2EquipmentFilters {
        ward: Some(Trade2MinMax { min: Some(120.0), max: None }),
        ..Default::default()
    };
    let q_w = build_rare_price_check_query(&ward_item, &[], Some(&eq_w), "Conquerors of Wraeclast", false);
    assert_eq!(q_w.query_json["query"]["filters"]["equipment_filters"]["filters"]["ward"]["min"], json!(120.0));
}

#[test]
fn v850_duplicate_hash_preferences_spirit_attributes_and_belt_charm_slot() {
    let catalog = Trade2StatCatalog::global();
    assert!(
        catalog.total_entries >= 9000,
        "trade2_stats.json catalog must be loaded"
    );

    // 1. `# to Spirit` explicit must resolve to canonical stat_3981240776 (NOT rune-only stat_2704225257)
    let (spirit_entry, spirit_inv) = catalog
        .find_stat("+42 to Spirit", "explicit", false, None, Some("armour.chest"))
        .expect("+42 to Spirit must match");
    assert!(!spirit_inv);
    assert_eq!(
        spirit_entry.id, "explicit.stat_3981240776",
        "# to Spirit explicit must prefer stat_3981240776 over stat_2704225257"
    );

    // 2. `# to all Attributes` explicit AND rune must resolve to canonical stat_1379411836
    //    (NOT alloy hybrid stat_2897413282, even in rune group where stat_2897413282 appears first!)
    let (attr_entry, attr_inv) = catalog
        .find_stat(
            "+18 to all Attributes",
            "explicit",
            false,
            None,
            Some("accessory.amulet"),
        )
        .expect("+18 to all Attributes explicit must match");
    assert!(!attr_inv);
    assert_eq!(
        attr_entry.id, "explicit.stat_1379411836",
        "# to all Attributes explicit must prefer stat_1379411836 over alloy stat_2897413282"
    );
    let (attr_rune, _) = catalog
        .find_stat("+5 to all Attributes", "rune", false, None, Some("armour.chest"))
        .expect("+5 to all Attributes rune must match");
    assert_eq!(
        attr_rune.id, "rune.stat_1379411836",
        "# to all Attributes rune must actively override JSON order to pick stat_1379411836 over stat_2897413282"
    );

    // 3. `Has # Charm Slot` on a Belt must prefer implicit.stat_1416292992 (and mark dead explicit.stat_2582079000 invalid)
    let (belt_charm_imp, _) = catalog
        .find_stat("Has 2 Charm Slots", "implicit", false, None, Some("accessory.belt"))
        .expect("Belt implicit Has 2 Charm Slots must match");
    assert_eq!(belt_charm_imp.id, "implicit.stat_1416292992");

    let (belt_charm_exp, _) = catalog
        .find_stat("Has 2 Charm Slots", "explicit", false, None, Some("accessory.belt"))
        .expect("Belt Has 2 Charm Slots without implicit tag must still prefer implicit.stat_1416292992");
    assert_eq!(belt_charm_exp.id, "implicit.stat_1416292992");

    assert!(
        is_invalid_1_0_explicit_mod_for_category("accessory.belt", "explicit.stat_2582079000"),
        "Dead 1.0 Belt explicit.stat_2582079000 (AdditionalCharm1/2) must be rejected for accessory.belt"
    );
    assert!(
        !is_invalid_1_0_explicit_mod_for_category("accessory.belt", "implicit.stat_1416292992"),
        "Real Belt implicit.stat_1416292992 must remain valid for accessory.belt"
    );
}

#[test]
fn v860_shield_subtypes_and_quarterstaff_categories_local_block_and_shopper() {
    let catalog = Trade2StatCatalog::global();
    assert!(catalog.total_entries >= 9000);

    // 1. PR #2844 Trade 2 category mappings
    assert_eq!(item_type_to_trade_category("Tower Shield", "Armour"), "armour.shield");
    assert_eq!(item_type_to_trade_category("Crest Shield", "Armour/Energy Shield"), "armour.shield");
    assert_eq!(item_type_to_trade_category("Targe", "Armour/Evasion"), "armour.shield");
    assert_eq!(item_type_to_trade_category("Buckler", "Evasion"), "armour.buckler");
    assert_eq!(item_type_to_trade_category("Quarterstaff", ""), "weapon.warstaff");

    // 2. Local Block Chance hash preference + 1-socket corrupted check on all shield subtypes
    for (item_type, base_name) in [
        ("Tower Shield", "Splintered Tower Shield"),
        ("Crest Shield", "Omen Crest Shield"),
        ("Targe", "Hardwood Targe"),
        ("Buckler", "Leather Buckler"),
    ] {
        let shield = PobParsedItemInfo {
            name: "Bulwark Guard".into(),
            title: "Bulwark Guard".into(),
            base_name: base_name.into(),
            rarity: "RARE".into(),
            item_type: item_type.into(),
            item_level: 78,
            sockets: 2,
            armour: Some(PobParsedArmourInfo {
                armour: 120,
                evasion: 40,
                energy_shield: 30,
                ward: 0,
                block_chance: 32.0,
            }),
            mod_lines: vec![PobParsedModLine {
                line: "38% increased Block chance".into(),
                category: "explicit".into(),
                parsed: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(
            should_prefer_local(&shield, "38% increased Block chance"),
            "{item_type} must prefer local Block Chance"
        );
        let matched = match_item_mods_to_trade2(&shield);
        let blk = matched
            .iter()
            .find(|m| m.raw_line.contains("Block chance"))
            .unwrap_or_else(|| panic!("{item_type} Block chance must match"));
        assert_eq!(
            blk.stat_id, "explicit.stat_2481353198",
            "{item_type} Block chance must resolve to local explicit.stat_2481353198"
        );

        let eq_defs = build_equipment_filter_defaults(&shield);
        assert!(
            eq_defs.iter().any(|d| d.key == "rune_sockets" && d.default_checked),
            "2-socket corrupted {item_type} (1-socket base) must auto-check rune_sockets"
        );
    }

    // Quarterstaff is a 2-socket base: 2 sockets -> not auto-checked, 3 sockets -> auto-checked
    let qstaff_2s = PobParsedItemInfo {
        name: "Storm Pillar".into(),
        title: "Storm Pillar".into(),
        base_name: "Gothic Quarterstaff".into(),
        rarity: "RARE".into(),
        item_type: "Quarterstaff".into(),
        item_level: 78,
        sockets: 2,
        ..Default::default()
    };
    let qs2_defs = build_equipment_filter_defaults(&qstaff_2s);
    assert!(qs2_defs.iter().any(|d| d.key == "rune_sockets" && !d.default_checked));
    let mut qstaff_3s = qstaff_2s;
    qstaff_3s.sockets = 3;
    let qs3_defs = build_equipment_filter_defaults(&qstaff_3s);
    assert!(qs3_defs.iter().any(|d| d.key == "rune_sockets" && d.default_checked));

    // 3. Shopper prompts for Targe / Tower Shield / Crest Shield
    let p_targe = parse_shopper_prompt(
        "targe with life and block under 10ex",
        "Weapon 1",
        70,
        300.0,
        20.0,
        Some("weapon.onemace"),
        None,
    );
    assert_eq!(p_targe.slot, "Weapon 2");
    assert_eq!(p_targe.item_category.as_deref(), Some("Targe"));
    assert_eq!(p_targe.trade_api_category.as_deref(), Some("armour.shield"));
    assert_eq!(p_targe.max_price_ex, Some(10.0));
    assert!(
        p_targe.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_3299347043"),
        "Targe shopper prompt must extract +Max Life"
    );
    assert!(
        p_targe.wanted_mods.iter().any(|m| m.stat_id == "explicit.stat_2481353198"),
        "Targe shopper prompt must extract local Block Chance (explicit.stat_2481353198)"
    );

    let p_tower = parse_shopper_prompt(
        "tower shield with life under 15ex",
        "Weapon 1",
        70,
        300.0,
        20.0,
        Some("weapon.onemace"),
        None,
    );
    assert_eq!(p_tower.slot, "Weapon 2");
    assert_eq!(p_tower.item_category.as_deref(), Some("Tower Shield"));
    assert_eq!(p_tower.trade_api_category.as_deref(), Some("armour.shield"));

    let p_crest = parse_shopper_prompt(
        "crest shield with energy shield under 15ex",
        "Weapon 1",
        70,
        300.0,
        20.0,
        Some("weapon.onemace"),
        None,
    );
    assert_eq!(p_crest.slot, "Weapon 2");
    assert_eq!(p_crest.item_category.as_deref(), Some("Crest Shield"));
    assert_eq!(p_crest.trade_api_category.as_deref(), Some("armour.shield"));
}

fn make_test_sheet(class_name: &str, level: u32, metrics: PobOutputMetrics) -> PobCharacterSheet {
    PobCharacterSheet {
        class_name: class_name.to_string(),
        ascendancy_name: String::new(),
        level,
        tree_version: "0_4".to_string(),
        allocated_passives: 70,
        allocated_ascendancy: 6,
        clear_skill_name: "Rapid Shot".to_string(),
        boss_skill_name: None,
        boss_dps: None,
        boss_dps_single_frag: None,
        boss_pulse_dps: None,
        boss_proj_count: None,
        boss_dps_merged: None,
        metrics,
        equipped_slots: std::collections::BTreeMap::new(),
        active_slots: vec![
            "Weapon 1".into(),
            "Weapon 2".into(),
            "Helmet".into(),
            "Body Armour".into(),
            "Gloves".into(),
            "Boots".into(),
            "Amulet".into(),
            "Ring 1".into(),
            "Ring 2".into(),
            "Belt".into(),
        ],
        weapon_2_locked: false,
        skills: Vec::new(),
        config: PobCombatConfig::default(),
        sync_ms: 0,
    }
}

#[test]
fn v870_diagnose_build_issues_covers_resists_ci_attrs_spirit_regen_mana_and_boots_ms() {
    use std::collections::BTreeMap;

    // 1. Lee's Lich / endgame profile: 29% Fire Res, -19 Spirit, Int 41/38 tight,
    //    Berserk -18.5/s net life regen, Mana drain -14/s, 0% MS Boots!
    let mut m = PobOutputMetrics::default();
    m.fire_res = 29;
    m.fire_res_max = 75;
    m.cold_res = 75;
    m.cold_res_max = 75;
    m.light_res = 75;
    m.light_res_max = 75;
    m.chaos_res = -10;
    m.str = 140;
    m.req_str = 100;
    m.dex = 120;
    m.req_dex = 90;
    m.intel = 41;
    m.req_int = 38;
    m.spirit = 100;
    m.spirit_reserved_strict = 119;
    m.spirit_unreserved_strict = -19;
    m.life_regen_net = -18.5;
    m.life_degen = 25.0;
    m.mana = 450;
    m.mana_cost_per_sec = 26.0;
    m.boss_mana_recovery = 12.0;
    m.mana_sustain_net = -14.0;
    m.life = 1900;
    m.energy_shield = 150;
    m.worst_max_hit = 3800;
    m.hit_chance = 91.5;
    m.item_attr_req_mult = 1.0;
    m.weapon_attr_req_mult = 1.0;

    let mut sheet = make_test_sheet("Witch", 75, m);
    sheet.equipped_slots.insert(
        "Boots".into(),
        PobEquippedSlotSummary {
            name: "Slow Boots".into(),
            base_name: "Embossed Boots".into(),
            rarity: "RARE".into(),
            item_level: 72,
            item_type: "Boots".into(),
            ..Default::default()
        },
    );
    let mut gear_raw = BTreeMap::new();
    gear_raw.insert(
        "Boots".to_string(),
        "Rarity: Rare\nSlow Boots\nEmbossed Boots\n--------\n+65 to maximum Life\n+25% to Cold Resistance".to_string(),
    );

    let diag = diagnose_build_issues_with_gear(&sheet, Some(&gear_raw));
    assert!(diag.ok);
    assert!(diag.health_score < 50.0);

    let fire = diag.issues.iter().find(|i| i.id == "res_fire").expect("Fire Res deficit");
    assert_eq!(fire.severity, "critical");
    assert_eq!(fire.deficit_val, 46.0);
    assert_eq!(fire.suggested_mods[0].stat_id, "explicit.stat_3372524247");
    assert_eq!(fire.suggested_mods[0].min, Some(35.0));

    let chaos = diag.issues.iter().find(|i| i.id == "res_chaos").expect("Chaos Res issue");
    assert_eq!(chaos.severity, "high");
    assert_eq!(chaos.suggested_mods[0].stat_id, "explicit.stat_2923486259");

    let int_tight = diag.issues.iter().find(|i| i.id == "attr_tight_int").expect("Tight Int 41/38");
    assert_eq!(int_tight.severity, "high");
    assert_eq!(int_tight.kind, "attr_tight");

    let spirit = diag.issues.iter().find(|i| i.id == "spirit_deficit").expect("Spirit -19 deficit");
    assert_eq!(spirit.severity, "critical");
    assert_eq!(spirit.suggested_min_spirit, Some(34.0));
    assert!(spirit.recommended_slots.contains(&"Amulet".to_string()));
    assert!(spirit.recommended_slots.contains(&"Body Armour".to_string()));
    assert!(spirit.recommended_slots.contains(&"Weapon 2".to_string()));

    let regen = diag.issues.iter().find(|i| i.id == "life_regen_negative").expect("Negative net life regen");
    assert_eq!(regen.severity, "critical");

    let mana = diag.issues.iter().find(|i| i.id == "mana_sustain").expect("Mana sustain drain");
    assert_eq!(mana.severity, "high");

    let boots = diag.issues.iter().find(|i| i.id == "boots_ms").expect("0% MS Boots");
    assert_eq!(boots.severity, "critical");
    assert_eq!(boots.suggested_mods[0].stat_id, "explicit.stat_2250533757");
    assert_eq!(boots.suggested_mods[0].min, Some(30.0));

    assert!(diag.issues.iter().any(|i| i.id == "hit_chance" && i.severity == "high"));
    assert!(diag.issues.iter().any(|i| i.id == "ehp_pool" && i.severity == "high"));

    // Verify sorting: all criticals precede highs precede mediums
    let ranks: Vec<u8> = diag
        .issues
        .iter()
        .map(|i| match i.severity.as_str() {
            "critical" => 3,
            "high" => 2,
            _ => 1,
        })
        .collect();
    for w in ranks.windows(2) {
        assert!(w[0] >= w[1], "Issues must be sorted critical > high > medium: {:?}", ranks);
    }

    // 2. Chaos Inoculation skips Chaos Res, and Blood Magic (mana == 0) skips Mana Sustain!
    let mut ci_m = PobOutputMetrics::default();
    ci_m.is_chaos_inoculation = true;
    ci_m.fire_res = 75;
    ci_m.fire_res_max = 75;
    ci_m.cold_res = 75;
    ci_m.cold_res_max = 75;
    ci_m.light_res = 75;
    ci_m.light_res_max = 75;
    ci_m.chaos_res = 100;
    ci_m.life = 1;
    ci_m.energy_shield = 6000;
    ci_m.worst_max_hit = 12000;
    ci_m.mana = 0;
    ci_m.mana_cost_per_sec = 20.0;
    ci_m.mana_sustain_net = -20.0;
    ci_m.hit_chance = 100.0;
    let ci_sheet = make_test_sheet("Sorceress", 85, ci_m);
    let ci_diag = diagnose_build_issues(&ci_sheet);
    assert!(!ci_diag.issues.iter().any(|i| i.id == "res_chaos"), "CI must skip Chaos Res");
    assert!(!ci_diag.issues.iter().any(|i| i.id == "mana_sustain"), "Blood Magic / 0 mana must skip Mana Sustain");
    assert_eq!(ci_diag.health_score, 100.0);
}

#[test]
fn v870_compute_safe_slot_attr_ceilings_honors_int_cap_ignore_melee_and_jewellery() {
    let mut m = PobOutputMetrics::default();
    m.str = 180;
    m.dex = 95;
    m.intel = 41;
    m.item_attr_req_mult = 1.0;
    m.weapon_attr_req_mult = 1.0;

    let mut duelist = make_test_sheet("Duelist", 78, m.clone());
    duelist.equipped_slots.insert(
        "Weapon 1".into(),
        PobEquippedSlotSummary {
            name: "Blade".into(),
            base_name: "Shortsword".into(),
            rarity: "RARE".into(),
            item_level: 78,
            item_type: "One Hand Sword".into(),
            ..Default::default()
        },
    );

    // 1. Int 41 Duelist on Helmet -> int_max = 41
    let helm_c = compute_safe_slot_attr_ceilings(&duelist, "Helmet", None, None, None, Some(78));
    assert_eq!(helm_c.lvl_max, Some(78));
    assert_eq!(helm_c.str_max, Some(180));
    assert_eq!(helm_c.dex_max, Some(95));
    assert_eq!(helm_c.int_max, Some(41));

    // Lua slot_free override takes precedence when provided
    let helm_free = compute_safe_slot_attr_ceilings(&duelist, "Helmet", Some(160.0), Some(80.0), Some(32.0), Some(78));
    assert_eq!(helm_free.str_max, Some(160));
    assert_eq!(helm_free.dex_max, Some(80));
    assert_eq!(helm_free.int_max, Some(32));

    // 2. ignore_attr_req omits attr ceilings completely
    let mut ign_sheet = duelist.clone();
    ign_sheet.metrics.ignore_attr_req = true;
    let ign_c = compute_safe_slot_attr_ceilings(&ign_sheet, "Body Armour", None, None, None, Some(78));
    assert_eq!(ign_c.str_max, None);
    assert_eq!(ign_c.dex_max, None);
    assert_eq!(ign_c.int_max, None);
    assert_eq!(ign_c.lvl_max, Some(78));

    // 3. str_satisfies_melee uses Str ceiling (180) for melee weapon Dex & Int!
    let mut melee_sheet = duelist.clone();
    melee_sheet.metrics.str_satisfies_melee = true;
    let wep_c = compute_safe_slot_attr_ceilings(&melee_sheet, "Weapon 1", None, None, None, Some(78));
    assert_eq!(wep_c.str_max, Some(180));
    assert_eq!(wep_c.dex_max, Some(180));
    assert_eq!(wep_c.int_max, Some(180));

    // 4. Giant's Blood 3.0x weapon_attr_req_mult divides Weapon 1 Str ceiling by 3 (180 / 3 = 60)!
    let mut gb_sheet = duelist.clone();
    gb_sheet.metrics.weapon_attr_req_mult = 3.0;
    let gb_c = compute_safe_slot_attr_ceilings(&gb_sheet, "Weapon 1", None, None, None, Some(78));
    assert_eq!(gb_c.str_max, Some(60));
    assert_eq!(gb_c.dex_max, Some(31));

    // 5. Rings / Amulets / Belts / Jewels / Flasks / Charms NEVER emit str/dex/int ceilings!
    for no_attr_slot in ["Ring 1", "Ring 2", "Amulet", "Belt", "Jewel 1", "Flask 1", "Charm 1"] {
        let c = compute_safe_slot_attr_ceilings(&duelist, no_attr_slot, None, None, None, Some(78));
        assert_eq!(c.str_max, None, "{no_attr_slot} must omit str_max");
        assert_eq!(c.dex_max, None, "{no_attr_slot} must omit dex_max");
        assert_eq!(c.int_max, None, "{no_attr_slot} must omit int_max");
        assert_eq!(c.lvl_max, Some(78));
    }
}

#[test]
fn v870_direct_single_item_trade_url_gzip_base64url_roundtrip_rare_and_unique() {
    let catalog = Trade2StatCatalog::global();
    assert!(catalog.total_entries >= 9000);

    // 1. Rare Boots: omits `name`, includes `account.input`, exact price/currency, `type_filters.ilvl`,
    //    `misc_filters.corrupted`, `equipment_filters.rune_sockets`, and <= 2 explicit tiebreakers!
    let rare_boots = crate::pob_engine::trade2_live::Trade2UpgradeCandidate {
        id: "rare_1".into(),
        item_raw: "Rarity: Rare\nWind Stride\nEmbossed Boots\nEvasion: 145\nItem Level: 79\nSockets: S\nImplicits: 0\n{enchant}{rune}+12% to Fire Resistance\n30% increased Movement Speed\n+74 to maximum Life\n+38% to Fire Resistance\n+22% to Cold Resistance".into(),
        item_name: "Wind Stride Embossed Boots".into(),
        raw_name: "Wind Stride".into(),
        base_type: "Embossed Boots".into(),
        rarity: "Rare".into(),
        price: 15.0,
        currency: "exalted".into(),
        display: "15 ex".into(),
        exalted_equiv: Some(15.0),
        account_name: "ExileSeller#4201".into(),
        instant_buyout: true,
        corrupted: false,
        ilvl: 79,
        req_level: 65,
        sockets: 1,
        ..Default::default()
    };

    let url = build_direct_single_item_trade_url(&rare_boots, "Conquerors of Wraeclast", &catalog);
    assert!(
        url.starts_with("https://www.pathofexile.com/trade2/search/poe2/Conquerors%20of%20Wraeclast/H4sI"),
        "Direct link must use native Gzip+Base64URL H4sI format: {url}"
    );
    let token = url.rsplit('/').next().unwrap();
    let decoded = decode_direct_trade_url_token(token).expect("H4sI token must decode cleanly to JSON");

    assert_eq!(decoded["status"]["option"], json!("securable"));
    assert_eq!(decoded["type"], json!("Embossed Boots"));
    assert!(decoded.get("name").is_none(), "Rare item must NOT emit `name`!");
    assert_eq!(
        decoded["filters"]["trade_filters"]["filters"]["account"]["input"],
        json!("ExileSeller#4201")
    );
    assert!(
        decoded["filters"]["trade_filters"]["filters"]["account"]
            .get("option")
            .is_none(),
        "Seller account MUST use `input`, NEVER `option`!"
    );
    assert_eq!(
        decoded["filters"]["trade_filters"]["filters"]["price"],
        json!({ "option": "exalted", "min": 15, "max": 15 })
    );
    assert_eq!(
        decoded["filters"]["type_filters"]["filters"]["ilvl"],
        json!({ "min": 79, "max": 79 })
    );
    assert_eq!(
        decoded["filters"]["misc_filters"]["filters"]["corrupted"]["option"],
        json!("false")
    );
    assert_eq!(
        decoded["filters"]["equipment_filters"]["filters"]["rune_sockets"],
        json!({ "min": 1, "max": 1 })
    );
    let tb = decoded["stats"][0]["filters"].as_array().unwrap();
    assert_eq!(tb.len(), 2, "Must pick top 2 explicit tiebreakers: {tb:?}");
    assert_eq!(tb[0]["id"], json!("explicit.stat_2250533757"));
    assert_eq!(tb[0]["value"], json!({ "min": 30, "max": 30 }));
    assert_eq!(tb[1]["id"], json!("explicit.stat_3299347043"));
    assert_eq!(tb[1]["value"], json!({ "min": 74, "max": 74 }));

    // 2. Unique Belt: MUST include `name` = raw_name ("Ingenuity") + `type` = "Utility Belt" + corrupted true!
    let unique_belt = crate::pob_engine::trade2_live::Trade2UpgradeCandidate {
        id: "uniq_1".into(),
        item_raw: "Rarity: Unique\nIngenuity\nUtility Belt\nItem Level: 82\nImplicits: 0\n+25% to Fire Resistance\nCorrupted".into(),
        item_name: "Ingenuity Utility Belt".into(),
        raw_name: "Ingenuity".into(),
        base_type: "Utility Belt".into(),
        rarity: "Unique".into(),
        price: 5.0,
        currency: "divine".into(),
        display: "5 div".into(),
        exalted_equiv: Some(1500.0),
        account_name: "BossFarmer#77".into(),
        instant_buyout: false,
        corrupted: true,
        ilvl: 82,
        req_level: 60,
        sockets: 0,
        ..Default::default()
    };
    let u_url = build_direct_single_item_trade_url(&unique_belt, "Standard", &catalog);
    let u_decoded = decode_direct_trade_url_token(u_url.rsplit('/').next().unwrap()).unwrap();
    assert_eq!(u_decoded["status"]["option"], json!("any"));
    assert_eq!(u_decoded["name"], json!("Ingenuity"));
    assert_eq!(u_decoded["type"], json!("Utility Belt"));
    assert_eq!(u_decoded["filters"]["misc_filters"]["filters"]["corrupted"]["option"], json!("true"));
    assert!(
        u_decoded["filters"].get("equipment_filters").is_none(),
        "0 sockets must omit rune_sockets filter"
    );
}

#[test]
fn v870_dead_weapon_flat_crit_query_sorts_native_divine_floors_jewel_base_and_relaxation() {
    use crate::pob_engine::trade2_live::{
        resolve_search_val_after_retry, try_relax_zero_result_query,
    };

    // 1. Dead 1.0 explicit weapon flat crit `explicit.stat_518292764` rejected on all weapons,
    //    while `explicit.stat_2375316951` and `rune.stat_518292764` pass!
    for wcat in [
        "weapon.crossbow",
        "weapon.bow",
        "weapon.onesword",
        "weapon.twomace",
        "weapon.wand",
        "weapon.warstaff",
    ] {
        assert!(
            is_invalid_1_0_explicit_mod_for_category(wcat, "explicit.stat_518292764"),
            "Dead explicit.stat_518292764 must be blocked for {wcat}"
        );
        assert!(
            !is_invalid_1_0_explicit_mod_for_category(wcat, "explicit.stat_2375316951"),
            "Valid weapon increased crit explicit.stat_2375316951 must pass for {wcat}"
        );
        assert!(
            !is_invalid_1_0_explicit_mod_for_category(wcat, "rune.stat_518292764"),
            "Valid rune.stat_518292764 must NEVER be blocked for {wcat}"
        );
    }

    // 2. Bug 1: Budgeted non-attack slots NEVER sort `price: desc` + emit req_filters.{lvl,str,dex,int}!
    let boots_w = PobSlotWeightsResult {
        slot_name: "Boots".into(),
        item_category: "Boots".into(),
        trade_api_category: "armour.boots".into(),
        mode: "auto_fix".into(),
        tested_mods: 3,
        equipped_name: "Slow Boots".into(),
        blank_delta_dps_pct: 0.0,
        blank_delta_ehp_pct: 0.0,
        equipped_over_blank_dps_pct: 0.0,
        equipped_over_blank_ehp_pct: 0.0,
        equipped_over_blank_max_hit_pct: 0.0,
        slot_free_str: Some(120.0),
        slot_free_dex: Some(95.0),
        slot_free_int: Some(41.0),
        recommended_jewel_base: None,
        weights: vec![
            PobStatWeight {
                stat_id: "explicit.stat_2250533757".into(),
                text: "#% increased Movement Speed".into(),
                test_val: 30.0,
                total_gain_pct: 25.0,
                weight_per_point: 0.83,
                dps_pct: 0.0,
                ehp_pct: 25.0,
                worst_max_hit_pct: 0.0,
            },
            PobStatWeight {
                stat_id: "explicit.stat_3372524247".into(),
                text: "#% to Fire Resistance".into(),
                test_val: 35.0,
                total_gain_pct: 22.0,
                weight_per_point: 0.62,
                dps_pct: 0.0,
                ehp_pct: 22.0,
                worst_max_hit_pct: 22.0,
            },
            PobStatWeight {
                stat_id: "explicit.stat_3299347043".into(),
                text: "# to maximum Life".into(),
                test_val: 80.0,
                total_gain_pct: 12.0,
                weight_per_point: 0.15,
                dps_pct: 0.0,
                ehp_pct: 12.0,
                worst_max_hit_pct: 12.0,
            },
        ],
        calc_ms: 5,
        cached: false,
        error: None,
        ..Default::default()
    };
    let q_boots = build_public_market_upgrade_query(
        &boots_w,
        "Conquerors of Wraeclast",
        &Trade2QueryOptions {
            max_level: Some(75),
            req_str_max: Some(120),
            req_dex_max: Some(95),
            req_int_max: Some(41),
            max_price: Some(2),
            max_price_currency: Some("divine".into()),
            non_unique_only: true,
            ..Default::default()
        },
    );
    assert_eq!(
        q_boots.query_json["sort"],
        json!({ "price": "asc" }),
        "Bug 1: Budgeted non-attack slot MUST sort price: asc (NEVER price: desc!)"
    );
    assert_eq!(
        q_boots.query_json["query"]["filters"]["trade_filters"]["filters"]["price"],
        json!({ "option": "divine", "max": 2 }),
        "Bug 6: Native divine currency filter must be passed directly to GGG"
    );
    assert_eq!(
        q_boots.query_json["query"]["filters"]["req_filters"]["filters"],
        json!({ "lvl": { "max": 75 }, "str": { "max": 120 }, "dex": { "max": 95 }, "int": { "max": 41 } })
    );
    // Smart floor injected on Boots MS in count group when budget >= 1 div
    let boots_filters = q_boots.query_json["query"]["stats"][0]["filters"].as_array().unwrap();
    assert_eq!(boots_filters[0]["value"]["min"], json!(25.0));

    // 3. Bug 2: Shopper un-numbered wantedMods with budget >= 20 Ex get smart floors (MS >= 25, Life >= 50, Res >= 20, Spirit >= 30)!
    let unnumbered_mods = vec![
        ShopperWantedMod {
            stat_id: "explicit.stat_2250533757".into(),
            label: "Move Speed".into(),
            min: None,
            max: None,
            raw_term: "move speed".into(),
        },
        ShopperWantedMod {
            stat_id: "explicit.stat_3299347043".into(),
            label: "+Max Life".into(),
            min: None,
            max: None,
            raw_term: "life".into(),
        },
        ShopperWantedMod {
            stat_id: "explicit.stat_3372524247".into(),
            label: "Fire Res".into(),
            min: None,
            max: None,
            raw_term: "fire res".into(),
        },
    ];
    let q_shop = build_shopper_trade2_query(
        "armour.boots",
        &unnumbered_mods,
        None,
        "Conquerors of Wraeclast",
        &Trade2QueryOptions {
            max_level: Some(75),
            max_price: Some(50),
            max_price_currency: Some("exalted".into()),
            non_unique_only: true,
            ..Default::default()
        },
    );
    let sf = q_shop.query_json["query"]["stats"][0]["filters"].as_array().unwrap();
    assert_eq!(sf[0]["value"]["min"], json!(25.0));
    assert_eq!(sf[1]["value"]["min"], json!(50.0));
    assert_eq!(sf[2]["value"]["min"], json!(20.0));

    // 4. Jewel base support (`Ruby` -> `type: "Ruby"`, `category: "jewel"`)
    let q_jewel = build_shopper_trade2_query(
        "jewel",
        &[ShopperWantedMod {
            stat_id: "explicit.stat_3299347043".into(),
            label: "+Max Life".into(),
            min: None,
            max: None,
            raw_term: "life".into(),
        }],
        None,
        "Conquerors of Wraeclast",
        &Trade2QueryOptions {
            jewel_base: Some("Ruby".into()),
            non_unique_only: true,
            ..Default::default()
        },
    );
    assert_eq!(q_jewel.query_json["query"]["type"], json!("Ruby"));
    assert_eq!(
        q_jewel.query_json["query"]["filters"]["type_filters"]["filters"]["category"]["option"],
        json!("jewel")
    );

    // 5. Bug 5: 1-2 un-numbered `and` filters relax to `count min: 1` on total == 0!
    let mut q_two_and = json!({
        "query": {
            "status": { "option": "securable" },
            "stats": [{
                "type": "and",
                "filters": [
                    { "id": "explicit.stat_3372524247" },
                    { "id": "explicit.stat_4220027924" }
                ]
            }]
        },
        "sort": { "price": "asc" }
    });
    let note = try_relax_zero_result_query(&mut q_two_and).expect("2 un-numbered AND filters must relax");
    assert!(!note.is_empty());
    assert_eq!(q_two_and["query"]["stats"][0]["type"], json!("count"));
    assert_eq!(q_two_and["query"]["stats"][0]["value"]["min"], json!(1));

    // 6. Bug 4: Preserve attempt-0 `total: 0` when attempt-1 breaks on cooldown!
    let attempt0_zero = json!({ "id": "abc123", "total": 0, "result": [] });
    let (resolved, res_note) = resolve_search_val_after_retry(
        None,
        Some(attempt0_zero.clone()),
        Some("should clear".into()),
    )
    .expect("Bug 4: valid attempt-0 total: 0 must NOT be lost on cooldown break");
    assert_eq!(resolved["total"], json!(0));
    assert_eq!(resolved["id"], json!("abc123"));
    assert!(res_note.is_none());
}

#[test]
fn v870_synergy_diagnosis_focus_spirit_leech_anoint_and_slot_ranking() {
    use std::collections::BTreeMap;

    // 1. Lich Wand+Focus: -19 Spirit (Focus MUST NOT be in recommended_slots!),
    //    59% Fire Res where Boots already has 40% Fire Res + Gloves is Unique -> Ring 1 ranks #1!,
    //    and unanointed rare Amulet triggers `amulet_no_anoint`!
    let mut m = PobOutputMetrics::default();
    m.fire_res = 59;
    m.fire_res_max = 75;
    m.cold_res = 75;
    m.cold_res_max = 75;
    m.light_res = 75;
    m.light_res_max = 75;
    m.chaos_res = 48; // within 2% of 50% -> must NOT emit noisy res_chaos!
    m.life = 1600;
    m.energy_shield = 7200;
    m.worst_max_hit = 7100;
    m.worst_max_hit_type = "Chaos".into();
    m.spirit = 151;
    m.spirit_reserved_strict = 170;
    m.spirit_unreserved_strict = -19;

    let mut sheet = make_test_sheet("Witch", 86, m);
    sheet.equipped_slots.insert(
        "Weapon 1".into(),
        PobEquippedSlotSummary {
            name: "Pain Needle".into(),
            rarity: "RARE".into(),
            item_type: "Wand".into(),
            ..Default::default()
        },
    );
    sheet.equipped_slots.insert(
        "Weapon 2".into(),
        PobEquippedSlotSummary {
            name: "Brood Star".into(),
            rarity: "RARE".into(),
            item_type: "Focus".into(),
            ..Default::default()
        },
    );
    sheet.equipped_slots.insert(
        "Gloves".into(),
        PobEquippedSlotSummary {
            name: "Doedre's Tenure".into(),
            rarity: "UNIQUE".into(),
            item_type: "Gloves".into(),
            ..Default::default()
        },
    );
    sheet.equipped_slots.insert(
        "Boots".into(),
        PobEquippedSlotSummary {
            name: "Fast Boots".into(),
            rarity: "RARE".into(),
            item_type: "Boots".into(),
            ..Default::default()
        },
    );
    sheet.equipped_slots.insert(
        "Ring 1".into(),
        PobEquippedSlotSummary {
            name: "Plain Ring".into(),
            rarity: "RARE".into(),
            item_type: "Ring".into(),
            ..Default::default()
        },
    );
    for (sl, nm, ty) in [
        ("Ring 2", "Fire Ring", "Ring"),
        ("Belt", "Fire Belt", "Belt"),
        ("Helmet", "Fire Helm", "Helmet"),
        ("Body Armour", "Plain Robe", "Body Armour"),
        ("Amulet", "Fate Idol", "Amulet"),
    ] {
        sheet.equipped_slots.insert(
            sl.into(),
            PobEquippedSlotSummary {
                name: nm.into(),
                rarity: "RARE".into(),
                item_type: ty.into(),
                ..Default::default()
            },
        );
    }
    let mut raw = BTreeMap::new();
    raw.insert(
        "Boots".into(),
        "Rarity: Rare\nFast Boots\nSandals\n--------\n30% increased Movement Speed\n+40% to Fire Resistance".into(),
    );
    raw.insert(
        "Ring 1".into(),
        "Rarity: Rare\nPlain Ring\nPearl Ring\n--------\n+55 to maximum Life\n12% increased Cast Speed".into(),
    );
    raw.insert(
        "Ring 2".into(),
        "Rarity: Rare\nFire Ring\nRuby Ring\n--------\n+30% to Fire Resistance".into(),
    );
    raw.insert(
        "Belt".into(),
        "Rarity: Rare\nFire Belt\nPlate Belt\n--------\n+25% to Fire Resistance".into(),
    );
    raw.insert(
        "Helmet".into(),
        "Rarity: Rare\nFire Helm\nTiara\n--------\n+25% to Fire Resistance".into(),
    );
    raw.insert(
        "Body Armour".into(),
        "Rarity: Rare\nPlain Robe\nVile Robe\n--------\n+300 to maximum Energy Shield".into(),
    );
    raw.insert(
        "Amulet".into(),
        "Rarity: Rare\nFate Idol\nBloodstone Amulet\n--------\n+3 to Level of all Spell Skills\n+35 to Spirit".into(),
    );

    let diag = diagnose_build_issues_with_gear(&sheet, Some(&raw));
    let sp = diag.issues.iter().find(|i| i.id == "spirit_deficit").expect("spirit deficit");
    assert!(
        !sp.recommended_slots.contains(&"Weapon 2".to_string()),
        "Focus offhand cannot roll +Spirit and must NOT be recommended: {:?}",
        sp.recommended_slots
    );
    assert_eq!(sp.recommended_slots[0], "Body Armour", "Body Armour has 0 Spirit vs Amulet's +35 Spirit");
    assert_eq!(parse_slot_stat_contribution(&raw["Amulet"], "explicit.stat_3981240776"), 35.0);
    assert_eq!(parse_slot_stat_contribution(&raw["Boots"], "explicit.stat_3372524247"), 40.0);

    let fire = diag.issues.iter().find(|i| i.id == "res_fire").expect("fire res deficit");
    assert_eq!(fire.recommended_slots[0], "Ring 1", "Rare Ring 1 (0% Fire) must beat 40% Fire Boots and Unique Gloves");
    assert_eq!(fire.recommended_slots.last().map(String::as_str), Some("Gloves"), "Unique Gloves must rank last");
    assert!(!diag.issues.iter().any(|i| i.id == "res_chaos"), "48%/50% Chaos Res must NOT trigger pedantic noise");
    assert!(diag.issues.iter().any(|i| i.id == "amulet_no_anoint" && i.kind == "anoint"), "Unanointed Lv 86 Amulet must be flagged");

    // 2. Attack Leech Cyclone build: Blood Rage -29.3/s out-of-combat degen covered by 250/s Leech -> medium (not critical!),
    //    and Attack Mana Drain suggests Mana Leech (explicit.stat_707457662) rather than caster Mana Regen!
    let mut cm = PobOutputMetrics::default();
    cm.fire_res = 75;
    cm.fire_res_max = 75;
    cm.cold_res = 75;
    cm.cold_res_max = 75;
    cm.light_res = 75;
    cm.light_res_max = 75;
    cm.chaos_res = 49;
    cm.life = 2100;
    cm.worst_max_hit = 2561;
    cm.worst_max_hit_type = "Physical".into();
    cm.life_regen_net = -29.3;
    cm.life_leech_rate = 250.0;
    cm.mana = 400;
    cm.mana_cost_per_sec = 120.0;
    cm.mana_sustain_net = -40.0;
    cm.ele_dps_share = 0.2;
    let mut cyc = make_test_sheet("Duelist", 95, cm);
    cyc.equipped_slots.insert(
        "Weapon 1".into(),
        PobEquippedSlotSummary {
            name: "Behemoth Hunger".into(),
            rarity: "RARE".into(),
            item_type: "Two Hand Sword".into(),
            ..Default::default()
        },
    );
    let cyc_diag = diagnose_build_issues_with_gear(&cyc, None);
    let cyc_regen = cyc_diag.issues.iter().find(|i| i.id == "life_regen_negative").expect("leech-covered degen");
    assert_eq!(cyc_regen.severity, "medium", "Leech-covered Blood Rage degen must be medium, not critical");
    let cyc_mana = cyc_diag.issues.iter().find(|i| i.id == "mana_sustain").expect("mana drain");
    assert_eq!(cyc_mana.suggested_mods[0].stat_id, "explicit.stat_707457662", "Physical attack build must suggest Mana Leech");
    let cyc_ehp = cyc_diag.issues.iter().find(|i| i.id == "ehp_pool").expect("low phys hit");
    assert!(cyc_ehp.label.contains("Physical"), "EHP issue must name weakest hit channel: {}", cyc_ehp.label);

    // 3. Pure-elemental attack build (e.g. Lightning Crossbow): Mana Drain suggests Mana on Kill (explicit.stat_1368271171)!
    let mut xm = PobOutputMetrics::default();
    xm.fire_res = 75;
    xm.fire_res_max = 75;
    xm.cold_res = 75;
    xm.cold_res_max = 75;
    xm.light_res = 75;
    xm.light_res_max = 75;
    xm.chaos_res = 75;
    xm.life = 2800;
    xm.worst_max_hit = 5000;
    xm.mana = 500;
    xm.mana_cost_per_sec = 220.0;
    xm.mana_sustain_net = -180.0;
    xm.ele_dps_share = 0.98;
    let mut xbow = make_test_sheet("Mercenary", 95, xm);
    xbow.equipped_slots.insert(
        "Weapon 1".into(),
        PobEquippedSlotSummary {
            name: "Tempest Arc".into(),
            rarity: "RARE".into(),
            item_type: "Crossbow".into(),
            ..Default::default()
        },
    );
    let xbow_diag = diagnose_build_issues_with_gear(&xbow, None);
    let xbow_mana = xbow_diag.issues.iter().find(|i| i.id == "mana_sustain").expect("xbow mana drain");
    assert_eq!(xbow_mana.suggested_mods[0].stat_id, "explicit.stat_1368271171", "Pure-ele attack must suggest Mana on Kill");
}

#[test]
fn v880_two_step_unlock_planner_excludes_target_avoids_uniques_and_ignores_hard_blockers() {
    use std::collections::BTreeMap;

    let mut base_m = PobOutputMetrics::default();
    base_m.fire_res = 75;
    base_m.fire_res_max = 75;
    base_m.cold_res = 75;
    base_m.cold_res_max = 75;
    base_m.light_res = 75;
    base_m.light_res_max = 75;
    base_m.chaos_res = 20;
    base_m.str = 110;
    base_m.dex = 130;
    base_m.intel = 80;
    base_m.req_str = 100;
    base_m.req_dex = 120;
    base_m.req_int = 70;
    base_m.spirit = 120;
    base_m.spirit_unreserved_strict = 10;

    let mut sheet = make_test_sheet("Ranger", 85, base_m.clone());
    for (slot, rarity) in [
        ("Ring 1", "UNIQUE"),
        ("Ring 2", "RARE"),
        ("Belt", "RARE"),
        ("Helmet", "RARE"),
        ("Gloves", "RARE"),
        ("Boots", "RARE"),
        ("Amulet", "RARE"),
        ("Body Armour", "UNIQUE"),
    ] {
        sheet.equipped_slots.insert(
            slot.into(),
            PobEquippedSlotSummary {
                name: format!("Eq {slot}"),
                rarity: rarity.into(),
                item_type: slot.into(),
                ..Default::default()
            },
        );
    }
    let mut raw = BTreeMap::new();
    raw.insert("Ring 2".into(), "+12% to Fire Resistance\n+10 to Dexterity".into());
    raw.insert("Belt".into(), "+35% to Fire Resistance".into());
    raw.insert("Helmet".into(), "+30% to Fire Resistance".into());
    raw.insert("Gloves".into(), "+25% to Fire Resistance".into());
    raw.insert("Boots".into(), "+28% to Fire Resistance".into());
    raw.insert("Amulet".into(), "+20 to Spirit".into());

    // 1. Fire Res + Dex shortfall on Gloves -> picks Rare Ring 2 (lowest Fire Res + non-Unique), adds current contrib to search_min!
    let mut after_m = base_m.clone();
    after_m.fire_res = 55; // -20%
    after_m.dex = 102; // short 18 Dex vs 120 req
    let delta = PobSlotDelta {
        slot_name: "Gloves".into(),
        clear_dps_pct: 15.0,
        breaks_resist_cap: true,
        has_attr_blocker: true,
        after_metrics: after_m.clone(),
        ..Default::default()
    };
    let steps = compute_unlock_steps_for_candidate(
        &sheet,
        Some(&raw),
        &["Gloves"],
        &delta,
        &after_m,
        false,
        true,
    );
    assert_eq!(steps.len(), 2, "Expected Dex + Fire Res unlock steps, got: {steps:?}");
    assert_eq!(steps[0].issue_id, "attr_dex", "Critical attribute blocker must sort before resist");
    assert_eq!(steps[0].enabler_slot, "Amulet", "Amulet has 0 Dex vs Ring 2's +10 Dex and Unique Ring 1");
    assert_eq!(steps[0].needed_amount, 18.0);
    assert_eq!(steps[0].search_min, 18.0);

    assert_eq!(steps[1].issue_id, "res_fire");
    assert_eq!(steps[1].enabler_slot, "Ring 2", "Ring 2 (+12% Fire) beats Belt (+35%) and Unique Ring 1");
    assert_eq!(steps[1].needed_amount, 20.0);
    assert_eq!(steps[1].search_min, 32.0, "search_min must be current Ring 2 Fire Res (12) + shortfall (20) = 32");

    // 2. Multi-slot cart excluding Gloves + Ring 2 -> must NOT suggest Gloves or Ring 2!
    let cart_steps = compute_unlock_steps_for_candidate(
        &sheet,
        Some(&raw),
        &["Gloves", "Ring 2"],
        &delta,
        &after_m,
        false,
        false,
    );
    let fire_step = cart_steps.iter().find(|s| s.issue_id == "res_fire").expect("fire step");
    assert_ne!(fire_step.enabler_slot, "Gloves");
    assert_ne!(fire_step.enabler_slot, "Ring 2");

    // 3. Unfixable hard blockers (Level / Main Skill disabled / Offhand unequip) MUST return empty!
    let mut lvl_blocked = delta.clone();
    lvl_blocked.has_level_blocker = true;
    assert!(compute_unlock_steps_for_candidate(&sheet, Some(&raw), &["Gloves"], &lvl_blocked, &after_m, false, false).is_empty());

    let mut skill_blocked = delta.clone();
    skill_blocked.disables_main_skill = true;
    assert!(compute_unlock_steps_for_candidate(&sheet, Some(&raw), &["Gloves"], &skill_blocked, &after_m, false, false).is_empty());

    let mut off_blocked = delta.clone();
    off_blocked.unequips_offhand = true;
    assert!(compute_unlock_steps_for_candidate(&sheet, Some(&raw), &["Gloves"], &off_blocked, &after_m, false, false).is_empty());
}

#[test]
fn v881_math_unlock_clamp_sceptre_ctrl_alt_c_and_res_cap_guards() {
    use std::collections::BTreeMap;

    // 1. Ctrl+Alt+C roll ranges, negative modifiers, rune/enemy/presence/minion/ally exclusions, and Sceptre Spirit no-double-count
    let fire_raw = "\
+30(25-35)% to Fire Resistance (fractured)
-10(-15--5)% to all Elemental Resistances
Enemies in your Presence have -25% to Fire Resistance
{rune}+12% to Fire Resistance
+15% to Fire Resistance (rune)";
    assert_eq!(
        parse_slot_stat_contribution(fire_raw, "fire_res"),
        20.0,
        "Ctrl+Alt+C +30 minus -10 all res = 20; enemy/presence and rune lines must be ignored"
    );
    assert_eq!(
        parse_slot_stat_contribution(fire_raw, "pseudo.pseudo_total_fire_resistance"),
        20.0,
        "pseudo_total_fire_resistance must map to the same slot contribution"
    );
    assert_eq!(
        parse_slot_stat_contribution("-18% to Fire Resistance", "fire_res"),
        -18.0,
        "Negative explicit Fire Resistance must subtract rather than flip positive"
    );

    let attr_raw = "\
+18(15-20) to Intelligence (implicit)
-10 to Strength
+12(10-15) to all Attributes (crafted)
Allies in your Presence have +20 to Strength
{rune}+10 to Dexterity";
    let (s, d, i) = parse_flat_attr_bonuses_from_raw(attr_raw);
    assert_eq!((s, d, i), (2.0, 12.0, 30.0));
    assert_eq!(
        parse_slot_stat_contribution(attr_raw, "pseudo.pseudo_total_intelligence"),
        30.0
    );

    let boots_raw = "\
30(25-30)% increased Movement Speed (fractured)
Minions have 20% increased Movement Speed
10% increased Movement Speed (rune)";
    assert_eq!(parse_boots_move_speed_pct(boots_raw), 30.0);

    let sceptre_raw = "\
Rarity: RARE
Soul Sceptre
Spirit: 130 (augmented)
+30 to Spirit
30% increased Spirit";
    assert_eq!(
        parse_slot_stat_contribution(sceptre_raw, "spirit"),
        130.0,
        "Spirit: header must be authoritative and must not double-count explicit +30 to Spirit"
    );
    assert_eq!(
        parse_slot_stat_contribution(sceptre_raw, "equipment.spirit"),
        130.0
    );

    // 1b. PoB2 XML {range:R}+(lo-hi) rolled ranges & space-stripped slot keys ("Ring1" -> "Ring 1")!
    let pob_xml_ring = "\
Rarity: RARE
Golem Finger
Pearl Ring
Implicits: 1
{tags:caster_speed}{range:0}(7-10)% increased Cast Speed
{tags:cold_resistance,elemental_resistance}{suffix}{range:0.75}+(31-35)% to Cold Resistance
{tags:attribute}{suffix}{range:0.5}+(20-28) to Intelligence
{tags:attribute}{suffix}{range:1}+(10-14) to all Attributes";
    assert_eq!(parse_slot_stat_contribution(pob_xml_ring, "cold_res"), 34.0);
    assert_eq!(parse_slot_stat_contribution(pob_xml_ring, "int"), 38.0); // 24 + 14
    assert_eq!(parse_slot_stat_contribution(pob_xml_ring, "str"), 14.0);
    let mut ring1_compact = BTreeMap::new();
    ring1_compact.insert("Ring1".to_string(), pob_xml_ring.to_string());
    let mut xml_sheet = make_test_sheet("Witch", 85, {
        let mut m = PobOutputMetrics::default();
        m.fire_res = 75;
        m.cold_res = 75;
        m.light_res = 75;
        m.chaos_res = 20;
        m.fire_res_max = 75;
        m.cold_res_max = 75;
        m.light_res_max = 75;
        m.chaos_res_max = 75;
        m
    });
    xml_sheet.equipped_slots.insert(
        "Ring 1".into(),
        PobEquippedSlotSummary {
            name: "Golem Finger".into(),
            rarity: "RARE".into(),
            item_type: "Ring".into(),
            ..Default::default()
        },
    );
    let mut cold_after = xml_sheet.metrics.clone();
    cold_after.cold_res = 53; // -22% Cold Res deficit after Belt swap
    let cold_delta = PobSlotDelta {
        slot_name: "Belt".into(),
        verdict: "DOWNGRADE".into(),
        breaks_resist_cap: true,
        after_metrics: cold_after.clone(),
        ..Default::default()
    };
    let cold_steps = compute_unlock_steps_for_candidate(
        &xml_sheet,
        Some(&ring1_compact),
        &["Belt", "Ring 2", "Helmet", "Gloves", "Boots", "Body Armour", "Amulet"],
        &cold_delta,
        &cold_after,
        false,
        false,
    );
    let ring1_cold_step = cold_steps
        .iter()
        .find(|s| s.issue_id == "res_cold" && s.enabler_slot == "Ring 1")
        .expect("Ring 1 must emit feasible 56% Cold Res step (34 existing + 22 needed)");
    assert_eq!(ring1_cold_step.search_min, 56.0);

    // 2. Unlock steps: (a) impossible +100 Int returns 0 steps rather than clamping to 35,
    //    (b) search_min never drops <= cur_contrib (skips capped slots or returns 0 steps),
    //    (c) feasible Int emits canonical pseudo.pseudo_total_intelligence,
    //    (d) Sceptre Spirit emits equipment.spirit and intercepts into equipment_filters.spirit,
    //    (e) has_mana_blocker returns 0 steps.
    let mut base_m = PobOutputMetrics::default();
    base_m.fire_res = 75;
    base_m.fire_res_max = 75;
    base_m.cold_res = 75;
    base_m.cold_res_max = 75;
    base_m.light_res = 75;
    base_m.light_res_max = 75;
    base_m.chaos_res = 75;
    base_m.chaos_res_max = 75;
    base_m.str = 100;
    base_m.dex = 100;
    base_m.intel = 150;
    base_m.req_str = 80;
    base_m.req_dex = 80;
    base_m.req_int = 150;
    base_m.spirit = 180;
    base_m.spirit_unreserved_strict = 10;

    let mut sheet = make_test_sheet("Witch", 85, base_m.clone());
    for (slot, rarity, item_type) in [
        ("Ring 1", "RARE", "Ring"),
        ("Ring 2", "RARE", "Ring"),
        ("Amulet", "RARE", "Amulet"),
        ("Belt", "RARE", "Belt"),
        ("Gloves", "RARE", "Gloves"),
        ("Body Armour", "UNIQUE", "Body Armour"),
        ("Weapon 2", "RARE", "Sceptre"),
    ] {
        sheet.equipped_slots.insert(
            slot.into(),
            PobEquippedSlotSummary {
                name: format!("Eq {slot}"),
                rarity: rarity.into(),
                item_type: item_type.into(),
                ..Default::default()
            },
        );
    }

    let mut raw = BTreeMap::new();
    raw.insert("Ring 1".into(), "+40 to Intelligence".into());
    raw.insert("Ring 2".into(), "+40 to Intelligence".into());
    raw.insert("Amulet".into(), "+40 to Intelligence".into());
    raw.insert("Belt".into(), "+40 to Intelligence".into());
    raw.insert("Gloves".into(), "+40 to Intelligence".into());
    raw.insert("Weapon 2".into(), sceptre_raw.to_string());

    // (a) Impossible +100 Int deficit -> MUST return 0 steps (never clamp to 35!)
    let mut after_impossible = base_m.clone();
    after_impossible.intel = 50; // short 100 Int vs 150 req
    let delta_impossible = PobSlotDelta {
        slot_name: "Helmet".into(),
        clear_dps_pct: 20.0,
        has_attr_blocker: true,
        after_metrics: after_impossible.clone(),
        ..Default::default()
    };
    let steps_impossible = compute_unlock_steps_for_candidate(
        &sheet,
        Some(&raw),
        &["Helmet"],
        &delta_impossible,
        &after_impossible,
        false,
        true,
    );
    assert!(
        steps_impossible.is_empty(),
        "Impossible +100 Int must emit 0 unlock steps, got: {steps_impossible:?}"
    );

    // (b) Every attr slot already at +40 Int with +10 Int deficit -> 40+10=50 > 45 ceiling on all slots -> 0 steps (never <= cur_contrib!)
    let mut after_tight = base_m.clone();
    after_tight.intel = 140; // short 10 Int
    let delta_tight = PobSlotDelta {
        slot_name: "Helmet".into(),
        clear_dps_pct: 12.0,
        has_attr_blocker: true,
        after_metrics: after_tight.clone(),
        ..Default::default()
    };
    let steps_all_capped = compute_unlock_steps_for_candidate(
        &sheet,
        Some(&raw),
        &["Helmet"],
        &delta_tight,
        &after_tight,
        false,
        true,
    );
    assert!(
        steps_all_capped.is_empty(),
        "When every enabler slot exceeds single-slot ceiling (40+10>45), search_min must not clamp <= cur_contrib: {steps_all_capped:?}"
    );

    // Now lower Belt Int to +10 -> skips +40 slots and picks Belt with search_min = 20 (> 10) and pseudo stat ID!
    raw.insert("Belt".into(), "+10 to Intelligence".into());
    let steps_belt = compute_unlock_steps_for_candidate(
        &sheet,
        Some(&raw),
        &["Helmet"],
        &delta_tight,
        &after_tight,
        false,
        true,
    );
    assert_eq!(steps_belt.len(), 1);
    assert_eq!(steps_belt[0].enabler_slot, "Belt");
    assert_eq!(steps_belt[0].stat_id, "pseudo.pseudo_total_intelligence");
    assert_eq!(steps_belt[0].search_min, 20.0);
    assert!(steps_belt[0].search_min > 10.0);

    // (c) Sceptre Spirit unlock emits equipment.spirit with 130 + 30 = 160 (NOT explicit.stat_3981240776)
    let mut after_spirit = base_m.clone();
    after_spirit.spirit_unreserved_strict = -30;
    let delta_spirit = PobSlotDelta {
        slot_name: "Amulet".into(),
        clear_dps_pct: 15.0,
        has_spirit_blocker: true,
        after_metrics: after_spirit.clone(),
        ..Default::default()
    };
    let steps_spirit = compute_unlock_steps_for_candidate(
        &sheet,
        Some(&raw),
        &["Amulet"],
        &delta_spirit,
        &after_spirit,
        false,
        true,
    );
    assert_eq!(steps_spirit.len(), 1, "Expected Weapon 2 Sceptre Spirit unlock: {steps_spirit:?}");
    assert_eq!(steps_spirit[0].enabler_slot, "Weapon 2");
    assert_eq!(steps_spirit[0].stat_id, "equipment.spirit");
    assert_eq!(steps_spirit[0].search_min, 160.0);

    // Verify build_shopper_trade2_query routes equipment.spirit to equipment_filters.filters.spirit
    let sceptre_q = build_shopper_trade2_query(
        "weapon.sceptre",
        &[ShopperWantedMod {
            stat_id: "equipment.spirit".into(),
            label: "+Spirit".into(),
            min: Some(160.0),
            max: None,
            raw_term: "spirit".into(),
        }],
        None,
        "Standard",
        &Trade2QueryOptions::default(),
    );
    assert_eq!(
        sceptre_q.query_json["query"]["filters"]["equipment_filters"]["filters"]["spirit"]["min"]
            .as_f64(),
        Some(160.0),
        "equipment.spirit wanted_mod must populate equipment_filters.filters.spirit.min"
    );
    assert_eq!(
        sceptre_q.query_json["query"]["stats"][0]["filters"]
            .as_array()
            .map(|a| a.len()),
        Some(0),
        "equipment.spirit must NOT be emitted inside query.stats"
    );

    // Mana blocker guard: has_mana_blocker must return 0 unlock steps
    let mut mana_blocked = delta_tight.clone();
    mana_blocked.has_mana_blocker = true;
    assert!(
        compute_unlock_steps_for_candidate(
            &sheet,
            Some(&raw),
            &["Helmet"],
            &mana_blocked,
            &after_tight,
            false,
            false
        )
        .is_empty(),
        "has_mana_blocker must prevent 2-step unlock suggestions"
    );

    // 3. 4-Way Resist Cap Alignment: -5% max res (cap = 70), after.*_res_max, campaign cap break, non-CI Chaos cap drop
    let mut m_minus_max = base_m.clone();
    m_minus_max.fire_res = 70;
    m_minus_max.fire_res_max = 70;
    let sheet_minus_max = make_test_sheet("Witch", 85, m_minus_max.clone());
    let diag_minus_max = diagnose_build_issues_with_gear(&sheet_minus_max, None);
    assert!(
        !diag_minus_max.issues.iter().any(|i| i.id == "res_fire"),
        "70%/70% Fire Res (-5% max res) is capped and must not emit res_fire"
    );

    let mut m_65_of_70 = m_minus_max.clone();
    m_65_of_70.fire_res = 65;
    let diag_65_of_70 =
        diagnose_build_issues_with_gear(&make_test_sheet("Witch", 85, m_65_of_70), None);
    let fire_issue = diag_65_of_70
        .issues
        .iter()
        .find(|i| i.id == "res_fire")
        .expect("65%/70% Fire Res must emit res_fire");
    assert_eq!(fire_issue.deficit_val, 5.0, "Deficit against cap 70 must be 5, not 10");

    // evaluate_candidate_fixes with candidate lowering fire_res_max from 75 -> 70:
    // 70/70 is still capped (no false break), while 65/70 breaks against eff_cap=70!
    let base_diag = diagnose_build_issues_with_gear(&sheet, Some(&raw));
    let mut after_70_70 = base_m.clone();
    after_70_70.fire_res = 70;
    after_70_70.fire_res_max = 70;
    let ev_70_70 = evaluate_candidate_fixes(
        &sheet,
        &base_diag,
        "Ring 1",
        &PobSlotDelta::default(),
        &after_70_70,
        8.0,
        true,
        "",
    );
    assert!(
        !ev_70_70
            .issues_broken
            .iter()
            .any(|b| b.contains("Fire Res")),
        "70/70 after -5% max res must not falsely report Breaks Fire Res Cap: {:?}",
        ev_70_70.issues_broken
    );

    let mut after_65_70 = base_m.clone();
    after_65_70.fire_res = 65;
    after_65_70.fire_res_max = 70;
    let ev_65_70 = evaluate_candidate_fixes(
        &sheet,
        &base_diag,
        "Ring 1",
        &PobSlotDelta::default(),
        &after_65_70,
        8.0,
        true,
        "",
    );
    assert!(
        ev_65_70
            .issues_broken
            .iter()
            .any(|b| b.contains("Breaks Fire Res Cap (65%/70%)")),
        "65/70 must break against after.fire_res_max=70, got: {:?}",
        ev_65_70.issues_broken
    );

    // Campaign Lv 40: 75/75 -> 60/75 breaks cap just like Lua breaks_resist_cap
    let mut camp_sheet = make_test_sheet("Witch", 40, base_m.clone());
    camp_sheet.equipped_slots.insert(
        "Ring 2".into(),
        PobEquippedSlotSummary {
            name: "Eq Ring 2".into(),
            rarity: "RARE".into(),
            item_type: "Ring".into(),
            ..Default::default()
        },
    );
    let mut after_camp = base_m.clone();
    after_camp.fire_res = 60;
    let delta_camp = PobSlotDelta {
        slot_name: "Ring 1".into(),
        clear_dps_pct: 10.0,
        breaks_resist_cap: true,
        after_metrics: after_camp.clone(),
        ..Default::default()
    };
    let steps_camp = compute_unlock_steps_for_candidate(
        &camp_sheet,
        None,
        &["Ring 1"],
        &delta_camp,
        &after_camp,
        true,
        false,
    );
    let camp_fire = steps_camp
        .iter()
        .find(|s| s.issue_id == "res_fire")
        .expect("Campaign 75/75 -> 60/75 cap break must emit Fire Res step");
    assert_eq!(camp_fire.needed_amount, 15.0);
    assert_eq!(camp_fire.stat_id, "pseudo.pseudo_total_fire_resistance");

    // Non-CI Chaos cap drop (75/75 -> 55/75)
    let mut after_chaos = base_m.clone();
    after_chaos.chaos_res = 55;
    let delta_chaos = PobSlotDelta {
        slot_name: "Ring 1".into(),
        clear_dps_pct: 10.0,
        breaks_resist_cap: true,
        after_metrics: after_chaos.clone(),
        ..Default::default()
    };
    let steps_chaos = compute_unlock_steps_for_candidate(
        &sheet,
        None,
        &["Ring 1"],
        &delta_chaos,
        &after_chaos,
        true,
        false,
    );
    let chaos_step = steps_chaos
        .iter()
        .find(|s| s.issue_id == "res_chaos")
        .expect("Non-CI Chaos cap drop must emit res_chaos step");
    assert_eq!(chaos_step.needed_amount, 20.0);
    assert_eq!(chaos_step.stat_id, "pseudo.pseudo_total_chaos_resistance");

    // 4. Attribute ceilings: Some(0) preserved, Wand/empty Weapon 1 not penalized by weapon_attr_req_mult=3.0,
    //    and exact integer inversion ((avail + 1.0) / mult - 1e-9).floor()!
    let mut ceil_m = PobOutputMetrics::default();
    ceil_m.str = 100;
    ceil_m.dex = 40;
    ceil_m.intel = 20;
    ceil_m.weapon_attr_req_mult = 3.0;
    ceil_m.item_attr_req_mult = 0.75;
    let mut ceil_sheet = make_test_sheet("Warrior", 80, ceil_m);
    // Zero Int headroom on Helmet (20 Int - 20 Int on equipped Helmet = 0):
    // With item_attr_req_mult=0.75, PoB2 CalcPerform computes floor(1 * 0.75) = 0 <= 0 < floor(2 * 0.75) -> exact ceiling is 1!
    let helmet_ceil = compute_safe_slot_attr_ceilings_with_raw(
        &ceil_sheet,
        "Helmet",
        None,
        None,
        None,
        Some(80),
        Some("+20 to Intelligence"),
    );
    assert_eq!(helmet_ceil.int_max, Some(1), "floor(1 * 0.75) == 0 <= 0 -> max raw Int req is 1");
    // 100 Str with 0.75x item_attr_req_mult: floor(134 * 0.75) = 100, floor(135 * 0.75) = 101 -> 134!
    assert_eq!(helmet_ceil.str_max, Some(134));
    // With standard item_attr_req_mult=1.0 and 0 Int headroom -> exact ceiling is Some(0), preserved as max: 0 in req filter!
    let mut std_ceil_sheet = ceil_sheet.clone();
    std_ceil_sheet.metrics.item_attr_req_mult = 1.0;
    let helmet_zero_ceil = compute_safe_slot_attr_ceilings_with_raw(
        &std_ceil_sheet,
        "Helmet",
        None,
        None,
        None,
        Some(80),
        Some("+20 to Intelligence"),
    );
    assert_eq!(helmet_zero_ceil.int_max, Some(0), "Zero headroom at 1.0x mult must emit Some(0)");
    let rf = super::query::build_req_filters_map_exact(&Trade2QueryOptions {
        req_str_max: helmet_zero_ceil.str_max,
        req_dex_max: helmet_zero_ceil.dex_max,
        req_int_max: helmet_zero_ceil.int_max,
        ..Default::default()
    });
    assert_eq!(rf.get("int").and_then(|v| v["max"].as_u64()), Some(0));

    // Empty Weapon 1 must NOT apply martial weapon_attr_req_mult=3.0 (falls back to item_attr_req_mult=0.75 -> 134)
    let empty_wep_ceil =
        compute_safe_slot_attr_ceilings_with_raw(&ceil_sheet, "Weapon 1", None, None, None, None, None);
    assert_eq!(empty_wep_ceil.str_max, Some(134));

    // Wand on Weapon 1 must NOT apply martial weapon_attr_req_mult=3.0
    ceil_sheet.equipped_slots.insert(
        "Weapon 1".into(),
        PobEquippedSlotSummary {
            name: "Bone Wand".into(),
            rarity: "RARE".into(),
            item_type: "Wand".into(),
            ..Default::default()
        },
    );
    let wand_ceil =
        compute_safe_slot_attr_ceilings_with_raw(&ceil_sheet, "Weapon 1", None, None, None, None, None);
    assert_eq!(wand_ceil.str_max, Some(134));

    // Two Hand Mace on Weapon 1 MUST apply weapon_attr_req_mult=3.0 -> ((100+1)/3 - 1e-9).floor() = 33
    ceil_sheet.equipped_slots.insert(
        "Weapon 1".into(),
        PobEquippedSlotSummary {
            name: "Goliath Maul".into(),
            rarity: "RARE".into(),
            item_type: "Two Hand Mace".into(),
            ..Default::default()
        },
    );
    let mace_ceil =
        compute_safe_slot_attr_ceilings_with_raw(&ceil_sheet, "Weapon 1", None, None, None, None, None);
    assert_eq!(mace_ceil.str_max, Some(33));
    let mace_ceil_98 = compute_safe_slot_attr_ceilings_with_raw(
        &ceil_sheet,
        "Weapon 1",
        Some(98.0),
        Some(40.0),
        Some(20.0),
        None,
        None,
    );
    assert_eq!(mace_ceil_98.str_max, Some(32));
}

#[test]
fn v881_math_matching_query_bounds_and_dedup() {
    // 1. Tightened elemental resist filter excludes maximum / penetrates / enemies / allies
    let mk_mod = |trade_text: &str| Trade2MatchedMod {
        stat_id: "explicit.stat_test".into(),
        trade_text: trade_text.into(),
        raw_line: trade_text.into(),
        category: "explicit".into(),
        is_local: false,
        inverted: false,
        bound_is_max: false,
        value: Some(20.0),
        min_exact: Some(20.0),
        min_relaxed: Some(17.0),
        max_exact: None,
        max_relaxed: None,
        default_checked: true,
        mutated: false,
    };
    assert!(is_elemental_resist_mod(&mk_mod("+#% to Fire Resistance")));
    assert!(is_elemental_resist_mod(&mk_mod(
        "+#% to all Elemental Resistances"
    )));
    assert!(!is_elemental_resist_mod(&mk_mod(
        "+#% to Maximum Fire Resistance"
    )));
    assert!(!is_elemental_resist_mod(&mk_mod(
        "Damage Penetrates #% Fire Resistance"
    )));
    assert!(!is_elemental_resist_mod(&mk_mod(
        "Enemies in your Presence have #% to Fire Resistance"
    )));
    assert!(!is_elemental_resist_mod(&mk_mod(
        "Allies in your Presence have #% to Cold Resistance"
    )));

    // 2. build_rare_price_check_query_with_options nets opposing min/max on duplicate eff_stat_id
    let dummy_ring = PobParsedItemInfo {
        name: "Test Ring".into(),
        title: "Test Ring".into(),
        base_name: "Ruby Ring".into(),
        rarity: "RARE".into(),
        item_type: "Ring".into(),
        ..Default::default()
    };
    let netted_q = build_rare_price_check_query_with_options(
        &dummy_ring,
        &[
            Trade2SelectedMod {
                stat_id: "explicit.stat_3372524247".into(),
                min: Some(30.0),
                max: None,
            },
            Trade2SelectedMod {
                stat_id: "fractured.stat_3372524247".into(),
                min: None,
                max: Some(-10.0),
            },
        ],
        None,
        "Standard",
        false,
        &Trade2PriceCheckOptions {
            any_explicit: Some(true),
            ..Default::default()
        },
    );
    let filters = netted_q.query_json["query"]["stats"][0]["filters"]
        .as_array()
        .expect("stats filters array");
    assert_eq!(filters.len(), 1, "Duplicate rewritten stat IDs must merge into one filter");
    assert_eq!(filters[0]["value"]["min"].as_f64(), Some(20.0));
    assert!(filters[0]["value"].get("max").is_none());

    // 3. build_weighted_upgrade_query deduplicates top_sum by mod bucket (duplicate Fire Res buckets don't triple-inflate min_weight)
    let weights = PobSlotWeightsResult {
        slot_name: "Ring 1".into(),
        trade_api_category: "accessory.ring".into(),
        weights: vec![
            PobStatWeight {
                stat_id: "explicit.stat_3372524247".into(),
                text: "+#% to Fire Resistance".into(),
                test_val: 30.0,
                total_gain_pct: 10.0,
                weight_per_point: 1.0,
                dps_pct: 0.0,
                ehp_pct: 10.0,
                worst_max_hit_pct: 10.0,
            },
            PobStatWeight {
                stat_id: "pseudo.pseudo_total_fire_resistance".into(),
                text: "+#% total to Fire Resistance".into(),
                test_val: 30.0,
                total_gain_pct: 10.0,
                weight_per_point: 1.0,
                dps_pct: 0.0,
                ehp_pct: 10.0,
                worst_max_hit_pct: 10.0,
            },
            PobStatWeight {
                stat_id: "explicit.stat_4220027924".into(),
                text: "+#% to Cold Resistance".into(),
                test_val: 30.0,
                total_gain_pct: 9.0,
                weight_per_point: 1.0,
                dps_pct: 0.0,
                ehp_pct: 9.0,
                worst_max_hit_pct: 9.0,
            },
        ],
        ..Default::default()
    };
    let wq = build_weighted_upgrade_query(&weights, "Standard", &Trade2QueryOptions::default());
    // Unique buckets are fire_res (30*1=30) and cold_res (30*1=30) -> top_sum=60 -> min_w = round(60*0.35) = 21 (NOT 32 from triple-counting fire_res!)
    assert_eq!(
        wq.query_json["query"]["stats"][0]["value"]["min"].as_f64(),
        Some(21.0),
        "Duplicate fire_res bucket must not double-count in top_sum min_weight"
    );
}
