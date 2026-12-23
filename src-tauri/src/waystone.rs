//! Auto-PoB2 Waystone & Precursor Tablet Danger Scorer + PoE 2 50/250 Stash Regex Compiler.
//!
//! 100% GGG ToS-compliant: operates purely on explicit user clipboard text and local PoB2
//! calculated character metrics. Grounded in verbatim PoE 2 1.0 mod strings and enforces PoE 2's
//! strict search-box syntax (`!"a|b"` negation with `!` before quotes, never `"!a|b"`) and
//! 50-character (default) / 250-character (extended) caps without ever truncating mid-token.

use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

fn default_preset() -> String {
    "auto_pob2".to_string()
}

fn default_regex_budget() -> u16 {
    50
}

#[inline]
fn finite_or(v: f64, fallback: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

/// Danger severity tier assigned to a Waystone/Tablet modifier for the active build.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DangerTier {
    Safe = 0,
    Caution = 1,
    Dangerous = 2,
    Brick = 3,
}

impl DangerTier {
    pub fn as_str(&self) -> &'static str {
        match self {
            DangerTier::Safe => "safe",
            DangerTier::Caution => "caution",
            DangerTier::Dangerous => "dangerous",
            DangerTier::Brick => "brick",
        }
    }

    /// Parse a user override string (`"brick"`, `"warn"`, `"dangerous"`, `"caution"`, `"safe"`).
    pub fn parse_override(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "brick" | "block" | "avoid" => Some(DangerTier::Brick),
            "warn" | "dangerous" | "danger" => Some(DangerTier::Dangerous),
            "caution" | "mild" => Some(DangerTier::Caution),
            "safe" | "ok" | "ignore" | "allow" => Some(DangerTier::Safe),
            _ => None,
        }
    }
}

/// Persisted user configuration for Waystone danger scoring and Stash Regex compilation.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaystoneProfileConfig {
    /// Scoring preset: `"auto_pob2"` | `"strict_hc"` | `"boss_rush"` | `"custom"`.
    #[serde(default = "default_preset")]
    pub preset: String,
    /// Explicit per-mod overrides (`mod_id` -> `"brick"` | `"warn"` | `"safe"`).
    #[serde(default)]
    pub overrides: HashMap<String, String>,
    /// Desired positive mods for the regex want block (e.g. `["pack_size", "rarity", "more_waystones"]`).
    #[serde(default)]
    pub want_mods: Vec<String>,
    /// Search box character budget: `50` (PoE 2 default) or `250` (extended).
    #[serde(default = "default_regex_budget")]
    pub regex_budget: u16,
}

impl Default for WaystoneProfileConfig {
    fn default() -> Self {
        Self {
            preset: default_preset(),
            overrides: HashMap::new(),
            want_mods: Vec::new(),
            regex_budget: default_regex_budget(),
        }
    }
}

impl WaystoneProfileConfig {
    pub fn normalized_preset(&self) -> &'static str {
        match self.preset.trim().to_ascii_lowercase().as_str() {
            "strict_hc" | "hc" | "hardcore" => "strict_hc",
            "boss_rush" | "boss" | "bossing" => "boss_rush",
            "custom" => "custom",
            _ => "auto_pob2",
        }
    }

    pub fn normalized_budget(&self) -> u16 {
        if self.regex_budget == 0 {
            50
        } else if self.regex_budget >= 250 {
            250
        } else {
            self.regex_budget.max(20)
        }
    }
}

/// Live PoB2 character snapshot fields required for deterministic Waystone danger scoring.
/// Uses plain `f64`/`bool` primitives so this engine has zero coupling to PoB2 runtime internals.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaystoneBuildSnapshot {
    pub life: f64,
    pub energy_shield: f64,
    pub armour: f64,
    pub phys_damage_reduction: f64,
    pub evasion: f64,
    pub evade_chance: f64,
    pub block_chance: f64,
    pub es_recharge_rate: f64,
    pub fire_res: f64,
    pub cold_res: f64,
    pub light_res: f64,
    pub chaos_res: f64,
    pub fire_res_over_cap: f64,
    pub cold_res_over_cap: f64,
    pub light_res_over_cap: f64,
    pub fire_max_hit: f64,
    pub cold_max_hit: f64,
    pub light_max_hit: f64,
    pub chaos_max_hit: f64,
    pub worst_max_hit: f64,
    pub life_leech_rate: f64,
    pub mana_leech_rate: f64,
    pub life_regen: f64,
    pub mana_regen: f64,
    pub mana_cost_per_sec: f64,
    pub mana_sustain_net: f64,
    pub crit_chance: f64,
    pub crit_multiplier: f64,
    pub ele_pen_max: f64,
    pub ele_dps_share: f64,
    pub use_frenzy_charges: bool,
    pub use_power_charges: bool,
    pub use_endurance_charges: bool,
    pub has_pob_data: bool,
}

/// Static definition of a PoE 2 1.0 Waystone danger modifier.
pub struct WaystoneModDef {
    pub id: &'static str,
    pub label: &'static str,
    pub match_regex: &'static str,
    pub token_50: &'static str,
    pub token_250: &'static str,
    pub base_severity: u8,
    pub scorer: fn(&WaystoneBuildSnapshot, &str) -> (DangerTier, String),
}

impl WaystoneModDef {
    pub fn auto_score(&self, snap: &WaystoneBuildSnapshot, preset: &str) -> (DangerTier, String) {
        (self.scorer)(snap, preset)
    }
}

/// Static definition of a desired positive Waystone/Stash modifier for the regex want block.
pub struct WantModDef {
    pub id: &'static str,
    pub label: &'static str,
    pub token_50: &'static str,
    pub token_250: &'static str,
}

pub const WANT_MOD_CATALOG: &[WantModDef] = &[
    WantModDef {
        id: "pack_size",
        label: "Pack Size",
        token_50: "pack si",
        token_250: "pack size",
    },
    WantModDef {
        id: "rarity",
        label: "Item Rarity",
        token_50: "rarity",
        token_250: "rarity of items",
    },
    WantModDef {
        id: "quantity",
        label: "Item Quantity",
        token_50: "quant",
        token_250: "quantity of items",
    },
    WantModDef {
        id: "more_waystones",
        label: "Waystone Drop %",
        token_50: "wayst",
        token_250: "waystone drop",
    },
    WantModDef {
        id: "rare_monsters",
        label: "Rare Monsters",
        token_50: "rare m",
        token_250: "rare monsters",
    },
    WantModDef {
        id: "magic_monsters",
        label: "Magic Monsters",
        token_50: "magic m",
        token_250: "magic monsters",
    },
    WantModDef {
        id: "delirious",
        label: "Delirious",
        token_50: "deliri",
        token_250: "delirious",
    },
    WantModDef {
        id: "breach",
        label: "Breach",
        token_50: "breach",
        token_250: "breach",
    },
    WantModDef {
        id: "ritual",
        label: "Ritual",
        token_50: "ritual",
        token_250: "ritual",
    },
    WantModDef {
        id: "expedition",
        label: "Expedition",
        token_50: "exped",
        token_250: "expedition",
    },
];

// ---------------------------------------------------------------------------
// Per-Mod Live PoB2 Auto-Scorers (All 17 PoE 2 1.0 Waystone Mods)
// ---------------------------------------------------------------------------

fn score_less_recovery(s: &WaystoneBuildSnapshot, preset: &str) -> (DangerTier, String) {
    if !s.has_pob_data {
        return (
            DangerTier::Brick,
            "No PoB2 snapshot — Less Recovery bricks most sustain builds".to_string(),
        );
    }
    let life = finite_or(s.life, 0.0).max(0.0);
    let es = finite_or(s.energy_shield, 0.0).max(0.0);
    let regen = finite_or(s.life_regen, 0.0).max(0.0);
    let leech = finite_or(s.life_leech_rate, 0.0).max(0.0);

    if es >= life * 0.5 && es > 0.0 {
        return (
            DangerTier::Brick,
            format!(
                "ES {:.0} vs Life {:.0} — Less Recovery guts ES recharge/sustain",
                es, life
            ),
        );
    }
    if life > 0.0 && regen >= life * 0.05 {
        return (
            DangerTier::Brick,
            format!(
                "Life Regen {:.0}/s ({:.1}%/s) — heavily crippled by Less Recovery",
                regen,
                (regen / life) * 100.0
            ),
        );
    }
    if life > 0.0 && leech >= life * 0.08 {
        return (
            DangerTier::Brick,
            format!(
                "Life Leech {:.0}/s ({:.1}%/s) — primary recovery crippled",
                leech,
                (leech / life) * 100.0
            ),
        );
    }
    if life > 0.0 && regen >= life * 0.025 {
        let tier = if preset == "strict_hc" {
            DangerTier::Brick
        } else {
            DangerTier::Dangerous
        };
        return (
            tier,
            format!(
                "Moderate Life Regen {:.0}/s ({:.1}%/s) slowed",
                regen,
                (regen / life) * 100.0
            ),
        );
    }
    (
        DangerTier::Caution,
        "Low regen/ES reliance — flask sustain manageable with care".to_string(),
    )
}

fn score_cannot_leech(s: &WaystoneBuildSnapshot, _preset: &str) -> (DangerTier, String) {
    if !s.has_pob_data {
        return (
            DangerTier::Dangerous,
            "No PoB2 snapshot — Cannot Leech disrupts Leech builds".to_string(),
        );
    }
    let life = finite_or(s.life, 0.0).max(0.0);
    let life_leech = finite_or(s.life_leech_rate, 0.0).max(0.0);
    let mana_leech = finite_or(s.mana_leech_rate, 0.0).max(0.0);
    let life_regen = finite_or(s.life_regen, 0.0).max(0.0);
    let mana_regen = finite_or(s.mana_regen, 0.0).max(0.0);
    let mana_cost = finite_or(s.mana_cost_per_sec, 0.0).max(0.0);

    let net_no_leech = mana_regen - mana_cost;
    if mana_cost > 0.0 && mana_leech > 0.0 && net_no_leech < -3.0 {
        return (
            DangerTier::Brick,
            format!(
                "Mana Regen {:.1}/s vs Cost {:.1}/s (net {:.1}/s without {:.1}/s Leech) → Brick",
                mana_regen, mana_cost, net_no_leech, mana_leech
            ),
        );
    }
    if life > 0.0 && life_leech >= life * 0.08 && life_regen < life * 0.03 {
        return (
            DangerTier::Brick,
            format!(
                "Life Leech {:.0}/s ({:.1}%/s) with low Regen {:.0}/s → Brick",
                life_leech,
                (life_leech / life) * 100.0,
                life_regen
            ),
        );
    }
    if (life_leech + mana_leech) < 1.0 {
        return (
            DangerTier::Safe,
            "Build does not rely on Life or Mana Leech (<1/s)".to_string(),
        );
    }
    let tail = if life_regen <= 1.0 {
        "low leech reliance"
    } else {
        "covered by Regen"
    };
    (
        DangerTier::Caution,
        format!(
            "Minor leech ({:.0} Life/s, {:.0} Mana/s) — {}",
            life_leech, mana_leech, tail
        ),
    )
}

fn score_mana_siphoning(s: &WaystoneBuildSnapshot, _preset: &str) -> (DangerTier, String) {
    if !s.has_pob_data {
        return (
            DangerTier::Caution,
            "No PoB2 snapshot — watch Mana/ES drain patches".to_string(),
        );
    }
    let life = finite_or(s.life, 0.0).max(0.0);
    let es = finite_or(s.energy_shield, 0.0).max(0.0);
    let mana_cost = finite_or(s.mana_cost_per_sec, 0.0).max(0.0);
    let mana_net = finite_or(s.mana_sustain_net, 0.0);

    if es > life && es > 0.0 {
        return (
            DangerTier::Brick,
            format!(
                "ES-dominant ({:.0} ES > {:.0} Life) — Siphoning Ground drains ES & stalls recharge",
                es, life
            ),
        );
    }
    if mana_cost > 25.0 && mana_net < 15.0 {
        return (
            DangerTier::Brick,
            format!(
                "High Mana burn ({:.1}/s, net {:+.1}/s) — Siphoning empties Mana instantly",
                mana_cost, mana_net
            ),
        );
    }
    if mana_cost > 15.0 {
        return (
            DangerTier::Dangerous,
            format!(
                "Noticeable Mana burn ({:.1}/s) — avoid standing in Siphoning rings",
                mana_cost
            ),
        );
    }
    (
        DangerTier::Caution,
        format!(
            "Manageable Mana cost ({:.1}/s) — step out of ground patches",
            mana_cost
        ),
    )
}

fn score_ele_weakness(s: &WaystoneBuildSnapshot, preset: &str) -> (DangerTier, String) {
    if !s.has_pob_data {
        return (
            DangerTier::Dangerous,
            "No PoB2 snapshot — verify Ele Resistance overcap against Elemental Weakness"
                .to_string(),
        );
    }
    let min_res = finite_or(s.fire_res, 0.0)
        .min(finite_or(s.cold_res, 0.0))
        .min(finite_or(s.light_res, 0.0));
    let min_overcap = finite_or(s.fire_res_over_cap, 0.0)
        .min(finite_or(s.cold_res_over_cap, 0.0))
        .min(finite_or(s.light_res_over_cap, 0.0));

    let brick_overcap = if preset == "strict_hc" { 25.0 } else { 10.0 };
    if min_res < 75.0 || min_overcap < brick_overcap {
        return (
            DangerTier::Brick,
            format!(
                "Min Ele Res {:.0}% (overcap {:+.0}%) — Curse drops Res below cap",
                min_res, min_overcap
            ),
        );
    }
    if min_overcap < 25.0 {
        return (
            DangerTier::Dangerous,
            format!(
                "Tight Ele overcap ({:+.0}%) — Elemental Weakness strips resistance margin",
                min_overcap
            ),
        );
    }
    if min_overcap >= 35.0 {
        return (
            DangerTier::Safe,
            format!(
                "Overcapped ({:+.0}% min Ele Res) — absorbs Elemental Weakness safely",
                min_overcap
            ),
        );
    }
    (
        DangerTier::Caution,
        format!(
            "Moderate Ele overcap ({:+.0}%) — mostly absorbs Elemental Weakness",
            min_overcap
        ),
    )
}

fn score_minus_max_res(s: &WaystoneBuildSnapshot, preset: &str) -> (DangerTier, String) {
    if !s.has_pob_data {
        return (
            DangerTier::Brick,
            "No PoB2 snapshot — -Max Resistances multiplies incoming Ele burst".to_string(),
        );
    }
    if preset == "strict_hc" {
        return (
            DangerTier::Brick,
            "Strict HC preset — -Max Player Resistances is always Brick".to_string(),
        );
    }
    let min_res = finite_or(s.fire_res, 0.0)
        .min(finite_or(s.cold_res, 0.0))
        .min(finite_or(s.light_res, 0.0));
    let min_ele_hit = finite_or(s.fire_max_hit, 0.0)
        .min(finite_or(s.cold_max_hit, 0.0))
        .min(finite_or(s.light_max_hit, 0.0));
    let threshold = if preset == "boss_rush" { 7000.0 } else { 5500.0 };

    if min_res < 75.0 || min_ele_hit < threshold {
        return (
            DangerTier::Brick,
            format!(
                "Min Ele Max Hit {:.0} / Res {:.0}% (< {:.0} threshold) → one-shot risk",
                min_ele_hit, min_res, threshold
            ),
        );
    }
    (
        DangerTier::Dangerous,
        format!(
            "Ele Max Hit {:.0} survives -Max Res but takes ~40%+ more Ele damage",
            min_ele_hit
        ),
    )
}

fn score_ele_penetration(s: &WaystoneBuildSnapshot, preset: &str) -> (DangerTier, String) {
    if !s.has_pob_data {
        return (
            DangerTier::Brick,
            "No PoB2 snapshot — Monster Ele Penetration spikes hit damage".to_string(),
        );
    }
    if preset == "strict_hc" {
        return (
            DangerTier::Brick,
            "Strict HC preset — Monster Ele Penetration is always Brick".to_string(),
        );
    }
    let min_ele_hit = finite_or(s.fire_max_hit, 0.0)
        .min(finite_or(s.cold_max_hit, 0.0))
        .min(finite_or(s.light_max_hit, 0.0));
    let threshold = if preset == "boss_rush" { 7000.0 } else { 5500.0 };

    if min_ele_hit < threshold {
        return (
            DangerTier::Brick,
            format!(
                "Min Ele Max Hit {:.0} (< {:.0}) — Ele Penetration causes lethal spikes",
                min_ele_hit, threshold
            ),
        );
    }
    (
        DangerTier::Dangerous,
        format!(
            "Ele Max Hit {:.0} — respect elemental slams with Monster Penetration",
            min_ele_hit
        ),
    )
}

fn score_extra_chaos(s: &WaystoneBuildSnapshot, preset: &str) -> (DangerTier, String) {
    if !s.has_pob_data {
        return (
            DangerTier::Dangerous,
            "No PoB2 snapshot — verify Chaos Resistance before running Extra Chaos".to_string(),
        );
    }
    let chaos_res = finite_or(s.chaos_res, 0.0);
    let chaos_hit = finite_or(s.chaos_max_hit, 0.0);

    if chaos_res >= 75.0 {
        let label = if chaos_res >= 100.0 {
            "Chaos Inoculation (100% Chaos Immune) → Safe".to_string()
        } else {
            format!("Chaos Res {:.0}% capped → Safe", chaos_res)
        };
        return (DangerTier::Safe, label);
    }
    let hc_brick = preset == "strict_hc" && chaos_res < 50.0;
    if chaos_res < 15.0 || chaos_hit < 3000.0 || hc_brick {
        return (
            DangerTier::Brick,
            format!(
                "Chaos Res {:.0}% / Chaos Max Hit {:.0} → Extra Chaos bricks survivability",
                chaos_res, chaos_hit
            ),
        );
    }
    if chaos_res < 45.0 {
        return (
            DangerTier::Dangerous,
            format!(
                "Chaos Res {:.0}% (under 45%) — Extra Chaos hits very hard",
                chaos_res
            ),
        );
    }
    (
        DangerTier::Caution,
        format!("Chaos Res {:.0}% — manageable with Amethyst Charm", chaos_res),
    )
}

