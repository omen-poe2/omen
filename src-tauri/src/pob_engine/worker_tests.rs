use super::*;
use std::collections::BTreeMap;

fn sample_cnvert_input() -> PobCharacterInput {
    let mut gear = BTreeMap::new();
    gear.insert(
        "Weapon 1".to_string(),
        r#"Item Class: Crossbows
Rarity: Rare
Victory Core
Bombard Crossbow
--------
Physical Damage: 25-83 (augmented)
Elemental Damage: 13-21 (cold), 3-34 (lightning)
Critical Hit Chance: 5.00%
Attacks per Second: 1.55
Reload Time: 0.80
--------
Requires: Level 20, 20 (augmented) Str, 20 (augmented) Dex
--------
Sockets: S S
--------
Item Level: 22
--------
28% increased Physical Damage (rune)
--------
{ Implicit Modifier }
Rain Skills fire an additional Projectile
--------
47% increased Physical Damage
Adds 13 to 21 Cold Damage
Adds 3 to 34 Lightning Damage
Grants 2 Life per Enemy Hit
Leeches 5.63% of Physical Damage as Mana
+7 to Strength"#
            .to_string(),
    );
    gear.insert(
        "Gloves".to_string(),
        r#"Item Class: Gloves
Rarity: Rare
Fate Palm
Sombre Gloves
--------
Energy Shield: 34 (augmented)
--------
Requires: Level 16, 16 Int
--------
Item Level: 24
--------
+19 to maximum Energy Shield
+12% to Fire Resistance
Leech 6.46% of Physical Attack Damage as Life
Gain 5 Mana per enemy killed"#
            .to_string(),
    );
    gear.insert(
        "Ring 1".to_string(),
        r#"Item Class: Rings
Rarity: Unique
Blistering Bond
Ruby Ring
--------
Requires: Level 8
--------
Item Level: 60
--------
+24% to Fire Resistance
--------
+40 to maximum Life
+24% to Fire Resistance
-15% to Cold Resistance"#
            .to_string(),
    );
    gear.insert(
        "Ring 2".to_string(),
        r#"Item Class: Rings
Rarity: Unique
Death Rush
Emerald Ring
--------
Requires: Level 26
--------
Item Level: 80
--------
+121 to Accuracy Rating
--------
+117 to Accuracy Rating
+119 to Evasion Rating
Leech 5% of Physical Attack Damage as Life
You gain Onslaught for 4 seconds on Kill"#
            .to_string(),
    );
    gear.insert(
        "Amulet".to_string(),
        r#"Item Class: Amulets
Rarity: Unique
Rondel of Fragility
Lunar Amulet
--------
Requires: Level 14
--------
Item Level: 44
--------
+28 to maximum Energy Shield
--------
10% increased Skill Speed
14% increased Critical Hit Chance
-10% to all Elemental Resistances
30% increased Damage"#
            .to_string(),
    );
    gear.insert(
        "Body Armour".to_string(),
        r#"Item Class: Body Armours
Rarity: Unique
Gloomform
Waxed Jacket
--------
Evasion Rating: 131 (augmented)
Energy Shield: 62 (augmented)
--------
Requires: Level 11, 12 Dex, 12 Int
--------
Item Level: 72
--------
147% increased Evasion and Energy Shield
+19 to Dexterity
+11% to Fire Resistance
20% reduced Light Radius
Evasion Rating is doubled while Sprinting
Enemies in your Presence are Blinded"#
            .to_string(),
    );
    gear.insert(
        "Helmet".to_string(),
        r#"Item Class: Helmets
Rarity: Rare
Blood Halo
Hooded Mask
--------
Evasion Rating: 56 (augmented)
Energy Shield: 23 (augmented)
--------
Requires: Level 16, 14 Dex, 14 Int
--------
Item Level: 22
--------
21% increased Evasion and Energy Shield
17% increased Critical Hit Chance
+7% to Fire Resistance
+12% to Lightning Resistance"#
            .to_string(),
    );
    gear.insert(
        "Boots".to_string(),
        r#"Item Class: Boots
Rarity: Unique
Gamblesprint
Embossed Boots
--------
Evasion Rating: 141 (augmented)
--------
Requires: Level 16, 21 Dex
--------
Item Level: 79
--------
124% increased Evasion Rating
14% increased Rarity of Items found
+10 to Dexterity
+25% to Lightning Resistance
Gain 0% to 40% increased Movement Speed at random when Hit, until Hit again"#
            .to_string(),
    );
    gear.insert(
        "Belt".to_string(),
        r#"Item Class: Belts
Rarity: Unique
Midnight Braid
Linen Belt
--------
Item Level: 44
--------
33% increased Mana Recovery from Flasks
Has 1 Charm Slot
--------
+49 to maximum Mana
+15% to all Elemental Resistances
50% of Damage taken Recouped as Mana"#
            .to_string(),
    );

    PobCharacterInput {
        class_name: "Mercenary".to_string(),
        ascendancy_name: "Gemling Legionnaire".to_string(),
        level: 39,
        passive_node_ids: Vec::new(),
        passive_string_ids: Vec::new(),
        passive_weapon_sets: BTreeMap::new(),
        attribute_overrides: BTreeMap::new(),
        passive_string_attr_overrides: BTreeMap::new(),
        quest_reward_node_ids: Vec::new(),
        variant_overrides: BTreeMap::new(),
        equipped_gear: gear,
        skills: vec![
            PobSkillGroupInput {
                label: "Rapid Shot".to_string(),
                role: "clear".to_string(),
                enabled: true,
                include_in_full_dps: true,
                weapon_set: 0,
                gems: vec![PobGemInput {
                    name: "Rapid Shot".to_string(),
                    game_id: None,
                    level: 10,
                    quality: 0,
                    enabled: true,
                    count: 1,
                    ..Default::default()
                }],
            },
            PobSkillGroupInput {
                label: "Shockburst Shards".to_string(),
                role: "boss".to_string(),
                enabled: true,
                include_in_full_dps: false,
                weapon_set: 0,
                gems: vec![PobGemInput {
                    name: "Shockburst Shards".to_string(),
                    game_id: None,
                    level: 10,
                    quality: 0,
                    enabled: true,
                    count: 1,
                    ..Default::default()
                }],
            },
        ],
        config: PobCombatConfig {
            resistance_penalty: -20,
            auto_resistance_penalty: false,
            enemy_is_boss: "None".to_string(),
            enemy_level: Some(44),
            enemy_distance: 20,
            full_mana: true,
            onslaught: false,
            leeching: true,
            enemy_shocked: true,
            enemy_blinded: true,
            moving: false,
            custom_mods: vec!["+10% to Cold Resistance".to_string()], // Beira quest
            ..Default::default()
        },
    }
}

#[test]
fn pass2_worker_full_bridge_and_gate2_hardening() {
    let handle = PoBEngineHandle::spawn(None);
    let status = handle
        .wait_until_ready(Duration::from_secs(30))
        .expect("warm worker must boot");
    assert!(status.ready);
    println!("Worker ready in {} ms (commit {})", status.boot_ms, status.pob_commit);

    // 1. Sync Cnvert Lv 39 (Clear: Rapid Shot, Boss: Shockburst Shards, Act 3 -20%, Beira +10% Cold)
    let input = sample_cnvert_input();
    let sheet = handle
        .sync_character(input.clone(), false, Duration::from_secs(15))
        .expect("sync_character must succeed");
    println!(
        "Synced Sheet: Clear {} = {:.1} DPS | Boss {:?} = {:?} DPS | Res F/C/L = {}/{}/{} | WorstMaxHit = {} ({}) | EHP = {:.1} | Evade = {:.1}%",
        sheet.clear_skill_name,
        sheet.metrics.combined_dps,
        sheet.boss_skill_name,
        sheet.boss_dps,
        sheet.metrics.fire_res,
        sheet.metrics.cold_res,
        sheet.metrics.light_res,
        sheet.metrics.worst_max_hit,
        sheet.metrics.worst_max_hit_type,
        sheet.metrics.total_ehp,
        sheet.metrics.evade_chance,
    );
    assert_eq!(sheet.metrics.fire_res, 63);
    assert_eq!(sheet.metrics.cold_res, -20);
    assert_eq!(sheet.metrics.light_res, 22);
    assert_eq!(sheet.metrics.worst_max_hit_type, "Cold");
    assert!(sheet.boss_dps.unwrap_or(0.0) > 10.0);
    assert_eq!(sheet.config.custom_mods, vec!["+10% to Cold Resistance"]);

    // 2. Compare Idle Hands + check typed parsedItem
    let idle_raw = r#"Item Class: Gloves
Rarity: Unique
Idle Hands
Sectioned Bracers
--------
Evasion Rating: 116 (augmented)
Energy Shield: 40 (augmented)
--------
Requires: Level 28, 33 Dex
--------
Item Level: 44
--------
+48 to Evasion Rating
+40 to maximum Energy Shield
+18 to Intelligence
You count as on Full Mana while at 90% of maximum Mana or above
12% increased Skill Speed while on Full Mana"#;
    let cmp_idle = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: idle_raw.to_string(),
                slot_name: None,
                simulate_fair_sockets: false,
            },
            Duration::from_secs(10),
        )
        .expect("compare_item must succeed");
    let best = cmp_idle.best.as_ref().unwrap();
    assert_eq!(best.slot_name, "Gloves");
    assert!(best.clear_dps_pct > 5.0);
    assert!(best.boss_dps_pct.unwrap_or(0.0) > 5.0);

    // 2b. R1 regression check: Downgrade ring MUST only evaluate Ring 1 & Ring 2 (NO Ring 3!) and return DOWNGRADE!
    let trash_ring_raw = r#"Item Class: Rings
Rarity: Magic
Iron Ring of the Worthy
Iron Ring
--------
Item Level: 12
--------
+2 to Light Radius"#;
    let cmp_trash_ring = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: trash_ring_raw.to_string(),
                slot_name: None,
                simulate_fair_sockets: false,
            },
            Duration::from_secs(10),
        )
        .expect("trash ring compare must succeed");
    assert_eq!(
        cmp_trash_ring.all_slots.len(),
        2,
        "R1: Without Unseen Hand, ring compare MUST only test Ring 1 and Ring 2 (not Ring 3)!"
    );
    assert!(
        cmp_trash_ring.all_slots.iter().all(|s| s.slot_name != "Ring 3"),
        "R1: Ring 3 must not appear when AdditionalRingSlot is false"
    );
    let trash_best = cmp_trash_ring.best.as_ref().unwrap();
    assert_eq!(
        trash_best.verdict, "DOWNGRADE",
        "R1: Trash ring replacing Death Rush / Blistering Bond MUST be DOWNGRADE (got {:?} on {}, score={:+.2}, dps={:+.1}%, ehp={:+.1}%, maxHit={:+.1}%, fireRes={:+}, coldRes={:+}, unparsed={}, warnings={:?})",
        trash_best.verdict, trash_best.slot_name, trash_best.composite_score, trash_best.clear_dps_pct, trash_best.ehp_pct, trash_best.worst_max_hit_pct, trash_best.fire_res_delta, trash_best.cold_res_delta, trash_best.unparsed_mod_count, trash_best.warnings
    );
    println!(
        "R1 Downgrade Ring check passed: slots={} best={} verdict={} score={:+.1}",
        cmp_trash_ring.all_slots.len(),
        trash_best.slot_name,
        trash_best.verdict,
        trash_best.composite_score
    );

    // 3. C2 verification: Shield/Quiver MUST be rejected when 2H Crossbow is equipped!
    let shield_raw = r#"Item Class: Shields
Rarity: Rare
Bastion Wall
Splintered Tower Shield
--------
Armour: 80
--------
Item Level: 35
--------
+60 to maximum Life
+35% to Cold Resistance"#;
    let cmp_shield = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: shield_raw.to_string(),
                slot_name: None,
                simulate_fair_sockets: false,
            },
            Duration::from_secs(10),
        )
        .expect("compare_item on blocked shield must return structured error, not crash");
    assert!(
        cmp_shield.error.is_some(),
        "Shield MUST be rejected when 2H Crossbow is in Weapon 1! Got: {:?}",
        cmp_shield.best
    );
    println!("C2 Shield vs 2H Crossbow blocked cleanly: {:?}", cmp_shield.error);

    // 4. M1 verification: Normal/white item with ZERO mods must deserialize cleanly as Vec::new() -> JSON []!
    let white_gloves = r#"Item Class: Gloves
Rarity: Normal
Sectioned Bracers
--------
Item Level: 30"#;
    let cmp_white = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: white_gloves.to_string(),
                slot_name: None,
                simulate_fair_sockets: false,
            },
            Duration::from_secs(10),
        )
        .expect("white item compare must deserialize cleanly");
    assert!(cmp_white.error.is_none());
    let white_parsed = cmp_white.parsed_item.expect("must have parsed_item");
    assert!(white_parsed.mod_lines.is_empty());
    let white_json = serde_json::to_value(&white_parsed).unwrap();
    assert!(white_json["modLines"].is_array(), "Empty modLines must serialize as JSON array []");

    // 5. C1 + C3 + C4 verification: Weapon 1 local physical/ele/AS mods MUST rank at the top!
    let wep_weights = handle
        .compute_slot_weights(
            PobSlotWeightsRequest {
                slot_name: "Weapon 1".to_string(),
                mode: "balanced".to_string(),
                item_category: None,
                max_mods: Some(40),
                ..Default::default()
            },
            Duration::from_secs(20),
        )
        .expect("Weapon 1 compute_slot_weights must succeed");
    println!(
        "C1 Weapon 1 Local+Global Weights (cat={} api={} tested={} in {} ms): top 6 = {:?}",
        wep_weights.item_category,
        wep_weights.trade_api_category,
        wep_weights.tested_mods,
        wep_weights.calc_ms,
        wep_weights
            .weights
            .iter()
            .take(6)
            .map(|w| (&w.stat_id, &w.text, w.total_gain_pct))
            .collect::<Vec<_>>()
    );
    assert!(wep_weights.error.is_none());
    assert_eq!(wep_weights.item_category, "Crossbow");
    assert_eq!(wep_weights.trade_api_category, "weapon.crossbow");
    assert!(
        wep_weights.weights.iter().take(8).any(|w| {
            let lo = w.text.to_lowercase();
            lo.contains("physical damage") || lo.contains("adds # to #") || lo.contains("attack speed")
        }),
        "Local Weapon 1 Phys/Flat/Attack Speed mods MUST be evaluated and rank in top 8 (C1)!"
    );

    // C3 verification: Empty Weapon 2 with 2H Crossbow must return a clean error (NOT crash on missing "Targe")!
    let wep2_weights = handle
        .compute_slot_weights(
            PobSlotWeightsRequest {
                slot_name: "Weapon 2".to_string(),
                mode: "balanced".to_string(),
                item_category: None,
                max_mods: Some(10),
                ..Default::default()
            },
            Duration::from_secs(10),
        )
        .expect("Weapon 2 weight request must return clean error, not crash");
    assert!(wep2_weights.error.is_some());
    println!("C3 Empty Weapon 2 with 2H Crossbow handled cleanly: {:?}", wep2_weights.error);

    // C6 verification: weights_cache MUST NOT collide when max_mods differs!
    let ring_w_10 = handle
        .compute_slot_weights(
            PobSlotWeightsRequest {
                slot_name: "Ring 1".to_string(),
                mode: "balanced".to_string(),
                item_category: None,
                max_mods: Some(10),
                ..Default::default()
            },
            Duration::from_secs(20),
        )
        .unwrap();
    let ring_w_40 = handle
        .compute_slot_weights(
            PobSlotWeightsRequest {
                slot_name: "Ring 1".to_string(),
                mode: "balanced".to_string(),
                item_category: None,
                max_mods: Some(40),
                ..Default::default()
            },
            Duration::from_secs(20),
        )
        .unwrap();
    assert!(!ring_w_40.cached, "Different max_mods must NOT collide in weights_cache (C6)");
    assert!(ring_w_40.tested_mods > ring_w_10.tested_mods);

    // 6. C2 + C6 verification: simulate_uniques on Gloves (Lv<=39 vs Lv<=100 cache isolation + zero offhands!)
    let u_gloves_39 = handle
        .simulate_uniques(
            PobUniqueAdvisorRequest {
                slot_name: Some("Gloves".to_string()),
                max_level: None,
                limit: Some(10),
                ..Default::default()
            },
            Duration::from_secs(20),
        )
        .expect("simulate_uniques Gloves must succeed");
    println!(
        "Gloves Unique Advisor (eval={} upgrades={} in {} ms): top 3 = {:?}",
        u_gloves_39.evaluated_count,
        u_gloves_39.upgrade_count,
        u_gloves_39.calc_ms,
        u_gloves_39
            .recommendations
            .iter()
            .take(3)
            .map(|r| (&r.name, r.req_level, r.clear_dps_pct, r.ehp_pct))
            .collect::<Vec<_>>()
    );
    assert!(u_gloves_39.error.is_none());
    assert!(u_gloves_39.recommendations.iter().all(|r| r.req_level <= 39));
    assert!(
        u_gloves_39.recommendations.iter().any(|r| r.name == "Idle Hands"),
        "Idle Hands MUST appear as a simulated Gloves upgrade!"
    );

    let u_gloves_100 = handle
        .simulate_uniques(
            PobUniqueAdvisorRequest {
                slot_name: Some("Gloves".to_string()),
                max_level: Some(100),
                limit: Some(10),
                ..Default::default()
            },
            Duration::from_secs(20),
        )
        .unwrap();
    assert!(!u_gloves_100.cached, "max_level: None vs Some(100) must NOT collide (C6)");
    assert!(u_gloves_100.evaluated_count >= u_gloves_39.evaluated_count);

    // Verify Weapon 2 unique scan with 2H Crossbow returns 0 items (no Shields/Quivers/Foci!)
    let u_wep2 = handle
        .simulate_uniques(
            PobUniqueAdvisorRequest {
                slot_name: Some("Weapon 2".to_string()),
                max_level: Some(100),
                limit: Some(10),
                ..Default::default()
            },
            Duration::from_secs(15),
        )
        .unwrap();
    assert_eq!(u_wep2.evaluated_count, 0, "C2: Zero Weapon 2 uniques allowed when 2H Crossbow is equipped");

    // 7. C5 verification: Malformed XML import MUST recover cleanly without breaking export_build or sync_character!
    let bad_imp = handle
        .import_build(
            PobImportRequest {
                code_or_xml: "<NotPoB><Broken></NotPoB>".to_string(),
                name: None,
            },
            Duration::from_secs(10),
        )
        .expect("bad XML must return structured error");
    assert!(bad_imp.error.is_some());
    let bad_pob_xml = handle
        .import_build(
            PobImportRequest {
                code_or_xml: "<PathOfBuilding2><Tree><Spec nodes=\"bad\"/></Tree></PathOfBuilding2>".to_string(),
                name: None,
            },
            Duration::from_secs(10),
        )
        .expect("unbundled treeVersion XML must return structured error");
    assert!(bad_pob_xml.error.is_some());
    let bad_pob_load = handle
        .import_build(
            PobImportRequest {
                code_or_xml: "<PathOfBuilding2><Tree activeSpec=\"1\"><Spec treeVersion=\"1_0\" nodes=\"123\"/></Tree></PathOfBuilding2>".to_string(),
                name: None,
            },
            Duration::from_secs(10),
        )
        .expect("broken LoadDB XML must recover cleanly via arc_new_build");
    assert!(bad_pob_load.error.is_some());
    println!("C5 Malformed PoB2 XML imports handled cleanly: pre={:?} | post={:?}", bad_pob_xml.error, bad_pob_load.error);

    // Subsequent export_build and sync_character MUST work cleanly!
    let healed = handle
        .sync_character(input.clone(), false, Duration::from_secs(15))
        .expect("sync_character after failed import must heal cleanly");
    assert_eq!(healed.metrics.fire_res, 63);
    let exported = handle
        .export_build(true, Duration::from_secs(10))
        .expect("export_build after recovery must succeed");
    assert!(exported.error.is_none());
    let share_code = exported.share_code.expect("share_code");

    // M5: Roundtrip share code with injected whitespace/newlines!
    let wrapped_code = format!("  {}\n  {}  ", &share_code[..20], &share_code[20..]);
    let roundtrip = handle
        .import_build(
            PobImportRequest {
                code_or_xml: wrapped_code,
                name: Some("Whitespace Roundtrip".to_string()),
            },
            Duration::from_secs(15),
        )
        .expect("wrapped share_code import must succeed");
    assert!(roundtrip.error.is_none(), "roundtrip err: {:?}", roundtrip.error);
    assert_eq!(roundtrip.sheet.unwrap().metrics.fire_res, 63);

    // 8. 100-swap GC stress test + clean shutdown status check (C7)
    handle
        .sync_character(input.clone(), true, Duration::from_secs(15))
        .unwrap();
    let mem_before = handle.lua_memory_kb(Duration::from_secs(5)).unwrap();
    let t_stress = Instant::now();
    for i in 0..100 {
        let synth_ring = format!(
            "Item Class: Rings\nRarity: Rare\nStress Ring {i}\nSapphire Ring\n--------\nRequires: Level 20\n--------\nItem Level: 40\n--------\n+{}% to Cold Resistance\n--------\n+{} to maximum Life\n+{}% to Lightning Resistance",
            20 + (i % 15),
            30 + (i % 40),
            10 + (i % 25)
        );
        let res = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: synth_ring,
                    slot_name: Some("Ring 1".to_string()),
                    simulate_fair_sockets: false,
                },
                Duration::from_secs(10),
            )
            .unwrap();
        assert!(res.error.is_none());
    }
    let stress_ms = t_stress.elapsed().as_millis();
    let mem_after = handle.lua_memory_kb(Duration::from_secs(5)).unwrap();
    let mem_growth_kb = mem_after - mem_before;
    println!(
        "100 uncached swaps: {} ms ({:.1} ms/swap) | Lua heap: {:.0} KB -> {:.0} KB ({:+.0} KB)",
        stress_ms,
        stress_ms as f64 / 100.0,
        mem_before,
        mem_after,
        mem_growth_kb
    );
    assert!(mem_growth_kb < 15_000.0);

    // 8b. R2 Weapon 2 sync regression check: Bow + Quiver must equip BOTH Weapon 1 and Weapon 2 without error!
    let mut bow_input = input.clone();
    bow_input.equipped_gear.insert(
        "Weapon 1".to_string(),
        "Item Class: Bows\nRarity: Rare\nWind Piercer\nShortbow\n--------\nItem Level: 35\n--------\n60% increased Physical Damage\n12% increased Attack Speed".to_string(),
    );
    bow_input.equipped_gear.insert(
        "Weapon 2".to_string(),
        "Item Class: Quivers\nRarity: Rare\nFeather Fletch\nBroadhead Quiver\n--------\nItem Level: 35\n--------\nAdds 4 to 8 Physical Damage to Attacks\n+40 to maximum Life".to_string(),
    );
    let bow_sheet = handle
        .sync_character(bow_input, true, Duration::from_secs(15))
        .expect("R2: Bow + Quiver sync_character must succeed");
    assert!(
        bow_sheet.equipped_slots.contains_key("Weapon 2"),
        "R2: Weapon 2 Quiver must be equipped alongside Bow"
    );

    handle.shutdown();
    let final_st = handle.status();
    assert!(!final_st.ready && !final_st.booting, "C7: shutdown must clear ready & booting flags immediately");
}

