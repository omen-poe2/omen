//! OneDrive-aware local Path of Building 2 (`*.xml` & `poe_api_response.json`) watcher.
//!
//! 100% GGG ToS-safe: read-only local filesystem probing with 250ms write-settle protection
//! against OneDrive sync locks and half-written files, plus strict validation that
//! `poe_api_response.json` contains a real single-character payload (`character.equipment`
//! & `character.passives`) rather than a character-list response (`{"characters":[]}`).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const DEFAULT_WRITE_SETTLE_MS: u64 = 250;
const MAX_WATCH_FILE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_XML_SCAN_DEPTH: usize = 2;
const STALE_INVALID_THRESHOLD_SECS: u64 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WatchedBuildKind {
    PobXml,
    PoeApiCharacterJson,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchedBuildEvent {
    pub path: PathBuf,
    pub file_name: String,
    pub kind: WatchedBuildKind,
    pub content: String,
    pub modified_at_utc: String,
    pub size_bytes: u64,
    pub detected_at_utc: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileFingerprint {
    mtime_nanos: u128,
    size: u64,
}

#[derive(Debug, Clone, Copy)]
struct PendingObservation {
    fingerprint: FileFingerprint,
    first_seen: Instant,
}

/// Validates that a `poe_api_response.json` payload contains a real GGG single-character
/// object with both `character.equipment` (array) and `character.passives` (object or array),
/// rejecting character-list payloads like `{"characters":[]}` and truncated JSON.
pub fn is_valid_poe_api_character_json(raw: &str) -> bool {
    let trimmed = raw.trim_start_matches('\u{feff}').trim();
    if !trimmed.starts_with('{') || !trimmed.ends_with('}') {
        return false;
    }
    let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
        return false;
    };
    let Some(obj) = val.as_object() else {
        return false;
    };
    // Explicitly reject character-list payloads written by PoB2's DownloadCharacterList()
    if obj.contains_key("characters") && !obj.contains_key("character") {
        return false;
    }
    let Some(character) = obj.get("character").and_then(|c| c.as_object()) else {
        return false;
    };
    let has_equipment = character
        .get("equipment")
        .map(|v| v.is_array())
        .unwrap_or(false);
    let has_passives = character
        .get("passives")
        .map(|v| v.is_object() || v.is_array())
        .unwrap_or(false);
    has_equipment && has_passives
}

/// Validates that an XML file is a complete (non-truncated) Path of Building 2 export
/// containing both `<PathOfBuilding2` and `</PathOfBuilding2>`.
pub fn is_complete_pob2_xml(raw: &str) -> bool {
    let mut trimmed = raw.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return false;
    }
    if let Some(rest) = trimmed.strip_prefix("<?xml") {
        if let Some(end_idx) = rest.find("?>") {
            trimmed = rest[end_idx + 2..].trim_start();
        }
    }
    (trimmed.starts_with("<PathOfBuilding2>") || trimmed.starts_with("<PathOfBuilding2 "))
        && trimmed.contains("</PathOfBuilding2>")
}

fn dedup_push(out: &mut Vec<PathBuf>, seen: &mut HashSet<String>, path: PathBuf) {
    let key = path.to_string_lossy().to_ascii_lowercase();
    if seen.insert(key) {
        out.push(path);
    }
}