fn score_break_armour(s: &WaystoneBuildSnapshot, _preset: &str) -> (DangerTier, String) {
    if !s.has_pob_data {
        return (
            DangerTier::Caution,
            "No PoB2 snapshot — hurts Armour-focused characters".to_string(),
        );
    }
    let armour = finite_or(s.armour, 0.0).max(0.0);
    let evasion = finite_or(s.evasion, 0.0).max(0.0);
    let pdr = finite_or(s.phys_damage_reduction, 0.0).max(0.0);

    if armour > 3500.0 && armour > evasion * 1.2 && pdr >= 30.0 {
        return (
            DangerTier::Brick,
            format!(
                "Armour-core ({:.0} Arm, {:.0}% PDR) — Armour Break removes primary Phys mitigation",
                armour, pdr
            ),
        );
    }
    if armour < 800.0 {
        return (
            DangerTier::Safe,
            format!(
                "Low Armour ({:.0} Arm vs {:.0} Eva) — Armour Break has negligible impact",
                armour, evasion
            ),
        );
    }
    if armour > 1500.0 {
        return (
            DangerTier::Caution,
            format!(
                "Hybrid Armour ({:.0} Arm) — occasional Phys mitigation dips",
                armour
            ),
        );
    }
    (
        DangerTier::Caution,
        format!("Light Armour ({:.0}) — minor impact", armour),
    )
}

fn score_less_evasion_acc(s: &WaystoneBuildSnapshot, _preset: &str) -> (DangerTier, String) {
    if !s.has_pob_data {
        return (
            DangerTier::Dangerous,
            "No PoB2 snapshot — cripples Evasion-based builds".to_string(),
        );
    }
    let evasion = finite_or(s.evasion, 0.0).max(0.0);
    let evade = finite_or(s.evade_chance, 0.0).max(0.0);
    let armour = finite_or(s.armour, 0.0).max(0.0);

    if evade < 15.0 {
        return (
            DangerTier::Safe,
            format!("Evade Chance {:.0}% (<15%) — build does not rely on Evasion", evade),
        );
    }
    if evasion > 2500.0 && evade >= 45.0 && evasion > armour * 1.2 {
        return (
            DangerTier::Brick,
            format!(
                "Evasion-core ({:.0} Eva, {:.0}% Evade) — Less Evasion / +Accuracy shreds avoidance",
                evasion, evade
            ),
        );
    }
    (
        DangerTier::Caution,
        format!(
            "Secondary Evasion ({:.0} Eva, {:.0}% Evade) — noticeable hit increase",
            evasion, evade
        ),
    )
}

fn score_ignited_ground(s: &WaystoneBuildSnapshot, _preset: &str) -> (DangerTier, String) {
    if !s.has_pob_data {
        return (
            DangerTier::Caution,
            "No PoB2 snapshot — interrupts Energy Shield recharge".to_string(),
        );
    }
    let life = finite_or(s.life, 0.0).max(0.0);
    let es = finite_or(s.energy_shield, 0.0).max(0.0);
    let es_rech = finite_or(s.es_recharge_rate, 0.0).max(0.0);
    let regen = finite_or(s.life_regen, 0.0).max(0.0);

    if life <= 1.0 && es > 0.0 && es_rech > 0.0 {
        return (
            DangerTier::Brick,
            format!(
                "CI ({:.0} ES, {:.0}/s recharge) — Ignited Ground blocks ES recharge",
                es, es_rech
            ),
        );
    }
    if es >= life * 1.5 && es > 0.0 && es_rech > 0.0 {
        return (
            DangerTier::Brick,
            format!(
                "ES-core ({:.0} ES vs {:.0} Life, {:.0}/s recharge) — Ignited Ground blocks ES recharge",
                es, life, es_rech
            ),
        );
    }
    if es >= life * 0.7 && es > 0.0 && es_rech > 0.0 && regen < es * 0.03 {
        return (
            DangerTier::Brick,
            format!(
                "ES-reliant ({:.0} ES, {:.0}/s recharge, {:.0} Life Regen) — Ignited Ground blocks ES recharge",
                es, es_rech, regen
            ),
        );
    }
    (
        DangerTier::Caution,
        "Not ES-recharge dependent — avoid lingering on burning patches".to_string(),
    )
}

fn score_reduced_crit_taken(s: &WaystoneBuildSnapshot, preset: &str) -> (DangerTier, String) {
    if !s.has_pob_data {
        return (
            DangerTier::Caution,
            "No PoB2 snapshot — cuts DPS on Critical Strike builds".to_string(),
        );
    }
    let raw_cc = finite_or(s.crit_chance, 0.0).max(0.0);
    let cc = if raw_cc > 1.0 {
        (raw_cc / 100.0).clamp(0.0, 1.0)
    } else {
        raw_cc.clamp(0.0, 1.0)
    };
    let raw_cm = finite_or(s.crit_multiplier, 1.0);
    let cm = (if raw_cm > 20.0 {
        raw_cm / 100.0
    } else {
        raw_cm
    })
    .max(1.0);
    let crit_bonus = cc * (cm - 1.0);
    let crit_share = if (1.0 + crit_bonus) > 0.0 {
        crit_bonus / (1.0 + crit_bonus)
    } else {
        0.0
    };

    if crit_share >= 0.40 {
        return (
            DangerTier::Brick,
            format!(
                "Crit DPS share {:.0}% ({:.1}% CC / {:.0}% CM) → massive DPS loss",
                crit_share * 100.0,
                cc * 100.0,
                cm * 100.0
            ),
        );
    }
    if crit_share >= 0.22 {
        let tier = if preset == "boss_rush" {
            DangerTier::Brick
        } else {
            DangerTier::Dangerous
        };
        return (
            tier,
            format!(
                "Crit DPS share {:.0}% — slows tanky rares & bosses noticeably",
                crit_share * 100.0
            ),
        );
    }
    if crit_share < 0.12 {
        return (
            DangerTier::Safe,
            format!(
                "Non-crit build (Crit share {:.0}% < 12%) → free mod",
                crit_share * 100.0
            ),
        );
    }
    (
        DangerTier::Caution,
        format!("Modest Crit share ({:.0}%) — minor DPS dip", crit_share * 100.0),
    )
}

fn score_monster_ele_res(s: &WaystoneBuildSnapshot, preset: &str) -> (DangerTier, String) {
    if !s.has_pob_data {
        return (
            DangerTier::Caution,
            "No PoB2 snapshot — slows Elemental builds lacking Penetration".to_string(),
        );
    }
    let ele_share = finite_or(s.ele_dps_share, 0.0).clamp(0.0, 1.0);
    let pen = finite_or(s.ele_pen_max, 0.0).max(0.0);

    if ele_share < 0.25 || pen >= 30.0 {
        return (
            DangerTier::Safe,
            format!(
                "Ele DPS {:.0}% / Ele Pen {:.0}% — Monster Ele Res negligible",
                ele_share * 100.0,
                pen
            ),
        );
    }
    if ele_share >= 0.65 && pen < 10.0 {
        return (
            DangerTier::Brick,
            format!(
                "Elemental-heavy ({:.0}% Ele DPS) with low Pen ({:.0}%) → severe DPS wall",
                ele_share * 100.0,
                pen
            ),
        );
    }
    if ele_share >= 0.65 && pen < 20.0 {
        let tier = if preset == "boss_rush" {
            DangerTier::Brick
        } else {
            DangerTier::Dangerous
        };
        return (
            tier,
            format!(
                "Elemental-heavy ({:.0}% Ele DPS, {:.0}% Pen) — noticeably slower clear/bosses",
                ele_share * 100.0,
                pen
            ),
        );
    }
    (
        DangerTier::Caution,
        format!(
            "Mixed damage ({:.0}% Ele, {:.0}% Pen) — modest slowdown",
            ele_share * 100.0,
            pen
        ),
    )
}

fn score_temp_chains(_s: &WaystoneBuildSnapshot, _preset: &str) -> (DangerTier, String) {
    (
        DangerTier::Dangerous,
        "Temporal Chains slows Action, Attack, Cast & Move Speed (toggle Brick for speed clears)"
            .to_string(),
    )
}

fn score_steal_charges(s: &WaystoneBuildSnapshot, _preset: &str) -> (DangerTier, String) {
    if !s.has_pob_data {
        return (
            DangerTier::Caution,
            "No PoB2 snapshot — dangerous if build relies on Frenzy/Power/Endurance Charges"
                .to_string(),
        );
    }
    let mut active = Vec::new();
    if s.use_frenzy_charges {
        active.push("Frenzy");
    }
    if s.use_power_charges {
        active.push("Power");
    }
    if s.use_endurance_charges {
        active.push("Endurance");
    }
    if !active.is_empty() {
        return (
            DangerTier::Brick,
            format!(
                "Active {} Charge engine — monsters steal your charges on hit",
                active.join("/")
            ),
        );
    }
    (
        DangerTier::Safe,
        "Build does not depend on active Charges → Safe".to_string(),
    )
}

fn score_monster_crit(s: &WaystoneBuildSnapshot, preset: &str) -> (DangerTier, String) {
    if preset == "strict_hc" {
        return (
            DangerTier::Brick,
            "Strict HC preset — Monster Critical Hits escalated to Brick".to_string(),
        );
    }
    if !s.has_pob_data {
        return (
            DangerTier::Dangerous,
            "No PoB2 snapshot — Monster Crit causes spike damage".to_string(),
        );
    }
    let worst = finite_or(s.worst_max_hit, 0.0).max(0.0);
    let evade = finite_or(s.evade_chance, 0.0).max(0.0);
    let block = finite_or(s.block_chance, 0.0).max(0.0);

    let (hit_thresh, eva_thresh, blk_thresh) = if preset == "boss_rush" {
        (6500.0, 65.0, 40.0)
    } else {
        (5000.0, 60.0, 35.0)
    };

    if worst > 0.0 && worst < hit_thresh && evade < eva_thresh && block < blk_thresh {
        return (
            DangerTier::Brick,
            format!(
                "Worst Max Hit {:.0} (<{:.0}) with {:.0}% Evade / {:.0}% Block → Crit one-shot risk",
                worst, hit_thresh, evade, block
            ),
        );
    }
    (
        DangerTier::Dangerous,
        format!(
            "Worst Max Hit {:.0} / {:.0}% Evade / {:.0}% Block — watch crit spikes",
            worst, evade, block
        ),
    )
}

fn score_no_damage_3s(_s: &WaystoneBuildSnapshot, _preset: &str) -> (DangerTier, String) {
    (
        DangerTier::Brick,
        "Universal Brick — dealing 0 damage for 3 of every 10s breaks leech & kill tempo"
            .to_string(),
    )
}

fn score_extra_proj_speed(s: &WaystoneBuildSnapshot, preset: &str) -> (DangerTier, String) {
    if preset == "strict_hc" {
        return (
            DangerTier::Brick,
            "Strict HC preset — Extra Projectiles / Turbo Monster Speed escalated to Brick"
                .to_string(),
        );
    }
    if preset == "boss_rush" && s.has_pob_data {
        let worst = finite_or(s.worst_max_hit, 0.0);
        if worst > 0.0 && worst < 4500.0 {
            return (
                DangerTier::Brick,
                format!(
                    "Boss Rush preset with Worst Max Hit {:.0} (<4500) — turbo/multi-proj bosses lethal",
                    worst
                ),
            );
        }
    }
    (
        DangerTier::Dangerous,
        "Multi-projectile shotguns & turbo Attack/Cast/Move Speed — stay mobile".to_string(),
    )
}

/// Canonical 17-entry PoE 2 1.0 Waystone modifier catalog grounded in verbatim `trade2_stats.json` strings.
pub const WAYSTONE_MOD_CATALOG: &[WaystoneModDef] = &[
    WaystoneModDef {
        id: "less_recovery",
        label: "Less Recovery Rate (Life/ES)",
        match_regex: r"(?i)less recovery rate",
        token_50: "less rec",
        token_250: "less recovery",
        base_severity: 95,
        scorer: score_less_recovery,
    },
    WaystoneModDef {
        id: "cannot_leech",
        label: "Monsters Cannot Be Leeched",
        match_regex: r"(?i)(monsters cannot be leeched|cannot leech)",
        token_50: "not be l",
        token_250: "cannot be leeched",
        base_severity: 94,
        scorer: score_cannot_leech,
    },
    WaystoneModDef {
        id: "mana_siphoning",
        label: "Mana Siphoning Ground",
        match_regex: r"(?i)mana siphoning",
        token_50: "siphon",
        token_250: "mana siphoning",
        base_severity: 88,
        scorer: score_mana_siphoning,
    },
    WaystoneModDef {
        id: "ele_weakness",
        label: "Elemental Weakness Curse",
        match_regex: r"(?i)cursed with elemental weakness",
        token_50: "weakn",
        token_250: "elemental weakness",
        base_severity: 92,
        scorer: score_ele_weakness,
    },
    WaystoneModDef {
        id: "minus_max_res",
        label: "-% Maximum Player Resistances",
        match_regex: r"(?i)(-\d+%\s*(to\s+all\s+)?maximum\s+(player\s+)?resistances|maximum player resistances)",
        token_50: "max.*res",
        token_250: "maximum player resistances",
        base_severity: 96,
        scorer: score_minus_max_res,
    },
    WaystoneModDef {
        id: "ele_penetration",
        label: "Monster Elemental Penetration",
        match_regex: r"(?i)monster damage penetrates \d+%.*resistance",
        token_50: "penetr",
        token_250: "penetrates",
        base_severity: 93,
        scorer: score_ele_penetration,
    },
    WaystoneModDef {
        id: "extra_chaos",
        label: "Monsters Deal Extra Chaos",
        match_regex: r"(?i)monsters deal \d+%.*extra chaos",
        token_50: "ra chao",
        token_250: "extra chaos",
        base_severity: 90,
        scorer: score_extra_chaos,
    },
    WaystoneModDef {
        id: "break_armour",
        label: "Monsters Break Armour",
        match_regex: r"(?i)monsters break armour",
        token_50: "break a",
        token_250: "break armour",
        base_severity: 72,
        scorer: score_break_armour,
    },
    WaystoneModDef {
        id: "less_evasion_acc",
        label: "Less Evasion / +Monster Accuracy",
        match_regex: r"(?i)(less evasion|monsters have \d+% increased accuracy)",
        token_50: "s evas|d accu",
        token_250: "less evasion|increased accuracy",
        base_severity: 89,
        scorer: score_less_evasion_acc,
    },
    WaystoneModDef {
        id: "ignited_ground",
        label: "Patches of Ignited Ground",
        match_regex: r"(?i)(patches of ignited ground|ignited ground)",
        token_50: "ignited",
        token_250: "ignited ground",
        base_severity: 70,
        scorer: score_ignited_ground,
    },
    WaystoneModDef {
        id: "reduced_crit_taken",
        label: "Reduced Extra Crit Damage Taken",
        match_regex: r"(?i)reduced extra damage from critical",
        token_50: "from crit",
        token_250: "from critical",
        base_severity: 78,
        scorer: score_reduced_crit_taken,
    },
    WaystoneModDef {
        id: "monster_ele_res",
        label: "+% Monster Elemental Resistances",
        match_regex: r"(?i)monster elemental resistances",
        token_50: "r elem",
        token_250: "monster elemental res",
        base_severity: 75,
        scorer: score_monster_ele_res,
    },
    WaystoneModDef {
        id: "temp_chains",
        label: "Temporal Chains Curse",
        match_regex: r"(?i)cursed with temporal chains",
        token_50: "l chai",
        token_250: "temporal chains",
        base_severity: 74,
        scorer: score_temp_chains,
    },
    WaystoneModDef {
        id: "steal_charges",
        label: "Monsters Steal Charges on Hit",
        match_regex: r"(?i)chance to steal.*charges on hit",
        token_50: "eal p",
        token_250: "steal.*charges",
        base_severity: 82,
        scorer: score_steal_charges,
    },
    WaystoneModDef {
        id: "monster_crit",
        label: "Monsters Increased Crit Chance/Bonus",
        match_regex: r"(?i)monsters have \d+% increased critical hit chance",
        token_50: "l hit c",
        token_250: "critical hit chance",
        base_severity: 84,
        scorer: score_monster_crit,
    },
    WaystoneModDef {
        id: "no_damage_3s",
        label: "Deal No Damage 3s / 10s",
        match_regex: r"(?i)deal no damage for \d+ out of every",
        token_50: "no dam",
        token_250: "no damage for 3",
        base_severity: 100,
        scorer: score_no_damage_3s,
    },
    WaystoneModDef {
        id: "extra_proj_speed",
        label: "Extra Projectiles / Turbo Monster Speed",
        match_regex: r"(?i)(monsters fire \d+ additional projectiles|increased attack, cast and movement speed)",
        token_50: "l proj|k, cas",
        token_250: "additional projectiles|attack, cast and movement",
        base_severity: 80,
        scorer: score_extra_proj_speed,
    },
];

static COMPILED_MOD_REGEXES: Lazy<Vec<Regex>> = Lazy::new(|| {
    WAYSTONE_MOD_CATALOG
        .iter()
        .map(|m| {
            Regex::new(m.match_regex)
                .expect("WAYSTONE_MOD_CATALOG match_regex must be valid")
        })
        .collect()
});

static RE_LESS_EVASION: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)less evasion").expect("valid regex"));
static RE_WAYSTONE_TIER: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?im)^Waystone Tier:\s*(\d+)").expect("valid regex")
});
static RE_TIER_IN_NAME: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)Waystone\s*\(Tier\s*(\d+)\)").expect("valid regex")
});
static RE_WAYSTONE_DROP: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?im)(?:Waystone Drop Chance:\s*\+?(\d+)%|(\d+)%\s+increased Quantity of Waystones)")
        .expect("valid regex")
});
static RE_PACK_SIZE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?im)(?:(?:Monster\s+)?Pack Size:\s*\+?(\d+)%|(\d+)%\s+increased\s+(?:Monster\s+)?Pack Size)")
        .expect("valid regex")
});
static RE_ITEM_RARITY: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?im)(?:Item Rarity:\s*\+?(\d+)%|(\d+)%\s+increased Rarity of Items)")
        .expect("valid regex")
});
static RE_ITEM_QUANTITY: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?im)(?:Item Quantity:\s*\+?(\d+)%|(\d+)%\s+increased Quantity of Items)")
        .expect("valid regex")
});
static RE_REVIVES: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?im)(?:Revives Available|Monster Revives|Portals):\s*(\d+)").expect("valid regex")
});
static RE_PREFIX_ADV: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)\{\s*Prefix Modifier\b").expect("valid regex"));
static RE_SUFFIX_ADV: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)\{\s*Suffix Modifier\b").expect("valid regex"));
static RE_TABLET_USES: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?im)(?:Uses Remaining:\s*(\d+)|(\d+)\s+uses remaining|Can be used on\s+(\d+)\s+Maps)")
        .expect("valid regex")
});
static RE_TABLET_MAPS_IN_RANGE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?im)(?:Affects\s+)?(\d+)\s+Maps in Range").expect("valid regex")
});
static RE_ATTACHED_ROLL_RANGE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(\d)\(\s*-?\d+(?:\.\d+)?(?:\s*-\s*-?\d+(?:\.\d+)?)?\s*\)").expect("valid regex")
});

