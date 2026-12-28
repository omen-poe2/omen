//! Omen Craft Studio (v9.0) — Native Compiled Rust PoE 2 `1.0.1.1` Craft Engine
//!
//! Architecture:
//! - Zero Monte Carlo in LuaJIT: all item state transitions, 9-category currency/omen emulation,
//!   analytical + stratified Goal Calculator, multi-core Rust Simulator (`std::thread::scope`),
//!   and Recombinator odds run natively in compiled Rust against cached PoB2 mod pools &
//!   Schema v2 empirical spawn weights.
//! - 100% offline & deterministic when seeded.

pub mod actions;
pub mod calculator;
pub mod item_state;
pub mod recombinator;
pub mod simulator;

use crate::state::write_file_atomic;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

pub use actions::*;
pub use calculator::*;
pub use item_state::*;
pub use recombinator::*;
pub use simulator::*;

/// Fast deterministic SplitMix64 + XorShift64* PRNG (zero external crate dependencies).
#[derive(Debug, Clone)]
pub struct FastRng {
    state: u64,
}

impl FastRng {
    pub fn from_seed(seed: u64) -> Self {
        let mut x = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^= x >> 31;
        if x == 0 {
            x = 0xDEAD_BEEF_CAFE_BABEu64;
        }
        Self { state: x }
    }

    pub fn from_entropy() -> Self {
        let mut buf = [0u8; 8];
        if getrandom::getrandom(&mut buf).is_ok() {
            Self::from_seed(u64::from_le_bytes(buf))
        } else {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0x1234_5678_9ABC_DEF0);
            Self::from_seed(now)
        }
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Uniform float in `[0.0, 1.0)`.
    #[inline]
    pub fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
    }

    /// Uniform integer in `[0, bound)`. Returns 0 if `bound == 0`.
    #[inline]
    pub fn gen_range_usize(&mut self, bound: usize) -> usize {
        if bound <= 1 {
            return 0;
        }
        (self.next_u64() % (bound as u64)) as usize
    }

    /// Uniform integer in `[lo, hi]` inclusive.
    #[inline]
    pub fn gen_range_i64(&mut self, lo: i64, hi: i64) -> i64 {
        if hi <= lo {
            return lo;
        }
        let span = (hi - lo) as u64 + 1;
        lo + (self.next_u64() % span) as i64
    }

    /// Uniform float rolled to integer if both bounds are integral, else 2-decimal precision.
    #[inline]
    pub fn roll_range(&mut self, lo: f64, hi: f64) -> f64 {
        let (a, b) = if lo <= hi { (lo, hi) } else { (hi, lo) };
        if (b - a).abs() < 1e-6 {
            return a;
        }
        let is_int = (a.fract().abs() < 1e-6) && (b.fract().abs() < 1e-6);
        if is_int {
            self.gen_range_i64(a.round() as i64, b.round() as i64) as f64
        } else {
            let v = a + self.next_f64() * (b - a);
            (v * 100.0).round() / 100.0
        }
    }

    /// Pick index by positive floating-point weights. Returns `None` if empty or total <= 0.
    pub fn weighted_index<T>(&mut self, items: &[T], weight_fn: impl Fn(&T) -> f64) -> Option<usize> {
        if items.is_empty() {
            return None;
        }
        let mut total = 0.0;
        for it in items {
            let w = weight_fn(it);
            if w > 0.0 && w.is_finite() {
                total += w;
            }
        }
        if total <= 0.0 {
            return None;
        }
        let mut target = self.next_f64() * total;
        let mut last_valid = None;
        for (idx, it) in items.iter().enumerate() {
            let w = weight_fn(it);
            if w > 0.0 && w.is_finite() {
                last_valid = Some(idx);
                if target < w {
                    return Some(idx);
                }
                target -= w;
            }
        }
        last_valid
    }
}

/// Currency cost map (lowercase canonical name -> Exalted Orb unit price + Divine rate).
#[derive(Debug, Clone, Default)]
pub struct CraftPriceTable {
    pub divine_ex: f64,
    pub prices_ex: HashMap<String, f64>,
}