fn candidate_build_dirs(custom_path: Option<&Path>, include_defaults: bool) -> Vec<PathBuf> {
    let mut dirs_out = Vec::new();
    let mut seen = HashSet::new();

    if let Some(cp) = custom_path {
        if cp.is_dir() {
            dedup_push(&mut dirs_out, &mut seen, cp.to_path_buf());
            let builds_sub = cp.join("Builds");
            if builds_sub.is_dir() {
                dedup_push(&mut dirs_out, &mut seen, builds_sub);
            }
        }
    }

    if !include_defaults {
        return dirs_out;
    }

    if let Some(doc_dir) = dirs::document_dir() {
        dedup_push(
            &mut dirs_out,
            &mut seen,
            doc_dir.join("Path of Building (PoE2)").join("Builds"),
        );
    }

    if let Some(home) = dirs::home_dir().or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from)) {
        dedup_push(
            &mut dirs_out,
            &mut seen,
            home.join("Documents")
                .join("Path of Building (PoE2)")
                .join("Builds"),
        );
        dedup_push(
            &mut dirs_out,
            &mut seen,
            home.join("OneDrive")
                .join("Documents")
                .join("Path of Building (PoE2)")
                .join("Builds"),
        );
    }

    for env_key in ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"] {
        if let Ok(od) = std::env::var(env_key) {
            if !od.trim().is_empty() {
                dedup_push(
                    &mut dirs_out,
                    &mut seen,
                    PathBuf::from(od)
                        .join("Documents")
                        .join("Path of Building (PoE2)")
                        .join("Builds"),
                );
            }
        }
    }

    if let Some(cfg_dir) = dirs::config_dir() {
        dedup_push(
            &mut dirs_out,
            &mut seen,
            cfg_dir
                .join("Path of Building Community (PoE2)")
                .join("Builds"),
        );
    }

    dirs_out
}

fn candidate_api_response_files(
    build_dirs: &[PathBuf],
    custom_path: Option<&Path>,
    include_defaults: bool,
) -> Vec<PathBuf> {
    let mut files_out = Vec::new();
    let mut seen = HashSet::new();

    if let Some(cp) = custom_path {
        if cp.is_file()
            && cp
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.eq_ignore_ascii_case("poe_api_response.json"))
                .unwrap_or(false)
        {
            dedup_push(&mut files_out, &mut seen, cp.to_path_buf());
        } else if cp.is_dir() {
            dedup_push(
                &mut files_out,
                &mut seen,
                cp.join("poe_api_response.json"),
            );
            if let Some(parent) = cp.parent() {
                dedup_push(
                    &mut files_out,
                    &mut seen,
                    parent.join("poe_api_response.json"),
                );
            }
        }
    }

    for bd in build_dirs {
        dedup_push(&mut files_out, &mut seen, bd.join("poe_api_response.json"));
        if let Some(parent) = bd.parent() {
            dedup_push(
                &mut files_out,
                &mut seen,
                parent.join("poe_api_response.json"),
            );
        }
    }

    if !include_defaults {
        return files_out;
    }

    if let Some(roaming) = dirs::config_dir() {
        dedup_push(
            &mut files_out,
            &mut seen,
            roaming
                .join("Path of Building Community (PoE2)")
                .join("poe_api_response.json"),
        );
        dedup_push(
            &mut files_out,
            &mut seen,
            roaming
                .join("Omen")
                .join("pob2-user")
                .join("poe_api_response.json"),
        );
        dedup_push(
            &mut files_out,
            &mut seen,
            roaming
                .join("ARC Overdrive")
                .join("pob2-user")
                .join("poe_api_response.json"),
        );
    }
    if let Some(local) = dirs::data_local_dir() {
        dedup_push(
            &mut files_out,
            &mut seen,
            local
                .join("Path of Building Community (PoE2)")
                .join("poe_api_response.json"),
        );
    }
    if let Ok(prog_data) = std::env::var("PROGRAMDATA") {
        if !prog_data.trim().is_empty() {
            dedup_push(
                &mut files_out,
                &mut seen,
                PathBuf::from(prog_data)
                    .join("Path of Building Community (PoE2)")
                    .join("poe_api_response.json"),
            );
        }
    }
    for pf in [
        "C:\\Program Files\\Path of Building Community (PoE2)",
        "C:\\Program Files (x86)\\Path of Building Community (PoE2)",
    ] {
        dedup_push(
            &mut files_out,
            &mut seen,
            PathBuf::from(pf).join("poe_api_response.json"),
        );
    }

    files_out
}