// ---------------------------------------------------------------------------
// Profile Resolution & Waystone/Precursor Tablet Evaluation
// ---------------------------------------------------------------------------

/// Resolved danger tier and PoB2 explanation for one Waystone modifier.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedWaystoneMod {
    pub id: String,
    pub label: String,
    pub token_50: String,
    pub token_250: String,
    pub base_severity: u8,
    pub auto_tier: DangerTier,
    pub effective_tier: DangerTier,
    pub is_override: bool,
    pub reason: String,
}

/// Resolve all 17 Waystone modifiers against the live PoB2 snapshot, active preset, and user overrides.
pub fn resolve_waystone_mods(
    snap: &WaystoneBuildSnapshot,
    profile: &WaystoneProfileConfig,
) -> Vec<ResolvedWaystoneMod> {
    let preset = profile.normalized_preset();
    WAYSTONE_MOD_CATALOG
        .iter()
        .map(|def| {
            let (auto_tier, auto_reason) = def.auto_score(snap, preset);
            if let Some(ov_str) = profile.overrides.get(def.id) {
                if let Some(ov_tier) = DangerTier::parse_override(ov_str) {
                    return ResolvedWaystoneMod {
                        id: def.id.to_string(),
                        label: def.label.to_string(),
                        token_50: def.token_50.to_string(),
                        token_250: def.token_250.to_string(),
                        base_severity: def.base_severity,
                        auto_tier,
                        effective_tier: ov_tier,
                        is_override: true,
                        reason: format!(
                            "User override → {} (PoB2 auto: {} — {})",
                            ov_tier.as_str(),
                            auto_tier.as_str(),
                            auto_reason
                        ),
                    };
                }
            }
            ResolvedWaystoneMod {
                id: def.id.to_string(),
                label: def.label.to_string(),
                token_50: def.token_50.to_string(),
                token_250: def.token_250.to_string(),
                base_severity: def.base_severity,
                auto_tier,
                effective_tier: auto_tier,
                is_override: false,
                reason: auto_reason,
            }
        })
        .collect()
}

/// Complete profile payload for `GET /api/waystone/profile`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaystoneProfileSummary {
    pub preset: String,
    pub budget: u16,
    pub has_pob_data: bool,
    pub overrides: HashMap<String, String>,
    pub want_mods: Vec<String>,
    pub mods: Vec<ResolvedWaystoneMod>,
    pub waystone_regex: CompiledRegexResult,
    pub vendor_regex: CompiledRegexResult,
    pub stash_regex: CompiledRegexResult,
}

/// Build the complete resolved Waystone profile + compiled Waystone/Vendor/Stash regexes.
pub fn build_profile_summary(
    snap: &WaystoneBuildSnapshot,
    profile: &WaystoneProfileConfig,
    class_name: &str,
    weapon_type: Option<&str>,
) -> WaystoneProfileSummary {
    let budget = profile.normalized_budget();
    let mods = resolve_waystone_mods(snap, profile);
    let waystone_regex =
        compile_stash_regex("waystones", profile, snap, class_name, weapon_type, budget);
    let vendor_regex =
        compile_stash_regex("vendors", profile, snap, class_name, weapon_type, budget);
    let stash_regex = compile_stash_regex("stash", profile, snap, class_name, weapon_type, budget);

    WaystoneProfileSummary {
        preset: profile.normalized_preset().to_string(),
        budget,
        has_pob_data: snap.has_pob_data,
        overrides: profile.overrides.clone(),
        want_mods: profile.want_mods.clone(),
        mods,
        waystone_regex,
        vendor_regex,
        stash_regex,
    }
}

/// One matched modifier found on an inspected Waystone or Precursor Tablet.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchedWaystoneMod {
    pub id: String,
    pub label: String,
    pub tier: DangerTier,
    pub reason: String,
    pub is_override: bool,
    pub matched_line: String,
}

/// Evaluation result for a Ctrl+C / Ctrl+D inspected Waystone or Precursor Tablet.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaystoneEvalResult {
    pub is_waystone: bool,
    pub is_tablet: bool,
    pub item_kind: String, // "waystone" | "tablet" | "other"
    pub item_class: String,
    pub name: String,
    pub base_type: String,
    pub rarity: String,
    pub tier: u8,
    pub waystone_drop_pct: i32,
    pub pack_size_pct: i32,
    pub item_rarity_pct: i32,
    pub item_quantity_pct: i32,
    pub revives_available: Option<u8>,
    pub prefix_count: Option<u8>,
    pub suffix_count: Option<u8>,
    #[serde(default)]
    pub total_mod_count: u8,
    pub corrupted: bool,
    pub unidentified: bool,
    pub tablet_type: Option<String>,
    pub tablet_uses: Option<u8>,
    pub tablet_maps_in_range: Option<u8>,
    pub tablet_highlights: Vec<String>,
    pub verdict: String, // "BRICK" | "CAUTION" | "SAFE"
    pub brick_mods: Vec<MatchedWaystoneMod>,
    pub warn_mods: Vec<MatchedWaystoneMod>,
    pub safe_mods: Vec<MatchedWaystoneMod>,
    pub suggested_action: String,
    pub preset_used: String,
    pub has_pob_data: bool,
}

fn first_capture_i32(re: &Regex, text: &str) -> i32 {
    if let Some(c) = re.captures(text) {
        for idx in 1..c.len() {
            if let Some(m) = c.get(idx) {
                if let Ok(v) = m.as_str().parse::<i32>() {
                    return v;
                }
            }
        }
    }
    0
}

fn first_capture_u8(re: &Regex, text: &str) -> Option<u8> {
    if let Some(c) = re.captures(text) {
        for idx in 1..c.len() {
            if let Some(m) = c.get(idx) {
                if let Ok(v) = m.as_str().parse::<u8>() {
                    return Some(v);
                }
            }
        }
    }
    None
}

fn detect_tablet_type(combined: &str) -> String {
    let lo = combined.to_ascii_lowercase();
    if lo.contains("breach") {
        "Breach".to_string()
    } else if lo.contains("delirium") {
        "Delirium".to_string()
    } else if lo.contains("ritual") {
        "Ritual".to_string()
    } else if lo.contains("expedition") {
        "Expedition".to_string()
    } else if lo.contains("overseer") || lo.contains("map boss") {
        "Overseer".to_string()
    } else if lo.contains("irradiated") {
        "Irradiated".to_string()
    } else {
        "Precursor".to_string()
    }
}

fn extract_tablet_highlights(lines: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for &line in lines {
        let lo = line.to_ascii_lowercase();
        let tag = if lo.contains("quantity of items found") {
            Some(format!("High Value Quant: {}", line))
        } else if lo.contains("rarity of items found") {
            Some(format!("Rarity Boost: {}", line))
        } else if lo.contains("pack size") || lo.contains("monster density") {
            Some(format!("Density/Pack Size: {}", line))
        } else if lo.contains("three additional breaches") || lo.contains("additional breach") {
            Some(format!("Extra Breaches: {}", line))
        } else if lo.contains("breach splinters")
            || lo.contains("simulacrum splinters")
            || lo.contains("mirror shards")
        {
            Some(format!("Splinter/Shard Multiplier: {}", line))
        } else if lo.contains("never dissipates") || lo.contains("fracturing mirrors") {
            Some(format!("Premium Delirium: {}", line))
        } else if lo.contains("chance to be omens")
            || lo.contains("twice as many times")
            || lo.contains("rerolling favours")
        {
            Some(format!("High Value Ritual: {}", line))
        } else if lo.contains("expedition logbooks")
            || lo.contains("duplicate runic")
            || lo.contains("verisium")
            || lo.contains("vaal relic")
        {
            Some(format!("High Value Expedition: {}", line))
        } else if lo.contains("quantity of waystones") {
            Some(format!("Waystone Sustain: {}", line))
        } else if lo.contains("irradiated")
            || lo.contains("additional strongbox")
            || lo.contains("additional essence")
            || lo.contains("azmeri spirit")
        {
            Some(format!("Atlas Bonus: {}", line))
        } else {
            None
        };

        if let Some(t) = tag {
            if seen.insert(t.clone()) {
                out.push(t);
            }
        }
    }
    out
}

fn count_explicit_mod_lines(raw_text: &str, is_tablet: bool) -> u8 {
    let mut count: usize = 0;
    for (sec_idx, section) in raw_text.split("--------").enumerate() {
        if sec_idx == 0 {
            continue;
        }
        let sec_lines: Vec<&str> = section
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        if sec_lines.is_empty() {
            continue;
        }
        let first_lo = sec_lines[0].to_ascii_lowercase();
        if first_lo.starts_with("waystone tier:")
            || first_lo.starts_with("revives available:")
            || first_lo.starts_with("monster revives:")
            || first_lo.starts_with("portals:")
            || first_lo.starts_with("uses remaining:")
            || first_lo.starts_with("item level:")
            || first_lo.starts_with("requires")
            || first_lo.starts_with("quality:")
            || first_lo.starts_with("area level:")
            || first_lo.starts_with("note:")
            || first_lo.starts_with("can be used in")
            || first_lo.starts_with("place into")
            || first_lo.starts_with("right click")
            || first_lo.starts_with("shift click")
            || first_lo == "corrupted"
            || first_lo == "unidentified"
            || first_lo == "mirrored"
            || first_lo == "sanctified"
            || first_lo == "twice corrupted"
        {
            continue;
        }
        for line in sec_lines {
            let lo = line.to_ascii_lowercase();
            if line.starts_with('{')
                || lo.starts_with("waystone tier:")
                || lo.starts_with("revives available:")
                || lo.starts_with("monster revives:")
                || lo.starts_with("portals:")
                || lo.starts_with("monster pack size:")
                || lo.starts_with("pack size:")
                || lo.starts_with("item rarity:")
                || lo.starts_with("item quantity:")
                || lo.starts_with("waystone drop chance:")
                || lo.starts_with("uses remaining:")
                || lo.starts_with("item level:")
                || lo.starts_with("requires")
                || lo.starts_with("quality:")
                || lo.starts_with("note:")
                || lo.starts_with("can be used in")
                || lo.starts_with("place into")
                || lo.starts_with("right click")
                || lo.starts_with("shift click")
                || lo == "corrupted"
                || lo == "unidentified"
                || lo == "mirrored"
                || lo == "sanctified"
                || lo == "twice corrupted"
                || lo.ends_with("(implicit)")
                || lo.ends_with("(enchant)")
            {
                continue;
            }
            if is_tablet && lo.contains("maps in range") {
                continue;
            }
            count += 1;
        }
    }
    count.min(255) as u8
}

/// Evaluate a raw PoE 2 clipboard item as a Waystone or Precursor Tablet using live PoB2 metrics.
pub fn evaluate_waystone_or_tablet(
    raw_text: &str,
    snap: &WaystoneBuildSnapshot,
    profile: &WaystoneProfileConfig,
) -> WaystoneEvalResult {
    // Strip PoE 2 Ctrl+Alt+C attached roll ranges (e.g. `300(260-320)%` -> `300%`)
    // before stat-header and mod-catalog regexes, while keeping `raw_text` for Prefix/Suffix counts.
    let clean_cow = RE_ATTACHED_ROLL_RANGE.replace_all(raw_text, "$1");
    let clean_text = clean_cow.as_ref();
    let lines: Vec<&str> = clean_text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();

    let item_class = lines
        .iter()
        .find(|l| l.to_ascii_lowercase().starts_with("item class:"))
        .map(|l| l[11..].trim().to_string())
        .unwrap_or_default();

    let rarity_idx = lines
        .iter()
        .position(|l| l.to_ascii_lowercase().starts_with("rarity:"));
    let rarity = rarity_idx
        .map(|i| lines[i][7..].trim().to_string())
        .unwrap_or_default();

    let name = rarity_idx
        .and_then(|i| lines.get(i + 1))
        .filter(|l| !l.starts_with("---"))
        .map(|s| (*s).to_string())
        .unwrap_or_default();

    let base_type = rarity_idx
        .and_then(|i| lines.get(i + 2))
        .filter(|l| !l.starts_with("---"))
        .map(|s| (*s).to_string())
        .unwrap_or_default();

    let ic_lo = item_class.to_ascii_lowercase();
    let header_lo = format!("{} {} {}", item_class, name, base_type).to_ascii_lowercase();

    let is_waystone = ic_lo.contains("waystone")
        || header_lo.contains("waystone (tier")
        || RE_WAYSTONE_TIER.is_match(clean_text);
    let is_tablet = !is_waystone
        && (ic_lo.contains("tablet")
            || header_lo.contains("precursor tablet")
            || header_lo.contains(" tablet"));

    let item_kind = if is_waystone {
        "waystone"
    } else if is_tablet {
        "tablet"
    } else {
        "other"
    }
    .to_string();

    let tier = first_capture_u8(&RE_WAYSTONE_TIER, clean_text)
        .or_else(|| first_capture_u8(&RE_TIER_IN_NAME, clean_text))
        .unwrap_or(0);
    let waystone_drop_pct = first_capture_i32(&RE_WAYSTONE_DROP, clean_text);
    let pack_size_pct = first_capture_i32(&RE_PACK_SIZE, clean_text);
    let item_rarity_pct = first_capture_i32(&RE_ITEM_RARITY, clean_text);
    let item_quantity_pct = first_capture_i32(&RE_ITEM_QUANTITY, clean_text);
    let revives_available = first_capture_u8(&RE_REVIVES, clean_text);

    let p_cnt = RE_PREFIX_ADV.find_iter(raw_text).count();
    let s_cnt = RE_SUFFIX_ADV.find_iter(raw_text).count();
    let prefix_count = (p_cnt > 0 || s_cnt > 0).then_some(p_cnt.min(255) as u8);
    let suffix_count = (p_cnt > 0 || s_cnt > 0).then_some(s_cnt.min(255) as u8);
    let total_mod_count = if p_cnt > 0 || s_cnt > 0 {
        (p_cnt + s_cnt).min(255) as u8
    } else {
        count_explicit_mod_lines(raw_text, is_tablet)
    };

    let corrupted = lines
        .iter()
        .any(|l| l.eq_ignore_ascii_case("corrupted"));
    let unidentified = lines
        .iter()
        .any(|l| l.eq_ignore_ascii_case("unidentified"));

    let tablet_type = is_tablet.then(|| detect_tablet_type(&format!("{} {}", header_lo, clean_text)));
    let tablet_uses = if is_tablet {
        first_capture_u8(&RE_TABLET_USES, clean_text)
    } else {
        None
    };
    let tablet_maps_in_range = if is_tablet {
        first_capture_u8(&RE_TABLET_MAPS_IN_RANGE, clean_text)
    } else {
        None
    };
    let tablet_highlights = if is_tablet {
        extract_tablet_highlights(&lines)
    } else {
        Vec::new()
    };

    let resolved = resolve_waystone_mods(snap, profile);
    let mut brick_mods = Vec::new();
    let mut warn_mods = Vec::new();
    let mut safe_mods = Vec::new();

    // Scan explicit/implicit mod lines against the 17-entry catalog
    for (idx, res_mod) in resolved.iter().enumerate() {
        let re = &COMPILED_MOD_REGEXES[idx];
        let matched_lines: Vec<&str> = lines
            .iter()
            .copied()
            .filter(|line| {
                !line.starts_with('{')
                    && !line.starts_with("Item Class:")
                    && !line.starts_with("Rarity:")
                    && re.is_match(line)
            })
            .collect();

        if matched_lines.is_empty() {
            continue;
        }

        let joined_line = matched_lines.join(" / ");
        let mut tier_for_item = res_mod.effective_tier;
        let mut reason = res_mod.reason.clone();

        // Precision refinement per PoE 2 spec:
        // `less_evasion_acc` is Brick for `less Evasion`, Dangerous for `+Accuracy` alone (unless user overrode it).
        if res_mod.id == "less_evasion_acc"
            && !res_mod.is_override
            && tier_for_item == DangerTier::Brick
            && !RE_LESS_EVASION.is_match(&joined_line)
        {
            tier_for_item = DangerTier::Dangerous;
            reason = format!(
                "{} (+Accuracy alone downgraded from Brick → Dangerous)",
                reason
            );
        }

        let entry = MatchedWaystoneMod {
            id: res_mod.id.clone(),
            label: res_mod.label.clone(),
            tier: tier_for_item,
            reason,
            is_override: res_mod.is_override,
            matched_line: joined_line,
        };

        match tier_for_item {
            DangerTier::Brick => brick_mods.push(entry),
            DangerTier::Dangerous | DangerTier::Caution => warn_mods.push(entry),
            DangerTier::Safe => safe_mods.push(entry),
        }
    }

    // Check Tablet-specific danger mods (e.g., extra Deliriousness or Boss extra mods)
    if is_tablet {
        for &line in &lines {
            let lo = line.to_ascii_lowercase();
            if lo.contains("increased deliriousness") {
                let tier = if profile.normalized_preset() == "strict_hc" {
                    DangerTier::Brick
                } else {
                    DangerTier::Dangerous
                };
                let m = MatchedWaystoneMod {
                    id: "tablet_deliriousness".to_string(),
                    label: "Increased Deliriousness".to_string(),
                    tier,
                    reason: "Increases monster damage & damage reduction across affected maps"
                        .to_string(),
                    is_override: false,
                    matched_line: line.to_string(),
                };
                if tier == DangerTier::Brick {
                    brick_mods.push(m);
                } else {
                    warn_mods.push(m);
                }
            } else if lo.contains("map bosses have") && lo.contains("additional modifier") {
                warn_mods.push(MatchedWaystoneMod {
                    id: "tablet_boss_mod".to_string(),
                    label: "Map Boss Extra Modifier".to_string(),
                    tier: DangerTier::Dangerous,
                    reason: "Bosses gain an extra rare/deadly modifier in affected maps"
                        .to_string(),
                    is_override: false,
                    matched_line: line.to_string(),
                });
            }
        }
    }

    let verdict = if !brick_mods.is_empty() {
        "BRICK"
    } else if !warn_mods.is_empty() || unidentified {
        "CAUTION"
    } else {
        "SAFE"
    }
    .to_string();

    let suggested_action = if is_tablet {
        let t_lbl = tablet_type.as_deref().unwrap_or("Precursor");
        let uses_txt = tablet_uses
            .or(tablet_maps_in_range)
            .map(|u| format!(" ({} maps)", u))
            .unwrap_or_default();
        if !brick_mods.is_empty() {
            format!(
                "Caution/Skip {} Tablet{} — contains {} brick mod(s) for your profile",
                t_lbl,
                uses_txt,
                brick_mods.len()
            )
        } else if !tablet_highlights.is_empty() {
            format!(
                "High-value {} Tablet{} ({} premium mod{}) — slot directly into the Map Device alongside your Waystone!",
                t_lbl,
                uses_txt,
                tablet_highlights.len(),
                if tablet_highlights.len() == 1 { "" } else { "s" }
            )
        } else {
            format!(
                "Safe {} Tablet{} — ready to slot directly into the Map Device alongside your Waystone!",
                t_lbl, uses_txt
            )
        }
    } else if is_waystone {
        if unidentified {
            "Unidentified Waystone — identify before running to verify brick mods".to_string()
        } else if !brick_mods.is_empty() {
            if corrupted {
                format!(
                    "CORRUPTED BRICK ({} brick mod{}) — cannot reroll; vendor/stash for another character",
                    brick_mods.len(),
                    if brick_mods.len() == 1 { "" } else { "s" }
                )
            } else {
                format!(
                    "DO NOT RUN ({} brick mod{}) — reroll or trade/discard this Waystone",
                    brick_mods.len(),
                    if brick_mods.len() == 1 { "" } else { "s" }
                )
            }
        } else if !warn_mods.is_empty() {
            format!(
                "Runnable with caution ({} warning mod{}) — watch spacing & flasks",
                warn_mods.len(),
                if warn_mods.len() == 1 { "" } else { "s" }
            )
        } else {
            let tier_lbl = if tier > 0 {
                format!("T{} ", tier)
            } else {
                String::new()
            };
            let drop_lbl = if waystone_drop_pct > 0 {
                format!(" (+{}% Waystone Drop)", waystone_drop_pct)
            } else {
                String::new()
            };
            format!(
                "SAFE {}Waystone{} — zero build-breaking mods detected; good to run!",
                tier_lbl, drop_lbl
            )
        }
    } else {
        "Not a Waystone or Precursor Tablet".to_string()
    };

    WaystoneEvalResult {
        is_waystone,
        is_tablet,
        item_kind,
        item_class,
        name,
        base_type,
        rarity,
        tier,
        waystone_drop_pct,
        pack_size_pct,
        item_rarity_pct,
        item_quantity_pct,
        revives_available,
        prefix_count,
        suffix_count,
        total_mod_count,
        corrupted,
        unidentified,
        tablet_type,
        tablet_uses,
        tablet_maps_in_range,
        tablet_highlights,
        verdict,
        brick_mods,
        warn_mods,
        safe_mods,
        suggested_action,
        preset_used: profile.normalized_preset().to_string(),
        has_pob_data: snap.has_pob_data,
    }
}