#[test]
fn v51_pass1_runes_anoints_nodepower_breakpoints_and_config() {
    let handle = PoBEngineHandle::spawn(None);
    handle
        .wait_until_ready(Duration::from_secs(30))
        .expect("warm worker boot");

    let mut input = sample_cnvert_input();
    // Give Weapon 1 two Iron Runes so Fair Compare on an unsocketed drop is clearly demonstrated!
    input.equipped_gear.insert(
        "Weapon 1".to_string(),
        "Item Class: Crossbows\nRarity: Rare\nRuned Fang\nDyad Crossbow\n--------\nSockets: S S\n--------\nItem Level: 39\n--------\n40% increased Physical Damage (rune)\n--------\n80% increased Physical Damage\n14% increased Attack Speed\n+2 to Level of all Projectile Skills".to_string(),
    );
    // Add a 30-Spirit buff so Spirit shortfall testing works
    input.skills.push(PobSkillGroupInput {
        label: "Herald of Thunder".to_string(),
        role: "buff".to_string(),
        enabled: true,
        include_in_full_dps: false,
        weapon_set: 0,
        gems: vec![PobGemInput {
            name: "Herald of Thunder".to_string(),
            game_id: None,
            level: 10,
            quality: 0,
            enabled: true,
            count: 1,
            ..Default::default()
        }],
    });

    let sheet = handle
        .sync_character(input.clone(), true, Duration::from_secs(15))
        .expect("sync must succeed");
    assert!(sheet.weapon_2_locked, "2H Crossbow must report weapon_2_locked=true");
    assert!(!sheet.active_slots.is_empty());
    assert!(!sheet.skills.is_empty());

    // 1. Breakpoint warnings: Real endgame Gemini Crossbow (Lv 78, 89 Str, 89 Dex) triggers Level + Str/Dex shortfall warnings!
    let high_req_xbow = "Item Class: Crossbows\nRarity: Rare\nTitan Repeater\nGemini Crossbow\n--------\nRequires: Level 78, 89 Str, 89 Dex\n--------\nItem Level: 79\n--------\n140% increased Physical Damage\n20% increased Attack Speed";
    let cmp_req = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: high_req_xbow.to_string(),
                slot_name: None,
                simulate_fair_sockets: true,
            },
            Duration::from_secs(15),
        )
        .expect("high-req compare must succeed");
    let best_req = cmp_req.best.as_ref().expect("best delta");
    println!("Breakpoint warnings: {:?}", best_req.warnings);
    assert!(
        best_req.warnings.iter().any(|w| w.contains("Requires Level 78")),
        "Must flag level requirement shortfall"
    );
    assert!(
        best_req.warnings.iter().any(|w| w.contains("Str") || w.contains("Dex")),
        "Must flag attribute requirement shortfall"
    );

    // 2. Fair-Compare Rune/Socket Simulation: Unsocketed drop vs 2-rune equipped Crossbow!
    let unsocketed_drop = "Item Class: Crossbows\nRarity: Rare\nFresh Drop\nDyad Crossbow\n--------\nItem Level: 39\n--------\n95% increased Physical Damage\n14% increased Attack Speed\n+2 to Level of all Projectile Skills";
    let cmp_fair = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: unsocketed_drop.to_string(),
                slot_name: None,
                simulate_fair_sockets: true,
            },
            Duration::from_secs(15),
        )
        .expect("fair compare must succeed");
    let raw_dps = cmp_fair.best.as_ref().unwrap().clear_dps_pct;
    let fc = cmp_fair
        .fair_compare
        .as_ref()
        .expect("unsocketed crossbow drop must produce fairCompare simulation!");
    println!(
        "Fair Compare: raw={:+.1}% DPS -> with {} ({:?}) = {:+.1}% DPS ({}ms)",
        raw_dps, fc.simulated_sockets, fc.added_runes, fc.delta.clear_dps_pct, cmp_fair.calc_ms
    );
    assert_eq!(fc.simulated_sockets, 2);
    assert_eq!(fc.added_runes.len(), 2);
    assert!(
        fc.delta.clear_dps_pct > raw_dps + 5.0,
        "Fair-compare runes must lift unsocketed crossbow DPS substantially (raw={raw_dps}, fair={})",
        fc.delta.clear_dps_pct
    );

    // 3. Rune & Soul Core Advisor across equipped gear
    let runes = handle
        .recommend_runes(
            PobRuneAdvisorRequest {
                mode: "balanced".to_string(),
                slot_name: None,
                limit: Some(12),
            },
            Duration::from_secs(20),
        )
        .expect("recommend_runes must succeed");
    println!(
        "Rune Advisor: evaluated={} recs={} in {}ms | top={:?}",
        runes.evaluated_count,
        runes.recommendations.len(),
        runes.calc_ms,
        runes.recommendations.first().map(|r| (&r.slot_name, &r.rune_name, r.composite_score))
    );
    assert!(runes.evaluated_count > 10);
    assert!(!runes.recommendations.is_empty());

    // 4. Amulet Anoint Ranker (all ~500 PoE 2 Distilled Emotion notables!)
    let anoints = handle
        .rank_anoints(
            PobAnointRankRequest {
                mode: "balanced".to_string(),
                limit: Some(10),
            },
            Duration::from_secs(25),
        )
        .expect("rank_anoints must succeed");
    println!(
        "Anoint Ranker: evaluated={} top10 in {}ms | #1={:?}",
        anoints.evaluated_count,
        anoints.calc_ms,
        anoints.recommendations.first().map(|a| (&a.name, &a.recipe, a.clear_dps_pct, a.ehp_pct))
    );
    assert!(anoints.evaluated_count >= 300, "Must evaluate 300+ PoE 2 anoint notables");
    assert!(!anoints.recommendations.is_empty());
    assert_eq!(anoints.recommendations[0].recipe.len(), 3);

    // 5. Passive Tree Node Power
    let np = handle
        .compute_node_power(
            PobNodePowerRequest {
                mode: "balanced".to_string(),
                limit: Some(40),
                node_ids: Vec::new(),
                string_ids: Vec::new(),
            },
            Duration::from_secs(15),
        )
        .expect("compute_node_power must succeed");
    println!(
        "Node Power: evaluated={} returned={} in {}ms | #1={:?}",
        np.evaluated_count,
        np.nodes.len(),
        np.calc_ms,
        np.nodes.first().map(|n| (&n.name, n.clear_dps_pct, n.ehp_pct, n.normalized_power))
    );
    assert!(np.evaluated_count > 0);
    assert!(!np.nodes.is_empty());
    assert!(np.nodes[0].normalized_power >= 0.0 && np.nodes[0].normalized_power <= 1.0);

    // 6. Extended Combat Config — C3 isolated verification of Rage, Exposure, Armour Broken, Shock, Tailwind!
    let base_dps = sheet.metrics.combined_dps;

    // 6a. Isolated Rage = 30 ALONE must increase Attack DPS via Condition:CanGainRage
    let mut rage_cfg = input.config.clone();
    rage_cfg.rage = Some(30);
    let rage_sheet = handle
        .update_config(rage_cfg, Duration::from_secs(15))
        .expect("isolated Rage config must succeed");
    println!(
        "C3 Isolated Rage(30): {:.1} -> {:.1} (+{:.1}%)",
        base_dps,
        rage_sheet.metrics.combined_dps,
        (rage_sheet.metrics.combined_dps / base_dps.max(1.0) - 1.0) * 100.0
    );
    assert!(
        rage_sheet.metrics.combined_dps > base_dps * 1.15,
        "C3: Rage 30 ALONE must grant substantial More Attack Damage (base={base_dps}, rage={})",
        rage_sheet.metrics.combined_dps
    );

    // 6b. Isolated Armour Broken ALONE must increase Physical Hit DPS against boss/armoured enemy
    let mut ab_cfg = input.config.clone();
    ab_cfg.enemy_armour_broken = true;
    let ab_sheet = handle
        .update_config(ab_cfg, Duration::from_secs(15))
        .expect("isolated Armour Broken config must succeed");
    println!(
        "C3 Isolated ArmourBroken: {:.1} -> {:.1} (+{:.1}%)",
        base_dps,
        ab_sheet.metrics.combined_dps,
        (ab_sheet.metrics.combined_dps / base_dps.max(1.0) - 1.0) * 100.0
    );
    assert!(
        ab_sheet.metrics.combined_dps > base_dps,
        "C3: Armour Broken ALONE must increase Physical Hit DPS (base={base_dps}, ab={})",
        ab_sheet.metrics.combined_dps
    );

    // 6c. Isolated Lightning Exposure ALONE (against Boss with Lightning resist & Lightning attack)
    let mut light_input = input.clone();
    light_input.equipped_gear.insert(
        "Weapon 1".to_string(),
        "Item Class: Crossbows\nRarity: Rare\nStorm Bolt\nDyad Crossbow\n--------\nItem Level: 45\n--------\nAdds 40 to 120 Lightning Damage\n14% increased Attack Speed".to_string(),
    );
    light_input.config.enemy_is_boss = "Boss".to_string();
    let light_base = handle
        .sync_character(light_input.clone(), true, Duration::from_secs(15))
        .expect("lightning base sync");
    let mut exp_cfg = light_input.config.clone();
    exp_cfg.enemy_lightning_exposure = true;
    let exp_sheet = handle
        .update_config(exp_cfg, Duration::from_secs(15))
        .expect("isolated Lightning Exposure must succeed");
    println!(
        "C3 Isolated Lightning Exposure: {:.1} -> {:.1} (+{:.1}%)",
        light_base.metrics.combined_dps,
        exp_sheet.metrics.combined_dps,
        (exp_sheet.metrics.combined_dps / light_base.metrics.combined_dps.max(1.0) - 1.0) * 100.0
    );
    assert!(
        exp_sheet.metrics.combined_dps > light_base.metrics.combined_dps * 1.05,
        "C3: Lightning Exposure ALONE must lower boss lightning res & boost DPS (base={}, exp={})",
        light_base.metrics.combined_dps,
        exp_sheet.metrics.combined_dps
    );

    // 6d. Combined extended combat config round-trip
    handle
        .sync_character(input.clone(), true, Duration::from_secs(15))
        .unwrap();
    let mut ext_cfg = input.config.clone();
    ext_cfg.enemy_shocked = true;
    ext_cfg.shock_effect = Some(40);
    ext_cfg.enemy_armour_broken = true;
    ext_cfg.tailwind_stacks = Some(10);
    ext_cfg.rage = Some(30);
    ext_cfg.use_frenzy_charges = true;
    ext_cfg.frenzy_charges = Some(3);
    let cfg_sheet = handle
        .update_config(ext_cfg, Duration::from_secs(15))
        .expect("extended combat config update must succeed");
    println!(
        "Extended Config DPS: {:.1} -> {:.1} | shock={:?} tailwind={:?} rage={:?} frenzy={}",
        base_dps,
        cfg_sheet.metrics.combined_dps,
        cfg_sheet.config.shock_effect,
        cfg_sheet.config.tailwind_stacks,
        cfg_sheet.config.rage,
        cfg_sheet.config.use_frenzy_charges
    );
    assert!(cfg_sheet.metrics.combined_dps > base_dps, "Shock 40% + Tailwind + Rage must increase DPS");
    assert_eq!(cfg_sheet.config.shock_effect, Some(40));
    assert_eq!(cfg_sheet.config.tailwind_stacks, Some(10));
    assert_eq!(cfg_sheet.config.rage, Some(30));
    assert!(cfg_sheet.config.use_frenzy_charges);
    assert!(cfg_sheet.config.enemy_armour_broken);

    // 7. C4: includeInFullDPS exact serde casing + round-trip through skills list
    let mut c4_input = input.clone();
    c4_input.skills[0].include_in_full_dps = true;
    let serialized_skill = serde_json::to_string(&c4_input.skills[0]).unwrap();
    assert!(
        serialized_skill.contains("\"includeInFullDPS\":true"),
        "C4: include_in_full_dps must serialize as includeInFullDPS, got: {serialized_skill}"
    );
    let c4_sheet = handle
        .sync_character(c4_input, true, Duration::from_secs(15))
        .expect("C4 sync must succeed");
    assert!(
        c4_sheet.skills[0].include_in_full_dps,
        "C4: includeInFullDPS must round-trip as true from Lua get_character_sheet"
    );

    // 8. C1: Weapon Set II Boss skill must evaluate armed (via Weapon 1 Swap mirroring) and yield real boss_dps_pct!
    let mut ws2_input = input.clone();
    ws2_input.skills.push(PobSkillGroupInput {
        label: "Weapon Set II Boss".to_string(),
        role: "boss".to_string(),
        enabled: true,
        include_in_full_dps: false,
        weapon_set: 2,
        gems: vec![PobGemInput {
            name: "High Velocity Rounds".to_string(),
            game_id: None,
            level: 10,
            quality: 0,
            enabled: true,
            count: 1,
            ..Default::default()
        }],
    });
    let ws2_sheet = handle
        .sync_character(ws2_input, true, Duration::from_secs(15))
        .expect("C1 Weapon Set II sync must succeed");
    let ws2_boss_dps = ws2_sheet.boss_dps.unwrap_or(0.0);
    assert!(
        ws2_boss_dps > 100.0,
        "C1: Weapon Set II Boss skill must evaluate armed (got boss_dps={:?})",
        ws2_sheet.boss_dps
    );
    let stronger_xbow = "Item Class: Crossbows\nRarity: Rare\nBoss Wrecker\nDyad Crossbow\n--------\nItem Level: 45\n--------\n160% increased Physical Damage\n25% increased Attack Speed\n+3 to Level of all Projectile Skills";
    let ws2_cmp = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: stronger_xbow.to_string(),
                slot_name: Some("Weapon 1".to_string()),
                simulate_fair_sockets: false,
            },
            Duration::from_secs(15),
        )
        .expect("C1 Weapon Set II compare must succeed");
    let ws2_best = ws2_cmp.best.as_ref().expect("best delta");
    let ws2_boss_pct = ws2_best.boss_dps_pct.unwrap_or(0.0);
    println!(
        "C1 Weapon Set II Boss Compare: boss_dps={:.1} | clear_pct={:+.1}% boss_pct={:+.1}%",
        ws2_boss_dps, ws2_best.clear_dps_pct, ws2_boss_pct
    );
    assert!(
        ws2_boss_pct > 5.0,
        "C1: Comparing stronger Crossbow must yield positive boss_dps_pct for Set II boss skill (got {:?})",
        ws2_best.boss_dps_pct
    );

    // 9. C5: Spell Staff must simulate 2 sockets AND Fair Compare must never stack two limit=1 AncientAugment runes
    let staff_raw = "Item Class: Staves\nRarity: Rare\nArcane Spire\nAshen Staff\n--------\nItem Level: 50\n--------\n+2 to Level of all Spell Skills\n60% increased Spell Damage\n20% increased Cast Speed";
    let staff_cmp = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: staff_raw.to_string(),
                slot_name: None,
                simulate_fair_sockets: true,
            },
            Duration::from_secs(15),
        )
        .expect("C5 Spell Staff fair compare must succeed");
    if let Some(sfc) = staff_cmp.fair_compare.as_ref() {
        println!(
            "C5 Spell Staff Fair Compare: sockets={} runes={:?}",
            sfc.simulated_sockets, sfc.added_runes
        );
        assert_eq!(sfc.simulated_sockets, 2, "C5: Spell Staff must have 2 natural sockets");
    } else {
        panic!("C5: Unsocketed Spell Staff must produce fair_compare with 2 sockets");
    }

    handle.shutdown();
}

#[test]
fn v52_pass2_gate2_failed_boot_recovers_via_reload_bundle() {
    let broken_dir = std::env::temp_dir().join(format!(
        "arc-pob2-broken-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&broken_dir);
    std::fs::create_dir_all(broken_dir.join("src")).unwrap();
    // Corrupt HeadlessWrapper.lua triggers initial boot error
    std::fs::write(broken_dir.join("src/HeadlessWrapper.lua"), "not valid lua @@@").unwrap();

    let handle = PoBEngineHandle::spawn(Some(broken_dir.clone()));
    // Wait briefly for initial boot failure to settle
    let deadline = Instant::now() + Duration::from_secs(5);
    while handle.status().booting && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(25));
    }
    let st_fail = handle.status();
    assert!(!st_fail.ready, "Broken bundle must not mark engine ready");
    assert!(st_fail.error.is_some(), "Broken bundle must record boot error");

    // Gate #2 CRITICAL-3: Worker MUST still accept ReloadBundle and recover cleanly!
    let real_bundle = resolve_bundled_pob2_dir().expect("bundled pob2-runtime present");
    let st_ok = handle
        .reload_bundle(Some(real_bundle), Duration::from_secs(25))
        .expect("ReloadBundle MUST recover worker after initial boot failure");
    assert!(st_ok.ready, "Recovered worker must be ready");
    assert_eq!(st_ok.reload_gen, 1);
    assert!(st_ok.error.is_none());

    handle.shutdown();
    let _ = std::fs::remove_dir_all(&broken_dir);
}

#[test]
fn v60_math_engine_mana_spirit_shockburst_distance_anoint_and_json_import() {
    let handle = PoBEngineHandle::spawn(None);
    handle
        .wait_until_ready(Duration::from_secs(30))
        .expect("warm worker boot");

    // (d) Verify default PobCombatConfig has full_mana = false and enemy_distance = 40 (4.0m)
    let def_cfg = PobCombatConfig::default();
    assert!(!def_cfg.full_mana, "Default full_mana must be false");
    assert_eq!(def_cfg.enemy_distance, 40, "Default enemy_distance must be 40 (4.0m)");

    // Build a Lv 82 Endgame Gemling with Lv 18 Rapid Shot (+ Close Combat II for distance check),
    // Lv 18 Q20 Shockburst Shards (+ Close Combat II) as Boss,
    // and 4x 30-Spirit buffs exercising real PoE 2 1.0 reservationMultiplier supports:
    // Find Weakness (120% = +6 on Herald of Thunder AND +6 via Wind Dancer's sibling Gale Force),
    // Dialla's Desire (90% = -3 on Charge Regulation), and Charge Profusion II (manaMultiplier only, +0)!
    let mut gear = BTreeMap::new();
    gear.insert(
        "Weapon 1".to_string(),
        "Item Class: Crossbows\nRarity: Rare\nOverdrive Repeater\nIntricate Crossbow\n--------\nQuality: +20% (augmented)\nSockets: S S\n--------\nItem Level: 82\n--------\n40% increased Physical Damage (rune)\n--------\n140% increased Physical Damage\nAdds 24 to 55 Physical Damage\nAdds 15 to 95 Lightning Damage\n25% increased Attack Speed\n+2 to Level of all Projectile Skills".to_string(),
    );
    gear.insert(
        "Body Armour".to_string(),
        "Item Class: Body Armours\nRarity: Rare\nSpirit Vest\nWaxed Jacket\n--------\nItem Level: 80\n--------\n+100 to maximum Life\n+20 to Spirit\n+35% to Fire Resistance\n+35% to Cold Resistance\n+35% to Lightning Resistance".to_string(),
    );

    let make_gem = |name: &str, level: u32, quality: u32| PobGemInput {
        name: name.to_string(),
        game_id: None,
        level,
        quality,
        enabled: true,
        count: 1,
        ..Default::default()
    };

    let base_input = PobCharacterInput {
        class_name: "Mercenary".to_string(),
        ascendancy_name: "Gemling Legionnaire".to_string(),
        level: 82,
        passive_node_ids: Vec::new(),
        passive_string_ids: Vec::new(),
        passive_weapon_sets: BTreeMap::new(),
        attribute_overrides: BTreeMap::new(),
        passive_string_attr_overrides: BTreeMap::new(),
        quest_reward_node_ids: Vec::new(),
        variant_overrides: BTreeMap::new(),
        equipped_gear: gear,
        skills: vec![
            PobSkillGroupInput {
                label: "Rapid Shot".to_string(),
                role: "clear".to_string(),
                enabled: true,
                include_in_full_dps: true,
                weapon_set: 0,
                gems: vec![
                    make_gem("Rapid Shot", 19, 0),
                    make_gem("Rapid Attacks II", 1, 0),
                    make_gem("Elemental Armament II", 1, 0),
                    make_gem("Close Combat II", 1, 0),
                    make_gem("Fork", 1, 0),
                ],
            },
            PobSkillGroupInput {
                label: "Shockburst Shards".to_string(),
                role: "boss".to_string(),
                enabled: true,
                include_in_full_dps: false,
                weapon_set: 0,
                gems: vec![
                    make_gem("Shockburst Shards", 18, 20),
                    make_gem("Rapid Attacks II", 1, 0),
                    make_gem("Elemental Armament II", 1, 0),
                    make_gem("Close Combat II", 1, 0),
                ],
            },
            PobSkillGroupInput {
                label: "Herald of Thunder".to_string(),
                role: "buff".to_string(),
                enabled: true,
                include_in_full_dps: false,
                weapon_set: 0,
                gems: vec![
                    make_gem("Herald of Thunder", 18, 0),
                    make_gem("Find Weakness", 1, 0),
                ],
            },
            PobSkillGroupInput {
                label: "Wind Dancer".to_string(),
                role: "buff".to_string(),
                enabled: true,
                include_in_full_dps: false,
                weapon_set: 0,
                gems: vec![
                    make_gem("Wind Dancer", 18, 0),
                    make_gem("Find Weakness", 1, 0),
                ],
            },
            PobSkillGroupInput {
                label: "Combat Frenzy".to_string(),
                role: "buff".to_string(),
                enabled: true,
                include_in_full_dps: false,
                weapon_set: 0,
                gems: vec![
                    make_gem("Combat Frenzy", 18, 0),
                    make_gem("Charge Profusion II", 1, 0),
                ],
            },
            PobSkillGroupInput {
                label: "Charge Regulation".to_string(),
                role: "buff".to_string(),
                enabled: true,
                include_in_full_dps: false,
                weapon_set: 0,
                gems: vec![
                    make_gem("Charge Regulation", 18, 0),
                    make_gem("Dialla's Desire", 1, 0),
                ],
            },
        ],
        config: PobCombatConfig {
            resistance_penalty: -60,
            auto_resistance_penalty: false,
            enemy_is_boss: "Boss".to_string(),
            enemy_level: Some(82),
            custom_mods: vec![
                "+30 to Spirit".to_string(),
                "+30 to Spirit".to_string(),
                "+40 to Spirit".to_string(),
            ],
            ..Default::default()
        },
    };

    let sheet = handle
        .sync_character(base_input.clone(), true, Duration::from_secs(15))
        .expect("v6.0 baseline sync must succeed");

    println!(
        "v6.0 Baseline: Clear={} ({:.1} DPS @ dist={}, fullMana={}) | Mana: cost={:.1}, burn={:.1}/s, rec={:.1}/s, net={:+.1}/s | Spirit: {}/{} (strict reserved={}, unres={}, warn={:?}) | Boss={} merged={:?} (singleFrag={:?} x {:?} + pulse={:?})",
        sheet.clear_skill_name,
        sheet.metrics.combined_dps,
        sheet.config.enemy_distance,
        sheet.config.full_mana,
        sheet.metrics.mana_cost,
        sheet.metrics.mana_cost_per_sec,
        sheet.metrics.boss_mana_recovery,
        sheet.metrics.mana_sustain_net,
        sheet.metrics.spirit_unreserved,
        sheet.metrics.spirit,
        sheet.metrics.spirit_reserved_strict,
        sheet.metrics.spirit_unreserved_strict,
        sheet.metrics.spirit_headroom_warning,
        sheet.boss_skill_name.as_deref().unwrap_or("-"),
        sheet.boss_dps_merged,
        sheet.boss_dps_single_frag,
        sheet.boss_proj_count,
        sheet.boss_pulse_dps,
    );

    // (a) Real Rapid Shot Mana cost & sustained burn on Lv 18+ and drops >= 28% with Efficiency I
    // Note: PoE 2 1.0.1 cut Rapid Shot base mana cost by ~50% (Lv 21: 5 base -> 7.0 per shot after supports,
    // ~65-80/s sustained burn vs ~14 per shot / >100/s pre-1.0.1).
    assert!(
        sheet.metrics.mana_cost >= 5.0 && sheet.metrics.mana_cost <= 25.0,
        "Rapid Shot Lv 18+ per-shot mana cost must be reconstructed in [5.0, 25.0] (got {})",
        sheet.metrics.mana_cost
    );
    assert!(
        sheet.metrics.mana_cost_per_sec > 50.0,
        "Rapid Shot Lv 18+ sustained mana burn must exceed 50/s (got {:.1}/s)",
        sheet.metrics.mana_cost_per_sec
    );
    assert!(
        sheet.metrics.mana_sustain_net < 0.0,
        "Rapid Shot without Efficiency/leech should show negative mana sustain net (got {:.1}/s)",
        sheet.metrics.mana_sustain_net
    );

    let mut eff_input = base_input.clone();
    eff_input.skills[0].gems.push(make_gem("Efficiency I", 1, 0));
    let eff_sheet = handle
        .sync_character(eff_input, true, Duration::from_secs(15))
        .expect("Efficiency I sync must succeed");
    let drop_pct =
        (1.0 - (eff_sheet.metrics.mana_cost_per_sec / sheet.metrics.mana_cost_per_sec)) * 100.0;
    println!(
        "v6.0 Efficiency I: {:.1}/s -> {:.1}/s (drop {:.1}%)",
        sheet.metrics.mana_cost_per_sec, eff_sheet.metrics.mana_cost_per_sec, drop_pct
    );
    assert!(
        drop_pct >= 28.0,
        "Efficiency I must drop Rapid Shot Mana/sec by >= 28% (got {:.1}%: {:.1}/s -> {:.1}/s)",
        drop_pct,
        sheet.metrics.mana_cost_per_sec,
        eff_sheet.metrics.mana_cost_per_sec
    );

    // (b) Strict PoE 2 1.0 Spirit reservation honors ONLY real `reservationMultiplier` supports:
    // 36 (Herald + Find Weakness 120% = +6) + 36 (Wind Dancer + Find Weakness 120% via sibling Gale Force = +6)
    // + 30 (Combat Frenzy + Charge Profusion II manaMultiplier-only = +0) + 27 (Charge Regulation + Dialla's Desire 90% = -3)
    // = 129 / 120 -> -9 overcap!
    assert_eq!(sheet.metrics.spirit, 120);
    assert_eq!(
        sheet.metrics.spirit_reserved_strict, 129,
        "Strict Spirit must honor Find Weakness 1.20x (+6 x2) & Dialla's Desire 0.90x (-3), while NOT inflating Charge Profusion II -> 129"
    );
    assert_eq!(
        sheet.metrics.spirit_unreserved_strict, -9,
        "Strict unreserved Spirit must report -9 overcap (got {})",
        sheet.metrics.spirit_unreserved_strict
    );
    assert!(
        sheet
            .metrics
            .spirit_headroom_warning
            .as_deref()
            .unwrap_or("")
            .contains("overcap"),
        "Strict Spirit headroom warning must flag overcap, got: {:?}",
        sheet.metrics.spirit_headroom_warning
    );

    // Verify manaMultiplier-only supports (Charge Profusion II & Surprise Attack) NEVER falsely inflate Spirit in PoE 2 1.0,
    // and verify Dialla's Desire (90% = -3 Sp) reduces reservation cleanly in isolation (120 -> 117 / +3 free)!
    let mut no_res_mult_input = base_input.clone();
    no_res_mult_input.skills[2].gems = vec![make_gem("Herald of Thunder", 18, 0)];
    no_res_mult_input.skills[3].gems = vec![
        make_gem("Wind Dancer", 18, 0),
        make_gem("Surprise Attack", 1, 0),
    ];
    no_res_mult_input.skills[4].gems = vec![
        make_gem("Combat Frenzy", 18, 0),
        make_gem("Charge Profusion II", 1, 0),
    ];
    no_res_mult_input.skills[5].gems = vec![make_gem("Charge Regulation", 18, 0)];
    let clean_sp_sheet = handle
        .sync_character(no_res_mult_input.clone(), true, Duration::from_secs(15))
        .expect("manaMultiplier-only Spirit check sync must succeed");
    assert_eq!(
        clean_sp_sheet.metrics.spirit_reserved_strict, 120,
        "Charge Profusion II & Surprise Attack (manaMultiplier only, NO reservationMultiplier) must NOT inflate Spirit (expected 120, got {})",
        clean_sp_sheet.metrics.spirit_reserved_strict
    );
    assert_eq!(clean_sp_sheet.metrics.spirit_unreserved_strict, 0);

    let mut dialla_only_input = no_res_mult_input;
    dialla_only_input.skills[5]
        .gems
        .push(make_gem("Dialla's Desire", 1, 0));
    let dialla_sheet = handle
        .sync_character(dialla_only_input, true, Duration::from_secs(15))
        .expect("Dialla's Desire 90% Spirit check sync must succeed");
    assert_eq!(
        dialla_sheet.metrics.spirit_reserved_strict, 117,
        "Dialla's Desire (90% reservationMultiplier) must reduce 30 Sp -> 27 Sp (total 117/120), got {}",
        dialla_sheet.metrics.spirit_reserved_strict
    );
    assert_eq!(dialla_sheet.metrics.spirit_unreserved_strict, 3);

    // (c) True Shockburst Shards Point-Blank Boss DPS: bossDpsMerged > bossDpsSingleFrag * 5
    let single_frag = sheet
        .boss_dps_single_frag
        .expect("Shockburst Shards must export boss_dps_single_frag");
    let pulse_dps = sheet
        .boss_pulse_dps
        .expect("Shockburst Shards must export boss_pulse_dps");
    let proj_count = sheet
        .boss_proj_count
        .expect("Shockburst Shards must export boss_proj_count");
    let merged = sheet
        .boss_dps_merged
        .expect("Shockburst Shards must export boss_dps_merged");
    assert!(single_frag > 0.0, "singleFrag DPS must be positive");
    assert!(pulse_dps > 0.0, "Pulse DPS (statSet=2) must be positive");
    assert!(
        proj_count >= 10,
        "Q20 Shockburst Shards must have >= 10 fragments (8 base + 2 from Q20), got {proj_count}"
    );
    assert!(
        merged > single_frag * 5.0,
        "Shockburst Shards merged DPS ({merged}) must exceed singleFrag * 5 ({})",
        single_frag * 5.0
    );
    assert!(
        (sheet.boss_dps.unwrap_or(0.0) - merged).abs() < 0.2,
        "sheet.boss_dps must equal boss_dps_merged for Shockburst Shards"
    );
    assert_eq!(sheet.metrics.boss_dps_merged, Some(merged));

    // Verify Clear vs Boss distance separation: Clear Rapid Shot at 4.0m (40) gets NO Close Combat II bonus,
    // whereas moving Clear to 1.2m (12) lifts Clear DPS substantially!
    let mut close_cfg = base_input.config.clone();
    close_cfg.enemy_distance = 12;
    handle
        .sync_character(base_input.clone(), true, Duration::from_secs(15))
        .unwrap();
    let close_sheet = handle
        .update_config(close_cfg, Duration::from_secs(15))
        .expect("update_config to 1.2m must succeed");
    println!(
        "v6.0 Distance Separation: Clear @ 4.0m = {:.1} DPS vs @ 1.2m = {:.1} DPS (+{:.1}%)",
        sheet.metrics.combined_dps,
        close_sheet.metrics.combined_dps,
        (close_sheet.metrics.combined_dps / sheet.metrics.combined_dps.max(1.0) - 1.0) * 100.0
    );
    assert!(
        close_sheet.metrics.combined_dps > sheet.metrics.combined_dps * 1.15,
        "Close Combat II must NOT inflate Clear DPS at default 4.0m distance!"
    );

    // (d) Anoint Ranker: Chakra of Thought must NOT hijack #1 on a mana-starved Rapid Shot build & carries manaWarning!
    handle
        .sync_character(base_input, true, Duration::from_secs(15))
        .unwrap();
    let anoints = handle
        .rank_anoints(
            PobAnointRankRequest {
                mode: "balanced".to_string(),
                limit: Some(500),
            },
            Duration::from_secs(25),
        )
        .expect("rank_anoints must succeed");
    assert!(!anoints.recommendations.is_empty());
    assert_ne!(
        anoints.recommendations[0].name, "Chakra of Thought",
        "Chakra of Thought must NOT hijack #1 anoint on a mana-starved Rapid Shot build!"
    );
    if let Some(chakra) = anoints
        .recommendations
        .iter()
        .find(|a| a.name == "Chakra of Thought")
    {
        println!(
            "v6.0 Chakra of Thought demoted: score={:.2}, warn={:?} (vs #1 {} score={:.2})",
            chakra.composite_score,
            chakra.mana_warning,
            anoints.recommendations[0].name,
            anoints.recommendations[0].composite_score
        );
        assert!(
            chakra
                .mana_warning
                .as_deref()
                .unwrap_or("")
                .contains("Drains Rapid Shot mana"),
            "Chakra of Thought must carry manaWarning, got: {:?}",
            chakra.mana_warning
        );
    }

    // (e) ARC_BRIDGE.import_character_json via PoBEngineHandle::import_character_json
    let sample_char_json = serde_json::json!({
        "character": {
            "name": "ArcTestMerc",
            "class": "Mercenary",
            "league": "Standard",
            "level": 42,
            "equipment": [
                {
                    "inventoryId": "Ring",
                    "frameType": 2,
                    "name": "Storm Band",
                    "typeLine": "Ruby Ring",
                    "ilvl": 40,
                    "implicitMods": ["+25% to Fire Resistance"],
                    "explicitMods": ["+50 to maximum Life", "+20% to Cold Resistance"]
                }
            ],
            "jewels": [],
            "skills": [],
            "passives": {
                "hashes": [],
                "specialisations": {},
                "skill_overrides": {},
                "jewel_data": {},
                "quest_stats": []
            }
        }
    })
    .to_string();
    let imported = handle
        .import_character_json(sample_char_json)
        .expect("import_character_json must succeed");
    println!(
        "v6.0 import_character_json: ok={:?} name={:?} class={:?} lvl={:?} gear_keys={:?}",
        imported["ok"],
        imported["name"],
        imported["className"],
        imported["level"],
        imported["equippedGear"]
            .as_object()
            .map(|m| m.keys().collect::<Vec<_>>())
    );
    assert_eq!(imported["ok"], Value::Bool(true), "import_character_json err: {imported}");
    assert_eq!(imported["name"], Value::String("ArcTestMerc".to_string()));
    assert_eq!(imported["className"], Value::String("Mercenary".to_string()));
    assert_eq!(imported["level"].as_u64(), Some(42));
    assert!(
        imported["equippedGear"]["Ring 1"].is_string(),
        "Ring 1 must be imported from GGG equipment JSON"
    );
    assert!(
        imported["sheet"]["metrics"]["life"].as_i64().unwrap_or(0) > 100,
        "Imported character sheet must compute live PoB2 metrics"
    );

    handle.shutdown();
}

