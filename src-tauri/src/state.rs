use chrono::{DateTime, Utc};
use once_cell::sync::OnceCell;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, AtomicU16, AtomicUsize};
use std::sync::{Arc, Mutex, RwLock};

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
}

fn default_hud_mode() -> String {
    "expanded".to_string()
}

fn default_true() -> bool {
    true
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            client_log: None,
            custom_build_path: None,
            overlay_left: None,
            overlay_top: None,
            hud_mode: "expanded".to_string(),
            auto_hide: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterState {
    pub name: String,
    pub class: String,
    pub level: i32,
    pub quest_passive_points: i32,
    pub weapon_set_points: i32,
    pub total_passive_points: i32,
    pub allocated_count: Option<i32>,
    pub asc_allocated_count: i32,
    pub is_afk: bool,
    pub vendor_check_pending: bool,
}

impl Default for CharacterState {
    fn default() -> Self {
        Self {
            name: String::new(),
            class: "Mercenary".to_string(),
            level: 1,
            quest_passive_points: 0,
            weapon_set_points: 0,
            total_passive_points: 0,
            allocated_count: None,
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
#[serde(rename_all = "camelCase")]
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
#[serde(rename_all = "camelCase")]
pub struct SessionStats {
    pub trades_accepted: i32,
    pub trades_cancelled: i32,
    pub total_deaths: i32,
    pub instances_cleared: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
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
    pub zone: String,
    pub area_level: Option<i32>,
    pub duration_sec: i64,
    pub deaths: i32,
    pub ended_at: String,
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
#[serde(rename_all = "camelCase")]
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
}

impl Default for LiveState {
    fn default() -> Self {
        Self {
            updated_at: Utc::now().to_rfc3339(),
            version: "3.0-rust".to_string(),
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
            hud_mode: "expanded".to_string(),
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
    pub item_count: usize,
    pub error: String,
}

impl Default for PriceCache {
    fn default() -> Self {
        Self {
            loaded: false,
            loaded_at: None,
            league: "Conquerors of Wraeclast".to_string(),
            divine_price: 306.0,
            chaos_divine_price: 20.0,
            by_name: HashMap::new(),
            by_text: HashMap::new(),
            item_count: 0,
            error: String::new(),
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
    pub active_combat_area_level: Option<i32>,
    pub active_combat_accum_sec: i64,
    pub active_combat_deaths: i32,
    pub active_combat_paused: bool,
    pub current_act_key: String,
    pub visited_combat_zones: HashSet<String>,
    pub last_clip_seq: u32,
    pub last_state_clip_hash: String,
    pub last_written_sig: String,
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
            active_combat_area_level: None,
            active_combat_accum_sec: 0,
            active_combat_deaths: 0,
            active_combat_paused: true,
            current_act_key: "Act 1".to_string(),
            visited_combat_zones: HashSet::new(),
            last_clip_seq: 0,
            last_state_clip_hash: String::new(),
            last_written_sig: String::new(),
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

pub struct RegexPreset {
    pub name: &'static str,
    pub text: &'static str,
}

pub const REGEX_PRESETS: &[RegexPreset] = &[
    RegexPreset {
        name: "Vendor Check (Acts 1-6)",
        text: r#""movement speed|attack speed|adds.*(phys|light)|projectile skills""#,
    },
    RegexPreset {
        name: "Crossbow Hunter",
        text: r#"crossbow "(% increased physical|adds.*(phys|light)|attack speed|projectile skills)""#,
    },
    RegexPreset {
        name: "Salvage Bench (Quality/Sockets)",
        text: r#""quality:|sockets:""#,
    },
    RegexPreset {
        name: "Safe Waystones (Maps)",
        text: r#"!"less recovery|cannot leech|temporal chains|less evasion|elemental weakness|penetrates""#,
    },
    RegexPreset {
        name: "Res & Spirit Fixer",
        text: r#""to (fire|cold|lightning|all elemental) resistance|\+\d+ to spirit""#,
    },
];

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
    pub regex_index: AtomicUsize,
    pub api_port: AtomicU16,
    pub last_browser_hud_ms: AtomicI64,
    pub popup_item_raw: RwLock<Option<(u64, String)>>,
    pub active_whisper: RwLock<Option<(u64, WhisperEntry)>>,
    pub node_names: OnceCell<HashMap<String, String>>,
    pub http_client: reqwest::Client,
}

pub type SharedRuntime = Arc<AppRuntime>;

impl AppRuntime {
    pub fn save_config(&self) {
        if let Ok(cfg) = self.config.read() {
            if let Ok(json) = serde_json::to_string_pretty(&*cfg) {
                let _ = std::fs::create_dir_all(&self.paths.app_data_dir);
                let _ = std::fs::write(&self.paths.config_path, json);
            }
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
        let league = self
            .price_cache
            .read()
            .map(|p| p.league.clone())
            .unwrap_or_else(|_| "Conquerors of Wraeclast".to_string());

        let snapshot = {
            let mut live = match self.live.write() {
                Ok(g) => g,
                Err(_) => return,
            };
            live.client_log_size = client_log_size;
            live.league = league;

            let sig = format!(
                "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
                live.character.name,
                live.character.level,
                live.character.quest_passive_points,
                live.character.allocated_count.unwrap_or(-1),
                live.character.asc_allocated_count,
                live.location.zone,
                live.equipped_gear.len(),
                live.checked_bonuses.len(),
                live.auto_checked_bonuses.len(),
                live.recent_whispers.len(),
                live.recent_events.len(),
                live.pob_import.is_some()
            );

            if !force {
                if let Ok(ctx) = self.parser_ctx.lock() {
                    if ctx.last_written_sig == sig {
                        return;
                    }
                }
            }
            live.updated_at = Utc::now().to_rfc3339();
            if let Ok(mut ctx) = self.parser_ctx.lock() {
                ctx.last_written_sig = sig;
            }
            live.clone()
        };

        if let Ok(json) = serde_json::to_string_pretty(&snapshot) {
            let _ = std::fs::create_dir_all(&self.paths.app_data_dir);
            let _ = std::fs::write(&self.paths.state_path, json);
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
}
