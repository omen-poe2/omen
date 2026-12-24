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