#[test]
fn v70_waystone_metrics_and_craft_simulator_full_matrix() {
    let handle = PoBEngineHandle::spawn(None);
    handle
        .wait_until_ready(Duration::from_secs(30))
        .expect("warm worker boot");

    // ------------------------------------------------------------------
    // 1. Verify the 4 backwards-compatible Waystone Danger metrics
    // ------------------------------------------------------------------
    let mut input = sample_cnvert_input();
    input.config.custom_mods.push("Damage Penetrates 15% Lightning Resistance".to_string());
    let sheet_lpen = handle
        .sync_character(input.clone(), true, Duration::from_secs(15))
        .expect("sync baseline character (light pen)");
    assert!(
        sheet_lpen.metrics.ele_pen_max > 0.5 && sheet_lpen.metrics.ele_pen_max < 12.0,
        "15% Lightning Pen on Fire-dominant Rapid Shot must be share-weighted (got {})",
        sheet_lpen.metrics.ele_pen_max
    );
    input.config.custom_mods.pop();
    input.config.custom_mods.push("Damage Penetrates 15% Elemental Resistances".to_string());
    let sheet = handle
        .sync_character(input.clone(), true, Duration::from_secs(15))
        .expect("sync baseline character");
    println!(
        "v7.0 Waystone Metrics (Xbow): block={:.1}% esRech={:.1}/s elePenMax={:.1}% (lightPenWeighted={:.1}%) eleDpsShare={:.4}",
        sheet.metrics.block_chance,
        sheet.metrics.es_recharge_rate,
        sheet.metrics.ele_pen_max,
        sheet_lpen.metrics.ele_pen_max,
        sheet.metrics.ele_dps_share,
    );
    assert!(sheet.metrics.block_chance >= 0.0 && sheet.metrics.block_chance <= 100.0);
    assert!(
        sheet.metrics.es_recharge_rate > 0.0,
        "Character with Energy Shield gear must report positive es_recharge_rate (got {})",
        sheet.metrics.es_recharge_rate
    );
    assert!(
        sheet.metrics.ele_pen_max >= 14.5,
        "Custom 15% Elemental Pen must surface at full share weight in ele_pen_max (got {})",
        sheet.metrics.ele_pen_max
    );
    assert!(
        sheet.metrics.ele_dps_share > 0.25 && sheet.metrics.ele_dps_share <= 1.0,
        "Rapid Shot with Fire conversion + Cold/Light flat must have ele_dps_share in (0.25, 1.0] (got {})",
        sheet.metrics.ele_dps_share
    );

    // Verify Shield Block Chance > 0 on a Sword+Shield setup
    let mut shield_input = input.clone();
    shield_input.equipped_gear.insert(
        "Weapon 1".to_string(),
        "Item Class: One Hand Maces\nRarity: Normal\nWooden Club\n--------\nItem Level: 40".to_string(),
    );
    shield_input.equipped_gear.insert(
        "Weapon 2".to_string(),
        "Item Class: Shields\nRarity: Normal\nSplintered Tower Shield\n--------\nChance to Block: 25%\nArmour: 50\n--------\nItem Level: 40".to_string(),
    );
    let shield_sheet = handle
        .sync_character(shield_input, true, Duration::from_secs(15))
        .expect("sync shield character");
    assert!(
        shield_sheet.metrics.block_chance >= 20.0,
        "Tower Shield must produce block_chance >= 20% (got {})",
        shield_sheet.metrics.block_chance
    );

    // Restore Crossbow character for crafting tests
    handle
        .sync_character(input.clone(), true, Duration::from_secs(15))
        .expect("restore xbow character");

    // ------------------------------------------------------------------
    // 2. Real Ctrl+Alt+C Crossbow (2P / 2S -> 1 open Prefix, 1 open Suffix)
    // ------------------------------------------------------------------
    let xbow_ctrl_alt_c = r#"Item Class: Crossbows
Rarity: Rare
Storm Repeater
Bombard Crossbow
--------
Physical Damage: 68-174 (augmented)
Critical Hit Chance: 5.00%
Attacks per Second: 1.75
Reload Time: 0.72
--------
Requires: Level 58, 70 Str, 70 Dex
--------
Item Level: 79
--------
{ Prefix Modifier "Tyrannical" (Tier: 2) — Damage, Physical, Attack }
155(155-169)% increased Physical Damage
{ Prefix Modifier "Flaring" (Tier: 1) — Damage, Physical, Attack }
Adds 24(21-28) to 46(41-52) Physical Damage
{ Suffix Modifier "of Acclaim" (Tier: 2) — Attack, Speed }
18(17-19)% increased Attack Speed
{ Suffix Modifier "of the Bear" (Tier: 7) — Attribute }
+15(13-16) to Strength"#;

    // First call warms mod parse cache; second call (after config change) measures warm quick latency
    let xbow_cold = handle
        .analyze_craft(
            PobCraftAnalysisRequest {
                raw_text: xbow_ctrl_alt_c.to_string(),
                slot_name: Some("Weapon 1".to_string()),
                mode: "quick".to_string(),
            },
            Duration::from_secs(10),
        )
        .expect("xbow craft analysis must succeed");
    assert!(xbow_cold.ok, "err={:?}", xbow_cold.error);
    assert!(xbow_cold.craftable);
    assert!(!xbow_cold.cached);
    assert!(!xbow_cold.inferred_affixes, "Ctrl+Alt+C must not set inferred_affixes");
    assert_eq!(xbow_cold.rarity, "RARE");
    assert_eq!(xbow_cold.item_level, 79);
    assert_eq!(xbow_cold.max_prefixes, 3);
    assert_eq!(xbow_cold.max_suffixes, 3);
    assert_eq!(xbow_cold.prefix_count, 2);
    assert_eq!(xbow_cold.suffix_count, 2);
    assert_eq!(xbow_cold.open_prefixes, 1);
    assert_eq!(xbow_cold.open_suffixes, 1);
    assert_eq!(xbow_cold.weight_mode, "weighted");
    assert_eq!(xbow_cold.weight_source, "poe2db-empirical-v2");
    // Verify real empirical weights loaded on Crossbow (not uniform 1.0!)
    let weighted_tiers: Vec<&CraftModTier> = xbow_cold
        .groups
        .iter()
        .filter(|g| g.pool == "normal")
        .flat_map(|g| g.tiers.iter())
        .filter(|t| !t.weight_estimated)
        .collect();
    assert!(
        weighted_tiers.len() >= 20,
        "Expected >= 20 empirically weighted tiers on ilvl 79 Crossbow, got {}",
        weighted_tiers.len()
    );
    assert!(
        weighted_tiers.iter().any(|t| (t.weight - 1000.0).abs() < 1.0)
            && weighted_tiers.iter().any(|t| t.weight < 500.0),
        "Expected realistic PoE 2 weight spread (e.g. 25..1000) instead of flat uniform weights"
    );

    // Whittling target must be lowest-ilvl non-fractured explicit ("of the Bear", level 22!)
    let wt = xbow_cold
        .whittling_target
        .as_ref()
        .expect("whittling target must exist on Rare with 4 non-fractured mods");
    assert_eq!(
        wt.group, "Strength",
        "Lowest-ilvl mod on Crossbow must be Strength ('of the Bear' lvl 22), got {:?}",
        wt
    );

    // Verify ilvl breakpoints detected (ilvl 79 -> ilvl 80-83 unlocks exist on Crossbow!)
    assert!(
        !xbow_cold.ilvl_breakpoints.is_empty(),
        "ilvl 79 Crossbow should detect ilvl 80-83 breakpoints"
    );

    // Verify all key craft actions computed & order-statistic math holds: 1-of-6 >= 1-of-3 >= single draw
    let find_act = |res: &PobCraftAnalysisResult, id: &str| {
        res.actions.iter().find(|a| a.id == id).cloned()
    };
    let exalt = find_act(&xbow_cold, "exalt").expect("exalt action");
    let greater_ex = find_act(&xbow_cold, "greater_exalt").expect("greater_exalt action");
    let perfect_ex = find_act(&xbow_cold, "perfect_exalt").expect("perfect_exalt action");
    let sinistral = find_act(&xbow_cold, "sinistral_exalt").expect("sinistral_exalt action");
    let dextral = find_act(&xbow_cold, "dextral_exalt").expect("dextral_exalt action");
    let homog = find_act(&xbow_cold, "homogenising_exalt").expect("homogenising_exalt action");
    let _homog_gr = find_act(&xbow_cold, "homog_greater_exalt").expect("homog_greater_exalt action");
    let two_draw = find_act(&xbow_cold, "greater_exaltation_omen").expect("greater_exaltation_omen action");
    let _whittle = find_act(&xbow_cold, "whittling_chaos").expect("whittling_chaos action");
    let _sin_erasure = find_act(&xbow_cold, "sinistral_erasure_chaos").expect("sinistral_erasure_chaos action");
    let _dex_erasure = find_act(&xbow_cold, "dextral_erasure_chaos").expect("dextral_erasure_chaos action");
    let bone3 = find_act(&xbow_cold, "preserved_bone").expect("preserved_bone action");
    let echoes6 = find_act(&xbow_cold, "abyssal_echoes").expect("abyssal_echoes action");

    assert!(perfect_ex.ev_score >= exalt.ev_score - 0.05);
    assert!(greater_ex.ev_score >= exalt.ev_score - 0.05);
    assert!(two_draw.ev_score > exalt.ev_score, "2-draw Greater Exaltation EV must exceed single Exalt");
    assert!(
        echoes6.ev_score >= bone3.ev_score,
        "1-of-6 Abyssal Echoes EV ({}) must be >= 1-of-3 Bone EV ({})",
        echoes6.ev_score,
        bone3.ev_score
    );
    assert!(
        bone3.ev_score >= exalt.ev_score,
        "1-of-3 Abyssal Bone EV ({}) must be >= single Exalt EV ({})",
        bone3.ev_score,
        exalt.ev_score
    );
    assert!(sinistral.pool_size > 0 && dextral.pool_size > 0 && homog.pool_size > 0);
    // Occupied groups must NOT appear in exalt pool
    assert!(
        !xbow_cold.groups.iter().any(|g| g.pool == "normal" && g.group == "Strength"),
        "Already-occupied Strength group must be excluded from rollable groups"
    );

    // Verify cache HIT returns cached = true
    let xbow_cached = handle
        .analyze_craft(
            PobCraftAnalysisRequest {
                raw_text: xbow_ctrl_alt_c.to_string(),
                slot_name: Some("Weapon 1".to_string()),
                mode: "quick".to_string(),
            },
            Duration::from_secs(10),
        )
        .expect("cached xbow craft analysis");
    assert!(xbow_cached.cached, "Second identical call must hit 64-entry LRU cache");

    // Bump build rev via update_config -> must invalidate craft cache AND measure warm latency
    let mut cfg2 = input.config.clone();
    cfg2.moving = true;
    handle.update_config(cfg2, Duration::from_secs(10)).expect("update_config");
    let xbow_warm = handle
        .analyze_craft(
            PobCraftAnalysisRequest {
                raw_text: xbow_ctrl_alt_c.to_string(),
                slot_name: Some("Weapon 1".to_string()),
                mode: "quick".to_string(),
            },
            Duration::from_secs(10),
        )
        .expect("warm xbow craft analysis after config change");
    assert!(!xbow_warm.cached, "Config update must invalidate craft cache");
    println!(
        "v7.0 Warm Quick Xbow Craft: {} ms (evaluated={} groups, budgetCapped={}, Exalt EV={:+.2}%, Homog EV={:+.2}%, Bone 1-of-3={:+.2}%, Echoes 1-of-6={:+.2}%)",
        xbow_warm.elapsed_ms,
        xbow_warm.evaluated_groups,
        xbow_warm.budget_capped,
        exalt.ev_score,
        homog.ev_score,
        bone3.ev_score,
        echoes6.ev_score,
    );
    assert!(
        xbow_warm.elapsed_ms < 450,
        "Warm quick craft analysis must stay fast (~90ms uncontended, <450ms under 12-way debug test contention; got {} ms)",
        xbow_warm.elapsed_ms
    );

    // Verify Preview Slam (`preview_craft_mod`)
    let top_group = xbow_warm
        .groups
        .iter()
        .find(|g| g.pool == "normal" && g.max_delta_dps_pct > 0.5)
        .expect("must have at least one positive DPS rollable group on Crossbow");
    let prev = handle
        .preview_craft_mod(
            PobCraftPreviewRequest {
                raw_text: xbow_ctrl_alt_c.to_string(),
                slot_name: Some("Weapon 1".to_string()),
                mod_id: top_group.top_mod_id.clone(),
                mod_text: top_group.top_text.clone(),
            },
            Duration::from_secs(10),
        )
        .expect("preview_craft_mod must succeed");
    println!(
        "v7.0 Preview Slam [{}]: {} (newDps={:.1}, newEhp={:.1}, manaNet={:+.1}, {} ms)",
        prev.mod_id, prev.summary, prev.new_dps, prev.new_ehp, prev.new_mana_net, prev.elapsed_ms
    );
    assert!(prev.ok);
    assert!(prev.delta_dps_pct > 0.0, "Preview slam of top DPS mod must yield positive DPS delta");

    // ------------------------------------------------------------------
    // 3. Caster Wand — CRITICAL Lightning Lockout Blocks Fire/Cold/Chaos/Phys Spell Mods!
    // ------------------------------------------------------------------
    let wand_ctrl_alt_c = r#"Item Class: Wands
Rarity: Rare
Tempest Branch
Attuned Wand
--------
Item Level: 82
--------
Grants Skill: Level 18 Mana Drain
--------
{ Prefix Modifier "Storming" (Tier: 1) — Elemental, Lightning, Caster, Gem }
+4 to Level of all Lightning Spell Skills
{ Suffix Modifier "of Finesse" (Tier: 3) — Caster, Speed }
21(20-23)% increased Cast Speed"#;

    let wand_res = handle
        .analyze_craft(
            PobCraftAnalysisRequest {
                raw_text: wand_ctrl_alt_c.to_string(),
                slot_name: None,
                mode: "quick".to_string(),
            },
            Duration::from_secs(10),
        )
        .expect("wand craft analysis");
    assert!(wand_res.ok && wand_res.craftable);
    assert_eq!(wand_res.prefix_count, 1);
    assert_eq!(wand_res.suffix_count, 1);
    assert!(
        wand_res.lockout_tags.contains(&"no_fire_spell_mods".to_string()),
        "Lightning Spell Skill mod on Wand MUST inject no_fire_spell_mods into lockout_tags, got {:?}",
        wand_res.lockout_tags
    );
    let fire_spell_leaked = wand_res.groups.iter().any(|g| {
        g.group.contains("FireSpell")
            || g.group.contains("ColdSpell")
            || g.group.contains("ChaosSpell")
            || g.group.contains("PhysicalSpell")
    });
    assert!(
        !fire_spell_leaked,
        "Caster element lockout MUST block all Fire/Cold/Chaos/Physical spell mods from rolling on Lightning Wand!"
    );

    // ------------------------------------------------------------------
    // 4. Fractured + Desecrated Ring (full mode: Bloodvials + Fractured Whittling Exclusion)
    // ------------------------------------------------------------------
    let ring_frac_des = r#"Item Class: Rings
Rarity: Rare
Dusk Loop
Ruby Ring
--------
Item Level: 82
--------
{ Implicit Modifier }
+25(20-30)% to Fire Resistance
--------
{ Fractured Prefix Modifier "Hale" (Tier: 13) — Resource, Life }
+15(10-19) to maximum Life
{ Prefix Modifier "Athlete's" (Tier: 4) — Resource, Life }
+65(60-79) to maximum Mana
{ Desecrated Suffix Modifier "of Ulaman" (Tier: 1) — Speed }
5(3-6)% increased Skill Speed
{ Suffix Modifier "of the Salamander" (Tier: 7) — Elemental, Fire, Resistance }
+13(11-15)% to Fire Resistance"#;

    let ring_res = handle
        .analyze_craft(
            PobCraftAnalysisRequest {
                raw_text: ring_frac_des.to_string(),
                slot_name: Some("Ring 1".to_string()),
                mode: "full".to_string(),
            },
            Duration::from_secs(15),
        )
        .expect("ring full craft analysis");
    assert!(ring_res.ok && ring_res.craftable);
    assert!(ring_res.has_fractured, "Must detect Fractured mod");
    assert!(ring_res.desecrated, "Must detect Desecrated mod");
    // Whittling MUST NOT pick the lvl 1 Fractured Hale Life mod!
    let ring_wt = ring_res.whittling_target.as_ref().expect("whittling target on ring");
    assert_ne!(
        ring_wt.group, "IncreasedLife",
        "Fractured lvl 1 Life mod MUST be excluded from whittlingTarget!"
    );
    // Desecrated already present -> MUST NOT offer 2nd Preserved Bone!
    assert!(
        !ring_res.actions.iter().any(|a| a.id == "preserved_bone"),
        "Already-Desecrated Ring must block 2nd Abyssal Bone!"
    );
    // Full mode on Ring with open Suffix & !hasBloodmarked MUST include Bloodvials!
    assert!(
        !ring_res.bloodvials.is_empty(),
        "Ring with open Suffix in full mode must evaluate ModBloodmarked Bloodvials"
    );
    println!(
        "v7.0 Fractured+Desecrated Ring (full, {} ms): whittleTarget={} (lvl {}), bloodvials={}, essences={}",
        ring_res.elapsed_ms,
        ring_wt.group,
        ring_wt.level,
        ring_res.bloodvials.len(),
        ring_res.essences.len(),
    );

    // ------------------------------------------------------------------
    // 5. Unrevealed "Desecrated Prefix" Rare Ring
    // ------------------------------------------------------------------
    let unrev_ring = r#"Item Class: Rings
Rarity: Rare
Abyss Band
Ruby Ring
--------
Item Level: 82
--------
+25% to Fire Resistance
--------
+70 to maximum Life
+32% to Cold Resistance
Desecrated Prefix"#;
    let unrev_res = handle
        .analyze_craft(
            PobCraftAnalysisRequest {
                raw_text: unrev_ring.to_string(),
                slot_name: Some("Ring 1".to_string()),
                mode: "quick".to_string(),
            },
            Duration::from_secs(10),
        )
        .expect("unrevealed desecrated ring");
    assert!(unrev_res.ok && unrev_res.craftable);
    assert!(unrev_res.has_unrevealed_desecrated);
    assert!(unrev_res.inferred_affixes, "Plain Ctrl+C must set inferred_affixes = true");
    assert_eq!(unrev_res.prefix_count, 2, "Life Prefix + Unrevealed Desecrated Prefix = 2 Prefixes");
    assert!(
        unrev_res.actions.iter().any(|a| a.id == "preserved_bone" || a.id == "abyssal_echoes"),
        "Unrevealed Desecrated item must compute 1-of-3 / 1-of-6 Unveil EV"
    );

    // ------------------------------------------------------------------
    // 6. Ruby Jewel (2P / 2S cap + ModJewel + LiquidEmotions in full mode)
    // ------------------------------------------------------------------
    let jewel_raw = r#"Item Class: Jewels
Rarity: Rare
Crimson Eye
Ruby
--------
Item Level: 80
--------
{ Prefix Modifier "Combat" (Tier: 1) — Damage, Attack }
10(8-12)% increased Attack Damage
{ Suffix Modifier "of Potency" (Tier: 1) — Damage, Critical }
15(12-18)% increased Critical Damage Bonus"#;
    let jewel_res = handle
        .analyze_craft(
            PobCraftAnalysisRequest {
                raw_text: jewel_raw.to_string(),
                slot_name: None,
                mode: "full".to_string(),
            },
            Duration::from_secs(15),
        )
        .expect("jewel full craft analysis");
    assert!(jewel_res.ok && jewel_res.craftable);
    assert_eq!(jewel_res.base_type, "Jewel");
    assert_eq!(jewel_res.max_prefixes, 2);
    assert_eq!(jewel_res.max_suffixes, 2);
    assert_eq!(jewel_res.open_prefixes, 1);
    assert_eq!(jewel_res.open_suffixes, 1);
    assert!(!jewel_res.groups.is_empty(), "Ruby Jewel must resolve ModJewel pool");
    assert!(!jewel_res.emotions.is_empty(), "Ruby Jewel in full mode must evaluate LiquidEmotions");

    // ------------------------------------------------------------------
    // 7. Corrupted / Sanctified / Unique Lock Checks
    // ------------------------------------------------------------------
    let corrupted_raw = format!("{xbow_ctrl_alt_c}\n--------\nCorrupted");
    let corr_res = handle
        .analyze_craft(
            PobCraftAnalysisRequest {
                raw_text: corrupted_raw,
                slot_name: Some("Weapon 1".to_string()),
                mode: "quick".to_string(),
            },
            Duration::from_secs(10),
        )
        .expect("corrupted item craft analysis");
    assert!(corr_res.ok);
    assert!(!corr_res.craftable, "Corrupted item MUST set craftable == false");
    assert!(corr_res.corrupted);
    assert!(corr_res.lock_reason.is_some());
    assert!(corr_res.actions.is_empty());

    let unique_raw = r#"Item Class: Rings
Rarity: Unique
Blistering Bond
Ruby Ring
--------
Item Level: 80
--------
+24% to Fire Resistance
--------
+40 to maximum Life
+24% to Fire Resistance"#;
    let uniq_res = handle
        .analyze_craft(
            PobCraftAnalysisRequest {
                raw_text: unique_raw.to_string(),
                slot_name: Some("Ring 1".to_string()),
                mode: "full".to_string(),
            },
            Duration::from_secs(15),
        )
        .expect("unique item craft analysis");
    assert!(uniq_res.ok);
    assert!(!uniq_res.craftable, "Unique item MUST set craftable == false");
    assert!(!uniq_res.corrupted_pool.is_empty(), "Uncorrupted Unique must expose ModCorrupted Vaal outcomes");

    // ------------------------------------------------------------------
    // 8. Magic Armour EssenceDisplayDefences Placeholder Expansion
    // ------------------------------------------------------------------
    let magic_armour = r#"Item Class: Body Armours
Rarity: Magic
Stout Waxed Jacket
--------
Evasion Rating: 110
Energy Shield: 45
--------
Item Level: 75
--------
+70 to maximum Life"#;
    let magic_res = handle
        .analyze_craft(
            PobCraftAnalysisRequest {
                raw_text: magic_armour.to_string(),
                slot_name: Some("Body Armour".to_string()),
                mode: "full".to_string(),
            },
            Duration::from_secs(15),
        )
        .expect("magic armour full craft analysis");
    assert!(magic_res.ok && magic_res.craftable);
    assert_eq!(magic_res.max_prefixes, 1);
    assert_eq!(magic_res.max_suffixes, 1);
    let enh_ess = magic_res
        .essences
        .iter()
        .find(|e| e["name"].as_str().unwrap_or("").contains("Essence of Enhancement"))
        .expect("Magic Body Armour must evaluate Essence of Enhancement");
    println!("v7.0 Magic Armour EssenceDisplayDefences expanded: {enh_ess}");
    assert!(
        enh_ess["modText"].as_str().unwrap_or("").contains("Evasion and Energy Shield"),
        "EssenceDisplayDefences must expand to Evasion and Energy Shield on Waxed Jacket (dex_int_armour), got {enh_ess}"
    );
    assert!(
        enh_ess["evEhpPct"].as_f64().unwrap_or(0.0) > 0.0,
        "Expanded EssenceDisplayDefences must produce real non-zero PoB2 eHP gain!"
    );

    // ------------------------------------------------------------------
    // 9. Sanctified, Mirrored, Flask (1P/1S), and 6-mod Rare (Whittling only)
    // ------------------------------------------------------------------
    let sanct_res = handle
        .analyze_craft(
            PobCraftAnalysisRequest {
                raw_text: format!("{xbow_ctrl_alt_c}\n--------\nSanctified"),
                slot_name: Some("Weapon 1".to_string()),
                mode: "full".to_string(),
            },
            Duration::from_secs(10),
        )
        .expect("sanctified item");
    assert!(sanct_res.ok && !sanct_res.craftable && sanct_res.sanctified);
    assert!(sanct_res.corrupted_pool.is_empty(), "Sanctified item must lock Vaal outcomes too");

    let mirror_res = handle
        .analyze_craft(
            PobCraftAnalysisRequest {
                raw_text: format!("{xbow_ctrl_alt_c}\n--------\nMirrored"),
                slot_name: Some("Weapon 1".to_string()),
                mode: "quick".to_string(),
            },
            Duration::from_secs(10),
        )
        .expect("mirrored item");
    assert!(mirror_res.ok && !mirror_res.craftable && mirror_res.mirrored);

    let flask_raw = r#"Item Class: Life Flasks
Rarity: Magic
Dense Ultimate Life Flask
--------
Item Level: 75
--------
{ Prefix Modifier "Dense" (Tier: 6) — Flask }
44(41-45)% increased Recovery rate"#;
    let flask_res = handle
        .analyze_craft(
            PobCraftAnalysisRequest {
                raw_text: flask_raw.to_string(),
                slot_name: None,
                mode: "quick".to_string(),
            },
            Duration::from_secs(10),
        )
        .expect("magic flask");
    assert!(flask_res.ok && flask_res.craftable);
    assert_eq!(flask_res.max_prefixes, 1);
    assert_eq!(flask_res.max_suffixes, 1);
    assert_eq!(flask_res.open_prefixes, 0);
    assert_eq!(flask_res.open_suffixes, 1);
    assert!(flask_res.actions.iter().any(|a| a.id == "augment"));
    assert!(!flask_res.actions.iter().any(|a| a.id == "exalt" || a.id == "regal"));

    // ------------------------------------------------------------------
    // 10. Phase 0: Schema v2 tagOverrides (Crossbow 500 vs Ring 1000),
    //     Catalysing Exaltation, Omen of Light + Annul, & Targeted Annul
    // ------------------------------------------------------------------
    let open_xbow_raw = r#"Item Class: Crossbows
Rarity: Rare
Test Bolt
Alloy Crossbow
--------
Physical Damage: 50-110
Critical Hit Chance: 5.00%
Attacks per Second: 1.65
Reload Time: 0.70
--------
Item Level: 82
--------
{ Prefix Modifier "Heavy" (Tier: 8) — Damage, Physical, Attack }
45(40-49)% increased Physical Damage
{ Suffix Modifier "of Skill" (Tier: 6) — Attack, Speed }
7(5-7)% increased Attack Speed"#;
    let open_xbow = handle
        .analyze_craft(
            PobCraftAnalysisRequest {
                raw_text: open_xbow_raw.to_string(),
                slot_name: Some("Weapon 1".to_string()),
                mode: "quick".to_string(),
            },
            Duration::from_secs(10),
        )
        .expect("open xbow tagOverrides test");
    assert_eq!(open_xbow.weight_mode, "weighted");
    let xbow_str1 = open_xbow
        .groups
        .iter()
        .find(|g| g.pool == "normal" && g.group == "Strength")
        .and_then(|g| g.tiers.iter().find(|t| t.mod_id == "Strength1"))
        .expect("Strength1 must appear in open-suffix Crossbow pool");
    assert!(
        (xbow_str1.weight - 500.0).abs() < 0.1 && !xbow_str1.weight_estimated,
        "Schema v2 tagOverride must set Strength1=500 on Crossbow, got {:?}",
        xbow_str1
    );

    let cat_ring_raw = r#"Item Class: Rings
Rarity: Rare
Storm Loop
Ruby Ring
--------
Quality (Attack Modifiers): +20% (augmented)
--------
Item Level: 82
--------
+25% to Fire Resistance (implicit)
--------
{ Prefix Modifier "Stout" (Tier: 5) — Life }
+72(60-79) to maximum Life
{ Suffix Modifier "of the Furnace" (Tier: 4) — Elemental, Fire, Resistance }
+28(26-30)% to Fire Resistance
{ Desecrated Suffix Modifier }
+12% to Chaos Resistance (desecrated)"#;
    let cat_ring = handle
        .analyze_craft(
            PobCraftAnalysisRequest {
                raw_text: cat_ring_raw.to_string(),
                slot_name: Some("Ring 1".to_string()),
                mode: "full".to_string(),
            },
            Duration::from_secs(15),
        )
        .expect("catalyst + desecrated ring full analysis");
    assert_eq!(cat_ring.weight_mode, "weighted");
    let ring_str1 = cat_ring
        .groups
        .iter()
        .find(|g| g.pool == "normal" && g.group == "Strength")
        .and_then(|g| g.tiers.iter().find(|t| t.mod_id == "Strength1"))
        .expect("Strength1 must appear in open-suffix Ring pool");
    assert!(
        (ring_str1.weight - 1000.0).abs() < 0.1 && !ring_str1.weight_estimated,
        "Schema v2 default weight must keep Strength1=1000 on Ring, got {:?}",
        ring_str1
    );
    assert!(
        cat_ring.actions.iter().any(|a| a.id == "catalysing_exalt"),
        "20% Attack-catalysed Ring with open affix must evaluate catalysing_exalt"
    );
    assert!(
        cat_ring.actions.iter().any(|a| a.id == "omen_of_light_annul"),
        "Rare item with Desecrated mod must evaluate omen_of_light_annul"
    );
    assert!(
        cat_ring.actions.iter().any(|a| a.id == "sinistral_annul")
            && cat_ring.actions.iter().any(|a| a.id == "dextral_annul"),
        "Full mode Rare item must evaluate sinistral_annul and dextral_annul"
    );

    handle.shutdown();
}