// ---------------------------------------------------------------------------
// Deterministic 50 / 250 PoE 2 Stash & Vendor Regex Compiler
// ---------------------------------------------------------------------------

/// Result returned by [`compile_stash_regex`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledRegexResult {
    pub mode: String,
    pub part1: String,
    pub part2: Option<String>,
    pub overflow_count: usize,
    pub char_count: usize,
    pub part2_char_count: usize,
    pub budget: u16,
    pub included_ids: Vec<String>,
    pub part2_ids: Vec<String>,
    pub overflow_ids: Vec<String>,
    pub valid: bool,
}

#[derive(Debug, Clone)]
struct CandidateToken {
    id: String,
    token: String,
    is_literal: bool,
    priority: u8,
    severity: u8,
}

fn has_regex_metachars(tok: &str) -> bool {
    tok.chars()
        .any(|c| matches!(c, '.' | '*' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '^' | '$' | '\\' | '|'))
}

/// Sanitize a user-provided custom token into a safe regex-valid substring without quotes or `!`.
fn sanitize_custom_token(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .filter(|&c| !c.is_control() && c != '"' && c != '!')
        .collect();
    let trimmed = cleaned.trim().trim_matches('|').trim();
    if trimmed.is_empty() {
        return None;
    }
    let escaped = regex::escape(trimmed);
    if Regex::new(&escaped).is_ok() {
        Some(escaped)
    } else {
        None
    }
}

/// Sanitize a curated catalog token (preserving intentional regex shorthands like `max.*res` or `ds.*ph`).
fn sanitize_catalog_token(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .filter(|&c| !c.is_control() && c != '"' && c != '!')
        .collect();
    let trimmed = cleaned.trim().trim_matches('|').trim();
    if trimmed.is_empty() {
        return None;
    }
    if Regex::new(trimmed).is_ok() {
        Some(trimmed.to_string())
    } else {
        sanitize_custom_token(trimmed)
    }
}

/// Deduplicate tokens case-insensitively and drop any token subsumed by a shorter literal token
/// already in the alternation (e.g., `"crit"` subsumes `"from crit"`).
fn dedup_and_prune_subsumed(tokens: Vec<CandidateToken>) -> Vec<CandidateToken> {
    // First remove exact case-insensitive duplicates, preserving highest priority order
    let mut unique: Vec<CandidateToken> = Vec::with_capacity(tokens.len());
    let mut seen_lower: HashSet<String> = HashSet::new();
    for t in tokens {
        let lo = t.token.to_ascii_lowercase();
        if seen_lower.insert(lo) {
            unique.push(t);
        }
    }

    // Collect all pure literal tokens for subsumption checking
    let literals: Vec<String> = unique
        .iter()
        .filter(|t| t.is_literal)
        .map(|t| t.token.to_ascii_lowercase())
        .collect();

    unique
        .into_iter()
        .filter(|t| {
            let t_lo = t.token.to_ascii_lowercase();
            // Drop if a strictly shorter pure-literal token in the same set is a substring of this token
            // (and this token isn't an alternation containing an unrelated branch).
            if t_lo.contains('|') {
                return true;
            }
            !literals
                .iter()
                .any(|lit| lit.len() < t_lo.len() && t_lo.contains(lit.as_str()))
        })
        .collect()
}

/// Format a positive want block (`"a|b"`). Returns empty string if empty.
fn format_want_block(tokens: &[&str]) -> String {
    if tokens.is_empty() {
        return String::new();
    }
    format!("\"{}\"", tokens.join("|"))
}

/// Format a PoE 2 negation block (`!"a|b"`, exclamation mark STRICTLY BEFORE opening quote).
fn format_avoid_block(tokens: &[&str]) -> String {
    if tokens.is_empty() {
        return String::new();
    }
    format!("!\"{}\"", tokens.join("|"))
}

/// Validate every quoted regex group inside an emitted PoE 2 search expression.
/// Also strictly asserts PoE 2's negation rule: NEVER emits `"!...`.
fn validate_emitted_poe2_expr(expr: &str) -> bool {
    if expr.is_empty() {
        return true;
    }
    // Reject `"!..."` (broken PoE 2 negation syntax — `!` MUST precede opening quote: `!"..."`)
    if expr.contains("\"!") {
        return false;
    }
    // Extract every `"..."` block and compile with regex::Regex::new
    let mut in_quote = false;
    let mut current = String::new();
    for ch in expr.chars() {
        if ch == '"' {
            if in_quote {
                if current.is_empty() || Regex::new(&current).is_err() {
                    return false;
                }
                current.clear();
                in_quote = false;
            } else {
                in_quote = true;
            }
        } else if in_quote {
            current.push(ch);
        }
    }
    !in_quote
}

/// Greedily pack tokens into a single block (`"..."` or `!"..."`) within `max_chars` without
/// ever truncating mid-token. Returns `(packed_items, leftover_items)`.
fn pack_block_greedy(
    candidates: &[CandidateToken],
    negated: bool,
    max_chars: usize,
) -> (Vec<CandidateToken>, Vec<CandidateToken>) {
    let overhead = if negated { 3 } else { 2 }; // `!"` + `"` vs `"` + `"`
    if max_chars <= overhead {
        return (Vec::new(), candidates.to_vec());
    }
    let inner_budget = max_chars - overhead;
    let mut packed: Vec<CandidateToken> = Vec::new();
    let mut leftover: Vec<CandidateToken> = Vec::new();
    let mut used_chars = 0usize;

    for cand in candidates {
        let tok_chars = cand.token.chars().count();
        let needed = if packed.is_empty() {
            tok_chars
        } else {
            1 + tok_chars // `|` + token
        };
        if used_chars + needed <= inner_budget {
            // Verify combined inner regex compiles cleanly
            let mut test_inner = String::new();
            for p in &packed {
                if !test_inner.is_empty() {
                    test_inner.push('|');
                }
                test_inner.push_str(&p.token);
            }
            if !test_inner.is_empty() {
                test_inner.push('|');
            }
            test_inner.push_str(&cand.token);
            if Regex::new(&test_inner).is_ok() {
                used_chars += needed;
                packed.push(cand.clone());
                continue;
            }
        }
        leftover.push(cand.clone());
    }

    (packed, leftover)
}

fn resolve_want_candidates(want_mods: &[String], compact_50: bool) -> Vec<CandidateToken> {
    let mut out = Vec::new();
    for raw in want_mods {
        let key = raw.trim().to_ascii_lowercase();
        if key.is_empty() {
            continue;
        }
        if let Some(def) = WANT_MOD_CATALOG.iter().find(|d| d.id == key) {
            let tok_raw = if compact_50 {
                def.token_50
            } else {
                def.token_250
            };
            if let Some(tok) = sanitize_catalog_token(tok_raw) {
                out.push(CandidateToken {
                    id: format!("want:{}", def.id),
                    is_literal: !has_regex_metachars(&tok),
                    token: tok,
                    priority: 5,
                    severity: 100,
                });
            }
        } else if let Some(tok) = sanitize_custom_token(raw) {
            out.push(CandidateToken {
                id: format!("want:{}", key),
                is_literal: !has_regex_metachars(&tok),
                token: tok,
                priority: 4,
                severity: 80,
            });
        }
    }
    dedup_and_prune_subsumed(out)
}

fn vendor_tokens_for_class(
    class_name: &str,
    weapon_type: Option<&str>,
    compact_50: bool,
) -> Vec<(&'static str, &'static str)> {
    let cls = class_name.trim().to_ascii_lowercase();
    let wep = weapon_type.unwrap_or("").trim().to_ascii_lowercase();

    // 1. Explicit weapon type takes precedence (quarterstaff/warstaff BEFORE staff, crossbow BEFORE bow!)
    if wep.contains("crossbow") {
        return if compact_50 {
            vec![
                ("move_speed", "ent sp"),
                ("attack_speed", "ack sp"),
                ("skill_level", "to le"),
                ("mana_leech", "as ma"),
                ("proj_skills", "oject"),
                ("flat_dmg", "ds.*(ph|li)"),
            ]
        } else {
            vec![
                ("move_speed", "movement speed"),
                ("attack_speed", "attack speed"),
                ("flat_dmg", "adds.*(phys|light|fire|cold)"),
                ("proj_skills", "projectile skills"),
                ("mana_leech", "leeched as mana"),
                ("move_penalty", "movement speed penalty"),
            ]
        };
    }

    if wep.contains("bow") || wep.contains("quiver") {
        return if compact_50 {
            vec![
                ("move_speed", "ent sp"),
                ("attack_speed", "ack sp"),
                ("skill_level", "to le"),
                ("mana_leech", "as ma"),
                ("flat_dmg", "ds.*(ph|li|co)"),
                ("proj_skills", "oject"),
            ]
        } else {
            vec![
                ("move_speed", "movement speed"),
                ("attack_speed", "attack speed"),
                ("flat_dmg", "adds.*(phys|light|cold|fire)"),
                ("proj_skills", "projectile skills"),
                ("mana_leech", "leeched as mana"),
            ]
        };
    }

    if wep.contains("quarterstaff") || wep.contains("warstaff") {
        return if compact_50 {
            vec![
                ("move_speed", "ent sp"),
                ("attack_speed", "ack sp"),
                ("melee_skills", "lee sk"),
                ("crit_hit", "l hit"),
                ("mana_leech", "as ma"),
                ("flat_dmg", "ds.*(ph|co|li)"),
            ]
        } else {
            vec![
                ("move_speed", "movement speed"),
                ("attack_speed", "attack speed"),
                ("flat_dmg", "adds.*(phys|cold|light)"),
                ("melee_skills", "melee skills"),
                ("crit_hit", "critical hit"),
                ("mana_leech", "leeched as mana"),
            ]
        };
    }

    if wep.contains("sceptre") {
        return if compact_50 {
            vec![
                ("move_speed", "ent sp"),
                ("minion_skills", "nion s"),
                ("spirit", "to sp"),
                ("presence", "resenc"),
                ("cast_speed", "st sp"),
                ("spell_skills", "ell sk"),
            ]
        } else {
            vec![
                ("move_speed", "movement speed"),
                ("minion_skills", "minion skills"),
                ("spirit", r"\+\d+ to spirit"),
                ("presence", "allies in your presence"),
                ("cast_speed", "cast speed"),
                ("spell_skills", "spell skills"),
            ]
        };
    }

    if wep.contains("wand") || wep.contains("staff") || wep.contains("focus") {
        return if compact_50 {
            vec![
                ("move_speed", "ent sp"),
                ("cast_speed", "st sp"),
                ("spell_dmg", "ell d"),
                ("spell_skills", "ell sk"),
                ("mana_regen", "na reg"),
                ("extra_dmg", "tra.*da"),
            ]
        } else {
            vec![
                ("move_speed", "movement speed"),
                ("cast_speed", "cast speed"),
                ("spell_dmg", "spell damage"),
                ("spell_skills", "spell skills"),
                ("extra_dmg", "gain.*extra.*damage"),
                ("mana_regen", "mana regeneration"),
            ]
        };
    }

    if wep.contains("trap") {
        return if compact_50 {
            vec![
                ("move_speed", "ent sp"),
                ("trap", "trap"),
                ("crit_hit", "l hit"),
                ("skill_speed", "ll sp"),
                ("spell_dmg", "ell d"),
                ("flat_dmg", "ds.*(ph|li|co)"),
            ]
        } else {
            vec![
                ("move_speed", "movement speed"),
                ("trap", "trap"),
                ("crit_hit", "critical hit"),
                ("flat_dmg", "adds.*(phys|light|cold|fire)"),
                ("skill_speed", "skill speed"),
                ("spell_dmg", "spell damage"),
            ]
        };
    }

    if wep.contains("dagger") || wep.contains("claw") {
        return if compact_50 {
            vec![
                ("move_speed", "ent sp"),
                ("attack_speed", "ack sp"),
                ("crit_hit", "l hit"),
                ("melee_skills", "lee sk"),
                ("mana_leech", "as ma"),
                ("flat_dmg", "ds.*(ph|ch|li)"),
            ]
        } else {
            vec![
                ("move_speed", "movement speed"),
                ("attack_speed", "attack speed"),
                ("crit_hit", "critical hit"),
                ("flat_dmg", "adds.*(phys|chaos|light|cold)"),
                ("melee_skills", "melee skills"),
                ("mana_leech", "leeched as mana"),
            ]
        };
    }

    if wep.contains("spear") || wep.contains("buckler") {
        return if compact_50 {
            vec![
                ("move_speed", "ent sp"),
                ("attack_speed", "ack sp"),
                ("melee_skills", "lee sk"),
                ("proj_skills", "oject"),
                ("accuracy", "accur"),
                ("flat_dmg", "ds.*(ph|li)"),
            ]
        } else {
            vec![
                ("move_speed", "movement speed"),
                ("attack_speed", "attack speed"),
                ("flat_dmg", "adds.*(phys|light|cold)"),
                ("melee_skills", "melee skills"),
                ("proj_skills", "projectile skills"),
                ("accuracy", "accuracy"),
            ]
        };
    }

    if wep.contains("talisman") {
        return if compact_50 {
            vec![
                ("move_speed", "ent sp"),
                ("cast_speed", "st sp"),
                ("attack_speed", "ack sp"),
                ("spell_dmg", "ell d"),
                ("spirit", "to sp"),
                ("max_life", "um li"),
            ]
        } else {
            vec![
                ("move_speed", "movement speed"),
                ("spell_dmg", "spell damage"),
                ("cast_speed", "cast speed"),
                ("attack_speed", "attack speed"),
                ("spirit", r"\+\d+ to spirit"),
                ("max_life", "maximum life"),
            ]
        };
    }

    if wep.contains("mace")
        || wep.contains("flail")
        || wep.contains("sword")
        || wep.contains("axe")
    {
        return if compact_50 {
            vec![
                ("move_speed", "ent sp"),
                ("inc_phys", "sed ph"),
                ("attack_speed", "ack sp"),
                ("melee_skills", "lee sk"),
                ("max_life", "um li"),
                ("flat_phys", "ds.*ph"),
            ]
        } else {
            vec![
                ("move_speed", "movement speed"),
                ("inc_phys", "% increased physical"),
                ("flat_phys", "adds.*phys"),
                ("attack_speed", "attack speed"),
                ("melee_skills", "melee skills"),
                ("max_life", "maximum life"),
            ]
        };
    }

    // 2. Class & ascendancy fallback across all 10 PoE 2 1.0 classes & 27 ascendancies
    //    (Check Mercenary/Witchhunter BEFORE Witch so "witchhunter" never matches "witch"!)
    if cls.contains("mercenary")
        || cls.contains("gemling")
        || cls.contains("witchhunter")
        || cls.contains("tactician")
    {
        return if compact_50 {
            vec![
                ("move_speed", "ent sp"),
                ("attack_speed", "ack sp"),
                ("skill_level", "to le"),
                ("mana_leech", "as ma"),
                ("proj_skills", "oject"),
                ("flat_dmg", "ds.*(ph|li)"),
            ]
        } else {
            vec![
                ("move_speed", "movement speed"),
                ("attack_speed", "attack speed"),
                ("flat_dmg", "adds.*(phys|light|fire|cold)"),
                ("proj_skills", "projectile skills"),
                ("mana_leech", "leeched as mana"),
                ("move_penalty", "movement speed penalty"),
            ]
        };
    }

    if cls.contains("ranger") || cls.contains("deadeye") || cls.contains("pathfinder") {
        return if compact_50 {
            vec![
                ("move_speed", "ent sp"),
                ("attack_speed", "ack sp"),
                ("skill_level", "to le"),
                ("mana_leech", "as ma"),
                ("flat_dmg", "ds.*(ph|li|co)"),
                ("proj_skills", "oject"),
            ]
        } else {
            vec![
                ("move_speed", "movement speed"),
                ("attack_speed", "attack speed"),
                ("flat_dmg", "adds.*(phys|light|cold|fire)"),
                ("proj_skills", "projectile skills"),
                ("mana_leech", "leeched as mana"),
            ]
        };
    }

    if cls.contains("huntress")
        || cls.contains("amazon")
        || cls.contains("spirit walker")
        || cls.contains("ritualist")
    {
        return if compact_50 {
            vec![
                ("move_speed", "ent sp"),
                ("attack_speed", "ack sp"),
                ("melee_skills", "lee sk"),
                ("proj_skills", "oject"),
                ("accuracy", "accur"),
                ("flat_dmg", "ds.*(ph|li)"),
            ]
        } else {
            vec![
                ("move_speed", "movement speed"),
                ("attack_speed", "attack speed"),
                ("flat_dmg", "adds.*(phys|light|cold)"),
                ("melee_skills", "melee skills"),
                ("proj_skills", "projectile skills"),
                ("accuracy", "accuracy"),
            ]
        };
    }

    if cls.contains("monk")
        || cls.contains("martial artist")
        || cls.contains("invoker")
        || cls.contains("acolyte")
    {
        return if compact_50 {
            vec![
                ("move_speed", "ent sp"),
                ("attack_speed", "ack sp"),
                ("melee_skills", "lee sk"),
                ("crit_hit", "l hit"),
                ("mana_leech", "as ma"),
                ("flat_dmg", "ds.*(ph|co|li)"),
            ]
        } else {
            vec![
                ("move_speed", "movement speed"),
                ("attack_speed", "attack speed"),
                ("flat_dmg", "adds.*(phys|cold|light)"),
                ("melee_skills", "melee skills"),
                ("crit_hit", "critical hit"),
                ("mana_leech", "leeched as mana"),
            ]
        };
    }

    if cls.contains("shadow") || cls.contains("assassin") || cls.contains("infiltrator") {
        return if compact_50 {
            vec![
                ("move_speed", "ent sp"),
                ("attack_speed", "ack sp"),
                ("crit_hit", "l hit"),
                ("melee_skills", "lee sk"),
                ("trap", "trap"),
                ("flat_dmg", "ds.*(ph|ch|li)"),
            ]
        } else {
            vec![
                ("move_speed", "movement speed"),
                ("attack_speed", "attack speed"),
                ("crit_hit", "critical hit"),
                ("flat_dmg", "adds.*(phys|chaos|light|cold)"),
                ("melee_skills", "melee skills"),
                ("trap", "trap"),
            ]
        };
    }

    if cls.contains("sorceress")
        || cls.contains("stormweaver")
        || cls.contains("chronomancer")
        || cls.contains("disciple of varashta")
        || cls.contains("varashta")
    {
        return if compact_50 {
            vec![
                ("move_speed", "ent sp"),
                ("cast_speed", "st sp"),
                ("spell_dmg", "ell d"),
                ("spell_skills", "ell sk"),
                ("mana_regen", "na reg"),
                ("extra_dmg", "tra.*da"),
            ]
        } else {
            vec![
                ("move_speed", "movement speed"),
                ("cast_speed", "cast speed"),
                ("spell_dmg", "spell damage"),
                ("spell_skills", "spell skills"),
                ("extra_dmg", "gain.*extra.*damage"),
                ("mana_regen", "mana regeneration"),
            ]
        };
    }

    if cls.contains("blood mage") {
        return if compact_50 {
            vec![
                ("move_speed", "ent sp"),
                ("cast_speed", "st sp"),
                ("spell_dmg", "ell d"),
                ("spell_skills", "ell sk"),
                ("max_life", "um li"),
                ("crit_hit", "l hit"),
            ]
        } else {
            vec![
                ("move_speed", "movement speed"),
                ("cast_speed", "cast speed"),
                ("spell_dmg", "spell damage"),
                ("spell_skills", "spell skills"),
                ("max_life", "maximum life"),
                ("crit_hit", "critical hit"),
            ]
        };
    }

    if cls.contains("witch")
        || cls.contains("infernalist")
        || cls.contains("abyssal lich")
        || cls.contains("lich")
    {
        return if compact_50 {
            vec![
                ("move_speed", "ent sp"),
                ("minion_skills", "nion s"),
                ("spirit", "to sp"),
                ("presence", "resenc"),
                ("cast_speed", "st sp"),
                ("spell_skills", "ell sk"),
            ]
        } else {
            vec![
                ("move_speed", "movement speed"),
                ("minion_skills", "minion skills"),
                ("spirit", r"\+\d+ to spirit"),
                ("presence", "allies in your presence"),
                ("cast_speed", "cast speed"),
                ("spell_skills", "spell skills"),
            ]
        };
    }

    if cls.contains("druid") || cls.contains("shaman") || cls.contains("oracle") {
        return if compact_50 {
            vec![
                ("move_speed", "ent sp"),
                ("cast_speed", "st sp"),
                ("attack_speed", "ack sp"),
                ("spell_dmg", "ell d"),
                ("spirit", "to sp"),
                ("max_life", "um li"),
            ]
        } else {
            vec![
                ("move_speed", "movement speed"),
                ("spell_dmg", "spell damage"),
                ("cast_speed", "cast speed"),
                ("attack_speed", "attack speed"),
                ("spirit", r"\+\d+ to spirit"),
                ("max_life", "maximum life"),
            ]
        };
    }

    if cls.contains("duelist") || cls.contains("master at arms") || cls.contains("knight") {
        return if compact_50 {
            vec![
                ("move_speed", "ent sp"),
                ("inc_phys", "sed ph"),
                ("attack_speed", "ack sp"),
                ("melee_skills", "lee sk"),
                ("accuracy", "accur"),
                ("max_life", "um li"),
            ]
        } else {
            vec![
                ("move_speed", "movement speed"),
                ("inc_phys", "% increased physical"),
                ("flat_phys", "adds.*phys"),
                ("attack_speed", "attack speed"),
                ("melee_skills", "melee skills"),
                ("accuracy", "accuracy"),
            ]
        };
    }

    if cls.contains("warrior")
        || cls.contains("titan")
        || cls.contains("warbringer")
        || cls.contains("smith of kitava")
        || cls.contains("smith")
    {
        return if compact_50 {
            vec![
                ("move_speed", "ent sp"),
                ("inc_phys", "sed ph"),
                ("attack_speed", "ack sp"),
                ("melee_skills", "lee sk"),
                ("max_life", "um li"),
                ("flat_phys", "ds.*ph"),
            ]
        } else {
            vec![
                ("move_speed", "movement speed"),
                ("inc_phys", "% increased physical"),
                ("flat_phys", "adds.*phys"),
                ("attack_speed", "attack speed"),
                ("melee_skills", "melee skills"),
                ("max_life", "maximum life"),
            ]
        };
    }

    // 3. Universal fallback (including empty class & empty weapon)
    if compact_50 {
        vec![
            ("move_speed", "ent sp"),
            ("max_life", "um li"),
            ("resist", "resis"),
            ("spirit", "to sp"),
            ("attack_speed", "ack sp"),
            ("cast_speed", "st sp"),
        ]
    } else {
        vec![
            ("move_speed", "movement speed"),
            ("max_life", "maximum life"),
            ("resist", "to (fire|cold|lightning|all elemental) resistance"),
            ("spirit", r"\+\d+ to spirit"),
            ("attack_speed", "attack speed"),
            ("cast_speed", "cast speed"),
        ]
    }
}