impl CraftPriceTable {
    pub fn lookup_ex(&self, name: &str) -> f64 {
        let key = name.trim().to_lowercase();
        if key == "exalted orb" {
            return 1.0;
        }
        if key == "divine orb" {
            return if self.divine_ex > 0.0 { self.divine_ex } else { 300.0 };
        }
        if let Some(&v) = self.prices_ex.get(&key) {
            if v > 0.0 && v.is_finite() {
                return v;
            }
        }
        // Fallback conservative defaults when live cache has not loaded yet
        match key.as_str() {
            "orb of transmutation" | "orb of augmentation" => 0.05,
            "greater orb of transmutation" | "greater orb of augmentation" => 0.35,
            "perfect orb of transmutation" | "perfect orb of augmentation" => 2.0,
            "regal orb" | "orb of alchemy" => 0.25,
            "greater regal orb" => 1.5,
            "perfect regal orb" => 6.0,
            "greater exalted orb" => 4.0,
            "perfect exalted orb" => 18.0,
            "chaos orb" => 4.0,
            "greater chaos orb" => 15.0,
            "perfect chaos orb" => 55.0,
            "orb of annulment" => 6.0,
            "vaal orb" | "artificer's orb" => 0.5,
            "fracturing orb" => 180.0,
            "architect's orb" => 45.0,
            "hinekora's lock" => 900.0,
            s if s.starts_with("omen of ") => 18.0,
            s if s.ends_with(" saga") => 22.0,
            s if s.contains("ancient ") && (s.contains("bone") || s.contains("rib")) => 25.0,
            s if s.contains("preserved ") => 5.0,
            s if s.contains("gnawed ") => 1.0,
            s if s.contains("perfect essence") => 14.0,
            s if s.contains("greater essence") => 3.5,
            s if s.contains("lesser essence") => 0.3,
            s if s.contains("essence of") => 1.5,
            s if s.contains("bloodvial") => 12.0,
            s if s.contains("flux") => 8.0,
            s if s.contains("sanguar") => 15.0,
            s if s.contains("forgemark") => 10.0,
            _ => 1.0,
        }
    }

    pub fn sum_cost_ex(&self, names: &[String]) -> f64 {
        let mut total = 0.0;
        for n in names {
            total += self.lookup_ex(n);
        }
        (total * 100.0).round() / 100.0
    }

    pub fn to_div(&self, ex: f64) -> f64 {
        let div = if self.divine_ex > 0.0 { self.divine_ex } else { 300.0 };
        ((ex / div) * 100.0).round() / 100.0
    }
}

/// Persistent local Craft Stash entry (`%APPDATA%\Omen\craft_stash.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CraftStashEntry {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub notes: String,
    pub saved_at: String,
    pub item: CraftItemState,
    #[serde(default)]
    pub raw_text: String,
    #[serde(default)]
    pub local_stats: CraftLocalStats,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftStashFile {
    #[serde(default = "default_stash_schema")]
    pub schema_version: u32,
    #[serde(default)]
    pub items: Vec<CraftStashEntry>,
}

fn default_stash_schema() -> u32 {
    1
}

