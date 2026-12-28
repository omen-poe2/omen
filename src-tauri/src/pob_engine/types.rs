//! Typed Rust DTOs for the embedded Path of Building 2 engine (`bridge.lua`).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct PobGemInput {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_id: Option<String>,
    /// `0` = automatically match character level via PoB2 `ProcessGemLevel`.
    #[serde(default = "default_gem_level")]
    pub level: u32,
    #[serde(default)]
    pub quality: u32,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_count")]
    pub count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill_minion: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_opt_u32"
    )]
    pub skill_minion_skill: Option<u32>,
}

fn default_gem_level() -> u32 {
    10
}
fn default_true() -> bool {
    true
}
fn default_count() -> u32 {
    1
}
fn default_one_u32() -> u32 {
    1
}

fn deserialize_opt_u32<'de, D>(deserializer: D) -> Result<Option<u32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let val = Option::<serde_json::Value>::deserialize(deserializer)?;
    match val {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::Number(n)) => Ok(n.as_u64().and_then(|v| u32::try_from(v).ok())),
        Some(serde_json::Value::String(s)) => Ok(s.trim().parse::<u32>().ok()),
        _ => Ok(None),
    }
}

fn deserialize_string_or_u64<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let val = Option::<serde_json::Value>::deserialize(deserializer)?;
    match val {
        None | Some(serde_json::Value::Null) => Ok(String::new()),
        Some(serde_json::Value::String(s)) => Ok(s),
        Some(serde_json::Value::Number(n)) => Ok(n.to_string()),
        _ => Ok(String::new()),
    }
}

fn deserialize_custom_mods_vec<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let val = Option::<serde_json::Value>::deserialize(deserializer)?;
    match val {
        None | Some(serde_json::Value::Null) => Ok(Vec::new()),
        Some(serde_json::Value::String(s)) => Ok(s
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect()),
        Some(serde_json::Value::Array(arr)) => Ok(arr
            .into_iter()
            .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
            .filter(|s| !s.is_empty())
            .collect()),
        _ => Ok(Vec::new()),
    }
}

fn deserialize_opt_custom_mods_string<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let val = Option::<serde_json::Value>::deserialize(deserializer)?;
    match val {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(s)) => {
            if s.trim().is_empty() {
                Ok(None)
            } else {
                Ok(Some(s))
            }
        }
        Some(serde_json::Value::Array(arr)) => {
            let lines: Vec<String> = arr
                .into_iter()
                .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect();
            if lines.is_empty() {
                Ok(None)
            } else {
                Ok(Some(lines.join("\n")))
            }
        }
        _ => Ok(None),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PobSkillGroupInput {
    #[serde(default)]
    pub label: String,
    /// Optional role: `"clear"` / `"main"`, `"boss"`, `"buff"`, or `""`.
    #[serde(default)]
    pub role: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, rename = "includeInFullDPS", alias = "includeInFullDps")]
    pub include_in_full_dps: bool,
    /// Weapon set binding: `0` = Both (Set I & II), `1` = Weapon Set I only, `2` = Weapon Set II only.
    #[serde(default)]
    pub weapon_set: u32,
    pub gems: Vec<PobGemInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobCombatConfig {
    /// Act elemental resistance penalty: `0` (Act 1) .. `-60` (Endgame).
    #[serde(default)]
    pub resistance_penalty: i32,
    /// When `true`, `resistance_penalty` tracks live `Client.txt` Act progression automatically;
    /// when `false`, `resistance_penalty` is respected as an explicit user override (even `0`).
    #[serde(default = "default_true")]
    pub auto_resistance_penalty: bool,
    /// `"None"`, `"Boss"`, `"Pinnacle"`, or `"Uber"`.
    #[serde(default = "default_enemy_is_boss")]
    pub enemy_is_boss: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enemy_level: Option<u32>,
    #[serde(default = "default_enemy_distance")]
    pub enemy_distance: u32,
    #[serde(default)]
    pub full_mana: bool,
    #[serde(default)]
    pub onslaught: bool,
    #[serde(default)]
    pub leeching: bool,
    #[serde(default)]
    pub enemy_shocked: bool,
    #[serde(default)]
    pub enemy_blinded: bool,
    #[serde(default)]
    pub moving: bool,
    /// Extended PoE 2 combat mechanics (literal `ConfigOptions.lua` vars)
    #[serde(default)]
    pub use_frenzy_charges: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frenzy_charges: Option<u32>,
    #[serde(default)]
    pub use_power_charges: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power_charges: Option<u32>,
    #[serde(default)]
    pub use_endurance_charges: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endurance_charges: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rage: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shock_effect: Option<u32>,
    #[serde(default)]
    pub enemy_fire_exposure: bool,
    #[serde(default)]
    pub enemy_cold_exposure: bool,
    #[serde(default)]
    pub enemy_lightning_exposure: bool,
    #[serde(default)]
    pub enemy_armour_broken: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tailwind_stacks: Option<u32>,
    #[serde(default)]
    pub arcane_surge: bool,
    /// Campaign quest bonuses & custom PoB2 mod lines (e.g. `"+10% to Cold Resistance"`).
    #[serde(default, deserialize_with = "deserialize_custom_mods_vec")]
    pub custom_mods: Vec<String>,
    /// Imported PoB2 `<Config>` inputs preserved verbatim across live syncs.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub imported_config_inputs: BTreeMap<String, serde_json::Value>,
}

fn default_enemy_is_boss() -> String {
    "None".to_string()
}
fn default_enemy_distance() -> u32 {
    40
}

