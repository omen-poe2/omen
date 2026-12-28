use crate::pob_engine::{PoBEngineHandle, PobCharacterSheet, PobCombatConfig, PobSkillGroupInput};
use chrono::{DateTime, Utc};
use once_cell::sync::OnceCell;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU16, AtomicU32, AtomicU64, AtomicUsize};
use std::sync::{Arc, Mutex, RwLock};

static FILE_WRITE_LOCK: OnceCell<Mutex<()>> = OnceCell::new();
static ATOMIC_WRITE_SEQ: AtomicU64 = AtomicU64::new(0);

/// Serialized atomic file write (unique sibling `.tmp` + rename, with safe Windows overwrite fallback).
pub(crate) fn write_file_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let lock = FILE_WRITE_LOCK.get_or_init(|| Mutex::new(()));
    let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let seq = ATOMIC_WRITE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("omen_state");
    let tmp_name = format!(".{}.{}.{}.tmp", file_name, std::process::id(), seq);
    let tmp_path = path.with_file_name(tmp_name);
    std::fs::write(&tmp_path, bytes)?;
    if let Err(err) = std::fs::rename(&tmp_path, path) {
        if path.exists() {
            if std::fs::remove_file(path).is_ok() {
                if let Err(err2) = std::fs::rename(&tmp_path, path) {
                    let _ = std::fs::remove_file(&tmp_path);
                    return Err(err2);
                }
            } else {
                let _ = std::fs::remove_file(&tmp_path);
                std::fs::write(path, bytes)?;
            }
        } else {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(err);
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct F10RegexSlot {
    pub name: String,
    pub mode: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub client_log: Option<String>,
    pub custom_build_path: Option<String>,
    pub overlay_left: Option<f64>,
    pub overlay_top: Option<f64>,
    #[serde(default = "default_hud_mode")]
    pub hud_mode: String,
    #[serde(default = "default_true")]
    pub auto_hide: bool,
    #[serde(default)]
    pub oauth: crate::oauth::OAuthConfig,
    #[serde(default)]
    pub custom_pob_watch_path: Option<String>,
    #[serde(default)]
    pub pob_auto_watch: bool,
    #[serde(default)]
    pub pob_auto_watch_explicit: bool,
    #[serde(default)]
    pub active_profile: Option<String>,
    #[serde(default)]
    pub coop_archetype: Option<String>,
    #[serde(default)]
    pub waystone_profile: crate::waystone::WaystoneProfileConfig,
    #[serde(default = "crate::chat_macros::default_chat_macros")]
    pub chat_macros: Vec<crate::chat_macros::ChatMacroSlot>,
    #[serde(default)]
    pub active_guide_id: Option<String>,
    #[serde(default = "default_map_cost_ex")]
    pub default_map_cost_ex: f64,
    #[serde(default)]
    pub f10_regex_slots: Vec<F10RegexSlot>,
    #[serde(default)]
    pub league_override: Option<String>,
}

fn default_hud_mode() -> String {
    "hidden".to_string()
}

fn default_true() -> bool {
    true
}

fn default_map_cost_ex() -> f64 {
    2.0
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            client_log: None,
            custom_build_path: None,
            overlay_left: None,
            overlay_top: None,
            hud_mode: "hidden".to_string(),
            auto_hide: true,
            oauth: crate::oauth::OAuthConfig::default(),
            custom_pob_watch_path: None,
            pob_auto_watch: false,
            pob_auto_watch_explicit: false,
            active_profile: None,
            coop_archetype: None,
            waystone_profile: crate::waystone::WaystoneProfileConfig::default(),
            chat_macros: crate::chat_macros::default_chat_macros(),
            active_guide_id: None,
            default_map_cost_ex: default_map_cost_ex(),
            f10_regex_slots: Vec::new(),
            league_override: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CharacterState {
    pub name: String,
    pub class: String,
    pub level: i32,
    pub quest_passive_points: i32,
    pub weapon_set_points: i32,
    pub total_passive_points: i32,
    pub allocated_count: Option<i32>,
    #[serde(default)]
    pub allocated_node_ids: Vec<String>,
    #[serde(default)]
    pub attribute_overrides: std::collections::HashMap<String, String>,
    pub asc_allocated_count: i32,
    pub is_afk: bool,
    pub vendor_check_pending: bool,
}

impl Default for CharacterState {
    fn default() -> Self {
        Self {
            name: String::new(),
            class: String::new(),
            level: 1,
            quest_passive_points: 0,
            weapon_set_points: 0,
            total_passive_points: 0,
            allocated_count: None,
            allocated_node_ids: Vec::new(),
            attribute_overrides: std::collections::HashMap::new(),
            asc_allocated_count: 0,
            is_afk: false,
            vendor_check_pending: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoopPartner {
    pub name: String,
    pub class: String,
    pub level: i32,
    pub in_area: bool,
    pub last_zone: String,
    pub last_seen: String,
    pub deaths: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct LocationState {
    pub zone: String,
    pub area_code: String,
    pub area_level: Option<i32>,
    pub last_combat_zone: String,
    pub last_combat_area_code: String,
    pub last_combat_area_level: Option<i32>,
    pub zone_entered_at: String,
    pub zone_timer: String,
    pub zone_deaths: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct InstanceState {
    pub tile_hash: String,
    pub doodad_hash: String,
    pub zone: String,
    pub area_level: Option<i32>,
    pub started_at_utc: String,
    pub accumulated_sec: i64,
    pub is_same_instance: bool,
    pub deaths: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BossEncounter {
    pub name: String,
    pub element: String,
    pub tip: String,
    pub started_at: String,
    pub expires_at: i64,
    pub deaths: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SessionStats {
    pub trades_accepted: i32,
    pub trades_cancelled: i32,
    pub total_deaths: i32,
    pub instances_cleared: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct HudMirror {
    pub alert_title: String,
    pub alert_body: String,
    pub item_headline: String,
    pub item_detail: String,
    pub item_price: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardEntry {
    pub captured_at: String,
    pub summary: String,
    pub raw: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WhisperEntry {
    pub ts: String,
    pub from: String,
    pub message: String,
    pub is_trade: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunRecord {
    #[serde(default)]
    pub id: u64,
    pub zone: String,
    pub area_level: Option<i32>,
    pub duration_sec: i64,
    pub deaths: i32,
    pub ended_at: String,
    #[serde(default)]
    pub is_endgame_map: bool,
    #[serde(default)]
    pub waystone_tier: Option<u8>,
    #[serde(default)]
    pub cost_ex: f64,
    #[serde(default)]
    pub loot_ex: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActSplit {
    pub first_seen: String,
    pub last_seen: String,
    pub deaths: i32,
    pub max_level: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveEvent {
    pub ts: String,
    pub kind: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LiveState {
    pub updated_at: String,
    pub version: String,
    pub status: String,
    pub tos_compliance: String,
    pub client_log: String,
    pub client_log_size: u64,
    pub league: String,
    pub character: CharacterState,
    pub coop_partners: HashMap<String, CoopPartner>,
    pub location: LocationState,
    pub instance: InstanceState,
    pub boss_encounter: Option<BossEncounter>,
    pub pob_import: Option<Value>,
    #[serde(default)]
    pub target_pob_import: Option<Value>,
    pub session_stats: SessionStats,
    pub hud: HudMirror,
    pub equipped_xbow: Option<Value>,
    pub equipped_gear: HashMap<String, Value>,
    pub gear_summary: Option<Value>,
    pub last_evaluated_item: Option<Value>,
    pub last_clipboard_item: Option<ClipboardEntry>,
    pub recent_clipboard_items: Vec<ClipboardEntry>,
    pub checked_bonuses: Vec<String>,
    pub auto_checked_bonuses: Vec<String>,
    pub achievements_seen: Vec<String>,
    pub recent_whispers: Vec<WhisperEntry>,
    pub recent_runs: Vec<RunRecord>,
    pub campaign_splits: HashMap<String, ActSplit>,
    pub recent_zones: Vec<String>,
    pub recent_events: Vec<LiveEvent>,
    #[serde(default)]
    pub pob_calc: Option<PobCharacterSheet>,
    #[serde(default)]
    pub pob_config: Option<PobCombatConfig>,
    #[serde(default)]
    pub custom_skills: Option<Vec<PobSkillGroupInput>>,
}

impl Default for LiveState {
    fn default() -> Self {
        Self {
            updated_at: Utc::now().to_rfc3339(),
            version: concat!(env!("CARGO_PKG_VERSION"), "-omen-pob2").to_string(),
            status: "live".to_string(),
            tos_compliance: "Read-only Client.txt (FILE_SHARE_READ|WRITE) + Ctrl+C Item Class clipboard only. Zero memory reading.".to_string(),
            client_log: String::new(),
            client_log_size: 0,
            league: "Conquerors of Wraeclast".to_string(),
            character: CharacterState::default(),
            coop_partners: HashMap::new(),
            location: LocationState {
                zone_timer: "00:00".to_string(),
                ..Default::default()
            },
            instance: InstanceState::default(),
            boss_encounter: None,
            pob_import: None,
            target_pob_import: None,
            session_stats: SessionStats::default(),
            hud: HudMirror::default(),
            equipped_xbow: None,
            equipped_gear: HashMap::new(),
            gear_summary: None,
            last_evaluated_item: None,
            last_clipboard_item: None,
            recent_clipboard_items: Vec::new(),
            checked_bonuses: Vec::new(),
            auto_checked_bonuses: Vec::new(),
            achievements_seen: Vec::new(),
            recent_whispers: Vec::new(),
            recent_runs: Vec::new(),
            campaign_splits: HashMap::new(),
            recent_zones: Vec::new(),
            recent_events: Vec::new(),
            pob_calc: None,
            pob_config: None,
            custom_skills: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HudState {
    pub zone: String,
    pub level: i32,
    pub xp_tag: String,
    pub alert_title: String,
    pub alert_body: String,
    pub boss_name: String,
    pub boss_element: String,
    pub boss_tip: String,
    pub boss_expires_at: i64,
    pub item_headline: String,
    pub item_detail: String,
    pub item_price: String,
    pub item_color: String,
    pub item_expires_at: i64,
    pub milestone_title: String,
    pub milestone_body: String,
    pub milestone_expires_at: i64,
    pub toast_text: String,
    pub toast_color: String,
    pub toast_expires_at: i64,
    pub zone_timer: String,
    pub weakness_note: String,
    pub passive_hint: String,
    pub step_pct: f64,
    pub step_label: String,
    pub scan_mode: bool,
    pub move_mode: bool,
    pub overlay_left: Option<f64>,
    pub overlay_top: Option<f64>,
    pub hud_mode: String,
    pub auto_hide: bool,
    pub force_visible_until: i64,
}

impl Default for HudState {
    fn default() -> Self {
        Self {
            zone: "Waiting for PoE 2...".to_string(),
            level: 1,
            xp_tag: String::new(),
            alert_title: String::new(),
            alert_body: String::new(),
            boss_name: String::new(),
            boss_element: String::new(),
            boss_tip: String::new(),
            boss_expires_at: 0,
            item_headline: String::new(),
            item_detail: String::new(),
            item_price: String::new(),
            item_color: "#38BDF8".to_string(),
            item_expires_at: 0,
            milestone_title: String::new(),
            milestone_body: String::new(),
            milestone_expires_at: 0,
            toast_text: String::new(),
            toast_color: "#38BDF8".to_string(),
            toast_expires_at: 0,
            zone_timer: "00:00".to_string(),
            weakness_note: String::new(),
            passive_hint: String::new(),
            step_pct: 0.0,
            step_label: String::new(),
            scan_mode: false,
            move_mode: false,
            overlay_left: None,
            overlay_top: None,
            hud_mode: "hidden".to_string(),
            auto_hide: true,
            force_visible_until: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PriceItemRecord {
    pub name: String,
    pub text: String,
    pub current_price: f64,
    pub category_api_id: String,
    pub icon_url: String,
    pub item_id: Option<u64>,
    pub chaos_price: f64,
    pub divine_price: f64,
    pub sparkline_7d: Vec<f64>,
    pub change_7d_pct: Option<f64>,
    pub volume: Option<u64>,
    pub source: String,
}

pub const PRICE_HISTORY_MAX_ENTRIES: usize = 40;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PriceHistoryEntry {
    pub id: String,
    pub ts_ms: i64,
    pub name: String,
    pub base_name: String,
    pub rarity: String,
    #[serde(default)]
    pub slot_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub verdict: String,
    #[serde(default)]
    pub clear_dps_pct: f64,
    #[serde(default)]
    pub ehp_pct: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fast_ex: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fair_ex: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub high_ex: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fair_display: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fair_tag: Option<String>,
    #[serde(default)]
    pub trade_url: String,
    #[serde(default)]
    pub listing_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LensIconCatalogEntry {
    pub key: String,
    pub name: String,
    pub base_type: String,
    pub category: String,
    pub icon_url: String,
    pub is_unique: bool,
}

#[derive(Debug, Clone)]
pub struct PriceCache {
    pub loaded: bool,
    pub loaded_at: Option<DateTime<Utc>>,
    pub league: String,
    pub divine_price: f64,
    pub chaos_divine_price: f64,
    pub by_name: HashMap<String, PriceItemRecord>,
    pub by_text: HashMap<String, PriceItemRecord>,
    pub icon_catalog: HashMap<String, LensIconCatalogEntry>,
    pub history_lru: HashMap<u64, (DateTime<Utc>, Vec<f64>, Option<f64>)>,
    pub item_count: usize,
    pub error: String,
    /// Bounded in-memory session price-check history (max 40 entries, newest first).
    pub price_history: Arc<Mutex<VecDeque<PriceHistoryEntry>>>,
}

impl Default for PriceCache {
    fn default() -> Self {
        Self {
            loaded: false,
            loaded_at: None,
            league: "Conquerors of Wraeclast".to_string(),
            divine_price: 300.0,
            chaos_divine_price: 20.0,
            by_name: HashMap::new(),
            by_text: HashMap::new(),
            icon_catalog: HashMap::new(),
            history_lru: HashMap::new(),
            item_count: 0,
            error: String::new(),
            price_history: Arc::new(Mutex::new(VecDeque::new())),
        }
    }
}

pub struct LogParserContext {
    pub bg_log_offset: u64,
    pub pending_tile_hash: String,
    pub pending_doodad_hash: String,
    pub instance_resumed_at: DateTime<Utc>,
    pub active_combat_tile_hash: String,
    pub active_combat_zone: String,
    pub active_combat_area_code: String,
    pub active_combat_area_level: Option<i32>,
    pub active_combat_accum_sec: i64,
    pub active_combat_deaths: i32,
    pub active_combat_paused: bool,
    pub current_act_key: String,
    pub visited_combat_zones: HashSet<String>,
    pub last_clip_seq: u32,
    pub last_state_clip_hash: String,
}

impl Default for LogParserContext {
    fn default() -> Self {
        Self {
            bg_log_offset: 0,
            pending_tile_hash: String::new(),
            pending_doodad_hash: String::new(),
            instance_resumed_at: Utc::now(),
            active_combat_tile_hash: String::new(),
            active_combat_zone: String::new(),
            active_combat_area_code: String::new(),
            active_combat_area_level: None,
            active_combat_accum_sec: 0,
            active_combat_deaths: 0,
            active_combat_paused: true,
            current_act_key: "Act 1".to_string(),
            visited_combat_zones: HashSet::new(),
            last_clip_seq: 0,
            last_state_clip_hash: String::new(),
        }
    }
}

pub struct AppPaths {
    pub app_data_dir: PathBuf,
    pub resource_dir: PathBuf,
    pub poe2_docs_dir: PathBuf,
    pub build_planner_dir: PathBuf,
    pub ini_path: PathBuf,
    pub overrides_path: PathBuf,
    pub config_path: PathBuf,
    pub state_path: PathBuf,
}

impl AppPaths {
    pub fn resolve_resource(&self, filename: &str) -> Option<PathBuf> {
        let candidates = [
            self.resource_dir.join("resources").join(filename),
            self.resource_dir.join(filename),
            PathBuf::from("resources").join(filename),
            PathBuf::from("src-tauri/resources").join(filename),
        ];
        candidates.into_iter().find(|p| p.is_file())
    }
}

/// Returns a class/weapon-tailored PoE 2 1.0 vendor search regex (<= 250 chars) for all 10 classes & 27 ascendancies.
pub fn dynamic_vendor_regex_for_class(class_name: &str, weapon_type: Option<&str>) -> String {
    let cls = class_name.trim().to_ascii_lowercase();
    let wep = weapon_type.unwrap_or("").trim().to_ascii_lowercase();

    // 1. Explicit weapon type takes precedence (check quarterstaff/warstaff BEFORE staff, crossbow BEFORE bow!)
    if wep.contains("crossbow") {
        return r#""movement speed|attack speed|adds.*(phys|light|fire|cold)|projectile skills|leeched as mana|movement speed penalty""#
            .to_string();
    }
    if wep.contains("bow") || wep.contains("quiver") {
        return r#""movement speed|attack speed|adds.*(phys|light|cold|fire)|projectile skills|leeched as mana""#
            .to_string();
    }
    if wep.contains("quarterstaff") || wep.contains("warstaff") {
        return r#""movement speed|attack speed|adds.*(phys|cold|light)|melee skills|critical hit|leeched as mana""#
            .to_string();
    }
    if wep.contains("sceptre") {
        return r#""movement speed|minion skills|\+\d+ to spirit|allies in your presence|cast speed|spell skills""#
            .to_string();
    }
    if wep.contains("wand") || wep.contains("staff") || wep.contains("focus") {
        return r#""movement speed|cast speed|spell damage|spell skills|gain.*extra.*damage|mana regeneration""#
            .to_string();
    }
    if wep.contains("trap") {
        return r#""movement speed|trap|critical hit|adds.*(phys|light|cold|fire)|skill speed|spell damage""#
            .to_string();
    }
    if wep.contains("dagger") || wep.contains("claw") {
        return r#""movement speed|attack speed|critical hit|adds.*(phys|chaos|light|cold)|melee skills|leeched as mana""#
            .to_string();
    }
    if wep.contains("spear") || wep.contains("buckler") {
        return r#""movement speed|attack speed|adds.*(phys|light|cold)|melee skills|projectile skills|accuracy""#
            .to_string();
    }
    if wep.contains("talisman") {
        return r#""movement speed|spell damage|cast speed|attack speed|\+\d+ to spirit|maximum life""#
            .to_string();
    }
    if wep.contains("mace")
        || wep.contains("flail")
        || wep.contains("sword")
        || wep.contains("axe")
    {
        return r#""movement speed|% increased physical|adds.*phys|attack speed|melee skills|maximum life""#
            .to_string();
    }

    // 2. Class & ascendancy fallback across all 10 PoE 2 1.0 classes & 27 ascendancies
    //    (Check Mercenary/Witchhunter BEFORE Witch to prevent "witchhunter" matching "witch"!)
    if cls.contains("mercenary")
        || cls.contains("gemling")
        || cls.contains("witchhunter")
        || cls.contains("tactician")
    {
        return r#""movement speed|attack speed|adds.*(phys|light|fire|cold)|projectile skills|leeched as mana|movement speed penalty""#
            .to_string();
    }
    if cls.contains("ranger") || cls.contains("deadeye") || cls.contains("pathfinder") {
        return r#""movement speed|attack speed|adds.*(phys|light|cold|fire)|projectile skills|leeched as mana""#
            .to_string();
    }
    if cls.contains("huntress")
        || cls.contains("amazon")
        || cls.contains("spirit walker")
        || cls.contains("ritualist")
    {
        return r#""movement speed|attack speed|adds.*(phys|light|cold)|melee skills|projectile skills|accuracy""#
            .to_string();
    }
    if cls.contains("monk")
        || cls.contains("martial artist")
        || cls.contains("invoker")
        || cls.contains("acolyte")
    {
        return r#""movement speed|attack speed|adds.*(phys|cold|light)|melee skills|critical hit|leeched as mana""#
            .to_string();
    }
    if cls.contains("shadow") || cls.contains("assassin") || cls.contains("infiltrator") {
        return r#""movement speed|attack speed|critical hit|adds.*(phys|chaos|light|cold)|melee skills|trap""#
            .to_string();
    }
    if cls.contains("sorceress")
        || cls.contains("stormweaver")
        || cls.contains("chronomancer")
        || cls.contains("disciple of varashta")
        || cls.contains("varashta")
    {
        return r#""movement speed|cast speed|spell damage|spell skills|gain.*extra.*damage|mana regeneration""#
            .to_string();
    }
    if cls.contains("blood mage") {
        return r#""movement speed|cast speed|spell damage|spell skills|maximum life|critical hit""#
            .to_string();
    }
    if cls.contains("witch")
        || cls.contains("infernalist")
        || cls.contains("abyssal lich")
        || cls.contains("lich")
    {
        return r#""movement speed|minion skills|\+\d+ to spirit|allies in your presence|cast speed|spell skills""#
            .to_string();
    }
    if cls.contains("druid") || cls.contains("shaman") || cls.contains("oracle") {
        return r#""movement speed|spell damage|cast speed|attack speed|\+\d+ to spirit|maximum life""#
            .to_string();
    }
    if cls.contains("duelist") || cls.contains("master at arms") || cls.contains("knight") {
        return r#""movement speed|% increased physical|adds.*phys|attack speed|melee skills|accuracy|maximum life""#
            .to_string();
    }
    if cls.contains("warrior")
        || cls.contains("titan")
        || cls.contains("warbringer")
        || cls.contains("smith of kitava")
        || cls.contains("smith")
    {
        return r#""movement speed|% increased physical|adds.*phys|attack speed|melee skills|maximum life""#
            .to_string();
    }

    // 3. Universal class-agnostic fallback (including empty class & empty weapon)
    r#""movement speed|maximum life|to (fire|cold|lightning|all elemental) resistance|\+\d+ to spirit|attack speed|cast speed""#
        .to_string()
}

pub fn is_merc_family_class(class_name: &str) -> bool {
    let lo = class_name.trim().to_ascii_lowercase();
    lo.contains("mercenary")
        || lo.contains("gemling")
        || lo.contains("witchhunter")
        || lo.contains("tactician")
}

pub struct AppRuntime {
    pub paths: AppPaths,
    pub client_log: RwLock<Option<PathBuf>>,
    pub config: RwLock<AppConfig>,
    pub live: RwLock<LiveState>,
    pub hud: RwLock<HudState>,
    pub price_cache: RwLock<PriceCache>,
    pub pending_actions: Mutex<Vec<Value>>,
    pub browser_clip_queue: Mutex<Vec<String>>,
    pub parser_ctx: Mutex<LogParserContext>,
    /// Dedicated mutex for save_live_state() dedup signature — NEVER nested with parser_ctx (C1 deadlock fix!).
    pub last_written_sig: Mutex<String>,
    pub regex_index: AtomicUsize,
    pub api_port: AtomicU16,
    pub last_browser_hud_ms: AtomicI64,
    pub popup_item_raw: RwLock<Option<(u64, String)>>,
    pub active_whisper: RwLock<Option<(u64, WhisperEntry)>>,
    pub whisper_seq: AtomicU64,
    pub ctrl_d_in_flight: AtomicBool,
    pub last_ctrl_d_clip_seq: AtomicU32,
    pub node_names: OnceCell<HashMap<String, String>>,
    pub http_client: reqwest::Client,
    pub pob_engine: PoBEngineHandle,
    /// User combat config override (`None` = auto smart defaults from live gear/level/act; C2 fix!).
    pub pob_config: RwLock<Option<PobCombatConfig>>,
    /// Cached full PoE 2 1.0 passive tree atlas JSON bytes (O(1) Bytes refcount clone) keyed by `bundle_path|commit|reload_gen` (v5.2 Pass 1).
    pub tree_atlas_cache: RwLock<Option<(String, axum::body::Bytes)>>,
    /// Most recently scanned active Skill/Spirit gem group index for sequential F6 Support Gem linking (v5.2.1).
    pub last_scanned_skill_group: RwLock<Option<usize>>,
    /// True after user clicks "Clear & Scan Real Gems" until first real gem is scanned or skills are reset/saved (v5.2.1).
    pub fresh_skill_scan: AtomicBool,
    /// Monotonic state revision bumped on authoritative gear, skill, import, or profile mutations (v6.0).
    pub state_rev: AtomicU64,
    /// Monotonic sequence counter for F6 Guided Sweep HUD events & WebAudio chimes (v6.0).
    pub sweep_seq: AtomicU64,
    /// Most recent F6 Guided Sweep event (`{ seq, kind, slot?, label, message, ts }`).
    pub sweep_last_event: Mutex<Option<Value>>,
    /// Set to `true` after an F6 scan mutation; cleared once debounced (400ms) PoB2 recalc runs.
    pub sweep_recalc_pending: AtomicBool,
    /// Timestamp (ms since epoch) of the most recent F6 sweep capture (`0` forces immediate flush).
    pub sweep_last_capture_ms: AtomicU64,
    /// Non-intrusive PoB2 clipboard candidate banner (`{ detectedAt, preview, raw, kind }`).
    pub clipboard_pob_candidate: Mutex<Option<Value>>,
    /// Persistent multi-whisper queue (capped at 25, deduped) powering `whisper.html` & `/api/whisper-bar`.
    pub whisper_queue: Mutex<Vec<Value>>,
    /// Dynamic active PoE 2 challenge league fetched from official GGG Trade 2 leagues endpoint.
    pub active_league_cache: RwLock<Option<String>>,
    /// Active GGG OAuth authorize URL while loopback PKCE callback is in flight.
    pub oauth_pending_login: Mutex<Option<String>>,
    /// Local OneDrive-aware PoB2 XML & `poe_api_response.json` watcher state.
    pub pob_watcher: Mutex<crate::pob_watcher::PobWatcherState>,
    /// Flag set when F6 Scan Mode turns ON so re-copying the currently hovered item fires immediately.
    pub clip_hash_reset_pending: AtomicBool,
    /// Alternates Ring1/Ring2 during full-loadout F6 sweeps when both ring slots are already populated.
    pub sweep_ring_toggle: AtomicBool,
    /// Socket count of the most recently scanned active Skill/Spirit gem for F6 HUD `[x/y supports]` display.
    pub last_scanned_skill_sockets: AtomicU32,
    /// Persistent zero-scrape Map-Run Profit & ROI session ledger (Omen v7.0).
    pub session_ledger: RwLock<crate::roi_tracker::SessionLedger>,
    /// Active validated Community Guide Pack (`*.guide.json`, `None` in Freeform/Imported mode).
    pub active_guide: RwLock<Option<crate::guide_pack::GuidePack>>,
    /// Live-reloadable Win32 PoE 2 foreground-only chat macro hotkey registry.
    pub macro_registry: crate::win32_bridge::DynamicMacroRegistry,
    /// Per-macro cooldown tracker (`>= 600ms`) preventing double-fires.
    pub macro_cooldowns: Mutex<crate::chat_macros::MacroCooldownTracker>,
    /// Last `F10` press timestamp (ms) enabling context-smart reset vs 4-second cycling.
    pub last_f10_press_ms: AtomicI64,
    /// Round-robin cursor for F6 sweep Charm slot cycling (`Charm 1..3`).
    pub sweep_charm_cursor: AtomicUsize,
    /// Round-robin cursor for F6 sweep Jewel slot cycling.
    pub sweep_jewel_cursor: AtomicUsize,
    /// Native Rust Stash & Reward Lens template index & sync progress state (v8.8.0).
    pub lens_state: Arc<crate::stash_lens::LensRuntimeState>,
}

pub type SharedRuntime = Arc<AppRuntime>;

impl AppRuntime {
    pub fn bump_state_rev(&self) -> u64 {
        self.state_rev
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            + 1
    }

    pub fn current_state_rev(&self) -> u64 {
        self.state_rev.load(std::sync::atomic::Ordering::SeqCst)
    }

    pub fn reset_clipboard_dedup(&self) {
        self.clip_hash_reset_pending
            .store(true, std::sync::atomic::Ordering::SeqCst);
        if let Ok(mut ctx) = self.parser_ctx.try_lock() {
            ctx.last_state_clip_hash.clear();
        }
    }

    pub fn configured_league_override(&self) -> Option<String> {
        self.config
            .read()
            .ok()
            .and_then(|c| c.league_override.clone())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("auto"))
    }

    pub fn auto_detected_league(&self) -> String {
        if let Ok(g) = self.active_league_cache.read() {
            if let Some(ref lg) = *g {
                if !lg.trim().is_empty() {
                    return lg.clone();
                }
            }
        }
        if let Ok(pc) = self.price_cache.read() {
            if !pc.league.trim().is_empty() {
                return pc.league.clone();
            }
        }
        if let Ok(lv) = self.live.read() {
            if !lv.league.trim().is_empty() {
                return lv.league.clone();
            }
        }
        "Conquerors of Wraeclast".to_string()
    }

    pub fn active_league(&self) -> String {
        if let Some(ov) = self.configured_league_override() {
            return ov;
        }
        self.auto_detected_league()
    }

    pub fn resolve_active_profile(&self) -> String {
        let (cfg_profile, cfg_guide_id) = self
            .config
            .read()
            .map(|c| (c.active_profile.clone(), c.active_guide_id.clone()))
            .unwrap_or((None, None));

        if let Some(ref p) = cfg_profile {
            let t = p.trim();
            if !t.is_empty() && !t.eq_ignore_ascii_case("auto") {
                return t.to_string();
            }
        }
        if let Some(ref gid) = cfg_guide_id {
            let g = gid.trim();
            if !g.is_empty()
                && !g.eq_ignore_ascii_case("none")
                && !g.eq_ignore_ascii_case("freeform")
            {
                if g == crate::guide_pack::BUNDLED_ARC_GUIDE_ID {
                    return "arc_v2_merc".to_string();
                }
                return format!("guide:{g}");
            }
        }
        let has_pob_import = self
            .live
            .read()
            .map(|l| l.pob_import.is_some())
            .unwrap_or(false);
        if has_pob_import {
            return "imported".to_string();
        }
        "freeform".to_string()
    }

    pub fn is_arc_merc_profile(&self) -> bool {
        self.resolve_active_profile()
            .eq_ignore_ascii_case("arc_v2_merc")
    }

    pub fn oauth_token_path(&self) -> PathBuf {
        #[cfg(test)]
        {
            self.paths.app_data_dir.join("oauth_token.bin")
        }
        #[cfg(not(test))]
        {
            crate::oauth::default_token_path()
        }
    }

    pub fn save_config(&self) {
        let json_opt = self
            .config
            .read()
            .ok()
            .and_then(|cfg| serde_json::to_string_pretty(&*cfg).ok());
        if let Some(json) = json_opt {
            let _ = write_file_atomic(&self.paths.config_path, json.as_bytes());
        }
    }

    pub fn save_live_state(&self, force: bool) {
        let client_log_size = self
            .client_log
            .read()
            .ok()
            .and_then(|p| p.as_ref().and_then(|f| std::fs::metadata(f).ok()))
            .map(|m| m.len())
            .unwrap_or(0);
        let league = self.active_league();

        let (sig, snapshot) = {
            let mut live = match self.live.write() {
                Ok(g) => g,
                Err(_) => return,
            };
            live.client_log_size = client_log_size;
            live.league = league;

            // Defect #10 + M3 + M6 + v8.4 fix: deterministic content hash covering league, character,
            // equipped gear, bonuses, pob_import, target_pob_import, pob_calc (sync_ms zeroed),
            // pob_config, custom_skills, runs, splits, coop partners, clipboard, gear summary, and capped logs.
            let mut content_hasher = std::collections::hash_map::DefaultHasher::new();
            live.league.hash(&mut content_hasher);
            live.character.class.hash(&mut content_hasher);
            live.character.weapon_set_points.hash(&mut content_hasher);
            live.character.allocated_node_ids.hash(&mut content_hasher);
            live.character.vendor_check_pending.hash(&mut content_hasher);
            live.location.area_code.hash(&mut content_hasher);
            live.location.area_level.hash(&mut content_hasher);
            live.session_stats.trades_accepted.hash(&mut content_hasher);
            live.session_stats.trades_cancelled.hash(&mut content_hasher);
            live.session_stats.total_deaths.hash(&mut content_hasher);
            live.session_stats.instances_cleared.hash(&mut content_hasher);
            live.recent_runs.len().hash(&mut content_hasher);
            if let Some(run) = live.recent_runs.first() {
                run.id.hash(&mut content_hasher);
                run.ended_at.hash(&mut content_hasher);
                run.zone.hash(&mut content_hasher);
                run.duration_sec.hash(&mut content_hasher);
                run.deaths.hash(&mut content_hasher);
                run.cost_ex.to_bits().hash(&mut content_hasher);
                run.loot_ex.to_bits().hash(&mut content_hasher);
            }
            live.campaign_splits.len().hash(&mut content_hasher);
            let mut split_keys: Vec<&String> = live.campaign_splits.keys().collect();
            split_keys.sort();
            for k in split_keys {
                k.hash(&mut content_hasher);
                if let Some(sp) = live.campaign_splits.get(k) {
                    sp.first_seen.hash(&mut content_hasher);
                    sp.last_seen.hash(&mut content_hasher);
                    sp.deaths.hash(&mut content_hasher);
                    sp.max_level.hash(&mut content_hasher);
                }
            }
            live.coop_partners.len().hash(&mut content_hasher);
            if let Some(ev) = live.recent_events.first() {
                ev.ts.hash(&mut content_hasher);
                ev.text.hash(&mut content_hasher);
            }
            if let Some(wh) = live.recent_whispers.first() {
                wh.ts.hash(&mut content_hasher);
                wh.message.hash(&mut content_hasher);
            }
            if let Some(ref clip) = live.last_clipboard_item {
                clip.captured_at.hash(&mut content_hasher);
            }
            if let Some(ref eval) = live.last_evaluated_item {
                if let Ok(s) = serde_json::to_string(eval) {
                    s.hash(&mut content_hasher);
                }
            }
            if let Some(ref gs) = live.gear_summary {
                if let Ok(s) = serde_json::to_string(gs) {
                    s.hash(&mut content_hasher);
                }
            }
            let mut gear_keys: Vec<&String> = live.equipped_gear.keys().collect();
            gear_keys.sort();
            for k in gear_keys {
                k.hash(&mut content_hasher);
                if let Some(v) = live.equipped_gear.get(k) {
                    if let Some(raw) = v.get("raw").and_then(|r| r.as_str()) {
                        raw.hash(&mut content_hasher);
                    } else if let Ok(s) = serde_json::to_string(v) {
                        s.hash(&mut content_hasher);
                    }
                }
            }
            live.equipped_xbow.is_some().hash(&mut content_hasher);
            if let Some(ref xb) = live.equipped_xbow {
                if let Some(raw) = xb.get("raw").and_then(|r| r.as_str()) {
                    raw.hash(&mut content_hasher);
                }
            }
            let mut sorted_checked = live.checked_bonuses.clone();
            sorted_checked.sort();
            sorted_checked.hash(&mut content_hasher);
            let mut sorted_auto = live.auto_checked_bonuses.clone();
            sorted_auto.sort();
            sorted_auto.hash(&mut content_hasher);
            let mut sorted_ach = live.achievements_seen.clone();
            sorted_ach.sort();
            sorted_ach.hash(&mut content_hasher);
            live.pob_import.is_some().hash(&mut content_hasher);
            if let Some(ref pi) = live.pob_import {
                if let Ok(s) = serde_json::to_string(pi) {
                    s.hash(&mut content_hasher);
                }
            }
            live.target_pob_import.is_some().hash(&mut content_hasher);
            if let Some(ref tpi) = live.target_pob_import {
                if let Ok(s) = serde_json::to_string(tpi) {
                    s.hash(&mut content_hasher);
                }
            }
            live.pob_calc.is_some().hash(&mut content_hasher);
            if let Some(ref pc) = live.pob_calc {
                // Zero wall-clock sync_ms so jitter never triggers spurious disk writes (M3)
                let mut pc_norm = pc.clone();
                pc_norm.sync_ms = 0;
                if let Ok(s) = serde_json::to_string(&pc_norm) {
                    s.hash(&mut content_hasher);
                }
            }
            live.pob_config.is_some().hash(&mut content_hasher);
            if let Some(ref pcfg) = live.pob_config {
                if let Ok(s) = serde_json::to_string(pcfg) {
                    s.hash(&mut content_hasher);
                }
            }
            live.custom_skills.is_some().hash(&mut content_hasher);
            if let Some(ref csk) = live.custom_skills {
                if let Ok(s) = serde_json::to_string(csk) {
                    s.hash(&mut content_hasher);
                }
            }
            let content_hash = content_hasher.finish();

            let sig = format!(
                "{}|{}|{}|{}|{}|{}|{}|{}|{:016x}",
                live.character.name,
                live.character.level,
                live.character.quest_passive_points,
                live.character.allocated_count.unwrap_or(-1),
                live.character.asc_allocated_count,
                live.location.zone,
                live.recent_whispers.len(),
                live.recent_events.len(),
                content_hash
            );

            if !force {
                if let Ok(prev_sig) = self.last_written_sig.lock() {
                    if *prev_sig == sig {
                        return;
                    }
                }
            }
            live.updated_at = Utc::now().to_rfc3339();
            (sig, live.clone())
        };

        if let Ok(json) = serde_json::to_string_pretty(&snapshot) {
            if write_file_atomic(&self.paths.state_path, json.as_bytes()).is_ok() {
                if let Ok(mut prev_sig) = self.last_written_sig.lock() {
                    *prev_sig = sig;
                }
            }
        }
    }

    pub fn get_node_names(&self) -> &HashMap<String, String> {
        self.node_names.get_or_init(|| {
            if let Some(p) = self.paths.resolve_resource("poe2_node_names.json") {
                if let Ok(txt) = std::fs::read_to_string(p) {
                    if let Ok(map) = serde_json::from_str::<HashMap<String, String>>(&txt) {
                        return map;
                    }
                }
            }
            serde_json::from_str::<HashMap<String, String>>(include_str!(
                "../resources/poe2_node_names.json"
            ))
            .unwrap_or_default()
        })
    }

    pub fn now_ms() -> i64 {
        Utc::now().timestamp_millis()
    }

    pub(crate) fn extract_price_history_fp(id: &str) -> Option<&str> {
        let rest = id.strip_prefix("fp:")?;
        let fp = rest.split(':').next()?;
        if fp.is_empty() {
            None
        } else {
            Some(fp)
        }
    }

    /// Records or updates a session price-check history entry (bounded to 40 entries, newest first).
    /// When an existing entry matches the same `(name, baseName, rarity)` key (and compatible mod fingerprint
    /// for non-Unique items), non-empty valuation or PoB2 compare fields are merged cleanly.
    pub fn record_price_history(&self, mut entry: PriceHistoryEntry) {
        let hist_arc = match self.price_cache.read() {
            Ok(pc) => Arc::clone(&pc.price_history),
            Err(_) => return,
        };
        let Ok(mut deque) = hist_arc.lock() else {
            return;
        };
        if entry.ts_ms <= 0 {
            entry.ts_ms = Self::now_ms();
        }
        let key_name = entry.name.trim().to_ascii_lowercase();
        let key_base = entry.base_name.trim().to_ascii_lowercase();
        let key_rar = entry.rarity.trim().to_ascii_lowercase();
        let is_unique = key_rar == "unique";
        let incoming_id_empty = entry.id.trim().is_empty();
        let entry_fp = Self::extract_price_history_fp(&entry.id).map(str::to_string);
        if incoming_id_empty {
            entry.id = format!("ph-{}-{}", entry.ts_ms, deque.len() + 1);
        }

        if !key_name.is_empty() || !key_base.is_empty() {
            if let Some(pos) = deque.iter().position(|e| {
                let same_key = e.name.trim().to_ascii_lowercase() == key_name
                    && e.base_name.trim().to_ascii_lowercase() == key_base
                    && e.rarity.trim().to_ascii_lowercase() == key_rar;
                if !same_key {
                    return false;
                }
                let e_fp = Self::extract_price_history_fp(&e.id);
                match (entry_fp.as_deref(), e_fp) {
                    (Some(a), Some(b)) => a == b,
                    (Some(_), None) => is_unique || e.fair_ex.is_none(),
                    (None, Some(_)) => is_unique || e.fair_ex.is_none(),
                    (None, None) => true,
                }
            }) {
                if let Some(prev) = deque.remove(pos) {
                    if incoming_id_empty
                        && entry_fp.is_none()
                        && prev.fair_ex.is_none()
                        && Self::extract_price_history_fp(&prev.id).is_some()
                    {
                        entry.id = prev.id;
                    }
                    if entry.slot_name.is_empty() && !prev.slot_name.is_empty() {
                        entry.slot_name = prev.slot_name;
                    }
                    if entry.icon_url.is_none() && prev.icon_url.is_some() {
                        entry.icon_url = prev.icon_url;
                    }
                    if entry.verdict.is_empty() && !prev.verdict.is_empty() {
                        entry.verdict = prev.verdict;
                        entry.clear_dps_pct = prev.clear_dps_pct;
                        entry.ehp_pct = prev.ehp_pct;
                    }
                    if entry.fair_ex.is_none() && prev.fair_ex.is_some() {
                        entry.fast_ex = prev.fast_ex;
                        entry.fair_ex = prev.fair_ex;
                        entry.high_ex = prev.high_ex;
                        entry.fair_display = prev.fair_display;
                        entry.confidence = prev.confidence;
                        entry.fair_tag = prev.fair_tag;
                        entry.listing_count = prev.listing_count;
                    } else if entry.fair_display.is_none() && prev.fair_display.is_some() {
                        entry.fair_display = prev.fair_display;
                    }
                    if entry.trade_url.is_empty() && !prev.trade_url.is_empty() {
                        entry.trade_url = prev.trade_url;
                    }
                }
            }
        }

        deque.push_front(entry);
        while deque.len() > PRICE_HISTORY_MAX_ENTRIES {
            deque.pop_back();
        }
    }

    /// Returns session price-check history newest-first (up to 40 entries).
    pub fn get_price_history(&self) -> Vec<PriceHistoryEntry> {
        let hist_arc = match self.price_cache.read() {
            Ok(pc) => Arc::clone(&pc.price_history),
            Err(_) => return Vec::new(),
        };
        hist_arc
            .lock()
            .map(|d| d.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Builds a complete 34-field [`crate::waystone::WaystoneBuildSnapshot`] from live PoB2 metrics
    /// and effective combat configuration (never holding multiple locks simultaneously).
    pub fn build_waystone_snapshot(&self) -> crate::waystone::WaystoneBuildSnapshot {
        let (pob_calc_opt, live_cfg_opt) = self
            .live
            .read()
            .map(|l| (l.pob_calc.clone(), l.pob_config.clone()))
            .unwrap_or((None, None));
        let runtime_cfg_opt = self.pob_config.read().ok().and_then(|c| c.clone());

        if let Some(sheet) = pob_calc_opt {
            let m = &sheet.metrics;
            let eff_cfg = runtime_cfg_opt
                .or(live_cfg_opt)
                .unwrap_or_else(|| sheet.config.clone());

            crate::waystone::WaystoneBuildSnapshot {
                life: m.life as f64,
                energy_shield: m.energy_shield as f64,
                armour: m.armour as f64,
                phys_damage_reduction: m.phys_damage_reduction,
                evasion: m.evasion as f64,
                evade_chance: m.evade_chance,
                block_chance: m.block_chance,
                es_recharge_rate: m.es_recharge_rate,
                fire_res: m.fire_res as f64,
                cold_res: m.cold_res as f64,
                light_res: m.light_res as f64,
                chaos_res: m.chaos_res as f64,
                fire_res_over_cap: m.fire_res_over_cap as f64,
                cold_res_over_cap: m.cold_res_over_cap as f64,
                light_res_over_cap: m.light_res_over_cap as f64,
                fire_max_hit: m.fire_max_hit as f64,
                cold_max_hit: m.cold_max_hit as f64,
                light_max_hit: m.light_max_hit as f64,
                chaos_max_hit: m.chaos_max_hit as f64,
                worst_max_hit: m.worst_max_hit as f64,
                life_leech_rate: m.life_leech_rate,
                mana_leech_rate: m.mana_leech_rate,
                life_regen: m.life_regen,
                mana_regen: m.mana_regen,
                mana_cost_per_sec: m.mana_cost_per_sec,
                mana_sustain_net: m.mana_sustain_net,
                crit_chance: m.crit_chance,
                crit_multiplier: m.crit_multiplier,
                ele_pen_max: m.ele_pen_max,
                ele_dps_share: m.ele_dps_share,
                use_frenzy_charges: eff_cfg.use_frenzy_charges,
                use_power_charges: eff_cfg.use_power_charges,
                use_endurance_charges: eff_cfg.use_endurance_charges,
                has_pob_data: true,
            }
        } else {
            let eff_cfg = runtime_cfg_opt.or(live_cfg_opt).unwrap_or_default();
            crate::waystone::WaystoneBuildSnapshot {
                use_frenzy_charges: eff_cfg.use_frenzy_charges,
                use_power_charges: eff_cfg.use_power_charges,
                use_endurance_charges: eff_cfg.use_endurance_charges,
                has_pob_data: false,
                ..Default::default()
            }
        }
    }

    /// Persists the Map-Run Profit & ROI session ledger to `%APPDATA%\Omen\omen_session_ledger.json`.
    pub fn save_session_ledger(&self) {
        if let Ok(ledger) = self.session_ledger.read() {
            let _ = ledger.save(&crate::paths::ledger_path(&self.paths));
        }
    }

    /// Reloads `self.active_guide` from `config.active_guide_id` (falling back to the bundled
    /// ARC Overdrive guide ONLY when `active_guide_id` is `None` AND `is_arc_merc_profile()` is true).
    pub fn reload_active_guide(&self) {
        let configured_id = self
            .config
            .read()
            .ok()
            .and_then(|c| c.active_guide_id.clone());

        let target_id: Option<String> = match configured_id {
            Some(ref id) if id.trim().is_empty() || id.trim().eq_ignore_ascii_case("none") => None,
            Some(id) => Some(id.trim().to_string()),
            None => {
                if self.is_arc_merc_profile() {
                    Some(crate::guide_pack::BUNDLED_ARC_GUIDE_ID.to_string())
                } else {
                    None
                }
            }
        };

        let loaded = target_id.and_then(|id| {
            let gdir = crate::paths::guides_dir(&self.paths);
            crate::guide_pack::GuideRegistry::load_by_id(&id, &gdir)
        });

        if let Ok(mut guard) = self.active_guide.write() {
            *guard = loaded;
        }
    }

    pub fn active_guide_clone(&self) -> Option<crate::guide_pack::GuidePack> {
        self.active_guide.read().ok().and_then(|g| g.clone())
    }

    /// Compiles enabled validated chat macros from `AppConfig` and pushes them to the live
    /// Win32 foreground-only hotkey registry without restarting.
    pub fn sync_macro_registry_from_config(&self) {
        let slots = self
            .config
            .read()
            .map(|c| c.chat_macros.clone())
            .unwrap_or_else(|_| crate::chat_macros::default_chat_macros());
        let bindings = crate::chat_macros::compile_dynamic_bindings(&slots);
        let _ = crate::win32_bridge::update_dynamic_macros(&self.macro_registry, bindings);
    }

    /// Triggers a single PoE 2 chat QoL macro slot from a manual UI click (`1 click = 1 command`).
    /// Enforces `>= 600ms` per-macro cooldown, strict command allowlist, safe placeholder resolution,
    /// and displays a crisp 2400ms HUD toast on success or abort.
    pub fn trigger_chat_macro(&self, slot_index: usize) -> Result<String, String> {
        self.trigger_chat_macro_impl(slot_index, false)
    }

    /// Triggers a single PoE 2 chat QoL macro slot from a live Win32 hotkey press (`1 keypress = 1 command`).
    /// Enforces PoE 2 foreground focus (`is_poe2_focused()`), slot enabled state, `>= 600ms` cooldown,
    /// strict command allowlist, and safe placeholder resolution.
    pub fn trigger_chat_macro_from_hotkey(&self, slot_index: usize) -> Result<String, String> {
        self.trigger_chat_macro_impl(slot_index, true)
    }

    fn trigger_chat_macro_impl(
        &self,
        slot_index: usize,
        require_poe_focus: bool,
    ) -> Result<String, String> {
        if require_poe_focus && !crate::win32_bridge::is_poe2_focused() {
            let err =
                "Focus Path of Exile 2 (not minimized) before running chat command".to_string();
            self.push_macro_toast(&err, "#F5B942");
            return Err(err);
        }

        let slot = {
            let cfg = self
                .config
                .read()
                .map_err(|_| "Config lock poisoned".to_string())?;
            cfg.chat_macros
                .get(slot_index)
                .cloned()
                .ok_or_else(|| format!("Chat macro slot {} does not exist", slot_index))?
        };

        if require_poe_focus && !slot.enabled {
            return Err(format!("Macro '{}' is disabled", slot.label));
        }

        if slot.template.trim().is_empty() {
            let err = format!("Macro '{}' has no command template configured", slot.label);
            self.push_macro_toast(&format!("Macro aborted: {}", err), "#F5B942");
            return Err(err);
        }

        // Enforce >= 600ms per-macro cooldown
        {
            let mut tracker = self
                .macro_cooldowns
                .lock()
                .map_err(|_| "Macro cooldown lock poisoned".to_string())?;
            if let Err(rem_ms) = tracker.check_and_record(&slot.id) {
                return Err(format!(
                    "Macro '{}' on cooldown ({}ms remaining)",
                    slot.label, rem_ms
                ));
            }
        }

        let (char_name, recent_whisper_from, zone) = self
            .live
            .read()
            .map(|l| {
                let lw = l
                    .recent_whispers
                    .first()
                    .map(|w| w.from.clone())
                    .unwrap_or_default();
                (l.character.name.clone(), lw, l.location.zone.clone())
            })
            .unwrap_or_default();

        let last_whisper = if !recent_whisper_from.is_empty() {
            recent_whisper_from
        } else {
            self.active_whisper
                .read()
                .ok()
                .and_then(|g| g.as_ref().map(|(_, w)| w.from.clone()))
                .unwrap_or_default()
        };

        let msg = match crate::chat_macros::resolve_macro_template(
            &slot.template,
            &char_name,
            &last_whisper,
            &zone,
        ) {
            Ok(resolved) => resolved,
            Err(err) => {
                self.push_macro_toast(&format!("Macro aborted: {}", err), "#F5B942");
                return Err(err);
            }
        };

        if crate::win32_bridge::send_poe2_chat_command(&msg) {
            let preview = if msg.chars().count() > 64 {
                format!("{}…", msg.chars().take(63).collect::<String>())
            } else {
                msg.clone()
            };
            self.push_macro_toast(&format!("{}: {}", slot.label, preview), "#c8a45d");
            Ok(msg)
        } else {
            let err =
                "Focus Path of Exile 2 (not minimized) before running chat command".to_string();
            self.push_macro_toast(&err, "#F5B942");
            Err(err)
        }
    }

    fn push_macro_toast(&self, text: &str, color: &str) {
        let now_ms = Self::now_ms();
        if let Ok(mut hud) = self.hud.write() {
            hud.toast_text = text.to_string();
            hud.toast_color = color.to_string();
            hud.toast_expires_at = now_ms + 2400;
            hud.force_visible_until = hud.force_visible_until.max(now_ms + 2400);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn defect10_save_live_state_flushes_item_swap_at_10_of_10_slots() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "arc-overdrive-defect10-test-{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&tmp_dir);
        let state_path = tmp_dir.join("arc_live_state.json");

        let mut live = LiveState::default();
        for i in 1..=10 {
            live.equipped_gear.insert(
                format!("Slot{i}"),
                json!({ "raw": format!("Item Class: Rings\nRarity: Rare\nOriginal {i}\nIron Ring") }),
            );
        }

        let rt = AppRuntime {
            paths: AppPaths {
                app_data_dir: tmp_dir.clone(),
                resource_dir: tmp_dir.clone(),
                poe2_docs_dir: tmp_dir.clone(),
                build_planner_dir: tmp_dir.clone(),
                ini_path: tmp_dir.join("ini"),
                overrides_path: tmp_dir.join("overrides.json"),
                config_path: tmp_dir.join("config.json"),
                state_path: state_path.clone(),
            },
            client_log: RwLock::new(None),
            config: RwLock::new(AppConfig::default()),
            live: RwLock::new(live),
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
            node_names: OnceCell::new(),
            http_client: reqwest::Client::new(),
            pob_engine: PoBEngineHandle::spawn(Some(tmp_dir.join("nonexistent-bundle"))),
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
            lens_state: Arc::new(crate::stash_lens::LensRuntimeState::new()),
        };

        // Initial write at 10/10 slots
        rt.save_live_state(false);
        let first_disk = std::fs::read_to_string(&state_path).expect("first write must exist");
        assert!(first_disk.contains("Original 1"));

        // Swap Slot1 item while keeping length == 10 (old v4.0 bug skipped writing here!)
        {
            let mut g = rt.live.write().unwrap();
            g.equipped_gear.insert(
                "Slot1".to_string(),
                json!({ "raw": "Item Class: Rings\nRarity: Unique\nSwapped Replacement\nSapphire Ring" }),
            );
            assert_eq!(g.equipped_gear.len(), 10);
        }
        rt.save_live_state(false);
        let second_disk = std::fs::read_to_string(&state_path).expect("second write must exist");
        assert!(
            second_disk.contains("Swapped Replacement"),
            "Defect #10 regression: save_live_state(false) MUST flush swapped item when slot count stays 10/10!"
        );

        rt.pob_engine.shutdown();
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn v60_app_config_backwards_compat_and_dynamic_vendor_regex() {
        // Legacy v5.2 config JSON without v6.0 fields must deserialize cleanly
        let legacy = r#"{"clientLog":null,"customBuildPath":null,"overlayLeft":100.0,"overlayTop":200.0,"hudMode":"compact","autoHide":false}"#;
        let cfg: AppConfig = serde_json::from_str(legacy).expect("legacy AppConfig deserialize");
        assert_eq!(cfg.hud_mode, "compact");
        assert!(!cfg.auto_hide);
        assert!(!cfg.pob_auto_watch);
        assert!(cfg.custom_pob_watch_path.is_none());
        assert!(cfg.active_profile.is_none());
        assert!(cfg.coop_archetype.is_none());
        assert!(cfg.oauth.client_id.is_none());
        assert_eq!(cfg.oauth.redirect_port, crate::oauth::DEFAULT_REDIRECT_PORT);
        assert!(!cfg.pob_auto_watch_explicit);
        assert_eq!(cfg.waystone_profile.regex_budget, 50);
        assert_eq!(cfg.chat_macros.len(), crate::chat_macros::MAX_CHAT_MACROS);
        assert!(cfg.active_guide_id.is_none());
        assert!((cfg.default_map_cost_ex - 2.0).abs() < 1e-6);
        assert!(cfg.f10_regex_slots.is_empty());
        assert!(cfg.league_override.is_none());

        // Legacy RunRecord JSON without v7.0 ROI fields must deserialize cleanly
        let legacy_run = r#"{"zone":"Crypt","areaLevel":79,"durationSec":180,"deaths":0,"endedAt":"12:00:00"}"#;
        let run: RunRecord = serde_json::from_str(legacy_run).expect("legacy RunRecord deserialize");
        assert_eq!(run.id, 0);
        assert!(!run.is_endgame_map);
        assert!(run.waystone_tier.is_none());
        assert_eq!(run.cost_ex, 0.0);
        assert_eq!(run.loot_ex, 0.0);

        // P0: empty class must NEVER match Mercenary family or Crossbow vendor regex!
        assert!(!is_merc_family_class(""));
        assert!(!is_merc_family_class("   "));
        assert!(is_merc_family_class("Mercenary"));
        assert!(is_merc_family_class("Gemling Legionnaire"));
        assert!(is_merc_family_class("Witchhunter"));
        assert!(is_merc_family_class("Tactician"));
        assert!(!is_merc_family_class("Witch"));

        let empty_rx = dynamic_vendor_regex_for_class("", None);
        assert!(empty_rx.contains("maximum life") && empty_rx.contains("resistance"));
        assert!(!empty_rx.contains("movement speed penalty"));

        // Dynamic multi-class vendor regexes across all 10 PoE 2 1.0 classes & weapons
        let merc_rx = dynamic_vendor_regex_for_class("Gemling Legionnaire", Some("Crossbows"));
        assert!(merc_rx.contains("leeched as mana") && merc_rx.contains("movement speed penalty"));
        let witchhunter_rx = dynamic_vendor_regex_for_class("Witchhunter", None);
        assert!(witchhunter_rx.contains("movement speed penalty"), "Witchhunter must NOT collide with Witch");
        let witch_sceptre_rx = dynamic_vendor_regex_for_class("Infernalist", Some("Sceptres"));
        assert!(witch_sceptre_rx.contains("minion") && witch_sceptre_rx.contains("spirit"));
        let witch_wand_rx = dynamic_vendor_regex_for_class("Infernalist", Some("Wands"));
        assert!(witch_wand_rx.contains("spell damage") && !witch_wand_rx.contains("minion"));
        let blood_mage_rx = dynamic_vendor_regex_for_class("Blood Mage", None);
        assert!(blood_mage_rx.contains("spell damage") && blood_mage_rx.contains("maximum life"));
        let sorc_rx = dynamic_vendor_regex_for_class("Disciple of Varashta", Some("Wands"));
        assert!(sorc_rx.contains("cast speed") && sorc_rx.contains("spell"));
        let monk_qstaff_rx = dynamic_vendor_regex_for_class("Monk", Some("Quarterstaves"));
        assert!(monk_qstaff_rx.contains("melee skills") && monk_qstaff_rx.contains("critical hit"), "Quarterstaff must check BEFORE staff!");
        let monk_wstaff_rx = dynamic_vendor_regex_for_class("Martial Artist", Some("Warstaff"));
        assert!(monk_wstaff_rx.contains("melee skills") && !monk_wstaff_rx.contains("cast speed"));
        let shadow_trap_rx = dynamic_vendor_regex_for_class("Infiltrator", Some("Traps"));
        assert!(shadow_trap_rx.contains("trap") && shadow_trap_rx.contains("critical hit"));
        let shadow_dagger_rx = dynamic_vendor_regex_for_class("Assassin", Some("Daggers"));
        assert!(shadow_dagger_rx.contains("critical hit") && shadow_dagger_rx.contains("attack speed"));
        let duelist_rx = dynamic_vendor_regex_for_class("Master at Arms", None);
        assert!(duelist_rx.contains("melee skills") && duelist_rx.contains("accuracy"));
        let huntress_rx = dynamic_vendor_regex_for_class("Spirit Walker", None);
        assert!(huntress_rx.contains("projectile skills") && huntress_rx.contains("accuracy"));
        let war_rx = dynamic_vendor_regex_for_class("Titan", Some("Two Hand Maces"));
        assert!(war_rx.contains("melee skills") && war_rx.contains("increased physical"));
        let flail_rx = dynamic_vendor_regex_for_class("", Some("Flails"));
        assert!(flail_rx.contains("melee skills") && flail_rx.contains("increased physical"));
    }

    #[test]
    fn v70_waystone_snapshot_guide_reload_and_macro_guardrails() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "omen-v70-state-test-{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&tmp_dir);

        let rt = AppRuntime {
            paths: AppPaths {
                app_data_dir: tmp_dir.clone(),
                resource_dir: tmp_dir.clone(),
                poe2_docs_dir: tmp_dir.clone(),
                build_planner_dir: tmp_dir.clone(),
                ini_path: tmp_dir.join("ini"),
                overrides_path: tmp_dir.join("overrides.json"),
                config_path: tmp_dir.join("config.json"),
                state_path: tmp_dir.join("state.json"),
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
            node_names: OnceCell::new(),
            http_client: reqwest::Client::new(),
            pob_engine: PoBEngineHandle::spawn(Some(tmp_dir.join("nonexistent-bundle"))),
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
            lens_state: Arc::new(crate::stash_lens::LensRuntimeState::new()),
        };

        // 1. LiveState version matches CARGO_PKG_VERSION
        assert_eq!(
            rt.live.read().unwrap().version,
            concat!(env!("CARGO_PKG_VERSION"), "-omen-pob2")
        );

        // 1b. League override takes precedence over auto-detected league, and persists cleanly
        {
            if let Ok(mut lg) = rt.active_league_cache.write() {
                *lg = Some("Conquerors of Wraeclast".to_string());
            }
        }
        assert_eq!(rt.active_league(), "Conquerors of Wraeclast");
        {
            let mut cfg = rt.config.write().unwrap();
            cfg.league_override = Some("Hardcore Conquerors of Wraeclast".to_string());
        }
        assert_eq!(rt.active_league(), "Hardcore Conquerors of Wraeclast");
        rt.save_config();
        let persisted_cfg: AppConfig = serde_json::from_str(
            &std::fs::read_to_string(&rt.paths.config_path).expect("read persisted config"),
        )
        .expect("parse persisted config");
        assert_eq!(
            persisted_cfg.league_override.as_deref(),
            Some("Hardcore Conquerors of Wraeclast")
        );
        {
            let mut cfg = rt.config.write().unwrap();
            cfg.league_override = Some("auto".to_string());
        }
        assert_eq!(rt.active_league(), "Conquerors of Wraeclast");
        {
            let mut cfg = rt.config.write().unwrap();
            cfg.league_override = None;
        }

        // 2. Waystone snapshot before PoB calc -> has_pob_data == false
        let empty_snap = rt.build_waystone_snapshot();
        assert!(!empty_snap.has_pob_data);

        // Populate PobCharacterSheet including the 4 new Wave 1A fields
        {
            let mut m = crate::pob_engine::PobOutputMetrics::default();
            m.life = 2800;
            m.energy_shield = 4200;
            m.block_chance = 48.5;
            m.es_recharge_rate = 910.0;
            m.ele_pen_max = 18.0;
            m.ele_dps_share = 0.88;
            m.chaos_res = 75;
            let mut cfg = PobCombatConfig::default();
            cfg.use_frenzy_charges = true;
            let sheet = PobCharacterSheet {
                class_name: "Witch".into(),
                ascendancy_name: "Stormweaver".into(),
                level: 88,
                tree_version: "0_4".into(),
                allocated_passives: 100,
                allocated_ascendancy: 8,
                clear_skill_name: "Spark".into(),
                boss_skill_name: None,
                boss_dps: None,
                boss_dps_single_frag: None,
                boss_pulse_dps: None,
                boss_proj_count: None,
                boss_dps_merged: None,
                metrics: m,
                equipped_slots: Default::default(),
                active_slots: Vec::new(),
                weapon_2_locked: false,
                skills: Vec::new(),
                config: cfg,
                sync_ms: 12,
            };
            rt.live.write().unwrap().pob_calc = Some(sheet);
        }
        let snap = rt.build_waystone_snapshot();
        assert!(snap.has_pob_data);
        assert_eq!(snap.life, 2800.0);
        assert_eq!(snap.energy_shield, 4200.0);
        assert_eq!(snap.block_chance, 48.5);
        assert_eq!(snap.es_recharge_rate, 910.0);
        assert_eq!(snap.ele_pen_max, 18.0);
        assert_eq!(snap.ele_dps_share, 0.88);
        assert_eq!(snap.chaos_res, 75.0);
        assert!(snap.use_frenzy_charges);
        assert!(!snap.use_power_charges);

        // 3. Guide reload & profile resolution: fresh Mercenary stays Freeform; imported Mercenary stays Imported;
        //    only explicit ARC opt-in (active_profile="arc_v2_merc" or active_guide_id=BUNDLED_ARC_GUIDE_ID) loads ARC!
        rt.live.write().unwrap().character.class = "Mercenary".to_string();
        assert_eq!(rt.resolve_active_profile(), "freeform");
        rt.reload_active_guide();
        assert!(rt.active_guide_clone().is_none());

        rt.live.write().unwrap().pob_import = Some(json!({ "className": "Mercenary" }));
        assert_eq!(rt.resolve_active_profile(), "imported");
        rt.live.write().unwrap().pob_import = None;

        rt.config.write().unwrap().active_guide_id = Some("custom_spark_guide".to_string());
        assert_eq!(rt.resolve_active_profile(), "guide:custom_spark_guide");
        rt.config.write().unwrap().active_guide_id =
            Some(crate::guide_pack::BUNDLED_ARC_GUIDE_ID.to_string());
        assert_eq!(rt.resolve_active_profile(), "arc_v2_merc");
        rt.config.write().unwrap().active_guide_id = None;

        rt.config.write().unwrap().active_profile = Some("arc_v2_merc".to_string());
        rt.reload_active_guide();
        assert_eq!(
            rt.active_guide_clone().map(|g| g.id),
            Some(crate::guide_pack::BUNDLED_ARC_GUIDE_ID.to_string())
        );
        rt.config.write().unwrap().active_profile = Some("freeform".to_string());
        rt.reload_active_guide();
        assert!(rt.active_guide_clone().is_none());

        // 4. Macro registry sync compiles enabled default F5 macro
        rt.sync_macro_registry_from_config();
        let bindings = rt.macro_registry.1.read().unwrap().clone();
        assert_eq!(bindings.len(), 1);
        assert_eq!(bindings[0].slot_index, 0);

        // 5. Triggering Alt+1 reply macro with no recent whisper aborts cleanly + pushes HUD toast
        let err = rt.trigger_chat_macro(4).unwrap_err();
        assert!(err.to_lowercase().contains("whisper"));
        let toast = rt.hud.read().unwrap().toast_text.clone();
        assert!(toast.starts_with("Macro aborted:"));

        // Immediate retry hits >= 600ms cooldown
        let cd_err = rt.trigger_chat_macro(4).unwrap_err();
        assert!(cd_err.to_lowercase().contains("cooldown"));

        rt.pob_engine.shutdown();
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