fn is_ignored_filename(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    name.starts_with('.')
        || name.starts_with('~')
        || lower.ends_with(".tmp")
        || lower.ends_with(".part")
        || lower.ends_with(".crdownload")
}

fn collect_xml_files_recursive(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_dir() {
            if depth < MAX_XML_SCAN_DEPTH {
                collect_xml_files_recursive(&p, depth + 1, out);
            }
        } else if ft.is_file() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if is_ignored_filename(&name) {
                continue;
            }
            if p.extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("xml"))
                .unwrap_or(false)
            {
                out.push(p);
            }
        }
    }
}

fn system_time_to_nanos(t: SystemTime) -> u128 {
    t.duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

fn read_fingerprint(path: &Path) -> Option<(FileFingerprint, SystemTime)> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let size = meta.len();
    if size == 0 || size > MAX_WATCH_FILE_BYTES {
        return None;
    }
    let modified = meta.modified().unwrap_or(UNIX_EPOCH);
    Some((
        FileFingerprint {
            mtime_nanos: system_time_to_nanos(modified),
            size,
        },
        modified,
    ))
}

fn collect_watch_targets(
    custom_path: Option<&Path>,
    include_defaults: bool,
) -> Vec<(PathBuf, WatchedBuildKind)> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    let mut push_target = |p: PathBuf, kind: WatchedBuildKind| {
        let key = p.to_string_lossy().to_ascii_lowercase();
        if seen.insert(key) {
            out.push((p, kind));
        }
    };

    if let Some(cp) = custom_path {
        if cp.is_file() {
            let name = cp
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            if name.eq_ignore_ascii_case("poe_api_response.json") {
                push_target(cp.to_path_buf(), WatchedBuildKind::PoeApiCharacterJson);
            } else if cp
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("xml"))
                .unwrap_or(false)
            {
                push_target(cp.to_path_buf(), WatchedBuildKind::PobXml);
            }
        }
    }

    let build_dirs = candidate_build_dirs(custom_path, include_defaults);
    for dir in &build_dirs {
        if dir.is_dir() {
            let mut xmls = Vec::new();
            collect_xml_files_recursive(dir, 0, &mut xmls);
            for xml in xmls {
                push_target(xml, WatchedBuildKind::PobXml);
            }
        }
    }

    let api_files = candidate_api_response_files(&build_dirs, custom_path, include_defaults);
    for af in api_files {
        if af.is_file() {
            push_target(af, WatchedBuildKind::PoeApiCharacterJson);
        }
    }

    out
}

/// Stateful watcher for local PoB2 XML builds and `poe_api_response.json` files.
pub struct PobWatcherState {
    committed: HashMap<PathBuf, FileFingerprint>,
    pending: HashMap<PathBuf, PendingObservation>,
    settle_duration: Duration,
    probe_default_dirs: bool,
}

impl Default for PobWatcherState {
    fn default() -> Self {
        Self::new()
    }
}

impl PobWatcherState {
    /// Creates a new watcher probing default Windows/OneDrive PoB2 directories plus any custom path.
    pub fn new() -> Self {
        Self {
            committed: HashMap::new(),
            pending: HashMap::new(),
            settle_duration: Duration::from_millis(DEFAULT_WRITE_SETTLE_MS),
            probe_default_dirs: true,
        }
    }

    /// Creates a watcher restricted strictly to the caller-provided `custom_path`
    /// (useful for isolated tests or custom-folder-only mode).
    pub fn new_custom_only() -> Self {
        Self {
            committed: HashMap::new(),
            pending: HashMap::new(),
            settle_duration: Duration::from_millis(DEFAULT_WRITE_SETTLE_MS),
            probe_default_dirs: false,
        }
    }

    pub fn with_settle_duration(mut self, settle_duration: Duration) -> Self {
        self.settle_duration = settle_duration;
        self
    }

    pub fn reset(&mut self) {
        self.committed.clear();
        self.pending.clear();
    }