#[test]
fn v702_minion_dps_and_tree_respec_optimizer() {
    let handle = PoBEngineHandle::spawn(None);
    handle
        .wait_until_ready(Duration::from_secs(30))
        .expect("warm worker boot");

    // 1. Minion Witch with Rattling Sceptre + Skeletal Arsonist must report positive Minion DPS
    let mut gear = BTreeMap::new();
    gear.insert(
        "Weapon 1".to_string(),
        r#"Item Class: Sceptres
Rarity: Rare
Mind Knell
Rattling Sceptre
--------
Spirit: 100
--------
Requires: Level 48
--------
Item Level: 73
--------
Grants Skill: Level 16 Skeletal Warrior Minion
+124 to maximum Mana
+3 to Level of all Minion Skills
Minions have 32% increased maximum Life"#
            .to_string(),
    );
    let input = PobCharacterInput {
        class_name: "Witch".to_string(),
        ascendancy_name: "Infernalist".to_string(),
        level: 55,
        passive_node_ids: Vec::new(),
        passive_string_ids: Vec::new(),
        passive_weapon_sets: BTreeMap::new(),
        attribute_overrides: BTreeMap::new(),
        passive_string_attr_overrides: BTreeMap::new(),
        quest_reward_node_ids: Vec::new(),
        variant_overrides: BTreeMap::new(),
        equipped_gear: gear,
        skills: vec![PobSkillGroupInput {
            label: "Skeletal Arsonist".to_string(),
            role: "clear".to_string(),
            enabled: true,
            include_in_full_dps: true,
            weapon_set: 0,
            gems: vec![
                PobGemInput {
                    name: "Skeletal Arsonist".to_string(),
                    game_id: None,
                    level: 14,
                    quality: 0,
                    enabled: true,
                    count: 4,
                    ..Default::default()
                },
                PobGemInput {
                    name: "Martial Tempo".to_string(),
                    game_id: None,
                    level: 1,
                    quality: 0,
                    enabled: true,
                    count: 1,
                    ..Default::default()
                },
            ],
        }],
        config: PobCombatConfig::default(),
    };

    let sheet = handle
        .sync_character(input, true, Duration::from_secs(20))
        .expect("Minion Witch sync_character must succeed");
    assert!(
        sheet.metrics.combined_dps > 10.0,
        "Minion Witch must report positive Minion CombinedDPS (got {})",
        sheet.metrics.combined_dps
    );
    assert!(
        sheet.metrics.is_minion_dps,
        "Minion Witch sheet must flag is_minion_dps = true"
    );

    let np_minion = handle
        .compute_node_power(
            PobNodePowerRequest {
                mode: "dps".to_string(),
                limit: Some(40),
                node_ids: Vec::new(),
                string_ids: Vec::new(),
            },
            Duration::from_secs(20),
        )
        .expect("Minion compute_node_power must succeed");
    assert!(np_minion.is_minion_dps, "NodePower must propagate is_minion_dps");
    assert!(!np_minion.nodes.is_empty(), "Must discover reachable nodes up to 5 hops");
    assert!(
        np_minion.nodes.iter().any(|n| n.hops >= 2 && !n.path_node_ids.is_empty()),
        "5-hop BFS must include multi-hop Notables with pathNodeIds"
    );
    assert!(
        np_minion.nodes.iter().any(|n| n.clear_dps_pct > 0.5),
        "Minion nodes near Witch start must yield positive Minion DPS gains!"
    );

    // 2. Build with allocated nodes must produce real refundCandidates (respec advisor)
    let mut alloc_ids: Vec<u32> = Vec::new();
    for n in np_minion.nodes.iter().take(3) {
        for pid in &n.path_node_ids {
            if !alloc_ids.contains(pid) {
                alloc_ids.push(*pid);
            }
        }
    }
    let input2 = PobCharacterInput {
        class_name: "Witch".to_string(),
        ascendancy_name: "Infernalist".to_string(),
        level: 55,
        passive_node_ids: alloc_ids,
        passive_string_ids: Vec::new(),
        passive_weapon_sets: BTreeMap::new(),
        attribute_overrides: BTreeMap::new(),
        passive_string_attr_overrides: BTreeMap::new(),
        quest_reward_node_ids: Vec::new(),
        variant_overrides: BTreeMap::new(),
        equipped_gear: BTreeMap::new(),
        skills: vec![PobSkillGroupInput {
            label: "Skeletal Arsonist".to_string(),
            role: "clear".to_string(),
            enabled: true,
            include_in_full_dps: true,
            weapon_set: 0,
            gems: vec![PobGemInput {
                name: "Skeletal Arsonist".to_string(),
                game_id: None,
                level: 14,
                quality: 0,
                enabled: true,
                count: 4,
                ..Default::default()
            }],
        }],
        config: PobCombatConfig::default(),
    };
    let _ = handle
        .sync_character(input2, true, Duration::from_secs(20))
        .expect("sync2");
    let np2 = handle
        .compute_node_power(
            PobNodePowerRequest {
                mode: "balanced".to_string(),
                limit: Some(30),
                node_ids: Vec::new(),
                string_ids: Vec::new(),
            },
            Duration::from_secs(20),
        )
        .expect("compute_node_power with allocated passives");
    assert!(
        !np2.refund_candidates.is_empty(),
        "Must return real refundCandidates for allocated passive branches"
    );
    assert!(np2.refund_candidates[0].points_freed >= 1);

    handle.shutdown();
}

#[test]
fn v707_tree_alignment_switchable_and_version_convert() {
    let handle = PoBEngineHandle::spawn(None);
    let st = handle
        .wait_until_ready(Duration::from_secs(30))
        .expect("PoB2 worker must boot");
    assert!(st.ready);

    // 1. Exported 1_0 atlas must include class-specific switchOptions (Witch/Duelist/etc.)
    //    AND preserve real Ascendancy free notables like Blood Mage's Sanguimancy (8415)!
    let atlas = handle
        .export_tree_atlas(Duration::from_secs(15))
        .expect("export_tree_atlas must succeed");
    assert!(atlas.ok && atlas.nodes.len() > 4500);
    let n4739 = atlas
        .nodes
        .iter()
        .find(|n| n.key == "4739")
        .expect("node 4739 present in 1_0 atlas");
    let sw4739 = n4739
        .switch_options
        .as_ref()
        .expect("node 4739 must export switchOptions");
    let witch_opt = sw4739.get("Witch").expect("Witch switchOption on 4739");
    assert_eq!(witch_opt.name, "Spell and Minion Damage");

    let n64046 = atlas
        .nodes
        .iter()
        .find(|n| n.key == "64046")
        .expect("node 64046 present in 1_0 atlas");
    assert_eq!(
        n64046
            .switch_options
            .as_ref()
            .and_then(|m| m.get("Witch"))
            .map(|o| o.name.as_str()),
        Some("Entropy")
    );
    assert!(
        atlas.nodes.iter().any(|n| n.key == "8415" && n.asc == "Blood Mage"),
        "Blood Mage's Sanguimancy (8415) must remain visible in Ascendancy atlas"
    );
    assert!(
        !atlas.nodes.iter().any(|n| n.name.contains("Tattoo of Ngamahu")),
        "Hidden campaign quest reward nodes must remain excluded"
    );

    // 2. Pure read-only inspect_pob_tree must convert 0_5 XML -> 1_0, extract WeaponSet1/2 & AttributeOverride,
    //    AND leave the active live build untouched!
    let _ = handle
        .sync_character(sample_cnvert_input(), true, Duration::from_secs(20))
        .expect("seed live build");
    let before_sheet = handle
        .get_character_sheet(Duration::from_secs(10))
        .expect("sheet before inspect");
    assert_eq!(before_sheet.class_name, "Mercenary");

    let sample_05_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2>
  <Build level="62" targetVersion="0_1" className="Witch" ascendClassName="Infernalist" mainSocketGroup="1"/>
  <Tree activeSpec="1">
    <Spec title="0.5 Witch Test" treeVersion="0_5" classId="1" ascendClassId="1" classInternalId="1" ascendancyInternalId="Witch1" secondaryAscendClassId="0" nodes="4739,18845,44871">
      <WeaponSet1 nodes="18845"/>
      <WeaponSet2 nodes="44871"/>
    </Spec>
  </Tree>
</PathOfBuilding2>"#;

    let insp = handle
        .inspect_pob_tree(
            PobImportRequest {
                code_or_xml: sample_05_xml.to_string(),
                name: None,
            },
            Duration::from_secs(15),
        )
        .expect("inspect_pob_tree must succeed");
    assert!(insp.ok, "inspect_pob_tree error: {:?}", insp.error);
    assert_eq!(insp.tree_version, "1_0", "0_5 target tree must auto-convert to 1_0");
    assert_eq!(insp.converted_from_tree_version.as_deref(), Some("0_5"));
    assert_eq!(insp.class_name, "Witch");
    assert_eq!(insp.passive_weapon_sets.get("18845").copied(), Some(1));
    assert_eq!(insp.passive_weapon_sets.get("44871").copied(), Some(2));

    let after_sheet = handle
        .get_character_sheet(Duration::from_secs(10))
        .expect("sheet after inspect");
    assert_eq!(
        after_sheet.class_name, "Mercenary",
        "Read-only inspect_pob_tree must NEVER mutate live build!"
    );

    // 3. Full import_build on 0_5 XML must also auto-convert to 1_0 & preserve WeaponSet1/2
    let imp = handle
        .import_build(
            PobImportRequest {
                code_or_xml: sample_05_xml.to_string(),
                name: Some("0.5 Witch Import".to_string()),
            },
            Duration::from_secs(20),
        )
        .expect("import_build on 0_5 XML must succeed");
    assert!(imp.error.is_none(), "import_build err: {:?}", imp.error);
    let imp_sheet = imp.sheet.expect("imported sheet");
    assert_eq!(imp_sheet.tree_version, "1_0");
    assert_eq!(imp.converted_from_tree_version.as_deref(), Some("0_5"));
    assert_eq!(imp.passive_weapon_sets.get("18845").copied(), Some(1));
    assert_eq!(imp.passive_weapon_sets.get("44871").copied(), Some(2));

    handle.shutdown();
}

#[test]
fn v720_inspect_compare_accuracy_and_multiclass_matrix() {
    let handle = PoBEngineHandle::spawn(None);
    let st = handle
        .wait_until_ready(Duration::from_secs(30))
        .expect("PoB2 worker must boot");
    assert!(st.ready);

    let make_gem = |name: &str, level: u32, count: u32| PobGemInput {
        name: name.to_string(),
        game_id: None,
        level,
        quality: 0,
        enabled: true,
        count,
        ..Default::default()
    };

    // ------------------------------------------------------------------
    // (a) Sceptre + Focus (Infernalist/Witch):
    //     Comparing a rare Sceptre in Weapon 1 while wearing a Focus in Weapon 2
    //     keeps unequips_offhand == false and preserves Focus ES!
    // ------------------------------------------------------------------
    let mut witch_gear = BTreeMap::new();
    witch_gear.insert(
        "Weapon 1".to_string(),
        "Item Class: Sceptres\nRarity: Rare\nAsh Rod\nRattling Sceptre\n--------\nItem Level: 60\n--------\n25% increased Spirit\n+1 to Level of all Minion Skills".to_string(),
    );
    witch_gear.insert(
        "Weapon 2".to_string(),
        "Item Class: Foci\nRarity: Rare\nAegis Focus\nTwig Focus\n--------\nItem Level: 60\n--------\n+95 to maximum Energy Shield\n+30% to Fire Resistance\n+30% to Cold Resistance".to_string(),
    );
    witch_gear.insert(
        "Body Armour".to_string(),
        "Item Class: Body Armours\nRarity: Rare\nOccult Mantle\nTattered Robe\n--------\nItem Level: 60\n--------\n+75 to maximum Life\n+35% to Fire Resistance\n+35% to Cold Resistance\n+35% to Lightning Resistance".to_string(),
    );
    let witch_input = PobCharacterInput {
        class_name: "Witch".to_string(),
        ascendancy_name: "Infernalist".to_string(),
        level: 60,
        passive_node_ids: Vec::new(),
        passive_string_ids: Vec::new(),
        passive_weapon_sets: BTreeMap::new(),
        attribute_overrides: BTreeMap::new(),
        passive_string_attr_overrides: BTreeMap::new(),
        quest_reward_node_ids: Vec::new(),
        variant_overrides: BTreeMap::new(),
        equipped_gear: witch_gear,
        skills: vec![PobSkillGroupInput {
            label: "Skeletal Arsonist".to_string(),
            role: "clear".to_string(),
            enabled: true,
            include_in_full_dps: true,
            weapon_set: 0,
            gems: vec![make_gem("Skeletal Arsonist", 14, 4)],
        }],
        config: PobCombatConfig {
            resistance_penalty: 0,
            auto_resistance_penalty: false,
            ..Default::default()
        },
    };
    let witch_sheet = handle
        .sync_character(witch_input, true, Duration::from_secs(15))
        .expect("Witch Infernalist Sceptre+Focus sync must succeed");
    assert!(
        witch_sheet.metrics.energy_shield >= 100,
        "Witch Focus must contribute significant Energy Shield (got {})",
        witch_sheet.metrics.energy_shield
    );
    let cand_sceptre = "Item Class: Sceptres\nRarity: Rare\nLord's Baton\nRattling Sceptre\n--------\nItem Level: 62\n--------\n35% increased Spirit\n+2 to Level of all Minion Skills\nAllies in your Presence deal 40% increased Damage";
    let cmp_sceptre = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: cand_sceptre.to_string(),
                slot_name: Some("Weapon 1".to_string()),
                simulate_fair_sockets: false,
            },
            Duration::from_secs(10),
        )
        .expect("Sceptre compare must succeed");
    let best_sceptre = cmp_sceptre
        .best
        .as_ref()
        .expect("Sceptre compare must return best slot delta");
    assert_eq!(best_sceptre.slot_name, "Weapon 1");
    assert!(
        !best_sceptre.unequips_offhand,
        "Comparing Sceptre in Weapon 1 while wearing Focus must keep unequips_offhand == false (warnings={:?})",
        best_sceptre.warnings
    );
    assert!(
        best_sceptre.es_delta >= 0,
        "Comparing Sceptre while wearing Focus must preserve Focus ES (es_delta={}, base_es={}, after_es={})",
        best_sceptre.es_delta,
        witch_sheet.metrics.energy_shield,
        best_sceptre.after_metrics.energy_shield
    );

    // ------------------------------------------------------------------
    // (b) 1H Wand vs Bow + Quiver, (c) Level Blocker + Resist Cap Break,
    // (d) Jewel compare (Emerald), (e) Fair Compare (0-socket -> 0-socket),
    // (f) Flask & Charm active-buff compare!
    // ------------------------------------------------------------------
    // Find shortest passive tree path from Ranger start to an allocated Jewel socket!
    let atlas = handle
        .export_tree_atlas(Duration::from_secs(15))
        .expect("export_tree_atlas must succeed");
    let ranger_start_key = atlas
        .nodes
        .iter()
        .find(|n| n.classes_start.iter().any(|c| c.eq_ignore_ascii_case("Ranger")))
        .map(|n| n.key.clone())
        .expect("Ranger start node must exist in 1_0 atlas");
    let mut adj: std::collections::HashMap<&str, Vec<&str>> = std::collections::HashMap::new();
    for e in &atlas.edges {
        adj.entry(e.a.as_str()).or_default().push(e.b.as_str());
        adj.entry(e.b.as_str()).or_default().push(e.a.as_str());
    }
    let kind_by_key: std::collections::HashMap<&str, &str> = atlas
        .nodes
        .iter()
        .map(|n| (n.key.as_str(), n.kind.as_str()))
        .collect();
    let asc_by_key: std::collections::HashMap<&str, &str> = atlas
        .nodes
        .iter()
        .map(|n| (n.key.as_str(), n.asc.as_str()))
        .collect();
    let mut prev_map: std::collections::HashMap<&str, &str> = std::collections::HashMap::new();
    let mut q = std::collections::VecDeque::new();
    let mut seen = std::collections::HashSet::new();
    seen.insert(ranger_start_key.as_str());
    q.push_back(ranger_start_key.as_str());
    let mut jewel_key: Option<&str> = None;
    while let Some(cur) = q.pop_front() {
        if kind_by_key.get(cur).copied() == Some("jewel")
            && asc_by_key.get(cur).copied().unwrap_or("").is_empty()
        {
            jewel_key = Some(cur);
            break;
        }
        if let Some(nbrs) = adj.get(cur) {
            for &nx in nbrs {
                if !seen.contains(nx)
                    && asc_by_key.get(nx).copied().unwrap_or("").is_empty()
                {
                    seen.insert(nx);
                    prev_map.insert(nx, cur);
                    q.push_back(nx);
                }
            }
        }
    }
    let jk = jewel_key.expect("1_0 passive tree must contain a reachable Jewel socket from Ranger start");
    let mut jewel_path_ids: Vec<u32> = Vec::new();
    let mut trace = jk;
    while trace != ranger_start_key.as_str() {
        if let Ok(nid) = trace.parse::<u32>() {
            jewel_path_ids.push(nid);
        }
        trace = *prev_map.get(trace).expect("BFS parent must exist");
    }
    jewel_path_ids.reverse();
    assert!(!jewel_path_ids.is_empty());

    let base_body_0sock = "Item Class: Body Armours\nRarity: Rare\nFireguard Vest\nLeather Vest\n--------\nItem Level: 60\n--------\n+90 to maximum Life\n+40% to Fire Resistance\n+40% to Cold Resistance\n+40% to Lightning Resistance";
    let mut ranger_gear = BTreeMap::new();
    ranger_gear.insert(
        "Weapon 1".to_string(),
        "Item Class: Bows\nRarity: Rare\nStorm Arc\nDualstring Bow\n--------\nItem Level: 60\n--------\n100% increased Physical Damage\nAdds 15 to 30 Physical Damage".to_string(),
    );
    ranger_gear.insert(
        "Weapon 2".to_string(),
        "Item Class: Quivers\nRarity: Rare\nKeen Quiver\nBroadhead Quiver\n--------\nItem Level: 60\n--------\nAdds 8 to 16 Physical Damage to Attacks\n+45 to Dexterity".to_string(),
    );
    ranger_gear.insert("Body Armour".to_string(), base_body_0sock.to_string());
    ranger_gear.insert(
        "Ring 1".to_string(),
        "Item Class: Rings\nRarity: Rare\nFlame Band\nRuby Ring\n--------\n+25% to Fire Resistance\n--------\nItem Level: 60\n--------\n+15% to Fire Resistance\n+35% to Cold Resistance\n+35% to Lightning Resistance".to_string(),
    );
    let ranger_input = PobCharacterInput {
        class_name: "Ranger".to_string(),
        ascendancy_name: "Deadeye".to_string(),
        level: 60,
        passive_node_ids: jewel_path_ids,
        passive_string_ids: Vec::new(),
        passive_weapon_sets: BTreeMap::new(),
        attribute_overrides: BTreeMap::new(),
        passive_string_attr_overrides: BTreeMap::new(),
        quest_reward_node_ids: Vec::new(),
        variant_overrides: BTreeMap::new(),
        equipped_gear: ranger_gear,
        skills: vec![PobSkillGroupInput {
            label: "Lightning Arrow".to_string(),
            role: "clear".to_string(),
            enabled: true,
            include_in_full_dps: true,
            weapon_set: 0,
            gems: vec![make_gem("Lightning Arrow", 14, 1)],
        }],
        config: PobCombatConfig {
            resistance_penalty: 0,
            auto_resistance_penalty: false,
            ..Default::default()
        },
    };
    let ranger_sheet = handle
        .sync_character(ranger_input, true, Duration::from_secs(15))
        .expect("Ranger Bow+Quiver+Jewel sync must succeed");
    assert_eq!(ranger_sheet.metrics.fire_res, 75, "Ranger must be Fire-Res capped at 75%");
    assert!(
        ranger_sheet.active_slots.iter().any(|s| s.starts_with("Jewel ")),
        "Allocated tree Jewel socket must appear in active_slots: {:?}",
        ranger_sheet.active_slots
    );

    // (b) 1H Wand vs Bow + Quiver -> unequips_offhand == true!
    let cand_wand = "Item Class: Wands\nRarity: Rare\nSpark Twig\nAttuned Wand\n--------\nItem Level: 60\n--------\n40% increased Spell Damage\n+2 to Level of all Lightning Spell Skills";
    let cmp_wand = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: cand_wand.to_string(),
                slot_name: None,
                simulate_fair_sockets: false,
            },
            Duration::from_secs(10),
        )
        .expect("Wand vs Bow+Quiver compare must succeed");
    let best_wand = cmp_wand.best.as_ref().expect("Wand compare must return best");
    assert!(
        best_wand.unequips_offhand,
        "Comparing 1H Wand while wearing Bow + Quiver must set unequips_offhand == true (slot={}, warnings={:?})",
        best_wand.slot_name,
        best_wand.warnings
    );

    // (c1) Level Blocker: Requires Level 95 on Lv 60 char -> verdict == BLOCKED & has_level_blocker == true!
    let cand_lvl95 = "Item Class: Body Armours\nRarity: Rare\nEndgame Shroud\nLeather Vest\n--------\nRequires: Level 95\n--------\nItem Level: 95\n--------\n+200 to maximum Life\n+45% to Fire Resistance\n+45% to Cold Resistance\n+45% to Lightning Resistance";
    let cmp_lvl95 = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: cand_lvl95.to_string(),
                slot_name: Some("Body Armour".to_string()),
                simulate_fair_sockets: false,
            },
            Duration::from_secs(10),
        )
        .expect("Lv 95 item compare must succeed");
    let best_lvl95 = cmp_lvl95.best.as_ref().expect("Lv 95 compare must return best");
    assert_eq!(best_lvl95.verdict, "BLOCKED");
    assert!(best_lvl95.has_level_blocker);

    // (c2) Resist Cap Break: Dropping Fire Res 75% -> 40% sets breaks_resist_cap == true and NOT UPGRADE!
    let cand_drop_fire = "Item Class: Body Armours\nRarity: Rare\nGlass Tunic\nLeather Vest\n--------\nItem Level: 60\n--------\n+180 to maximum Life\n+40% to Cold Resistance\n+40% to Lightning Resistance\n+120 to Evasion Rating";
    let cmp_drop_fire = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: cand_drop_fire.to_string(),
                slot_name: Some("Body Armour".to_string()),
                simulate_fair_sockets: false,
            },
            Duration::from_secs(10),
        )
        .expect("Resist drop compare must succeed");
    let best_drop_fire = cmp_drop_fire.best.as_ref().expect("Resist drop compare must return best");
    assert!(
        best_drop_fire.breaks_resist_cap,
        "Dropping Fire Res from 75% to {}% must set breaks_resist_cap == true (warnings={:?})",
        best_drop_fire.after_metrics.fire_res,
        best_drop_fire.warnings
    );
    assert_ne!(
        best_drop_fire.verdict, "UPGRADE",
        "Breaking Fire Resistance cap must NEVER return UPGRADE (got {}, warnings={:?})",
        best_drop_fire.verdict,
        best_drop_fire.warnings
    );

    // (d) Jewel compare (Emerald) on allocated passive-tree Jewel socket!
    let cand_emerald = "Item Class: Jewels\nRarity: Rare\nViridian Eye\nEmerald\n--------\nItem Level: 60\n--------\n12% increased Bow Damage\n8% increased Attack Speed with Bows";
    let cmp_jewel = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: cand_emerald.to_string(),
                slot_name: None,
                simulate_fair_sockets: false,
            },
            Duration::from_secs(10),
        )
        .expect("Emerald jewel compare must succeed");
    assert!(cmp_jewel.error.is_none(), "Emerald compare error: {:?}", cmp_jewel.error);
    let best_jewel = cmp_jewel.best.as_ref().expect("Emerald jewel compare must return best");
    assert!(
        best_jewel.slot_name.starts_with("Jewel "),
        "Emerald must target an allocated Jewel slot (got {})",
        best_jewel.slot_name
    );

    // (e) Fair Compare (simulate_fair_sockets): 0-socket equipped vs 0-socket identical candidate
    //     must NOT invent a free socket and must NOT promote identical item to UPGRADE!
    let cmp_fair = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: base_body_0sock.to_string(),
                slot_name: Some("Body Armour".to_string()),
                simulate_fair_sockets: true,
            },
            Duration::from_secs(10),
        )
        .expect("Fair socket compare must succeed");
    let best_fair = cmp_fair.best.as_ref().expect("Fair compare must return best");
    assert_ne!(best_fair.verdict, "UPGRADE");
    if let Some(ref fc) = cmp_fair.fair_compare {
        assert_eq!(
            fc.simulated_sockets, 0,
            "0-socket equipped vs 0-socket identical candidate must NOT invent a free socket"
        );
        assert!(fc.added_runes.is_empty());
        assert_ne!(fc.delta.verdict, "UPGRADE");
    }

    // (f) Flask & Charm compare -> is_buff_item == true!
    let cand_charm = "Item Class: Charms\nRarity: Magic\nStaunching Thawing Charm\n--------\nLasts 3.00 Seconds\nConsumes 40 of 40 Charges on use\nCurrently has 40 Charges\n--------\nRequirements:\nLevel: 12\n--------\nItem Level: 40\n--------\nUsed when you become Frozen (implicit)\n--------\n20% increased Duration";
    let cmp_charm = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: cand_charm.to_string(),
                slot_name: None,
                simulate_fair_sockets: false,
            },
            Duration::from_secs(10),
        )
        .expect("Charm compare must succeed");
    let best_charm = cmp_charm.best.as_ref().expect("Charm compare must return best");
    assert!(best_charm.is_buff_item, "Charm compare must set is_buff_item == true");

    let cand_flask = "Item Class: Life Flasks\nRarity: Magic\nBubbling Colossal Life Flask\n--------\nRecovers 450 Life over 4 Seconds\nConsumes 10 of 75 Charges on use\nCurrently has 75 Charges\n--------\nRequirements:\nLevel: 30\n--------\nItem Level: 45\n--------\n25% increased Amount Recovered";
    let cmp_flask = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: cand_flask.to_string(),
                slot_name: None,
                simulate_fair_sockets: false,
            },
            Duration::from_secs(10),
        )
        .expect("Life Flask compare must succeed");
    let best_flask = cmp_flask.best.as_ref().expect("Life Flask compare must return best");
    assert!(best_flask.is_buff_item, "Life Flask compare must set is_buff_item == true");

    // (g) list_gems metadata: Lineage, reservationMultiplier, flat Spirit support, and manaMultiplier-only support!
    let catalog = handle
        .list_gems(Duration::from_secs(10))
        .expect("list_gems must succeed");
    assert!(catalog.ok && catalog.total > 100);
    let find_gem = |nm: &str| {
        catalog
            .gems
            .iter()
            .find(|g| g.name == nm)
            .unwrap_or_else(|| panic!("Expected gem '{nm}' in PoB2 1.0 gem catalog"))
    };
    let dialla = find_gem("Dialla's Desire");
    assert!(dialla.is_lineage, "Dialla's Desire must have is_lineage == true");
    assert!(
        (dialla.reservation_mult - 0.9).abs() < 0.01,
        "Dialla's Desire reservation_mult expected ~0.9, got {}",
        dialla.reservation_mult
    );
    let hulking = find_gem("Hulking Minions");
    assert!(
        (hulking.reservation_mult - 1.3).abs() < 0.01,
        "Hulking Minions reservation_mult expected ~1.3, got {}",
        hulking.reservation_mult
    );
    let clarity = find_gem("Clarity I");
    assert_eq!(
        clarity.support_spirit_flat, 10,
        "Clarity I support_spirit_flat expected 10, got {}",
        clarity.support_spirit_flat
    );
    let charge_prof = find_gem("Charge Profusion II");
    assert!(
        (charge_prof.reservation_mult - 1.0).abs() < 0.01,
        "Charge Profusion II (manaMultiplier only) must have reservation_mult == 1.0, got {}",
        charge_prof.reservation_mult
    );
    let durability = find_gem("Durability I");
    assert!(
        (durability.reservation_mult - 1.1).abs() < 0.01,
        "Durability I reservation_mult expected ~1.1, got {}",
        durability.reservation_mult
    );
    let find_weakness = find_gem("Find Weakness");
    assert!(
        (find_weakness.reservation_mult - 1.2).abs() < 0.01,
        "Find Weakness reservation_mult expected ~1.2, got {}",
        find_weakness.reservation_mult
    );

    handle.shutdown();
}

