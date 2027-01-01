//! Portable Community Guide Pack (`*.guide.json`, `schemaVersion: 1`) Validator & Registry.
//!
//! Strictly data-only JSON (<= 2 MiB), zero raw HTML / script execution, zero silent loot-filter
//! writes. Includes the bundled ARC Overdrive v2.0 Gemling Legionnaire guide pack via
//! `include_str!` and supports importing, switching, deleting, and exporting user packs.

use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Strict maximum guide pack payload size (2 MiB).
pub const MAX_GUIDE_BYTES: usize = 2 * 1024 * 1024;

/// Supported schema version for Omen v7.0+ portable guide packs.
pub const SUPPORTED_SCHEMA_VERSION: u32 = 1;

/// Canonical ID of the bundled ARC Overdrive v2.0 Gemling guide pack.
pub const BUNDLED_ARC_GUIDE_ID: &str = "arc_overdrive_v2_gemling";

/// Embedded ARC Overdrive v2.0 Gemling guide JSON (verified zero-HTML, schemaVersion 1).
pub const BUNDLED_ARC_GUIDE_JSON: &str =
    include_str!("../resources/guides/arc_overdrive_v2_gemling.guide.json");

/// Canonical ID of the bundled ARC Overdrive v3.0 Gemling guide pack.
pub const BUNDLED_ARC_V3_GUIDE_ID: &str = "arc_overdrive_v3_gemling";

/// Embedded ARC Overdrive v3.0 Gemling guide JSON (verified zero-HTML, schemaVersion 1).
pub const BUNDLED_ARC_V3_GUIDE_JSON: &str =
    include_str!("../resources/guides/arc_overdrive_v3_gemling.guide.json");

/// Canonical ID of the bundled Chronomancer Ice Queen Sorceress beginner guide pack.
pub const BUNDLED_ICE_QUEEN_GUIDE_ID: &str = "sorceress_chrono_ice_queen_1_0";

/// Embedded Chronomancer Ice Queen Sorceress guide JSON (verified zero-HTML, schemaVersion 1).
pub const BUNDLED_ICE_QUEEN_GUIDE_JSON: &str =
    include_str!("../resources/guides/sorceress_chrono_ice_queen_1_0.guide.json");

/// Canonical ID of the bundled Essence Drain & Contagion Lich guide pack.
pub const BUNDLED_LICH_GUIDE_ID: &str = "oops_lich_ed_contagion_1_0";

/// Embedded Essence Drain & Contagion Lich guide JSON (verified zero-HTML, schemaVersion 1).
pub const BUNDLED_LICH_GUIDE_JSON: &str =
    include_str!("../resources/guides/oops_lich_ed_contagion_1_0.guide.json");

/// Canonical ID of the bundled Master at Arms Blood-Wave Cyclone + Sandblast guide pack.
pub const BUNDLED_DUELIST_CYCLONE_GUIDE_ID: &str = "kyle_duelist_cyclone_sandblast_100div";

/// Embedded Master at Arms Blood-Wave Cyclone + Sandblast guide JSON.
pub const BUNDLED_DUELIST_CYCLONE_GUIDE_JSON: &str =
    include_str!("../resources/guides/kyle_duelist_cyclone_sandblast_100div.guide.json");

/// Canonical ID of the bundled Shaman Rampage Bear + Walking Calamity guide pack.
pub const BUNDLED_SHAMAN_BEAR_GUIDE_ID: &str = "kyle_shaman_rampage_bear_100div";

/// Embedded Shaman Rampage Bear + Walking Calamity guide JSON.
pub const BUNDLED_SHAMAN_BEAR_GUIDE_JSON: &str =
    include_str!("../resources/guides/kyle_shaman_rampage_bear_100div.guide.json");

/// Canonical ID of the bundled Master at Arms Eviscerate Greentusk Blitz guide pack.
pub const BUNDLED_DUELIST_EVISCERATE_GUIDE_ID: &str = "duelist_maa_eviscerate_1_0";

/// Embedded Master at Arms Eviscerate Greentusk Blitz guide JSON.
pub const BUNDLED_DUELIST_EVISCERATE_GUIDE_JSON: &str =
    include_str!("../resources/guides/duelist_maa_eviscerate_1_0.guide.json");

/// Canonical ID of the bundled Thunder Leap Black Monk v2.0 (Acolyte of Chayula) guide pack.
pub const BUNDLED_MONK_THUNDER_LEAP_GUIDE_ID: &str = "kyle_monk_thunder_leap_chayula_100div";

/// Embedded Thunder Leap Black Monk v2.0 (Acolyte of Chayula) guide JSON.
pub const BUNDLED_MONK_THUNDER_LEAP_GUIDE_JSON: &str =
    include_str!("../resources/guides/kyle_monk_thunder_leap_chayula_100div.guide.json");

/// Canonical ID of the bundled Mountain King 90/90/90/90 Shaman (Kaom's Roots) guide pack.
pub const BUNDLED_SHAMAN_KAOM_GUIDE_ID: &str = "kyle_shaman_mountain_king_kaoms_1_0_1";

/// Embedded Mountain King Shaman guide JSON.
pub const BUNDLED_SHAMAN_KAOM_GUIDE_JSON: &str =
    include_str!("../resources/guides/kyle_shaman_mountain_king_kaoms_1_0_1.guide.json");

/// Canonical ID of the bundled Gas Arrow Thaumic Draw Ritualist guide pack.
pub const BUNDLED_RITUALIST_GAS_GUIDE_ID: &str = "kyle_ritualist_gas_arrow_thaumic_1_0_1";

/// Embedded Gas Arrow Thaumic Draw Ritualist guide JSON.
pub const BUNDLED_RITUALIST_GAS_GUIDE_JSON: &str =
    include_str!("../resources/guides/kyle_ritualist_gas_arrow_thaumic_1_0_1.guide.json");

/// Canonical ID of the bundled Spirit Walker Companion Army guide pack.
pub const BUNDLED_SPIRIT_WALKER_GUIDE_ID: &str = "kyle_spirit_walker_companions_1_0_1";

/// Embedded Spirit Walker Companion Army guide JSON.
pub const BUNDLED_SPIRIT_WALKER_GUIDE_JSON: &str =
    include_str!("../resources/guides/kyle_spirit_walker_companions_1_0_1.guide.json");

/// Canonical ID of the bundled Immortal 90/90/90/CI Soul Extraction Shaman guide pack.
pub const BUNDLED_SHAMAN_SOUL_EXTRACTION_GUIDE_ID: &str =
    "kyle_shaman_immortal90_soul_extraction_1_0_1";

/// Embedded Immortal 90/90/90/CI Soul Extraction Shaman guide JSON.
pub const BUNDLED_SHAMAN_SOUL_EXTRACTION_GUIDE_JSON: &str =
    include_str!("../resources/guides/kyle_shaman_immortal90_soul_extraction_1_0_1.guide.json");

/// Canonical ID of the bundled Quadratic Runic Ward-Slam Titan guide pack.
pub const BUNDLED_TITAN_WARD_SLAM_GUIDE_ID: &str = "kyle_titan_quadratic_ward_slam_1_0_1";

/// Embedded Quadratic Runic Ward-Slam Titan guide JSON.
pub const BUNDLED_TITAN_WARD_SLAM_GUIDE_JSON: &str =
    include_str!("../resources/guides/kyle_titan_quadratic_ward_slam_1_0_1.guide.json");

/// Canonical ID of the bundled Riptide Tasalio's Charge Invoker guide pack.
pub const BUNDLED_INVOKER_RIPTIDE_GUIDE_ID: &str = "kyle_invoker_riptide_tasalio_spear_1_0_1";

/// Embedded Riptide Tasalio's Charge Invoker guide JSON.
pub const BUNDLED_INVOKER_RIPTIDE_GUIDE_JSON: &str =
    include_str!("../resources/guides/kyle_invoker_riptide_tasalio_spear_1_0_1.guide.json");

