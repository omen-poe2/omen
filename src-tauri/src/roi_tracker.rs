//! Zero-Scrape, 100% GGG ToS-Safe Map-Run Profit & ROI Tracker.
//!
//! Tracks endgame map runs strictly from read-only `Client.txt` instance transitions and explicit
//! user-initiated drop intake (`Ctrl+D` "+ Log Drop", Quick Chips, or manual `Ctrl+C` dump-tab
//! batch staging).
//!
//! ZERO memory reading, ZERO OCR/screen capture, ZERO `POESESSID` cookie usage.

use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Auto-correlation window (90s) between inspecting a Waystone in Hideout and entering a Map.
pub const WAYSTONE_CORRELATION_WINDOW_MS: i64 = 90_000;

/// Hideout post-run drop attachment window (10 min): drops logged shortly after portaling out
/// attach cleanly to the just-completed map run.
pub const HIDEOUT_DROP_ATTACH_WINDOW_MS: i64 = 600_000;

/// Maximum runs returned in `SessionSummary.recent_runs` (newest first).
pub const MAX_RECENT_RUNS_SUMMARY: usize = 50;

/// Maximum runs retained on disk in `SessionLedger.runs`.
pub const MAX_STORED_RUNS: usize = 500;

fn default_schema_version() -> u32 {
    1
}

#[inline]
fn clean_nonneg(v: f64) -> f64 {
    if v.is_finite() && v >= 0.0 {
        v
    } else {
        0.0
    }
}

#[inline]
fn round1(v: f64) -> f64 {
    if v.is_finite() {
        (v * 10.0).round() / 10.0
    } else {
        0.0
    }
}

#[inline]
fn round2(v: f64) -> f64 {
    if v.is_finite() {
        (v * 100.0).round() / 100.0
    } else {
        0.0
    }
}

#[inline]
fn round4(v: f64) -> f64 {
    if v.is_finite() {
        (v * 10000.0).round() / 10000.0
    } else {
        0.0
    }
}

/// Returns `true` when `(zone, area_code)` is the PoE 2 `1.0.1` Level 65 Vaal Ruins Temple Console Hub
/// (NOT a paid Waystone map).
pub fn is_vaal_temple_hub(zone: &str, area_code: &str) -> bool {
    let code_lo = area_code.trim().to_ascii_lowercase();
    let zl = zone.trim().to_ascii_lowercase();
    code_lo.contains("incursionhub") || zl == "vaal ruins" || zl.contains("vaal ruins")
}

/// Returns `true` when `(zone, area_code)` is an active Atziri's Vaal Temple run
/// (costs 6 Energised Crystals, 0 Waystone cost; NOT a paid Waystone map).
pub fn is_vaal_temple_run(zone: &str, area_code: &str) -> bool {
    if is_vaal_temple_hub(zone, area_code) {
        return false;
    }
    let code_lo = area_code.trim().to_ascii_lowercase();
    let zl = zone.trim().to_ascii_lowercase();
    code_lo.contains("incursiontemple")
        || zl.contains("atziri's temple")
        || zl.contains("atziris temple")
        || zl.contains("lost temple")
        || zl.contains("temple of atziri")
}

/// Returns `true` when `(zone, area_code)` is a PoE 2 Act 1-6 / Cruel campaign zone, town hub,
/// hideout, Vaal Temple hub/run, or Ascendancy Trial area (so non-Waystone zones at `area_level >= 65`
/// are never billed as paid endgame Waystone maps).
pub fn is_campaign_or_non_map_zone(zone: &str, area_code: &str) -> bool {
    if is_vaal_temple_hub(zone, area_code) || is_vaal_temple_run(zone, area_code) {
        return true;
    }

    let code_up = area_code.trim().to_ascii_uppercase();
    if code_up.starts_with("G1_")
        || code_up.starts_with("G2_")
        || code_up.starts_with("G3_")
        || code_up.starts_with("G4_")
        || code_up.starts_with("G5_")
        || code_up.starts_with("G6_")
        || code_up.starts_with("C1_")
        || code_up.starts_with("C2_")
        || code_up.starts_with("C3_")
        || code_up.ends_with("_TOWN")
        || code_up.contains("HIDEOUT")
        || code_up.contains("MAPLEAGUEPORTAL")
        || code_up.contains("INCURSIONHUB")
        || code_up.contains("INCURSIONTEMPLE")
        || code_up.contains("SANCTUM")
        || code_up.contains("ULTIMATUM")
        || code_up.contains("TRIAL")
    {
        return true;
    }

    let zl = zone.trim().to_ascii_lowercase();
    zl.contains("encampment")
        || zl.contains("caravan")
        || zl.contains("hideout")
        || zl.contains("refuge")
        || zl == "kingsmarch"
        || zl == "the hideaway"
        || zl.contains("all that remains")
        || zl == "the realmgate"
        || zl.contains("realmgate")
        || zl.contains("vaal ruins")
        || zl.contains("atziri's temple")
        || zl.contains("lost temple")
        || zl.contains("trial of the sekhemas")
        || zl.contains("trial of chaos")
        || zl.contains("temple of chaos")
        || zl.contains("altar of ascendancy")
}

/// Future-ready stash diff snapshot source trait.
///
/// # Strict GGG ToS Guarantee
/// - **NEVER** use `POESESSID` cookies or browser session scraping.
/// - **NEVER** use OCR, screen scraping, pixel capture, or process memory reading.
/// - Only implement this trait with official GGG OAuth if/when GGG ships a PoE 2
///   `account:stashes` OAuth scope.
pub trait LootSnapshotSource: Send + Sync {
    fn source_id(&self) -> &'static str;
    fn is_available(&self) -> bool;
    fn capture_snapshot(&self) -> Result<Vec<LootDropRecord>, String>;
}

/// Disabled placeholder adapter documenting why automated stash polling is intentionally inactive
/// until GGG officially launches a PoE 2 `account:stashes` OAuth endpoint.
#[derive(Debug, Default, Clone, Copy)]
pub struct DisabledOAuthStashSource;

impl LootSnapshotSource for DisabledOAuthStashSource {
    fn source_id(&self) -> &'static str {
        "oauth_stash_poe2_unavailable"
    }

    fn is_available(&self) -> bool {
        false
    }

    fn capture_snapshot(&self) -> Result<Vec<LootDropRecord>, String> {
        Err(
            "GGG official OAuth `account:stashes` is currently PoE 1 only; use explicit Ctrl+D / Quick Chip / manual Ctrl+C drop logging (zero POESESSID / zero OCR)."
                .to_string(),
        )
    }
}

