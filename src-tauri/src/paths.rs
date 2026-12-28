use crate::state::{AppConfig, AppPaths, LiveState};
use regex::Regex;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

fn copy_dir_non_destructive(src: &Path, dst: &Path) {
    let Ok(entries) = std::fs::read_dir(src) else {
        return;
    };
    let _ = std::fs::create_dir_all(dst);
    for entry in entries.flatten() {
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if src_path.is_dir() {
            copy_dir_non_destructive(&src_path, &dst_path);
        } else if src_path.is_file() && !dst_path.exists() {
            let _ = std::fs::copy(&src_path, &dst_path);
        }
    }
}

/// Non-destructively migrates saved companion data from legacy `%APPDATA%\ARC Overdrive`
/// into `%APPDATA%\Omen` without ever overwriting existing files or deleting the legacy folder.
pub fn migrate_legacy_app_data(legacy_dir: &Path, new_dir: &Path) {
    if !legacy_dir.is_dir() || legacy_dir == new_dir {
        return;
    }
    let _ = std::fs::create_dir_all(new_dir);

    let needs_primary_migration = !new_dir.join("arc_companion_config.json").exists()
        || !new_dir.join("arc_live_state.json").exists();

    if needs_primary_migration {
        for filename in [
            "arc_companion_config.json",
            "arc_live_state.json",
            "arc_session_ledger.json",
        ] {
            let src = legacy_dir.join(filename);
            let dst = new_dir.join(filename);
            if src.is_file() && !dst.exists() {
                let _ = std::fs::copy(&src, &dst);
            }
        }
    }

    // Carry over legacy session ledger into the Omen ledger path if not yet present
    let legacy_ledger = legacy_dir.join("arc_session_ledger.json");
    let omen_ledger = new_dir.join("omen_session_ledger.json");
    if legacy_ledger.is_file() && !omen_ledger.exists() {
        let _ = std::fs::copy(&legacy_ledger, &omen_ledger);
    }

    // Carry over any user-installed community guide packs non-destructively
    let legacy_guides = legacy_dir.join("guides");
    if legacy_guides.is_dir() {
        copy_dir_non_destructive(&legacy_guides, &new_dir.join("guides"));
    }

    // Carry over any user-updated PoB2 runtime bundle non-destructively when absent in Omen
    let legacy_pob_user = legacy_dir.join("pob2-runtime-user");
    let new_pob_user = new_dir.join("pob2-runtime-user");
    if legacy_pob_user.is_dir() && !new_pob_user.exists() {
        copy_dir_non_destructive(&legacy_pob_user, &new_pob_user);
    }
}

/// Preserves an existing `ARC_Raiders_Custom_Overrides.filter` (keeping active PoE 2 filter
/// selection and Medal.tv WAV hooks 100% live), while defaulting fresh installs to
/// `Omen_Custom_Overrides.filter`.
pub fn resolve_overrides_path(poe2_docs_dir: &Path) -> PathBuf {
    let legacy = poe2_docs_dir.join("ARC_Raiders_Custom_Overrides.filter");
    if legacy.is_file() {
        legacy
    } else {
        poe2_docs_dir.join("Omen_Custom_Overrides.filter")
    }
}