/// Compile a deterministic, strictly budget-compliant PoE 2 search regex for `"waystones"`,
/// `"vendors"`, or `"stash"` mode.
pub fn compile_stash_regex(
    mode: &str,
    profile: &WaystoneProfileConfig,
    snap: &WaystoneBuildSnapshot,
    class_name: &str,
    weapon_type: Option<&str>,
    budget: u16,
) -> CompiledRegexResult {
    let eff_budget = if budget == 0 {
        profile.normalized_budget()
    } else {
        budget.max(16)
    };
    let max_chars = eff_budget as usize;
    let compact_50 = eff_budget <= 60;
    let mode_norm = match mode.trim().to_ascii_lowercase().as_str() {
        "vendors" | "vendor" => "vendors",
        "stash" | "salvage" => "stash",
        _ => "waystones",
    };

    if mode_norm == "vendors" {
        let raw_tokens = vendor_tokens_for_class(class_name, weapon_type, compact_50);
        let mut cands = Vec::new();
        for (idx, (id, tok_raw)) in raw_tokens.into_iter().enumerate() {
            if let Some(tok) = sanitize_catalog_token(tok_raw) {
                cands.push(CandidateToken {
                    id: id.to_string(),
                    is_literal: !has_regex_metachars(&tok),
                    token: tok,
                    priority: 5,
                    severity: 100u8.saturating_sub(idx as u8),
                });
            }
        }
        let cands = dedup_and_prune_subsumed(cands);
        let (p1_items, rem1) = pack_block_greedy(&cands, false, max_chars);
        let p1_toks: Vec<&str> = p1_items.iter().map(|c| c.token.as_str()).collect();
        let part1 = format_want_block(&p1_toks);

        let (p2_items, _rem2) = if rem1.is_empty() {
            (Vec::new(), Vec::new())
        } else {
            pack_block_greedy(&rem1, false, max_chars)
        };
        let part2 = if p2_items.is_empty() {
            None
        } else {
            let toks: Vec<&str> = p2_items.iter().map(|c| c.token.as_str()).collect();
            Some(format_want_block(&toks))
        };

        let char_count = part1.chars().count();
        let part2_char_count = part2.as_ref().map(|s| s.chars().count()).unwrap_or(0);
        let valid = validate_emitted_poe2_expr(&part1)
            && char_count <= max_chars
            && part2
                .as_ref()
                .map(|s| validate_emitted_poe2_expr(s) && s.chars().count() <= max_chars)
                .unwrap_or(true);

        return CompiledRegexResult {
            mode: "vendors".to_string(),
            part1,
            part2,
            overflow_count: rem1.len(),
            char_count,
            part2_char_count,
            budget: eff_budget,
            included_ids: p1_items.into_iter().map(|c| c.id).collect(),
            part2_ids: p2_items.into_iter().map(|c| c.id).collect(),
            overflow_ids: rem1.into_iter().map(|c| c.id).collect(),
            valid,
        };
    }

    if mode_norm == "stash" {
        let mut want_cands = resolve_want_candidates(&profile.want_mods, compact_50);
        if want_cands.is_empty() {
            // Default Salvage Bench filter (matches spec section 2.3)
            let defaults = if compact_50 {
                vec![("salvage_quality", "lity:"), ("salvage_sockets", "kets:")]
            } else {
                vec![
                    ("salvage_quality", "quality:"),
                    ("salvage_sockets", "sockets:"),
                ]
            };
            for (id, tok) in defaults {
                want_cands.push(CandidateToken {
                    id: id.to_string(),
                    token: tok.to_string(),
                    is_literal: true,
                    priority: 5,
                    severity: 90,
                });
            }
        }
        let (p1_items, rem1) = pack_block_greedy(&want_cands, false, max_chars);
        let p1_toks: Vec<&str> = p1_items.iter().map(|c| c.token.as_str()).collect();
        let part1 = format_want_block(&p1_toks);

        let (p2_items, _rem2) = if rem1.is_empty() {
            (Vec::new(), Vec::new())
        } else {
            pack_block_greedy(&rem1, false, max_chars)
        };
        let part2 = if p2_items.is_empty() {
            None
        } else {
            let toks: Vec<&str> = p2_items.iter().map(|c| c.token.as_str()).collect();
            Some(format_want_block(&toks))
        };

        let char_count = part1.chars().count();
        let part2_char_count = part2.as_ref().map(|s| s.chars().count()).unwrap_or(0);
        let valid = validate_emitted_poe2_expr(&part1)
            && char_count <= max_chars
            && part2
                .as_ref()
                .map(|s| validate_emitted_poe2_expr(s) && s.chars().count() <= max_chars)
                .unwrap_or(true);

        return CompiledRegexResult {
            mode: "stash".to_string(),
            part1,
            part2,
            overflow_count: rem1.len(),
            char_count,
            part2_char_count,
            budget: eff_budget,
            included_ids: p1_items.into_iter().map(|c| c.id).collect(),
            part2_ids: p2_items.into_iter().map(|c| c.id).collect(),
            overflow_ids: rem1.into_iter().map(|c| c.id).collect(),
            valid,
        };
    }

    // Mode: "waystones"
    let resolved = resolve_waystone_mods(snap, profile);
    let mut avoid_cands: Vec<CandidateToken> = Vec::new();
    for m in resolved {
        let priority = match (m.is_override, m.effective_tier) {
            (true, DangerTier::Brick) => 4,
            (false, DangerTier::Brick) => 3,
            (true, DangerTier::Dangerous) => 2,
            (false, DangerTier::Dangerous) => 1,
            _ => continue, // Caution & Safe omitted from avoid block
        };
        let raw_tok = if compact_50 { &m.token_50 } else { &m.token_250 };
        if let Some(tok) = sanitize_catalog_token(raw_tok) {
            avoid_cands.push(CandidateToken {
                id: m.id,
                is_literal: !has_regex_metachars(&tok),
                token: tok,
                priority,
                severity: m.base_severity,
            });
        }
    }

    // Strict priority sort:
    // 1. User Force Brick (4) > PoB2 Brick (3) > User Force Warn (2) > PoB2 Dangerous (1)
    // 2. Base severity descending
    // 3. Shorter token length ascending (packs more critical bricks into 50 chars)
    // 4. Deterministic ID order
    avoid_cands.sort_by(|a, b| {
        b.priority
            .cmp(&a.priority)
            .then_with(|| b.severity.cmp(&a.severity))
            .then_with(|| a.token.chars().count().cmp(&b.token.chars().count()))
            .then_with(|| a.id.cmp(&b.id))
    });
    let avoid_cands = dedup_and_prune_subsumed(avoid_cands);
    let want_cands = resolve_want_candidates(&profile.want_mods, compact_50);

    // Allocate budget cleanly between optional want block `"a|b"` and primary avoid block `!"x|y"`.
    // Dynamically reclaim unused avoid budget when `avoid_cands` is tiny instead of rigidly capping want at half.
    let avoid_full_chars = if avoid_cands.is_empty() {
        0
    } else {
        3 + avoid_cands
            .iter()
            .map(|c| c.token.chars().count())
            .sum::<usize>()
            + avoid_cands.len().saturating_sub(1)
    };
    let (mut want_p1, mut want_rem) = if want_cands.is_empty() {
        (Vec::new(), Vec::new())
    } else if avoid_cands.is_empty() {
        pack_block_greedy(&want_cands, false, max_chars)
    } else {
        let reserved_for_avoid = avoid_full_chars.min(max_chars / 2);
        let want_cap = max_chars
            .saturating_sub(reserved_for_avoid + 1)
            .max(12)
            .min(max_chars);
        pack_block_greedy(&want_cands, false, want_cap)
    };

    let mut want_str = {
        let toks: Vec<&str> = want_p1.iter().map(|c| c.token.as_str()).collect();
        format_want_block(&toks)
    };

    let avoid_budget_p1 = if want_str.is_empty() {
        max_chars
    } else {
        max_chars.saturating_sub(want_str.chars().count() + 1) // +1 for space AND separator
    };

    let (avoid_p1, avoid_rem1) = pack_block_greedy(&avoid_cands, true, avoid_budget_p1);
    let avoid_toks_p1: Vec<&str> = avoid_p1.iter().map(|c| c.token.as_str()).collect();
    let avoid_str_p1 = format_avoid_block(&avoid_toks_p1);

    // If want had leftover items and avoid didn't use its full reserved slice, reclaim remaining slack cleanly
    if !want_rem.is_empty() {
        let avoid_used_with_sep = if avoid_str_p1.is_empty() {
            0
        } else {
            avoid_str_p1.chars().count() + 1
        };
        let reclaim_want_cap = max_chars.saturating_sub(avoid_used_with_sep);
        if reclaim_want_cap > want_str.chars().count() {
            let (repacked_p1, repacked_rem) = pack_block_greedy(&want_cands, false, reclaim_want_cap);
            if repacked_p1.len() > want_p1.len() {
                want_p1 = repacked_p1;
                want_rem = repacked_rem;
                let toks: Vec<&str> = want_p1.iter().map(|c| c.token.as_str()).collect();
                want_str = format_want_block(&toks);
            }
        }
    }

    let part1 = match (want_str.is_empty(), avoid_str_p1.is_empty()) {
        (true, true) => String::new(),
        (false, true) => want_str,
        (true, false) => avoid_str_p1,
        (false, false) => format!("{} {}", want_str, avoid_str_p1),
    };

    // Pack overflow avoid tokens into part2 (never truncating mid-token, strictly <= max_chars)
    let (avoid_p2, _avoid_rem2) = if avoid_rem1.is_empty() {
        (Vec::new(), Vec::new())
    } else {
        pack_block_greedy(&avoid_rem1, true, max_chars)
    };

    let (part2, part2_ids) = if !avoid_p2.is_empty() {
        let block = {
            let toks: Vec<&str> = avoid_p2.iter().map(|c| c.token.as_str()).collect();
            format_avoid_block(&toks)
        };
        let ids: Vec<String> = avoid_p2.into_iter().map(|c| c.id).collect();
        (Some(block), ids)
    } else if !want_rem.is_empty() {
        let (want_p2, _) = pack_block_greedy(&want_rem, false, max_chars);
        if want_p2.is_empty() {
            (None, Vec::new())
        } else {
            let block = {
                let toks: Vec<&str> = want_p2.iter().map(|c| c.token.as_str()).collect();
                format_want_block(&toks)
            };
            let ids: Vec<String> = want_p2.into_iter().map(|c| c.id).collect();
            (Some(block), ids)
        }
    } else {
        (None, Vec::new())
    };

    let mut included_ids: Vec<String> = want_p1.into_iter().map(|c| c.id).collect();
    included_ids.extend(avoid_p1.into_iter().map(|c| c.id));

    let mut overflow_ids: Vec<String> = avoid_rem1.into_iter().map(|c| c.id).collect();
    overflow_ids.extend(want_rem.into_iter().map(|c| c.id));
    let overflow_count = overflow_ids.len();

    let char_count = part1.chars().count();
    let part2_char_count = part2.as_ref().map(|s| s.chars().count()).unwrap_or(0);
    let valid = validate_emitted_poe2_expr(&part1)
        && char_count <= max_chars
        && part2
            .as_ref()
            .map(|s| validate_emitted_poe2_expr(s) && s.chars().count() <= max_chars)
            .unwrap_or(true);

    CompiledRegexResult {
        mode: "waystones".to_string(),
        part1,
        part2,
        overflow_count,
        char_count,
        part2_char_count,
        budget: eff_budget,
        included_ids,
        part2_ids,
        overflow_ids,
        valid,
    }
}