/// Single logged loot drop attached to either a specific map run or session-level loose drops.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LootDropRecord {
    pub id: u64,
    pub item_name: String,
    pub qty: u32,
    pub unit_ex: f64,
    pub total_ex: f64,
    /// Category slug: `"currency"` | `"rune"` | `"soul_core"` | `"omen"` | `"unique"` | `"fragment"` | `"other"`.
    pub category: String,
    /// Intake origin: `"ctrl_d"` | `"quick_chip"` | `"dump_batch"` | `"manual"`.
    pub source: String,
    pub logged_at_ms: i64,
    pub run_id: Option<u64>,
}

/// Pending Waystone inspected via `Ctrl+D` in Hideout, ready for 90-second auto-correlation.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingWaystoneInspect {
    pub name: String,
    pub tier: u8,
    pub cost_ex: f64,
    pub mods_summary: String,
    pub inspected_at_ms: i64,
}

/// One endgame map instance run with investment cost, logged drops, and net ROI.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapRunEntry {
    pub id: u64,
    pub zone: String,
    pub area_code: String,
    pub area_level: Option<i32>,
    pub tile_hash: String,
    pub is_endgame_map: bool,
    pub waystone_tier: Option<u8>,
    pub waystone_name: Option<String>,
    pub mods_summary: String,
    pub started_at_ms: i64,
    pub ended_at_ms: Option<i64>,
    pub duration_sec: i64,
    pub deaths: i32,
    pub cost_ex: f64,
    pub loot_ex: f64,
    pub net_ex: f64,
    #[serde(default)]
    pub drops: Vec<LootDropRecord>,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub resumed_at_ms: Option<i64>,
}

impl MapRunEntry {
    fn recalculate_totals(&mut self) {
        let sum: f64 = self.drops.iter().map(|d| clean_nonneg(d.total_ex)).sum();
        self.loot_ex = round2(sum);
        self.cost_ex = round2(clean_nonneg(self.cost_ex));
        self.net_ex = round2(self.loot_ex - self.cost_ex);
    }
}

/// Temporary staging entry for Path C (opt-in manual `Ctrl+C` dump-tab clipboard stack pricing).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DumpStageEntry {
    /// Deduplication key so hovering/copying the same stack twice does not double-count.
    pub key: String,
    pub item_name: String,
    pub qty: u32,
    pub unit_ex: f64,
    pub total_ex: f64,
    pub category: String,
    pub copied_at_ms: i64,
}

/// Aggregated session ROI metrics returned by `GET /api/roi/session`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummary {
    pub session_started_at_ms: i64,
    pub total_maps: usize,
    pub active_run_id: Option<u64>,
    pub total_duration_sec: i64,
    pub active_map_time_sec: i64,
    pub town_time_sec: i64,
    pub town_time_pct: f64,
    pub maps_per_hour: f64,
    pub total_cost_ex: f64,
    pub total_loot_ex: f64,
    pub net_profit_ex: f64,
    pub net_profit_div: f64,
    pub ex_per_hour: f64,
    pub div_per_hour: f64,
    pub avg_clear_sec: f64,
    pub total_deaths: i32,
    pub divine_price: f64,
    pub loose_drops_ex: f64,
    pub loose_drops: Vec<LootDropRecord>,
    pub recent_runs: Vec<MapRunEntry>,
    pub pending_waystone: Option<PendingWaystoneInspect>,
    pub dump_stage: Vec<DumpStageEntry>,
    pub dump_stage_total_ex: f64,
}

/// Persistent session profit/ROI ledger stored independently of `arc_live_state.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionLedger {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub session_started_at_ms: i64,
    pub next_run_id: u64,
    pub next_drop_id: u64,
    pub active_run_id: Option<u64>,
    pub pending_waystone: Option<PendingWaystoneInspect>,
    #[serde(default)]
    pub runs: Vec<MapRunEntry>,
    #[serde(default)]
    pub loose_drops: Vec<LootDropRecord>,
    #[serde(default)]
    pub dump_stage: Vec<DumpStageEntry>,
}

impl Default for SessionLedger {
    fn default() -> Self {
        Self::new(Utc::now().timestamp_millis())
    }
}

impl SessionLedger {
    pub fn new(now_ms: i64) -> Self {
        Self {
            schema_version: default_schema_version(),
            session_started_at_ms: now_ms,
            next_run_id: 1,
            next_drop_id: 1,
            active_run_id: None,
            pending_waystone: None,
            runs: Vec::new(),
            loose_drops: Vec::new(),
            dump_stage: Vec::new(),
        }
    }

    /// Load ledger from `path`, falling back non-destructively to legacy `arc_session_ledger.json`
    /// if `omen_session_ledger.json` does not exist yet (preserving v6.0.0 upgrades!).
    pub fn load(path: &Path) -> Self {
        let mut candidates: Vec<PathBuf> = vec![path.to_path_buf()];

        if let Some(parent) = path.parent() {
            let legacy_sibling = parent.join("arc_session_ledger.json");
            if legacy_sibling != path {
                candidates.push(legacy_sibling);
            }
            if let Some(roaming) = parent.parent() {
                candidates.push(roaming.join("ARC Overdrive").join("arc_session_ledger.json"));
                candidates.push(roaming.join("ARC_Overdrive").join("arc_session_ledger.json"));
            }
        }

        for cand in candidates {
            if cand.is_file() {
                if let Ok(raw) = fs::read_to_string(&cand) {
                    if let Ok(mut ledger) = serde_json::from_str::<SessionLedger>(&raw) {
                        ledger.repair_invariants();
                        return ledger;
                    }
                }
            }
        }

        Self::default()
    }