/// Returns `%APPDATA%\Omen\guides`, ensuring the directory exists.
pub fn guides_dir(paths: &AppPaths) -> PathBuf {
    let dir = paths.app_data_dir.join("guides");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Returns `%APPDATA%\Omen\omen_session_ledger.json`.
pub fn ledger_path(paths: &AppPaths) -> PathBuf {
    paths.app_data_dir.join("omen_session_ledger.json")
}

/// Returns `%APPDATA%\Omen\omen_temple_state.json`.
pub fn temple_state_path(paths: &AppPaths) -> PathBuf {
    paths.app_data_dir.join("omen_temple_state.json")
}

/// Returns `%APPDATA%\Omen\craft_stash.json`.
pub fn craft_stash_path(paths: &AppPaths) -> PathBuf {
    paths.app_data_dir.join("craft_stash.json")
}

/// Returns `%APPDATA%\Omen\lens-cache`, ensuring the directory exists.
pub fn lens_cache_dir(paths: &AppPaths) -> PathBuf {
    let dir = paths.app_data_dir.join("lens-cache");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn build_app_paths(resource_dir: PathBuf) -> AppPaths {
    let config_root = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    let app_data_dir = config_root.join("Omen");
    let legacy_data_dir = config_root.join("ARC Overdrive");
    let _ = std::fs::create_dir_all(&app_data_dir);
    migrate_legacy_app_data(&legacy_data_dir, &app_data_dir);

    let docs_dir = dirs::document_dir().unwrap_or_else(|| {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("C:\\"))
            .join("Documents")
    });
    let poe2_docs_dir = docs_dir.join("My Games").join("Path of Exile 2");
    let build_planner_dir = poe2_docs_dir.join("BuildPlanner");
    let ini_path = poe2_docs_dir.join("poe2_production_Config.ini");
    let overrides_path = resolve_overrides_path(&poe2_docs_dir);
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
            if !prev.character.class.is_empty() {
                fresh.character.class = prev.character.class;
            }
            if prev.character.level > 1 {
                fresh.character.level = prev.character.level.clamp(1, 100);
            }
            fresh.character.allocated_count = prev.character.allocated_count;
            fresh.character.allocated_node_ids = prev.character.allocated_node_ids;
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
            fresh.target_pob_import = prev.target_pob_import;
            fresh.pob_config = prev.pob_config;
            fresh.pob_calc = prev.pob_calc;
            fresh.custom_skills = prev.custom_skills;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrate_legacy_app_data_is_non_destructive_and_preserves_existing() {
        let root = std::env::temp_dir().join(format!(
            "omen_paths_migrate_test_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let legacy = root.join("ARC Overdrive");
        let new_dir = root.join("Omen");

        std::fs::create_dir_all(legacy.join("guides")).unwrap();
        std::fs::create_dir_all(legacy.join("pob2-runtime-user").join("bundle")).unwrap();
        std::fs::write(legacy.join("arc_companion_config.json"), r#"{"hudMode":"compact"}"#).unwrap();
        std::fs::write(legacy.join("arc_live_state.json"), r#"{"league":"Legacy"}"#).unwrap();
        std::fs::write(legacy.join("arc_session_ledger.json"), r#"{"runs":3}"#).unwrap();
        std::fs::write(legacy.join("guides").join("custom.guide.json"), r#"{"schemaVersion":1}"#).unwrap();
        std::fs::write(
            legacy.join("pob2-runtime-user").join("bundle").join("commit.txt"),
            "abc123",
        )
        .unwrap();

        // First migration copies everything cleanly without deleting legacy
        migrate_legacy_app_data(&legacy, &new_dir);
        assert_eq!(
            std::fs::read_to_string(new_dir.join("arc_companion_config.json")).unwrap(),
            r#"{"hudMode":"compact"}"#
        );
        assert_eq!(
            std::fs::read_to_string(new_dir.join("arc_live_state.json")).unwrap(),
            r#"{"league":"Legacy"}"#
        );
        assert_eq!(
            std::fs::read_to_string(new_dir.join("arc_session_ledger.json")).unwrap(),
            r#"{"runs":3}"#
        );
        assert_eq!(
            std::fs::read_to_string(new_dir.join("omen_session_ledger.json")).unwrap(),
            r#"{"runs":3}"#
        );
        assert_eq!(
            std::fs::read_to_string(new_dir.join("guides").join("custom.guide.json")).unwrap(),
            r#"{"schemaVersion":1}"#
        );
        assert_eq!(
            std::fs::read_to_string(
                new_dir.join("pob2-runtime-user").join("bundle").join("commit.txt")
            )
            .unwrap(),
            "abc123"
        );
        // Legacy folder remains untouched for safe rollback
        assert!(legacy.join("arc_companion_config.json").is_file());
        assert!(legacy.join("arc_live_state.json").is_file());
        assert!(legacy.join("pob2-runtime-user").join("bundle").join("commit.txt").is_file());

        // Subsequent migration MUST NOT overwrite newer files in Omen (including pob2-runtime-user)
        std::fs::write(new_dir.join("arc_companion_config.json"), r#"{"hudMode":"expanded"}"#).unwrap();
        std::fs::write(
            new_dir.join("pob2-runtime-user").join("bundle").join("commit.txt"),
            "def456",
        )
        .unwrap();
        std::fs::write(
            legacy.join("pob2-runtime-user").join("bundle").join("stale.txt"),
            "stale",
        )
        .unwrap();
        migrate_legacy_app_data(&legacy, &new_dir);
        assert_eq!(
            std::fs::read_to_string(new_dir.join("arc_companion_config.json")).unwrap(),
            r#"{"hudMode":"expanded"}"#
        );
        assert_eq!(
            std::fs::read_to_string(
                new_dir.join("pob2-runtime-user").join("bundle").join("commit.txt")
            )
            .unwrap(),
            "def456"
        );
        assert!(!new_dir.join("pob2-runtime-user").join("bundle").join("stale.txt").exists());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn resolve_overrides_path_preserves_legacy_filter_and_defaults_to_omen() {
        let root = std::env::temp_dir().join(format!(
            "omen_overrides_path_test_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&root).unwrap();

        // Fresh user -> Omen_Custom_Overrides.filter
        let fresh = resolve_overrides_path(&root);
        assert_eq!(fresh, root.join("Omen_Custom_Overrides.filter"));

        // Existing legacy filter -> preserved verbatim for active PoE 2 + Medal.tv hooks
        let legacy = root.join("ARC_Raiders_Custom_Overrides.filter");
        std::fs::write(&legacy, "# Medal-Safe\n").unwrap();
        let existing = resolve_overrides_path(&root);
        assert_eq!(existing, legacy);

        // Helper paths: guides_dir & ledger_path
        let app_paths = AppPaths {
            app_data_dir: root.join("Omen"),
            resource_dir: PathBuf::new(),
            poe2_docs_dir: root.clone(),
            build_planner_dir: root.join("BuildPlanner"),
            ini_path: root.join("poe2_production_Config.ini"),
            overrides_path: existing,
            config_path: root.join("Omen").join("arc_companion_config.json"),
            state_path: root.join("Omen").join("arc_live_state.json"),
        };
        let gdir = guides_dir(&app_paths);
        assert_eq!(gdir, root.join("Omen").join("guides"));
        assert!(gdir.is_dir());
        assert_eq!(
            ledger_path(&app_paths),
            root.join("Omen").join("omen_session_ledger.json")
        );
        assert_eq!(
            temple_state_path(&app_paths),
            root.join("Omen").join("omen_temple_state.json")
        );

        let _ = std::fs::remove_dir_all(&root);
    }
}