// ---------------------------------------------------------------------------
// OMEN v8.1.0 — Batch Waystone & Precursor Tablet Scanner + Craft Advice
// ---------------------------------------------------------------------------

pub const MAX_BATCH_ITEMS: usize = 60;

/// Deterministic crafting/running recommendation for a single evaluated Waystone or Precursor Tablet.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaystoneCraftAdvice {
    pub action: String,
    pub tag: String,
    pub orb_suggestion: Option<String>,
    pub reason: String,
}

/// Evaluation + craft recommendation for one item inside a scanned batch.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaystoneBatchItemResult {
    pub index: usize,
    pub status: String,
    pub eval: WaystoneEvalResult,
    pub craft_advice: WaystoneCraftAdvice,
}

/// Aggregated hit frequency for a brick modifier encountered across a batch scan.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaystoneBatchModHit {
    pub id: String,
    pub label: String,
    pub count: usize,
}

/// Summary statistics for a batch of scanned Waystones and Precursor Tablets.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaystoneBatchSummary {
    pub total: usize,
    pub waystones: usize,
    pub tablets: usize,
    pub other: usize,
    pub safe: usize,
    pub risky: usize,
    pub brick: usize,
    pub needs_craft: usize,
    pub avg_waystone_drop_pct: u32,
    pub avg_pack_size_pct: u32,
    pub top_brick_mods: Vec<WaystoneBatchModHit>,
}

/// Full batch scanner response including full-profile and batch-only 50/250 PoE 2 stash regexes.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaystoneBatchResult {
    pub ok: bool,
    pub summary: WaystoneBatchSummary,
    pub items: Vec<WaystoneBatchItemResult>,
    pub regex50: CompiledRegexResult,
    pub regex250: CompiledRegexResult,
    pub batch_only_regex50: CompiledRegexResult,
    pub batch_only_regex250: CompiledRegexResult,
}

/// Derives deterministic PoE 2 crafting or running advice for an evaluated Waystone or Tablet.
pub fn derive_waystone_craft_advice(eval: &WaystoneEvalResult) -> WaystoneCraftAdvice {
    if !eval.is_waystone && !eval.is_tablet {
        return WaystoneCraftAdvice {
            action: "SKIP".to_string(),
            tag: "Not a Waystone or Tablet".to_string(),
            orb_suggestion: None,
            reason: "Item is not a Waystone or Precursor Tablet.".to_string(),
        };
    }

    if eval.unidentified {
        return WaystoneCraftAdvice {
            action: "IDENTIFY".to_string(),
            tag: "Identify".to_string(),
            orb_suggestion: Some("Scroll of Wisdom".to_string()),
            reason: "Unidentified item — use a Scroll of Wisdom before crafting or running to inspect modifiers.".to_string(),
        };
    }

    if !eval.brick_mods.is_empty() {
        let brick_labels = eval
            .brick_mods
            .iter()
            .map(|m| m.label.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        if eval.corrupted {
            return WaystoneCraftAdvice {
                action: "VENDOR_OR_STASH".to_string(),
                tag: "Bricked (Corrupted)".to_string(),
                orb_suggestion: None,
                reason: format!(
                    "Corrupted with {} build-breaking mod(s) ({}) — cannot reroll; vendor or stash for another character.",
                    eval.brick_mods.len(),
                    brick_labels
                ),
            };
        }
        return WaystoneCraftAdvice {
            action: "DISCARD_OR_REFORGE".to_string(),
            tag: "Bricked — Exclude/Reforge".to_string(),
            orb_suggestion: Some("Reforge / Chaos Orb".to_string()),
            reason: format!(
                "Contains {} build-breaking mod(s) ({}) — exclude from pool, 3-to-1 Reforge Bench, or roll with Chaos.",
                eval.brick_mods.len(),
                brick_labels
            ),
        };
    }

    let rarity_lo = eval.rarity.trim().to_ascii_lowercase();
    let affix_count: u8 = match (eval.prefix_count, eval.suffix_count) {
        (Some(p), Some(s)) => p.saturating_add(s),
        (Some(p), None) => p,
        (None, Some(s)) => s,
        (None, None) => eval.total_mod_count,
    };

    if eval.is_tablet {
        if rarity_lo == "normal" && !eval.corrupted {
            return WaystoneCraftAdvice {
                action: "TRANSMUTE_AUGMENT".to_string(),
                tag: "Transmute + Augment".to_string(),
                orb_suggestion: Some("Orb of Transmutation".to_string()),
                reason: "Normal Precursor Tablet — roll two Atlas bonuses with Orb of Transmutation and Orb of Augmentation before slotting.".to_string(),
            };
        }
        if rarity_lo == "magic" && !eval.corrupted && affix_count < 2 {
            return WaystoneCraftAdvice {
                action: "AUGMENT".to_string(),
                tag: "Augment".to_string(),
                orb_suggestion: Some("Orb of Augmentation".to_string()),
                reason: "Magic Precursor Tablet has an open affix — use an Orb of Augmentation to add a second bonus before slotting.".to_string(),
            };
        }
        let reason = if !eval.warn_mods.is_empty() {
            format!(
                "Zero brick mods ({} caution mod(s)) — ready to slot into the Map Device with care.",
                eval.warn_mods.len()
            )
        } else if !eval.tablet_highlights.is_empty() {
            format!(
                "Safe Tablet with {} premium bonus(es) — ready to slot directly into the Map Device.",
                eval.tablet_highlights.len()
            )
        } else {
            "Safe Precursor Tablet with zero brick mods — ready to slot into the Map Device."
                .to_string()
        };
        return WaystoneCraftAdvice {
            action: "SLOT_NOW".to_string(),
            tag: "Ready to Slot".to_string(),
            orb_suggestion: None,
            reason,
        };
    }

    // Waystone with 0 brick mods
    if rarity_lo == "normal" && !eval.corrupted {
        return WaystoneCraftAdvice {
            action: "ALCHEMY_OR_REGAL".to_string(),
            tag: "Alchemy (or Transmute -> Regal)".to_string(),
            orb_suggestion: Some("Orb of Alchemy".to_string()),
            reason: "Normal Waystone — upgrade to Rare with an Orb of Alchemy (or Transmute -> Augment -> Regal) for Waystone sustain.".to_string(),
        };
    }
    if rarity_lo == "magic" && !eval.corrupted {
        return WaystoneCraftAdvice {
            action: "REGAL_EXALT".to_string(),
            tag: "Regal + Exalt".to_string(),
            orb_suggestion: Some("Regal Orb".to_string()),
            reason: "Clean Magic Waystone — upgrade to Rare with a Regal Orb (and optional Exalted Orbs) before running.".to_string(),
        };
    }
    if rarity_lo == "rare" && !eval.corrupted && affix_count < 6 {
        return WaystoneCraftAdvice {
            action: "EXALT_OR_RUN".to_string(),
            tag: "Exalt Open Mods or Run".to_string(),
            orb_suggestion: Some("Exalted Orb".to_string()),
            reason: format!(
                "Safe Rare Waystone with {}/6 mods — can Exalt open affix slots for extra Drop/Pack Size, or run as-is.",
                affix_count
            ),
        };
    }
    if !eval.warn_mods.is_empty() {
        return WaystoneCraftAdvice {
            action: "RUN_CAREFULLY".to_string(),
            tag: "Run Carefully".to_string(),
            orb_suggestion: None,
            reason: format!(
                "Zero brick mods, but {} warning mod(s) active — respect spacing, curses, and flasks.",
                eval.warn_mods.len()
            ),
        };
    }
    WaystoneCraftAdvice {
        action: "RUN_NOW".to_string(),
        tag: "Safe to Run".to_string(),
        orb_suggestion: None,
        reason: "Zero build-breaking or warning mods detected — safe to run immediately."
            .to_string(),
    }
}

/// Compiles a strict PoE 2 `!"a|b"` avoid regex containing ONLY the unique brick mod IDs
/// encountered in a scanned batch, sorted by `(tier severity desc, batch hit count desc)`.
pub fn compile_batch_avoid_regex(
    hit_mod_ids: &[(String, usize)],
    profile: &WaystoneProfileConfig,
    snap: &WaystoneBuildSnapshot,
    budget: u16,
) -> CompiledRegexResult {
    let eff_budget = if budget == 0 {
        profile.normalized_budget()
    } else {
        budget.max(16)
    };
    let max_chars = eff_budget as usize;
    let compact_50 = eff_budget <= 60;

    // Aggregate hit counts per unique mod ID
    let mut counts: HashMap<String, usize> = HashMap::new();
    for (id, cnt) in hit_mod_ids {
        let clean = id.trim().to_ascii_lowercase();
        if clean.is_empty() || *cnt == 0 {
            continue;
        }
        *counts.entry(clean).or_insert(0) += *cnt;
    }

    if counts.is_empty() {
        return CompiledRegexResult {
            mode: "waystones_batch".to_string(),
            part1: String::new(),
            part2: None,
            overflow_count: 0,
            char_count: 0,
            part2_char_count: 0,
            budget: eff_budget,
            included_ids: Vec::new(),
            part2_ids: Vec::new(),
            overflow_ids: Vec::new(),
            valid: true,
        };
    }

    let resolved = resolve_waystone_mods(snap, profile);
    let resolved_map: HashMap<&str, &ResolvedWaystoneMod> =
        resolved.iter().map(|m| (m.id.as_str(), m)).collect();

    // Tuple: (tier_severity, batch_hit_count, CandidateToken)
    let mut scored: Vec<(u8, usize, CandidateToken)> = Vec::new();
    for (mod_id, hit_count) in counts {
        if let Some(rm) = resolved_map.get(mod_id.as_str()) {
            let raw_tok = if compact_50 {
                rm.token_50.as_str()
            } else {
                rm.token_250.as_str()
            };
            if let Some(tok) = sanitize_catalog_token(raw_tok) {
                let tier_sev = rm.effective_tier as u8;
                scored.push((
                    tier_sev,
                    hit_count,
                    CandidateToken {
                        id: rm.id.clone(),
                        is_literal: !has_regex_metachars(&tok),
                        token: tok,
                        priority: tier_sev,
                        severity: rm.base_severity,
                    },
                ));
            }
        } else if mod_id == "tablet_deliriousness" {
            let raw_tok = if compact_50 { "deliri" } else { "deliriousness" };
            if let Some(tok) = sanitize_catalog_token(raw_tok) {
                let tier_sev = if profile.normalized_preset() == "strict_hc" {
                    DangerTier::Brick as u8
                } else {
                    DangerTier::Dangerous as u8
                };
                scored.push((
                    tier_sev,
                    hit_count,
                    CandidateToken {
                        id: mod_id,
                        is_literal: !has_regex_metachars(&tok),
                        token: tok,
                        priority: tier_sev,
                        severity: 85,
                    },
                ));
            }
        } else if mod_id == "tablet_boss_mod" {
            let raw_tok = if compact_50 {
                "onal mod"
            } else {
                "additional modifier"
            };
            if let Some(tok) = sanitize_catalog_token(raw_tok) {
                let tier_sev = DangerTier::Dangerous as u8;
                scored.push((
                    tier_sev,
                    hit_count,
                    CandidateToken {
                        id: mod_id,
                        is_literal: !has_regex_metachars(&tok),
                        token: tok,
                        priority: tier_sev,
                        severity: 70,
                    },
                ));
            }
        }
    }

    // Sort by (tier severity desc, batch hit count desc, base severity desc, shorter token asc, id asc)
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| b.2.severity.cmp(&a.2.severity))
            .then_with(|| a.2.token.chars().count().cmp(&b.2.token.chars().count()))
            .then_with(|| a.2.id.cmp(&b.2.id))
    });

    let raw_cands: Vec<CandidateToken> = scored.into_iter().map(|(_, _, c)| c).collect();
    let avoid_cands = dedup_and_prune_subsumed(raw_cands);

    let (p1_items, rem1) = pack_block_greedy(&avoid_cands, true, max_chars);
    let p1_toks: Vec<&str> = p1_items.iter().map(|c| c.token.as_str()).collect();
    let part1 = format_avoid_block(&p1_toks);

    let (p2_items, _rem2) = if rem1.is_empty() {
        (Vec::new(), Vec::new())
    } else {
        pack_block_greedy(&rem1, true, max_chars)
    };
    let part2 = if p2_items.is_empty() {
        None
    } else {
        let toks: Vec<&str> = p2_items.iter().map(|c| c.token.as_str()).collect();
        Some(format_avoid_block(&toks))
    };

    let char_count = part1.chars().count();
    let part2_char_count = part2.as_ref().map(|s| s.chars().count()).unwrap_or(0);
    let valid = validate_emitted_poe2_expr(&part1)
        && char_count <= max_chars
        && part2
            .as_ref()
            .map(|s| validate_emitted_poe2_expr(s) && s.chars().count() <= max_chars)
            .unwrap_or(true);

    CompiledRegexResult {
        mode: "waystones_batch".to_string(),
        part1,
        part2,
        overflow_count: rem1.len(),
        char_count,
        part2_char_count,
        budget: eff_budget,
        included_ids: p1_items.into_iter().map(|c| c.id).collect(),
        part2_ids: p2_items.into_iter().map(|c| c.id).collect(),
        overflow_ids: rem1.into_iter().map(|c| c.id).collect(),
        valid,
    }
}