#[test]
fn v730_import_fidelity_and_full_target_extraction() {
    let handle = PoBEngineHandle::spawn(None);
    let st = handle
        .wait_until_ready(Duration::from_secs(30))
        .expect("PoB2 worker must boot");
    assert!(st.ready);

    // (a) Realistic Lv 65 Witch (Infernalist) XML with Spectre count=7, skillMinion, skillMinionSkill=2,
    //     Raging Spirits count=12, and <Config> scalar inputs + customMods.
    const VAAL_GUARD_ID: &str = "Metadata/Monsters/VaalMonsters/Living/VaalGuardMortarLiving";
    let witch_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2>
  <Build level="65" targetVersion="0_1" className="Witch" ascendClassName="Infernalist" mainSocketGroup="1"/>
  <Tree activeSpec="1">
    <Spec title="Infernalist Spectres" treeVersion="1_0" classId="1" ascendClassId="1" classInternalId="1" ascendancyInternalId="Witch1" secondaryAscendClassId="0" nodes="4739,18845,44871"/>
  </Tree>
  <Skills activeSkillSet="1">
    <SkillSet id="1" title="Endgame">
      <Skill enabled="true" label="Vaal Guards" includeInFullDPS="true" set1="true" set2="true">
        <Gem gemId="Metadata/Items/Gems/SkillGemSummonSpectre" skillId="SummonSpectrePlayer" variantId="SummonSpectre" nameSpec="Spectre: Vaal Guard" level="16" quality="20" enabled="true" count="7" skillMinion="{VAAL_GUARD_ID}" skillMinionSkill="2"/>
      </Skill>
      <Skill enabled="true" label="SRS" includeInFullDPS="false" set1="true" set2="true">
        <Gem gemId="Metadata/Items/Gems/SkillGemRagingSpirits" skillId="RagingSpiritsPlayer" variantId="RagingSpirits" nameSpec="Raging Spirits" level="16" quality="0" enabled="true" count="12"/>
      </Skill>
    </SkillSet>
  </Skills>
  <Items activeItemSet="1">
    <Item id="1">
Rarity: RARE
Ash Rod
Rattling Sceptre
Item Level: 65
Implicits: 0
40% increased Spirit
+2 to Level of all Minion Skills
    </Item>
    <ItemSet id="1" title="Default">
      <Slot name="Weapon 1" itemId="1"/>
    </ItemSet>
  </Items>
  <Config activeConfigSet="1">
    <ConfigSet id="1" title="Default">
      <Input name="conditionEnemyShocked" boolean="true"/>
      <Input name="usePowerCharges" boolean="true"/>
      <Input name="conditionEnemyIgnited" boolean="true"/>
      <Input name="customMods" string="10% increased Attack and Cast Speed"/>
    </ConfigSet>
  </Config>
</PathOfBuilding2>"#
    );

    // (b) Import build and verify full gem / Spectre / Config / customMods fidelity
    let imp = handle
        .import_build(
            PobImportRequest {
                code_or_xml: witch_xml,
                name: Some("v730 Spectre Import".to_string()),
            },
            Duration::from_secs(20),
        )
        .expect("import_build must succeed");
    assert!(imp.error.is_none(), "import_build error: {:?}", imp.error);

    let spectre_gem = imp
        .skills
        .iter()
        .flat_map(|sg| sg.gems.iter())
        .find(|g| g.name.contains("Vaal Guard"))
        .expect("Spectre: Vaal Guard gem must be present after import_build");
    assert_eq!(spectre_gem.count, 7, "Spectre count must be preserved as 7");
    assert_eq!(
        spectre_gem.skill_minion.as_deref(),
        Some(VAAL_GUARD_ID),
        "skillMinion metadata path must be preserved verbatim"
    );
    assert_eq!(
        spectre_gem.skill_minion_skill,
        Some(2),
        "skillMinionSkill must be preserved as 2"
    );

    let srs_gem = imp
        .skills
        .iter()
        .flat_map(|sg| sg.gems.iter())
        .find(|g| g.name == "Raging Spirits")
        .expect("Raging Spirits gem must be present");
    assert_eq!(srs_gem.count, 12, "Raging Spirits count must be preserved as 12");

    let imp_custom_mods = imp
        .custom_mods
        .as_deref()
        .expect("custom_mods must be extracted from imported <Config>");
    assert!(
        imp_custom_mods.contains("10% increased Attack and Cast Speed"),
        "custom_mods must contain imported custom mod line, got: {imp_custom_mods}"
    );
    assert_eq!(
        imp.imported_config_inputs
            .get("conditionEnemyShocked")
            .and_then(|v| v.as_bool()),
        Some(true),
        "imported_config_inputs must preserve conditionEnemyShocked=true"
    );
    assert_eq!(
        imp.imported_config_inputs
            .get("usePowerCharges")
            .and_then(|v| v.as_bool()),
        Some(true),
        "imported_config_inputs must preserve usePowerCharges=true"
    );
    assert_eq!(
        imp.imported_config_inputs
            .get("conditionEnemyIgnited")
            .and_then(|v| v.as_bool()),
        Some(true),
        "imported_config_inputs must preserve non-overlapping conditionEnemyIgnited=true"
    );

    // (c) Feed imported skills + custom_mods + imported_config_inputs back through sync_character (live re-sync!)
    let skill_inputs: Vec<PobSkillGroupInput> = imp
        .skills
        .iter()
        .map(|sg| PobSkillGroupInput {
            label: sg.label.clone(),
            role: if sg.is_main {
                "clear".to_string()
            } else {
                String::new()
            },
            enabled: sg.enabled,
            include_in_full_dps: sg.include_in_full_dps,
            weapon_set: sg.weapon_set,
            gems: sg
                .gems
                .iter()
                .map(|g| PobGemInput {
                    name: g.name.clone(),
                    game_id: None,
                    level: g.level,
                    quality: g.quality,
                    enabled: g.enabled,
                    count: g.count,
                    skill_minion: g.skill_minion.clone(),
                    skill_minion_skill: g.skill_minion_skill,
                })
                .collect(),
        })
        .collect();

    let custom_mod_lines: Vec<String> = imp_custom_mods
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect();

    let sync_input = PobCharacterInput {
        class_name: "Witch".to_string(),
        ascendancy_name: "Infernalist".to_string(),
        level: 65,
        passive_node_ids: imp.passive_node_ids.clone(),
        passive_string_ids: Vec::new(),
        passive_weapon_sets: imp.passive_weapon_sets.clone(),
        attribute_overrides: imp.attribute_overrides.clone(),
        passive_string_attr_overrides: BTreeMap::new(),
        quest_reward_node_ids: imp.quest_reward_node_ids.clone(),
        variant_overrides: imp
            .variant_overrides
            .iter()
            .map(|(k, &v)| (k.clone(), v as u32))
            .collect(),
        equipped_gear: imp.equipped_gear_raw.clone(),
        skills: skill_inputs,
        config: PobCombatConfig {
            enemy_shocked: true,
            use_power_charges: true,
            custom_mods: custom_mod_lines,
            imported_config_inputs: imp.imported_config_inputs.clone(),
            ..Default::default()
        },
    };

    let synced_1 = handle
        .sync_character(sync_input.clone(), true, Duration::from_secs(20))
        .expect("first live sync_character after import must succeed");
    let synced_spectre = synced_1
        .skills
        .iter()
        .flat_map(|sg| sg.gems.iter())
        .find(|g| g.name.contains("Vaal Guard"))
        .expect("Spectre: Vaal Guard must survive sync_character");
    assert_eq!(synced_spectre.count, 7, "Spectre count must stay 7 after sync_character");
    assert_eq!(
        synced_spectre.skill_minion.as_deref(),
        Some(VAAL_GUARD_ID),
        "Spectre skillMinion must stay intact after sync_character"
    );
    assert_eq!(
        synced_spectre.skill_minion_skill,
        Some(2),
        "Spectre skillMinionSkill must stay 2 after sync_character"
    );
    assert!(
        synced_1.metrics.full_dps > 0.0 || synced_1.metrics.combined_dps > 0.0,
        "Spectre DPS must remain > 0 after live re-sync (b.spectreList repopulated): full_dps={}, combined_dps={}, total_dps={}",
        synced_1.metrics.full_dps,
        synced_1.metrics.combined_dps,
        synced_1.metrics.total_dps
    );

    // Second sync_character MUST NOT duplicate custom_mods!
    let synced_2 = handle
        .sync_character(sync_input, true, Duration::from_secs(20))
        .expect("second live sync_character must succeed");
    let custom_matches = synced_2
        .config
        .custom_mods
        .iter()
        .filter(|m| m.eq_ignore_ascii_case("10% increased Attack and Cast Speed"))
        .count();
    assert_eq!(
        custom_matches, 1,
        "custom_mods must NOT duplicate across repeated sync_character calls: {:?}",
        synced_2.config.custom_mods
    );

    // (d) Read-only inspect_pob_tree on multi-stage XML (2 Specs, 2 SkillSets, 2 ItemSets, Anoint, Runes, Jewel, Notes)
    let multi_stage_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2>
  <Build level="90" targetVersion="0_1" className="Mercenary" ascendClassName="Gemling Legionnaire" mainSocketGroup="1"/>
  <Tree activeSpec="2">
    <Spec title="Act 1-3 Leveling" treeVersion="1_0" classId="1" ascendClassId="1" classInternalId="1" ascendancyInternalId="Witch1" secondaryAscendClassId="0" nodes="4739,18845"/>
    <Spec title="Endgame Tree" treeVersion="1_0" classId="1" ascendClassId="1" classInternalId="1" ascendancyInternalId="Witch1" secondaryAscendClassId="0" nodes="4739,18845,44871,344">
      <Sockets>
        <Socket nodeId="344" itemId="3"/>
      </Sockets>
    </Spec>
  </Tree>
  <Skills activeSkillSet="2">
    <SkillSet id="1" title="Leveling Skills">
      <Skill enabled="true" label="Early Clear" set1="true" set2="true">
        <Gem nameSpec="Spark" level="8" quality="0" enabled="true" count="1"/>
      </Skill>
    </SkillSet>
    <SkillSet id="2" title="Endgame Skills">
      <Skill enabled="true" label="Main Boss" includeInFullDPS="true" set1="true" set2="true">
        <Gem nameSpec="Rapid Shot" level="20" quality="20" enabled="true" count="1"/>
      </Skill>
    </SkillSet>
  </Skills>
  <Items activeItemSet="2">
    <Item id="1">
Rarity: UNIQUE
Astramentis
Stellar Amulet
Item Level: 84
Implicits: 2
{enchant}Allocates Overzealous
+7 to all Attributes
+95 to all Attributes
    </Item>
    <Item id="2">
Rarity: RARE
Storm Sovereign
Bombard Crossbow
Item Level: 82
Quality: 20
Sockets: S S
Rune: Greater Iron Rune
Rune: Greater Iron Rune
Implicits: 2
{rune}25% increased Physical Damage
{rune}25% increased Physical Damage
155% increased Physical Damage
    </Item>
    <Item id="3">
Rarity: RARE
Commanding Prism
Sapphire
Item Level: 82
Implicits: 0
Minions deal 15% increased Damage
+12% to Fire Resistance
    </Item>
    <ItemSet id="1" title="Campaign">
      <Slot name="Weapon 1" itemId="2"/>
    </ItemSet>
    <ItemSet id="2" title="Endgame">
      <Slot name="Amulet" itemId="1"/>
      <Slot name="Weapon 1" itemId="2"/>
      <Slot name="Jewel 344" itemId="3"/>
    </ItemSet>
  </Items>
  <Notes>^xFFAA00Line 1
https://omen-poe2.github.io/omen/</Notes>
</PathOfBuilding2>"#;

    let insp = handle
        .inspect_pob_tree(
            PobImportRequest {
                code_or_xml: multi_stage_xml.to_string(),
                name: None,
            },
            Duration::from_secs(15),
        )
        .expect("read-only inspect_pob_tree must succeed");
    assert!(insp.ok, "inspect_pob_tree error: {:?}", insp.error);
    assert_eq!(insp.specs.len(), 2, "Expected 2 tree specs");
    assert_eq!(insp.skill_sets.len(), 2, "Expected 2 skillSets");
    assert_eq!(insp.item_sets.len(), 2, "Expected 2 itemSets");
    assert_eq!(
        insp.target_anoint.as_deref(),
        Some("Overzealous"),
        "Amulet anoint must be extracted as Overzealous"
    );
    assert!(!insp.target_items.is_empty(), "target_items must be populated");
    assert!(
        insp.target_items
            .iter()
            .all(|it| !it.slot_name.starts_with("Jewel ")),
        "target_items must NOT contain passive-tree 'Jewel <id>' entries: {:?}",
        insp.target_items
    );
    assert!(
        !insp.target_jewels.is_empty(),
        "target_jewels must contain socketed tree jewel"
    );
    assert!(
        insp.notes.contains("Line 1")
            && insp.notes.contains("https://omen-poe2.github.io/omen/")
            && !insp.notes.contains("^xFFAA00"),
        "notes must strip PoB color codes while preserving text & URL: {:?}",
        insp.notes
    );

    // Live build must NOT have been mutated by read-only inspect_pob_tree!
    let live_after = handle
        .get_character_sheet(Duration::from_secs(10))
        .expect("get_character_sheet after inspect must succeed");
    assert_eq!(live_after.level, 65, "Read-only inspect must NOT mutate live level");
    assert_eq!(live_after.class_name, "Witch", "Read-only inspect must NOT mutate live class");
    assert_eq!(
        live_after.ascendancy_name, "Infernalist",
        "Read-only inspect must NOT mutate live ascendancy"
    );

    handle.shutdown();
}

#[test]
fn campaign_spirit_dedup_exact_100_and_gem_metadata_exposed() {
    let handle = PoBEngineHandle::spawn(None);
    let st = handle
        .wait_until_ready(Duration::from_secs(30))
        .expect("PoB2 worker must boot");
    assert!(st.ready);

    // 1. PoB2 XML carrying BOTH native PoE 2 1.0 campaign skull questRewardNodes (46213, 14354, 55625 = 100 Sp)
    //    AND a legacy Omen <CustomModifierBlock> repeating "+30 to Spirit" + "+10% to Cold Resistance"
    //    plus a real custom mod "Enemies are Intimidated".
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2>
  <Build level="69" targetVersion="0_1" className="Mercenary" ascendClassName="Gemling Legionnaire" mainSocketGroup="1"/>
  <Tree activeSpec="1">
    <Spec title="Cnvert Lv69" treeVersion="1_0" classId="3" ascendClassId="3" classInternalId="3" ascendancyInternalId="Mercenary3" secondaryAscendClassId="0" nodes="46213,14354,55625,34570,17386,49123,49308"/>
  </Tree>
  <Skills activeSkillSet="1">
    <SkillSet id="1" title="Default">
      <Skill enabled="true" includeInFullDPS="true" set1="true" set2="true">
        <Gem nameSpec="Rapid Shot" level="16" quality="0" enabled="true" count="1"/>
        <Gem nameSpec="Rapid Attacks II" level="1" quality="0" enabled="true" count="1"/>
        <Gem nameSpec="Elemental Armament II" level="1" quality="0" enabled="true" count="1"/>
      </Skill>
      <Skill enabled="true" set1="true" set2="true">
        <Gem nameSpec="Herald of Thunder" skillId="HeraldOfThunderPlayer" gemId="Metadata/Items/Gems/SkillGemHeraldOfThunder" level="16" quality="0" enabled="true" enableGlobal1="true" enableGlobal2="true" count="1"/>
        <Gem nameSpec="Clarity II" skillId="SupportClarityPlayerTwo" gemId="Metadata/Items/Gems/SkillGemClaritySupportTwo" level="1" quality="0" enabled="true" enableGlobal1="true" enableGlobal2="true" count="1"/>
        <Gem nameSpec="Cannibalism I" skillId="SupportCannibalismPlayer" gemId="Metadata/Items/Gems/SkillGemCannibalismSupport" level="1" quality="0" enabled="true" enableGlobal1="true" enableGlobal2="true" count="1"/>
      </Skill>
      <Skill enabled="true" set1="true" set2="true">
        <Gem nameSpec="Wind Dancer" skillId="WindDancerPlayer" gemId="Metadata/Items/Gems/SkillGemWindDancer" level="16" quality="0" enabled="true" enableGlobal1="true" enableGlobal2="true" count="1"/>
      </Skill>
    </SkillSet>
  </Skills>
  <Items activeItemSet="1">
    <Item id="1">Rarity: RARE
Test Repeater
Alloy Crossbow
Item Level: 69
Sockets: S
--------
Physical Damage: 50-100
</Item>
    <ItemSet id="1" useSecondWeaponSet="false">
      <Slot name="Weapon 1" itemId="1"/>
    </ItemSet>
  </Items>
  <Config activeConfigSet="1">
    <ConfigSet id="1" title="Default">
      <CustomModifierBlock enabled="true" title="Omen Quests &amp; Custom">+10% to Cold Resistance
+20 to maximum Life
+30 to Spirit
+10% to Lightning Resistance
+10% to Fire Resistance
Enemies are Intimidated</CustomModifierBlock>
    </ConfigSet>
  </Config>
</PathOfBuilding2>"#;

    let imp = handle
        .import_build(
            PobImportRequest {
                code_or_xml: xml.to_string(),
                name: Some("Cnvert Spirit Dedup".to_string()),
            },
            Duration::from_secs(20),
        )
        .expect("import_build must succeed");
    assert!(imp.error.is_none(), "import_build error: {:?}", imp.error);

    let imp_sheet = imp.sheet.as_ref().expect("import must return sheet");
    assert_eq!(
        imp_sheet.metrics.spirit, 100,
        "3 campaign skulls + overlapping legacy customMods MUST evaluate to exact 100 Spirit (NOT 130!)"
    );
    assert_eq!(
        imp_sheet.metrics.spirit_unreserved, 5,
        "Herald(30) + Clarity II(20) + Cannibalism I(15) + Wind Dancer(30) = 95/100 -> 5 unreserved"
    );
    assert_eq!(
        imp.custom_mods.as_deref(),
        Some("Enemies are Intimidated"),
        "import_pob_xml must strip covered quest customMods while keeping genuine custom mods"
    );

    // 2. Verify live_sync -> sync_character path on identical Cnvert Lv69 state (with stale pobImport.customMods!)
    let mut live = crate::state::LiveState::default();
    live.character.class = "Gemling Legionnaire".into();
    live.character.level = 69;
    live.checked_bonuses = vec!["a1_freythorn".into()];
    live.pob_import = Some(serde_json::json!({
        "className": "Mercenary",
        "ascendClassName": "Gemling Legionnaire",
        "level": 69,
        "nodes": [],
        "questRewardNodes": [46213, 14354, 55625, 34570, 17386, 49123, 49308],
        "customMods": "+10% to Cold Resistance\n+20 to maximum Life\n+30 to Spirit\n+10% to Lightning Resistance\n+10% to Fire Resistance",
        "skills": [
            {
                "index": 1, "label": "", "enabled": true, "isMain": true, "weaponSet": 0,
                "gems": [
                    { "name": "Rapid Shot", "level": 16, "quality": 0, "enabled": true },
                    { "name": "Rapid Attacks II", "level": 1, "quality": 0, "enabled": true },
                    { "name": "Elemental Armament II", "level": 1, "quality": 0, "enabled": true }
                ]
            },
            {
                "index": 2, "label": "", "enabled": true, "isMain": false, "weaponSet": 0,
                "gems": [
                    { "name": "Herald of Thunder", "level": 16, "quality": 0, "enabled": true },
                    { "name": "Clarity II", "level": 1, "quality": 0, "enabled": true }
                ]
            },
            {
                "index": 3, "label": "", "enabled": true, "isMain": false, "weaponSet": 0,
                "gems": [{ "name": "Wind Dancer", "level": 16, "quality": 0, "enabled": true }]
            },
            {
                "index": 4, "label": "", "enabled": true, "isMain": false, "weaponSet": 0,
                "gems": [{ "name": "Combat Frenzy", "level": 16, "quality": 0, "enabled": true }]
            }
        ]
    }));
    let inp = crate::pob_engine::build_character_input_from_live(&live, None, None);
    let sheet = handle
        .sync_character(inp, true, Duration::from_secs(20))
        .expect("sync_character must succeed");
    assert_eq!(sheet.metrics.spirit, 100, "Live Lv 69 Gemling with 0 gear Spirit MUST report 100 Spirit");
    // Verify gem color / is_support / spirit_cost metadata exposed cleanly on sheet.skills!
    let flat_gems: Vec<&PobImportedGem> = sheet.skills.iter().flat_map(|g| g.gems.iter()).collect();
    let rapid_atk = flat_gems.iter().find(|g| g.name == "Rapid Attacks II").expect("Rapid Attacks II");
    assert_eq!(rapid_atk.color.as_deref(), Some("G"));
    assert!(rapid_atk.is_support);
    assert_eq!(rapid_atk.spirit_cost, 0);
    let ele_arm = flat_gems.iter().find(|g| g.name == "Elemental Armament II").expect("Elemental Armament II");
    assert_eq!(ele_arm.color.as_deref(), Some("R"));
    assert!(ele_arm.is_support);
    let clarity2 = flat_gems.iter().find(|g| g.name == "Clarity II").expect("Clarity II");
    assert_eq!(clarity2.color.as_deref(), Some("B"));
    assert!(clarity2.is_support);
    assert_eq!(clarity2.spirit_cost, 20);
    let hot = flat_gems.iter().find(|g| g.name == "Herald of Thunder").expect("Herald of Thunder");
    assert!(!hot.is_support);
    assert_eq!(hot.spirit_cost, 30);

    handle.shutdown();
}