pub fn load_craft_stash(path: &Path) -> CraftStashFile {
    let Ok(bytes) = std::fs::read(path) else {
        return CraftStashFile::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

pub fn save_craft_stash(path: &Path, stash: &CraftStashFile) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(stash).map_err(|e| format!("serialize craft stash: {e}"))?;
    write_file_atomic(path, &bytes).map_err(|e| format!("write craft stash: {e}"))
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod forensic_math_tests {
    use super::*;
    use crate::pob_engine::{
        CraftBaseEntry, CraftModRange, CraftStudioEssenceMod, CraftStudioModGroup,
        CraftStudioModPool, CraftStudioModTier, PobCraftParsedItem,
    };

    fn make_tier(
        mod_id: &str,
        text: &str,
        ranges: Vec<CraftModRange>,
        level: u32,
        weight: f64,
    ) -> CraftStudioModTier {
        CraftStudioModTier {
            mod_id: mod_id.to_string(),
            affix: mod_id.to_string(),
            text: text.to_string(),
            lines: vec![text.to_string()],
            ranges,
            level,
            tier_rank: 1,
            total_tiers: 1,
            weight,
            ..Default::default()
        }
    }

    fn make_group(
        group: &str,
        kind: &str,
        pool: &str,
        lord_tag: Option<&str>,
        tiers: Vec<CraftStudioModTier>,
    ) -> CraftStudioModGroup {
        let gw: f64 = tiers.iter().map(|t| t.weight).sum();
        CraftStudioModGroup {
            group: group.to_string(),
            kind: kind.to_string(),
            pool: pool.to_string(),
            label: group.to_string(),
            group_weight: gw,
            lord_tag: lord_tag.map(|s| s.to_string()),
            tiers,
            ..Default::default()
        }
    }

    #[test]
    fn imported_magic_regal_and_asymmetric_ring_caps() {
        // 1. Imported Magic Ruby Ring with true Rare caps (3P/3S)
        let parsed_magic = PobCraftParsedItem {
            ok: true,
            name: "Ruby Ring".to_string(),
            base_name: "Ruby Ring".to_string(),
            item_type: "Ring".to_string(),
            rarity: "MAGIC".to_string(),
            item_level: 82,
            max_prefixes: 3,
            max_suffixes: 3,
            ..Default::default()
        };
        let mut ring = CraftItemState::from_parsed(&parsed_magic, None);
        assert_eq!(ring.effective_limits(), (1, 1));

        let pool = CraftStudioModPool {
            ok: true,
            base_name: "Ruby Ring".to_string(),
            item_type: "Ring".to_string(),
            item_level: 82,
            max_prefixes: 3,
            max_suffixes: 3,
            groups: vec![
                make_group(
                    "Life",
                    "Prefix",
                    "normal",
                    None,
                    vec![make_tier(
                        "Life1",
                        "+(50-60) to maximum Life",
                        vec![CraftModRange { lo: 50.0, hi: 60.0 }],
                        10,
                        1000.0,
                    )],
                ),
                make_group(
                    "Mana",
                    "Prefix",
                    "normal",
                    None,
                    vec![make_tier(
                        "Mana1",
                        "+(40-50) to maximum Mana",
                        vec![CraftModRange { lo: 40.0, hi: 50.0 }],
                        10,
                        1000.0,
                    )],
                ),
                make_group(
                    "FireRes",
                    "Suffix",
                    "normal",
                    None,
                    vec![make_tier(
                        "FireRes1",
                        "+(20-30)% to Fire Resistance",
                        vec![CraftModRange { lo: 20.0, hi: 30.0 }],
                        10,
                        1000.0,
                    )],
                ),
                make_group(
                    "ColdRes",
                    "Suffix",
                    "normal",
                    None,
                    vec![make_tier(
                        "ColdRes1",
                        "+(20-30)% to Cold Resistance",
                        vec![CraftModRange { lo: 20.0, hi: 30.0 }],
                        10,
                        1000.0,
                    )],
                ),
            ],
            ..Default::default()
        };
        let prices = CraftPriceTable::default();
        let mut rng = FastRng::from_seed(101);

        // Augment twice (1P + 1S) fills Magic caps (1, 1)
        let a1 = apply_craft_action(&ring, "augment", &[], None, false, None, &pool, &prices, &mut rng);
        assert!(a1.ok);
        let a2 = apply_craft_action(&a1.item, "augment", &[], None, false, None, &pool, &prices, &mut rng);
        assert!(a2.ok && a2.item.affixes.len() == 2);
        // Regal upgrades to Rare and unlocks full 3P/3S caps (NOT locked at 1P/1S!)
        let r1 = apply_craft_action(&a2.item, "regal", &[], None, false, None, &pool, &prices, &mut rng);
        assert!(r1.ok, "Regal failed: {:?}", r1.error);
        assert_eq!(r1.item.rarity, "RARE");
        assert_eq!(r1.item.effective_limits(), (3, 3));
        assert_eq!(r1.item.affixes.len(), 3);
        let e1 = apply_craft_action(&r1.item, "exalt", &[], None, false, None, &pool, &prices, &mut rng);
        assert!(e1.ok && e1.item.affixes.len() == 4);

        // 2. Asymmetric Dusk / Gloam / Penumbra / Tenebrous Rings + Jewel
        let cases = [
            ("Ring", 4u32, 2u32, (2usize, 0usize), (4usize, 2usize)), // Dusk Ring
            ("Ring", 2, 4, (0, 2), (2, 4)),                         // Gloam Ring
            ("Ring", 5, 1, (3, 0), (5, 1)),                         // Penumbra Ring
            ("Ring", 1, 5, (0, 3), (1, 5)),                         // Tenebrous Ring
            ("Jewel", 2, 2, (1, 1), (2, 2)),                        // Normal Jewel
        ];
        for (it_type, rp, rs, exp_magic, exp_rare) in cases {
            let p = PobCraftParsedItem {
                ok: true,
                item_type: it_type.to_string(),
                rarity: "MAGIC".to_string(),
                item_level: 82,
                max_prefixes: rp,
                max_suffixes: rs,
                ..Default::default()
            };
            ring = CraftItemState::from_parsed(&p, None);
            assert_eq!(ring.effective_limits(), exp_magic, "Magic caps for {} ({}/{})", it_type, rp, rs);
            ring.rarity = "RARE".to_string();
            assert_eq!(ring.effective_limits(), exp_rare, "Rare caps for {} ({}/{})", it_type, rp, rs);
        }

        // 3. Zero-side parsed cap is preserved without .max(1)
        let zero_parsed = PobCraftParsedItem {
            ok: true,
            item_type: "Ring".to_string(),
            rarity: "RARE".to_string(),
            item_level: 82,
            max_prefixes: 0,
            max_suffixes: 4,
            ..Default::default()
        };
        let zero_item = CraftItemState::from_parsed(&zero_parsed, None);
        assert_eq!(zero_item.max_prefixes, 0);
        assert_eq!(zero_item.effective_limits(), (0, 4));
    }

    #[test]
    fn perfect_essence_never_violates_prefix_suffix_caps() {
        let mut item = CraftItemState {
            base_name: "Test Ring".to_string(),
            item_type: "Ring".to_string(),
            rarity: "RARE".to_string(),
            item_level: 82,
            max_prefixes: 3,
            max_suffixes: 3,
            ..Default::default()
        };
        for i in 1..=3 {
            item.affixes.push(CraftAffix {
                mod_id: format!("P{}", i),
                kind: "Prefix".to_string(),
                group: format!("GrpP{}", i),
                level: 50,
                template_lines: vec!["+10 to maximum Life".to_string()],
                values: vec![10.0],
                sanctified_mult: 1.0,
                ..Default::default()
            });
        }
        for i in 1..=2 {
            item.affixes.push(CraftAffix {
                mod_id: format!("S{}", i),
                kind: "Suffix".to_string(),
                group: format!("GrpS{}", i),
                level: 50,
                template_lines: vec!["+10% to Fire Resistance".to_string()],
                values: vec![10.0],
                sanctified_mult: 1.0,
                ..Default::default()
            });
        }

        let pool = CraftStudioModPool {
            ok: true,
            max_prefixes: 3,
            max_suffixes: 3,
            essences: vec![
                CraftStudioEssenceMod {
                    essence_name: "Perfect Essence of Life".to_string(),
                    mod_id: "EssLife".to_string(),
                    kind: "Prefix".to_string(),
                    group: "GrpEssLife".to_string(),
                    level: 75,
                    lines: vec!["+(80-90) to maximum Life".to_string()],
                    text: "+(80-90) to maximum Life".to_string(),
                    ranges: vec![CraftModRange { lo: 80.0, hi: 90.0 }],
                    ..Default::default()
                },
                CraftStudioEssenceMod {
                    essence_name: "Perfect Essence of Conflict".to_string(),
                    mod_id: "EssConflict".to_string(),
                    kind: "Prefix".to_string(),
                    group: "GrpP1".to_string(),
                    level: 75,
                    lines: vec!["+(80-90) to maximum Mana".to_string()],
                    text: "+(80-90) to maximum Mana".to_string(),
                    ranges: vec![CraftModRange { lo: 80.0, hi: 90.0 }],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let prices = CraftPriceTable::default();

        // 1. 200 seeds on 3P/2S item with Prefix Perfect Essence: MUST always remove a Prefix (stay 3P/2S, never 4P/1S!)
        for seed in 1..=200u64 {
            let mut rng = FastRng::from_seed(seed);
            let out = apply_craft_action(
                &item,
                "essence",
                &[],
                Some("Perfect Essence of Life"),
                false,
                None,
                &pool,
                &prices,
                &mut rng,
            );
            assert!(out.ok, "Seed {} unexpectedly failed: {:?}", seed, out.error);
            assert_eq!(out.item.prefix_count(), 3, "Must never exceed 3 Prefixes");
            assert_eq!(out.item.suffix_count(), 2, "Must not remove a Suffix when Prefixes are full");
        }

        // 2. Dextral Crystallisation (remove Suffix) + Prefix Essence on full-Prefix 3P/2S -> MUST reject!
        let mut rng = FastRng::from_seed(7);
        let bad_omen = apply_craft_action(
            &item,
            "essence",
            &["Omen of Dextral Crystallisation".to_string()],
            Some("Perfect Essence of Life"),
            false,
            None,
            &pool,
            &prices,
            &mut rng,
        );
        assert!(!bad_omen.ok, "Incompatible Dextral Crystallisation on 3P/2S Prefix Essence must fail");

        // 3. Same modGroup already on item -> MUST reject BEFORE removing any mod
        let conflict = apply_craft_action(
            &item,
            "essence",
            &[],
            Some("Perfect Essence of Conflict"),
            false,
            None,
            &pool,
            &prices,
            &mut rng,
        );
        assert!(!conflict.ok);
        assert_eq!(conflict.item.affixes.len(), 5);

        // 4. All 3 Prefixes fractured -> MUST reject!
        let mut all_p_frac = item.clone();
        for af in &mut all_p_frac.affixes {
            if af.kind == "Prefix" {
                af.fractured = true;
            }
        }
        let blocked = apply_craft_action(
            &all_p_frac,
            "essence",
            &[],
            Some("Perfect Essence of Life"),
            false,
            None,
            &pool,
            &prices,
            &mut rng,
        );
        assert!(!blocked.ok, "All-fractured full Prefix side must reject Prefix Perfect Essence");
    }

    #[test]
    fn calculator_exact_discrete_range_and_2d_independent_product() {
        // 1. Single integer range [10, 20] with min_value = 20 -> exact 1/11 = 9.09%
        let pool_1d = CraftStudioModPool {
            ok: true,
            base_name: "Test Ring".to_string(),
            item_type: "Ring".to_string(),
            item_level: 82,
            max_prefixes: 3,
            max_suffixes: 3,
            groups: vec![make_group(
                "Life",
                "Prefix",
                "normal",
                None,
                vec![make_tier(
                    "LifeT1",
                    "+(10-20) to maximum Life",
                    vec![CraftModRange { lo: 10.0, hi: 20.0 }],
                    10,
                    1000.0,
                )],
            )],
            ..Default::default()
        };
        let item = CraftItemState {
            base_name: "Test Ring".to_string(),
            item_type: "Ring".to_string(),
            rarity: "NORMAL".to_string(),
            item_level: 82,
            max_prefixes: 3,
            max_suffixes: 3,
            ..Default::default()
        };
        let prices = CraftPriceTable::default();
        let res = run_goal_calculator(
            &CraftCalculateRequest {
                item: item.clone(),
                goal: CraftGoalSpec {
                    groups: vec![CraftGoalGroup {
                        op: "and".to_string(),
                        min_matches: None,
                        conditions: vec![CraftGoalCondition {
                            cond_type: "mod_group".to_string(),
                            group: "Life".to_string(),
                            min_value: Some(20.0),
                            ..Default::default()
                        }],
                    }],
                },
                omens: vec![],
                action: Some("transmute".to_string()),
                param: None,
                emulate_outcome: false,
                seed: Some(42),
            },
            None,
            &pool_1d,
            &prices,
        );
        assert!(res.ok && res.methods.len() == 1);
        assert_eq!(res.methods[0].solver_mode, "exact_dp");
        assert!(
            (res.methods[0].hit_prob_pct - 9.09).abs() < 0.02,
            "Expected exact 1/11 = 9.09%, got {}%",
            res.methods[0].hit_prob_pct
        );

        // 2. Independent 2D product grid: Adds (10-12) to (20-22) Phys Damage on 1.0 APS base, pdps >= 16.5
        // Independent pairs (lo, hi) with lo + hi >= 33 are {(11,22), (12,21), (12,22)} = 3/9 = 33.33%
        let base_wep = CraftBaseEntry {
            name: "Test Sword".to_string(),
            item_type: "One Hand Sword".to_string(),
            phys_min: 0.0,
            phys_max: 0.0,
            attack_rate: 1.0,
            ..Default::default()
        };
        let pool_2d = CraftStudioModPool {
            ok: true,
            base_name: "Test Sword".to_string(),
            item_type: "One Hand Sword".to_string(),
            item_level: 82,
            max_prefixes: 3,
            max_suffixes: 3,
            groups: vec![make_group(
                "FlatPhys",
                "Prefix",
                "normal",
                None,
                vec![make_tier(
                    "FlatPhysT1",
                    "Adds (10-12) to (20-22) Physical Damage",
                    vec![
                        CraftModRange { lo: 10.0, hi: 12.0 },
                        CraftModRange { lo: 20.0, hi: 22.0 },
                    ],
                    10,
                    1000.0,
                )],
            )],
            ..Default::default()
        };
        let wep_item = CraftItemState::from_base(&base_wep, 82, 3, 3);
        let res2d = run_goal_calculator(
            &CraftCalculateRequest {
                item: wep_item,
                goal: CraftGoalSpec {
                    groups: vec![CraftGoalGroup {
                        op: "and".to_string(),
                        min_matches: None,
                        conditions: vec![CraftGoalCondition {
                            cond_type: "pseudo".to_string(),
                            metric: "pdps".to_string(),
                            min_value: Some(16.5),
                            ..Default::default()
                        }],
                    }],
                },
                omens: vec![],
                action: Some("transmute".to_string()),
                param: None,
                emulate_outcome: false,
                seed: Some(42),
            },
            Some(&base_wep),
            &pool_2d,
            &prices,
        );
        assert!(res2d.ok && res2d.methods.len() == 1);
        assert!(
            (res2d.methods[0].hit_prob_pct - 33.33).abs() < 0.02,
            "Expected exact independent 2D 3/9 = 33.33%, got {}%",
            res2d.methods[0].hit_prob_pct
        );
    }

    #[test]
    fn simulator_renewal_mean_includes_failed_and_stopped_spend() {
        let pool = CraftStudioModPool {
            ok: true,
            base_name: "Test Ring".to_string(),
            item_type: "Ring".to_string(),
            item_level: 82,
            max_prefixes: 3,
            max_suffixes: 3,
            groups: vec![
                make_group(
                    "HitGrp",
                    "Prefix",
                    "normal",
                    None,
                    vec![make_tier(
                        "Hit1",
                        "+(50-60) to maximum Life",
                        vec![CraftModRange { lo: 50.0, hi: 60.0 }],
                        10,
                        1000.0,
                    )],
                ),
                make_group(
                    "MissGrp",
                    "Prefix",
                    "normal",
                    None,
                    vec![make_tier(
                        "Miss1",
                        "+(10-20) to maximum Mana",
                        vec![CraftModRange { lo: 10.0, hi: 20.0 }],
                        10,
                        1000.0,
                    )],
                ),
            ],
            ..Default::default()
        };
        let mut prices = CraftPriceTable {
            divine_ex: 300.0,
            prices_ex: HashMap::new(),
        };
        prices.prices_ex.insert("orb of transmutation".to_string(), 1.0);

        let recipe = CraftRecipeSpec {
            name: "Stop-on-miss Renewal Test".to_string(),
            base_name: "Test Ring".to_string(),
            item_level: 82,
            base_cost_ex: 10.0,
            start_item: None,
            steps: vec![CraftSimStep {
                id: "s1".to_string(),
                label: "Transmute".to_string(),
                action: "transmute".to_string(),
                omens: vec![],
                param: None,
                unveil_strategy: "goal_first".to_string(),
                routes: vec![CraftSimRoute {
                    label: "Hit".to_string(),
                    goal: CraftGoalSpec {
                        groups: vec![CraftGoalGroup {
                            op: "and".to_string(),
                            min_matches: None,
                            conditions: vec![CraftGoalCondition {
                                cond_type: "mod_group".to_string(),
                                group: "HitGrp".to_string(),
                                ..Default::default()
                            }],
                        }],
                    },
                    next_step_id: "SUCCESS".to_string(),
                }],
                fallback_next: "STOP".to_string(),
                max_loops: 5,
                notes: String::new(),
            }],
            max_steps_per_trial: 20,
        };

        let sim = run_craft_simulation(
            &CraftSimulateRequest {
                recipe,
                trials: 4000,
                debug_single_trial: false,
                seed: Some(12345),
            },
            None,
            &pool,
            &prices,
        );
        assert!(sim.ok);
        // 50% hit rate, 11 Ex per trial => unconditional renewal mean must be ~22 Ex (NOT 11 Ex!)
        assert!(
            sim.mean_cost_ex >= 20.0 && sim.mean_cost_ex <= 24.0,
            "Expected renewal mean ~22 Ex (including STOP spend), got {} Ex",
            sim.mean_cost_ex
        );
        assert!(
            sim.avg_bases_used >= 1.8 && sim.avg_bases_used <= 2.2,
            "Expected avg_bases_used ~2.0, got {}",
            sim.avg_bases_used
        );
        let trans_row = sim
            .shopping_list
            .iter()
            .find(|r| r.name == "Orb of Transmutation")
            .expect("Shopping list must include Orb of Transmutation");
        assert!(
            trans_row.avg_qty >= 1.8 && trans_row.avg_qty <= 2.2,
            "Expected shopping_list avg_qty ~2.0, got {}",
            trans_row.avg_qty
        );
        // Histogram final bin to_ex must equal max observed success cost (11.0)
        assert!(!sim.histogram.is_empty());
        assert!((sim.histogram.last().unwrap().to_ex - 11.0).abs() < 0.01);
    }

    #[test]
    fn recombinator_rejects_conflicts_locked_items_and_cap_overflow() {
        let pool_a = CraftStudioModPool {
            ok: true,
            base_name: "Ruby Ring".to_string(),
            max_prefixes: 3,
            max_suffixes: 3,
            groups: vec![
                make_group(
                    "Life",
                    "Prefix",
                    "normal",
                    None,
                    vec![make_tier("LifeA", "+80 to maximum Life", vec![], 70, 50.0)],
                ),
                make_group(
                    "Mana",
                    "Prefix",
                    "normal",
                    None,
                    vec![make_tier("ManaA", "+60 to maximum Mana", vec![], 60, 1000.0)],
                ),
                make_group(
                    "ES",
                    "Prefix",
                    "normal",
                    None,
                    vec![make_tier("ESA", "+40 to maximum Energy Shield", vec![], 60, 1000.0)],
                ),
            ],
            ..Default::default()
        };
        let pool_b = CraftStudioModPool {
            ok: true,
            base_name: "Gloam Ring".to_string(),
            max_prefixes: 2,
            max_suffixes: 4,
            groups: vec![make_group(
                "FireRes",
                "Suffix",
                "normal",
                None,
                vec![make_tier("FireResB", "+35% to Fire Resistance", vec![], 70, 40.0)],
            )],
            ..Default::default()
        };
        let prices = CraftPriceTable::default();

        let mk_affix = |id: &str, kind: &str, grp: &str| CraftAffix {
            mod_id: id.to_string(),
            kind: kind.to_string(),
            group: grp.to_string(),
            level: 70,
            template_lines: vec![id.to_string()],
            sanctified_mult: 1.0,
            ..Default::default()
        };

        let item_a = CraftItemState {
            base_name: "Ruby Ring".to_string(),
            rarity: "RARE".to_string(),
            item_level: 82,
            max_prefixes: 3,
            max_suffixes: 3,
            affixes: vec![
                mk_affix("LifeA", "Prefix", "Life"),
                mk_affix("ManaA", "Prefix", "Mana"),
                mk_affix("ESA", "Prefix", "ES"),
            ],
            ..Default::default()
        };
        let item_b = CraftItemState {
            base_name: "Gloam Ring".to_string(),
            rarity: "RARE".to_string(),
            item_level: 82,
            max_prefixes: 2,
            max_suffixes: 4,
            affixes: vec![
                mk_affix("LifeB", "Prefix", "Life"),
                mk_affix("FireResB", "Suffix", "FireRes"),
            ],
            ..Default::default()
        };

        // 1. Same modGroup conflict -> REJECT
        let r_conf = evaluate_recombinator(
            &CraftRecombineRequest {
                item_a: item_a.clone(),
                item_b: item_b.clone(),
                selected_mod_ids_a: vec!["LifeA".to_string()],
                selected_mod_ids_b: vec!["LifeB".to_string()],
                ..Default::default()
            },
            &pool_a,
            &prices,
        );
        assert!(!r_conf.ok && r_conf.raw_success_pct == 0.0 && r_conf.expected_cost_ex == 0.0);

        // 2. Corrupted item -> REJECT
        let mut corr_a = item_a.clone();
        corr_a.corrupted = true;
        let r_corr = evaluate_recombinator(
            &CraftRecombineRequest {
                item_a: corr_a,
                item_b: item_b.clone(),
                selected_mod_ids_a: vec!["LifeA".to_string()],
                selected_mod_ids_b: vec!["FireResB".to_string()],
                ..Default::default()
            },
            &pool_a,
            &prices,
        );
        assert!(!r_corr.ok && r_corr.raw_success_pct == 0.0 && r_corr.expected_cost_ex == 0.0);

        // 3. Prefix cap overflow against Item B's 2P cap -> REJECT
        let r_cap = evaluate_recombinator(
            &CraftRecombineRequest {
                item_a: item_a.clone(),
                item_b: item_b.clone(),
                selected_mod_ids_a: vec!["LifeA".to_string(), "ManaA".to_string(), "ESA".to_string()],
                selected_mod_ids_b: vec![],
                ..Default::default()
            },
            &pool_a,
            &prices,
        );
        assert!(!r_cap.ok && r_cap.raw_success_pct == 0.0 && r_cap.expected_cost_ex == 0.0);

        // 4. Dual pool lookup uses Item B's pool weight (40.0) instead of fallback 500.0
        let r_dual = evaluate_recombinator_with_pools(
            &CraftRecombineRequest {
                item_a,
                item_b,
                selected_mod_ids_a: vec!["LifeA".to_string()],
                selected_mod_ids_b: vec!["FireResB".to_string()],
                base_a_cost_ex: 10.0,
                base_b_cost_ex: 10.0,
                ..Default::default()
            },
            &pool_a,
            Some(&pool_b),
            &prices,
        );
        assert!(r_dual.ok);
        let b_mod = r_dual.mods.iter().find(|m| m.mod_id == "FireResB").unwrap();
        assert!((b_mod.weight - 40.0).abs() < 1e-6);
    }

    #[test]
    fn unveil_reroll_preserves_lord_and_level_and_dual_res_stats() {
        let pool = CraftStudioModPool {
            ok: true,
            base_name: "Ruby Ring".to_string(),
            item_type: "Ring".to_string(),
            item_level: 82,
            max_prefixes: 3,
            max_suffixes: 3,
            preserved_bone: "Preserved Collarbone".to_string(),
            ancient_bone: Some("Ancient Collarbone".to_string()),
            groups: vec![
                make_group(
                    "LordA1",
                    "Prefix",
                    "desecrated",
                    Some("Amanamu"),
                    vec![make_tier("LordA1_T1", "+(20-30) to maximum Life", vec![CraftModRange { lo: 20.0, hi: 30.0 }], 60, 500.0)],
                ),
                make_group(
                    "LordA2",
                    "Prefix",
                    "desecrated",
                    Some("Amanamu"),
                    vec![make_tier("LordA2_T1", "+(20-30) to maximum Mana", vec![CraftModRange { lo: 20.0, hi: 30.0 }], 65, 500.0)],
                ),
                make_group(
                    "LordA3",
                    "Prefix",
                    "desecrated",
                    Some("Amanamu"),
                    vec![make_tier("LordA3_T1", "+(10-15) to Armour", vec![CraftModRange { lo: 10.0, hi: 15.0 }], 70, 500.0)],
                ),
                make_group(
                    "LowNormal",
                    "Prefix",
                    "normal",
                    None,
                    vec![make_tier("LowNorm1", "+5 to maximum Life", vec![CraftModRange { lo: 5.0, hi: 5.0 }], 10, 5000.0)],
                ),
            ],
            ..Default::default()
        };
        let mut item = CraftItemState {
            base_name: "Two-Stone Ring".to_string(),
            item_type: "Ring".to_string(),
            rarity: "RARE".to_string(),
            item_level: 82,
            max_prefixes: 3,
            max_suffixes: 3,
            implicits: vec!["+15% to Fire and Cold Resistances".to_string()],
            affixes: vec![CraftAffix {
                mod_id: "DualChaos".to_string(),
                kind: "Suffix".to_string(),
                group: "DualChaos".to_string(),
                level: 60,
                template_lines: vec!["+14% to Fire and Chaos Resistances".to_string()],
                values: vec![14.0],
                sanctified_mult: 1.0,
                ..Default::default()
            }],
            ..Default::default()
        };
        let stats = compute_local_stats(&item, None);
        assert!((stats.total_ele_res - 44.0).abs() < 1e-6, "Expected 30 + 14 = 44 ele res, got {}", stats.total_ele_res);
        assert!((stats.chaos_res - 14.0).abs() < 1e-6, "Expected 14 chaos res, got {}", stats.chaos_res);

        let prices = CraftPriceTable::default();
        let mut rng = FastRng::from_seed(99);
        let des = apply_craft_action(
            &item,
            "ancient_bone",
            &[
                "Omen of the Liege".to_string(),
                "Omen of Abyssal Echoes".to_string(),
            ],
            None,
            false,
            None,
            &pool,
            &prices,
            &mut rng,
        );
        assert!(des.ok);
        let pend = des.item.pending_unveil.as_ref().unwrap();
        assert_eq!(pend.pool_kind, "desecrated_only");
        assert_eq!(pend.lord_tag.as_deref(), Some("Amanamu"));
        assert_eq!(pend.min_level, 40);
        assert_eq!(pend.max_level, 100);
        assert!(pend.options.iter().all(|o| o.level >= 40 && o.pool == "desecrated"));

        let rer = apply_unveil_choice(&des.item, None, true, None, &pool, &prices, &mut rng);
        assert!(rer.ok);
        let pend2 = rer.item.pending_unveil.as_ref().unwrap();
        assert!(pend2.rerolled);
        assert_eq!(pend2.pool_kind, "desecrated_only");
        assert_eq!(pend2.lord_tag.as_deref(), Some("Amanamu"));
        assert_eq!(pend2.min_level, 40);
        assert_eq!(pend2.max_level, 100);
        assert!(pend2.options.iter().all(|o| o.level >= 40 && o.pool == "desecrated"));
        item = rer.item;
        let pick = apply_unveil_choice(&item, Some(0), false, None, &pool, &prices, &mut rng);
        assert!(pick.ok && pick.item.pending_unveil.is_none());
    }
}
