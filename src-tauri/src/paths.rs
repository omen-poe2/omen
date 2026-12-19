use crate::state::{AppConfig, AppPaths, LiveState};
use regex::Regex;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub fn build_app_paths(resource_dir: PathBuf) -> AppPaths {
    let app_data_dir = dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ARC Overdrive");
    let _ = std::fs::create_dir_all(&app_data_dir);

    let docs_dir = dirs::document_dir().unwrap_or_else(|| {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("C:\\"))
            .join("Documents")
    });
    let poe2_docs_dir = docs_dir.join("My Games").join("Path of Exile 2");
    let build_planner_dir = poe2_docs_dir.join("BuildPlanner");
    let ini_path = poe2_docs_dir.join("poe2_production_Config.ini");
    let overrides_path = poe2_docs_dir.join("ARC_Raiders_Custom_Overrides.filter");
    let config_path = app_data_dir.join("arc_companion_config.json");
    let state_path = app_data_dir.join("arc_live_state.json");

    AppPaths {
        app_data_dir,
        resource_dir,
        poe2_docs_dir,
        build_planner_dir,
        ini_path,
        overrides_path,
        config_path,
        state_path,
    }
}

pub fn load_config(paths: &AppPaths) -> AppConfig {
    if let Ok(txt) = std::fs::read_to_string(&paths.config_path) {
        if let Ok(cfg) = serde_json::from_str::<AppConfig>(&txt) {
            return cfg;
        }
    }
    AppConfig::default()
}

pub fn load_persisted_state(paths: &AppPaths) -> LiveState {
    if let Ok(txt) = std::fs::read_to_string(&paths.state_path) {
        if let Ok(prev) = serde_json::from_str::<LiveState>(&txt) {
            // Preserve user/UI state only; reset Client.txt-replayed counters so initial backfill never double-counts!
            let mut fresh = LiveState::default();
            fresh.character.name = prev.character.name;
            fresh.character.allocated_count = prev.character.allocated_count;
            fresh.character.asc_allocated_count = prev.character.asc_allocated_count;
            fresh.equipped_xbow = prev.equipped_xbow;
            fresh.equipped_gear = prev.equipped_gear;
            fresh.gear_summary = prev.gear_summary;
            fresh.last_evaluated_item = prev.last_evaluated_item;
            fresh.last_clipboard_item = prev.last_clipboard_item;
            fresh.recent_clipboard_items = prev.recent_clipboard_items;
            fresh.checked_bonuses = prev.checked_bonuses;
            fresh.auto_checked_bonuses = prev.auto_checked_bonuses;
            fresh.pob_import = prev.pob_import;
            fresh.recent_runs = prev.recent_runs;
            fresh.campaign_splits = prev.campaign_splits;
            for sp in fresh.campaign_splits.values_mut() {
                sp.deaths = 0;
            }
            return fresh;
        }
    }
    LiveState::default()
}

/// 100% portable, multi-store Path of Exile 2 `logs\Client.txt` auto-discovery
/// Checks saved config -> Steam libraryfolders.vdf -> all mounted drives (Steam, GGG Standalone, Epic) -> PoE 2 Documents
pub fn discover_client_log(config: &AppConfig, poe2_docs_dir: &Path) -> Option<PathBuf> {
    if let Some(ref saved) = config.client_log {
        let p = PathBuf::from(saved);
        if p.is_file() {
            return Some(p);
        }
    }

    let mut candidates: Vec<PathBuf> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut push_unique = |p: PathBuf| {
        let key = p.to_string_lossy().to_lowercase();
        if seen.insert(key) {
            candidates.push(p);
        }
    };

    // 1. Parse Steam libraryfolders.vdf across common Steam roots
    let vdf_roots = [
        "C:\\Program Files (x86)\\Steam\\steamapps\\libraryfolders.vdf",
        "C:\\Program Files\\Steam\\steamapps\\libraryfolders.vdf",
        "D:\\Steam\\steamapps\\libraryfolders.vdf",
        "E:\\Steam\\steamapps\\libraryfolders.vdf",
    ];
    let vdf_re = Regex::new(r#""path"\s+"([^"]+)""#).ok();
    for vdf_path in &vdf_roots {
        if let Ok(content) = std::fs::read_to_string(vdf_path) {
            if let Some(ref re) = vdf_re {
                for caps in re.captures_iter(&content) {
                    let lib = caps[1].replace("\\\\", "\\");
                    push_unique(
                        PathBuf::from(lib)
                            .join("steamapps")
                            .join("common")
                            .join("Path of Exile 2")
                            .join("logs")
                            .join("Client.txt"),
                    );
                }
            }
        }
    }

    // 2. Scan mounted drive letters C:..Z: for Steam, GGG Standalone, and Epic Games
    for letter in b'C'..=b'Z' {
        let drive = format!("{}:\\", letter as char);
        if !Path::new(&drive).exists() {
            continue;
        }
        let subpaths = [
            "Program Files (x86)\\Steam\\steamapps\\common\\Path of Exile 2\\logs\\Client.txt",
            "Steam\\steamapps\\common\\Path of Exile 2\\logs\\Client.txt",
            "SteamLibrary\\steamapps\\common\\Path of Exile 2\\logs\\Client.txt",
            "Games\\SteamLibrary\\steamapps\\common\\Path of Exile 2\\logs\\Client.txt",
            "Program Files (x86)\\Grinding Gear Games\\Path of Exile 2\\logs\\Client.txt",
            "Program Files\\Grinding Gear Games\\Path of Exile 2\\logs\\Client.txt",
            "Grinding Gear Games\\Path of Exile 2\\logs\\Client.txt",
            "Program Files\\Epic Games\\PathOfExile2\\logs\\Client.txt",
        ];
        for sub in &subpaths {
            push_unique(PathBuf::from(&drive).join(sub));
        }
    }

    // 3. Fallback inside Documents\My Games\Path of Exile 2\logs\Client.txt
    push_unique(poe2_docs_dir.join("logs").join("Client.txt"));

    // Pick the most recently modified existing Client.txt
    let mut best: Option<(SystemTime, PathBuf)> = None;
    for path in candidates {
        if let Ok(meta) = std::fs::metadata(&path) {
            if meta.is_file() {
                let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                if best.as_ref().map(|(t, _)| mtime > *t).unwrap_or(true) {
                    best = Some((mtime, path));
                }
            }
        }
    }

    best.map(|(_, p)| p)
}