#[test]
fn v820_dps_checker_swap_fair_runes_and_boss_autodetect() {
    let handle = PoBEngineHandle::spawn(None);
    let st = handle
        .wait_until_ready(Duration::from_secs(30))
        .expect("PoB2 worker must boot");
    assert!(st.ready);

    let equipped_xbow = r#"Rarity: RARE
Soul Core
Cumbrous Crossbow
Crafted: true
Item Level: 71
Quality: 20
Sockets: S S
Rune: Greater Storm Rune
Rune: Greater Storm Rune
LevelReq: 54
Implicits: 3
{enchant}{rune}Adds 2 to 60 Lightning Damage
{enchant}{rune}Bonded: 60% increased Magnitude of Shock you inflict
+1 to Ballista Totem Limit
Adds 53 to 98 Fire Damage
Adds 4 to 109 Lightning Damage
99% increased Elemental Damage with Attacks
14% increased Attack Speed
25% reduced Attribute Requirements
Grants 5 Life per Enemy Hit"#;

    let agony_core = r#"Item Class: Crossbows
Rarity: Rare
Agony Core
Esoteric Crossbow
--------
Physical Damage: 79-236 (augmented)
Fire Damage: 41-70 (fire)
Critical Hit Chance: 6.35% (augmented)
Attacks per Second: 1.45
Reload Time: 0.95
--------
Requires: Level 61, 55 (augmented) Str, 55 (augmented) Dex
--------
Item Level: 71
--------
{ Implicit Modifier }
16(15-20)% chance to double Projectiles of Merging Skills
--------
{ Prefix Modifier "Mercenary's" (Tier: 5) — Damage, Physical, Attack }
43(35-44)% increased Physical Damage
+88(73-97) to Accuracy Rating
{ Prefix Modifier "Scorching" (Tier: 5) — Damage, Elemental, Fire, Attack }
Adds 41(36-49) to 70(54-74) Fire Damage
{ Prefix Modifier "Bloodthirsty" (Tier: 4) — Damage, Physical, Attack }
128(110-134)% increased Physical Damage
{ Suffix Modifier "of the Sharpshooter" (Tier: 3) }
+3 to Level of all Projectile Skills
{ Suffix Modifier "of Disaster" (Tier: 4) — Attack, Critical }
27(27-36)% increased Critical Hit Chance"#;

    let mut gear = BTreeMap::new();
    gear.insert("Weapon 1".to_string(), equipped_xbow.to_string());

    let mk_gem = |name: &str, level: u32| PobGemInput {
        name: name.to_string(),
        game_id: None,
        level,
        quality: 0,
        enabled: true,
        count: 1,
        skill_minion: None,
        skill_minion_skill: None,
    };
    let input = PobCharacterInput {
        class_name: "Mercenary".to_string(),
        ascendancy_name: "Gemling Legionnaire".to_string(),
        level: 69,
        equipped_gear: gear,
        skills: vec![
            PobSkillGroupInput {
                label: "Galvanic Rounds".to_string(),
                role: "buff".to_string(),
                enabled: true,
                include_in_full_dps: false,
                weapon_set: 0,
                gems: vec![mk_gem("Galvanic Rounds", 14), mk_gem("Innervate", 1), mk_gem("Fork", 1)],
            },
            PobSkillGroupInput {
                label: "Shockburst Shards".to_string(),
                role: "buff".to_string(),
                enabled: true,
                include_in_full_dps: false,
                weapon_set: 0,
                gems: vec![
                    mk_gem("Shockburst Shards", 13),
                    mk_gem("Close Combat II", 1),
                    mk_gem("Elemental Confluence", 1),
                    mk_gem("Double Barrel III", 1),
                ],
            },
            PobSkillGroupInput {
                label: "Rapid Shot".to_string(),
                role: "clear".to_string(),
                enabled: true,
                include_in_full_dps: false,
                weapon_set: 0,
                gems: vec![
                    mk_gem("Rapid Shot", 14),
                    mk_gem("Rapid Attacks II", 1),
                    mk_gem("Efficiency II", 1),
                    mk_gem("Fresh Clip", 1),
                ],
            },
        ],
        config: PobCombatConfig {
            custom_mods: vec![
                "+80 to Strength".to_string(),
                "+110 to Dexterity".to_string(),
                "+50 to Intelligence".to_string(),
            ],
            ..PobCombatConfig::default()
        },
        ..Default::default()
    };

    let sheet = handle
        .sync_character(input, true, Duration::from_secs(20))
        .expect("sync_character must succeed");

    // 1. Boss skill auto-detected cleanly even when role was "buff"!
    assert_eq!(sheet.clear_skill_name, "Rapid Shot");
    assert_eq!(
        sheet.boss_skill_name.as_deref(),
        Some("Shockburst Shards"),
        "Shockburst Shards must auto-detect as boss skill over Galvanic Rounds (Fork)"
    );
    assert!(
        sheet.boss_dps.unwrap_or(0.0) > 100.0,
        "Auto-detected Shockburst Shards boss DPS must be > 0, got {:?}",
        sheet.boss_dps
    );

    // 2. Equipped Weapon 1 slot summary exposes real PoB2 weaponDps & attackRate!
    let w1 = sheet.equipped_slots.get("Weapon 1").expect("Weapon 1 slot");
    assert!(
        w1.weapon_dps.unwrap_or(0.0) > 250.0,
        "Weapon 1 summary must expose real PoB2 weaponDps, got {:?}",
        w1.weapon_dps
    );
    assert!(w1.attack_rate.unwrap_or(0.0) > 1.2);

    // 3. Self-comparing equipped Weapon 1: ONLY Weapon 1 (no phantom Weapon 1 Swap!) & NO bogus pinnacle-rune Fair Upgrade!
    let self_cmp = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: equipped_xbow.to_string(),
                slot_name: None,
                simulate_fair_sockets: true,
            },
            Duration::from_secs(15),
        )
        .expect("self compare");
    assert_eq!(self_cmp.best_slot.as_deref(), Some("Weapon 1"));
    assert!(
        !self_cmp.all_slots.iter().any(|s| s.slot_name == "Weapon 1 Swap"),
        "Single-weapon build must NEVER probe phantom mirrored Weapon 1 Swap slot! slots={:?}",
        self_cmp.all_slots.iter().map(|s| &s.slot_name).collect::<Vec<_>>()
    );
    if let Some(sfc) = self_cmp.fair_compare.as_ref() {
        assert_ne!(
            sfc.delta.verdict, "UPGRADE",
            "Self-comparing equipped Greater Storm Rune weapon must NOT emit bogus UPGRADE! got {:?}",
            (&sfc.added_runes, &sfc.delta.verdict, sfc.delta.clear_dps_pct)
        );
        for rn in &sfc.added_runes {
            assert!(
                !rn.contains("Thane") && !rn.contains("Saqawal") && !rn.contains("Farrul") && !rn.contains("Perfect ") && !rn.contains("Soul Core"),
                "Self-compare must NEVER invent pinnacle/Perfect/Soul Core runes! got {:?}",
                sfc.added_runes
            );
        }
    }

    // 4. Comparing Agony Core: evaluates Weapon 1 ONLY, populates real bossDpsPct, and Fair Compare uses standard <=Lv30 runes (NEVER Thane Myrk's / Saqawal's)!
    let agony_cmp = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: agony_core.to_string(),
                slot_name: None,
                simulate_fair_sockets: true,
            },
            Duration::from_secs(15),
        )
        .expect("agony core compare");
    assert_eq!(agony_cmp.best_slot.as_deref(), Some("Weapon 1"));
    assert!(
        !agony_cmp.all_slots.iter().any(|s| s.slot_name == "Weapon 1 Swap"),
        "Agony Core must NOT probe phantom Weapon 1 Swap slot"
    );
    let best = agony_cmp.best.as_ref().expect("best eval");
    assert!(
        best.boss_dps_pct.is_some(),
        "Agony Core compare must include Shockburst Shards bossDpsPct!"
    );
    let fc = agony_cmp.fair_compare.as_ref().expect("Agony Core 0S/0Q should get Fair Compare");
    for rn in &fc.added_runes {
        assert!(
            !rn.contains("Thane") && !rn.contains("Saqawal") && !rn.contains("Farrul") && !rn.contains("Perfect ") && !rn.contains("Soul Core"),
            "Fair Compare must NOT invent pinnacle/Perfect/Soul Core runes when equipped weapon uses Greater Storm Runes! got {:?}",
            fc.added_runes
        );
    }
    println!(
        "v8.2.0 DPS Checker Verified: Clear={} Boss={:?} ({:.1} DPS) | Agony Core Raw={:+.1}% Clear / {:+.1}% Boss | Fair({:?})={:+.1}% Clear / {:+.1}% Boss ({})",
        sheet.clear_skill_name,
        sheet.boss_skill_name,
        sheet.boss_dps.unwrap_or(0.0),
        best.clear_dps_pct,
        best.boss_dps_pct.unwrap_or(0.0),
        fc.added_runes,
        fc.delta.clear_dps_pct,
        fc.delta.boss_dps_pct.unwrap_or(0.0),
        fc.delta.verdict,
    );

    // 5. Pass-2 edge-case guards:
    //    (a) 0%Q candidate with already-optimal Lv30 runes must add +20%Q ONLY (no bogus Re-socket!)
    let zero_q_optimal_runes = equipped_xbow
        .replace("Quality: 20", "Quality: 0")
        .replace("Greater Storm Rune", "Greater Rune of Alacrity")
        .replace("{enchant}{rune}Adds 2 to 60 Lightning Damage", "{enchant}{rune}16% increased Attack Speed")
        .replace("{enchant}{rune}Bonded: 60% increased Magnitude of Shock you inflict", "");
    let zero_q_cmp = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: zero_q_optimal_runes,
                slot_name: Some("Weapon 1".to_string()),
                simulate_fair_sockets: true,
            },
            Duration::from_secs(15),
        )
        .expect("zero_q_optimal_runes compare");
    let zfc = zero_q_cmp.fair_compare.as_ref().expect("0%Q candidate must get +20%Q fairCompare");
    assert_eq!(zfc.added_quality, 20);
    assert!(
        zfc.added_runes.is_empty() && !zfc.replaced_pre_socketed,
        "Unchanged optimal runes with +20%Q must NOT emit bogus Re-socket! got added_runes={:?}, replaced={}",
        zfc.added_runes,
        zfc.replaced_pre_socketed
    );

    //    (b) 0%Q candidate with superior 2x Perfect Storm Rune must NEVER be destructively downgraded to Greater!
    let superior_cand = equipped_xbow
        .replace("Quality: 20", "Quality: 0")
        .replace("Greater Storm Rune", "Perfect Storm Rune")
        .replace("Adds 2 to 60 Lightning Damage", "Adds 2 to 72 Lightning Damage");
    let sup_cmp = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: superior_cand,
                slot_name: Some("Weapon 1".to_string()),
                simulate_fair_sockets: true,
            },
            Duration::from_secs(15),
        )
        .expect("superior candidate compare");
    let sup_raw = sup_cmp.best.as_ref().expect("superior raw delta");
    let sup_fc = sup_cmp.fair_compare.as_ref().expect("superior 0%Q candidate gets +20%Q fairCompare");
    assert!(
        sup_fc.added_runes.is_empty() && !sup_fc.replaced_pre_socketed,
        "Candidate's own Perfect Storm Runes must be locked & NEVER downgraded! got added_runes={:?}",
        sup_fc.added_runes
    );
    assert!(
        sup_fc.delta.clear_dps_pct >= sup_raw.clear_dps_pct,
        "Adding +20%Q while keeping Perfect Storm Runes must improve DPS ({} vs raw {})",
        sup_fc.delta.clear_dps_pct,
        sup_raw.clear_dps_pct
    );

    handle.shutdown();
}

#[test]
fn v830_compare_forensic_regression_guards() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("pob2-runtime")
        .join("bundle");
    let handle = PoBEngineHandle::spawn(Some(dir));
    let _ = handle.wait_until_ready(Duration::from_secs(30)).expect("worker ready");

    // Sync Cnvert Lv 65 with a strong 50%-catalyzed Breach Ring in Ring 1 and weak Ring 2 so we test multi-slot pinning & Breach 50% vs Normal 20% Catalyst parity
    let mut input = sample_cnvert_input();
    input.level = 65;
    let strong_ring1 = r#"Item Class: Rings
Rarity: Rare
Storm Coil
Breach Ring
--------
Quality (Attack Modifiers): +50% (augmented)
--------
Item Level: 75
--------
+80 to maximum Life
Adds 14 to 28 Lightning Damage to Attacks
+35% to Cold Resistance
+32% to Lightning Resistance"#;
    let weak_ring2 = r#"Item Class: Rings
Rarity: Magic
Iron Ring of the Worthy
Iron Ring
--------
Item Level: 20
--------
+10 to maximum Life"#;
    input.equipped_gear.insert("Ring 1".to_string(), strong_ring1.to_string());
    input.equipped_gear.insert("Ring 2".to_string(), weak_ring2.to_string());
    let _sheet = handle
        .sync_character(input, false, Duration::from_secs(15))
        .expect("sync_character must succeed");

    // 1. Multi-slot self-compare pinning: hovering strong equipped Ring 1 must report alreadyEquippedSlot="Ring 1"
    //    AND pin bestSlot="Ring 1" (NOT promote Ring 2 as a fake UPGRADE!)
    let self_ring = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: strong_ring1.to_string(),
                slot_name: None,
                simulate_fair_sockets: true,
            },
            Duration::from_secs(15),
        )
        .expect("self ring compare");
    assert_eq!(
        self_ring.already_equipped_slot.as_deref(),
        Some("Ring 1"),
        "Self-compare must detect Ring 1 as alreadyEquippedSlot"
    );
    assert_eq!(
        self_ring.best_slot.as_deref(),
        Some("Ring 1"),
        "Multi-slot self-compare MUST pin bestSlot to alreadyEquippedSlot (Ring 1), not Ring 2!"
    );

    // 2. Distinct-state copy guard (Pass-2 fix): un-catalyzed copy of same Ring 1 must NOT falsely match alreadyEquippedSlot!
    let uncatalyzed_ring1 = strong_ring1.replace("Quality (Attack Modifiers): +50% (augmented)\n--------\n", "");
    let copy_ring = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: uncatalyzed_ring1,
                slot_name: None,
                simulate_fair_sockets: true,
            },
            Duration::from_secs(15),
        )
        .expect("uncatalyzed ring copy compare");
    assert!(
        copy_ring.already_equipped_slot.is_none(),
        "Uncatalyzed copy of Ring 1 has different catalystQuality and MUST NOT match alreadyEquippedSlot! got {:?}",
        copy_ring.already_equipped_slot
    );

    // 3. Breach Ring gets 50% Catalyst cap & Gold Ring clamps to 20% Catalyst cap in Fair Compare (equipped Ring 1 is 50% Attack Breach Ring)
    let breach_ring = r#"Item Class: Rings
Rarity: Rare
Vortex Loop
Breach Ring
--------
Item Level: 78
--------
+65 to maximum Life
Adds 12 to 24 Lightning Damage to Attacks
+30% to Cold Resistance"#;
    let breach_cmp = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: breach_ring.to_string(),
                slot_name: Some("Ring 1".to_string()),
                simulate_fair_sockets: true,
            },
            Duration::from_secs(15),
        )
        .expect("breach ring compare");
    let bfc = breach_cmp.fair_compare.as_ref().expect("Breach Ring must get 50% Fair Compare");
    assert_eq!(
        bfc.simulated_catalyst_quality, 50,
        "Breach Ring Fair Compare catalyst cap must be 50%, got {:?}",
        bfc
    );
    let gold_ring = breach_ring.replace("Breach Ring", "Gold Ring");
    let gold_cmp = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: gold_ring,
                slot_name: Some("Ring 1".to_string()),
                simulate_fair_sockets: true,
            },
            Duration::from_secs(15),
        )
        .expect("gold ring compare");
    let gfc = gold_cmp.fair_compare.as_ref().expect("Gold Ring must get 20% Fair Compare");
    assert_eq!(
        gfc.simulated_catalyst_quality, 20,
        "Normal Gold Ring Fair Compare catalyst cap must clamp to 20%, got {:?}",
        gfc
    );

    // 4. Darkness Enthroned belt (socketedAugmentTypeOverride) gets Fair Compare rune simulation & never picks socket-bound Aldur runes
    let darkness_belt = r#"Item Class: Belts
Rarity: Unique
Darkness Enthroned
Fine Belt
--------
Sockets: S S
--------
Item Level: 75
--------
Has 2 Abyssal Sockets
50% increased effect of Socketed Items"#;
    let belt_cmp = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: darkness_belt.to_string(),
                slot_name: Some("Belt".to_string()),
                simulate_fair_sockets: true,
            },
            Duration::from_secs(15),
        )
        .expect("Darkness Enthroned compare");
    if let Some(dfc) = belt_cmp.fair_compare.as_ref() {
        for rn in &dfc.added_runes {
            assert!(
                !rn.contains("Aldur") && !rn.contains("Masterwork"),
                "Fair Compare must NEVER select socket-bound Aldur or Masterwork crafting runes! got {:?}",
                dfc.added_runes
            );
        }
    }

    // 5. compare_items_batch parity: Unidentified items are rejected cleanly (not scored as upgrades)
    let unid_ring = r#"Item Class: Rings
Rarity: Rare
Gold Ring
--------
Item Level: 75
--------
Unidentified"#;
    let batch = handle
        .compare_items_batch(
            PobBatchCompareRequest {
                items: vec![
                    PobBatchItemInput {
                        id: "unid".to_string(),
                        raw_text: unid_ring.to_string(),
                    },
                    PobBatchItemInput {
                        id: "breach".to_string(),
                        raw_text: breach_ring.to_string(),
                    },
                ],
                slot_name: Some("Ring 2".to_string()),
                mode: "balanced".to_string(),
                simulate_fair_sockets: true,
                auto_max_quality: None,
            },
            Duration::from_secs(15),
        )
        .expect("batch compare must succeed");
    let unid_entry = batch.results.iter().find(|r| r.id == "unid").expect("unid entry");
    assert!(
        unid_entry.error.is_some()
            || unid_entry
                .delta
                .as_ref()
                .map(|b| b.verdict == "UNIDENTIFIED")
                .unwrap_or(false),
        "Batch compare must flag Unidentified item cleanly, got {:?}",
        unid_entry
    );
    let breach_entry = batch.results.iter().find(|r| r.id == "breach").expect("breach entry");
    assert!(breach_entry.delta.is_some(), "Breach ring batch entry must evaluate cleanly");

    handle.shutdown();
}

#[test]
fn v840_advisors_refund_runes_slot_weights_and_craft_guards() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("pob2-runtime")
        .join("bundle");
    let handle = PoBEngineHandle::spawn(Some(dir));
    let _ = handle.wait_until_ready(Duration::from_secs(30)).expect("worker ready");

    // Sync endgame Lv 75 character with real allocated passive branches + 5 campaign Quest Reward nodes (46213, 14354, 55625, 34570, 17386)
    let mut input = sample_cnvert_input();
    input.level = 75;
    let _seed_sheet = handle
        .sync_character(input.clone(), false, Duration::from_secs(15))
        .expect("seed sync_character must succeed");
    let np_seed = handle
        .compute_node_power(
            PobNodePowerRequest {
                mode: "balanced".to_string(),
                limit: Some(10),
                node_ids: vec![],
                string_ids: vec![],
            },
            Duration::from_secs(15),
        )
        .expect("seed compute_node_power");
    let mut alloc_branch: Vec<u32> = Vec::new();
    for n in np_seed.nodes.iter().take(4) {
        for &pid in &n.path_node_ids {
            if !alloc_branch.contains(&pid) {
                alloc_branch.push(pid);
            }
        }
    }
    input.passive_node_ids = alloc_branch;
    input.quest_reward_node_ids = vec![46213, 14354, 55625, 34570, 17386];
    let _sheet = handle
        .sync_character(input, false, Duration::from_secs(15))
        .expect("sync_character must succeed");

    // 1. P2 P0-1: compute_node_power refundCandidates MUST NOT be empty with >= 4 Quest Rewards, and MUST NEVER include quest reward IDs!
    let np = handle
        .compute_node_power(
            PobNodePowerRequest {
                mode: "balanced".to_string(),
                limit: Some(10),
                node_ids: vec![],
                string_ids: vec![],
            },
            Duration::from_secs(15),
        )
        .expect("compute_node_power must succeed");
    assert!(
        !np.refund_candidates.is_empty(),
        "Endgame build with 5 Quest Reward nodes MUST still produce refundCandidates!"
    );
    let quest_ids: [u32; 5] = [46213, 14354, 55625, 34570, 17386];
    for rc in &np.refund_candidates {
        assert!(
            !quest_ids.contains(&rc.node_id),
            "Quest reward node {} must NEVER be proposed as a refund candidate!",
            rc.node_id
        );
        for rid in &rc.removed_node_ids {
            assert!(
                !quest_ids.contains(rid),
                "Quest reward node {} must NEVER leak into removedNodeIds of refund {}!",
                rid,
                rc.name
            );
        }
    }

    // 2. P2 P0-2: recommend_runes MUST NEVER recommend socket-bound (`Legacy of *`, `Aldur`, `Atziri's Soul Core`) or crafting (`Masterwork Rune`) runes!
    let rune_adv = handle
        .recommend_runes(
            PobRuneAdvisorRequest {
                slot_name: None,
                mode: "balanced".to_string(),
                limit: Some(15),
            },
            Duration::from_secs(15),
        )
        .expect("recommend_runes must succeed");
    for r in &rune_adv.recommendations {
        assert!(
            !r.rune_name.contains("Legacy of ")
                && !r.rune_name.contains("Aldur")
                && !r.rune_name.contains("Atziri's Soul Core")
                && r.rune_name != "Masterwork Rune",
            "recommend_runes must NEVER recommend unobtainable socket-bound/crafting rune: {}",
            r.rune_name
        );
    }

    // 3. P2 P0-4: compute_slot_weights for Jewel must return tested_mods > 0 (not 0)!
    let jewel_sw = handle
        .compute_slot_weights(
            PobSlotWeightsRequest {
                slot_name: "Jewel 1".to_string(),
                mode: "balanced".to_string(),
                item_category: None,
                max_mods: Some(10),
                ..Default::default()
            },
            Duration::from_secs(15),
        )
        .expect("compute_slot_weights for Jewel");
    if jewel_sw.error.is_none() {
        assert!(
            jewel_sw.tested_mods > 0,
            "Jewel slot weights must resolve BaseJewel/AnyJewel and test > 0 mods!"
        );
    }

    // 4. P2 P1-1 & P2-3: Dusk Ring gets 4P/2S dynamic limits, and preview_craft_mod rejects Unidentified items cleanly
    let dusk_ring = "Item Class: Rings\nRarity: Rare\nTwilight Coil\nDusk Ring\n--------\nItem Level: 78\n--------\n+1 Prefix Modifier allowed (implicit)\n-1 Suffix Modifier allowed (implicit)\n--------\n+70 to maximum Life\nAdds 12 to 24 Lightning Damage to Attacks\n+30% to Fire Resistance\n+32% to Cold Resistance";
    let dusk_craft = handle
        .analyze_craft(
            PobCraftAnalysisRequest {
                raw_text: dusk_ring.to_string(),
                slot_name: Some("Ring 1".to_string()),
                mode: "quick".to_string(),
            },
            Duration::from_secs(15),
        )
        .expect("Dusk Ring craft analysis");
    assert!(dusk_craft.ok, "Dusk Ring craft analysis must succeed: {:?}", dusk_craft.error);
    assert_eq!(dusk_craft.max_prefixes, 4, "Dusk Ring must have 4 maxPrefixes!");
    assert_eq!(dusk_craft.max_suffixes, 2, "Dusk Ring must have 2 maxSuffixes!");

    let unid_preview = handle
        .preview_craft_mod(
            PobCraftPreviewRequest {
                raw_text: "Item Class: Crossbows\nRarity: Rare\nDyad Crossbow\n--------\nItem Level: 78\n--------\nUnidentified".to_string(),
                slot_name: Some("Weapon 1".to_string()),
                mod_id: String::new(),
                mod_text: "+50 to maximum Life".to_string(),
            },
            Duration::from_secs(10),
        )
        .expect("Unidentified preview must return structured error");
    assert!(
        !unid_preview.ok,
        "preview_craft_mod MUST reject Unidentified items cleanly!"
    );

    handle.shutdown();
}