/// Evaluates up to `MAX_BATCH_ITEMS` (60) Waystones and Precursor Tablets in one pass,
/// returning per-item craft advice, batch summary tallies, full-profile 50/250 regexes,
/// and minimal batch-only 50/250 brick-avoidance regexes.
pub fn evaluate_waystone_batch(
    items: &[String],
    snap: &WaystoneBuildSnapshot,
    profile: &WaystoneProfileConfig,
    class_name: &str,
    weapon_type: Option<&str>,
    dedupe: bool,
) -> WaystoneBatchResult {
    let mut seen: HashSet<String> = HashSet::new();
    let mut evaluated: Vec<WaystoneBatchItemResult> = Vec::new();
    let mut waystones = 0usize;
    let mut tablets = 0usize;
    let mut other = 0usize;
    let mut safe = 0usize;
    let mut risky = 0usize;
    let mut brick = 0usize;
    let mut needs_craft = 0usize;
    let mut drop_sum: u64 = 0;
    let mut pack_sum: u64 = 0;
    let mut brick_mod_counts: HashMap<String, (String, usize)> = HashMap::new();

    for raw in items {
        if evaluated.len() >= MAX_BATCH_ITEMS {
            break;
        }
        let normalized = raw.replace("\r\n", "\n");
        let trimmed = normalized.trim();
        if trimmed.is_empty() {
            continue;
        }
        if dedupe && !seen.insert(trimmed.to_string()) {
            continue;
        }

        let eval = evaluate_waystone_or_tablet(trimmed, snap, profile);
        let status = match eval.verdict.as_str() {
            "BRICK" => "BRICK",
            "CAUTION" => "RISKY",
            _ => "SAFE",
        }
        .to_string();
        let craft_advice = derive_waystone_craft_advice(&eval);

        if eval.is_waystone {
            waystones += 1;
            drop_sum += eval.waystone_drop_pct.max(0) as u64;
            pack_sum += eval.pack_size_pct.max(0) as u64;
        } else if eval.is_tablet {
            tablets += 1;
        } else {
            other += 1;
        }

        match status.as_str() {
            "BRICK" => brick += 1,
            "RISKY" => risky += 1,
            _ => safe += 1,
        }

        if matches!(
            craft_advice.action.as_str(),
            "IDENTIFY"
                | "TRANSMUTE_AUGMENT"
                | "AUGMENT"
                | "ALCHEMY_OR_REGAL"
                | "REGAL_EXALT"
                | "EXALT_OR_RUN"
        ) {
            needs_craft += 1;
        }

        let mut item_brick_seen: HashSet<&str> = HashSet::new();
        for bm in &eval.brick_mods {
            if item_brick_seen.insert(bm.id.as_str()) {
                let entry = brick_mod_counts
                    .entry(bm.id.clone())
                    .or_insert_with(|| (bm.label.clone(), 0));
                entry.1 += 1;
            }
        }

        let idx = evaluated.len();
        evaluated.push(WaystoneBatchItemResult {
            index: idx,
            status,
            eval,
            craft_advice,
        });
    }

    let avg_waystone_drop_pct = if waystones > 0 {
        ((drop_sum as f64) / (waystones as f64)).round() as u32
    } else {
        0
    };
    let avg_pack_size_pct = if waystones > 0 {
        ((pack_sum as f64) / (waystones as f64)).round() as u32
    } else {
        0
    };

    let mut top_brick_mods: Vec<WaystoneBatchModHit> = brick_mod_counts
        .into_iter()
        .map(|(id, (label, count))| WaystoneBatchModHit { id, label, count })
        .collect();
    top_brick_mods.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.id.cmp(&b.id)));

    let hit_pairs: Vec<(String, usize)> = top_brick_mods
        .iter()
        .map(|h| (h.id.clone(), h.count))
        .collect();

    let regex50 = compile_stash_regex("waystones", profile, snap, class_name, weapon_type, 50);
    let regex250 = compile_stash_regex("waystones", profile, snap, class_name, weapon_type, 250);
    let batch_only_regex50 = compile_batch_avoid_regex(&hit_pairs, profile, snap, 50);
    let batch_only_regex250 = compile_batch_avoid_regex(&hit_pairs, profile, snap, 250);

    WaystoneBatchResult {
        ok: true,
        summary: WaystoneBatchSummary {
            total: evaluated.len(),
            waystones,
            tablets,
            other,
            safe,
            risky,
            brick,
            needs_craft,
            avg_waystone_drop_pct,
            avg_pack_size_pct,
            top_brick_mods,
        },
        items: evaluated,
        regex50,
        regex250,
        batch_only_regex50,
        batch_only_regex250,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ci_witch_snapshot() -> WaystoneBuildSnapshot {
        WaystoneBuildSnapshot {
            life: 1.0,
            energy_shield: 6200.0,
            armour: 200.0,
            phys_damage_reduction: 2.0,
            evasion: 400.0,
            evade_chance: 5.0,
            block_chance: 45.0,
            es_recharge_rate: 1200.0,
            fire_res: 75.0,
            cold_res: 75.0,
            light_res: 75.0,
            chaos_res: 100.0, // CI Chaos Immune
            fire_res_over_cap: 40.0,
            cold_res_over_cap: 42.0,
            light_res_over_cap: 38.0,
            fire_max_hit: 11000.0,
            cold_max_hit: 11000.0,
            light_max_hit: 11000.0,
            chaos_max_hit: 999999.0,
            worst_max_hit: 6200.0,
            life_leech_rate: 0.0,
            mana_leech_rate: 0.0,
            life_regen: 0.0,
            mana_regen: 95.0,
            mana_cost_per_sec: 35.0,
            mana_sustain_net: 60.0,
            crit_chance: 8.0,
            crit_multiplier: 1.8,
            ele_pen_max: 0.0,
            ele_dps_share: 0.15, // Minion/Chaos
            use_frenzy_charges: false,
            use_power_charges: false,
            use_endurance_charges: false,
            has_pob_data: true,
        }
    }

    fn high_evasion_gemling_snapshot() -> WaystoneBuildSnapshot {
        WaystoneBuildSnapshot {
            life: 2400.0,
            energy_shield: 0.0,
            armour: 350.0,
            phys_damage_reduction: 6.0,
            evasion: 14500.0,
            evade_chance: 74.0,
            block_chance: 0.0,
            es_recharge_rate: 0.0,
            fire_res: 75.0,
            cold_res: 75.0,
            light_res: 75.0,
            chaos_res: 5.0, // Low chaos res!
            fire_res_over_cap: 18.0,
            cold_res_over_cap: 20.0,
            light_res_over_cap: 15.0,
            fire_max_hit: 5200.0,
            cold_max_hit: 5200.0,
            light_max_hit: 5200.0,
            chaos_max_hit: 2520.0,
            worst_max_hit: 2520.0,
            life_leech_rate: 120.0,
            mana_leech_rate: 110.0,
            life_regen: 25.0,
            mana_regen: 40.0,
            mana_cost_per_sec: 95.0, // Rapid Shot real burn!
            mana_sustain_net: 55.0,
            crit_chance: 7.0,
            crit_multiplier: 2.0,
            ele_pen_max: 35.0,
            ele_dps_share: 0.85,
            use_frenzy_charges: true,
            use_power_charges: false,
            use_endurance_charges: false,
            has_pob_data: true,
        }
    }

    #[test]
    fn catalog_has_all_17_mods_and_tokens_match_verbatim_poe2_strings() {
        assert_eq!(WAYSTONE_MOD_CATALOG.len(), 17);
        let samples: &[(&str, &str)] = &[
            ("less_recovery", "Players have 40% less Recovery Rate of Life and Energy Shield"),
            ("cannot_leech", "Monsters cannot be Leeched from"),
            ("mana_siphoning", "Area has patches of Mana Siphoning Ground"),
            ("ele_weakness", "Players are periodically Cursed with Elemental Weakness"),
            ("minus_max_res", "-12% maximum Player Resistances"),
            ("ele_penetration", "Monster Damage Penetrates 20% Elemental Resistances"),
            ("extra_chaos", "Monsters deal 28% of Damage as Extra Chaos"),
            ("break_armour", "Monsters Break Armour equal to 30% of Physical Damage dealt"),
            ("less_evasion_acc", "Players have 30% less Evasion"),
            ("ignited_ground", "Area has patches of Ignited Ground"),
            ("reduced_crit_taken", "Monsters take 35% reduced Extra Damage from Critical Hits"),
            ("monster_ele_res", "+40% Monster Elemental Resistances"),
            ("temp_chains", "Players are periodically Cursed with Temporal Chains"),
            ("steal_charges", "Monsters have 25% chance to steal Power, Frenzy and Endurance charges on Hit"),
            ("monster_crit", "Monsters have 250% increased Critical Hit Chance"),
            ("no_damage_3s", "Players and their Minions deal no damage for 3 out of every 10 seconds"),
            ("extra_proj_speed", "Monsters fire 2 additional Projectiles"),
        ];

        for (id, verbatim) in samples {
            let def = WAYSTONE_MOD_CATALOG
                .iter()
                .find(|m| m.id == *id)
                .unwrap_or_else(|| panic!("missing catalog mod {}", id));
            let re_full = Regex::new(def.match_regex).unwrap();
            assert!(
                re_full.is_match(verbatim),
                "match_regex for {} failed on '{}'",
                id,
                verbatim
            );
            let re_50 = Regex::new(&format!("(?i){}", def.token_50)).unwrap();
            assert!(
                re_50.is_match(verbatim),
                "token_50 '{}' for {} did not match '{}'",
                def.token_50,
                id,
                verbatim
            );
            let re_250 = Regex::new(&format!("(?i){}", def.token_250)).unwrap();
            assert!(
                re_250.is_match(verbatim),
                "token_250 '{}' for {} did not match '{}'",
                def.token_250,
                id,
                verbatim
            );
        }
    }

    #[test]
    fn ci_witch_scoring_extra_chaos_safe_ignited_ground_and_less_recovery_brick() {
        let snap = ci_witch_snapshot();
        let profile = WaystoneProfileConfig::default();
        let resolved = resolve_waystone_mods(&snap, &profile);
        let tier_of = |id: &str| {
            resolved
                .iter()
                .find(|m| m.id == id)
                .unwrap()
                .effective_tier
        };

        assert_eq!(tier_of("extra_chaos"), DangerTier::Safe);
        assert_eq!(tier_of("ignited_ground"), DangerTier::Brick);
        assert_eq!(tier_of("less_recovery"), DangerTier::Brick);
        assert_eq!(tier_of("mana_siphoning"), DangerTier::Brick);
        assert_eq!(tier_of("cannot_leech"), DangerTier::Safe);
        assert_eq!(tier_of("ele_weakness"), DangerTier::Safe);
        assert_eq!(tier_of("break_armour"), DangerTier::Safe);
        assert_eq!(tier_of("less_evasion_acc"), DangerTier::Safe);
        assert_eq!(tier_of("steal_charges"), DangerTier::Safe);
    }

    #[test]
    fn high_evasion_gemling_scoring_matches_exact_mechanics() {
        let snap = high_evasion_gemling_snapshot();
        let profile = WaystoneProfileConfig::default();
        let resolved = resolve_waystone_mods(&snap, &profile);
        let tier_of = |id: &str| {
            resolved
                .iter()
                .find(|m| m.id == id)
                .unwrap()
                .effective_tier
        };

        assert_eq!(tier_of("break_armour"), DangerTier::Safe);
        assert_eq!(tier_of("less_evasion_acc"), DangerTier::Brick);
        assert_eq!(tier_of("extra_chaos"), DangerTier::Brick);
        assert_eq!(tier_of("cannot_leech"), DangerTier::Brick);
        assert_eq!(tier_of("steal_charges"), DangerTier::Brick);
        assert_eq!(tier_of("ignited_ground"), DangerTier::Caution);
        assert_eq!(tier_of("monster_ele_res"), DangerTier::Safe); // 35% pen >= 30%
        assert_eq!(tier_of("reduced_crit_taken"), DangerTier::Safe);
    }

    #[test]
    fn strict_hc_and_user_overrides_work_cleanly() {
        let snap = ci_witch_snapshot();
        let mut profile = WaystoneProfileConfig {
            preset: "strict_hc".to_string(),
            ..Default::default()
        };
        let hc_resolved = resolve_waystone_mods(&snap, &profile);
        assert_eq!(
            hc_resolved.iter().find(|m| m.id == "extra_proj_speed").unwrap().effective_tier,
            DangerTier::Brick
        );
        assert_eq!(
            hc_resolved.iter().find(|m| m.id == "monster_crit").unwrap().effective_tier,
            DangerTier::Brick
        );

        // User override always wins over auto & preset!
        profile
            .overrides
            .insert("extra_proj_speed".to_string(), "safe".to_string());
        profile
            .overrides
            .insert("temp_chains".to_string(), "brick".to_string());
        let ov_resolved = resolve_waystone_mods(&snap, &profile);
        let proj = ov_resolved.iter().find(|m| m.id == "extra_proj_speed").unwrap();
        let tc = ov_resolved.iter().find(|m| m.id == "temp_chains").unwrap();
        assert_eq!(proj.effective_tier, DangerTier::Safe);
        assert!(proj.is_override);
        assert_eq!(tc.effective_tier, DangerTier::Brick);
        assert!(tc.is_override);
    }

    #[test]
    fn compiled_50_char_waystone_regex_never_exceeds_budget_and_uses_valid_poe2_negation() {
        let snap = high_evasion_gemling_snapshot();
        let mut profile = WaystoneProfileConfig {
            preset: "strict_hc".to_string(),
            want_mods: vec!["pack_size".to_string(), "rarity".to_string()],
            regex_budget: 50,
            ..Default::default()
        };
        profile
            .overrides
            .insert("temp_chains".to_string(), "brick".to_string());

        let res = compile_stash_regex("waystones", &profile, &snap, "Mercenary", Some("Crossbow"), 50);
        assert!(res.valid, "regex must validate: {:?}", res);
        assert!(
            res.part1.chars().count() <= 50,
            "part1 exceeded 50 chars: '{}' ({})",
            res.part1,
            res.part1.chars().count()
        );
        assert!(res.part1.contains("!\""), "must use PoE 2 !\"...\" negation: {}", res.part1);
        assert!(!res.part1.contains("\"!"), "must NEVER emit broken \"!... syntax: {}", res.part1);
        assert!(res.part1.starts_with('"'), "want block precedes avoid block: {}", res.part1);
        assert!(
            res.included_ids.contains(&"temp_chains".to_string()),
            "User Force Brick must be packed into part1 first: {:?}",
            res.included_ids
        );

        if let Some(ref p2) = res.part2 {
            assert!(
                p2.chars().count() <= 50,
                "part2 exceeded 50 chars: '{}' ({})",
                p2,
                p2.chars().count()
            );
            assert!(p2.starts_with("!\""), "part2 must use !\"...\" negation: {}", p2);
            assert!(res.overflow_count > 0);
        }

        // Verify 250-char mode fits cleanly as well
        let res250 = compile_stash_regex("waystones", &profile, &snap, "Mercenary", Some("Crossbow"), 250);
        assert!(res250.valid);
        assert!(res250.part1.chars().count() <= 250);
        assert!(res250.part1.contains("temporal chains"));
    }

    #[test]
    fn vendor_regex_50_and_250_respect_budget_across_classes() {
        let snap = WaystoneBuildSnapshot::default();
        let profile = WaystoneProfileConfig::default();
        for (cls, wep) in [
            ("Mercenary", Some("Crossbow")),
            ("Witch", Some("Sceptre")),
            ("Sorceress", Some("Wand")),
            ("Monk", Some("Quarterstaff")),
            ("Warrior", Some("Two Hand Mace")),
            ("Ranger", Some("Bow")),
            ("Huntress", Some("Spear")),
            ("Druid", Some("Talisman")),
        ] {
            let r50 = compile_stash_regex("vendors", &profile, &snap, cls, wep, 50);
            assert!(r50.valid, "50-char vendor invalid for {}: {:?}", cls, r50);
            assert!(
                r50.part1.chars().count() <= 50,
                "50-char vendor overflow for {}: {}",
                cls,
                r50.part1
            );
            let r250 = compile_stash_regex("vendors", &profile, &snap, cls, wep, 250);
            assert!(r250.valid, "250-char vendor invalid for {}: {:?}", cls, r250);
            assert!(r250.part1.chars().count() <= 250);
        }
    }

    #[test]
    fn evaluate_waystone_and_precursor_tablet_end_to_end() {
        let gemling = high_evasion_gemling_snapshot();
        let profile = WaystoneProfileConfig::default();

        let waystone_txt = r#"Item Class: Waystones
Rarity: Rare
Blight Spire
Waystone (Tier 15)
--------
Waystone Tier: 15
Revives Available: 2
Monster Pack Size: +24% (augmented)
Item Rarity: +85% (augmented)
Item Quantity: +32% (augmented)
Waystone Drop Chance: +240% (augmented)
--------
Item Level: 79
--------
{ Prefix Modifier "Fecund" (Tier: 1) }
Monsters deal 28% of Damage as Extra Chaos
{ Suffix Modifier "of Draining" (Tier: 1) }
Monsters cannot be Leeched from
Players are periodically Cursed with Temporal Chains
--------
Corrupted"#;

        let eval = evaluate_waystone_or_tablet(waystone_txt, &gemling, &profile);
        assert!(eval.is_waystone);
        assert!(!eval.is_tablet);
        assert_eq!(eval.tier, 15);
        assert_eq!(eval.waystone_drop_pct, 240);
        assert_eq!(eval.pack_size_pct, 24);
        assert_eq!(eval.item_rarity_pct, 85);
        assert_eq!(eval.item_quantity_pct, 32);
        assert_eq!(eval.revives_available, Some(2));
        assert_eq!(eval.prefix_count, Some(1));
        assert_eq!(eval.suffix_count, Some(1));
        assert!(eval.corrupted);
        assert_eq!(eval.verdict, "BRICK");
        assert_eq!(eval.brick_mods.len(), 2); // extra_chaos + cannot_leech
        assert_eq!(eval.warn_mods.len(), 1); // temp_chains
        assert!(eval.suggested_action.contains("CORRUPTED BRICK"));

        // Same Waystone evaluated for CI Witch -> Extra Chaos & Cannot Leech are SAFE!
        let witch = ci_witch_snapshot();
        let eval_witch = evaluate_waystone_or_tablet(waystone_txt, &witch, &profile);
        assert_eq!(eval_witch.verdict, "CAUTION");
        assert!(eval_witch.brick_mods.is_empty());
        assert_eq!(eval_witch.safe_mods.len(), 2);

        // Precursor Tablet evaluation
        let tablet_txt = r#"Item Class: Tablet
Rarity: Magic
Bountiful Breach Precursor Tablet of the Hoard
--------
Uses Remaining: 10
--------
Item Level: 80
--------
9 Maps in Range are Irradiated
8% increased Quantity of Items found in your Maps
18% increased Rarity of Items found in your Maps
Areas which contain Breaches have 20% chance to contain an additional Breach
--------
Can be used in a Completed Tower on your Atlas."#;

        let teval = evaluate_waystone_or_tablet(tablet_txt, &gemling, &profile);
        assert!(teval.is_tablet);
        assert!(!teval.is_waystone);
        assert_eq!(teval.item_kind, "tablet");
        assert_eq!(teval.tablet_type.as_deref(), Some("Breach"));
        assert_eq!(teval.tablet_uses, Some(10));
        assert_eq!(teval.tablet_maps_in_range, Some(9));
        assert_eq!(teval.item_quantity_pct, 8);
        assert_eq!(teval.item_rarity_pct, 18);
        assert!(teval.tablet_highlights.len() >= 3);
        assert_eq!(teval.verdict, "SAFE");
    }

    #[test]
    fn accuracy_only_downgrades_from_brick_to_dangerous_for_evasion_build() {
        let gemling = high_evasion_gemling_snapshot();
        let profile = WaystoneProfileConfig::default();

        let acc_ws = r#"Item Class: Waystones
Rarity: Magic
Waystone (Tier 14)
--------
Waystone Tier: 14
--------
Monsters have 40% increased Accuracy Rating"#;

        let ev = evaluate_waystone_or_tablet(acc_ws, &gemling, &profile);
        assert_eq!(ev.verdict, "CAUTION");
        assert!(ev.brick_mods.is_empty());
        assert_eq!(ev.warn_mods.len(), 1);
        assert_eq!(ev.warn_mods[0].tier, DangerTier::Dangerous);
    }

    #[test]
    fn boss_rush_armour_crit_ele_res_stash_mode_and_nan_guards() {
        // 1. Armour Titan + High Crit + Pure Ele w/ Low Pen
        let titan = WaystoneBuildSnapshot {
            life: 3600.0,
            energy_shield: 0.0,
            armour: 14000.0,
            phys_damage_reduction: 58.0,
            evasion: 400.0,
            evade_chance: 4.0,
            block_chance: 20.0,
            fire_res: 75.0,
            cold_res: 75.0,
            light_res: 75.0,
            chaos_res: 50.0,
            fire_res_over_cap: 30.0,
            cold_res_over_cap: 30.0,
            light_res_over_cap: 30.0,
            fire_max_hit: 6200.0,
            cold_max_hit: 6200.0,
            light_max_hit: 6200.0,
            chaos_max_hit: 4800.0,
            worst_max_hit: 5800.0,
            crit_chance: 55.0,
            crit_multiplier: 3.4,
            ele_dps_share: 0.90,
            ele_pen_max: 5.0,
            has_pob_data: true,
            ..Default::default()
        };

        let auto_cfg = WaystoneProfileConfig::default();
        let auto_res = resolve_waystone_mods(&titan, &auto_cfg);
        let tier = |res: &[ResolvedWaystoneMod], id: &str| {
            res.iter().find(|m| m.id == id).unwrap().effective_tier
        };
        assert_eq!(tier(&auto_res, "break_armour"), DangerTier::Brick);
        assert_eq!(tier(&auto_res, "less_evasion_acc"), DangerTier::Safe);
        assert_eq!(tier(&auto_res, "reduced_crit_taken"), DangerTier::Brick);
        assert_eq!(tier(&auto_res, "monster_ele_res"), DangerTier::Brick);
        assert_eq!(tier(&auto_res, "minus_max_res"), DangerTier::Dangerous); // 6200 >= 5500

        // Boss Rush escalates minus_max_res (<7000) and monster_crit (<6500) to Brick!
        let boss_cfg = WaystoneProfileConfig {
            preset: "boss_rush".to_string(),
            ..Default::default()
        };
        let boss_res = resolve_waystone_mods(&titan, &boss_cfg);
        assert_eq!(tier(&boss_res, "minus_max_res"), DangerTier::Brick);
        assert_eq!(tier(&boss_res, "ele_penetration"), DangerTier::Brick);
        assert_eq!(tier(&boss_res, "monster_crit"), DangerTier::Brick);

        // 2. Stash mode defaults (Salvage Bench) + custom unsafe metachar escaping & subsumption
        let stash50 = compile_stash_regex("stash", &auto_cfg, &titan, "Warrior", None, 50);
        assert!(stash50.valid);
        assert_eq!(stash50.part1, "\"lity:|kets:\"");

        let custom_cfg = WaystoneProfileConfig {
            want_mods: vec![
                "crit".to_string(),
                "from crit".to_string(), // subsumed by "crit"!
                "bad(unclosed[regex".to_string(),
            ],
            ..Default::default()
        };
        let stash_custom = compile_stash_regex("stash", &custom_cfg, &titan, "Warrior", None, 250);
        assert!(stash_custom.valid);
        assert!(stash_custom.part1.contains("crit"));
        assert!(!stash_custom.part1.contains("from crit"));

        // 3. NaN/Inf safety: never panics or breaks regex validity
        let nan_snap = WaystoneBuildSnapshot {
            life: f64::NAN,
            energy_shield: f64::INFINITY,
            chaos_res: f64::NEG_INFINITY,
            crit_chance: f64::NAN,
            crit_multiplier: f64::INFINITY,
            has_pob_data: true,
            ..Default::default()
        };
        let nan_regex = compile_stash_regex("waystones", &auto_cfg, &nan_snap, "Witch", None, 50);
        assert!(nan_regex.valid);
        assert!(nan_regex.part1.chars().count() <= 50);
    }

    #[test]
    fn p0_5_tokens_prevent_false_positives_and_match_both_halves_at_50_chars() {
        let token_of = |id: &str| {
            WAYSTONE_MOD_CATALOG
                .iter()
                .find(|m| m.id == id)
                .unwrap()
                .token_50
        };

        // temp_chains ("l chai") must match Temporal Chains but NOT "Tempest Spire" or "Temple"
        let re_tc = Regex::new(&format!("(?i){}", token_of("temp_chains"))).unwrap();
        assert!(re_tc.is_match("Players are periodically Cursed with Temporal Chains"));
        assert!(!re_tc.is_match("Tempest Spire"));
        assert!(!re_tc.is_match("Temple of Chaos"));

        // steal_charges ("eal p") must match steal Power/Frenzy/Endurance but NOT beneficial Eaten Souls
        let re_sc = Regex::new(&format!("(?i){}", token_of("steal_charges"))).unwrap();
        assert!(re_sc.is_match("Monsters have 25% chance to steal Power, Frenzy and Endurance charges on Hit"));
        assert!(!re_sc.is_match("Players steal the Eaten Souls of Slain Rare Monsters in Area"));

        // less_evasion_acc ("s evas|d accu") must match BOTH less Evasion AND verbatim increased Accuracy Rating
        let re_eva = Regex::new(&format!("(?i){}", token_of("less_evasion_acc"))).unwrap();
        assert!(re_eva.is_match("Players have 30% less Evasion"));
        assert!(re_eva.is_match("Monsters have 40% increased Accuracy Rating"));

        // extra_proj_speed ("l proj|k, cas") must match BOTH additional Projectiles AND verbatim Attack, Cast and Movement Speed
        let re_ps = Regex::new(&format!("(?i){}", token_of("extra_proj_speed"))).unwrap();
        assert!(re_ps.is_match("Monsters fire 2 additional Projectiles"));
        assert!(re_ps.is_match("Monsters have 25% increased Attack, Cast and Movement Speed"));
    }

    #[test]
    fn p1_13_ignited_ground_bricks_ci_and_es_core_even_with_life_regen_suffix() {
        let profile = WaystoneProfileConfig::default();

        // 1. CI Witch with an incidental +50/s Life Regen ring suffix -> MUST still Brick!
        let mut ci = ci_witch_snapshot();
        ci.life_regen = 50.0;
        let ci_res = resolve_waystone_mods(&ci, &profile);
        assert_eq!(
            ci_res.iter().find(|m| m.id == "ignited_ground").unwrap().effective_tier,
            DangerTier::Brick
        );

        // 2. ES-core build (3000 ES vs 1500 Life) with 120/s Life Regen -> MUST still Brick!
        let es_core = WaystoneBuildSnapshot {
            life: 1500.0,
            energy_shield: 3000.0,
            es_recharge_rate: 900.0,
            life_regen: 120.0,
            has_pob_data: true,
            ..Default::default()
        };
        let es_res = resolve_waystone_mods(&es_core, &profile);
        assert_eq!(
            es_res.iter().find(|m| m.id == "ignited_ground").unwrap().effective_tier,
            DangerTier::Brick
        );

        // 3. Hybrid build (2000 Life, 2000 ES): 35/s Life Regen (< 3% of 2000 = 60/s) -> Brick; 80/s -> Caution
        let mut hybrid = WaystoneBuildSnapshot {
            life: 2000.0,
            energy_shield: 2000.0,
            es_recharge_rate: 600.0,
            life_regen: 35.0,
            has_pob_data: true,
            ..Default::default()
        };
        let hyb_low = resolve_waystone_mods(&hybrid, &profile);
        assert_eq!(
            hyb_low.iter().find(|m| m.id == "ignited_ground").unwrap().effective_tier,
            DangerTier::Brick
        );
        hybrid.life_regen = 80.0;
        let hyb_high = resolve_waystone_mods(&hybrid, &profile);
        assert_eq!(
            hyb_high.iter().find(|m| m.id == "ignited_ground").unwrap().effective_tier,
            DangerTier::Caution
        );

        // 4. P2: score_cannot_leech with 0 life regen does not falsely claim "covered by Regen"
        let low_leech = WaystoneBuildSnapshot {
            life: 2500.0,
            life_leech_rate: 5.0,
            life_regen: 0.0,
            has_pob_data: true,
            ..Default::default()
        };
        let ll_res = resolve_waystone_mods(&low_leech, &profile);
        let cl = ll_res.iter().find(|m| m.id == "cannot_leech").unwrap();
        assert_eq!(cl.effective_tier, DangerTier::Caution);
        assert!(cl.reason.contains("low leech reliance"), "got: {}", cl.reason);
        assert!(!cl.reason.contains("covered by Regen"));
    }

    #[test]
    fn p2_compile_stash_regex_reclaims_unused_budget_and_populates_want_part2_ids() {
        // Build with minimal avoid bricks: override all non-no_damage_3s bricks/warns to safe
        let snap = ci_witch_snapshot();
        let mut profile = WaystoneProfileConfig {
            preset: "auto_pob2".to_string(),
            want_mods: vec![
                "pack_size".to_string(),
                "rarity".to_string(),
                "quantity".to_string(),
                "more_waystones".to_string(),
                "rare_monsters".to_string(),
                "magic_monsters".to_string(),
                "delirious".to_string(),
                "breach".to_string(),
            ],
            regex_budget: 50,
            ..Default::default()
        };
        for m in WAYSTONE_MOD_CATALOG {
            if m.id != "no_damage_3s" {
                profile.overrides.insert(m.id.to_string(), "safe".to_string());
            }
        }

        let res = compile_stash_regex("waystones", &profile, &snap, "Witch", Some("Sceptre"), 50);
        assert!(res.valid);
        assert!(res.part1.chars().count() <= 50);
        // Only 1 short avoid token (`!"no dam"`, 9 chars) -> want dynamically reclaims > 25 chars (fits >= 5 want mods!)
        let want_in_p1 = res.included_ids.iter().filter(|id| id.starts_with("want:")).count();
        assert!(
            want_in_p1 >= 5,
            "expected dynamic budget reclamation to fit >=5 want mods in part1, got {} ({:?}, part1='{}')",
            want_in_p1,
            res.included_ids,
            res.part1
        );
        assert!(res.included_ids.contains(&"no_damage_3s".to_string()));
        // Remaining want mods overflow into part2 AND part2_ids MUST be populated!
        assert!(res.part2.is_some(), "remaining want mods should spill into part2");
        assert!(
            !res.part2_ids.is_empty(),
            "part2_ids must be populated when part2 comes from want_p2 overflow"
        );
        assert!(res.part2_ids.iter().all(|id| id.starts_with("want:")));
    }

    #[test]
    fn v810_batch_waystone_craft_advice_and_brick_only_regex() {
        let gemling = high_evasion_gemling_snapshot();
        let profile = WaystoneProfileConfig::default();

        // 1. Normal Waystone -> SAFE, ALCHEMY_OR_REGAL
        let ws_normal = r#"Item Class: Waystones
Rarity: Normal
Waystone (Tier 15)
--------
Waystone Tier: 15
--------
Item Level: 79"#;

        // 2. Magic Waystone (1 warning mod: Accuracy alone -> CAUTION/RISKY, REGAL_EXALT)
        let ws_magic = r#"Item Class: Waystones
Rarity: Magic
Waystone (Tier 14)
--------
Waystone Tier: 14
Waystone Drop Chance: +90% (augmented)
Monster Pack Size: +10% (augmented)
--------
Monsters have 40% increased Accuracy Rating"#;

        // 3. Rare Waystone with 4 mods (open affixes, 0 bricks/warns -> SAFE, EXALT_OR_RUN)
        let ws_rare_open = r#"Item Class: Waystones
Rarity: Rare
Dread Spire
Waystone (Tier 15)
--------
Waystone Tier: 15
Waystone Drop Chance: +180% (augmented)
Monster Pack Size: +20% (augmented)
--------
Item Level: 79
--------
{ Prefix Modifier "Fecund" (Tier: 1) }
20% increased Monster Life
{ Prefix Modifier "Armoured" (Tier: 1) }
25% increased Monster Armour
{ Suffix Modifier "of Frenzy" (Tier: 1) }
Monsters gain Frenzy Charges on Death
{ Suffix Modifier "of Area" (Tier: 1) }
Monsters have 20% increased Area of Effect"#;

        // 4. Corrupted Bricked Waystone (Extra Chaos + Cannot Leech -> BRICK, VENDOR_OR_STASH)
        let ws_corrupted_brick = r#"Item Class: Waystones
Rarity: Rare
Blight Spire
Waystone (Tier 15)
--------
Waystone Tier: 15
Waystone Drop Chance: +250% (augmented)
Monster Pack Size: +30% (augmented)
--------
Item Level: 79
--------
Monsters deal 28% of Damage as Extra Chaos
Monsters cannot be Leeched from
--------
Corrupted"#;

        // 5. Magic Precursor Tablet with only 1 mod -> SAFE, AUGMENT
        let tablet_one_mod = r#"Item Class: Tablet
Rarity: Magic
Bountiful Breach Precursor Tablet
--------
Uses Remaining: 10
--------
Item Level: 80
--------
9 Maps in Range are Irradiated
8% increased Quantity of Items found in your Maps
--------
Can be used in a Completed Tower on your Atlas."#;

        let batch = evaluate_waystone_batch(
            &[
                ws_normal.to_string(),
                ws_magic.to_string(),
                ws_rare_open.to_string(),
                ws_corrupted_brick.to_string(),
                tablet_one_mod.to_string(),
            ],
            &gemling,
            &profile,
            "Mercenary",
            Some("Crossbow"),
            true,
        );

        assert!(batch.ok);
        assert_eq!(batch.summary.total, 5);
        assert_eq!(batch.summary.waystones, 4);
        assert_eq!(batch.summary.tablets, 1);
        assert_eq!(batch.summary.other, 0);
        assert_eq!(batch.summary.safe, 3);
        assert_eq!(batch.summary.risky, 1);
        assert_eq!(batch.summary.brick, 1);
        assert_eq!(batch.summary.needs_craft, 4); // Normal + Magic + Rare(4/6) + Magic Tablet(1/2)
        // Average drop across 4 waystones: (0 + 90 + 180 + 250) / 4 = 130
        assert_eq!(batch.summary.avg_waystone_drop_pct, 130);
        // Average pack across 4 waystones: (0 + 10 + 20 + 30) / 4 = 15
        assert_eq!(batch.summary.avg_pack_size_pct, 15);

        assert_eq!(batch.items[0].status, "SAFE");
        assert_eq!(batch.items[0].craft_advice.action, "ALCHEMY_OR_REGAL");
        assert_eq!(batch.items[0].craft_advice.orb_suggestion.as_deref(), Some("Orb of Alchemy"));

        assert_eq!(batch.items[1].status, "RISKY");
        assert_eq!(batch.items[1].craft_advice.action, "REGAL_EXALT");

        assert_eq!(batch.items[2].status, "SAFE");
        assert_eq!(batch.items[2].craft_advice.action, "EXALT_OR_RUN");

        assert_eq!(batch.items[3].status, "BRICK");
        assert_eq!(batch.items[3].craft_advice.action, "VENDOR_OR_STASH");
        assert!(batch.items[3].craft_advice.orb_suggestion.is_none());

        assert_eq!(batch.items[4].status, "SAFE");
        assert_eq!(batch.items[4].craft_advice.action, "AUGMENT");
        assert_eq!(batch.items[4].craft_advice.orb_suggestion.as_deref(), Some("Orb of Augmentation"));

        // Batch-only regex must validate, fit <= 50 chars, use PoE 2 !"..." syntax,
        // and include ONLY the 2 batch brick mods (extra_chaos, cannot_leech), NOT unrelated bricks like steal_charges!
        assert!(batch.batch_only_regex50.valid);
        assert!(batch.batch_only_regex50.part1.chars().count() <= 50);
        assert!(batch.batch_only_regex50.part1.starts_with("!\""));
        assert!(!batch.batch_only_regex50.part1.contains("\"!"));
        assert_eq!(batch.batch_only_regex50.included_ids.len(), 2);
        assert!(batch.batch_only_regex50.included_ids.contains(&"extra_chaos".to_string()));
        assert!(batch.batch_only_regex50.included_ids.contains(&"cannot_leech".to_string()));
        assert!(!batch.batch_only_regex50.included_ids.contains(&"steal_charges".to_string()));
        assert!(!batch.batch_only_regex50.included_ids.contains(&"less_evasion_acc".to_string()));

        assert!(batch.batch_only_regex250.valid);
        assert!(batch.batch_only_regex250.part1.chars().count() <= 250);
        assert!(batch.batch_only_regex250.part1.contains("extra chaos"));
        assert!(batch.batch_only_regex250.part1.contains("cannot be leeched"));
    }

    #[test]
    fn v810_batch_waystone_dedupe_and_cap_60() {
        let gemling = high_evasion_gemling_snapshot();
        let profile = WaystoneProfileConfig::default();

        let dup_ws = "Item Class: Waystones\nRarity: Normal\nWaystone (Tier 15)\n--------\nWaystone Tier: 15";
        let dup_ws_crlf = "Item Class: Waystones\r\nRarity: Normal\r\nWaystone (Tier 15)\r\n--------\r\nWaystone Tier: 15";
        let other_ws = "Item Class: Waystones\nRarity: Normal\nWaystone (Tier 14)\n--------\nWaystone Tier: 14";

        let deduped = evaluate_waystone_batch(
            &[dup_ws.to_string(), dup_ws_crlf.to_string(), other_ws.to_string()],
            &gemling,
            &profile,
            "Mercenary",
            Some("Crossbow"),
            true,
        );
        assert_eq!(deduped.summary.total, 2);
        assert_eq!(deduped.items.len(), 2);

        let not_deduped = evaluate_waystone_batch(
            &[dup_ws.to_string(), dup_ws_crlf.to_string(), other_ws.to_string()],
            &gemling,
            &profile,
            "Mercenary",
            Some("Crossbow"),
            false,
        );
        assert_eq!(not_deduped.summary.total, 3);
        assert_eq!(not_deduped.items.len(), 3);

        // 75 distinct items must hard-cap at MAX_BATCH_ITEMS (60)
        let many: Vec<String> = (1..=75)
            .map(|i| {
                format!(
                    "Item Class: Waystones\nRarity: Rare\nMap {}\nWaystone (Tier 15)\n--------\nWaystone Tier: 15\nWaystone Drop Chance: +{}%",
                    i,
                    100 + i
                )
            })
            .collect();
        let capped = evaluate_waystone_batch(&many, &gemling, &profile, "Mercenary", Some("Crossbow"), true);
        assert_eq!(capped.summary.total, MAX_BATCH_ITEMS);
        assert_eq!(capped.items.len(), MAX_BATCH_ITEMS);
        assert_eq!(capped.items.last().unwrap().index, MAX_BATCH_ITEMS - 1);
    }

    #[test]
    fn v840_ctrl_alt_c_attached_roll_ranges_strip_cleanly_while_keeping_affix_counts() {
        let gemling = high_evasion_gemling_snapshot();
        let profile = WaystoneProfileConfig::default();
        let ctrl_alt_c_ws = concat!(
            "Item Class: Waystones\n",
            "Rarity: Rare\n",
            "Dread Spire\n",
            "Waystone (Tier 15)\n",
            "--------\n",
            "Waystone Tier: 15\n",
            "Waystone Drop Chance: +185(160-200)%\n",
            "Monster Pack Size: +32(25-35)%\n",
            "Item Rarity: +74(60-85)%\n",
            "Item Quantity: +24(20-30)%\n",
            "--------\n",
            "{ Prefix Modifier \"Chaotic\" (Tier: 1) }\n",
            "Monsters deal 28(26-30)% of Damage as Extra Chaos\n",
            "{ Suffix Modifier \"Precision\" (Tier: 1) }\n",
            "Monsters have 300(260-320)% increased Critical Hit Chance\n",
            "{ Suffix Modifier \"Vulnerable\" (Tier: 1) }\n",
            "Players have -12(-15--10)% to all Maximum Resistances\n",
        );

        let ev = evaluate_waystone_or_tablet(ctrl_alt_c_ws, &gemling, &profile);
        assert!(ev.is_waystone);
        assert_eq!(ev.tier, 15);
        assert_eq!(ev.waystone_drop_pct, 185);
        assert_eq!(ev.pack_size_pct, 32);
        assert_eq!(ev.item_rarity_pct, 74);
        assert_eq!(ev.item_quantity_pct, 24);
        assert_eq!(ev.prefix_count, Some(1));
        assert_eq!(ev.suffix_count, Some(2));
        assert_eq!(ev.total_mod_count, 3);
        let all_ids: Vec<&str> = ev
            .brick_mods
            .iter()
            .chain(ev.warn_mods.iter())
            .chain(ev.safe_mods.iter())
            .map(|m| m.id.as_str())
            .collect();
        assert!(all_ids.contains(&"extra_chaos"), "Ctrl+Alt+C extra chaos must match: {:?}", all_ids);
        assert!(all_ids.contains(&"monster_crit"), "Ctrl+Alt+C monster crit must match: {:?}", all_ids);
        assert!(all_ids.contains(&"minus_max_res"), "Ctrl+Alt+C negative range -max res must match: {:?}", all_ids);
    }
}