    /// Removes `path` from committed and pending tracking so callers can rollback if an import fails.
    pub fn unmark_path(&mut self, path: &Path) {
        if self.committed.remove(path).is_none() {
            let target = path.to_string_lossy().to_ascii_lowercase();
            self.committed
                .retain(|k, _| k.to_string_lossy().to_ascii_lowercase() != target);
        }
        if self.pending.remove(path).is_none() {
            let target = path.to_string_lossy().to_ascii_lowercase();
            self.pending
                .retain(|k, _| k.to_string_lossy().to_ascii_lowercase() != target);
        }
    }

    /// Probes default Windows + OneDrive PoB2 build directories and `poe_api_response.json` paths.
    pub fn discover_pob_paths() -> Value {
        Self::discover_pob_paths_with_custom(None)
    }

    /// Probes default Windows + OneDrive PoB2 build directories, optional `custom_path`,
    /// and `poe_api_response.json` locations, returning a structured JSON report.
    pub fn discover_pob_paths_with_custom(custom_path: Option<&Path>) -> Value {
        let probed_dirs = candidate_build_dirs(custom_path, true);
        let existing_dirs: Vec<PathBuf> = probed_dirs
            .iter()
            .filter(|d| d.is_dir())
            .cloned()
            .collect();

        let probed_api_files = candidate_api_response_files(&probed_dirs, custom_path, true);
        let existing_api_files: Vec<PathBuf> = probed_api_files
            .iter()
            .filter(|f| f.is_file())
            .cloned()
            .collect();

        let mut xml_files = Vec::new();
        for dir in &existing_dirs {
            collect_xml_files_recursive(dir, 0, &mut xml_files);
        }

        let mut latest_xml: Option<(SystemTime, PathBuf)> = None;
        for xf in &xml_files {
            if let Ok(meta) = std::fs::metadata(xf) {
                let mt = meta.modified().unwrap_or(UNIX_EPOCH);
                if latest_xml.as_ref().map(|(t, _)| mt > *t).unwrap_or(true) {
                    latest_xml = Some((mt, xf.clone()));
                }
            }
        }

        let mut latest_valid_api: Option<(SystemTime, PathBuf)> = None;
        for af in &existing_api_files {
            if let Ok(content) = std::fs::read_to_string(af) {
                if is_valid_poe_api_character_json(&content) {
                    let mt = std::fs::metadata(af)
                        .and_then(|m| m.modified())
                        .unwrap_or(UNIX_EPOCH);
                    if latest_valid_api
                        .as_ref()
                        .map(|(t, _)| mt > *t)
                        .unwrap_or(true)
                    {
                        latest_valid_api = Some((mt, af.clone()));
                    }
                }
            }
        }

        let onedrive_detected = existing_dirs
            .iter()
            .any(|p| p.to_string_lossy().to_ascii_lowercase().contains("onedrive"));

        json!({
            "ok": true,
            "buildDirs": existing_dirs.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>(),
            "probedBuildDirs": probed_dirs.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>(),
            "apiResponseFiles": existing_api_files.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>(),
            "probedApiResponseFiles": probed_api_files.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>(),
            "xmlBuildCount": xml_files.len(),
            "latestXmlBuild": latest_xml.map(|(_, p)| p.to_string_lossy().into_owned()),
            "latestValidApiJson": latest_valid_api.map(|(_, p)| p.to_string_lossy().into_owned()),
            "oneDriveDetected": onedrive_detected,
        })
    }