/// Canonical ID of the bundled Concussive Trap Lv 35 Icy Blast Infiltrator guide pack.
pub const BUNDLED_INFILTRATOR_TRAP_GUIDE_ID: &str =
    "kyle_infiltrator_concussive_trap_icy_blast_1_0_1";

/// Embedded Concussive Trap Lv 35 Icy Blast Infiltrator guide JSON.
pub const BUNDLED_INFILTRATOR_TRAP_GUIDE_JSON: &str =
    include_str!("../resources/guides/kyle_infiltrator_concussive_trap_icy_blast_1_0_1.guide.json");

/// Canonical ID of the bundled Bloodmarked Bone Cage Pin-Bleed Blood Mage guide pack.
pub const BUNDLED_BLOOD_MAGE_BONE_CAGE_GUIDE_ID: &str =
    "kyle_blood_mage_bone_cage_pin_bleed_1_0_1";

/// Embedded Bloodmarked Bone Cage Pin-Bleed Blood Mage guide JSON.
pub const BUNDLED_BLOOD_MAGE_BONE_CAGE_GUIDE_JSON: &str =
    include_str!("../resources/guides/kyle_blood_mage_bone_cage_pin_bleed_1_0_1.guide.json");

/// Canonical ID of the bundled Windripper Auto-Rage Perfect Squall Amazon guide pack.
pub const BUNDLED_AMAZON_WINDRIPPER_GUIDE_ID: &str =
    "kyle_amazon_windripper_auto_rage_squall_1_0_1";

/// Embedded Windripper Auto-Rage Perfect Squall Amazon guide JSON.
pub const BUNDLED_AMAZON_WINDRIPPER_GUIDE_JSON: &str =
    include_str!("../resources/guides/kyle_amazon_windripper_auto_rage_squall_1_0_1.guide.json");

/// Canonical ID of the bundled Gloomswarm Sprint Autobomber Ritualist guide pack.
pub const BUNDLED_RITUALIST_GLOOMFORM_GUIDE_ID: &str =
    "kyle_ritualist_gloomform_procession_1_0_1";

/// Embedded Gloomswarm Sprint Autobomber Ritualist guide JSON.
pub const BUNDLED_RITUALIST_GLOOMFORM_GUIDE_JSON: &str =
    include_str!("../resources/guides/kyle_ritualist_gloomform_procession_1_0_1.guide.json");

/// Canonical ID of the bundled Immortal Headhunter Squire & Chariot Knight guide pack.
pub const BUNDLED_KNIGHT_SQUIRE_GUIDE_ID: &str = "kyle_knight_summon_squire_1_0_1";

/// Embedded Immortal Headhunter Squire & Chariot Knight guide JSON.
pub const BUNDLED_KNIGHT_SQUIRE_GUIDE_JSON: &str =
    include_str!("../resources/guides/kyle_knight_summon_squire_1_0_1.guide.json");

/// Canonical ID of the bundled Oops Whirling Necrotic & Spectral Impale Infiltrator guide pack.
pub const BUNDLED_INFILTRATOR_WHIRLING_GUIDE_ID: &str =
    "oops_infiltrator_whirling_necrotic_1_0_1";

/// Embedded Oops Whirling Necrotic & Spectral Impale Infiltrator guide JSON.
pub const BUNDLED_INFILTRATOR_WHIRLING_GUIDE_JSON: &str =
    include_str!("../resources/guides/oops_infiltrator_whirling_necrotic_1_0_1.guide.json");

/// Ordered registry of all bundled PoE 2 1.0.1 guide packs compiled into the binary.
/// Every entry's canonical ID matches its `<id>.guide.json` filename.
pub const BUNDLED_GUIDE_ENTRIES: &[(&str, &str)] = &[
    (BUNDLED_ARC_GUIDE_ID, BUNDLED_ARC_GUIDE_JSON),
    (BUNDLED_ARC_V3_GUIDE_ID, BUNDLED_ARC_V3_GUIDE_JSON),
    (BUNDLED_ICE_QUEEN_GUIDE_ID, BUNDLED_ICE_QUEEN_GUIDE_JSON),
    (BUNDLED_LICH_GUIDE_ID, BUNDLED_LICH_GUIDE_JSON),
    (
        BUNDLED_DUELIST_CYCLONE_GUIDE_ID,
        BUNDLED_DUELIST_CYCLONE_GUIDE_JSON,
    ),
    (BUNDLED_SHAMAN_BEAR_GUIDE_ID, BUNDLED_SHAMAN_BEAR_GUIDE_JSON),
    (
        BUNDLED_DUELIST_EVISCERATE_GUIDE_ID,
        BUNDLED_DUELIST_EVISCERATE_GUIDE_JSON,
    ),
    (
        BUNDLED_MONK_THUNDER_LEAP_GUIDE_ID,
        BUNDLED_MONK_THUNDER_LEAP_GUIDE_JSON,
    ),
    (BUNDLED_SHAMAN_KAOM_GUIDE_ID, BUNDLED_SHAMAN_KAOM_GUIDE_JSON),
    (
        BUNDLED_RITUALIST_GAS_GUIDE_ID,
        BUNDLED_RITUALIST_GAS_GUIDE_JSON,
    ),
    (
        BUNDLED_SPIRIT_WALKER_GUIDE_ID,
        BUNDLED_SPIRIT_WALKER_GUIDE_JSON,
    ),
    (
        BUNDLED_SHAMAN_SOUL_EXTRACTION_GUIDE_ID,
        BUNDLED_SHAMAN_SOUL_EXTRACTION_GUIDE_JSON,
    ),
    (
        BUNDLED_TITAN_WARD_SLAM_GUIDE_ID,
        BUNDLED_TITAN_WARD_SLAM_GUIDE_JSON,
    ),
    (
        BUNDLED_INVOKER_RIPTIDE_GUIDE_ID,
        BUNDLED_INVOKER_RIPTIDE_GUIDE_JSON,
    ),
    (
        BUNDLED_INFILTRATOR_TRAP_GUIDE_ID,
        BUNDLED_INFILTRATOR_TRAP_GUIDE_JSON,
    ),
    (
        BUNDLED_BLOOD_MAGE_BONE_CAGE_GUIDE_ID,
        BUNDLED_BLOOD_MAGE_BONE_CAGE_GUIDE_JSON,
    ),
    (
        BUNDLED_AMAZON_WINDRIPPER_GUIDE_ID,
        BUNDLED_AMAZON_WINDRIPPER_GUIDE_JSON,
    ),
    (
        BUNDLED_RITUALIST_GLOOMFORM_GUIDE_ID,
        BUNDLED_RITUALIST_GLOOMFORM_GUIDE_JSON,
    ),
    (
        BUNDLED_KNIGHT_SQUIRE_GUIDE_ID,
        BUNDLED_KNIGHT_SQUIRE_GUIDE_JSON,
    ),
    (
        BUNDLED_INFILTRATOR_WHIRLING_GUIDE_ID,
        BUNDLED_INFILTRATOR_WHIRLING_GUIDE_JSON,
    ),
];

static RE_VALID_SLUG: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^[a-z0-9_-]{3,48}$").expect("valid slug regex"));

static RE_FORBIDDEN_HTML_TAG: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"<[/!?a-zA-Z]").expect("valid html tag regex"));

static RE_FORBIDDEN_EVENT_HANDLER: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)\bon[a-z]{2,40}\s*=").expect("valid event handler regex"));

static RE_FORBIDDEN_PROTOCOL: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)(?:javascript|vbscript|data)\s*:").expect("valid protocol regex")
});

fn default_min_level() -> i32 {
    1
}

fn default_max_level() -> i32 {
    100
}

fn default_game_version() -> String {
    "1.0".to_string()
}

fn default_guide_version() -> String {
    "1.0.0".to_string()
}

