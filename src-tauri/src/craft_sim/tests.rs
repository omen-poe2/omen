use super::*;
use crate::pob_engine::{
    PoBEngineHandle, PobCraftParseRequest, PobCraftPoolRequest, PobItemCompareRequest,
};
use std::time::Duration;

#[test]
fn v900_craft_studio_catalog_emulator_calculator_simulator_and_recombinator_e2e() {
    let handle = PoBEngineHandle::spawn(None);
    handle
        .wait_until_ready(Duration::from_secs(30))
        .expect("PoB2 worker boot for Craft Studio tests");

    // 1. Catalog + Lua <-> Rust DTO strict deny_unknown_fields check
    let catalog = handle
        .get_craft_base_catalog(Duration::from_secs(10))
        .expect("get_craft_base_catalog must deserialize cleanly with deny_unknown_fields");
    assert!(catalog.ok);
    assert!(
        catalog.bases.len() >= 250,
        "Expected >= 250 craftable PoE 2 1.0.1.1 bases, got {}",
        catalog.bases.len()
    );
    assert!(
        catalog.weight_count >= 1000,
        "Expected >= 1000 empirical weights loaded, got {}",
        catalog.weight_count
    );
    assert!(!catalog.essences.is_empty(), "Essences catalog must be populated");

    let xbow_base = catalog
        .bases
        .iter()
        .find(|b| b.name == "Desolate Crossbow" || b.name == "Alloy Crossbow")
        .expect("Crossbow base must exist in catalog")
        .clone();

    // 2. Mod Pool with empirical Schema v2 weights
    let pool = handle
        .get_craft_mod_pool(
            PobCraftPoolRequest {
                base_name: xbow_base.name.clone(),
                item_level: 82,
                include_pob_impact: false,
                slot_name: None,
            },
            Duration::from_secs(15),
        )
        .expect("get_craft_mod_pool must deserialize cleanly");
    assert!(pool.ok);
    assert_eq!(pool.weight_mode, "weighted");
    assert!(!pool.groups.is_empty());
    assert!(!pool.essences.is_empty());
    assert!(!pool.augments.is_empty());

    let prices = CraftPriceTable {
        divine_ex: 150.0,
        ..Default::default()
    };

    // 3. Deterministic Emulator Transitions: Normal -> Magic -> Regal -> Exalt -> Desecrate -> Unveil -> Whittling -> Fracture -> Sanctify
    let mut rng = FastRng::from_seed(42);
    let mut item = CraftItemState::from_base(&xbow_base, 82, pool.max_prefixes, pool.max_suffixes);
    assert_eq!(item.rarity, "NORMAL");

    let o1 = apply_craft_action(&item, "perfect_transmute", &[], None, false, Some(&xbow_base), &pool, &prices, &mut rng);
    assert!(o1.ok && o1.item.rarity == "MAGIC" && o1.item.affixes.len() == 1);
    assert!(o1.item.affixes[0].level >= 70, "Perfect Transmute must enforce min iLvl 70");
    item = o1.item;

    let o2 = apply_craft_action(&item, "augment", &[], None, false, Some(&xbow_base), &pool, &prices, &mut rng);
    assert!(o2.ok && o2.item.affixes.len() == 2);
    item = o2.item;

    let o3 = apply_craft_action(&item, "greater_regal", &["Omen of Sinistral Coronation".to_string()], None, false, Some(&xbow_base), &pool, &prices, &mut rng);
    assert!(o3.ok && o3.item.rarity == "RARE" && o3.item.affixes.len() == 3);
    assert_eq!(o3.item.affixes.last().unwrap().kind, "Prefix", "Sinistral Coronation must force Prefix");
    item = o3.item;

    // Desecrate + Abyssal Echoes reroll + Unveil pick
    let o4 = apply_craft_action(&item, "preserved_bone", &["Omen of Abyssal Echoes".to_string()], None, false, Some(&xbow_base), &pool, &prices, &mut rng);
    assert!(o4.ok && o4.item.pending_unveil.is_some());
    assert!(!o4.item.pending_unveil.as_ref().unwrap().rerolled, "Abyssal Echoes must unlock 1 reroll");
    let o4_reroll = apply_unveil_choice(&o4.item, None, true, Some(&xbow_base), &pool, &prices, &mut rng);
    assert!(o4_reroll.ok && o4_reroll.item.pending_unveil.as_ref().unwrap().rerolled);
    let o4_pick = apply_unveil_choice(&o4_reroll.item, Some(0), false, Some(&xbow_base), &pool, &prices, &mut rng);
    assert!(o4_pick.ok && o4_pick.item.pending_unveil.is_none() && o4_pick.item.affixes.len() == 4);
    assert!(o4_pick.item.affixes.last().unwrap().desecrated);
    item = o4_pick.item;

    // Omen of Light + Annul must strip ONLY the Desecrated mod
    let o_light = apply_craft_action(&item, "annul", &["Omen of Light".to_string()], None, false, Some(&xbow_base), &pool, &prices, &mut rng);
    assert!(o_light.ok && o_light.item.affixes.len() == 3 && !o_light.item.has_desecrated());

    // Round-trip `to_poe2_item_text` into PoB2's Item.lua parser AND `parse_craft_item`!
    let emitted = item.to_poe2_item_text(Some(&xbow_base), true);
    let parsed_back = handle
        .parse_craft_item(PobCraftParseRequest { raw_text: emitted.clone() }, Duration::from_secs(10))
        .expect("parse_craft_item round-trip");
    assert!(parsed_back.ok, "Round-trip parse failed: {:?}", parsed_back.error);
    assert_eq!(parsed_back.base_name, xbow_base.name);
    assert_eq!(parsed_back.rarity, "RARE");
    assert!(parsed_back.affixes.len() >= 3);

    // Verify PoB2 live comparison parses emitted item cleanly
    let cmp = handle
        .compare_item(
            PobItemCompareRequest {
                raw_text: item.to_poe2_item_text(Some(&xbow_base), false),
                slot_name: Some("Weapon 1".to_string()),
                simulate_fair_sockets: false,
            },
            Duration::from_secs(10),
        )
        .expect("PoB2 compare_item on emitted Craft Studio text");
    assert!(cmp.error.is_none(), "Compare error: {:?}", cmp.error);

    // 4. Phase 2 Goal Calculator: Exact DP vs Emulate-Until-Hit on Normal base for LocalPhysicalDamagePercent
    let phys_group = pool
        .groups
        .iter()
        .find(|g| g.pool == "normal" && g.group.contains("PhysicalDamagePercent"))
        .expect("Crossbow must have LocalPhysicalDamagePercent group");
    let fresh = CraftItemState::from_base(&xbow_base, 82, pool.max_prefixes, pool.max_suffixes);
    let calc_res = run_goal_calculator(
        &CraftCalculateRequest {
            item: fresh.clone(),
            goal: CraftGoalSpec {
                groups: vec![CraftGoalGroup {
                    op: "and".to_string(),
                    min_matches: None,
                    conditions: vec![CraftGoalCondition {
                        cond_type: "mod_group".to_string(),
                        group: phys_group.group.clone(),
                        max_tier_rank: Some(4),
                        ..Default::default()
                    }],
                }],
            },
            omens: vec![],
            action: None,
            param: None,
            emulate_outcome: true,
            seed: Some(777),
        },
        Some(&xbow_base),
        &pool,
        &prices,
    );
    assert!(calc_res.ok && !calc_res.methods.is_empty());
    let transmute_row = calc_res
        .methods
        .iter()
        .find(|m| m.action == "transmute")
        .expect("Transmute row must appear for Normal base");
    assert_eq!(transmute_row.solver_mode, "exact_dp");
    assert!(transmute_row.hit_prob_pct > 0.0 && transmute_row.confidence.len() == 5);
    assert!(calc_res.emulated.is_some() && calc_res.emulated_tries >= 1);

    // 5. Phase 3 Multi-Core Simulator (2,000 runs + Debug Trace + Rule 10 Markdown)
    let recipe = CraftRecipeSpec {
        name: "Phys Crossbow Starter".to_string(),
        base_name: xbow_base.name.clone(),
        item_level: 82,
        base_cost_ex: 1.0,
        start_item: None,
        steps: vec![
            CraftSimStep {
                id: "s1".to_string(),
                label: "Transmute for %Phys".to_string(),
                action: "greater_transmute".to_string(),
                omens: vec![],
                param: None,
                unveil_strategy: "goal_first".to_string(),
                routes: vec![CraftSimRoute {
                    label: "Hit %Phys".to_string(),
                    goal: CraftGoalSpec {
                        groups: vec![CraftGoalGroup {
                            op: "and".to_string(),
                            min_matches: None,
                            conditions: vec![CraftGoalCondition {
                                cond_type: "mod_group".to_string(),
                                group: phys_group.group.clone(),
                                ..Default::default()
                            }],
                        }],
                    },
                    next_step_id: "s2".to_string(),
                }],
                fallback_next: "RESTART".to_string(),
                max_loops: 10,
                notes: String::new(),
            },
            CraftSimStep {
                id: "s2".to_string(),
                label: "Augment + Regal Finish".to_string(),
                action: "regal".to_string(),
                omens: vec![],
                param: None,
                unveil_strategy: "goal_first".to_string(),
                routes: vec![],
                fallback_next: "SUCCESS".to_string(),
                max_loops: 5,
                notes: String::new(),
            },
        ],
        max_steps_per_trial: 200,
    };

    let sim = run_craft_simulation(
        &CraftSimulateRequest {
            recipe: recipe.clone(),
            trials: 2000,
            debug_single_trial: false,
            seed: Some(999),
        },
        Some(&xbow_base),
        &pool,
        &prices,
    );
    assert!(sim.ok && sim.trials_run == 2000 && sim.successes > 1500);
    assert!(sim.p50_cost_ex > 0.0 && sim.p90_cost_ex >= sim.p50_cost_ex);
    assert!(!sim.shopping_list.is_empty());
    assert!(!sim.funnel.is_empty());
    assert!(sim.rule10_markdown.contains("Rule 10"));

    let dbg = run_craft_simulation(
        &CraftSimulateRequest {
            recipe,
            trials: 1,
            debug_single_trial: true,
            seed: Some(999),
        },
        Some(&xbow_base),
        &pool,
        &prices,
    );
    assert!(dbg.ok && !dbg.debug_trace.is_empty());

    // 6. Phase 4 Recombinator Lab
    let mut item_a = fresh.clone();
    let mut item_b = fresh.clone();
    item_a.rarity = "RARE".to_string();
    item_b.rarity = "RARE".to_string();
    let t1_phys = phys_group.tiers.last().unwrap();
    let mut af_a = CraftAffix::from_tier(t1_phys, &phys_group.kind, "normal", vec![170.0]);
    af_a.group = phys_group.group.clone();
    item_a.affixes.push(af_a.clone());

    let suf_grp = pool
        .groups
        .iter()
        .find(|g| g.pool == "normal" && g.kind == "Suffix")
        .unwrap();
    let t_suf = suf_grp.tiers.last().unwrap();
    let mut af_b = CraftAffix::from_tier(t_suf, "Suffix", "normal", vec![20.0]);
    af_b.group = suf_grp.group.clone();
    item_b.affixes.push(af_b.clone());

    let recomb = evaluate_recombinator(
        &CraftRecombineRequest {
            item_a,
            item_b,
            selected_mod_ids_a: vec![af_a.mod_id],
            selected_mod_ids_b: vec![af_b.mod_id],
            use_lucky_omen: true,
            base_a_cost_ex: 50.0,
            base_b_cost_ex: 50.0,
        },
        &pool,
        &prices,
    );
    assert!(recomb.ok);
    assert!(recomb.lucky_success_pct > recomb.raw_success_pct);
    assert!((recomb.effective_success_pct - recomb.lucky_success_pct).abs() < 0.01);
    assert!(!recomb.warnings.is_empty(), "Low-weight T1 Phys mod should trigger T1 Base-Trap warning");

    handle.shutdown();
}