#[test]
fn lua_rust_dto_contract_zero_unknown_keys() {
    // Negative self-test: verify #[cfg_attr(test, serde(deny_unknown_fields))] rejects rogue Lua keys
    let rogue_json = r#"{"nodeId":1,"name":"Test","nodeType":"Normal","rogueKey":true}"#;
    assert!(
        serde_json::from_str::<PobRefundCandidate>(rogue_json).is_err(),
        "PobRefundCandidate must reject unknown keys under #[cfg(test)]!"
    );

    let handle = PoBEngineHandle::spawn(None);
    let st = handle
        .wait_until_ready(Duration::from_secs(30))
        .expect("PoB2 worker must boot for Lua-Rust DTO contract guard");
    assert!(st.ready);

    // 1. sync_character + get_character_sheet + update_config -> PobCharacterSheet (+ nested DTOs)
    let input = sample_cnvert_input();
    let sheet = handle
        .sync_character(input.clone(), true, Duration::from_secs(20))
        .expect("sync_character DTO contract");
    assert!(sheet.metrics.combined_dps > 0.0);

    let sheet2 = handle
        .get_character_sheet(Duration::from_secs(10))
        .expect("get_character_sheet DTO contract");
    assert_eq!(sheet2.class_name, sheet.class_name);

    let mut cfg = input.config.clone();
    cfg.onslaught = true;
    let sheet3 = handle
        .update_config(cfg, Duration::from_secs(15))
        .expect("update_config DTO contract");
    assert!(sheet3.config.onslaught);

    // 2. compare_item (fair sockets + Unidentified guard) -> PobItemCompareResult
    let cand_xbow = "Item Class: Crossbows\nRarity: Rare\nStorm Ruin\nBombard Crossbow\n--------\nPhysical Damage: 40-120 (augmented)\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.65\nReload Time: 0.80\n--------\nRequires: Level 22, 20 Str, 20 Dex\n--------\nItem Level: 45\n--------\n90% increased Physical Damage\nAdds 20 to 45 Lightning Damage\n12% increased Attack Speed\n+2 to Level of all Projectile Skills";
    let cmp = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: cand_xbow.to_string(),
                slot_name: Some("Weapon 1".to_string()),
                simulate_fair_sockets: true,
            },
            Duration::from_secs(20),
        )
        .expect("compare_item (fair sockets) DTO contract");
    assert!(cmp.error.is_none(), "compare_item error: {:?}", cmp.error);
    assert!(cmp.parsed_item.is_some());
    assert!(cmp.best.is_some());
    assert!(
        cmp.fair_compare.is_some(),
        "fair_compare must populate for unsocketed rare xbow"
    );

    let unid_cmp = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: "Item Class: Crossbows\nRarity: Rare\nBombard Crossbow\n--------\nItem Level: 45\n--------\nUnidentified".to_string(),
                slot_name: Some("Weapon 1".to_string()),
                simulate_fair_sockets: false,
            },
            Duration::from_secs(10),
        )
        .expect("compare_item (unidentified) DTO contract");
    assert_eq!(
        unid_cmp.best.as_ref().map(|b| b.verdict.as_str()),
        Some("UNIDENTIFIED")
    );

    // 3. compare_items_batch -> PobBatchCompareResult
    let batch = handle
        .compare_items_batch(
            PobBatchCompareRequest {
                slot_name: Some("Weapon 1".to_string()),
                mode: "balanced".to_string(),
                simulate_fair_sockets: true,
                auto_max_quality: None,
                items: vec![PobBatchItemInput {
                    id: "dto_xbow_1".to_string(),
                    raw_text: cand_xbow.to_string(),
                }],
            },
            Duration::from_secs(20),
        )
        .expect("compare_items_batch DTO contract");
    assert!(batch.ok);
    assert_eq!(batch.evaluated_count, 1);

    // 3b. compare_items_multi -> PobMultiCompareResult (DTO contract + zero unknown keys)
    let multi_dto = handle
        .compare_items_multi(
            PobMultiCompareRequest {
                simulate_fair_sockets: true,
                auto_max_quality: Some(true),
                items: vec![PobMultiCompareItemInput {
                    id: Some("dto_multi_1".to_string()),
                    slot_name: Some("Weapon 1".to_string()),
                    raw_text: cand_xbow.to_string(),
                }],
            },
            Duration::from_secs(15),
        )
        .expect("compare_items_multi DTO contract");
    assert!(multi_dto.ok, "compare_items_multi error: {:?}", multi_dto.error);
    assert_eq!(multi_dto.applied_count, 1);
    assert!(multi_dto.delta.is_some());

    // 4. export_pob_xml + inspect_pob_tree + import_pob_xml
    let exp = handle
        .export_build(true, Duration::from_secs(15))
        .expect("export_pob_xml DTO contract");
    assert!(exp.error.is_none(), "export_build error: {:?}", exp.error);
    let share_code = exp
        .share_code
        .clone()
        .expect("export_build must emit share_code");
    assert!(!share_code.is_empty());

    let inspected = handle
        .inspect_pob_tree(
            PobImportRequest {
                code_or_xml: share_code.clone(),
                name: Some("DTO Guard".to_string()),
            },
            Duration::from_secs(20),
        )
        .expect("inspect_pob_tree DTO contract");
    assert!(inspected.ok, "inspect_pob_tree error: {:?}", inspected.error);
    assert!(!inspected.specs.is_empty());

    let imported = handle
        .import_build(
            PobImportRequest {
                code_or_xml: share_code,
                name: Some("DTO Guard".to_string()),
            },
            Duration::from_secs(25),
        )
        .expect("import_pob_xml DTO contract");
    assert!(imported.error.is_none(), "import_build error: {:?}", imported.error);
    assert!(imported.sheet.is_some());

    // 5. compute_node_power (with allocated branches so refund_candidates + is_asc are exercised!)
    let np_seed = handle
        .compute_node_power(
            PobNodePowerRequest {
                mode: "balanced".to_string(),
                limit: Some(10),
                node_ids: Vec::new(),
                string_ids: Vec::new(),
            },
            Duration::from_secs(20),
        )
        .expect("compute_node_power seed DTO contract");
    assert!(np_seed.error.is_none());
    assert!(!np_seed.nodes.is_empty());

    let mut alloc_ids: Vec<u32> = Vec::new();
    for n in np_seed.nodes.iter().take(3) {
        for pid in &n.path_node_ids {
            if !alloc_ids.contains(pid) {
                alloc_ids.push(*pid);
            }
        }
    }
    let mut input_with_nodes = input.clone();
    input_with_nodes.passive_node_ids = alloc_ids;
    let _ = handle
        .sync_character(input_with_nodes, true, Duration::from_secs(20))
        .expect("sync_character with allocated passives DTO contract");

    let np = handle
        .compute_node_power(
            PobNodePowerRequest {
                mode: "balanced".to_string(),
                limit: Some(10),
                node_ids: Vec::new(),
                string_ids: Vec::new(),
            },
            Duration::from_secs(20),
        )
        .expect("compute_node_power (with refunds) DTO contract");
    assert!(np.error.is_none());
    assert!(!np.nodes.is_empty());
    assert!(
        !np.refund_candidates.is_empty(),
        "refund_candidates must populate to verify PobRefundCandidate DTO"
    );

    // 6. compute_slot_weights + simulate_uniques + recommend_runes + rank_anoints
    let sw = handle
        .compute_slot_weights(
            PobSlotWeightsRequest {
                slot_name: "Gloves".to_string(),
                mode: "balanced".to_string(),
                item_category: None,
                max_mods: Some(12),
                ..Default::default()
            },
            Duration::from_secs(20),
        )
        .expect("compute_slot_weights DTO contract");
    assert!(sw.error.is_none(), "compute_slot_weights error: {:?}", sw.error);
    assert!(!sw.weights.is_empty());

    let uniques = handle
        .simulate_uniques(
            PobUniqueAdvisorRequest {
                slot_name: Some("Gloves".to_string()),
                max_level: Some(80),
                limit: Some(5),
                ..Default::default()
            },
            Duration::from_secs(25),
        )
        .expect("simulate_uniques DTO contract");
    assert!(uniques.error.is_none(), "simulate_uniques error: {:?}", uniques.error);
    assert!(uniques.evaluated_count > 0);

    let runes = handle
        .recommend_runes(
            PobRuneAdvisorRequest {
                mode: "balanced".to_string(),
                slot_name: Some("Weapon 1".to_string()),
                limit: Some(5),
            },
            Duration::from_secs(20),
        )
        .expect("recommend_runes DTO contract");
    assert!(runes.error.is_none(), "recommend_runes error: {:?}", runes.error);
    assert!(runes.evaluated_count > 0);

    let anoints = handle
        .rank_anoints(
            PobAnointRankRequest {
                mode: "balanced".to_string(),
                limit: Some(5),
            },
            Duration::from_secs(30),
        )
        .expect("rank_anoints DTO contract");
    assert!(anoints.error.is_none(), "rank_anoints error: {:?}", anoints.error);
    assert!(anoints.evaluated_count > 0);

    // 7. export_tree_atlas + list_gems
    let atlas = handle
        .export_tree_atlas(Duration::from_secs(30))
        .expect("export_tree_atlas DTO contract");
    assert!(atlas.ok, "export_tree_atlas error: {:?}", atlas.error);
    assert!(!atlas.classes.is_empty());
    assert!(!atlas.nodes.is_empty());
    assert!(!atlas.edges.is_empty());
    assert!(!atlas.groups.is_empty());

    let gems = handle
        .list_gems(Duration::from_secs(20))
        .expect("list_gems DTO contract");
    assert!(gems.ok);
    assert!(!gems.gems.is_empty());

    // 8. analyze_craft ("full") + preview_craft_mod
    let craft_rare = "Item Class: Gloves\nRarity: Rare\nGale Grip\nSombre Gloves\n--------\nEnergy Shield: 45 (augmented)\n--------\nRequires: Level 16, 16 Int\n--------\nItem Level: 75\n--------\n+35 to maximum Life\n+22% to Fire Resistance\n+12 to Dexterity";
    let craft = handle
        .analyze_craft(
            PobCraftAnalysisRequest {
                raw_text: craft_rare.to_string(),
                slot_name: Some("Gloves".to_string()),
                mode: "full".to_string(),
            },
            Duration::from_secs(25),
        )
        .expect("analyze_craft (full) DTO contract");
    assert!(craft.ok, "analyze_craft error: {:?}", craft.error);
    assert!(craft.craftable);
    assert!(!craft.existing_mods.is_empty());
    assert!(craft.whittling_target.is_some());
    assert!(!craft.actions.is_empty());
    assert!(!craft.groups.is_empty());

    let preview = handle
        .preview_craft_mod(
            PobCraftPreviewRequest {
                raw_text: craft_rare.to_string(),
                slot_name: Some("Gloves".to_string()),
                mod_id: String::new(),
                mod_text: "+40% to Cold Resistance".to_string(),
            },
            Duration::from_secs(15),
        )
        .expect("preview_craft_mod DTO contract");
    assert!(preview.ok, "preview_craft_mod error: {:?}", preview.error);

    handle.shutdown();
}

#[test]
fn v860_poe2_1_0_1_shield_quarterstaff_essence_and_slot_weights() {
    let handle = PoBEngineHandle::spawn(None);
    handle
        .wait_until_ready(Duration::from_secs(30))
        .expect("PoB2 worker must boot for v8.6.0 PoE 2 1.0.1 regression guard");

    let make_gem = |name: &str, level: u32, quality: u32| PobGemInput {
        name: name.to_string(),
        game_id: None,
        level,
        quality,
        enabled: true,
        count: 1,
        ..Default::default()
    };

    // ------------------------------------------------------------------
    // 1. Comparing a 1H Weapon while wearing Tower Shield, Crest Shield,
    //    and Targe MUST preserve the offhand (OMEN_V860_OFFHAND_MATRIX:
    //    no bogus unequip warning / no Armour/ES/Block wipe!).
    // ------------------------------------------------------------------
    let base_mace = "Item Class: One Hand Maces\nRarity: Rare\nIron Maul\nWooden Club\n--------\nItem Level: 60\n--------\n60% increased Physical Damage\nAdds 10 to 22 Physical Damage";
    let cand_mace = "Item Class: One Hand Maces\nRarity: Rare\nStorm Breaker\nSmithing Hammer\n--------\nItem Level: 65\n--------\n85% increased Physical Damage\nAdds 18 to 36 Physical Damage\n14% increased Attack Speed";

    let tower_shield_raw = "Item Class: Shields\nRarity: Rare\nBastion Wall\nSplintered Tower Shield\n--------\nItem Level: 75\n--------\n+180 to Armour\n+65 to maximum Life\n+28% to Fire Resistance";
    let crest_shield_raw = "Item Class: Shields\nRarity: Rare\nAegis Crest\nOmen Crest Shield\n--------\nItem Level: 75\n--------\n+120 to Armour\n+80 to maximum Energy Shield\n+65 to maximum Life\n+28% to Fire Resistance";
    let targe_raw = "Item Class: Shields\nRarity: Rare\nIron Targe\nHardwood Targe\n--------\nItem Level: 75\n--------\n+120 to Armour\n+100 to Evasion Rating\n+65 to maximum Life\n+28% to Fire Resistance";
    let buckler_raw = "Item Class: Bucklers\nRarity: Rare\nSwift Guard\nLeather Buckler\n--------\nItem Level: 75\n--------\n+120 to Evasion Rating\n+65 to maximum Life\n+28% to Fire Resistance";

    let mut warrior_base = PobCharacterInput {
        class_name: "Warrior".to_string(),
        ascendancy_name: "Titan".to_string(),
        level: 65,
        passive_node_ids: Vec::new(),
        passive_string_ids: Vec::new(),
        passive_weapon_sets: BTreeMap::new(),
        attribute_overrides: BTreeMap::new(),
        passive_string_attr_overrides: BTreeMap::new(),
        quest_reward_node_ids: Vec::new(),
        variant_overrides: BTreeMap::new(),
        equipped_gear: BTreeMap::from([("Weapon 1".to_string(), base_mace.to_string())]),
        skills: vec![PobSkillGroupInput {
            label: "Rolling Slam".to_string(),
            role: "clear".to_string(),
            enabled: true,
            include_in_full_dps: true,
            weapon_set: 0,
            gems: vec![make_gem("Rolling Slam", 15, 0)],
        }],
        config: PobCombatConfig {
            resistance_penalty: -60,
            auto_resistance_penalty: false,
            custom_mods: vec!["+60 to all Attributes".to_string()],
            ..Default::default()
        },
    };

    for (label, shield_raw, check_es, check_eva) in [
        ("Tower Shield", tower_shield_raw, false, false),
        ("Crest Shield", crest_shield_raw, true, false),
        ("Targe", targe_raw, false, true),
    ] {
        let mut inp = warrior_base.clone();
        inp.equipped_gear
            .insert("Weapon 2".to_string(), shield_raw.to_string());
        let sh = handle
            .sync_character(inp, true, Duration::from_secs(15))
            .unwrap_or_else(|e| panic!("Warrior + {label} sync failed: {e}"));
        assert!(
            sh.metrics.armour >= 100,
            "{label} must contribute Armour >= 100 (got {})",
            sh.metrics.armour
        );
        assert!(
            sh.metrics.block_chance >= 20.0,
            "{label} must contribute Block Chance >= 20% (got {})",
            sh.metrics.block_chance
        );
        if check_es {
            assert!(
                sh.metrics.energy_shield >= 70,
                "{label} must contribute ES >= 70 (got {})",
                sh.metrics.energy_shield
            );
        }
        if check_eva {
            assert!(
                sh.metrics.evasion >= 80,
                "{label} must contribute Evasion >= 80 (got {})",
                sh.metrics.evasion
            );
        }

        let cmp = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: cand_mace.to_string(),
                    slot_name: Some("Weapon 1".to_string()),
                    simulate_fair_sockets: false,
                },
                Duration::from_secs(15),
            )
            .unwrap_or_else(|e| panic!("1H Mace compare with {label} failed: {e}"));
        let best = cmp
            .best
            .as_ref()
            .unwrap_or_else(|| panic!("1H Mace compare with {label} missing best delta"));
        assert!(
            !best.unequips_offhand,
            "1H Mace compare while wearing {label} must NOT unequip offhand (warnings={:?})",
            best.warnings
        );
        assert!(
            best.armour_delta >= 0,
            "1H Mace compare while wearing {label} must preserve Armour (delta={})",
            best.armour_delta
        );
        assert!(
            best.block_chance_delta >= -0.1,
            "1H Mace compare while wearing {label} must preserve Block Chance (delta={})",
            best.block_chance_delta
        );
        if check_es {
            assert!(
                best.es_delta >= 0,
                "1H Mace compare while wearing {label} must preserve ES (delta={})",
                best.es_delta
            );
        }
        if check_eva {
            assert!(
                best.evasion_delta >= 0,
                "1H Mace compare while wearing {label} must preserve Evasion (delta={})",
                best.evasion_delta
            );
        }
    }

    // ------------------------------------------------------------------
    // 2. analyze_craft ("full") on Tower Shield, Crest Shield, Buckler,
    //    and Focus (1P/1S ilvl 75 Rares -> open Prefix & Suffix):
    //    Essences > 0 on Shield subtypes + Bloodvial of Eldra!
    // ------------------------------------------------------------------
    let tower_shield_craft = "Item Class: Shields\nRarity: Rare\nBastion Craft\nSplintered Tower Shield\n--------\nItem Level: 75\n--------\n+65 to maximum Life\n+28% to Fire Resistance";
    let crest_shield_craft = "Item Class: Shields\nRarity: Rare\nAegis Craft\nOmen Crest Shield\n--------\nItem Level: 75\n--------\n+65 to maximum Life\n+28% to Fire Resistance";
    let buckler_craft = "Item Class: Bucklers\nRarity: Rare\nSwift Craft\nLeather Buckler\n--------\nItem Level: 75\n--------\n+65 to maximum Life\n+28% to Fire Resistance";
    let focus_craft = "Item Class: Foci\nRarity: Rare\nAstral Craft\nTwig Focus\n--------\nItem Level: 75\n--------\n+65 to maximum Life\n+28% to Fire Resistance";

    warrior_base
        .equipped_gear
        .insert("Weapon 2".to_string(), tower_shield_raw.to_string());
    handle
        .sync_character(warrior_base.clone(), true, Duration::from_secs(15))
        .expect("Warrior + Tower Shield sync for craft & weights");

    for (label, raw_item) in [
        ("Tower Shield", tower_shield_craft),
        ("Crest Shield", crest_shield_craft),
        ("Buckler", buckler_craft),
        ("Focus", focus_craft),
    ] {
        let craft = handle
            .analyze_craft(
                PobCraftAnalysisRequest {
                    raw_text: raw_item.to_string(),
                    slot_name: Some("Weapon 2".to_string()),
                    mode: "full".to_string(),
                },
                Duration::from_secs(25),
            )
            .unwrap_or_else(|e| panic!("analyze_craft full on {label} failed: {e}"));
        assert!(
            craft.ok && craft.craftable,
            "analyze_craft full on {label} must succeed & be craftable (err={:?})",
            craft.error
        );
        assert!(
            !craft.essences.is_empty(),
            "analyze_craft full on {label} must return > 0 Essences"
        );
        assert!(
            craft
                .bloodvials
                .iter()
                .any(|v| v["name"].as_str() == Some("Bloodvial of Eldra")),
            "analyze_craft full on {label} (ilvl 75 with open Suffix) must include Bloodvial of Eldra, got: {:?}",
            craft.bloodvials
        );
    }

    // ------------------------------------------------------------------
    // 3. compute_slot_weights on Weapon 2 (Tower Shield / Targe / Buckler)
    //    returns >= 10 stat weights and canonical Trade 2 category.
    // ------------------------------------------------------------------
    for (label, offhand_raw, expected_trade_cat) in [
        ("Tower Shield", tower_shield_raw, "armour.shield"),
        ("Targe", targe_raw, "armour.shield"),
        ("Buckler", buckler_raw, "armour.buckler"),
    ] {
        let mut sw_inp = warrior_base.clone();
        sw_inp
            .equipped_gear
            .insert("Weapon 2".to_string(), offhand_raw.to_string());
        handle
            .sync_character(sw_inp, true, Duration::from_secs(15))
            .unwrap_or_else(|e| panic!("sync for {label} slot weights failed: {e}"));

        let sw = handle
            .compute_slot_weights(
                PobSlotWeightsRequest {
                    slot_name: "Weapon 2".to_string(),
                    mode: "balanced".to_string(),
                    item_category: None,
                    max_mods: None,
                    ..Default::default()
                },
                Duration::from_secs(25),
            )
            .unwrap_or_else(|e| panic!("compute_slot_weights Weapon 2 ({label}) failed: {e}"));
        assert!(
            sw.error.is_none(),
            "compute_slot_weights Weapon 2 ({label}) returned error: {:?}",
            sw.error
        );
        assert_eq!(
            sw.trade_api_category, expected_trade_cat,
            "Weapon 2 ({label}) trade_api_category mismatch"
        );
        assert!(
            sw.tested_mods >= 15,
            "Weapon 2 ({label}) must synthesize & test >= 15 natural explicit mods (got tested_mods={}, weights={})",
            sw.tested_mods,
            sw.weights.len()
        );
        assert!(
            sw.weights.len() >= 5,
            "Weapon 2 ({label}) must return >= 5 positive stat weights (got {}, tested_mods={})",
            sw.weights.len(),
            sw.tested_mods
        );
    }

    // ------------------------------------------------------------------
    // 4. Quarterstaff (PR #2844): compute_slot_weights on Weapon 1
    //    (>= 10 weights + weapon.warstaff) AND analyze_craft full (> 0 Essences)
    // ------------------------------------------------------------------
    let qstaff_raw = "Item Class: Quarterstaves\nRarity: Rare\nTempest Pillar\nGothic Quarterstaff\n--------\nItem Level: 75\n--------\n90% increased Physical Damage\n+25% to Fire Resistance";
    let monk_input = PobCharacterInput {
        class_name: "Monk".to_string(),
        ascendancy_name: "Invoker".to_string(),
        level: 65,
        passive_node_ids: Vec::new(),
        passive_string_ids: Vec::new(),
        passive_weapon_sets: BTreeMap::new(),
        attribute_overrides: BTreeMap::new(),
        passive_string_attr_overrides: BTreeMap::new(),
        quest_reward_node_ids: Vec::new(),
        variant_overrides: BTreeMap::new(),
        equipped_gear: BTreeMap::from([("Weapon 1".to_string(), qstaff_raw.to_string())]),
        skills: vec![PobSkillGroupInput {
            label: "Tempest Flurry".to_string(),
            role: "clear".to_string(),
            enabled: true,
            include_in_full_dps: true,
            weapon_set: 0,
            gems: vec![make_gem("Tempest Flurry", 15, 0)],
        }],
        config: PobCombatConfig {
            resistance_penalty: -60,
            auto_resistance_penalty: false,
            custom_mods: vec!["+60 to all Attributes".to_string()],
            ..Default::default()
        },
    };
    handle
        .sync_character(monk_input, true, Duration::from_secs(15))
        .expect("Monk Quarterstaff sync must succeed");

    let qstaff_sw = handle
        .compute_slot_weights(
            PobSlotWeightsRequest {
                slot_name: "Weapon 1".to_string(),
                mode: "balanced".to_string(),
                item_category: None,
                max_mods: None,
                ..Default::default()
            },
            Duration::from_secs(25),
        )
        .expect("compute_slot_weights Weapon 1 (Quarterstaff) must succeed");
    assert!(
        qstaff_sw.error.is_none(),
        "Quarterstaff slot weights error: {:?}",
        qstaff_sw.error
    );
    assert_eq!(qstaff_sw.trade_api_category, "weapon.warstaff");
    assert!(
        qstaff_sw.weights.len() >= 10,
        "Weapon 1 Quarterstaff must return >= 10 stat weights (got {}, tested_mods={})",
        qstaff_sw.weights.len(),
        qstaff_sw.tested_mods
    );

    let qstaff_craft = handle
        .analyze_craft(
            PobCraftAnalysisRequest {
                raw_text: qstaff_raw.to_string(),
                slot_name: Some("Weapon 1".to_string()),
                mode: "full".to_string(),
            },
            Duration::from_secs(25),
        )
        .expect("analyze_craft full on Quarterstaff must succeed");
    assert!(
        qstaff_craft.ok && qstaff_craft.craftable,
        "Quarterstaff craft analysis error: {:?}",
        qstaff_craft.error
    );
    assert!(
        !qstaff_craft.essences.is_empty(),
        "analyze_craft full on Quarterstaff must return > 0 Essences"
    );

    handle.shutdown();
}

#[test]
fn v870_metrics_tree_atlas_jewel_pools_goal_modes_and_batch_contract() {
    let handle = PoBEngineHandle::spawn(None);
    handle
        .wait_until_ready(Duration::from_secs(30))
        .expect("PoB2 worker must boot for v8.7.0 contract tests");

    // 1. Sync Cnvert Lv 39 & verify all 9 new PobOutputMetrics fields
    let input = sample_cnvert_input();
    let sheet = handle
        .sync_character(input.clone(), true, Duration::from_secs(20))
        .expect("sync_character must succeed");
    assert!(
        (sheet.metrics.item_attr_req_mult - 1.0).abs() < 0.01,
        "Default itemAttrReqMult must be 1.0, got {}",
        sheet.metrics.item_attr_req_mult
    );
    assert!(
        (sheet.metrics.weapon_attr_req_mult - 1.0).abs() < 0.01,
        "Default weaponAttrReqMult must be 1.0, got {}",
        sheet.metrics.weapon_attr_req_mult
    );
    assert!(!sheet.metrics.is_chaos_inoculation);
    assert!(sheet.metrics.life_degen >= 0.0);

    // 2. Tree Atlas new metadata: 30726 (Formative Years), 57008 (Defensive Styles), Oracle unlockConstraint, flags
    let atlas = handle
        .export_tree_atlas(Duration::from_secs(30))
        .expect("export_tree_atlas must succeed");
    assert!(atlas.ok);
    let node_30726 = atlas
        .nodes
        .iter()
        .find(|n| n.key == "30726")
        .expect("node 30726 Formative Years must exist in 1_0 atlas");
    assert_eq!(node_30726.is_multiple_choice_variant, Some(true));
    let vopts_30726 = node_30726
        .variant_options
        .as_ref()
        .expect("30726 must export variantOptions");
    assert!(
        vopts_30726.contains_key("19496"),
        "30726 must include effectId 19496 (Blackguard Training), got {:?}",
        vopts_30726.keys().collect::<Vec<_>>()
    );
    let node_57008 = atlas
        .nodes
        .iter()
        .find(|n| n.key == "57008")
        .expect("node 57008 Defensive Styles must exist in 1_0 atlas");
    assert_eq!(node_57008.is_multiple_choice_variant, Some(true));
    let vopts_57008 = node_57008
        .variant_options
        .as_ref()
        .expect("57008 must export variantOptions");
    assert!(vopts_57008.contains_key("60964"));

    let oracle_locked_ids: std::collections::HashSet<u32> = atlas
        .nodes
        .iter()
        .filter(|n| n.unlock_asc.as_deref() == Some("Oracle"))
        .filter_map(|n| n.key.parse::<u32>().ok())
        .collect();
    assert!(
        oracle_locked_ids.len() >= 50,
        "1_0 tree must export Oracle unlockConstraint nodes, got {}",
        oracle_locked_ids.len()
    );
    assert!(
        atlas
            .nodes
            .iter()
            .any(|n| n.unlock_nodes.as_ref().map(|v| !v.is_empty()).unwrap_or(false)),
        "Atlas must export unlockNodes"
    );
    assert!(
        atlas.nodes.iter().any(|n| n.is_only_weapon_set == Some(true)),
        "Atlas must export isOnlyWeaponSet"
    );
    assert!(
        atlas.nodes.iter().any(|n| n.variant_requirement.is_some()),
        "Atlas must export variantRequirement"
    );

    // 3. compute_node_power on non-Oracle build must NEVER recommend Oracle-locked nodes
    let np = handle
        .compute_node_power(
            PobNodePowerRequest {
                mode: "balanced".to_string(),
                limit: Some(120),
                node_ids: Vec::new(),
                string_ids: Vec::new(),
            },
            Duration::from_secs(20),
        )
        .expect("compute_node_power must succeed");
    for n in &np.nodes {
        assert!(
            !oracle_locked_ids.contains(&n.node_id),
            "Non-Oracle build must NEVER receive Oracle Unseen Path node {} ({})",
            n.node_id,
            n.name
        );
    }

    // 4. compute_slot_weights: true slot-stripped attribute ceilings (Body Armour has +19 Dex)
    let chest_w = handle
        .compute_slot_weights(
            PobSlotWeightsRequest {
                slot_name: "Body Armour".to_string(),
                mode: "cap_resists".to_string(),
                item_category: None,
                max_mods: Some(24),
                jewel_base: None,
            },
            Duration::from_secs(20),
        )
        .expect("Body Armour cap_resists weights must succeed");
    assert!(chest_w.error.is_none());
    let free_dex = chest_w.slot_free_dex.expect("slot_free_dex must be populated");
    assert!(
        (free_dex as i64) < sheet.metrics.dex,
        "Stripping Gloomform (+19 Dex) must lower slot_free_dex ({free_dex}) below equipped dex ({})",
        sheet.metrics.dex
    );
    assert!(
        chest_w.weights.iter().take(5).any(|w| w.text.to_lowercase().contains("resistance")),
        "cap_resists mode must surface Resistance mods in top 5 (Cold Res is -20%)"
    );

    // Goal-aware modes smoke check (fix_spirit, max_ehp, fix_sustain, auto_fix)
    for goal_mode in ["fix_spirit", "max_ehp", "fix_sustain", "auto_fix"] {
        let gw = handle
            .compute_slot_weights(
                PobSlotWeightsRequest {
                    slot_name: "Amulet".to_string(),
                    mode: goal_mode.to_string(),
                    item_category: None,
                    max_mods: Some(16),
                    jewel_base: None,
                },
                Duration::from_secs(20),
            )
            .unwrap_or_else(|e| panic!("compute_slot_weights({goal_mode}) failed: {e}"));
        assert!(gw.error.is_none(), "{goal_mode} error: {:?}", gw.error);
        assert_eq!(gw.mode, goal_mode);
        assert!(gw.tested_mods > 0);
    }

    // 6. compare_items_batch: autoMaxQuality=true default when simulateFairSockets=true,
    //    plus ALL 20 new delta & post-swap fields on PobBatchItemEval!
    let zero_q_xbow = "Item Class: Crossbows\nRarity: Rare\nRaw Steel\nBombard Crossbow\n--------\nRequires: Level 20, 20 Str, 20 Dex\n--------\nItem Level: 45\n--------\n85% increased Physical Damage\nAdds 15 to 30 Lightning Damage\n12% increased Attack Speed\n+15 to Strength";
    let batch = handle
        .compare_items_batch(
            PobBatchCompareRequest {
                slot_name: Some("Weapon 1".to_string()),
                mode: "auto_fix".to_string(),
                simulate_fair_sockets: true,
                auto_max_quality: None,
                items: vec![PobBatchItemInput {
                    id: "xbow_auto_q".to_string(),
                    raw_text: zero_q_xbow.to_string(),
                }],
            },
            Duration::from_secs(20),
        )
        .expect("compare_items_batch auto_fix must succeed");
    assert!(batch.ok);
    let ev = &batch.results[0];
    assert!(ev.ok, "batch item error: {:?}", ev.error);
    let fc = ev
        .fair_compare
        .as_ref()
        .expect("0% quality crossbow with simulateFairSockets=true must auto-upgrade quality to 20%");
    assert_eq!(fc.simulated_quality, 20);
    assert_eq!(fc.added_quality, 20);
    assert!(ev.post_str > 0 && ev.post_dex > 0 && ev.post_int > 0);
    assert_eq!(ev.post_fire_res, ev.delta.as_ref().unwrap().after_metrics.fire_res);
    assert_eq!(ev.post_cold_res, ev.delta.as_ref().unwrap().after_metrics.cold_res);
    assert_eq!(ev.str_delta, ev.delta.as_ref().unwrap().str_delta);

    // 7. simulate_uniques mode support + cache isolation
    let u_dps = handle
        .simulate_uniques(
            PobUniqueAdvisorRequest {
                slot_name: Some("Gloves".to_string()),
                max_level: Some(60),
                limit: Some(5),
                mode: Some("dps".to_string()),
            },
            Duration::from_secs(20),
        )
        .expect("simulate_uniques(dps) must succeed");
    let u_res = handle
        .simulate_uniques(
            PobUniqueAdvisorRequest {
                slot_name: Some("Gloves".to_string()),
                max_level: Some(60),
                limit: Some(5),
                mode: Some("cap_resists".to_string()),
            },
            Duration::from_secs(20),
        )
        .expect("simulate_uniques(cap_resists) must succeed");
    assert!(!u_res.cached, "Different unique modes must NOT collide in unique_cache!");
    assert!(u_dps.error.is_none() && u_res.error.is_none());

    // 7b. Per-Jewel-base legal pools (Ruby vs Sapphire vs auto-recommended) + generic "Jewel 1" resolution
    // Load Kyle's bundled Duelist Cyclone guide (which has 3 real allocated Jewel sockets: 11753, 60735, 19598)
    let duelist_pack = crate::guide_pack::GuideRegistry::bundled_guides()
        .into_iter()
        .find(|g| g.id == "kyle_duelist_cyclone_sandblast_100div")
        .expect("Bundled kyle_duelist_cyclone_sandblast_100div guide must exist");
    let duelist_imp = handle
        .import_build(
            PobImportRequest {
                code_or_xml: duelist_pack.pob_share_code.clone(),
                name: Some("Kyle Duelist Jewel Test".to_string()),
            },
            Duration::from_secs(25),
        )
        .expect("Importing bundled Duelist guide must succeed");
    assert!(duelist_imp.error.is_none(), "Duelist import error: {:?}", duelist_imp.error);

    let j_ruby = handle
        .compute_slot_weights(
            PobSlotWeightsRequest {
                slot_name: "Jewel 1".to_string(),
                mode: "balanced".to_string(),
                item_category: Some("BaseJewel".to_string()),
                max_mods: Some(25),
                jewel_base: Some("Ruby".to_string()),
            },
            Duration::from_secs(20),
        )
        .expect("Ruby jewel weights must succeed");
    assert!(j_ruby.error.is_none(), "Ruby error: {:?}", j_ruby.error);
    assert_eq!(j_ruby.recommended_jewel_base.as_deref(), Some("Ruby"));
    assert!(j_ruby.tested_mods > 0, "Ruby jewel weights must test > 0 legal mods");

    let j_sapphire = handle
        .compute_slot_weights(
            PobSlotWeightsRequest {
                slot_name: "Jewel 1".to_string(),
                mode: "balanced".to_string(),
                item_category: Some("BaseJewel".to_string()),
                max_mods: Some(25),
                jewel_base: Some("Sapphire".to_string()),
            },
            Duration::from_secs(20),
        )
        .expect("Sapphire jewel weights must succeed");
    assert!(j_sapphire.error.is_none(), "Sapphire error: {:?}", j_sapphire.error);
    assert_eq!(j_sapphire.recommended_jewel_base.as_deref(), Some("Sapphire"));
    assert!(
        !j_sapphire.cached,
        "Different jewel_base must NOT collide in weights_cache!"
    );

    let j_auto = handle
        .compute_slot_weights(
            PobSlotWeightsRequest {
                slot_name: "Jewel 1".to_string(),
                mode: "balanced".to_string(),
                item_category: Some("BaseJewel".to_string()),
                max_mods: Some(30),
                jewel_base: None,
            },
            Duration::from_secs(20),
        )
        .expect("Auto Jewel weights must succeed");
    assert!(j_auto.error.is_none(), "Auto Jewel error: {:?}", j_auto.error);
    let rec_jb = j_auto
        .recommended_jewel_base
        .as_deref()
        .expect("Auto Jewel slot must return recommendedJewelBase");
    assert!(
        matches!(rec_jb, "Ruby" | "Emerald" | "Sapphire"),
        "Unexpected recommendedJewelBase: {rec_jb}"
    );

    let test_ruby_raw = "Item Class: Jewels\nRarity: Rare\nTest Shard\nRuby\n--------\nItem Level: 82\n--------\n16% increased Critical Damage Bonus\n10% increased Melee Damage\n15% increased Magnitude of Damaging Ailments you inflict with Critical Hits\nGain 1 Rage on Melee Hit";
    let j_batch = handle
        .compare_items_batch(
            PobBatchCompareRequest {
                slot_name: Some("Jewel 1".to_string()),
                mode: "balanced".to_string(),
                simulate_fair_sockets: false,
                auto_max_quality: Some(false),
                items: vec![PobBatchItemInput {
                    id: "ruby_cand".to_string(),
                    raw_text: test_ruby_raw.to_string(),
                }],
            },
            Duration::from_secs(20),
        )
        .expect("Jewel batch compare with generic Jewel 1 alias must succeed");
    assert!(j_batch.ok && j_batch.results[0].ok, "Jewel batch error: {:?}", j_batch.results[0].error);

    // 8. inspect_pob_tree & import_pob_xml variantOverrides extraction
    let variant_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2>
    <Build level="70" className="Duelist" ascendClassName="Master at Arms" mainSocketGroup="1" />
    <Tree activeSpec="1">
        <Spec title="Master at Arms" treeVersion="1_0" classInternalId="3" ascendancyInternalId="Duelist1" nodes="30726">
            <Overrides>
                <VariantOverride nodeId="30726" effectId="19496" />
            </Overrides>
        </Spec>
    </Tree>
    <Skills activeSkillSet="1"><SkillSet id="1" /></Skills>
    <Items activeItemSet="1"><ItemSet id="1" /></Items>
</PathOfBuilding2>"#;
    let insp = handle
        .inspect_pob_tree(
            PobImportRequest {
                code_or_xml: variant_xml.to_string(),
                name: Some("Variant Inspect".to_string()),
            },
            Duration::from_secs(20),
        )
        .expect("inspect_pob_tree variant XML must succeed");
    assert!(insp.ok, "inspect error: {:?}", insp.error);
    assert_eq!(insp.variant_overrides.get("30726"), Some(&19496));
    assert_eq!(insp.specs[0].variant_overrides.get("30726"), Some(&19496));
    assert_eq!(insp.specs[0].ascend_class_name, "Master at Arms");

    let imp = handle
        .import_build(
            PobImportRequest {
                code_or_xml: variant_xml.to_string(),
                name: Some("Variant Import".to_string()),
            },
            Duration::from_secs(20),
        )
        .expect("import_build variant XML must succeed");
    assert!(imp.error.is_none(), "import error: {:?}", imp.error);
    assert_eq!(imp.variant_overrides.get("30726"), Some(&19496));

    handle.shutdown();
}