impl Default for PobCombatConfig {
    fn default() -> Self {
        Self {
            resistance_penalty: 0,
            auto_resistance_penalty: true,
            enemy_is_boss: "None".to_string(),
            enemy_level: None,
            enemy_distance: 40,
            full_mana: false,
            onslaught: false,
            leeching: false,
            enemy_shocked: false,
            enemy_blinded: false,
            moving: false,
            use_frenzy_charges: false,
            frenzy_charges: None,
            use_power_charges: false,
            power_charges: None,
            use_endurance_charges: false,
            endurance_charges: None,
            rage: None,
            shock_effect: None,
            enemy_fire_exposure: false,
            enemy_cold_exposure: false,
            enemy_lightning_exposure: false,
            enemy_armour_broken: false,
            tailwind_stacks: None,
            arcane_surge: false,
            custom_mods: Vec::new(),
            imported_config_inputs: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct PobCharacterInput {
    pub class_name: String,
    #[serde(default)]
    pub ascendancy_name: String,
    pub level: u32,
    #[serde(default)]
    pub passive_node_ids: Vec<u32>,
    /// PoE 2 `.build` string passive IDs (e.g. `"crossbow29"`, `"strength34"`), resolved via PoB2 `node.stringId`.
    #[serde(default)]
    pub passive_string_ids: Vec<String>,
    /// Optional Weapon Set I / II binding (`nodeId` or `stringId` -> `1` or `2`).
    #[serde(default)]
    pub passive_weapon_sets: BTreeMap<String, u32>,
    #[serde(default)]
    pub attribute_overrides: BTreeMap<String, String>,
    /// Attribute overrides keyed by `.build` string passive ID (e.g. `"strength34"` -> `"Dexterity"`).
    #[serde(default)]
    pub passive_string_attr_overrides: BTreeMap<String, String>,
    /// Hidden PoE 2 campaign quest reward passive nodes (`isQuestReward` / `isFreeAllocate`, e.g. Spirit Skulls, Tattoos, Venom Draught).
    #[serde(default)]
    pub quest_reward_node_ids: Vec<u32>,
    /// Selected multiple-choice variant effect IDs (`nodeId` -> `variantEffectId`, e.g. Venom Draught / Clan Relics / Tattoos).
    #[serde(default)]
    pub variant_overrides: BTreeMap<String, u32>,
    /// Slot name (`"Weapon 1"`, `"Gloves"`, `"Ring 1"`, etc.) -> raw PoE 2 Ctrl+C item text.
    #[serde(default)]
    pub equipped_gear: BTreeMap<String, String>,
    #[serde(default)]
    pub skills: Vec<PobSkillGroupInput>,
    #[serde(default)]
    pub config: PobCombatConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobOutputMetrics {
    pub total_dps: f64,
    pub combined_dps: f64,
    pub full_dps: f64,
    #[serde(default)]
    pub is_minion_dps: bool,
    pub total_dot_dps: f64,
    pub average_hit: f64,
    pub speed: f64,
    pub reload_time: f64,
    pub hit_chance: f64,
    pub crit_chance: f64,
    pub crit_multiplier: f64,

    pub life: i64,
    pub energy_shield: i64,
    #[serde(default)]
    pub ward: i64,
    pub mana: i64,
    #[serde(default)]
    pub mana_unreserved: i64,
    #[serde(default, rename = "hasMoM")]
    pub has_mom: bool,
    pub spirit: i64,
    pub spirit_unreserved: i64,

    pub str: i64,
    pub dex: i64,
    pub intel: i64,
    #[serde(default)]
    pub req_str: i64,
    #[serde(default)]
    pub req_dex: i64,
    #[serde(default)]
    pub req_int: i64,

    pub armour: i64,
    pub phys_damage_reduction: f64,
    pub evasion: i64,
    pub evade_chance: f64,
    pub deflection_rating: i64,
    pub deflect_chance: f64,

    pub fire_res: i64,
    pub fire_res_over_cap: i64,
    pub fire_res_max: i64,
    pub cold_res: i64,
    pub cold_res_over_cap: i64,
    pub cold_res_max: i64,
    pub light_res: i64,
    pub light_res_over_cap: i64,
    pub light_res_max: i64,
    pub chaos_res: i64,
    pub chaos_res_over_cap: i64,
    pub chaos_res_max: i64,

    pub total_ehp: f64,
    pub phys_max_hit: i64,
    pub fire_max_hit: i64,
    pub cold_max_hit: i64,
    pub light_max_hit: i64,
    pub chaos_max_hit: i64,
    pub worst_max_hit: i64,
    pub worst_max_hit_type: String,

    pub life_leech_rate: f64,
    pub mana_leech_rate: f64,
    pub life_regen: f64,
    pub mana_regen: f64,
    pub move_speed_pct: f64,

    /// Real per-use mana cost (reconstructed for per-shot Crossbow skills wiped by CalcOffence:1438).
    #[serde(default)]
    pub mana_cost: f64,
    /// Real sustained mana burn per second (`manaCost * Speed` for per-shot Crossbow skills).
    #[serde(default)]
    pub mana_cost_per_sec: f64,
    /// Total boss-fight mana recovery (`ManaRegenRecovery + ManaLeechGainRate`).
    #[serde(default)]
    pub boss_mana_recovery: f64,
    /// Net mana sustain (`bossManaRecovery - manaCostPerSec`).
    #[serde(default)]
    pub mana_sustain_net: f64,

    /// Strict Spirit reservation including true Spirit reservation multiplier supports
    /// (e.g. Heightened Curse 1.40x, Hulking Minions 1.30x, Dialla's Desire 0.90x).
    #[serde(default)]
    pub spirit_reserved_strict: i64,
    /// Strict unreserved Spirit (`spirit - spiritReservedStrict`).
    #[serde(default)]
    pub spirit_unreserved_strict: i64,
    /// Human-readable Spirit headroom / overcap warning when strict Spirit is tight or negative.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spirit_headroom_warning: Option<String>,

    /// Point-blank Shockburst Shards single-fragment DPS (`statSet = 1`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boss_dps_single_frag: Option<f64>,
    /// Point-blank Shockburst Shards Pulse DPS (`statSet = 2`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boss_pulse_dps: Option<f64>,
    /// Effective Shockburst Shards fragment count (`8 + floor(quality * 0.1) + extraProj`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boss_proj_count: Option<u32>,
    /// Honest point-blank merged Shockburst Shards DPS (`projCount * fragDps + pulseDps`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boss_dps_merged: Option<f64>,

    /// Attack block chance % (0..100), from PoB2 `output.BlockChance`.
    #[serde(default)]
    pub block_chance: f64,
    /// Energy Shield recharge per second, from PoB2 `output.EnergyShieldRecharge`.
    #[serde(default)]
    pub es_recharge_rate: f64,
    /// Max elemental penetration % across Fire/Cold/Lightning/Elemental for the main skill.
    #[serde(default)]
    pub ele_pen_max: f64,
    /// Fraction `[0.0..1.0]` of main skill hit damage that is Fire + Cold + Lightning.
    #[serde(default)]
    pub ele_dps_share: f64,

    /// Net Life regeneration after build degens (`output.NetLifeRegen`).
    #[serde(default)]
    pub life_regen_net: f64,
    /// Total self-inflicted build degen per second (`output.TotalBuildDegen`).
    #[serde(default)]
    pub life_degen: f64,
    /// Net Energy Shield regeneration after build degens (`output.NetEnergyShieldRegen`).
    #[serde(default)]
    pub es_regen_net: f64,
    /// True when the build ignores all attribute requirements (`IgnoreAttributeRequirements`).
    #[serde(default)]
    pub ignore_attr_req: bool,
    /// True when Strength satisfies melee weapon & skill requirements (e.g. Jarngreipr).
    #[serde(default)]
    pub str_satisfies_melee: bool,
    /// True when Gem attribute requirements are satisfied by the highest attribute (e.g. Gemling).
    #[serde(default)]
    pub gem_highest_attr: bool,
    /// Global multiplier on item attribute requirements (`output.GlobalItemAttributeRequirements`, default 1.0).
    #[serde(default = "default_one_f64")]
    pub item_attr_req_mult: f64,
    /// Global multiplier on weapon attribute requirements (`output.GlobalWeaponAttributeRequirements`, default 1.0).
    #[serde(default = "default_one_f64")]
    pub weapon_attr_req_mult: f64,
    /// True when Chaos Inoculation is active (or Chaos Resistance >= 100%).
    #[serde(default)]
    pub is_chaos_inoculation: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobEquippedSlotSummary {
    pub name: String,
    pub base_name: String,
    pub rarity: String,
    pub item_level: u32,
    #[serde(rename = "type")]
    pub item_type: String,
    #[serde(default)]
    pub sub_type: String,
    #[serde(default)]
    pub sockets: u32,
    #[serde(default)]
    pub runes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weapon_dps: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phys_dps: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ele_dps: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attack_rate: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crit_chance: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobCharacterSheet {
    pub class_name: String,
    pub ascendancy_name: String,
    pub level: u32,
    pub tree_version: String,
    pub allocated_passives: u32,
    pub allocated_ascendancy: u32,
    pub clear_skill_name: String,
    #[serde(default)]
    pub boss_skill_name: Option<String>,
    #[serde(default)]
    pub boss_dps: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boss_dps_single_frag: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boss_pulse_dps: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boss_proj_count: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boss_dps_merged: Option<f64>,
    pub metrics: PobOutputMetrics,
    #[serde(default)]
    pub equipped_slots: BTreeMap<String, PobEquippedSlotSummary>,
    /// Active non-locked paperdoll slots (e.g. includes `Weapon 2`, `Ring 3`, `Jewel *`, `Charm 1..3`).
    #[serde(default)]
    pub active_slots: Vec<String>,
    #[serde(default)]
    pub weapon_2_locked: bool,
    #[serde(default)]
    pub skills: Vec<PobImportedSkillGroup>,
    pub config: PobCombatConfig,
    #[serde(default)]
    pub sync_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PobItemCompareRequest {
    pub raw_text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_name: Option<String>,
    /// When `true`, also simulates filling empty/missing rune sockets on the candidate with optimal runes ("Fair Compare").
    #[serde(default)]
    pub simulate_fair_sockets: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobParsedModLine {
    pub line: String,
    pub category: String,
    #[serde(default)]
    pub fractured: bool,
    #[serde(default)]
    pub crafted: bool,
    #[serde(default)]
    pub desecrated: bool,
    #[serde(default)]
    pub mutated: bool,
    #[serde(default)]
    pub parsed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobParsedItemRequirements {
    #[serde(default)]
    pub level: u32,
    #[serde(default)]
    pub str: u32,
    #[serde(default)]
    pub dex: u32,
    #[serde(default)]
    pub intel: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobParsedWeaponInfo {
    pub total_dps: f64,
    pub phys_dps: f64,
    pub ele_dps: f64,
    pub chaos_dps: f64,
    pub attack_rate: f64,
    pub crit_chance: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobParsedArmourInfo {
    pub armour: i64,
    pub evasion: i64,
    pub energy_shield: i64,
    #[serde(default)]
    pub ward: i64,
    pub block_chance: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobParsedItemInfo {
    pub name: String,
    pub title: String,
    pub base_name: String,
    pub rarity: String,
    pub item_type: String,
    #[serde(default)]
    pub sub_type: String,
    #[serde(default)]
    pub item_level: u32,
    #[serde(default)]
    pub quality: u32,
    #[serde(default)]
    pub corrupted: bool,
    #[serde(default)]
    pub sanctified: bool,
    #[serde(default)]
    pub double_corrupted: bool,
    #[serde(default)]
    pub mirrored: bool,
    #[serde(default)]
    pub mutated: bool,
    #[serde(default)]
    pub spirit_value: i64,
    #[serde(default)]
    pub charm_limit: u32,
    #[serde(default)]
    pub unparsed_mod_count: u32,
    #[serde(default)]
    pub sockets: u32,
    #[serde(default)]
    pub runes: Vec<String>,
    #[serde(default)]
    pub requirements: PobParsedItemRequirements,
    #[serde(default)]
    pub weapon: Option<PobParsedWeaponInfo>,
    #[serde(default)]
    pub armour: Option<PobParsedArmourInfo>,
    #[serde(default)]
    pub mod_lines: Vec<PobParsedModLine>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobSlotDelta {
    pub slot_name: String,
    pub equipped_name: String,
    pub verdict: String,
    pub composite_score: f64,
    pub clear_dps_delta: f64,
    pub clear_dps_pct: f64,
    #[serde(default)]
    pub boss_dps_delta: Option<f64>,
    #[serde(default)]
    pub boss_dps_pct: Option<f64>,
    pub ehp_delta: f64,
    pub ehp_pct: f64,
    pub worst_max_hit_delta: i64,
    pub worst_max_hit_pct: f64,
    pub new_worst_max_hit_type: String,
    pub life_delta: i64,
    pub es_delta: i64,
    #[serde(default)]
    pub mana_delta: i64,
    pub armour_delta: i64,
    pub evasion_delta: i64,
    pub evade_chance_delta: f64,
    pub deflect_chance_delta: f64,
    #[serde(default)]
    pub block_chance_delta: f64,
    pub fire_res_delta: i64,
    pub cold_res_delta: i64,
    pub light_res_delta: i64,
    pub chaos_res_delta: i64,
    pub spirit_delta: i64,
    #[serde(default)]
    pub spirit_unreserved_delta: i64,
    #[serde(default)]
    pub mana_sustain_net_delta: f64,
    #[serde(default)]
    pub life_regen_net_delta: f64,
    pub move_speed_delta_pct: f64,
    pub life_leech_delta: f64,
    pub mana_leech_delta: f64,
    pub str_delta: i64,
    pub dex_delta: i64,
    pub int_delta: i64,
    #[serde(default)]
    pub has_level_blocker: bool,
    #[serde(default)]
    pub has_attr_blocker: bool,
    #[serde(default)]
    pub has_spirit_blocker: bool,
    #[serde(default)]
    pub has_mana_blocker: bool,
    #[serde(default)]
    pub drops_max_hit: bool,
    #[serde(default)]
    pub breaks_resist_cap: bool,
    #[serde(default)]
    pub unequips_offhand: bool,
    #[serde(default)]
    pub disables_main_skill: bool,
    #[serde(default)]
    pub unparsed_mod_count: u32,
    #[serde(default)]
    pub is_buff_item: bool,
    /// Real PoB2 swap breakpoint warnings (Attribute shortfalls, Spirit unreserved < 0, Level req, 2H offhand unequip).
    #[serde(default)]
    pub warnings: Vec<String>,
    pub after_metrics: PobOutputMetrics,
}

pub type PobItemSwapDelta = PobSlotDelta;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobFairSocketCompare {
    pub slot_name: String,
    pub simulated_sockets: u32,
    pub added_runes: Vec<String>,
    #[serde(default)]
    pub simulated_quality: u32,
    #[serde(default)]
    pub added_quality: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copied_anoint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copied_catalyst: Option<String>,
    #[serde(default)]
    pub simulated_catalyst_quality: u32,
    #[serde(default)]
    pub replaced_pre_socketed: bool,
    pub delta: PobSlotDelta,
}

pub type PobFairCompareResult = PobFairSocketCompare;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobItemCompareResult {
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub parsed_item: Option<PobParsedItemInfo>,
    #[serde(default)]
    pub best_slot: Option<String>,
    #[serde(default)]
    pub best: Option<PobSlotDelta>,
    #[serde(default)]
    pub fair_compare: Option<PobFairSocketCompare>,
    #[serde(default)]
    pub fair_compare_by_slot: BTreeMap<String, PobFairSocketCompare>,
    #[serde(default)]
    pub all_slots: Vec<PobSlotDelta>,
    #[serde(default)]
    pub base_metrics: Option<PobOutputMetrics>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub already_equipped_slot: Option<String>,
    #[serde(default)]
    pub calc_ms: u64,
    #[serde(default)]
    pub cached: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PobImportRequest {
    pub code_or_xml: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobImportedGem {
    pub name: String,
    pub level: u32,
    pub quality: u32,
    pub enabled: bool,
    #[serde(default = "default_one_u32")]
    pub count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default)]
    pub is_support: bool,
    #[serde(default)]
    pub spirit_cost: i64,
    #[serde(default)]
    pub req_str: u32,
    #[serde(default)]
    pub req_dex: u32,
    #[serde(default)]
    pub req_int: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill_minion: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_opt_u32"
    )]
    pub skill_minion_skill: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobImportedSkillGroup {
    pub index: u32,
    pub label: String,
    pub enabled: bool,
    #[serde(default)]
    pub is_main: bool,
    #[serde(default)]
    pub is_boss: bool,
    #[serde(default, rename = "includeInFullDPS", alias = "includeInFullDps")]
    pub include_in_full_dps: bool,
    #[serde(default)]
    pub weapon_set: u32,
    #[serde(default)]
    pub gems: Vec<PobImportedGem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobImportResult {
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub sheet: Option<PobCharacterSheet>,
    #[serde(default)]
    pub passive_node_ids: Vec<u32>,
    #[serde(default)]
    pub passive_weapon_sets: BTreeMap<String, u32>,
    #[serde(default)]
    pub attribute_overrides: BTreeMap<String, String>,
    #[serde(default)]
    pub quest_reward_node_ids: Vec<u32>,
    #[serde(default)]
    pub variant_overrides: BTreeMap<String, u64>,
    #[serde(default)]
    pub equipped_gear_raw: BTreeMap<String, String>,
    #[serde(default)]
    pub equipped_gear_icons: BTreeMap<String, String>,
    #[serde(default)]
    pub skills: Vec<PobImportedSkillGroup>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub converted_from_tree_version: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_opt_custom_mods_string"
    )]
    pub custom_mods: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub imported_config_inputs: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    pub import_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobTargetItemSummary {
    pub slot_name: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub base_name: String,
    #[serde(default)]
    pub rarity: String,
    #[serde(default)]
    pub item_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anoint: Option<String>,
    #[serde(default)]
    pub runes: Vec<String>,
    #[serde(default)]
    pub key_mods: Vec<String>,
    #[serde(default)]
    pub raw: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobTargetSpecStage {
    pub index: u32,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub tree_version: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub class_name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ascend_class_name: String,
    #[serde(default)]
    pub passive_node_ids: Vec<u32>,
    #[serde(default)]
    pub passive_weapon_sets: BTreeMap<String, u32>,
    #[serde(default)]
    pub attribute_overrides: BTreeMap<String, String>,
    #[serde(default)]
    pub variant_overrides: BTreeMap<String, u64>,
    #[serde(default)]
    pub jewel_socket_items: BTreeMap<String, u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobTargetSkillSetStage {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub skills: Vec<PobImportedSkillGroup>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobTargetItemSetStage {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub items: Vec<PobTargetItemSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anoint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobInspectTreeResult {
    #[serde(default)]
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default)]
    pub level: i32,
    #[serde(default)]
    pub class_name: String,
    #[serde(default)]
    pub ascend_class_name: String,
    #[serde(default)]
    pub spec_title: String,
    #[serde(default)]
    pub tree_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub converted_from_tree_version: Option<String>,
    #[serde(default)]
    pub passive_node_ids: Vec<u32>,
    #[serde(default)]
    pub passive_weapon_sets: BTreeMap<String, u32>,
    #[serde(default)]
    pub attribute_overrides: BTreeMap<String, String>,
    #[serde(default)]
    pub variant_overrides: BTreeMap<String, u64>,
    #[serde(default)]
    pub skills: Vec<PobImportedSkillGroup>,
    #[serde(default)]
    pub item_count: usize,
    #[serde(default)]
    pub active_spec_index: u32,
    #[serde(default)]
    pub specs: Vec<PobTargetSpecStage>,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    pub active_skill_set_id: String,
    #[serde(default)]
    pub skill_sets: Vec<PobTargetSkillSetStage>,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    pub active_item_set_id: String,
    #[serde(default)]
    pub item_sets: Vec<PobTargetItemSetStage>,
    #[serde(default)]
    pub target_items: Vec<PobTargetItemSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_anoint: Option<String>,
    #[serde(default)]
    pub target_jewels: BTreeMap<String, PobTargetItemSummary>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub inspect_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobExportResult {
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub xml: Option<String>,
    #[serde(default)]
    pub share_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PobSlotWeightsRequest {
    pub slot_name: String,
    #[serde(default = "default_weight_mode")]
    pub mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_mods: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jewel_base: Option<String>,
}

impl Default for PobSlotWeightsRequest {
    fn default() -> Self {
        Self {
            slot_name: String::new(),
            mode: default_weight_mode(),
            item_category: None,
            max_mods: None,
            jewel_base: None,
        }
    }
}

fn default_weight_mode() -> String {
    "balanced".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobStatWeight {
    pub stat_id: String,
    pub text: String,
    pub test_val: f64,
    pub total_gain_pct: f64,
    pub weight_per_point: f64,
    pub dps_pct: f64,
    pub ehp_pct: f64,
    pub worst_max_hit_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobSlotWeightsResult {
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub slot_name: String,
    #[serde(default)]
    pub item_category: String,
    #[serde(default)]
    pub trade_api_category: String,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub tested_mods: u32,
    #[serde(default)]
    pub equipped_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equipped_rarity: Option<String>,
    #[serde(default)]
    pub blank_delta_dps_pct: f64,
    #[serde(default)]
    pub blank_delta_ehp_pct: f64,
    #[serde(default)]
    pub equipped_over_blank_dps_pct: f64,
    #[serde(default)]
    pub equipped_over_blank_ehp_pct: f64,
    #[serde(default)]
    pub equipped_over_blank_max_hit_pct: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub benchmark_upgrade_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub benchmark_dps_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub benchmark_ehp_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_free_str: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_free_dex: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_free_int: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended_jewel_base: Option<String>,
    #[serde(default)]
    pub weights: Vec<PobStatWeight>,
    #[serde(default)]
    pub calc_ms: u64,
    #[serde(default)]
    pub cached: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PobUniqueAdvisorRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_level: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobUniqueRecommendation {
    pub name: String,
    pub base_name: String,
    pub slot_name: String,
    pub req_level: u32,
    pub verdict: String,
    pub composite_score: f64,
    pub clear_dps_pct: f64,
    #[serde(default)]
    pub boss_dps_pct: Option<f64>,
    pub ehp_pct: f64,
    pub worst_max_hit_pct: f64,
    pub cold_res_delta: i64,
    pub fire_res_delta: i64,
    pub light_res_delta: i64,
    pub chaos_res_delta: i64,
    pub life_delta: i64,
    pub move_speed_delta_pct: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_ex: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_div: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gain_per_exalt: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trade_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobUniqueAdvisorResult {
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub evaluated_count: u32,
    #[serde(default)]
    pub upgrade_count: u32,
    #[serde(default)]
    pub recommendations: Vec<PobUniqueRecommendation>,
    #[serde(default)]
    pub calc_ms: u64,
    #[serde(default)]
    pub cached: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PobRuneAdvisorRequest {
    #[serde(default = "default_weight_mode")]
    pub mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobRuneRecommendation {
    pub slot_name: String,
    pub equipped_name: String,
    pub rune_name: String,
    pub augment_type: String,
    pub level_req: u32,
    pub mod_summary: String,
    pub is_empty_socket: bool,
    #[serde(default)]
    pub needs_artificer_orb: bool,
    #[serde(default)]
    pub replaces_rune: Option<String>,
    pub clear_dps_pct: f64,
    #[serde(default)]
    pub boss_dps_pct: Option<f64>,
    pub ehp_pct: f64,
    pub worst_max_hit_delta: i64,
    pub composite_score: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mana_warning: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_ex: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_div: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gain_per_exalt: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trade_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobRuneAdvisorResult {
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub evaluated_count: u32,
    #[serde(default)]
    pub recommendations: Vec<PobRuneRecommendation>,
    #[serde(default)]
    pub calc_ms: u64,
    #[serde(default)]
    pub cached: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PobAnointRankRequest {
    #[serde(default = "default_weight_mode")]
    pub mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobAnointRecommendation {
    pub node_id: u32,
    pub name: String,
    #[serde(default)]
    pub stats: Vec<String>,
    #[serde(default)]
    pub recipe: Vec<String>,
    pub clear_dps_pct: f64,
    #[serde(default)]
    pub boss_dps_pct: Option<f64>,
    pub ehp_pct: f64,
    pub worst_max_hit_delta: i64,
    pub composite_score: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mana_warning: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_ex: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_div: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gain_per_exalt: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trade_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobAnointRankResult {
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub evaluated_count: u32,
    #[serde(default)]
    pub amulet_locked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amulet_lock_reason: Option<String>,
    #[serde(default)]
    pub recommendations: Vec<PobAnointRecommendation>,
    #[serde(default)]
    pub calc_ms: u64,
    #[serde(default)]
    pub cached: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PobNodePowerRequest {
    #[serde(default = "default_weight_mode")]
    pub mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    #[serde(default)]
    pub node_ids: Vec<u32>,
    #[serde(default)]
    pub string_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobNodePowerEntry {
    pub node_id: u32,
    #[serde(default)]
    pub string_id: String,
    pub name: String,
    pub node_type: String,
    pub clear_dps_pct: f64,
    pub ehp_pct: f64,
    pub worst_max_hit_delta: i64,
    pub composite_score: f64,
    pub normalized_power: f64,
    #[serde(default)]
    pub hops: u32,
    #[serde(default)]
    pub dps_per_point: f64,
    #[serde(default)]
    pub ehp_per_point: f64,
    #[serde(default)]
    pub score_per_point: f64,
    #[serde(default)]
    pub path_node_ids: Vec<u32>,
    #[serde(default)]
    pub is_asc: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobRefundCandidate {
    pub node_id: u32,
    #[serde(default)]
    pub string_id: String,
    pub name: String,
    pub node_type: String,
    #[serde(default)]
    pub points_freed: u32,
    #[serde(default)]
    pub clear_dps_pct: f64,
    #[serde(default)]
    pub ehp_pct: f64,
    #[serde(default)]
    pub composite_loss: f64,
    #[serde(default)]
    pub loss_per_point: f64,
    #[serde(default)]
    pub removed_node_ids: Vec<u32>,
    #[serde(default)]
    pub is_asc: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobNodePowerResult {
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub evaluated_count: u32,
    #[serde(default)]
    pub nodes: Vec<PobNodePowerEntry>,
    #[serde(default)]
    pub refund_candidates: Vec<PobRefundCandidate>,
    #[serde(default)]
    pub is_minion_dps: bool,
    #[serde(default)]
    pub calc_ms: u64,
    #[serde(default)]
    pub cached: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobTreeAscendancyInfo {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub internal_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaces: Option<String>,
    #[serde(default)]
    pub start_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobTreeClassInfo {
    pub name: String,
    #[serde(default)]
    pub integer_id: u32,
    #[serde(default)]
    pub start_key: String,
    #[serde(default)]
    pub ascendancies: Vec<PobTreeAscendancyInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobTreeSwitchOption {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub stats: Vec<String>,
    #[serde(default)]
    pub glyph: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobVariantOption {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub stats: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobVariantRequirement {
    #[serde(default)]
    pub node_id: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect_id: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobTreeNode {
    pub key: String,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub kind: String,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub asc: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub classes_start: Vec<String>,
    #[serde(default)]
    pub stats: Vec<String>,
    #[serde(default)]
    pub recipe: Vec<String>,
    #[serde(default)]
    pub glyph: String,
    #[serde(default)]
    pub group: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub switch_options: Option<BTreeMap<String, PobTreeSwitchOption>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_free_allocate: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_only_weapon_set: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_multiple_choice: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_multiple_choice_option: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_multiple_choice_variant: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant_requirement: Option<PobVariantRequirement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contain_jewel_socket: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unlock_asc: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unlock_nodes: Option<Vec<u32>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant_options: Option<BTreeMap<String, PobVariantOption>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobTreeEdge {
    pub a: String,
    pub b: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cx: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cy: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobTreeGroup {
    pub id: String,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub is_asc: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub asc: String,
    #[serde(default)]
    pub radii: Vec<f64>,
    #[serde(default)]
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobTreeAtlas {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub full_atlas: bool,
    #[serde(default)]
    pub tree_version: String,
    #[serde(default)]
    pub min_x: f64,
    #[serde(default)]
    pub max_x: f64,
    #[serde(default)]
    pub min_y: f64,
    #[serde(default)]
    pub max_y: f64,
    #[serde(default)]
    pub merc_start_key: String,
    #[serde(default)]
    pub gemling_start_key: String,
    #[serde(default)]
    pub build_name: String,
    #[serde(default)]
    pub main_count: u32,
    #[serde(default)]
    pub ws1_count: u32,
    #[serde(default)]
    pub ws2_count: u32,
    #[serde(default)]
    pub asc_count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bis_anoint: Option<serde_json::Value>,
    #[serde(default)]
    pub classes: Vec<PobTreeClassInfo>,
    #[serde(default)]
    pub nodes: Vec<PobTreeNode>,
    #[serde(default)]
    pub edges: Vec<PobTreeEdge>,
    #[serde(default)]
    pub groups: Vec<PobTreeGroup>,
    #[serde(default)]
    pub export_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PobEngineStatus {
    pub ready: bool,
    pub booting: bool,
    #[serde(default)]
    pub error: Option<String>,
    pub boot_ms: u64,
    pub bundle_path: String,
    pub pob_commit: String,
    pub tree_version: String,
    pub state_hash: String,
    pub total_calcs: u64,
    pub compare_cache_entries: usize,
    pub last_calc_ms: u64,
    #[serde(default)]
    pub reload_gen: u64,
    #[serde(default)]
    pub using_user_override: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PobBatchItemInput {
    pub id: String,
    pub raw_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PobBatchCompareRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_name: Option<String>,
    #[serde(default = "default_weight_mode")]
    pub mode: String,
    #[serde(default)]
    pub simulate_fair_sockets: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_max_quality: Option<bool>,
    pub items: Vec<PobBatchItemInput>,
}

impl Default for PobBatchCompareRequest {
    fn default() -> Self {
        Self {
            slot_name: None,
            mode: default_weight_mode(),
            simulate_fair_sockets: false,
            auto_max_quality: None,
            items: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobBatchItemEval {
    pub id: String,
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub slot_name: String,
    #[serde(default)]
    pub mode_gain_pct: f64,
    #[serde(default)]
    pub delta: Option<PobSlotDelta>,
    #[serde(default)]
    pub fair_compare: Option<PobFairSocketCompare>,
    #[serde(default)]
    pub parsed_item: Option<PobParsedItemInfo>,
    #[serde(default)]
    pub str_delta: i64,
    #[serde(default)]
    pub dex_delta: i64,
    #[serde(default)]
    pub int_delta: i64,
    #[serde(default)]
    pub move_speed_delta_pct: f64,
    #[serde(default)]
    pub mana_sustain_net_delta: f64,
    #[serde(default)]
    pub life_regen_net_delta: f64,
    #[serde(default)]
    pub post_fire_res: i64,
    #[serde(default)]
    pub post_cold_res: i64,
    #[serde(default)]
    pub post_light_res: i64,
    #[serde(default)]
    pub post_chaos_res: i64,
    #[serde(default)]
    pub post_spirit_unreserved_strict: i64,
    #[serde(default)]
    pub post_str: i64,
    #[serde(default)]
    pub post_dex: i64,
    #[serde(default)]
    pub post_int: i64,
    #[serde(default)]
    pub post_req_str: i64,
    #[serde(default)]
    pub post_req_dex: i64,
    #[serde(default)]
    pub post_req_int: i64,
    #[serde(default)]
    pub post_life_regen_net: f64,
    #[serde(default)]
    pub post_mana_sustain_net: f64,
    #[serde(default)]
    pub post_move_speed_pct: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

pub type PobCompareBatchItem = PobBatchItemEval;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobBatchCompareResult {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub evaluated_count: usize,
    #[serde(default)]
    pub results: Vec<PobBatchItemEval>,
    #[serde(default)]
    pub calc_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PobMultiCompareItemInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_name: Option<String>,
    pub raw_text: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PobMultiCompareRequest {
    #[serde(default)]
    pub simulate_fair_sockets: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_max_quality: Option<bool>,
    pub items: Vec<PobMultiCompareItemInput>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobMultiCompareSlotEntry {
    pub id: String,
    #[serde(default)]
    pub slot_name: String,
    #[serde(default)]
    pub item_name: String,
    #[serde(default)]
    pub equipped_name: String,
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub fair_notes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobMultiCompareResult {
    #[serde(default)]
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default)]
    pub applied_count: usize,
    #[serde(default)]
    pub items: Vec<PobMultiCompareSlotEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delta: Option<PobSlotDelta>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_metrics: Option<PobOutputMetrics>,
    #[serde(default)]
    pub calc_ms: u64,
}

fn default_one_f64() -> f64 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobGemCatalogEntry {
    pub name: String,
    #[serde(default)]
    pub is_support: bool,
    #[serde(default)]
    pub is_spirit: bool,
    #[serde(default)]
    pub is_lineage: bool,
    #[serde(default)]
    pub spirit_cost: i32,
    #[serde(default)]
    pub support_spirit_flat: i32,
    #[serde(default = "default_one_f64")]
    pub reservation_mult: f64,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub tier: u32,
    #[serde(default)]
    pub tags: String,
    #[serde(default)]
    pub gem_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobGemCatalog {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub gems: Vec<PobGemCatalogEntry>,
    #[serde(default)]
    pub total: usize,
}

fn default_craft_mode() -> String {
    "quick".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PobCraftAnalysisRequest {
    pub raw_text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_name: Option<String>,
    /// `"quick"` (default, <=65ms budget for Ctrl+D) or `"full"` (<=150ms budget for Tab 4).
    #[serde(default = "default_craft_mode")]
    pub mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PobCraftPreviewRequest {
    pub raw_text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_name: Option<String>,
    #[serde(default)]
    pub mod_id: String,
    #[serde(default)]
    pub mod_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobCraftPreviewResult {
    #[serde(default)]
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default)]
    pub slot_name: String,
    #[serde(default)]
    pub mod_id: String,
    #[serde(default)]
    pub mod_text: String,
    #[serde(default)]
    pub delta_dps_pct: f64,
    #[serde(default)]
    pub delta_ehp_pct: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delta_boss_dps_pct: Option<f64>,
    #[serde(default)]
    pub new_dps: f64,
    #[serde(default)]
    pub new_ehp: f64,
    #[serde(default)]
    pub new_mana_net: f64,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct CraftExistingMod {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub mod_id: String,
    #[serde(default)]
    pub affix: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub level: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<u32>,
    #[serde(default)]
    pub source_table: String,
    #[serde(default)]
    pub fractured: bool,
    #[serde(default)]
    pub desecrated: bool,
    #[serde(default)]
    pub bloodmarked: bool,
    #[serde(default)]
    pub inferred: bool,
    #[serde(default)]
    pub mod_tags: Vec<String>,
    #[serde(default)]
    pub granted_tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct CraftWhittlingTarget {
    #[serde(default)]
    pub mod_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub level: u32,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub dps_loss_pct: f64,
    #[serde(default)]
    pub ehp_loss_pct: f64,
    #[serde(default)]
    pub score_loss: f64,
    #[serde(default)]
    pub brick_warning: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brick_reason: Option<String>,
    #[serde(default)]
    pub tied_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct CraftIlvlBreakpoint {
    #[serde(default)]
    pub level: u32,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub mod_id: String,
    #[serde(default)]
    pub affix: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct CraftModTier {
    #[serde(default)]
    pub mod_id: String,
    #[serde(default)]
    pub affix: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub level: u32,
    #[serde(default)]
    pub tier_rank: u32,
    #[serde(default)]
    pub total_tiers: u32,
    #[serde(default)]
    pub weight: f64,
    #[serde(default)]
    pub weight_estimated: bool,
    #[serde(default)]
    pub odds_pct: f64,
    #[serde(default)]
    pub delta_dps_pct: f64,
    #[serde(default)]
    pub delta_ehp_pct: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delta_boss_dps_pct: Option<f64>,
    #[serde(default)]
    pub delta_score: f64,
    #[serde(default)]
    pub mod_tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct CraftModGroup {
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub pool: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub top_mod_id: String,
    #[serde(default)]
    pub top_text: String,
    #[serde(default)]
    pub top_level: u32,
    #[serde(default)]
    pub top_tier_rank: u32,
    #[serde(default)]
    pub total_base_tiers: u32,
    #[serde(default)]
    pub eligible_tier_count: u32,
    #[serde(default)]
    pub group_weight: f64,
    #[serde(default)]
    pub odds_pct: f64,
    #[serde(default)]
    pub max_delta_dps_pct: f64,
    #[serde(default)]
    pub max_delta_ehp_pct: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_delta_boss_dps_pct: Option<f64>,
    #[serde(default)]
    pub max_delta_score: f64,
    #[serde(default)]
    pub homogenising_match: bool,
    #[serde(default)]
    pub can_exalt: bool,
    #[serde(default)]
    pub mod_tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lord_tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bloodvial: Option<String>,
    #[serde(default)]
    pub tiers: Vec<CraftModTier>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct CraftActionTopHit {
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub mod_id: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub level: u32,
    #[serde(default)]
    pub delta_dps_pct: f64,
    #[serde(default)]
    pub delta_ehp_pct: f64,
    #[serde(default)]
    pub delta_score: f64,
    #[serde(default)]
    pub odds_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct CraftActionEv {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub currency_items: Vec<String>,
    #[serde(default)]
    pub min_level: u32,
    #[serde(default)]
    pub pool_size: u32,
    #[serde(default)]
    pub ev_dps_pct: f64,
    #[serde(default)]
    pub ev_ehp_pct: f64,
    #[serde(default)]
    pub ev_score: f64,
    #[serde(default)]
    pub hit_chance_pct: f64,
    #[serde(default)]
    pub big_hit_chance_pct: f64,
    #[serde(default)]
    pub brick_warning: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
    #[serde(default)]
    pub top_hits: Vec<CraftActionTopHit>,
    /// Live Exalted Orb total cost (populated by `http_api.rs` from `rt.price_cache`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_ex: Option<f64>,
    /// Live Divine Orb total cost (populated by `http_api.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_div: Option<f64>,
    /// Expected composite score gain per Exalted Orb spent (populated by `http_api.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ev_per_exalt: Option<f64>,
    /// Optional per-currency unit pricing breakdown (populated by `http_api.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_breakdown: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobCraftAnalysisResult {
    #[serde(default)]
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub craftable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lock_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_name: Option<String>,
    #[serde(default)]
    pub base_name: String,
    #[serde(default)]
    pub base_type: String,
    #[serde(default)]
    pub sub_type: String,
    #[serde(default)]
    pub rarity: String,
    #[serde(default)]
    pub item_level: u32,
    #[serde(default)]
    pub corrupted: bool,
    #[serde(default)]
    pub double_corrupted: bool,
    #[serde(default)]
    pub sanctified: bool,
    #[serde(default)]
    pub mirrored: bool,
    #[serde(default)]
    pub desecrated: bool,
    #[serde(default)]
    pub has_unrevealed_desecrated: bool,
    #[serde(default)]
    pub has_fractured: bool,
    #[serde(default)]
    pub has_bloodmarked: bool,
    #[serde(default)]
    pub inferred_affixes: bool,
    #[serde(default)]
    pub max_prefixes: u32,
    #[serde(default)]
    pub max_suffixes: u32,
    #[serde(default)]
    pub prefix_count: u32,
    #[serde(default)]
    pub suffix_count: u32,
    #[serde(default)]
    pub open_prefixes: u32,
    #[serde(default)]
    pub open_suffixes: u32,
    #[serde(default)]
    pub existing_mod_tags: Vec<String>,
    #[serde(default)]
    pub lockout_tags: Vec<String>,
    #[serde(default)]
    pub existing_mods: Vec<CraftExistingMod>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub whittling_target: Option<CraftWhittlingTarget>,
    #[serde(default)]
    pub whittling_uncertain: bool,
    #[serde(default)]
    pub ilvl_breakpoints: Vec<CraftIlvlBreakpoint>,
    #[serde(default)]
    pub weight_mode: String,
    #[serde(default)]
    pub weight_source: String,
    #[serde(default)]
    pub budget_capped: bool,
    #[serde(default)]
    pub evaluated_groups: u32,
    #[serde(default)]
    pub base_dps: f64,
    #[serde(default)]
    pub base_ehp: f64,
    #[serde(default)]
    pub actions: Vec<CraftActionEv>,
    #[serde(default)]
    pub groups: Vec<CraftModGroup>,
    #[serde(default)]
    pub essences: Vec<serde_json::Value>,
    #[serde(default)]
    pub bloodvials: Vec<serde_json::Value>,
    #[serde(default)]
    pub emotions: Vec<serde_json::Value>,
    #[serde(default)]
    pub corrupted_pool: Vec<CraftModGroup>,
    #[serde(default)]
    pub elapsed_ms: u64,
    #[serde(default)]
    pub cached: bool,
}

// ============================================================================
// Craft Studio (v9.0) — PoB2 Catalog, Mod Pool & Item Parser Bridge DTOs
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct CraftBaseEntry {
    #[serde(default)]
    pub base_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub item_type: String,
    #[serde(default)]
    pub sub_type: String,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub essence_key: String,
    #[serde(default)]
    pub req_level: u32,
    #[serde(default)]
    pub req_str: u32,
    #[serde(default)]
    pub req_dex: u32,
    #[serde(default)]
    pub req_int: u32,
    #[serde(default)]
    pub socket_limit: u32,
    #[serde(default)]
    pub max_quality: u32,
    #[serde(default)]
    pub implicit: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub armour: u32,
    #[serde(default)]
    pub evasion: u32,
    #[serde(default)]
    pub energy_shield: u32,
    #[serde(default)]
    pub ward: u32,
    #[serde(default)]
    pub block: u32,
    #[serde(default)]
    pub phys_min: f64,
    #[serde(default)]
    pub phys_max: f64,
    #[serde(default)]
    pub crit_chance: f64,
    #[serde(default)]
    pub attack_rate: f64,
    #[serde(default)]
    pub reload_time: f64,
    #[serde(default)]
    pub spirit: u32,
    #[serde(default)]
    pub charm_limit: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct CraftEssenceCatalogEntry {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub tier: String,
    #[serde(default)]
    pub essence_type: String,
    #[serde(default)]
    pub tier_level: u32,
    #[serde(default)]
    pub is_corrupted: bool,
    #[serde(default)]
    pub spawns_fractured: bool,
    #[serde(default)]
    pub mods_by_slot: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct CraftBaseCatalog {
    #[serde(default)]
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default)]
    pub game_patch: String,
    #[serde(default)]
    pub weight_source: String,
    #[serde(default)]
    pub weight_count: usize,
    #[serde(default)]
    pub override_count: usize,
    #[serde(default)]
    pub bases: Vec<CraftBaseEntry>,
    #[serde(default)]
    pub essences: Vec<CraftEssenceCatalogEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PobCraftPoolRequest {
    pub base_name: String,
    #[serde(default = "default_craft_ilvl")]
    pub item_level: u32,
    #[serde(default = "default_true_flag")]
    pub include_pob_impact: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_name: Option<String>,
}

fn default_craft_ilvl() -> u32 {
    82
}

fn default_true_flag() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct CraftModRange {
    #[serde(default)]
    pub lo: f64,
    #[serde(default)]
    pub hi: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct CraftStudioModTier {
    #[serde(default)]
    pub mod_id: String,
    #[serde(default)]
    pub affix: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub lines: Vec<String>,
    #[serde(default)]
    pub ranges: Vec<CraftModRange>,
    #[serde(default)]
    pub level: u32,
    #[serde(default)]
    pub tier_rank: u32,
    #[serde(default)]
    pub total_tiers: u32,
    #[serde(default)]
    pub weight: f64,
    #[serde(default)]
    pub weight_estimated: bool,
    #[serde(default)]
    pub odds_pct: f64,
    #[serde(default)]
    pub delta_dps_pct: f64,
    #[serde(default)]
    pub delta_ehp_pct: f64,
    #[serde(default)]
    pub delta_score: f64,
    #[serde(default)]
    pub mod_tags: Vec<String>,
    #[serde(default)]
    pub granted_tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trade_hash: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct CraftStudioModGroup {
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub pool: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub top_mod_id: String,
    #[serde(default)]
    pub top_text: String,
    #[serde(default)]
    pub top_level: u32,
    #[serde(default)]
    pub total_base_tiers: u32,
    #[serde(default)]
    pub eligible_tier_count: u32,
    #[serde(default)]
    pub group_weight: f64,
    #[serde(default)]
    pub odds_pct: f64,
    #[serde(default)]
    pub max_delta_dps_pct: f64,
    #[serde(default)]
    pub max_delta_ehp_pct: f64,
    #[serde(default)]
    pub max_delta_score: f64,
    #[serde(default)]
    pub mod_tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lord_tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bloodvial: Option<String>,
    #[serde(default)]
    pub tiers: Vec<CraftStudioModTier>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct CraftStudioEssenceMod {
    #[serde(default)]
    pub essence_name: String,
    #[serde(default)]
    pub essence_type: String,
    #[serde(default)]
    pub tier_level: u32,
    #[serde(default)]
    pub is_corrupted: bool,
    #[serde(default)]
    pub spawns_fractured: bool,
    #[serde(default)]
    pub mod_id: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub affix: String,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub level: u32,
    #[serde(default)]
    pub lines: Vec<String>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub ranges: Vec<CraftModRange>,
    #[serde(default)]
    pub mod_tags: Vec<String>,
    #[serde(default)]
    pub granted_tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct CraftStudioAugmentEntry {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub augment_type: String,
    #[serde(default)]
    pub level_req: u32,
    #[serde(default)]
    pub mod_summary: String,
    #[serde(default)]
    pub limit: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct CraftStudioModPool {
    #[serde(default)]
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default)]
    pub base_name: String,
    #[serde(default)]
    pub item_type: String,
    #[serde(default)]
    pub sub_type: String,
    #[serde(default)]
    pub essence_key: String,
    #[serde(default)]
    pub item_level: u32,
    #[serde(default)]
    pub max_prefixes: u32,
    #[serde(default)]
    pub max_suffixes: u32,
    #[serde(default)]
    pub socket_limit: u32,
    #[serde(default)]
    pub base_tags: Vec<String>,
    #[serde(default)]
    pub preserved_bone: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ancient_bone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gnawed_bone: Option<String>,
    #[serde(default)]
    pub weight_mode: String,
    #[serde(default)]
    pub weight_source: String,
    #[serde(default)]
    pub total_prefix_weight: f64,
    #[serde(default)]
    pub total_suffix_weight: f64,
    #[serde(default)]
    pub pob_scored: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_name: Option<String>,
    #[serde(default)]
    pub groups: Vec<CraftStudioModGroup>,
    #[serde(default)]
    pub essences: Vec<CraftStudioEssenceMod>,
    #[serde(default)]
    pub augments: Vec<CraftStudioAugmentEntry>,
    #[serde(default)]
    pub elapsed_ms: u64,
    #[serde(default)]
    pub cached: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PobCraftParseRequest {
    pub raw_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobCraftParsedAffix {
    #[serde(default)]
    pub mod_id: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub affix: String,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub level: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<u32>,
    #[serde(default)]
    pub source_table: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub lines: Vec<String>,
    #[serde(default)]
    pub rolled_values: Vec<f64>,
    #[serde(default)]
    pub fractured: bool,
    #[serde(default)]
    pub desecrated: bool,
    #[serde(default)]
    pub bloodmarked: bool,
    #[serde(default)]
    pub inferred: bool,
    #[serde(default)]
    pub mod_tags: Vec<String>,
    #[serde(default)]
    pub granted_tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PobCraftParsedItem {
    #[serde(default)]
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub base_name: String,
    #[serde(default)]
    pub item_type: String,
    #[serde(default)]
    pub sub_type: String,
    #[serde(default)]
    pub rarity: String,
    #[serde(default)]
    pub item_level: u32,
    #[serde(default)]
    pub quality: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalyst_type: Option<String>,
    #[serde(default)]
    pub catalyst_quality: u32,
    #[serde(default)]
    pub sockets: u32,
    #[serde(default)]
    pub socketed_runes: Vec<String>,
    #[serde(default)]
    pub corrupted: bool,
    #[serde(default)]
    pub double_corrupted: bool,
    #[serde(default)]
    pub sanctified: bool,
    #[serde(default)]
    pub mirrored: bool,
    #[serde(default)]
    pub desecrated: bool,
    #[serde(default)]
    pub unrevealed_prefixes: u32,
    #[serde(default)]
    pub unrevealed_suffixes: u32,
    #[serde(default)]
    pub inferred_affixes: bool,
    #[serde(default)]
    pub max_prefixes: u32,
    #[serde(default)]
    pub max_suffixes: u32,
    #[serde(default)]
    pub implicits: Vec<String>,
    #[serde(default)]
    pub enchants: Vec<String>,
    #[serde(default)]
    pub affixes: Vec<PobCraftParsedAffix>,
}