    /// Lists up to 50 discovered local PoB2 `*.xml` builds sorted newest-first for UI quick-pick.
    pub fn list_local_builds(custom_path: Option<&Path>) -> Value {
        let probed_dirs = candidate_build_dirs(custom_path, true);
        let mut xmls = Vec::new();
        for dir in probed_dirs.iter().filter(|d| d.is_dir()) {
            collect_xml_files_recursive(dir, 0, &mut xmls);
        }

        let mut seen = HashSet::new();
        let mut records: Vec<(SystemTime, Value)> = Vec::new();
        for p in xmls {
            let key = p.to_string_lossy().to_ascii_lowercase();
            if !seen.insert(key) {
                continue;
            }
            let Ok(meta) = std::fs::metadata(&p) else {
                continue;
            };
            let mt = meta.modified().unwrap_or(UNIX_EPOCH);
            let name = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Unnamed")
                .to_string();
            records.push((
                mt,
                json!({
                    "name": name,
                    "path": p.to_string_lossy().into_owned(),
                    "sizeBytes": meta.len(),
                    "modifiedAtUtc": DateTime::<Utc>::from(mt).to_rfc3339(),
                }),
            ));
        }

        records.sort_by(|a, b| b.0.cmp(&a.0));
        records.truncate(50);

        json!({
            "ok": true,
            "builds": records.into_iter().map(|(_, v)| v).collect::<Vec<_>>()
        })
    }

    /// Records the current fingerprints of all existing files so subsequent calls to
    /// `poll_changed_file` only emit files created or modified AFTER initialization.
    pub fn seed_existing(&mut self, custom_path: Option<&Path>) {
        let targets = collect_watch_targets(custom_path, self.probe_default_dirs);
        for (path, _) in targets {
            if let Some((fp, _)) = read_fingerprint(&path) {
                self.committed.insert(path, fp);
            }
        }
        self.pending.clear();
    }

    /// Polls all watched `*.xml` builds and `poe_api_response.json` files for new or modified
    /// content. Enforces a 250ms write-settle check (protecting against OneDrive locks and
    /// partial writes) and validates XML completeness / GGG character JSON shape before emitting.
    pub fn poll_changed_file(&mut self, custom_path: Option<&Path>) -> Option<WatchedBuildEvent> {
        let targets = collect_watch_targets(custom_path, self.probe_default_dirs);
        let now_sys = SystemTime::now();
        let now_inst = Instant::now();

        // Collect all candidates that differ from their committed fingerprint, newest first
        let mut candidates: Vec<(PathBuf, WatchedBuildKind, FileFingerprint, SystemTime)> =
            Vec::new();
        for (path, kind) in targets {
            let Some((fp, mtime)) = read_fingerprint(&path) else {
                continue;
            };
            if self.committed.get(&path) == Some(&fp) {
                self.pending.remove(&path);
                continue;
            }
            candidates.push((path, kind, fp, mtime));
        }

        candidates.sort_by(|a, b| b.3.cmp(&a.3));

        for (path, kind, fp, mtime) in candidates {
            let disk_age = now_sys.duration_since(mtime).ok();
            let settled_on_disk = disk_age
                .map(|age| age >= self.settle_duration)
                .unwrap_or(false);

            if !settled_on_disk {
                match self.pending.get(&path).copied() {
                    Some(obs) if obs.fingerprint == fp => {
                        if obs.first_seen.elapsed() < self.settle_duration {
                            continue;
                        }
                    }
                    _ => {
                        self.pending.insert(
                            path,
                            PendingObservation {
                                fingerprint: fp,
                                first_seen: now_inst,
                            },
                        );
                        continue;
                    }
                }
            }

            // Read file (transient OneDrive/PoB2 locks leave it pending for the next poll)
            let Ok(content) = std::fs::read_to_string(&path) else {
                self.pending.insert(
                    path,
                    PendingObservation {
                        fingerprint: fp,
                        first_seen: now_inst,
                    },
                );
                continue;
            };

            match kind {
                WatchedBuildKind::PoeApiCharacterJson => {
                    if is_valid_poe_api_character_json(&content) {
                        self.pending.remove(&path);
                        self.committed.insert(path.clone(), fp);
                        let file_name = path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("poe_api_response.json")
                            .to_string();
                        return Some(WatchedBuildEvent {
                            path,
                            file_name,
                            kind,
                            content,
                            modified_at_utc: DateTime::<Utc>::from(mtime).to_rfc3339(),
                            size_bytes: fp.size,
                            detected_at_utc: Utc::now().to_rfc3339(),
                        });
                    } else {
                        // If valid JSON (like `{"characters":[]}` list response) or stale invalid file,
                        // commit fingerprint so we don't re-read endlessly until overwritten.
                        let is_complete_json =
                            serde_json::from_str::<Value>(content.trim_start_matches('\u{feff}'))
                                .is_ok();
                        let is_stale = disk_age
                            .map(|age| age >= Duration::from_secs(STALE_INVALID_THRESHOLD_SECS))
                            .unwrap_or(false);
                        if is_complete_json || is_stale {
                            self.pending.remove(&path);
                            self.committed.insert(path, fp);
                        }
                    }
                }
                WatchedBuildKind::PobXml => {
                    if is_complete_pob2_xml(&content) {
                        self.pending.remove(&path);
                        self.committed.insert(path.clone(), fp);
                        let file_name = path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("build.xml")
                            .to_string();
                        return Some(WatchedBuildEvent {
                            path,
                            file_name,
                            kind,
                            content,
                            modified_at_utc: DateTime::<Utc>::from(mtime).to_rfc3339(),
                            size_bytes: fp.size,
                            detected_at_utc: Utc::now().to_rfc3339(),
                        });
                    } else {
                        let is_stale = disk_age
                            .map(|age| age >= Duration::from_secs(STALE_INVALID_THRESHOLD_SECS))
                            .unwrap_or(false);
                        if is_stale {
                            self.pending.remove(&path);
                            self.committed.insert(path, fp);
                        }
                    }
                }
            }
        }

        None
    }
}