    /// Persist ledger to `path` safely (creating parent directories as needed).
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create ledger dir {:?}: {}", parent, e))?;
            }
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed to serialize session ledger: {}", e))?;

        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, &json).is_ok() {
            if fs::rename(&tmp, path).is_ok() {
                return Ok(());
            }
            let _ = fs::remove_file(&tmp);
        }
        fs::write(path, json).map_err(|e| format!("Failed to write ledger {:?}: {}", path, e))
    }

    fn repair_invariants(&mut self) {
        let mut max_run = 0u64;
        let mut max_drop = 0u64;
        for run in &mut self.runs {
            max_run = max_run.max(run.id);
            for d in &run.drops {
                max_drop = max_drop.max(d.id);
            }
            if run.active {
                run.active = false;
                run.resumed_at_ms = None;
            }
            run.recalculate_totals();
        }
        for d in &self.loose_drops {
            max_drop = max_drop.max(d.id);
        }
        if self.next_run_id <= max_run {
            self.next_run_id = max_run + 1;
        }
        if self.next_drop_id <= max_drop {
            self.next_drop_id = max_drop + 1;
        }
        // Any previously active run cannot still be live across an app restart;
        // finalizing it stops offline hours from inflating map duration.
        self.active_run_id = None;
    }

    /// Record a Waystone inspected via `Ctrl+D` in Hideout for automatic 90s correlation on map entry.
    pub fn record_waystone_inspect(
        &mut self,
        name: impl Into<String>,
        tier: u8,
        cost_ex: f64,
        mods_summary: impl Into<String>,
        now_ms: i64,
    ) {
        self.pending_waystone = Some(PendingWaystoneInspect {
            name: name.into(),
            tier,
            cost_ex: round2(clean_nonneg(cost_ex)),
            mods_summary: mods_summary.into(),
            inspected_at_ms: now_ms,
        });
    }

    /// Called when `Client.txt` reports entering a map/combat area.
    ///
    /// - Resumes an existing run without double-charging if `tile_hash` + `zone` match (portal return).
    /// - Auto-correlates `pending_waystone` when inspected within 90s.
    /// - Otherwise applies `default_cost_ex` and derives Waystone tier from `area_level - 64` when `>= 65`.
    pub fn on_map_entered(
        &mut self,
        zone: &str,
        area_code: &str,
        area_level: Option<i32>,
        tile_hash: &str,
        default_cost_ex: f64,
        now_ms: i64,
    ) -> &MapRunEntry {
        if self.runs.is_empty() && self.loose_drops.is_empty() {
            self.session_started_at_ms = now_ms;
        }

        // Check if re-entering the same map instance (e.g. after Hideout loot dump)
        if !tile_hash.is_empty() {
            if let Some(idx) = self
                .runs
                .iter()
                .rposition(|r| r.tile_hash == tile_hash && r.zone.eq_ignore_ascii_case(zone))
            {
                let resume_id = self.runs[idx].id;
                for (i, r) in self.runs.iter_mut().enumerate() {
                    if i == idx {
                        let was_active = r.active;
                        r.active = true;
                        r.ended_at_ms = None;
                        if !was_active || r.resumed_at_ms.is_none() {
                            r.resumed_at_ms = Some(now_ms);
                        }
                    } else if r.active {
                        let seg = r
                            .resumed_at_ms
                            .map(|res| ((now_ms - res) / 1000).max(0))
                            .unwrap_or_else(|| {
                                if r.duration_sec == 0 {
                                    ((now_ms - r.started_at_ms) / 1000).max(0)
                                } else {
                                    0
                                }
                            });
                        r.duration_sec = r.duration_sec.max(0) + seg;
                        r.active = false;
                        r.resumed_at_ms = None;
                        if r.ended_at_ms.is_none() {
                            r.ended_at_ms = Some(now_ms);
                        }
                    }
                }
                self.active_run_id = Some(resume_id);
                return &self.runs[idx];
            }
        }

        // Close any previously active run and accumulate its elapsed map time cleanly
        for r in &mut self.runs {
            if r.active {
                let seg = r
                    .resumed_at_ms
                    .map(|res| ((now_ms - res) / 1000).max(0))
                    .unwrap_or_else(|| {
                        if r.duration_sec == 0 {
                            ((now_ms - r.started_at_ms) / 1000).max(0)
                        } else {
                            0
                        }
                    });
                r.duration_sec = r.duration_sec.max(0) + seg;
                r.active = false;
                r.resumed_at_ms = None;
                if r.ended_at_ms.is_none() {
                    r.ended_at_ms = Some(now_ms);
                }
            }
        }

        let in_campaign_zone = is_campaign_or_non_map_zone(zone, area_code);
        let code_lo = area_code.trim().to_ascii_lowercase();
        let is_map_area_code = !in_campaign_zone
            && !code_lo.contains("hideout")
            && !code_lo.contains("mapleagueportal")
            && (code_lo.starts_with("map")
                || code_lo.starts_with("endgame")
                || code_lo.starts_with("tower")
                || code_lo.starts_with("citadel")
                || code_lo.starts_with("breach")
                || code_lo.starts_with("simulacrum"));

        let safe_default_cost = round2(clean_nonneg(default_cost_ex));
        let derived_tier = area_level.and_then(|al| {
            if !in_campaign_zone && al >= 65 {
                Some((al - 64).clamp(1, 16) as u8)
            } else {
                None
            }
        });

        let pending_valid = self
            .pending_waystone
            .as_ref()
            .map(|pw| {
                now_ms >= pw.inspected_at_ms
                    && (now_ms - pw.inspected_at_ms) <= WAYSTONE_CORRELATION_WINDOW_MS
            })
            .unwrap_or(false);

        let is_endgame_map = (pending_valid && !in_campaign_zone)
            || is_map_area_code
            || (!in_campaign_zone && area_level.unwrap_or(0) >= 65);

        let (waystone_tier, waystone_name, mods_summary, cost_ex) = if pending_valid && !in_campaign_zone {
            let pw = self.pending_waystone.take().unwrap();
            let tier = if pw.tier > 0 {
                Some(pw.tier)
            } else {
                derived_tier
            };
            let cost = if pw.cost_ex > 0.0 {
                pw.cost_ex
            } else {
                safe_default_cost
            };
            (tier, Some(pw.name), pw.mods_summary, cost)
        } else {
            // Drop expired pending inspection so it never attaches stale data later
            if let Some(ref pw) = self.pending_waystone {
                if now_ms - pw.inspected_at_ms > WAYSTONE_CORRELATION_WINDOW_MS {
                    self.pending_waystone = None;
                }
            }
            let cost = if is_endgame_map {
                safe_default_cost
            } else {
                0.0
            };
            (derived_tier, None, String::new(), cost)
        };

        let id = self.next_run_id;
        self.next_run_id += 1;

        let entry = MapRunEntry {
            id,
            zone: zone.to_string(),
            area_code: area_code.to_string(),
            area_level,
            tile_hash: tile_hash.to_string(),
            is_endgame_map,
            waystone_tier,
            waystone_name,
            mods_summary,
            started_at_ms: now_ms,
            ended_at_ms: None,
            duration_sec: 0,
            deaths: 0,
            cost_ex,
            loot_ex: 0.0,
            net_ex: round2(-cost_ex),
            drops: Vec::new(),
            active: true,
            resumed_at_ms: Some(now_ms),
        };

        self.runs.push(entry);
        self.active_run_id = Some(id);

        if self.runs.len() > MAX_STORED_RUNS {
            let overflow = self.runs.len() - MAX_STORED_RUNS;
            self.runs.drain(0..overflow);
        }

        self.runs.last().expect("run just pushed")
    }

    /// Called when an instance ends or pauses (town/hideout transition or new instance).
    pub fn on_map_ended(
        &mut self,
        tile_hash: &str,
        duration_sec: i64,
        deaths: i32,
        now_ms: i64,
    ) -> bool {
        let target_idx = if !tile_hash.is_empty() {
            self.runs
                .iter()
                .rposition(|r| r.tile_hash == tile_hash)
                .or_else(|| {
                    self.active_run_id
                        .and_then(|aid| self.runs.iter().rposition(|r| r.id == aid))
                })
        } else {
            self.active_run_id
                .and_then(|aid| self.runs.iter().rposition(|r| r.id == aid))
        };

        let Some(idx) = target_idx else {
            return false;
        };

        let run = &mut self.runs[idx];
        let was_active = run.active;
        run.duration_sec = duration_sec.max(0);
        run.deaths = deaths.max(0);
        if was_active || run.ended_at_ms.is_none() {
            run.ended_at_ms = Some(now_ms);
        }
        run.active = false;
        run.resumed_at_ms = None;
        let run_id = run.id;

        if self.active_run_id == Some(run_id) {
            self.active_run_id = None;
        }
        true
    }

    /// Log a loot drop (from `Ctrl+D`, Quick Chip, Dump Batch, or manual entry).
    ///
    /// Attachment priority:
    /// 1. Currently active map run (`active_run_id`).
    /// 2. Most recent completed map run if ended within 10 minutes (hideout loot dump!).
    /// 3. Session-level `loose_drops` (`run_id: None`).
    pub fn log_drop(
        &mut self,
        item_name: impl Into<String>,
        qty: u32,
        unit_ex: f64,
        category: impl Into<String>,
        source: impl Into<String>,
        now_ms: i64,
    ) -> LootDropRecord {
        if (self.runs.is_empty() && self.loose_drops.is_empty())
            || self.session_started_at_ms <= 0
            || now_ms < self.session_started_at_ms
        {
            self.session_started_at_ms = now_ms;
        }

        let safe_qty = qty.max(1);
        let raw_unit = clean_nonneg(unit_ex);
        let total_ex = round2(raw_unit * safe_qty as f64);
        let safe_unit = round4(raw_unit);

        let drop_id = self.next_drop_id;
        self.next_drop_id += 1;

        let target_run_idx = self
            .active_run_id
            .and_then(|aid| self.runs.iter().rposition(|r| r.id == aid))
            .or_else(|| {
                self.runs.last().and_then(|last| {
                    let ref_ts = last.ended_at_ms.unwrap_or(last.started_at_ms);
                    if now_ms >= ref_ts && (now_ms - ref_ts) <= HIDEOUT_DROP_ATTACH_WINDOW_MS {
                        Some(self.runs.len() - 1)
                    } else {
                        None
                    }
                })
            });

        let run_id = target_run_idx.map(|i| self.runs[i].id);

        let record = LootDropRecord {
            id: drop_id,
            item_name: item_name.into(),
            qty: safe_qty,
            unit_ex: safe_unit,
            total_ex,
            category: category.into(),
            source: source.into(),
            logged_at_ms: now_ms,
            run_id,
        };

        if let Some(idx) = target_run_idx {
            self.runs[idx].drops.push(record.clone());
            self.runs[idx].recalculate_totals();
        } else {
            self.loose_drops.push(record.clone());
        }

        record
    }

    /// Delete a previously logged drop by ID and recalculate affected run totals cleanly.
    pub fn delete_drop(&mut self, drop_id: u64) -> bool {
        for run in &mut self.runs {
            if let Some(pos) = run.drops.iter().position(|d| d.id == drop_id) {
                run.drops.remove(pos);
                run.recalculate_totals();
                return true;
            }
        }
        if let Some(pos) = self.loose_drops.iter().position(|d| d.id == drop_id) {
            self.loose_drops.remove(pos);
            return true;
        }
        false
    }

    /// Override the Exalted Orb investment cost of a specific run (or the active/latest run if `None`).
    pub fn set_run_cost(&mut self, run_id: Option<u64>, cost_ex: f64) -> bool {
        let safe_cost = round2(clean_nonneg(cost_ex));
        let target_idx = match run_id {
            Some(id) => self.runs.iter().rposition(|r| r.id == id),
            None => self
                .active_run_id
                .and_then(|aid| self.runs.iter().rposition(|r| r.id == aid))
                .or_else(|| self.runs.len().checked_sub(1)),
        };

        if let Some(idx) = target_idx {
            self.runs[idx].cost_ex = safe_cost;
            self.runs[idx].recalculate_totals();
            true
        } else {
            false
        }
    }

    /// Stage one manually copied stack (`Ctrl+C`) in Path C Dump-Tab Batch Pricing.
    /// Returns `true` if newly staged, `false` if duplicate `key` was already staged.
    pub fn stage_dump_item(
        &mut self,
        key: impl Into<String>,
        item_name: impl Into<String>,
        qty: u32,
        unit_ex: f64,
        category: impl Into<String>,
        now_ms: i64,
    ) -> bool {
        let key_s = key.into();
        if key_s.is_empty() || self.dump_stage.iter().any(|e| e.key == key_s) {
            return false;
        }
        let safe_qty = qty.max(1);
        let raw_unit = clean_nonneg(unit_ex);
        let total_ex = round2(raw_unit * safe_qty as f64);
        let safe_unit = round4(raw_unit);
        self.dump_stage.push(DumpStageEntry {
            key: key_s,
            item_name: item_name.into(),
            qty: safe_qty,
            unit_ex: safe_unit,
            total_ex,
            category: category.into(),
            copied_at_ms: now_ms,
        });
        true
    }

    /// Commit all staged dump-tab stacks into the session ledger and clear the staging list.
    pub fn commit_dump_stage(&mut self, now_ms: i64) -> Vec<LootDropRecord> {
        let staged = std::mem::take(&mut self.dump_stage);
        let mut committed = Vec::with_capacity(staged.len());
        for entry in staged {
            let eff_unit = if entry.unit_ex.is_finite() && entry.unit_ex > 0.0 {
                entry.unit_ex
            } else if entry.total_ex.is_finite() && entry.total_ex > 0.0 {
                entry.total_ex / entry.qty.max(1) as f64
            } else {
                0.0
            };
            let rec = self.log_drop(
                entry.item_name,
                entry.qty,
                eff_unit,
                entry.category,
                "dump_batch",
                now_ms,
            );
            committed.push(rec);
        }
        committed
    }

    pub fn clear_dump_stage(&mut self) {
        self.dump_stage.clear();
    }

    /// Start a fresh profit/ROI session at the current UTC timestamp.
    pub fn reset_session(&mut self) {
        self.reset_session_at(Utc::now().timestamp_millis());
    }

    /// Start a fresh profit/ROI session at an explicit timestamp (deterministic for tests).
    pub fn reset_session_at(&mut self, now_ms: i64) {
        self.session_started_at_ms = now_ms;
        self.active_run_id = None;
        self.pending_waystone = None;
        self.runs.clear();
        self.loose_drops.clear();
        self.dump_stage.clear();
    }

    /// Compute full session ROI metrics (`Maps/hr`, `Ex/hr`, `Div/hr`, `Town %`, `Avg Clear`, etc.).
    pub fn compute_summary(&self, divine_price: f64, now_ms: i64) -> SessionSummary {
        let div_px = if divine_price.is_finite() && divine_price > 0.0 {
            divine_price
        } else {
            300.0
        };

        let total_maps = self.runs.iter().filter(|r| r.is_endgame_map).count();
        let mut active_map_time_sec = 0i64;
        let mut endgame_map_time_sec = 0i64;
        let mut total_cost = 0.0f64;
        let mut runs_loot = 0.0f64;
        let mut total_deaths = 0i32;

        for run in &self.runs {
            let eff_dur = if run.active {
                let live_seg = run
                    .resumed_at_ms
                    .map(|r| ((now_ms - r) / 1000).max(0))
                    .unwrap_or_else(|| {
                        if run.duration_sec == 0 {
                            ((now_ms - run.started_at_ms) / 1000).max(0)
                        } else {
                            0
                        }
                    });
                run.duration_sec.max(0) + live_seg
            } else {
                run.duration_sec.max(0)
            };
            active_map_time_sec += eff_dur;
            if run.is_endgame_map {
                endgame_map_time_sec += eff_dur;
            }
            total_cost += clean_nonneg(run.cost_ex);
            runs_loot += clean_nonneg(run.loot_ex);
            total_deaths += run.deaths.max(0);
        }

        let loose_drops_ex: f64 = self
            .loose_drops
            .iter()
            .map(|d| clean_nonneg(d.total_ex))
            .sum();
        let total_cost_ex = round2(total_cost);
        let total_loot_ex = round2(runs_loot + loose_drops_ex);
        let net_profit_ex = round2(total_loot_ex - total_cost_ex);
        let net_profit_div = round2(net_profit_ex / div_px);

        let wall_sec = if now_ms > self.session_started_at_ms && self.session_started_at_ms > 0 {
            (now_ms - self.session_started_at_ms) / 1000
        } else {
            0
        };
        let total_duration_sec = wall_sec.max(active_map_time_sec).max(0);
        let town_time_sec = (total_duration_sec - active_map_time_sec).max(0);
        let town_time_pct = if total_duration_sec > 0 {
            round1((town_time_sec as f64 / total_duration_sec as f64) * 100.0)
        } else {
            0.0
        };

        let hours = total_duration_sec as f64 / 3600.0;
        let (maps_per_hour, ex_per_hour, div_per_hour) = if hours > 0.0 {
            (
                round2(total_maps as f64 / hours),
                round1(net_profit_ex / hours),
                round2((net_profit_ex / div_px) / hours),
            )
        } else {
            (0.0, 0.0, 0.0)
        };

        let avg_clear_sec = if total_maps > 0 {
            round1(endgame_map_time_sec as f64 / total_maps as f64)
        } else {
            0.0
        };

        let recent_runs: Vec<MapRunEntry> = self
            .runs
            .iter()
            .rev()
            .take(MAX_RECENT_RUNS_SUMMARY)
            .cloned()
            .collect();

        let pending_waystone = self.pending_waystone.as_ref().and_then(|pw| {
            if now_ms >= pw.inspected_at_ms
                && (now_ms - pw.inspected_at_ms) <= WAYSTONE_CORRELATION_WINDOW_MS
            {
                Some(pw.clone())
            } else {
                None
            }
        });

        let dump_stage_total_ex = round2(
            self.dump_stage
                .iter()
                .map(|e| clean_nonneg(e.total_ex))
                .sum(),
        );

        SessionSummary {
            session_started_at_ms: self.session_started_at_ms,
            total_maps,
            active_run_id: self.active_run_id,
            total_duration_sec,
            active_map_time_sec,
            town_time_sec,
            town_time_pct,
            maps_per_hour,
            total_cost_ex,
            total_loot_ex,
            net_profit_ex,
            net_profit_div,
            ex_per_hour,
            div_per_hour,
            avg_clear_sec,
            total_deaths,
            divine_price: round2(div_px),
            loose_drops_ex: round2(loose_drops_ex),
            loose_drops: self.loose_drops.clone(),
            recent_runs,
            pending_waystone,
            dump_stage: self.dump_stage.clone(),
            dump_stage_total_ex,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waystone_90s_auto_correlation_and_expiration_fallback() {
        let t0 = 1_700_000_000_000i64;
        let mut ledger = SessionLedger::new(t0);

        // Inspect T15 Waystone at t0
        ledger.record_waystone_inspect(
            "Blight Spire Waystone",
            15,
            8.5,
            "+24% Pack Size, +85% Rarity",
            t0,
        );

        // Enter map 45 seconds later -> auto-correlated!
        let run1 = ledger.on_map_entered(
            "Savannah",
            "MapSavannah",
            Some(79),
            "hash_a1",
            2.0,
            t0 + 45_000,
        );
        assert_eq!(run1.waystone_tier, Some(15));
        assert_eq!(run1.waystone_name.as_deref(), Some("Blight Spire Waystone"));
        assert_eq!(run1.cost_ex, 8.5);
        assert_eq!(run1.net_ex, -8.5);
        assert!(run1.is_endgame_map);
        assert!(ledger.pending_waystone.is_none());

        // Re-entering same tile_hash does NOT create a duplicate run or double-charge!
        let resumed = ledger.on_map_entered(
            "Savannah",
            "MapSavannah",
            Some(79),
            "hash_a1",
            2.0,
            t0 + 90_000,
        );
        assert_eq!(resumed.id, 1);
        assert_eq!(ledger.runs.len(), 1);

        // End run1
        assert!(ledger.on_map_ended("hash_a1", 210, 0, t0 + 260_000));

        // Inspect another waystone, but wait 95 seconds (> 90s window) -> fallback to default cost & area_level - 64
        ledger.record_waystone_inspect("Stale Waystone", 16, 15.0, "stale", t0 + 300_000);
        let run2 = ledger.on_map_entered(
            "Sandspit",
            "MapSandspit",
            Some(78), // 78 - 64 = T14
            "hash_b2",
            3.0,
            t0 + 395_000,
        );
        assert_eq!(run2.id, 2);
        assert_eq!(run2.waystone_tier, Some(14));
        assert!(run2.waystone_name.is_none());
        assert_eq!(run2.cost_ex, 3.0);
    }

    #[test]
    fn drop_attachment_hideout_window_loose_drops_and_delete_rollback() {
        let t0 = 1_700_000_000_000i64;
        let mut ledger = SessionLedger::new(t0);

        ledger.on_map_entered("Willow", "MapWillow", Some(79), "h1", 5.0, t0);

        // Drop while in active map -> attaches to run #1
        let d1 = ledger.log_drop("Divine Orb", 1, 300.0, "currency", "ctrl_d", t0 + 60_000);
        assert_eq!(d1.run_id, Some(1));
        assert_eq!(d1.total_ex, 300.0);
        assert_eq!(ledger.runs[0].loot_ex, 300.0);
        assert_eq!(ledger.runs[0].net_ex, 295.0);

        // End map at t0 + 180s
        ledger.on_map_ended("h1", 180, 1, t0 + 180_000);

        // Drop logged 2 minutes later in hideout -> still attaches to run #1!
        let d2 = ledger.log_drop("Exalted Orb", 10, 1.0, "currency", "quick_chip", t0 + 300_000);
        assert_eq!(d2.run_id, Some(1));
        assert_eq!(ledger.runs[0].loot_ex, 310.0);
        assert_eq!(ledger.runs[0].net_ex, 305.0);

        // Drop logged 15 minutes after map ended -> session-level loose drop
        let d3 = ledger.log_drop("Soul Core of Azcapa", 1, 45.0, "soul_core", "ctrl_d", t0 + 1_200_000);
        assert_eq!(d3.run_id, None);
        assert_eq!(ledger.loose_drops.len(), 1);

        // Delete d2 -> run #1 rolls back cleanly from 310 -> 300
        assert!(ledger.delete_drop(d2.id));
        assert_eq!(ledger.runs[0].loot_ex, 300.0);
        assert_eq!(ledger.runs[0].net_ex, 295.0);
        assert!(!ledger.delete_drop(9999));

        // Adjust run cost -> net_ex updates immediately
        assert!(ledger.set_run_cost(Some(1), 10.0));
        assert_eq!(ledger.runs[0].cost_ex, 10.0);
        assert_eq!(ledger.runs[0].net_ex, 290.0);
    }

    #[test]
    fn summary_math_ex_per_hour_div_per_hour_town_pct_and_dump_stage() {
        let t0 = 1_700_000_000_000i64;
        let mut ledger = SessionLedger::new(t0);

        // Run 1: 15 min active, cost 10 Ex, loot 160 Ex (net +150 Ex)
        ledger.on_map_entered("Steaming Springs", "MapSprings", Some(79), "t1", 10.0, t0);
        ledger.log_drop("Greater Exalted Stack", 160, 1.0, "currency", "ctrl_d", t0 + 300_000);
        ledger.on_map_ended("t1", 900, 0, t0 + 900_000);

        // Run 2: 15 min active (started after 30 min total = 15 min town), cost 10 Ex, loot 160 Ex (net +150 Ex)
        ledger.on_map_entered("Steppe", "MapSteppe", Some(80), "t2", 10.0, t0 + 1_800_000);
        ledger.log_drop("Omen of Dextral", 1, 160.0, "omen", "ctrl_d", t0 + 2_100_000);
        ledger.on_map_ended("t2", 900, 1, t0 + 2_700_000);

        // Evaluate at t0 + 3600s (exactly 1.0 hour elapsed: 1800s map, 1800s town -> 50% town)
        // Net = 320 - 20 = +300 Ex = +1.0 Div @ 300 Ex/Div
        let summary = ledger.compute_summary(300.0, t0 + 3_600_000);
        assert_eq!(summary.total_maps, 2);
        assert_eq!(summary.total_duration_sec, 3600);
        assert_eq!(summary.active_map_time_sec, 1800);
        assert_eq!(summary.town_time_sec, 1800);
        assert!((summary.town_time_pct - 50.0).abs() < 0.01);
        assert!((summary.maps_per_hour - 2.0).abs() < 0.01);
        assert!((summary.total_cost_ex - 20.0).abs() < 0.01);
        assert!((summary.total_loot_ex - 320.0).abs() < 0.01);
        assert!((summary.net_profit_ex - 300.0).abs() < 0.01);
        assert!((summary.net_profit_div - 1.0).abs() < 0.01);
        assert!((summary.ex_per_hour - 300.0).abs() < 0.01);
        assert!((summary.div_per_hour - 1.0).abs() < 0.01);
        assert!((summary.avg_clear_sec - 900.0).abs() < 0.01);
        assert_eq!(summary.total_deaths, 1);
        assert_eq!(summary.recent_runs[0].id, 2); // newest first!

        // Dump-tab batch staging dedup + commit
        assert!(ledger.stage_dump_item("k1", "Chaos Orb", 5, 15.0, "currency", t0 + 3_610_000));
        assert!(!ledger.stage_dump_item("k1", "Chaos Orb", 5, 15.0, "currency", t0 + 3_611_000));
        let committed = ledger.commit_dump_stage(t0 + 3_620_000);
        assert_eq!(committed.len(), 1);
        assert_eq!(committed[0].total_ex, 75.0);
        assert!(ledger.dump_stage.is_empty());

        // Disabled OAuth source contract
        let oauth_src = DisabledOAuthStashSource;
        assert!(!oauth_src.is_available());
        assert!(oauth_src.capture_snapshot().is_err());
    }

    #[test]
    fn json_persistence_roundtrip_and_legacy_fallback_migration() {
        let base = std::env::temp_dir().join(format!(
            "omen_roi_test_{}_{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let legacy_path = base.join("arc_session_ledger.json");
        let new_path = base.join("omen_session_ledger.json");

        let t0 = 1_700_000_000_000i64;
        let mut ledger = SessionLedger::new(t0);
        ledger.on_map_entered("Crimson Shores", "MapShores", Some(79), "h_rt", 4.0, t0);
        ledger.log_drop("Divine Orb", 1, 306.0, "currency", "ctrl_d", t0 + 10_000);
        ledger.on_map_ended("h_rt", 200, 0, t0 + 200_000);

        // Save to legacy filename first
        ledger.save(&legacy_path).expect("save legacy");
        assert!(legacy_path.is_file());
        assert!(!new_path.is_file());

        // Loading new_path automatically migrates non-destructively from legacy arc_session_ledger.json!
        let loaded = SessionLedger::load(&new_path);
        assert_eq!(loaded.runs.len(), 1);
        assert_eq!(loaded.runs[0].zone, "Crimson Shores");
        assert_eq!(loaded.runs[0].loot_ex, 306.0);
        assert_eq!(loaded.next_run_id, 2);
        assert_eq!(loaded.next_drop_id, 2);

        // Save to new_path and verify exact round-trip
        loaded.save(&new_path).expect("save new");
        let reloaded = SessionLedger::load(&new_path);
        assert_eq!(reloaded.runs[0].net_ex, 302.0);
        assert!(legacy_path.is_file()); // non-destructive!

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn nan_zero_duration_recent_cap_and_reset_session_guards() {
        let t0 = 1_700_000_000_000i64;
        let mut ledger = SessionLedger::new(t0);

        // Zero duration + NaN divine price produces zero NaN/Inf values
        let s0 = ledger.compute_summary(f64::NAN, t0);
        assert!(s0.ex_per_hour.is_finite() && s0.ex_per_hour == 0.0);
        assert!(s0.div_per_hour.is_finite() && s0.div_per_hour == 0.0);
        assert!(s0.maps_per_hour.is_finite() && s0.maps_per_hour == 0.0);
        assert_eq!(s0.divine_price, 300.0);

        // Log 55 runs -> recent_runs capped cleanly at 50, newest first
        for i in 0..55i64 {
            let h = format!("h_{}", i);
            ledger.on_map_entered("Savannah", "MapSavannah", Some(79), &h, -5.0, t0 + i * 60_000);
            ledger.log_drop("Exalted Orb", 0, f64::NAN, "currency", "manual", t0 + i * 60_000 + 5_000);
            ledger.on_map_ended(&h, 30, 0, t0 + i * 60_000 + 30_000);
        }
        let s55 = ledger.compute_summary(306.0, t0 + 55 * 60_000);
        assert_eq!(s55.total_maps, 55);
        assert_eq!(s55.recent_runs.len(), 50);
        assert_eq!(s55.recent_runs[0].id, 55);
        assert_eq!(s55.total_cost_ex, 0.0); // negative cost sanitized to 0

        // Reset session clears runs, drops, and stage cleanly
        ledger.reset_session_at(t0 + 4_000_000);
        let after = ledger.compute_summary(306.0, t0 + 4_000_000);
        assert_eq!(after.total_maps, 0);
        assert!(after.recent_runs.is_empty());
        assert_eq!(after.net_profit_ex, 0.0);
    }

    #[test]
    fn p0_2_portal_reentry_keeps_live_duration_ticking() {
        let t0 = 1_700_000_000_000i64;
        let mut ledger = SessionLedger::new(t0);

        // Enter map at t0, clear for 120s, portal to hideout at t0 + 120s
        ledger.on_map_entered("Savannah", "MapSavannah", Some(79), "h_portal", 5.0, t0);
        assert!(ledger.on_map_ended("h_portal", 120, 0, t0 + 120_000));
        assert!(ledger.runs[0].resumed_at_ms.is_none());

        // Re-enter same map at t0 + 150s (after 30s hideout dump)
        ledger.on_map_entered("Savannah", "MapSavannah", Some(79), "h_portal", 5.0, t0 + 150_000);
        assert!(ledger.runs[0].active);
        assert_eq!(ledger.runs[0].resumed_at_ms, Some(t0 + 150_000));

        // 45s later (t0 + 195s): live active map duration MUST be 120 + 45 = 165s (not frozen at 120s!)
        let summary = ledger.compute_summary(300.0, t0 + 195_000);
        assert_eq!(summary.active_map_time_sec, 165);
        assert_eq!(summary.town_time_sec, 30);
    }

    #[test]
    fn p1_7_low_unit_stack_preserves_4_decimal_precision() {
        let t0 = 1_700_000_000_000i64;
        let mut ledger = SessionLedger::new(t0);
        ledger.on_map_entered("Willow", "MapWillow", Some(79), "h_low", 0.0, t0);

        // 300 x 0.004 Ex = 1.20 Ex (must NOT zero out from premature 2-decimal rounding!)
        let d = ledger.log_drop("Breach Splinter", 300, 0.004, "fragment", "ctrl_d", t0 + 5_000);
        assert!((d.unit_ex - 0.004).abs() < 1e-6);
        assert!((d.total_ex - 1.20).abs() < 1e-6);
        assert!((ledger.runs[0].loot_ex - 1.20).abs() < 1e-6);

        // Same via Path C dump staging + commit
        assert!(ledger.stage_dump_item("splint:300", "Simulacrum Splinter", 300, 0.004, "fragment", t0 + 10_000));
        assert!((ledger.dump_stage[0].unit_ex - 0.004).abs() < 1e-6);
        assert!((ledger.dump_stage[0].total_ex - 1.20).abs() < 1e-6);
        let committed = ledger.commit_dump_stage(t0 + 15_000);
        assert!((committed[0].total_ex - 1.20).abs() < 1e-6);
        assert!((ledger.runs[0].loot_ex - 2.40).abs() < 1e-6);
    }

    #[test]
    fn p1_8_restart_finalizes_stale_active_run_and_direct_map_transition_accumulates_duration() {
        let t0 = 1_700_000_000_000i64;
        let mut ledger = SessionLedger::new(t0);

        // Direct Map A -> Map B transition (no hideout end event) accumulates Map A duration cleanly!
        ledger.on_map_entered("MapA", "MapA", Some(79), "ha", 2.0, t0);
        ledger.on_map_entered("MapB", "MapB", Some(79), "hb", 2.0, t0 + 180_000);
        assert!(!ledger.runs[0].active);
        assert_eq!(ledger.runs[0].duration_sec, 180);
        assert!(ledger.runs[1].active);

        // Simulate saving while Map B is active and reloading 8 hours later -> repair_invariants finalizes Map B!
        let base = std::env::temp_dir().join(format!(
            "omen_roi_restart_{}_{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let path = base.join("omen_session_ledger.json");
        ledger.save(&path).expect("save active ledger");

        let reloaded = SessionLedger::load(&path);
        assert!(reloaded.active_run_id.is_none());
        assert!(!reloaded.runs[1].active);
        assert!(reloaded.runs[1].resumed_at_ms.is_none());

        // Computing summary 8 hours later MUST NOT inflate active_map_time_sec with 8 offline hours!
        let s = reloaded.compute_summary(300.0, t0 + 28_800_000);
        assert_eq!(s.active_map_time_sec, 180);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn p1_9_div_per_hour_avoids_double_rounding_and_p2_5_resets_pre_map_idle_time() {
        let t0 = 1_700_000_000_000i64;
        // Boot app at t0, sit idle in tray for 2 full hours before entering first map!
        let mut ledger = SessionLedger::new(t0);
        let t_first_map = t0 + 7_200_000;
        ledger.on_map_entered("Steppe", "MapSteppe", Some(79), "h_idle", 0.0, t_first_map);

        // P2-5: session_started_at_ms resets cleanly to first map entry (zero pre-map idle penalty!)
        assert_eq!(ledger.session_started_at_ms, t_first_map);

        // Earn 10 Ex in 3 minutes (0.05 hr) @ 300 Ex/Div:
        // Unrounded: (10 / 300) / 0.05 = 0.6666... -> 0.67 Div/hr (NOT 0.03 / 0.05 = 0.60!)
        ledger.log_drop("Exalted Orb", 10, 1.0, "currency", "quick_chip", t_first_map + 60_000);
        ledger.on_map_ended("h_idle", 180, 0, t_first_map + 180_000);

        let s = ledger.compute_summary(300.0, t_first_map + 180_000);
        assert_eq!(s.total_duration_sec, 180);
        assert_eq!(s.town_time_sec, 0);
        assert!((s.town_time_pct - 0.0).abs() < 0.01);
        assert!((s.ex_per_hour - 200.0).abs() < 0.01);
        assert!((s.div_per_hour - 0.67).abs() < 0.001, "expected 0.67 Div/hr, got {}", s.div_per_hour);
    }

    #[test]
    fn v740_campaign_and_trial_zones_at_area_level_65_not_billed_as_maps() {
        let t0 = 1_700_000_000_000i64;
        let mut ledger = SessionLedger::new(t0);

        // Act 6 / Cruel Act 3 campaign zone at area_level 65+ must NOT be flagged as paid endgame map!
        let act6 = ledger.on_map_entered("The Dreadnought", "G6_14", Some(65), "hc1", 4.0, t0);
        assert!(!act6.is_endgame_map);
        assert!(act6.waystone_tier.is_none());
        assert_eq!(act6.cost_ex, 0.0);

        let cruel = ledger.on_map_entered("Utzaal", "C3_12", Some(66), "hc2", 4.0, t0 + 10_000);
        assert!(!cruel.is_endgame_map);
        assert!(cruel.waystone_tier.is_none());
        assert_eq!(cruel.cost_ex, 0.0);

        let trial = ledger.on_map_entered(
            "Trial of the Sekhemas",
            "Sanctum_Floor1",
            Some(68),
            "ht1",
            4.0,
            t0 + 20_000,
        );
        assert!(!trial.is_endgame_map);
        assert!(trial.waystone_tier.is_none());
        assert_eq!(trial.cost_ex, 0.0);

        // Real endgame map at area_level 65+ IS flagged & billed cleanly
        let real_map = ledger.on_map_entered("Savannah", "MapSavannah", Some(79), "hm1", 4.0, t0 + 30_000);
        assert!(real_map.is_endgame_map);
        assert_eq!(real_map.waystone_tier, Some(15));
        assert_eq!(real_map.cost_ex, 4.0);

        // v8.4.0 P4 P1-6 & P1-9: Realmgate / All That Remains / *Hideout* are NOT billed as maps,
        // and repeated on_map_ended preserves the original ended_at_ms!
        assert!(ledger.on_map_ended("hm1", 120, 0, t0 + 150_000));
        assert_eq!(ledger.runs.last().unwrap().ended_at_ms, Some(t0 + 150_000));
        assert!(ledger.on_map_ended("hm1", 120, 0, t0 + 999_000));
        assert_eq!(ledger.runs.last().unwrap().ended_at_ms, Some(t0 + 150_000));

        let realmgate = ledger.on_map_entered("The Realmgate", "MapLeaguePortal", Some(68), "h_rg", 4.0, t0 + 200_000);
        assert!(!realmgate.is_endgame_map);
        assert_eq!(realmgate.cost_ex, 0.0);
        let atr = ledger.on_map_entered("All That Remains", "EndgameHub", Some(68), "h_atr", 4.0, t0 + 210_000);
        assert!(!atr.is_endgame_map);
        assert_eq!(atr.cost_ex, 0.0);

        // PoE 2 1.0.1: Vaal Ruins (Temple Console Hub) and Atziri's Temple (6 Energised Crystals, 0 Waystone cost)
        // must NOT be billed as paid Waystone maps!
        assert!(is_vaal_temple_hub("Vaal Ruins", "IncursionHubEndgame"));
        assert!(is_vaal_temple_hub("Vaal Ruins", "IncursionHub"));
        assert!(!is_vaal_temple_run("Vaal Ruins", "IncursionHubEndgame"));
        let hub = ledger.on_map_entered("Vaal Ruins", "IncursionHubEndgame", Some(65), "h_vr", 4.0, t0 + 220_000);
        assert!(!hub.is_endgame_map);
        assert!(hub.waystone_tier.is_none());
        assert_eq!(hub.cost_ex, 0.0);

        assert!(is_vaal_temple_run("Atziri's Temple", "IncursionTemple"));
        assert!(is_vaal_temple_run("Lost Temple", "IncursionTempleEndgame"));
        assert!(!is_vaal_temple_hub("Atziri's Temple", "IncursionTemple"));
        let temple = ledger.on_map_entered("Atziri's Temple", "IncursionTemple", Some(80), "h_at", 4.0, t0 + 230_000);
        assert!(!temple.is_endgame_map);
        assert!(temple.waystone_tier.is_none());
        assert_eq!(temple.cost_ex, 0.0);
    }
}