// ---------------------------------------------------------------------------
// Portable Guide Pack Schema (`schemaVersion: 1`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideClassInfo {
    #[serde(default)]
    pub base_class: String,
    #[serde(default)]
    pub ascendancy: String,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideAnoint {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub oils: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideTreeStep {
    #[serde(default)]
    pub idx: u32,
    #[serde(default)]
    pub start: u32,
    #[serde(default)]
    pub end: u32,
    #[serde(default)]
    pub dir: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub level_range: String,
    #[serde(default)]
    pub has_attr: bool,
    #[serde(default)]
    pub benefit: String,
    #[serde(default)]
    pub hint: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuidePassiveNode {
    #[serde(default)]
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_id: Option<u32>,
    #[serde(default)]
    pub weapon_set: u8,
    #[serde(default = "default_min_level")]
    pub min_level: i32,
    #[serde(default = "default_max_level")]
    pub max_level: i32,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideTree {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bis_anoint: Option<GuideAnoint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_anoint: Option<GuideAnoint>,
    #[serde(default)]
    pub main_steps: Vec<GuideTreeStep>,
    #[serde(default)]
    pub asc_steps: Vec<GuideTreeStep>,
    #[serde(default)]
    pub passives: Vec<GuidePassiveNode>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideStage {
    #[serde(default = "default_min_level")]
    pub min_level: i32,
    #[serde(default = "default_max_level")]
    pub max_level: i32,
    #[serde(default)]
    pub act_label: String,
    #[serde(default)]
    pub loop_summary: String,
    #[serde(default)]
    pub clearing_steps: Vec<String>,
    #[serde(default)]
    pub bossing_steps: Vec<String>,
    #[serde(default)]
    pub jeweller_and_spirit_note: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideLevelMilestone {
    #[serde(default)]
    pub level: i32,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub body: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideUpgradeItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub kind: String, // "skill" | "support" | "spirit" | "asc" | "gear"
    #[serde(default)]
    pub head: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideUpgradeTier {
    #[serde(default = "default_min_level")]
    pub min_level: i32,
    #[serde(default = "default_max_level")]
    pub max_level: i32,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub items: Vec<GuideUpgradeItem>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideGemAdviceRule {
    #[serde(default = "default_max_level")]
    pub max_level: i32,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub warning: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideGemAdvice {
    #[serde(default)]
    pub skill: Vec<GuideGemAdviceRule>,
    #[serde(default)]
    pub spirit: Vec<GuideGemAdviceRule>,
    #[serde(default)]
    pub support: Vec<GuideGemAdviceRule>,
    #[serde(default)]
    pub boss_tip: Vec<GuideGemAdviceRule>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideSlotNote {
    #[serde(default = "default_min_level")]
    pub min_level: i32,
    #[serde(default = "default_max_level")]
    pub max_level: i32,
    #[serde(default)]
    pub note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unique_name: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideChaseUnique {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub slot: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideGearAndCrafting {
    #[serde(default)]
    pub slots: BTreeMap<String, Vec<GuideSlotNote>>,
    #[serde(default)]
    pub chase_uniques: Vec<GuideChaseUnique>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideReadinessTargets {
    #[serde(default)]
    pub min_chaos_res: i32,
    #[serde(default)]
    pub min_worst_max_hit: i32,
    #[serde(default)]
    pub min_move_speed: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideEndgameDefaults {
    #[serde(default)]
    pub vendor_regex_50: String,
    #[serde(default)]
    pub waystone_overrides: BTreeMap<String, String>,
    #[serde(default)]
    pub readiness_targets: GuideReadinessTargets,
}

/// Complete single-file portable community guide pack (`*.guide.json`, `schemaVersion: 1`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuidePack {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub author: String,
    #[serde(default = "default_guide_version")]
    pub guide_version: String,
    #[serde(default = "default_game_version")]
    pub game_version: String,
    #[serde(default)]
    pub source_url: String,
    #[serde(default)]
    pub description: String,
    #[serde(default, rename = "class")]
    pub class_info: GuideClassInfo,
    #[serde(default)]
    pub pob_share_code: String,
    #[serde(default)]
    pub tree: GuideTree,
    #[serde(default)]
    pub stages: Vec<GuideStage>,
    #[serde(default)]
    pub level_up_milestones: Vec<GuideLevelMilestone>,
    #[serde(default)]
    pub upgrade_roadmap: Vec<GuideUpgradeTier>,
    #[serde(default)]
    pub gem_advice: GuideGemAdvice,
    #[serde(default)]
    pub gear_and_crafting: GuideGearAndCrafting,
    #[serde(default)]
    pub quest_choices: BTreeMap<String, String>,
    #[serde(default)]
    pub zone_tip_overrides: BTreeMap<String, String>,
    #[serde(default)]
    pub endgame: GuideEndgameDefaults,
}

/// Compact metadata summary for the Guide Pack picker UI (`GET /api/guides`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideSummary {
    pub id: String,
    pub name: String,
    pub author: String,
    pub guide_version: String,
    pub game_version: String,
    pub source_url: String,
    pub base_class: String,
    pub ascendancy: String,
    pub tags: Vec<String>,
    pub bundled: bool,
    pub passive_count: usize,
    pub stage_count: usize,
    pub milestone_count: usize,
}

/// Input payload for exporting the user's current live character/notes as a shareable starter pack.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StarterGuideExportInput {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub base_class: String,
    #[serde(default)]
    pub ascendancy: String,
    #[serde(default)]
    pub level: i32,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub source_url: String,
    #[serde(default)]
    pub pob_share_code: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub active_skills: Vec<String>,
    #[serde(default)]
    pub passive_ids: Vec<String>,
    #[serde(default)]
    pub passive_node_ids: Vec<u32>,
    #[serde(default)]
    pub notes: String,
}

// ---------------------------------------------------------------------------
// Consumer Helpers on `GuidePack`
// ---------------------------------------------------------------------------

fn canonical_slot_key(raw: &str) -> &'static str {
    let norm: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    match norm.as_str() {
        "weapon" | "weapon1" | "mainhand" => "weapon1",
        "weapon2" | "offhand" => "weapon2",
        "bodyarmour" | "bodyarmour1" | "body" | "chest" => "bodyarmour",
        "gloves" | "gloves1" => "gloves",
        "boots" | "boots1" => "boots",
        "helm" | "helm1" | "helmet" => "helmet",
        "ring1" => "ring1",
        "ring2" => "ring2",
        "ring3" => "ring3",
        "amulet" | "amulet1" => "amulet",
        "belt" | "belt1" => "belt",
        "flask" | "flask1" | "flask2" | "flasks" | "flaskscharms" | "charms" => "flasks",
        _ => "",
    }
}

impl GuidePack {
    pub fn summary(&self, bundled: bool) -> GuideSummary {
        GuideSummary {
            id: self.id.clone(),
            name: self.name.clone(),
            author: self.author.clone(),
            guide_version: self.guide_version.clone(),
            game_version: self.game_version.clone(),
            source_url: self.source_url.clone(),
            base_class: self.class_info.base_class.clone(),
            ascendancy: self.class_info.ascendancy.clone(),
            tags: self.class_info.tags.clone(),
            bundled,
            passive_count: self.tree.passives.len(),
            stage_count: self.stages.len(),
            milestone_count: self.level_up_milestones.len(),
        }
    }

    /// Lookup exact level-up milestone notification for `lvl` (used by `log_parser.rs`).
    pub fn milestone_for_level(&self, lvl: i32) -> Option<&GuideLevelMilestone> {
        self.level_up_milestones.iter().find(|m| m.level == lvl)
    }

    /// Lookup active leveling stage playbook for `lvl`.
    pub fn stage_for_level(&self, lvl: i32) -> Option<&GuideStage> {
        self.stages
            .iter()
            .find(|s| lvl >= s.min_level && lvl <= s.max_level)
            .or_else(|| self.stages.last())
    }

    /// Resolve gem-cutting advice for `kind` (`"skill" | "spirit" | "support" | "bossTip"`) at `lvl`.
    pub fn gem_advice_for(&self, kind: &str, lvl: i32) -> Option<&GuideGemAdviceRule> {
        let rules = match kind.trim().to_ascii_lowercase().as_str() {
            "spirit" => &self.gem_advice.spirit,
            "support" => &self.gem_advice.support,
            "bosstip" | "boss_tip" | "boss" => &self.gem_advice.boss_tip,
            _ => &self.gem_advice.skill,
        };
        if rules.is_empty() {
            return None;
        }
        // Pick the tightest rule whose max_level >= lvl (tolerating unsorted user JSON cleanly)
        let mut best_match: Option<&GuideGemAdviceRule> = None;
        for rule in rules {
            if lvl <= rule.max_level {
                best_match = match best_match {
                    None => Some(rule),
                    Some(prev) if rule.max_level < prev.max_level => Some(rule),
                    Some(prev) => Some(prev),
                };
            }
        }
        best_match.or_else(|| rules.iter().max_by_key(|r| r.max_level))
    }

    /// Resolve gear/crafting slot guidance for `slot` (tolerant of `"Weapon 1"` vs `"Weapon1"`, etc.) at `lvl`.
    pub fn slot_note_for(&self, slot: &str, lvl: i32) -> Option<&GuideSlotNote> {
        let target_canon = canonical_slot_key(slot);
        let list = self.gear_and_crafting.slots.get(slot).or_else(|| {
            self.gear_and_crafting
                .slots
                .iter()
                .find(|(k, _)| {
                    k.eq_ignore_ascii_case(slot)
                        || (!target_canon.is_empty() && canonical_slot_key(k) == target_canon)
                })
                .map(|(_, v)| v)
        })?;

        list.iter()
            .find(|n| lvl >= n.min_level && lvl <= n.max_level)
            .or_else(|| list.last())
    }

    /// Lookup guide-specific zone tip override (case-insensitive substring or exact match).
    pub fn zone_tip_for(&self, zone_name: &str) -> Option<&str> {
        let zl = zone_name.trim().to_ascii_lowercase();
        if zl.is_empty() {
            return None;
        }
        if let Some(exact) = self.zone_tip_overrides.get(&zl) {
            return Some(exact.as_str());
        }
        self.zone_tip_overrides
            .iter()
            .find(|(k, _)| {
                let kl = k.to_ascii_lowercase();
                zl == kl || zl.contains(&kl)
            })
            .map(|(_, v)| v.as_str())
    }
}

// ---------------------------------------------------------------------------
// Strict Security Validator
// ---------------------------------------------------------------------------

fn check_string_safe(text: &str, path: &str) -> Result<(), String> {
    if RE_FORBIDDEN_HTML_TAG.is_match(text) {
        return Err(format!(
            "Security violation at '{}': raw HTML tags are forbidden in guide packs",
            path
        ));
    }
    if text.contains("</") {
        return Err(format!(
            "Security violation at '{}': closing HTML tags are forbidden in guide packs",
            path
        ));
    }
    if RE_FORBIDDEN_PROTOCOL.is_match(text) {
        return Err(format!(
            "Security violation at '{}': script/data URI protocols are forbidden in guide packs",
            path
        ));
    }
    if RE_FORBIDDEN_EVENT_HANDLER.is_match(text) {
        return Err(format!(
            "Security violation at '{}': inline event handlers (on*=) are forbidden in guide packs",
            path
        ));
    }
    Ok(())
}

fn walk_value_for_safety(val: &Value, path: &str, depth: usize) -> Result<(), String> {
    if depth > 32 {
        return Err("Guide JSON nesting depth exceeds safe limit (32)".to_string());
    }
    match val {
        Value::String(s) => check_string_safe(s, path),
        Value::Array(arr) => {
            for (idx, item) in arr.iter().enumerate() {
                walk_value_for_safety(item, &format!("{}[{}]", path, idx), depth + 1)?;
            }
            Ok(())
        }
        Value::Object(map) => {
            for (k, v) in map {
                let child_path = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{}.{}", path, k)
                };
                check_string_safe(k, &child_path)?;
                walk_value_for_safety(v, &child_path, depth + 1)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// Strictly validate raw JSON bytes as a safe, `schemaVersion: 1` [`GuidePack`].
///
/// Security guarantees:
/// - Rejects payloads `> 2 MiB` or empty.
/// - Recursively rejects ANY raw HTML tags, `javascript:`/`vbscript:`/`data:text/html`, or `on*=` handlers.
/// - Requires `schemaVersion == 1`.
/// - Requires `id` matching `^[a-z0-9_-]{3,48}$`.
/// - Requires `sourceUrl` (when non-empty) to start with `https://` with no whitespace.
pub fn validate_guide_pack(raw_bytes: &[u8]) -> Result<GuidePack, String> {
    if raw_bytes.is_empty() {
        return Err("Guide pack is empty".to_string());
    }
    if raw_bytes.len() > MAX_GUIDE_BYTES {
        return Err(format!(
            "Guide pack size ({} bytes) exceeds 2 MiB limit ({} bytes)",
            raw_bytes.len(),
            MAX_GUIDE_BYTES
        ));
    }

    let raw_str = std::str::from_utf8(raw_bytes)
        .map_err(|e| format!("Guide pack must be valid UTF-8: {}", e))?;

    let val: Value =
        serde_json::from_str(raw_str).map_err(|e| format!("Invalid guide JSON syntax: {}", e))?;

    if !val.is_object() {
        return Err("Guide pack root must be a JSON object".to_string());
    }

    // Security scan EVERY string key and value in the entire JSON tree before deserialization
    walk_value_for_safety(&val, "", 0)?;

    let pack: GuidePack = serde_json::from_value(val)
        .map_err(|e| format!("Guide pack schema error: {}", e))?;

    if pack.schema_version != SUPPORTED_SCHEMA_VERSION {
        return Err(format!(
            "Unsupported schemaVersion {} (expected {})",
            pack.schema_version, SUPPORTED_SCHEMA_VERSION
        ));
    }

    if !RE_VALID_SLUG.is_match(&pack.id) {
        return Err(format!(
            "Invalid guide id '{}': must match ^[a-z0-9_-]{{3,48}}$",
            pack.id
        ));
    }

    let name_trimmed = pack.name.trim();
    if name_trimmed.is_empty() {
        return Err("Guide 'name' cannot be empty".to_string());
    }
    if name_trimmed.chars().count() > 120 {
        return Err("Guide 'name' exceeds 120 characters".to_string());
    }

    let url = pack.source_url.trim();
    if !url.is_empty() {
        if !url.starts_with("https://") || url.len() <= 8 {
            return Err(format!(
                "Invalid sourceUrl '{}': must start with https:// (or be empty)",
                url
            ));
        }
        if url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | '<' | '>'))
        {
            return Err(
                "Invalid sourceUrl: cannot contain whitespace, quotes, angle brackets, or control characters"
                    .to_string(),
            );
        }
    }

    Ok(pack)
}

// ---------------------------------------------------------------------------
// Guide Registry (Bundled + User `*.guide.json` Directory)
// ---------------------------------------------------------------------------

pub struct GuideRegistry;

impl GuideRegistry {
    /// Return all bundled guide packs compiled into the binary.
    pub fn bundled_guides() -> Vec<GuidePack> {
        let mut out = Vec::with_capacity(BUNDLED_GUIDE_ENTRIES.len());
        for &(_, raw_json) in BUNDLED_GUIDE_ENTRIES {
            if let Ok(pack) = validate_guide_pack(raw_json.as_bytes()) {
                out.push(pack);
            }
        }
        out
    }

    /// Check whether `id` belongs to an immutable bundled guide pack.
    pub fn is_bundled_id(id: &str) -> bool {
        BUNDLED_GUIDE_ENTRIES.iter().any(|&(bid, _)| bid == id)
    }

    fn user_guide_path(user_guides_dir: &Path, id: &str) -> Option<PathBuf> {
        if !RE_VALID_SLUG.is_match(id) {
            return None;
        }
        Some(user_guides_dir.join(format!("{}.guide.json", id)))
    }

    /// Resolve a user guide file by its internal `pack.id`.
    /// Fast-paths `<id>.guide.json`, then falls back to scanning all `*.guide.json` files
    /// in `user_guides_dir` so user-renamed files never 404 when selected or deleted.
    fn find_user_guide_by_id(user_guides_dir: &Path, id: &str) -> Option<(PathBuf, GuidePack)> {
        if let Some(path) = Self::user_guide_path(user_guides_dir, id) {
            if path.is_file() {
                if let Ok(meta) = fs::metadata(&path) {
                    if meta.len() as usize <= MAX_GUIDE_BYTES {
                        if let Ok(bytes) = fs::read(&path) {
                            if let Ok(pack) = validate_guide_pack(&bytes) {
                                if pack.id == id {
                                    return Some((path, pack));
                                }
                            }
                        }
                    }
                }
            }
        }

        let entries = fs::read_dir(user_guides_dir).ok()?;
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !fname.ends_with(".guide.json") {
                continue;
            }
            if let Ok(meta) = fs::metadata(&path) {
                if meta.len() as usize > MAX_GUIDE_BYTES {
                    continue;
                }
            }
            if let Ok(bytes) = fs::read(&path) {
                if let Ok(pack) = validate_guide_pack(&bytes) {
                    if pack.id == id {
                        return Some((path, pack));
                    }
                }
            }
        }
        None
    }

    /// List summaries for all bundled guides followed by all valid user `*.guide.json` packs.
    pub fn load_all(user_guides_dir: &Path) -> Vec<GuideSummary> {
        let mut summaries = Vec::new();
        let mut seen_ids: HashSet<String> = HashSet::new();

        for g in Self::bundled_guides() {
            seen_ids.insert(g.id.clone());
            summaries.push(g.summary(true));
        }

        let mut user_summaries = Vec::new();
        if let Ok(entries) = fs::read_dir(user_guides_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let fname = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("");
                if !fname.ends_with(".guide.json") {
                    continue;
                }
                if let Ok(meta) = fs::metadata(&path) {
                    if meta.len() as usize > MAX_GUIDE_BYTES {
                        continue;
                    }
                }
                if let Ok(bytes) = fs::read(&path) {
                    if let Ok(pack) = validate_guide_pack(&bytes) {
                        if seen_ids.insert(pack.id.clone()) {
                            user_summaries.push(pack.summary(false));
                        }
                    }
                }
            }
        }

        user_summaries.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        summaries.extend(user_summaries);
        summaries
    }

    /// Load a single validated [`GuidePack`] by `id` (bundled first, then user directory).
    pub fn load_by_id(id: &str, user_guides_dir: &Path) -> Option<GuidePack> {
        if !RE_VALID_SLUG.is_match(id) {
            return None;
        }
        if let Some(bundled) = Self::bundled_guides().into_iter().find(|g| g.id == id) {
            return Some(bundled);
        }
        Self::find_user_guide_by_id(user_guides_dir, id).map(|(_, pack)| pack)
    }

    /// Validate and save a community `*.guide.json` pack into `user_guides_dir`.
    /// If the pack's `id` matches a bundled guide ID, it is cleanly suffixed so bundled guides
    /// are never shadowed or overwritten.
    pub fn import_guide_json(raw_bytes: &[u8], user_guides_dir: &Path) -> Result<GuidePack, String> {
        let mut pack = validate_guide_pack(raw_bytes)?;

        if Self::is_bundled_id(&pack.id) {
            let mut candidate = Self::suffix_slug(&pack.id, "_custom");
            let mut n = 2u32;
            while Self::is_bundled_id(&candidate)
                || user_guides_dir
                    .join(format!("{}.guide.json", candidate))
                    .exists()
            {
                candidate = Self::suffix_slug(&pack.id, &format!("_custom{}", n));
                n += 1;
                if n > 999 {
                    return Err("Too many colliding custom guide copies".to_string());
                }
            }
            pack.id = candidate;
        }

        fs::create_dir_all(user_guides_dir).map_err(|e| {
            format!(
                "Failed to create user guides dir {:?}: {}",
                user_guides_dir, e
            )
        })?;

        let serialized = serde_json::to_string_pretty(&pack)
            .map_err(|e| format!("Failed to serialize guide pack: {}", e))?;
        if serialized.len() > MAX_GUIDE_BYTES {
            return Err("Serialized guide pack exceeds 2 MiB limit".to_string());
        }

        let target = Self::user_guide_path(user_guides_dir, &pack.id)
            .ok_or_else(|| "Resolved guide id failed slug validation".to_string())?;

        let tmp = target.with_extension("json.tmp");
        if fs::write(&tmp, &serialized).is_ok() {
            if fs::rename(&tmp, &target).is_ok() {
                return Ok(pack);
            }
            let _ = fs::remove_file(&tmp);
        }
        fs::write(&target, serialized)
            .map_err(|e| format!("Failed to write guide file {:?}: {}", target, e))?;

        Ok(pack)
    }

    /// Delete a user-imported guide pack. Refuses to delete bundled guides or invalid slugs.
    pub fn delete_user_guide(id: &str, user_guides_dir: &Path) -> Result<(), String> {
        if !RE_VALID_SLUG.is_match(id) {
            return Err(format!("Invalid guide id '{}'", id));
        }
        if Self::is_bundled_id(id) {
            return Err(format!("Cannot delete bundled guide pack '{}'", id));
        }
        let Some((target, _)) = Self::find_user_guide_by_id(user_guides_dir, id) else {
            return Err(format!("User guide '{}' not found", id));
        };
        fs::remove_file(&target)
            .map_err(|e| format!("Failed to remove guide {:?}: {}", target, e))
    }

    /// Build a valid, shareable `schemaVersion: 1` starter `GuidePack` from the user's current
    /// live character, active skills, passives, and notes.
    pub fn export_starter_guide(input: StarterGuideExportInput) -> Result<GuidePack, String> {
        let base_class = input.base_class.trim().to_string();
        let ascendancy = input.ascendancy.trim().to_string();

        let name = if input.name.trim().is_empty() {
            if !ascendancy.is_empty() && !base_class.is_empty() {
                format!("Custom {} ({}) Guide", ascendancy, base_class)
            } else if !ascendancy.is_empty() {
                format!("Custom {} Guide", ascendancy)
            } else if !base_class.is_empty() {
                format!("Custom {} Starter Guide", base_class)
            } else {
                "Custom Starter Guide".to_string()
            }
        } else {
            input.name.trim().chars().take(120).collect()
        };

        let raw_slug = if !input.id.trim().is_empty() {
            input.id.trim().to_string()
        } else {
            name.clone()
        };
        let mut slug = Self::slugify(&raw_slug);
        if Self::is_bundled_id(&slug) {
            slug = Self::suffix_slug(&slug, "_export");
        }

        let mut passives: Vec<GuidePassiveNode> = Vec::new();
        for pid in &input.passive_ids {
            let trimmed = pid.trim();
            if !trimmed.is_empty() {
                passives.push(GuidePassiveNode {
                    id: trimmed.to_string(),
                    node_id: None,
                    weapon_set: 0,
                    min_level: 1,
                    max_level: 100,
                    note: String::new(),
                });
            }
        }
        for &nid in &input.passive_node_ids {
            passives.push(GuidePassiveNode {
                id: format!("node_{}", nid),
                node_id: Some(nid),
                weapon_set: 0,
                min_level: 1,
                max_level: 100,
                note: String::new(),
            });
        }

        let skills_summary = if input.active_skills.is_empty() {
            "Add your primary clearing and bossing Skill Gems here.".to_string()
        } else {
            format!("Core Skills: {}", input.active_skills.join(" · "))
        };

        let clearing_steps = if input.active_skills.is_empty() {
            vec!["**Primary Clear Skill:** Hold/cast to clear packs cleanly.".to_string()]
        } else {
            input
                .active_skills
                .iter()
                .take(4)
                .map(|sk| format!("**{}:** Active skill in live PoB2 setup.", sk.trim()))
                .collect()
        };

        let lvl = input.level.clamp(1, 100);
        let stage = GuideStage {
            min_level: 1,
            max_level: 100,
            act_label: format!("Live Snapshot (Lv {})", lvl),
            loop_summary: if input.notes.trim().is_empty() {
                skills_summary.clone()
            } else {
                input.notes.trim().to_string()
            },
            clearing_steps,
            bossing_steps: vec![
                "Apply your primary Curse/Exposure/Mark, then trigger burst rotation.".to_string(),
            ],
            jeweller_and_spirit_note:
                "Verify unreserved Spirit headroom in PoB2 Calc before enabling extra persistent buffs."
                    .to_string(),
        };

        let pack = GuidePack {
            schema_version: SUPPORTED_SCHEMA_VERSION,
            id: slug,
            name,
            author: if input.author.trim().is_empty() {
                "Omen Community Author".to_string()
            } else {
                input.author.trim().to_string()
            },
            guide_version: "1.0.0".to_string(),
            game_version: "1.0".to_string(),
            source_url: input.source_url.trim().to_string(),
            description: if input.description.trim().is_empty() {
                skills_summary.clone()
            } else {
                input.description.trim().to_string()
            },
            class_info: GuideClassInfo {
                base_class,
                ascendancy,
                tags: input.tags,
            },
            pob_share_code: input.pob_share_code.trim().to_string(),
            tree: GuideTree {
                passives,
                ..Default::default()
            },
            stages: vec![stage],
            gem_advice: GuideGemAdvice {
                skill: vec![GuideGemAdviceRule {
                    max_level: 100,
                    text: skills_summary,
                    warning: String::new(),
                }],
                spirit: vec![GuideGemAdviceRule {
                    max_level: 100,
                    text: "Check unreserved Spirit before adding persistent buffs or multiplier supports."
                        .to_string(),
                    warning: String::new(),
                }],
                support: vec![GuideGemAdviceRule {
                    max_level: 100,
                    text: "Watch Mana/Spirit cost multipliers on higher-tier support gems.".to_string(),
                    warning: String::new(),
                }],
                boss_tip: vec![GuideGemAdviceRule {
                    max_level: 100,
                    text: "Cap Elemental Resistances and verify Worst Max Hit before endgame bosses."
                        .to_string(),
                    warning: String::new(),
                }],
            },
            endgame: GuideEndgameDefaults {
                readiness_targets: GuideReadinessTargets {
                    min_chaos_res: 20,
                    min_worst_max_hit: 3000,
                    min_move_speed: 20,
                },
                ..Default::default()
            },
            ..Default::default()
        };

        // Self-validate serialized JSON to guarantee 100% re-import compatibility & zero HTML!
        let bytes = serde_json::to_vec_pretty(&pack)
            .map_err(|e| format!("Failed to encode exported guide: {}", e))?;
        validate_guide_pack(&bytes)
    }

    fn slugify(raw: &str) -> String {
        let mut out = String::new();
        let mut prev_sep = false;
        for ch in raw.chars() {
            let lower = ch.to_ascii_lowercase();
            if lower.is_ascii_lowercase() || lower.is_ascii_digit() {
                out.push(lower);
                prev_sep = false;
            } else if (lower == '_' || lower == '-' || lower.is_whitespace())
                && !out.is_empty()
                && !prev_sep
            {
                out.push('_');
                prev_sep = true;
            }
            if out.len() >= 48 {
                break;
            }
        }
        let trimmed = out.trim_matches(|c| c == '_' || c == '-').to_string();
        if trimmed.len() >= 3 {
            trimmed
        } else {
            format!("guide_{}", if trimmed.is_empty() { "pack" } else { &trimmed })
        }
    }

    fn suffix_slug(base: &str, suffix: &str) -> String {
        let max_base = 48usize.saturating_sub(suffix.len());
        let clipped: String = base.chars().take(max_base).collect();
        format!("{}{}", clipped.trim_end_matches('_'), suffix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    #[test]
    fn bundled_arc_guide_passes_strict_validation_and_preserves_full_data() {
        let pack = validate_guide_pack(BUNDLED_ARC_GUIDE_JSON.as_bytes())
            .expect("bundled ARC v2.0 guide must pass validate_guide_pack");

        assert_eq!(pack.schema_version, 1);
        assert_eq!(pack.id, BUNDLED_ARC_GUIDE_ID);
        assert_eq!(pack.class_info.base_class, "Mercenary");
        assert_eq!(pack.class_info.ascendancy, "Gemling Legionnaire");
        assert_eq!(pack.tree.main_steps.len(), 12);
        assert_eq!(pack.tree.asc_steps.len(), 4);
        assert_eq!(pack.tree.passives.len(), 151);
        assert_eq!(pack.stages.len(), 5);
        assert_eq!(pack.level_up_milestones.len(), 10);
        assert_eq!(pack.upgrade_roadmap.len(), 7);
        assert!(pack.gear_and_crafting.slots.len() >= 10);
        assert!(pack.gear_and_crafting.chase_uniques.len() >= 4);

        // Helper lookups
        let ms14 = pack.milestone_for_level(14).expect("Lv 14 milestone");
        assert!(ms14.body.contains("Galvanic Rounds"));

        let ms58 = pack.milestone_for_level(58).expect("Lv 58 milestone");
        assert!(ms58.body.contains("120"));

        let sp = pack.gem_advice_for("spirit", 60).expect("Lv 60 spirit advice");
        assert!(sp.text.contains("120-Spirit"));
        assert!(sp.warning.contains("0-Headroom"));

        let sk = pack.gem_advice_for("skill", 10).expect("Lv 10 skill advice");
        assert!(sk.text.contains("Permafrost"));

        let w1 = pack.slot_note_for("Weapon1", 70).expect("Weapon1 note alias");
        assert!(w1.note.contains("Intricate Crossbow"));

        let tip = pack.zone_tip_for("Ogham Farmlands").expect("Ogham Farmlands tip");
        assert!(tip.contains("Galvanic Rounds"));
    }

    #[test]
    fn bundled_ice_queen_guide_passes_strict_validation_and_has_131_passives() {
        let pack = validate_guide_pack(BUNDLED_ICE_QUEEN_GUIDE_JSON.as_bytes())
            .expect("bundled Chronomancer Ice Queen guide must pass validate_guide_pack");

        assert_eq!(pack.schema_version, 1);
        assert_eq!(pack.id, BUNDLED_ICE_QUEEN_GUIDE_ID);
        assert_eq!(pack.class_info.base_class, "Sorceress");
        assert_eq!(pack.class_info.ascendancy, "Chronomancer");
        assert_eq!(pack.tree.main_steps.len(), 12);
        assert_eq!(pack.tree.asc_steps.len(), 4);
        assert_eq!(pack.tree.passives.len(), 131);
        assert_eq!(pack.stages.len(), 5);
        assert_eq!(pack.level_up_milestones.len(), 9);
        assert!(pack.gear_and_crafting.slots.len() >= 6);
        assert!(pack.gear_and_crafting.chase_uniques.len() >= 5);

        let sp = pack.gem_advice_for("spirit", 65).expect("Lv 65 spirit advice");
        assert!(sp.text.contains("Cast on Elemental Ailment"));
        let sk = pack.gem_advice_for("skill", 10).expect("Lv 10 skill advice");
        assert!(sk.text.contains("Ice Nova"));
    }

    #[test]
    fn minimal_community_pack_loads_with_defaults() {
        let minimal = br#"{
            "schemaVersion": 1,
            "id": "spark_stormweaver_1_0",
            "name": "Spark Archmage Stormweaver",
            "sourceUrl": "https://pobb.in/spark123",
            "stages": [
                { "minLevel": 1, "maxLevel": 100, "loopSummary": "Stand <1.5m from walls for Spark bounces!" }
            ]
        }"#;
        let pack = validate_guide_pack(minimal).expect("minimal pack with <1.5m must pass");
        assert_eq!(pack.id, "spark_stormweaver_1_0");
        assert_eq!(pack.source_url, "https://pobb.in/spark123");
        assert_eq!(pack.stages.len(), 1);
    }

    #[test]
    fn security_validator_rejects_xss_html_oversized_bad_slug_and_http_url() {
        // Raw <script>
        let xss_script = br#"{"schemaVersion":1,"id":"evil_script","name":"Bad","description":"<script>alert(1)</script>"}"#;
        assert!(validate_guide_pack(xss_script).is_err());

        // <img onerror=...> nested deep inside stages
        let xss_img = br#"{"schemaVersion":1,"id":"evil_img","name":"Bad","stages":[{"clearingSteps":["<img src=x onerror=alert(1)>"]}]}"#;
        assert!(validate_guide_pack(xss_img).is_err());

        // <svg onload=...>
        let xss_svg = br#"{"schemaVersion":1,"id":"evil_svg","name":"Bad","description":"<svg onload=alert(1)>"}"#;
        assert!(validate_guide_pack(xss_svg).is_err());

        // <iframe ...>
        let xss_iframe = br#"{"schemaVersion":1,"id":"evil_iframe","name":"Bad","description":"<iframe src='https://x.test'>"}"#;
        assert!(validate_guide_pack(xss_iframe).is_err());

        // javascript: URI & onclick=
        let xss_js = br#"{"schemaVersion":1,"id":"evil_js","name":"Bad","description":"Click javascript:alert(1)"}"#;
        assert!(validate_guide_pack(xss_js).is_err());

        let xss_click = br#"{"schemaVersion":1,"id":"evil_click","name":"Bad","description":"btn onclick=steal()"}"#;
        assert!(validate_guide_pack(xss_click).is_err());

        // > 2 MiB rejected
        let oversized = vec![b' '; MAX_GUIDE_BYTES + 1];
        assert!(validate_guide_pack(&oversized).is_err());

        // Invalid slug (path traversal, uppercase, too short)
        let bad_slug_1 = br#"{"schemaVersion":1,"id":"../etc/passwd","name":"Bad"}"#;
        assert!(validate_guide_pack(bad_slug_1).is_err());
        let bad_slug_2 = br#"{"schemaVersion":1,"id":"UpperCase","name":"Bad"}"#;
        assert!(validate_guide_pack(bad_slug_2).is_err());
        let bad_slug_3 = br#"{"schemaVersion":1,"id":"ab","name":"Bad"}"#;
        assert!(validate_guide_pack(bad_slug_3).is_err());

        // http:// sourceUrl rejected
        let bad_url = br#"{"schemaVersion":1,"id":"http_guide","name":"Bad","sourceUrl":"http://pobb.in/abc"}"#;
        assert!(validate_guide_pack(bad_url).is_err());

        // Wrong schemaVersion rejected
        let bad_ver = br#"{"schemaVersion":2,"id":"future_pack","name":"Future"}"#;
        assert!(validate_guide_pack(bad_ver).is_err());
    }

    #[test]
    fn hardened_xss_sanitizer_blocks_all_html_tags_long_events_data_uris_and_url_quotes() {
        // Unlisted HTML/MathML/XML tag openers rejected
        let xss_math = br#"{"schemaVersion":1,"id":"evil_math","name":"Bad","description":"<math><mi>x</mi></math>"}"#;
        assert!(validate_guide_pack(xss_math).is_err(), "<math> must be rejected");
        let xss_comment = br#"{"schemaVersion":1,"id":"evil_cmt","name":"Bad","description":"<!-- comment -->"}"#;
        assert!(validate_guide_pack(xss_comment).is_err(), "HTML comment must be rejected");
        let xss_pi = br#"{"schemaVersion":1,"id":"evil_pi","name":"Bad","description":"<?xml version='1.0'?>"}"#;
        assert!(validate_guide_pack(xss_pi).is_err(), "XML PI must be rejected");

        // Long event handlers (>20 chars) rejected
        let xss_long_ev = br#"{"schemaVersion":1,"id":"evil_ev","name":"Bad","description":"x onsecuritypolicyviolation=alert(1)"}"#;
        assert!(
            validate_guide_pack(xss_long_ev).is_err(),
            "onsecuritypolicyviolation= must be rejected"
        );

        // Broad data: URIs rejected (including SVG/base64)
        let xss_data_svg = br#"{"schemaVersion":1,"id":"evil_data","name":"Bad","description":"data:image/svg+xml;base64,PHN2Zz4="}"#;
        assert!(
            validate_guide_pack(xss_data_svg).is_err(),
            "data:image/svg+xml must be rejected"
        );

        // Quotes and angle brackets inside sourceUrl rejected
        let bad_url_dquote = br#"{"schemaVersion":1,"id":"bad_url_dq","name":"Bad","sourceUrl":"https://pobb.in/a\"b"}"#;
        assert!(validate_guide_pack(bad_url_dquote).is_err(), "double quote in sourceUrl must be rejected");
        let bad_url_squote = br#"{"schemaVersion":1,"id":"bad_url_sq","name":"Bad","sourceUrl":"https://pobb.in/a'b"}"#;
        assert!(validate_guide_pack(bad_url_squote).is_err(), "single quote in sourceUrl must be rejected");
        let bad_url_angle = br#"{"schemaVersion":1,"id":"bad_url_ang","name":"Bad","sourceUrl":"https://pobb.in/a>b"}"#;
        assert!(validate_guide_pack(bad_url_angle).is_err(), "angle bracket in sourceUrl must be rejected");
        let bad_url_space = br#"{"schemaVersion":1,"id":"bad_url_sp","name":"Bad","sourceUrl":"https://pobb.in/a b"}"#;
        assert!(validate_guide_pack(bad_url_space).is_err(), "whitespace in sourceUrl must be rejected");

        // Legitimate PoE 2 mechanics inequalities MUST still pass cleanly
        let ok_mech = br#"{
            "schemaVersion": 1,
            "id": "safe_mechanics_pack",
            "name": "Safe Mechanics Pack",
            "sourceUrl": "https://pobb.in/valid_pack-123",
            "description": "Enemies within <1.5m take <= 50% more damage when 5 < 10 stacks active."
        }"#;
        assert!(
            validate_guide_pack(ok_mech).is_ok(),
            "Mechanics text with '<1.5m', '<= 50', '5 < 10' MUST pass"
        );
    }

    #[test]
    fn registry_import_collision_load_export_and_delete_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "omen_guide_test_{}_{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));

        // 1. Export a starter guide and import it
        let exported = GuideRegistry::export_starter_guide(StarterGuideExportInput {
            id: "".to_string(),
            name: "Ice Strike Invoker Monk".to_string(),
            author: "Tester".to_string(),
            base_class: "Monk".to_string(),
            ascendancy: "Invoker".to_string(),
            level: 78,
            tags: vec!["Quarterstaff".to_string(), "Cold".to_string()],
            source_url: "https://pobb.in/invoker1".to_string(),
            active_skills: vec!["Ice Strike".to_string(), "Tempest Bell".to_string()],
            passive_node_ids: vec![1001, 1002],
            notes: "Freeze everything and drop Tempest Bell on bosses!".to_string(),
            ..Default::default()
        })
        .expect("export starter guide");
        assert_eq!(exported.id, "ice_strike_invoker_monk");

        let raw_bytes = serde_json::to_vec(&exported).unwrap();
        let saved = GuideRegistry::import_guide_json(&raw_bytes, &dir).expect("import guide");
        assert_eq!(saved.id, "ice_strike_invoker_monk");

        // 2. Verify load_all lists bundled guides + user guide
        let bundled_len = GuideRegistry::bundled_guides().len();
        let all = GuideRegistry::load_all(&dir);
        assert_eq!(all.len(), bundled_len + 1);
        assert!(all[..bundled_len].iter().all(|g| g.bundled));
        assert_eq!(all[0].id, BUNDLED_ARC_GUIDE_ID);
        assert!(all[..bundled_len]
            .iter()
            .any(|g| g.id == BUNDLED_ICE_QUEEN_GUIDE_ID));
        assert!(!all[bundled_len].bundled);
        assert_eq!(all[bundled_len].id, "ice_strike_invoker_monk");

        // 3. Verify load_by_id returns user pack
        let loaded = GuideRegistry::load_by_id("ice_strike_invoker_monk", &dir).expect("load user pack");
        assert_eq!(loaded.class_info.ascendancy, "Invoker");
        assert_eq!(loaded.tree.passives.len(), 2);

        // 4. Attempting to import with bundled ID auto-suffixes cleanly instead of overwriting bundled
        let collision_json = br#"{"schemaVersion":1,"id":"arc_overdrive_v2_gemling","name":"Custom Fork"}"#;
        let forked = GuideRegistry::import_guide_json(collision_json, &dir).expect("fork import");
        assert_ne!(forked.id, BUNDLED_ARC_GUIDE_ID);
        assert!(forked.id.starts_with("arc_overdrive_v2_gemling_custom"));

        // 5. Refuses deleting bundled guide; deletes user guide cleanly
        assert!(GuideRegistry::delete_user_guide(BUNDLED_ARC_GUIDE_ID, &dir).is_err());
        GuideRegistry::delete_user_guide("ice_strike_invoker_monk", &dir).expect("delete user pack");
        assert!(GuideRegistry::load_by_id("ice_strike_invoker_monk", &dir).is_none());

        // 6. Renamed user guide file (filename != internal pack.id) still loads & deletes cleanly!
        let renamed_path = dir.join("completely_different_filename.guide.json");
        let renamed_json = br#"{"schemaVersion":1,"id":"internal_slug_99","name":"Renamed Pack Test"}"#;
        fs::write(&renamed_path, renamed_json).expect("write renamed user guide");
        let loaded_renamed =
            GuideRegistry::load_by_id("internal_slug_99", &dir).expect("load renamed pack by internal id");
        assert_eq!(loaded_renamed.id, "internal_slug_99");
        assert_eq!(loaded_renamed.name, "Renamed Pack Test");
        GuideRegistry::delete_user_guide("internal_slug_99", &dir)
            .expect("delete renamed pack by internal id");
        assert!(!renamed_path.exists());
        assert!(GuideRegistry::load_by_id("internal_slug_99", &dir).is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn all_20_bundled_guides_validate_have_matching_ids_zero_emojis_valid_share_codes_and_zero_unknown_nodes() {
        fn contains_emoji(text: &str) -> bool {
            text.chars().any(|c| {
                matches!(
                    c as u32,
                    0x1F300..=0x1FAFF
                        | 0x2600..=0x27BF
                        | 0xFE0F
                        | 0x200D
                        | 0x23E9..=0x23FA
                )
            })
        }

        let node_names: std::collections::HashMap<String, String> = serde_json::from_str(
            include_str!("../resources/poe2_node_names.json"),
        )
        .expect("embedded poe2_node_names.json must parse");

        assert_eq!(BUNDLED_GUIDE_ENTRIES.len(), 20);
        let bundled = GuideRegistry::bundled_guides();
        assert_eq!(bundled.len(), 20);

        let mut seen_ids = HashSet::new();
        for &(expected_id, raw_json) in BUNDLED_GUIDE_ENTRIES {
            assert!(
                !contains_emoji(raw_json),
                "Bundled guide '{expected_id}' must contain zero Unicode emojis"
            );
            let pack = validate_guide_pack(raw_json.as_bytes())
                .unwrap_or_else(|e| panic!("Bundled guide '{expected_id}' failed validation: {e}"));
            assert_eq!(
                pack.id, expected_id,
                "Bundled guide filename/const ID mismatch: expected '{expected_id}', got '{}'",
                pack.id
            );
            assert!(GuideRegistry::is_bundled_id(&pack.id));
            assert!(
                seen_ids.insert(pack.id.clone()),
                "Duplicate bundled guide id '{}'",
                pack.id
            );
            assert!(
                !pack.tree.passives.is_empty(),
                "Bundled guide '{expected_id}' must define tree.passives"
            );
            assert_eq!(
                pack.tree.asc_steps.len(),
                4,
                "Bundled guide '{expected_id}' must define all 4 Ascendancy trial steps"
            );

            for p in &pack.tree.passives {
                if let Some(nid) = p.node_id {
                    let key = nid.to_string();
                    assert!(
                        node_names.contains_key(&key),
                        "Bundled guide '{expected_id}' contains unknown passive nodeId {nid}"
                    );
                    if expected_id == BUNDLED_LICH_GUIDE_ID {
                        assert_ne!(
                            nid, 52191,
                            "Lich guide must NOT allocate node 52191 (Event Horizon)"
                        );
                    }
                }
            }

            if !pack.pob_share_code.trim().is_empty() {
                let bundle =
                    crate::pob::extract_target_bundle_from_share_code_sync(&pack.pob_share_code);
                assert_eq!(
                    bundle["ok"], true,
                    "Bundled guide '{expected_id}' pobShareCode failed PoB2 decode"
                );
                assert_eq!(
                    bundle["treeVersion"].as_str(),
                    Some("1_0"),
                    "Bundled guide '{expected_id}' pobShareCode must target treeVersion 1_0"
                );
                let nodes = bundle["nodes"]
                    .as_array()
                    .unwrap_or_else(|| panic!("Missing nodes array for '{expected_id}'"));
                assert!(
                    !nodes.is_empty(),
                    "Bundled guide '{expected_id}' pobShareCode must have non-empty nodes"
                );
                for n in nodes {
                    let nk = n.as_str().unwrap_or("");
                    assert!(
                        node_names.contains_key(nk),
                        "Bundled guide '{expected_id}' pobShareCode has unknown node '{nk}'"
                    );
                    if expected_id == BUNDLED_LICH_GUIDE_ID {
                        assert_ne!(
                            nk, "52191",
                            "Lich pobShareCode must NOT contain node 52191 (Event Horizon)"
                        );
                    }
                }
                let skills = bundle["skills"]
                    .as_array()
                    .unwrap_or_else(|| panic!("Missing skills array for '{expected_id}'"));
                assert!(
                    !skills.is_empty(),
                    "Bundled guide '{expected_id}' pobShareCode must have non-empty skills"
                );
                // Every active PoE 2 1.0.1 endgame bundled guide must cover at least Lv 94 Core (>=116 main + 8 asc = 124)
                let last_end = pack.tree.main_steps.last().map(|s| s.end).unwrap_or(0);
                assert!(
                    last_end >= 116,
                    "Endgame bundled guide '{expected_id}' must cover at least Lv 94 core passive budget (>=116 main pts), got {last_end}"
                );
                assert!(
                    pack.tree.passives.len() >= 124,
                    "Endgame bundled guide '{expected_id}' must allocate >=124 total passives (116+ main + 8+ asc), got {}",
                    pack.tree.passives.len()
                );
            } else {
                // Only legacy v2.2 ARC guide intentionally omits pobShareCode
                assert_eq!(
                    expected_id, BUNDLED_ARC_GUIDE_ID,
                    "Only legacy v2.2 ARC guide may omit pobShareCode; '{expected_id}' must include one"
                );
            }
        }
    }
}