/// Top-level convenience wrapper matching `PobWatcherState::discover_pob_paths()`.
pub fn discover_pob_paths() -> Value {
    PobWatcherState::discover_pob_paths()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    fn make_temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "arc-overdrive-pob-watcher-{}-{}",
            tag,
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn validates_poe_api_response_character_vs_characters_list() {
        let valid = r#"{
            "character": {
                "name": "ArcRhoa",
                "class": "Gemling Legionnaire",
                "level": 90,
                "equipment": [{"baseType": "Intricate Crossbow"}],
                "passives": {"hashes": [1001, 1002]}
            }
        }"#;
        assert!(is_valid_poe_api_character_json(valid));

        // Character list responses must be rejected!
        assert!(!is_valid_poe_api_character_json(r#"{"characters":[]}"#));
        assert!(!is_valid_poe_api_character_json(
            r#"{"characters":[{"name":"ArcRhoa","level":90}]}"#
        ));

        // Missing equipment or passives must be rejected!
        assert!(!is_valid_poe_api_character_json(
            r#"{"character":{"name":"ArcRhoa","equipment":[]}}"#
        ));
        assert!(!is_valid_poe_api_character_json(
            r#"{"character":{"name":"ArcRhoa","passives":{}}}"#
        ));

        // Truncated JSON must be rejected!
        assert!(!is_valid_poe_api_character_json(
            r#"{"character":{"equipment":[],"passiv"#
        ));
    }

    #[test]
    fn enforces_250ms_write_settle_and_detects_xml_builds() {
        let tmp = make_temp_dir("xml-settle");
        let xml_path = tmp.join("Gemling_AutoLevel.xml");

        let mut watcher = PobWatcherState::new_custom_only();
        watcher.seed_existing(Some(&tmp));

        let xml_content = r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2>
    <Build level="72" className="Mercenary" ascendClassName="Gemling Legionnaire" />
    <Tree activeSpec="1"><Spec title="Act 6" nodes="100,200,300" /></Tree>
</PathOfBuilding2>"#;
        std::fs::write(&xml_path, xml_content).expect("write xml");

        // Immediately after write (< 250ms), write-settle guard must hold off
        assert!(
            watcher.poll_changed_file(Some(&tmp)).is_none(),
            "Must NOT read freshly written file before 250ms settle window"
        );

        // Wait past the 250ms write-settle window
        thread::sleep(Duration::from_millis(280));

        let ev = watcher
            .poll_changed_file(Some(&tmp))
            .expect("Expected WatchedBuildEvent after 250ms settle");
        assert_eq!(ev.kind, WatchedBuildKind::PobXml);
        assert_eq!(ev.file_name, "Gemling_AutoLevel.xml");
        assert!(ev.content.contains("<PathOfBuilding2>"));

        // Polling again without edits must return None
        assert!(watcher.poll_changed_file(Some(&tmp)).is_none());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ignores_characters_list_then_emits_real_character_api_json() {
        let tmp = make_temp_dir("api-json");
        let api_path = tmp.join("poe_api_response.json");

        let mut watcher = PobWatcherState::new_custom_only()
            .with_settle_duration(Duration::from_millis(60));

        // Step 1: PoB2 first writes {"characters":[]} -> must be ignored!
        std::fs::write(&api_path, r#"{"characters":[]}"#).expect("write list json");
        thread::sleep(Duration::from_millis(90));
        assert!(
            watcher.poll_changed_file(Some(&tmp)).is_none(),
            "Must ignore characters list payload in poe_api_response.json"
        );

        // Step 2: PoB2 overwrites with real character payload -> must emit!
        let char_json = r#"{"character":{"name":"ArcGemling","level":85,"equipment":[{"id":"xbow1"}],"passives":{"hashes":[42,99]}}}"#;
        std::fs::write(&api_path, char_json).expect("write character json");
        thread::sleep(Duration::from_millis(90));

        let ev = watcher
            .poll_changed_file(Some(&tmp))
            .expect("Expected PoeApiCharacterJson event");
        assert_eq!(ev.kind, WatchedBuildKind::PoeApiCharacterJson);
        assert_eq!(ev.file_name, "poe_api_response.json");
        assert!(ev.content.contains("ArcGemling"));

        // No duplicate fire
        assert!(watcher.poll_changed_file(Some(&tmp)).is_none());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ignores_truncated_xml_and_discovers_custom_paths() {
        let tmp = make_temp_dir("discover");
        let sub = tmp.join("Mercenary");
        std::fs::create_dir_all(&sub).expect("create sub");

        // Half-written XML must never emit
        let partial = sub.join("half_written.xml");
        std::fs::write(&partial, "<PathOfBuilding2><Build level=\"50\"").expect("write partial");

        let mut watcher = PobWatcherState::new_custom_only()
            .with_settle_duration(Duration::from_millis(40));
        thread::sleep(Duration::from_millis(70));
        assert!(watcher.poll_changed_file(Some(&tmp)).is_none());

        // Discovery includes our custom directory and counts XML files
        let disc = PobWatcherState::discover_pob_paths_with_custom(Some(&tmp));
        assert_eq!(disc["ok"], true);
        let build_dirs = disc["buildDirs"].as_array().expect("buildDirs array");
        assert!(build_dirs
            .iter()
            .any(|v| v.as_str().unwrap_or("").eq_ignore_ascii_case(&tmp.to_string_lossy())));
        assert!(disc["xmlBuildCount"].as_u64().unwrap_or(0) >= 1);

        // Omen pob2-user path must be probed BEFORE legacy ARC Overdrive fallback
        if let Some(probed) = disc["probedApiResponseFiles"].as_array() {
            let omen_idx = probed.iter().position(|v| {
                let s = v.as_str().unwrap_or("").to_ascii_lowercase();
                s.contains("omen") && s.contains("pob2-user")
            });
            let arc_idx = probed.iter().position(|v| {
                let s = v.as_str().unwrap_or("").to_ascii_lowercase();
                s.contains("arc overdrive") && s.contains("pob2-user")
            });
            if let (Some(oi), Some(ai)) = (omen_idx, arc_idx) {
                assert!(oi < ai, "Omen pob2-user must precede legacy ARC Overdrive path");
            }
        }

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