#[test]
fn v880_multi_slot_cart_simulation_and_state_isolation() {
    let handle = PoBEngineHandle::spawn(None);
    handle
        .wait_until_ready(Duration::from_secs(30))
        .expect("PoB2 worker must boot");

    // Start from Cnvert Lv 39 and cap Fire Res cleanly via Ring 1 + Gloves + Helmet
    let mut input = sample_cnvert_input();
    input.equipped_gear.insert(
        "Gloves".to_string(),
        "Item Class: Gloves\nRarity: Rare\nEmber Grip\nSombre Gloves\n--------\nEnergy Shield: 34\n--------\nRequires: Level 16, 16 Int\n--------\nItem Level: 35\n--------\n+30% to Fire Resistance\n+40 to maximum Life".to_string(),
    );
    let base_sheet = handle
        .sync_character(input, true, Duration::from_secs(20))
        .expect("sync baseline must succeed");
    assert!(
        base_sheet.metrics.fire_res >= 75,
        "Baseline Fire Res should be capped >= 75%, got {}",
        base_sheet.metrics.fire_res
    );

    // 1. High-DPS Gloves that DROP 30% Fire Res -> single swap breaks Fire Res cap!
    let dps_gloves = "Item Class: Gloves\nRarity: Rare\nStorm Talons\nSombre Gloves\n--------\nEnergy Shield: 38\n--------\nRequires: Level 22, 16 Int\n--------\nItem Level: 45\n--------\nAdds 12 to 24 Lightning Damage to Attacks\n14% increased Attack Speed\n+55 to maximum Life";
    let solo = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: dps_gloves.to_string(),
                slot_name: Some("Gloves".to_string()),
                simulate_fair_sockets: false,
            },
            Duration::from_secs(10),
        )
        .expect("solo gloves compare must succeed");
    let solo_d = solo.best.as_ref().expect("solo delta");
    assert!(
        solo_d.clear_dps_pct > 5.0,
        "DPS gloves should boost DPS, got {:.2}%",
        solo_d.clear_dps_pct
    );
    assert!(
        solo_d.breaks_resist_cap,
        "Solo DPS gloves MUST break Fire Res cap (after fireRes={})",
        solo_d.after_metrics.fire_res
    );

    // 2. Enabler Ring 2 with +38% Fire Res & +45% Cold Res -> simultaneous cart fixes Fire Res AND gains DPS!
    let enabler_ring2 = "Item Class: Rings\nRarity: Rare\nPhoenix Band\nRuby Ring\n--------\nRequires: Level 20\n--------\nItem Level: 45\n--------\n+25% to Fire Resistance\n--------\n+35% to Fire Resistance\n+42% to Cold Resistance\n+65 to maximum Life";
    let cart = handle
        .compare_items_multi(
            PobMultiCompareRequest {
                simulate_fair_sockets: false,
                auto_max_quality: Some(false),
                items: vec![
                    PobMultiCompareItemInput {
                        id: Some("gloves_target".to_string()),
                        slot_name: Some("Gloves".to_string()),
                        raw_text: dps_gloves.to_string(),
                    },
                    PobMultiCompareItemInput {
                        id: Some("ring2_enabler".to_string()),
                        slot_name: Some("Ring 2".to_string()),
                        raw_text: enabler_ring2.to_string(),
                    },
                ],
            },
            Duration::from_secs(15),
        )
        .expect("compare_items_multi must succeed");
    assert!(cart.ok, "cart error: {:?}", cart.error);
    assert_eq!(cart.applied_count, 2);
    let cd = cart.delta.as_ref().expect("combined delta must exist");
    assert!(
        cd.clear_dps_pct > 3.0,
        "Combined cart should keep positive DPS gain, got {:.2}%",
        cd.clear_dps_pct
    );
    assert!(
        !cd.breaks_resist_cap && cd.after_metrics.fire_res >= 75,
        "Combined cart with enabler Ring 2 MUST restore Fire Res cap! after_fire={}, breaks_cap={}, warnings={:?}",
        cd.after_metrics.fire_res,
        cd.breaks_resist_cap,
        cd.warnings
    );

    // 3. State isolation check: even after a malformed-item multi-compare, base sheet is 100% unchanged!
    let bad_cart = handle
        .compare_items_multi(
            PobMultiCompareRequest {
                simulate_fair_sockets: false,
                auto_max_quality: Some(false),
                items: vec![PobMultiCompareItemInput {
                    id: Some("bad_item".to_string()),
                    slot_name: Some("Gloves".to_string()),
                    raw_text: "not a valid item".to_string(),
                }],
            },
            Duration::from_secs(10),
        )
        .expect("malformed multi-compare should return structured Err/ok=false, not crash");
    assert!(!bad_cart.ok);

    let after_sheet = handle
        .get_character_sheet(Duration::from_secs(10))
        .expect("get_character_sheet must succeed");
    assert_eq!(after_sheet.metrics.fire_res, base_sheet.metrics.fire_res);
    assert_eq!(after_sheet.metrics.cold_res, base_sheet.metrics.cold_res);
    assert!(
        (after_sheet.metrics.combined_dps - base_sheet.metrics.combined_dps).abs() < 0.01,
        "Multi-slot cart MUST NOT mutate base PoB2 state! base={:.2}, after={:.2}",
        base_sheet.metrics.combined_dps,
        after_sheet.metrics.combined_dps
    );

    handle.shutdown();
}

#[test]
fn v881_math_core_compare_multi_and_advisors_guards() {
    let handle = PoBEngineHandle::spawn(None);
    handle
        .wait_until_ready(Duration::from_secs(30))
        .expect("PoB2 worker must boot");

    // (a) Endgame PoB2 XML omitting <Input name="resistancePenalty"/> MUST default to -60% (CalcSetup.lua:1005)
    let endgame_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2>
    <Build level="85" targetVersion="0_1" className="Witch" ascendClassName="Infernalist" mainSocketGroup="1" />
    <Tree activeSpec="1">
        <Spec title="Endgame" treeVersion="1_0" classId="1" ascendClassId="1" classInternalId="1" ascendancyInternalId="Witch1" secondaryAscendClassId="0" nodes="" />
    </Tree>
    <Skills activeSkillSet="1"><SkillSet id="1" /></Skills>
    <Items activeItemSet="1"><ItemSet id="1" /></Items>
    <Config activeConfigSet="1"><ConfigSet id="1" /></Config>
</PathOfBuilding2>"#;
    let imp = handle
        .import_build(
            PobImportRequest {
                code_or_xml: endgame_xml.to_string(),
                name: Some("Endgame Default Res Penalty".to_string()),
            },
            Duration::from_secs(20),
        )
        .expect("import_build Endgame XML must succeed");
    assert!(imp.error.is_none(), "Endgame XML import error: {:?}", imp.error);
    let imp_sheet = imp.sheet.as_ref().expect("imported sheet must exist");
    assert_eq!(
        imp_sheet.config.resistance_penalty, -60,
        "Endgame XML omitting resistancePenalty must report -60% in sheet.config"
    );
    assert_eq!(
        imp.imported_config_inputs
            .get("resistancePenalty")
            .and_then(|v| v.as_i64()),
        Some(-60),
        "extract_imported_config_inputs must export resistancePenalty = -60 when nil"
    );
    assert_eq!(
        imp_sheet.metrics.fire_res, -60,
        "Naked Endgame Lv 85 build must evaluate at -60% Fire Resistance"
    );

    // (b) +Maximum Fire Resistance (75/75 -> 77/78) MUST NOT falsely trigger breaksResistCap!
    // Base sample_cnvert_input() without Gloves has 51% Fire Res -> +26% on Gloves gives 77% uncapped (75/75 capped).
    let mut base_in = sample_cnvert_input();
    base_in.equipped_gear.insert(
        "Gloves".to_string(),
        "Item Class: Gloves\nRarity: Rare\nCap Gloves\nSombre Gloves\n--------\nEnergy Shield: 34\n--------\nRequires: Level 16, 16 Int\n--------\nSockets: S\n--------\nItem Level: 35\n--------\n+14% to Fire Resistance (rune)\n--------\n+12% to Fire Resistance\n+40 to maximum Life".to_string(),
    );
    base_in.equipped_gear.insert(
        "Weapon 1".to_string(),
        "Item Class: Crossbows\nRarity: Rare\nIron Repeater\nBombard Crossbow\n--------\nQuality: +10% (augmented)\nRequires: Level 20, 20 Str, 20 Dex\n--------\nSockets: S S\n--------\nItem Level: 35\n--------\n32% increased Physical Damage (rune)\n--------\n80% increased Physical Damage\nAdds 12 to 24 Physical Damage\n12% increased Attack Speed".to_string(),
    );
    // Set I Clear (Rapid Shot) + Set II Boss (Shockburst Shards) with useFull = false and mirrored Weapon 1 Swap
    base_in.skills[0].weapon_set = 1;
    base_in.skills[0].include_in_full_dps = true;
    base_in.skills[1].weapon_set = 2;
    base_in.skills[1].include_in_full_dps = false;

    let base_sheet = handle
        .sync_character(base_in.clone(), true, Duration::from_secs(20))
        .expect("baseline sync must succeed");
    assert_eq!(
        base_sheet.metrics.fire_res, 75,
        "Baseline Fire Res must be capped at 75, got {}",
        base_sheet.metrics.fire_res
    );
    assert_eq!(base_sheet.metrics.fire_res_max, 75);
    assert!(
        base_sheet.boss_dps.unwrap_or(0.0) > 50.0,
        "Baseline Set II Boss DPS must be armed via mirrored Swap, got {:?}",
        base_sheet.boss_dps
    );

    let max_fire_gloves = "Item Class: Gloves\nRarity: Rare\nPhoenix Ward\nSombre Gloves\n--------\nEnergy Shield: 34\n--------\nRequires: Level 16, 16 Int\n--------\nItem Level: 35\n--------\n+26% to Fire Resistance\n+3% to Maximum Fire Resistance\n+40 to maximum Life";
    let solo_max_res = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: max_fire_gloves.to_string(),
                slot_name: Some("Gloves".to_string()),
                simulate_fair_sockets: false,
            },
            Duration::from_secs(10),
        )
        .expect("single-slot +max Fire Res compare must succeed");
    let solo_mr = solo_max_res.best.as_ref().expect("best delta");
    assert_eq!(solo_mr.after_metrics.fire_res, 77);
    assert_eq!(solo_mr.after_metrics.fire_res_max, 78);
    assert!(
        !solo_mr.breaks_resist_cap,
        "Gaining +3% max Fire Res (75/75 -> 77/78) must NOT trigger breaksResistCap! warnings={:?}",
        solo_mr.warnings
    );

    let multi_max_res = handle
        .compare_items_multi(
            PobMultiCompareRequest {
                simulate_fair_sockets: false,
                auto_max_quality: Some(false),
                items: vec![PobMultiCompareItemInput {
                    id: Some("max_fire_gloves".to_string()),
                    slot_name: Some("Gloves".to_string()),
                    raw_text: max_fire_gloves.to_string(),
                }],
            },
            Duration::from_secs(10),
        )
        .expect("multi-slot +max Fire Res compare must succeed");
    assert!(multi_max_res.ok, "multi max res error: {:?}", multi_max_res.error);
    let multi_mr = multi_max_res.delta.as_ref().expect("multi delta");
    assert_eq!(multi_mr.after_metrics.fire_res, 77);
    assert_eq!(multi_mr.after_metrics.fire_res_max, 78);
    assert!(
        !multi_mr.breaks_resist_cap,
        "Multi-slot +3% max Fire Res (75/75 -> 77/78) must NOT trigger breaksResistCap! warnings={:?}",
        multi_mr.warnings
    );

    // (c1) compare_items_multi MUST reject illegal 2H Staff + Focus without InstrumentsOfPower keystone
    let two_hand_staff = "Item Class: Staves\nRarity: Rare\nArcane Spire\nAshen Staff\n--------\nRequires: Level 20\n--------\nItem Level: 45\n--------\n60% increased Spell Damage";
    let illegal_focus = "Item Class: Foci\nRarity: Rare\nForbidden Focus\nTwig Focus\n--------\nRequires: Level 16, 16 Int\n--------\nItem Level: 45\n--------\n+40 to maximum Energy Shield\n+30% to Fire Resistance";
    let illegal_cart = handle
        .compare_items_multi(
            PobMultiCompareRequest {
                simulate_fair_sockets: false,
                auto_max_quality: Some(false),
                items: vec![
                    PobMultiCompareItemInput {
                        id: Some("staff_2h".to_string()),
                        slot_name: Some("Weapon 1".to_string()),
                        raw_text: two_hand_staff.to_string(),
                    },
                    PobMultiCompareItemInput {
                        id: Some("focus_illegal".to_string()),
                        slot_name: Some("Weapon 2".to_string()),
                        raw_text: illegal_focus.to_string(),
                    },
                ],
            },
            Duration::from_secs(15),
        )
        .expect("illegal 2H Staff + Focus multi-compare must return cleanly");
    let focus_report = illegal_cart
        .items
        .iter()
        .find(|e| e.id == "focus_illegal")
        .expect("Focus slot report must be present");
    assert!(
        !focus_report.ok,
        "Focus paired with 2H Staff without InstrumentsOfPower MUST be rejected! report={:?}",
        focus_report
    );
    assert_eq!(
        illegal_cart.applied_count, 1,
        "Only the 2H Staff should apply; Focus must NOT be equipped illegally"
    );

    // (c2) compare_items_multi MUST mirror Weapon 1 -> Weapon 1 Swap when mirroredSwapSlots is true
    // even when useFull == false, so Set II Boss DPS gets a real positive delta (NOT 0%)!
    let stronger_xbow = "Item Class: Crossbows\nRarity: Rare\nOverlord Repeater\nBombard Crossbow\n--------\nQuality: +10% (augmented)\nRequires: Level 20, 20 Str, 20 Dex\n--------\nSockets: S S\n--------\nItem Level: 35\n--------\n32% increased Physical Damage (rune)\n--------\n160% increased Physical Damage\nAdds 24 to 48 Physical Damage\n24% increased Attack Speed\n+3 to Level of all Projectile Skills";
    let boss_mirror_cart = handle
        .compare_items_multi(
            PobMultiCompareRequest {
                simulate_fair_sockets: false,
                auto_max_quality: Some(false),
                items: vec![PobMultiCompareItemInput {
                    id: Some("xbow_upgrade".to_string()),
                    slot_name: Some("Weapon 1".to_string()),
                    raw_text: stronger_xbow.to_string(),
                }],
            },
            Duration::from_secs(15),
        )
        .expect("mirrored Swap multi-compare must succeed");
    assert!(boss_mirror_cart.ok, "boss mirror cart error: {:?}", boss_mirror_cart.error);
    let bmd = boss_mirror_cart.delta.as_ref().expect("boss mirror delta");
    assert!(
        bmd.boss_dps_pct.unwrap_or(0.0) > 10.0,
        "Mirrored Swap Weapon 1 upgrade MUST yield >10% Set II Boss DPS delta (got {:?})",
        bmd.boss_dps_pct
    );

    // (d1) prepare_multi_fair_item rune & quality parity:
    // - Infers Iron Rune from eqItem.runeModLines ("32% increased Physical Damage (rune)") into unsocketed candidate
    // - Matches equipped 10% quality when autoMaxQuality=false & simFair=true
    // - Fills already-empty socket on Corrupted Gloves without modifying quality!
    let unsocketed_xbow = "Item Class: Crossbows\nRarity: Rare\nBare Repeater\nBombard Crossbow\n--------\nRequires: Level 20, 20 Str, 20 Dex\n--------\nItem Level: 35\n--------\n80% increased Physical Damage\nAdds 12 to 24 Physical Damage\n12% increased Attack Speed";
    let corrupted_empty_gloves = "Item Class: Gloves\nRarity: Rare\nVaal Grip\nSombre Gloves\n--------\nEnergy Shield: 34\n--------\nRequires: Level 16, 16 Int\n--------\nSockets: S\n--------\nItem Level: 35\n--------\n+14% to Fire Resistance\n+40 to maximum Life\n--------\nCorrupted";
    let fair_cart = handle
        .compare_items_multi(
            PobMultiCompareRequest {
                simulate_fair_sockets: true,
                auto_max_quality: Some(false),
                items: vec![
                    PobMultiCompareItemInput {
                        id: Some("xbow_fair".to_string()),
                        slot_name: Some("Weapon 1".to_string()),
                        raw_text: unsocketed_xbow.to_string(),
                    },
                    PobMultiCompareItemInput {
                        id: Some("corrupted_gloves_fair".to_string()),
                        slot_name: Some("Gloves".to_string()),
                        raw_text: corrupted_empty_gloves.to_string(),
                    },
                ],
            },
            Duration::from_secs(15),
        )
        .expect("prepare_multi_fair_item parity test must succeed");
    assert!(fair_cart.ok, "fair_cart error: {:?}", fair_cart.error);
    let xbow_rep = fair_cart
        .items
        .iter()
        .find(|e| e.id == "xbow_fair")
        .expect("xbow_fair report");
    assert!(
        xbow_rep.fair_notes.iter().any(|n| n.contains("Iron Rune")),
        "prepare_multi_fair_item must infer Iron Rune from equipped runeModLines, got: {:?}",
        xbow_rep.fair_notes
    );
    assert!(
        xbow_rep.fair_notes.iter().any(|n| n.contains("+10% Quality")),
        "prepare_multi_fair_item with autoMaxQuality=false & simFair=true must match eqQuality (+10%), got: {:?}",
        xbow_rep.fair_notes
    );
    let gloves_rep = fair_cart
        .items
        .iter()
        .find(|e| e.id == "corrupted_gloves_fair")
        .expect("corrupted_gloves_fair report");
    assert!(
        gloves_rep.fair_notes.iter().any(|n| n.contains("Desert Rune")),
        "Corrupted item with already-empty socket must receive fair rune parity, got: {:?}",
        gloves_rep.fair_notes
    );
    assert!(
        !gloves_rep.fair_notes.iter().any(|n| n.contains("Quality")),
        "Corrupted item must NOT get Quality modification, got: {:?}",
        gloves_rep.fair_notes
    );

    // (d2) grade_delta monotonicity: severe survival trade-off (effDps >= 4, effEhp <= -25) with
    // -8 < composite <= -4 MUST grade DOWNGRADE, never inverting up to SIDEGRADE as EHP worsens!
    let mut mono_in = base_in.clone();
    mono_in.equipped_gear.insert(
        "Body Armour".to_string(),
        "Item Class: Body Armours\nRarity: Rare\nBastion Coat\nWaxed Jacket\n--------\nRequires: Level 11, 12 Dex, 12 Int\n--------\nItem Level: 35\n--------\n+360 to maximum Life\n+35% to all Elemental Resistances".to_string(),
    );
    mono_in.equipped_gear.insert(
        "Ring 2".to_string(),
        "Item Class: Rings\nRarity: Rare\nCap Ring\nSapphire Ring\n--------\nItem Level: 35\n--------\n+25% to Cold Resistance\n--------\n+40% to Cold Resistance\n+40% to Lightning Resistance".to_string(),
    );
    handle
        .sync_character(mono_in, true, Duration::from_secs(15))
        .expect("monotonicity baseline sync must succeed");

    let verdict_rank = |v: &str| -> i32 {
        match v {
            "UPGRADE" => 5,
            "DPS_UPGRADE" | "SURVIVAL_UPGRADE" | "ACTIVE_BUFF" => 4,
            "SIDEGRADE" | "UTILITY" => 3,
            "DOWNGRADE" => 2,
            "BLOCKED" => 1,
            _ => 0,
        }
    };
    let mut prev_score: Option<f64> = None;
    let mut prev_rank: Option<i32> = None;
    let mut hit_severe_downgrade_band = false;
    for life_roll in [160_i32, 120, 90, 75, 60, 40, 0] {
        let life_line = if life_roll > 0 {
            format!("+{} to maximum Life\n", life_roll)
        } else {
            String::new()
        };
        let cand_body = format!(
            "Item Class: Body Armours\nRarity: Rare\nGlass Coat {}\nWaxed Jacket\n--------\nRequires: Level 11, 12 Dex, 12 Int\n--------\nItem Level: 35\n--------\n{}+35% to all Elemental Resistances\n26% increased Attack Speed",
            life_roll, life_line
        );
        let cmp = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: cand_body,
                    slot_name: Some("Body Armour".to_string()),
                    simulate_fair_sockets: false,
                },
                Duration::from_secs(10),
            )
            .expect("monotonicity ladder compare must succeed");
        let d = cmp.best.as_ref().expect("ladder delta");
        let rank = verdict_rank(&d.verdict);
        if let (Some(ps), Some(pr)) = (prev_score, prev_rank) {
            assert!(
                d.composite_score <= ps + 0.05,
                "Composite score must decrease monotonically as Life drops (prev={ps}, cur={})",
                d.composite_score
            );
            assert!(
                rank <= pr,
                "grade_delta MUST be monotonic (no DOWNGRADE -> SIDEGRADE inversion!): life={life_roll} verdict={} (rank {rank}) after prev rank {pr}, score={:.2}, dps={:+.2}%, ehp={:+.2}%",
                d.verdict,
                d.composite_score,
                d.clear_dps_pct,
                d.ehp_pct
            );
        }
        if d.composite_score <= -4.0 && !d.has_level_blocker && !d.has_attr_blocker {
            assert_eq!(
                d.verdict, "DOWNGRADE",
                "Composite <= -4.0 must be DOWNGRADE (got {} at score={:.2}, dps={:+.2}%, ehp={:+.2}%)",
                d.verdict, d.composite_score, d.clear_dps_pct, d.ehp_pct
            );
        }
        if d.clear_dps_pct >= 4.0 && d.ehp_pct <= -25.0 && d.composite_score <= -4.0 {
            hit_severe_downgrade_band = true;
        }
        prev_score = Some(d.composite_score);
        prev_rank = Some(rank);
    }
    assert!(
        hit_severe_downgrade_band,
        "Monotonicity ladder should exercise the severe survival trade-off DOWNGRADE band (effDps >= 4, effEhp <= -25, composite <= -4)"
    );

    handle.shutdown();
}
