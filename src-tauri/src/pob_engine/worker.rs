//! Persistent warm Path of Building 2 worker service.
//!
//! Architecture:
//! - Owns one `!Send` `EmbeddedPoB2` LuaJIT VM on a dedicated named OS thread (`arc-pob2-worker`).
//! - Exposes a `Clone + Send + Sync` `PoBEngineHandle` usable from Axum (`spawn_blocking`), Tauri,
//!   and background sync tasks.
//! - Uses a bounded `sync_channel`, per-request deadlines (skipping already-expired queued commands),
//!   state-hash memoization, complete bounded caches, RAII panic/exit status guards, and
//!   `SerializeOptions::new().serialize_none_to_null(false)` so `Option::None` maps to Lua `nil`.

use super::types::*;
use super::{
    is_user_override_bundle, resolve_bundled_pob2_dir, resolve_pob2_bundle_dir, EmbeddedPoB2,
};
use mlua::{Function as LuaFunction, LuaSerdeExt, SerializeOptions, Table as LuaTable, Value as LuaValue};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::{Duration, Instant};

const QUEUE_CAPACITY: usize = 64;
const COMPARE_CACHE_MAX: usize = 256;
const WEIGHTS_CACHE_MAX: usize = 64;
const UNIQUE_CACHE_MAX: usize = 32;
const RUNE_CACHE_MAX: usize = 32;
const ANOINT_CACHE_MAX: usize = 16;
const NODE_POWER_CACHE_MAX: usize = 32;
const CRAFT_CACHE_MAX: usize = 64;

type Reply<T> = mpsc::Sender<Result<T, String>>;

struct Envelope {
    deadline: Instant,
    cmd: WorkerCmd,
}

enum WorkerCmd {
    SyncCharacter {
        input: PobCharacterInput,
        force: bool,
        reply: Reply<PobCharacterSheet>,
    },
    GetCharacterSheet {
        reply: Reply<PobCharacterSheet>,
    },
    UpdateConfig {
        config: PobCombatConfig,
        reply: Reply<PobCharacterSheet>,
    },
    CompareItem {
        req: PobItemCompareRequest,
        reply: Reply<PobItemCompareResult>,
    },
    CompareItemsBatch {
        req: PobBatchCompareRequest,
        reply: Reply<PobBatchCompareResult>,
    },
    ImportBuild {
        req: PobImportRequest,
        reply: Reply<PobImportResult>,
    },
    InspectPobTree {
        req: PobImportRequest,
        reply: Reply<PobInspectTreeResult>,
    },
    ImportCharacterJson {
        json_str: String,
        reply: Reply<Value>,
    },
    ExportBuild {
        encode_share_code: bool,
        reply: Reply<PobExportResult>,
    },
    ComputeSlotWeights {
        req: PobSlotWeightsRequest,
        reply: Reply<PobSlotWeightsResult>,
    },
    SimulateUniques {
        req: PobUniqueAdvisorRequest,
        reply: Reply<PobUniqueAdvisorResult>,
    },
    RecommendRunes {
        req: PobRuneAdvisorRequest,
        reply: Reply<PobRuneAdvisorResult>,
    },
    RankAnoints {
        req: PobAnointRankRequest,
        reply: Reply<PobAnointRankResult>,
    },
    ComputeNodePower {
        req: PobNodePowerRequest,
        reply: Reply<PobNodePowerResult>,
    },
    AnalyzeCraft {
        req: PobCraftAnalysisRequest,
        reply: Reply<PobCraftAnalysisResult>,
    },
    PreviewCraftMod {
        req: PobCraftPreviewRequest,
        reply: Reply<PobCraftPreviewResult>,
    },
    ExportTreeAtlas {
        reply: Reply<PobTreeAtlas>,
    },
    ListGems {
        reply: Reply<PobGemCatalog>,
    },
    ReloadBundle {
        bundle_dir: Option<PathBuf>,
        reply: Reply<PobEngineStatus>,
    },
    LuaMemoryKb {
        reply: Reply<f64>,
    },
    Shutdown {
        reply: Reply<()>,
    },
}

impl WorkerCmd {
    fn fail(self, msg: &str) {
        match self {
            WorkerCmd::SyncCharacter { reply, .. } => {
                let _ = reply.send(Err(msg.to_string()));
            }
            WorkerCmd::GetCharacterSheet { reply } => {
                let _ = reply.send(Err(msg.to_string()));
            }
            WorkerCmd::UpdateConfig { reply, .. } => {
                let _ = reply.send(Err(msg.to_string()));
            }
            WorkerCmd::CompareItem { reply, .. } => {
                let _ = reply.send(Err(msg.to_string()));
            }
            WorkerCmd::CompareItemsBatch { reply, .. } => {
                let _ = reply.send(Err(msg.to_string()));
            }
            WorkerCmd::ImportBuild { reply, .. } => {
                let _ = reply.send(Err(msg.to_string()));
            }
            WorkerCmd::InspectPobTree { reply, .. } => {
                let _ = reply.send(Err(msg.to_string()));
            }
            WorkerCmd::ImportCharacterJson { reply, .. } => {
                let _ = reply.send(Err(msg.to_string()));
            }
            WorkerCmd::ExportBuild { reply, .. } => {
                let _ = reply.send(Err(msg.to_string()));
            }
            WorkerCmd::ComputeSlotWeights { reply, .. } => {
                let _ = reply.send(Err(msg.to_string()));
            }
            WorkerCmd::SimulateUniques { reply, .. } => {
                let _ = reply.send(Err(msg.to_string()));
            }
            WorkerCmd::RecommendRunes { reply, .. } => {
                let _ = reply.send(Err(msg.to_string()));
            }
            WorkerCmd::RankAnoints { reply, .. } => {
                let _ = reply.send(Err(msg.to_string()));
            }
            WorkerCmd::ComputeNodePower { reply, .. } => {
                let _ = reply.send(Err(msg.to_string()));
            }
            WorkerCmd::AnalyzeCraft { reply, .. } => {
                let _ = reply.send(Err(msg.to_string()));
            }
            WorkerCmd::PreviewCraftMod { reply, .. } => {
                let _ = reply.send(Err(msg.to_string()));
            }
            WorkerCmd::ExportTreeAtlas { reply } => {
                let _ = reply.send(Err(msg.to_string()));
            }
            WorkerCmd::ListGems { reply } => {
                let _ = reply.send(Err(msg.to_string()));
            }
            WorkerCmd::ReloadBundle { reply, .. } => {
                let _ = reply.send(Err(msg.to_string()));
            }
            WorkerCmd::LuaMemoryKb { reply } => {
                let _ = reply.send(Err(msg.to_string()));
            }
            WorkerCmd::Shutdown { reply } => {
                let _ = reply.send(Ok(()));
            }
        }
    }
}

struct BoundedCache<K, V> {
    cap: usize,
    map: HashMap<K, V>,
    order: VecDeque<K>,
}

impl<K: Eq + Hash + Clone, V: Clone> BoundedCache<K, V> {
    fn new(cap: usize) -> Self {
        Self {
            cap,
            map: HashMap::with_capacity(cap),
            order: VecDeque::with_capacity(cap),
        }
    }

    fn get_lru(&mut self, key: &K) -> Option<V> {
        let val = self.map.get(key).cloned()?;
        if let Some(pos) = self.order.iter().position(|k| k == key) {
            if let Some(k) = self.order.remove(pos) {
                self.order.push_back(k);
            }
        }
        Some(val)
    }

    fn insert(&mut self, key: K, val: V) {
        if self.map.contains_key(&key) {
            self.map.insert(key.clone(), val);
            if let Some(pos) = self.order.iter().position(|k| k == &key) {
                if let Some(k) = self.order.remove(pos) {
                    self.order.push_back(k);
                }
            }
            return;
        }
        if self.order.len() >= self.cap {
            if let Some(old) = self.order.pop_front() {
                self.map.remove(&old);
            }
        }
        self.order.push_back(key.clone());
        self.map.insert(key, val);
    }

    fn clear(&mut self) {
        self.map.clear();
        self.order.clear();
    }

    fn len(&self) -> usize {
        self.map.len()
    }
}

/// Ensures `status.ready` and `status.booting` are ALWAYS cleared if the worker exits or panics.
struct WorkerExitGuard {
    status: Arc<RwLock<PobEngineStatus>>,
    clean_shutdown: bool,
}

impl Drop for WorkerExitGuard {
    fn drop(&mut self) {
        if let Ok(mut st) = self.status.write() {
            st.ready = false;
            st.booting = false;
            if !self.clean_shutdown && st.error.is_none() {
                st.error = Some(if thread::panicking() {
                    "PoB2 worker thread panicked unexpectedly".to_string()
                } else {
                    "PoB2 worker thread exited unexpectedly".to_string()
                });
            }
        }
    }
}

fn stable_hash_tagged<T: Serialize>(tag: &str, val: &T) -> String {
    let bytes = serde_json::to_vec(val).unwrap_or_default();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    tag.hash(&mut h);
    bytes.hash(&mut h);
    format!("{tag}:{:016x}", h.finish())
}

fn read_manifest_commit(bundle_dir: &PathBuf) -> String {
    let manifest_path = bundle_dir.join("manifest.json");
    let Ok(raw) = std::fs::read_to_string(manifest_path) else {
        return String::new();
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return String::new();
    };
    v.pointer("/upstream/commit")
        .and_then(|s| s.as_str())
        .map(|s| s.chars().take(12).collect())
        .unwrap_or_default()
}

fn detect_tree_version(pob: &EmbeddedPoB2) -> String {
    pob.lua()
        .load("return tostring((rawget(_G, 'latestTreeVersion') or (build and build.spec and build.spec.treeVersion)) or '1_0')")
        .eval::<String>()
        .ok()
        .filter(|s| !s.trim().is_empty() && s != "nil")
        .unwrap_or_else(|| "1_0".to_string())
}

fn call_bridge<Req: Serialize, Resp: DeserializeOwned>(
    pob: &EmbeddedPoB2,
    fn_name: &str,
    arg: &Req,
) -> Result<Resp, String> {
    let lua = pob.lua();
    let bridge: LuaTable = lua
        .globals()
        .get("ARC_BRIDGE")
        .map_err(|e| format!("ARC_BRIDGE global missing: {e}"))?;
    let func: LuaFunction = bridge
        .get(fn_name)
        .map_err(|e| format!("ARC_BRIDGE.{fn_name} missing: {e}"))?;
    // Critical (M2): serialize Option::None to Lua `nil` (never truthy lightuserdata NULL!)
    let opts = SerializeOptions::new().serialize_none_to_null(false);
    let lua_arg = lua
        .to_value_with(arg, opts)
        .map_err(|e| format!("serialize arg for {fn_name}: {e}"))?;
    let res: LuaValue = func
        .call(lua_arg)
        .map_err(|e| format!("ARC_BRIDGE.{fn_name} failed: {e}"))?;
    lua.from_value::<Resp>(res)
        .map_err(|e| format!("deserialize response from {fn_name}: {e}"))
}

fn call_bridge_noarg<Resp: DeserializeOwned>(
    pob: &EmbeddedPoB2,
    fn_name: &str,
) -> Result<Resp, String> {
    let lua = pob.lua();
    let bridge: LuaTable = lua
        .globals()
        .get("ARC_BRIDGE")
        .map_err(|e| format!("ARC_BRIDGE global missing: {e}"))?;
    let func: LuaFunction = bridge
        .get(fn_name)
        .map_err(|e| format!("ARC_BRIDGE.{fn_name} missing: {e}"))?;
    let res: LuaValue = func
        .call(())
        .map_err(|e| format!("ARC_BRIDGE.{fn_name} failed: {e}"))?;
    lua.from_value::<Resp>(res)
        .map_err(|e| format!("deserialize response from {fn_name}: {e}"))
}

/// Thread-safe handle to the single persistent warm PoB2 LuaJIT worker thread.
#[derive(Clone)]
pub struct PoBEngineHandle {
    tx: SyncSender<Envelope>,
    status: Arc<RwLock<PobEngineStatus>>,
    latest_sheet: Arc<RwLock<Option<PobCharacterSheet>>>,
    shutdown_flag: Arc<AtomicBool>,
}

impl PoBEngineHandle {
    /// Spawns the dedicated warm PoB2 worker thread in the background (non-blocking startup).
    pub fn spawn(bundle_dir_override: Option<PathBuf>) -> Self {
        let (tx, rx) = mpsc::sync_channel::<Envelope>(QUEUE_CAPACITY);
        let status = Arc::new(RwLock::new(PobEngineStatus {
            ready: false,
            booting: true,
            ..Default::default()
        }));
        let latest_sheet: Arc<RwLock<Option<PobCharacterSheet>>> = Arc::new(RwLock::new(None));
        let shutdown_flag = Arc::new(AtomicBool::new(false));

        let st_bg = status.clone();
        let sheet_bg = latest_sheet.clone();
        let stop_bg = shutdown_flag.clone();

        let spawn_res = thread::Builder::new()
            .name("arc-pob2-worker".to_string())
            .stack_size(8 * 1024 * 1024)
            .spawn(move || {
                run_worker_loop(bundle_dir_override, rx, st_bg, sheet_bg, stop_bg);
            });

        if let Err(e) = spawn_res {
            if let Ok(mut st) = status.write() {
                st.booting = false;
                st.ready = false;
                st.error = Some(format!("Failed to spawn PoB2 worker thread: {e}"));
            }
        }

        Self {
            tx,
            status,
            latest_sheet,
            shutdown_flag,
        }
    }

    /// Non-blocking snapshot of engine boot/cache status.
    pub fn status(&self) -> PobEngineStatus {
        self.status
            .read()
            .map(|s| s.clone())
            .unwrap_or_default()
    }

    /// Non-blocking read of the most recently calculated character sheet (if any).
    pub fn cached_sheet(&self) -> Option<PobCharacterSheet> {
        self.latest_sheet.read().ok().and_then(|g| g.clone())
    }

    /// Blocks until the worker finishes booting (or times out / errors). Useful for tests.
    pub fn wait_until_ready(&self, timeout: Duration) -> Result<PobEngineStatus, String> {
        let deadline = Instant::now() + timeout;
        loop {
            let st = self.status();
            if st.ready {
                return Ok(st);
            }
            if !st.booting {
                return Err(st
                    .error
                    .unwrap_or_else(|| "PoB2 worker failed to boot".to_string()));
            }
            if Instant::now() >= deadline {
                return Err("Timed out waiting for PoB2 worker boot".to_string());
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn send_and_wait<T>(
        &self,
        build_cmd: impl FnOnce(Reply<T>) -> WorkerCmd,
        timeout: Duration,
    ) -> Result<T, String> {
        let (rtx, rrx) = mpsc::channel();
        let env = Envelope {
            deadline: Instant::now() + timeout,
            cmd: build_cmd(rtx),
        };
        self.tx
            .try_send(env)
            .map_err(|e| format!("PoB2 worker queue unavailable: {e}"))?;
        match rrx.recv_timeout(timeout) {
            Ok(res) => res,
            Err(RecvTimeoutError::Timeout) => {
                Err(format!("PoB2 request timed out after {} ms", timeout.as_millis()))
            }
            Err(RecvTimeoutError::Disconnected) => {
                Err("PoB2 worker disconnected unexpectedly".to_string())
            }
        }
    }

    pub fn sync_character(
        &self,
        input: PobCharacterInput,
        force: bool,
        timeout: Duration,
    ) -> Result<PobCharacterSheet, String> {
        self.send_and_wait(
            |reply| WorkerCmd::SyncCharacter {
                input,
                force,
                reply,
            },
            timeout,
        )
    }

    pub fn get_character_sheet(&self, timeout: Duration) -> Result<PobCharacterSheet, String> {
        self.send_and_wait(|reply| WorkerCmd::GetCharacterSheet { reply }, timeout)
    }

    pub fn update_config(
        &self,
        config: PobCombatConfig,
        timeout: Duration,
    ) -> Result<PobCharacterSheet, String> {
        self.send_and_wait(|reply| WorkerCmd::UpdateConfig { config, reply }, timeout)
    }

    pub fn compare_item(
        &self,
        req: PobItemCompareRequest,
        timeout: Duration,
    ) -> Result<PobItemCompareResult, String> {
        self.send_and_wait(|reply| WorkerCmd::CompareItem { req, reply }, timeout)
    }

    pub fn compare_items_batch(
        &self,
        mut req: PobBatchCompareRequest,
        timeout: Duration,
    ) -> Result<PobBatchCompareResult, String> {
        req.items.truncate(10);
        self.send_and_wait(|reply| WorkerCmd::CompareItemsBatch { req, reply }, timeout)
    }

    pub fn import_build(
        &self,
        req: PobImportRequest,
        timeout: Duration,
    ) -> Result<PobImportResult, String> {
        self.send_and_wait(|reply| WorkerCmd::ImportBuild { req, reply }, timeout)
    }

    pub fn inspect_pob_tree(
        &self,
        req: PobImportRequest,
        timeout: Duration,
    ) -> Result<PobInspectTreeResult, String> {
        self.send_and_wait(|reply| WorkerCmd::InspectPobTree { req, reply }, timeout)
    }

    pub fn import_character_json(&self, json_str: String) -> Result<Value, String> {
        self.send_and_wait(
            |reply| WorkerCmd::ImportCharacterJson { json_str, reply },
            Duration::from_secs(20),
        )
    }

    pub fn export_build(
        &self,
        encode_share_code: bool,
        timeout: Duration,
    ) -> Result<PobExportResult, String> {
        self.send_and_wait(
            |reply| WorkerCmd::ExportBuild {
                encode_share_code,
                reply,
            },
            timeout,
        )
    }

    pub fn compute_slot_weights(
        &self,
        req: PobSlotWeightsRequest,
        timeout: Duration,
    ) -> Result<PobSlotWeightsResult, String> {
        self.send_and_wait(|reply| WorkerCmd::ComputeSlotWeights { req, reply }, timeout)
    }

    pub fn simulate_uniques(
        &self,
        req: PobUniqueAdvisorRequest,
        timeout: Duration,
    ) -> Result<PobUniqueAdvisorResult, String> {
        self.send_and_wait(|reply| WorkerCmd::SimulateUniques { req, reply }, timeout)
    }

    pub fn recommend_runes(
        &self,
        req: PobRuneAdvisorRequest,
        timeout: Duration,
    ) -> Result<PobRuneAdvisorResult, String> {
        self.send_and_wait(|reply| WorkerCmd::RecommendRunes { req, reply }, timeout)
    }

    pub fn rank_anoints(
        &self,
        req: PobAnointRankRequest,
        timeout: Duration,
    ) -> Result<PobAnointRankResult, String> {
        self.send_and_wait(|reply| WorkerCmd::RankAnoints { req, reply }, timeout)
    }

    pub fn compute_node_power(
        &self,
        req: PobNodePowerRequest,
        timeout: Duration,
    ) -> Result<PobNodePowerResult, String> {
        self.send_and_wait(|reply| WorkerCmd::ComputeNodePower { req, reply }, timeout)
    }

    pub fn analyze_craft(
        &self,
        req: PobCraftAnalysisRequest,
        timeout: Duration,
    ) -> Result<PobCraftAnalysisResult, String> {
        self.send_and_wait(|reply| WorkerCmd::AnalyzeCraft { req, reply }, timeout)
    }

    pub fn preview_craft_mod(
        &self,
        req: PobCraftPreviewRequest,
        timeout: Duration,
    ) -> Result<PobCraftPreviewResult, String> {
        self.send_and_wait(|reply| WorkerCmd::PreviewCraftMod { req, reply }, timeout)
    }

    pub fn export_tree_atlas(&self, timeout: Duration) -> Result<PobTreeAtlas, String> {
        self.send_and_wait(|reply| WorkerCmd::ExportTreeAtlas { reply }, timeout)
    }

    pub fn list_gems(&self, timeout: Duration) -> Result<PobGemCatalog, String> {
        self.send_and_wait(|reply| WorkerCmd::ListGems { reply }, timeout)
    }

    pub fn reload_bundle(
        &self,
        bundle_dir: Option<PathBuf>,
        timeout: Duration,
    ) -> Result<PobEngineStatus, String> {
        self.send_and_wait(|reply| WorkerCmd::ReloadBundle { bundle_dir, reply }, timeout)
    }

    pub fn lua_memory_kb(&self, timeout: Duration) -> Result<f64, String> {
        self.send_and_wait(|reply| WorkerCmd::LuaMemoryKb { reply }, timeout)
    }

    /// Reliably shuts down the worker even if the bounded queue is full.
    pub fn shutdown(&self) {
        self.shutdown_flag.store(true, Ordering::SeqCst);
        let (rtx, rrx) = mpsc::channel();
        let env = Envelope {
            deadline: Instant::now() + Duration::from_secs(5),
            cmd: WorkerCmd::Shutdown { reply: rtx },
        };
        if self.tx.send(env).is_ok() {
            let _ = rrx.recv_timeout(Duration::from_secs(5));
        }
    }
}

fn run_worker_loop(
    bundle_override: Option<PathBuf>,
    rx: mpsc::Receiver<Envelope>,
    status: Arc<RwLock<PobEngineStatus>>,
    latest_sheet: Arc<RwLock<Option<PobCharacterSheet>>>,
    shutdown_flag: Arc<AtomicBool>,
) {
    let mut exit_guard = WorkerExitGuard {
        status: status.clone(),
        clean_shutdown: false,
    };

    let boot_dir = |dir: &PathBuf| -> Result<EmbeddedPoB2, String> {
        let engine = EmbeddedPoB2::boot(dir.clone())?;
        engine.load_bridge()?;
        Ok(engine)
    };

    // Gate #2 CRITICAL-3: Never permanently brick the worker on a missing/corrupt user override!
    // If the user override fails to boot, automatically fall back to the shipped bundled runtime;
    // even if both fail, stay alive in `pob_opt = None` mode so `ReloadBundle` can always recover.
    let mut pob_opt: Option<EmbeddedPoB2> = None;
    let initial_bundle = bundle_override.clone().or_else(resolve_pob2_bundle_dir);

    match initial_bundle {
        Some(bundle_dir) => {
            crate::pob_engine::Trade2StatCatalog::init_from_bundle_dir(&bundle_dir);
            let commit = read_manifest_commit(&bundle_dir);
            match boot_dir(&bundle_dir) {
                Ok(engine) => {
                    let tv = detect_tree_version(&engine);
                    if let Ok(mut st) = status.write() {
                        st.ready = true;
                        st.booting = false;
                        st.error = None;
                        st.boot_ms = engine.boot_ms as u64;
                        st.bundle_path = bundle_dir.display().to_string();
                        st.pob_commit = commit;
                        st.tree_version = tv;
                        st.using_user_override = is_user_override_bundle(&bundle_dir);
                    }
                    pob_opt = Some(engine);
                }
                Err(first_err) => {
                    let mut recovered = false;
                    if bundle_override.is_none() && is_user_override_bundle(&bundle_dir) {
                        if let Some(bundled_dir) = resolve_bundled_pob2_dir() {
                            if let Ok(engine) = boot_dir(&bundled_dir) {
                                crate::pob_engine::Trade2StatCatalog::reload_from_bundle_dir(
                                    &bundled_dir,
                                );
                                let b_commit = read_manifest_commit(&bundled_dir);
                                let tv = detect_tree_version(&engine);
                                if let Ok(mut st) = status.write() {
                                    st.ready = true;
                                    st.booting = false;
                                    st.error = Some(format!(
                                        "User PoB2 override failed to boot (fell back to bundled runtime): {first_err}"
                                    ));
                                    st.boot_ms = engine.boot_ms as u64;
                                    st.bundle_path = bundled_dir.display().to_string();
                                    st.pob_commit = b_commit;
                                    st.tree_version = tv;
                                    st.using_user_override = false;
                                }
                                pob_opt = Some(engine);
                                recovered = true;
                            }
                        }
                    }
                    if !recovered {
                        if let Ok(mut st) = status.write() {
                            st.booting = false;
                            st.ready = false;
                            st.bundle_path = bundle_dir.display().to_string();
                            st.pob_commit = commit;
                            st.using_user_override = is_user_override_bundle(&bundle_dir);
                            st.error = Some(first_err);
                        }
                    }
                }
            }
        }
        None => {
            if let Ok(mut st) = status.write() {
                st.booting = false;
                st.ready = false;
                st.error = Some("pob2-runtime/bundle directory not found".to_string());
            }
        }
    }

    let mut current_state_hash = String::new();
    // Complete key: (state_hash, slot_lower, simulate_fair_sockets, raw_hash)
    let mut compare_cache: BoundedCache<(String, String, bool, String), PobItemCompareResult> =
        BoundedCache::new(COMPARE_CACHE_MAX);
    // Complete key (C6): (state_hash, slot_lower, mode_lower, item_category_lower, max_mods)
    let mut weights_cache: BoundedCache<(String, String, String, String, Option<u32>), PobSlotWeightsResult> =
        BoundedCache::new(WEIGHTS_CACHE_MAX);
    // Complete key (C6): (state_hash, slot_lower, Option<max_level>, Option<limit>)
    let mut unique_cache: BoundedCache<(String, String, Option<u32>, Option<u32>), PobUniqueAdvisorResult> =
        BoundedCache::new(UNIQUE_CACHE_MAX);
    let mut rune_cache: BoundedCache<(String, String, String, Option<u32>), PobRuneAdvisorResult> =
        BoundedCache::new(RUNE_CACHE_MAX);
    let mut anoint_cache: BoundedCache<(String, String, Option<u32>), PobAnointRankResult> =
        BoundedCache::new(ANOINT_CACHE_MAX);
    let mut node_power_cache: BoundedCache<(String, String, Option<u32>, String), PobNodePowerResult> =
        BoundedCache::new(NODE_POWER_CACHE_MAX);
    // Bounded 64-entry LRU cache keyed by (build_rev/state_hash, raw_text_hash, slot_name, mode)
    let mut craft_cache: BoundedCache<(String, String, String, String), PobCraftAnalysisResult> =
        BoundedCache::new(CRAFT_CACHE_MAX);
    let mut tree_atlas_cache: Option<PobTreeAtlas> = None;
    let mut gem_catalog_cache: Option<PobGemCatalog> = None;

    let clear_all_caches = |compare_cache: &mut BoundedCache<_, _>,
                            weights_cache: &mut BoundedCache<_, _>,
                            unique_cache: &mut BoundedCache<_, _>,
                            rune_cache: &mut BoundedCache<_, _>,
                            anoint_cache: &mut BoundedCache<_, _>,
                            node_power_cache: &mut BoundedCache<_, _>,
                            craft_cache: &mut BoundedCache<_, _>| {
        compare_cache.clear();
        weights_cache.clear();
        unique_cache.clear();
        rune_cache.clear();
        anoint_cache.clear();
        node_power_cache.clear();
        craft_cache.clear();
    };

    let reset_all_state = |current_state_hash: &mut String,
                           compare_cache: &mut BoundedCache<_, _>,
                           weights_cache: &mut BoundedCache<_, _>,
                           unique_cache: &mut BoundedCache<_, _>,
                           rune_cache: &mut BoundedCache<_, _>,
                           anoint_cache: &mut BoundedCache<_, _>,
                           node_power_cache: &mut BoundedCache<_, _>,
                           craft_cache: &mut BoundedCache<_, _>| {
        current_state_hash.clear();
        clear_all_caches(
            compare_cache,
            weights_cache,
            unique_cache,
            rune_cache,
            anoint_cache,
            node_power_cache,
            craft_cache,
        );
        if let Ok(mut g) = latest_sheet.write() {
            *g = None;
        }
        if let Ok(mut st) = status.write() {
            st.state_hash.clear();
            st.compare_cache_entries = 0;
        }
    };

    while let Ok(env) = rx.recv() {
        // Respect shutdown flag promptly even if backlog exists
        if shutdown_flag.load(Ordering::SeqCst) {
            if let WorkerCmd::Shutdown { reply } = env.cmd {
                if let Ok(mut st) = status.write() {
                    st.ready = false;
                    st.booting = false;
                }
                exit_guard.clean_shutdown = true;
                let _ = reply.send(Ok(()));
                break;
            }
            env.cmd.fail("PoB2 worker is shutting down");
            continue;
        }

        // Skip non-shutdown commands whose caller already timed out (M6)
        if !matches!(env.cmd, WorkerCmd::Shutdown { .. }) && Instant::now() > env.deadline {
            env.cmd.fail("PoB2 request expired before execution");
            continue;
        }

        let t0 = Instant::now();
        // Handle Shutdown & ReloadBundle even when initial boot failed (Gate #2 CRITICAL-3!)
        match env.cmd {
            WorkerCmd::Shutdown { reply } => {
                if let Ok(mut st) = status.write() {
                    st.ready = false;
                    st.booting = false;
                }
                exit_guard.clean_shutdown = true;
                let _ = reply.send(Ok(()));
                break;
            }
            WorkerCmd::ReloadBundle {
                bundle_dir: target_dir_opt,
                reply,
            } => {
                let target_dir = match target_dir_opt.or_else(resolve_pob2_bundle_dir) {
                    Some(d) => d,
                    None => {
                        let _ = reply.send(Err("No valid PoB2 bundle directory found".to_string()));
                        continue;
                    }
                };
                // Boot the new VM BEFORE replacing the live VM so any failure keeps existing engine 100% intact!
                let new_pob_res = boot_dir(&target_dir);
                match new_pob_res {
                    Ok(new_pob) => {
                        let new_commit = read_manifest_commit(&target_dir);
                        let new_tv = detect_tree_version(&new_pob);
                        let new_boot_ms = new_pob.boot_ms as u64;
                        pob_opt = Some(new_pob);
                        crate::pob_engine::Trade2StatCatalog::reload_from_bundle_dir(&target_dir);
                        tree_atlas_cache = None;
                        gem_catalog_cache = None;
                        reset_all_state(
                            &mut current_state_hash,
                            &mut compare_cache,
                            &mut weights_cache,
                            &mut unique_cache,
                            &mut rune_cache,
                            &mut anoint_cache,
                            &mut node_power_cache,
                            &mut craft_cache,
                        );
                        let st_snapshot = if let Ok(mut st) = status.write() {
                            st.ready = true;
                            st.booting = false;
                            st.error = None;
                            st.boot_ms = new_boot_ms;
                            st.bundle_path = target_dir.display().to_string();
                            st.pob_commit = new_commit;
                            st.tree_version = new_tv;
                            st.reload_gen = st.reload_gen.saturating_add(1);
                            st.using_user_override = is_user_override_bundle(&target_dir);
                            st.clone()
                        } else {
                            PobEngineStatus::default()
                        };
                        let _ = reply.send(Ok(st_snapshot));
                    }
                    Err(e) => {
                        let _ = reply.send(Err(format!("Failed to boot updated PoB2 runtime: {e}")));
                    }
                }
                continue;
            }
            other_cmd => {
                let Some(ref pob) = pob_opt else {
                    let msg = status
                        .read()
                        .ok()
                        .and_then(|s| s.error.clone())
                        .unwrap_or_else(|| "PoB2 engine is not ready".to_string());
                    other_cmd.fail(&msg);
                    continue;
                };
                match other_cmd {
            WorkerCmd::SyncCharacter {
                input,
                force,
                reply,
            } => {
                let next_hash = stable_hash_tagged("sync", &input);
                if !force && next_hash == current_state_hash {
                    if let Some(sheet) = latest_sheet.read().ok().and_then(|g| g.clone()) {
                        let _ = reply.send(Ok(sheet));
                        continue;
                    }
                }
                let res: Result<PobCharacterSheet, String> =
                    call_bridge(&pob, "sync_character", &input);
                match res {
                    Ok(sheet) => {
                        current_state_hash = next_hash;
                        clear_all_caches(
                            &mut compare_cache,
                            &mut weights_cache,
                            &mut unique_cache,
                            &mut rune_cache,
                            &mut anoint_cache,
                            &mut node_power_cache,
                            &mut craft_cache,
                        );
                        if let Ok(mut g) = latest_sheet.write() {
                            *g = Some(sheet.clone());
                        }
                        if let Ok(mut st) = status.write() {
                            st.state_hash = current_state_hash.clone();
                            st.tree_version = sheet.tree_version.clone();
                            st.total_calcs += 1;
                            st.compare_cache_entries = 0;
                            st.last_calc_ms = t0.elapsed().as_millis() as u64;
                        }
                        let _ = reply.send(Ok(sheet));
                    }
                    Err(e) => {
                        // Invalidate memoization/caches on mutating failure so next sync heals VM (C5)
                        reset_all_state(
                            &mut current_state_hash,
                            &mut compare_cache,
                            &mut weights_cache,
                            &mut unique_cache,
                            &mut rune_cache,
                            &mut anoint_cache,
                            &mut node_power_cache,
                            &mut craft_cache,
                        );
                        let _ = reply.send(Err(e));
                    }
                }
            }
            WorkerCmd::GetCharacterSheet { reply } => {
                let res: Result<PobCharacterSheet, String> =
                    call_bridge_noarg(&pob, "get_character_sheet");
                if let Ok(ref sheet) = res {
                    if let Ok(mut g) = latest_sheet.write() {
                        *g = Some(sheet.clone());
                    }
                }
                let _ = reply.send(res);
            }
            WorkerCmd::UpdateConfig { config, reply } => {
                let res: Result<PobCharacterSheet, String> =
                    call_bridge(&pob, "update_config", &config);
                match res {
                    Ok(sheet) => {
                        current_state_hash =
                            stable_hash_tagged("cfg", &(current_state_hash.clone(), &config));
                        clear_all_caches(
                            &mut compare_cache,
                            &mut weights_cache,
                            &mut unique_cache,
                            &mut rune_cache,
                            &mut anoint_cache,
                            &mut node_power_cache,
                            &mut craft_cache,
                        );
                        if let Ok(mut g) = latest_sheet.write() {
                            *g = Some(sheet.clone());
                        }
                        if let Ok(mut st) = status.write() {
                            st.state_hash = current_state_hash.clone();
                            st.total_calcs += 1;
                            st.compare_cache_entries = 0;
                            st.last_calc_ms = t0.elapsed().as_millis() as u64;
                        }
                        let _ = reply.send(Ok(sheet));
                    }
                    Err(e) => {
                        reset_all_state(
                            &mut current_state_hash,
                            &mut compare_cache,
                            &mut weights_cache,
                            &mut unique_cache,
                            &mut rune_cache,
                            &mut anoint_cache,
                            &mut node_power_cache,
                            &mut craft_cache,
                        );
                        let _ = reply.send(Err(e));
                    }
                }
            }
            WorkerCmd::CompareItem { req, reply } => {
                let slot_key = req
                    .slot_name
                    .as_deref()
                    .unwrap_or("")
                    .trim()
                    .to_lowercase();
                let raw_hash = stable_hash_tagged("item", &req.raw_text);
                let cache_key = (
                    current_state_hash.clone(),
                    slot_key,
                    req.simulate_fair_sockets,
                    raw_hash,
                );
                if !current_state_hash.is_empty() {
                    if let Some(mut cached) = compare_cache.get_lru(&cache_key) {
                        cached.cached = true;
                        cached.calc_ms = 0;
                        let _ = reply.send(Ok(cached));
                        continue;
                    }
                }
                let mut res: Result<PobItemCompareResult, String> =
                    call_bridge(&pob, "compare_item", &req);
                if let Ok(ref mut val) = res {
                    val.cached = false;
                    if !current_state_hash.is_empty() && val.error.is_none() {
                        compare_cache.insert(cache_key, val.clone());
                    }
                    if let Ok(mut st) = status.write() {
                        st.total_calcs += 1;
                        st.compare_cache_entries = compare_cache.len();
                        st.last_calc_ms = t0.elapsed().as_millis() as u64;
                    }
                }
                let _ = reply.send(res);
            }
            WorkerCmd::CompareItemsBatch { mut req, reply } => {
                req.items.truncate(10);
                let res: Result<PobBatchCompareResult, String> =
                    call_bridge(&pob, "compare_items_batch", &req);
                if let Ok(ref val) = res {
                    if let Ok(mut st) = status.write() {
                        st.total_calcs += val.evaluated_count as u64;
                        st.last_calc_ms = t0.elapsed().as_millis() as u64;
                    }
                }
                let _ = reply.send(res);
            }
            WorkerCmd::ImportBuild { req, reply } => {
                let res: Result<PobImportResult, String> =
                    call_bridge(&pob, "import_pob_xml", &req);
                match res {
                    Ok(imp) => {
                        if imp.error.is_none() {
                            current_state_hash = stable_hash_tagged("import", &req.code_or_xml);
                            clear_all_caches(
                                &mut compare_cache,
                                &mut weights_cache,
                                &mut unique_cache,
                                &mut rune_cache,
                                &mut anoint_cache,
                                &mut node_power_cache,
                                &mut craft_cache,
                            );
                            if let Ok(mut g) = latest_sheet.write() {
                                *g = imp.sheet.clone();
                            }
                            if let Ok(mut st) = status.write() {
                                st.state_hash = current_state_hash.clone();
                                st.compare_cache_entries = 0;
                                if let Some(ref sheet) = imp.sheet {
                                    st.tree_version = sheet.tree_version.clone();
                                    st.total_calcs += 1;
                                    st.last_calc_ms = t0.elapsed().as_millis() as u64;
                                }
                            }
                        } else if imp
                            .error
                            .as_deref()
                            .map(|e| e.starts_with("PoB2 XML import error"))
                            .unwrap_or(false)
                        {
                            // Post-mutation import failure recovered VM via arc_new_build(); clear stale hash (C5)
                            reset_all_state(
                                &mut current_state_hash,
                                &mut compare_cache,
                                &mut weights_cache,
                                &mut unique_cache,
                                &mut rune_cache,
                                &mut anoint_cache,
                                &mut node_power_cache,
                                &mut craft_cache,
                            );
                        }
                        let _ = reply.send(Ok(imp));
                    }
                    Err(e) => {
                        reset_all_state(
                            &mut current_state_hash,
                            &mut compare_cache,
                            &mut weights_cache,
                            &mut unique_cache,
                            &mut rune_cache,
                            &mut anoint_cache,
                            &mut node_power_cache,
                            &mut craft_cache,
                        );
                        let _ = reply.send(Err(e));
                    }
                }
            }
            WorkerCmd::InspectPobTree { req, reply } => {
                // Pure read-only PoB2 XML / share code passive tree inspection (NEVER mutates active build!)
                let res: Result<PobInspectTreeResult, String> =
                    call_bridge(&pob, "inspect_pob_tree", &req);
                let _ = reply.send(res);
            }
            WorkerCmd::ImportCharacterJson { json_str, reply } => {
                let res: Result<Value, String> =
                    call_bridge(&pob, "import_character_json", &json_str);
                match res {
                    Ok(mut val) => {
                        let ok_flag = val.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
                        if ok_flag {
                            current_state_hash = stable_hash_tagged("import_json", &json_str);
                            clear_all_caches(
                                &mut compare_cache,
                                &mut weights_cache,
                                &mut unique_cache,
                                &mut rune_cache,
                                &mut anoint_cache,
                                &mut node_power_cache,
                                &mut craft_cache,
                            );
                            // Deserialize PobCharacterSheet directly via mlua::from_value so empty Lua tables
                            // ({} -> JSON []) never break BTreeMap fields and stale latest_sheet never lingers!
                            let fresh_sheet = call_bridge_noarg::<PobCharacterSheet>(
                                &pob,
                                "get_character_sheet",
                            )
                            .ok()
                            .or_else(|| {
                                val.get("sheet").and_then(|sv| {
                                    serde_json::from_value::<PobCharacterSheet>(sv.clone()).ok()
                                })
                            });
                            if let Some(ref sheet) = fresh_sheet {
                                if let Ok(clean_sheet_val) = serde_json::to_value(sheet) {
                                    if let Some(obj) = val.as_object_mut() {
                                        obj.insert("sheet".to_string(), clean_sheet_val);
                                    }
                                }
                            }
                            if let Ok(mut g) = latest_sheet.write() {
                                *g = fresh_sheet.clone();
                            }
                            if let Ok(mut st) = status.write() {
                                st.state_hash = current_state_hash.clone();
                                st.compare_cache_entries = 0;
                                if let Some(ref sheet) = fresh_sheet {
                                    st.tree_version = sheet.tree_version.clone();
                                    st.total_calcs += 1;
                                    st.last_calc_ms = t0.elapsed().as_millis() as u64;
                                }
                            }
                        } else {
                            reset_all_state(
                                &mut current_state_hash,
                                &mut compare_cache,
                                &mut weights_cache,
                                &mut unique_cache,
                                &mut rune_cache,
                                &mut anoint_cache,
                                &mut node_power_cache,
                                &mut craft_cache,
                            );
                        }
                        let _ = reply.send(Ok(val));
                    }
                    Err(e) => {
                        reset_all_state(
                            &mut current_state_hash,
                            &mut compare_cache,
                            &mut weights_cache,
                            &mut unique_cache,
                            &mut rune_cache,
                            &mut anoint_cache,
                            &mut node_power_cache,
                            &mut craft_cache,
                        );
                        let _ = reply.send(Err(e));
                    }
                }
            }
            WorkerCmd::ExportBuild {
                encode_share_code,
                reply,
            } => {
                let res: Result<PobExportResult, String> =
                    call_bridge(&pob, "export_pob_xml", &encode_share_code);
                let _ = reply.send(res);
            }
            WorkerCmd::ComputeSlotWeights { req, reply } => {
                let cache_key = (
                    current_state_hash.clone(),
                    req.slot_name.trim().to_lowercase(),
                    req.mode.trim().to_lowercase(),
                    req.item_category
                        .as_deref()
                        .unwrap_or("")
                        .trim()
                        .to_lowercase(),
                    req.max_mods,
                );
                if !current_state_hash.is_empty() {
                    if let Some(mut cached) = weights_cache.get_lru(&cache_key) {
                        cached.cached = true;
                        cached.calc_ms = 0;
                        let _ = reply.send(Ok(cached));
                        continue;
                    }
                }
                let mut res: Result<PobSlotWeightsResult, String> =
                    call_bridge(&pob, "compute_slot_weights", &req);
                if let Ok(ref mut val) = res {
                    val.cached = false;
                    if !current_state_hash.is_empty() && val.error.is_none() {
                        weights_cache.insert(cache_key, val.clone());
                    }
                    if let Ok(mut st) = status.write() {
                        st.total_calcs += 1;
                        st.last_calc_ms = t0.elapsed().as_millis() as u64;
                    }
                }
                let _ = reply.send(res);
            }
            WorkerCmd::SimulateUniques { req, reply } => {
                let cache_key = (
                    current_state_hash.clone(),
                    req.slot_name
                        .as_deref()
                        .unwrap_or("")
                        .trim()
                        .to_lowercase(),
                    req.max_level,
                    req.limit,
                );
                if !current_state_hash.is_empty() {
                    if let Some(mut cached) = unique_cache.get_lru(&cache_key) {
                        cached.cached = true;
                        cached.calc_ms = 0;
                        let _ = reply.send(Ok(cached));
                        continue;
                    }
                }
                let mut res: Result<PobUniqueAdvisorResult, String> =
                    call_bridge(&pob, "simulate_uniques", &req);
                if let Ok(ref mut val) = res {
                    val.cached = false;
                    if !current_state_hash.is_empty() && val.error.is_none() {
                        unique_cache.insert(cache_key, val.clone());
                    }
                    if let Ok(mut st) = status.write() {
                        st.total_calcs += 1;
                        st.last_calc_ms = t0.elapsed().as_millis() as u64;
                    }
                }
                let _ = reply.send(res);
            }
            WorkerCmd::RecommendRunes { req, reply } => {
                let cache_key = (
                    current_state_hash.clone(),
                    req.mode.trim().to_lowercase(),
                    req.slot_name
                        .as_deref()
                        .unwrap_or("")
                        .trim()
                        .to_lowercase(),
                    req.limit,
                );
                if !current_state_hash.is_empty() {
                    if let Some(mut cached) = rune_cache.get_lru(&cache_key) {
                        cached.cached = true;
                        cached.calc_ms = 0;
                        let _ = reply.send(Ok(cached));
                        continue;
                    }
                }
                let mut res: Result<PobRuneAdvisorResult, String> =
                    call_bridge(&pob, "recommend_runes", &req);
                if let Ok(ref mut val) = res {
                    val.cached = false;
                    if !current_state_hash.is_empty() && val.error.is_none() {
                        rune_cache.insert(cache_key, val.clone());
                    }
                    if let Ok(mut st) = status.write() {
                        st.total_calcs += 1;
                        st.last_calc_ms = t0.elapsed().as_millis() as u64;
                    }
                }
                let _ = reply.send(res);
            }
            WorkerCmd::RankAnoints { req, reply } => {
                let cache_key = (
                    current_state_hash.clone(),
                    req.mode.trim().to_lowercase(),
                    req.limit,
                );
                if !current_state_hash.is_empty() {
                    if let Some(mut cached) = anoint_cache.get_lru(&cache_key) {
                        cached.cached = true;
                        cached.calc_ms = 0;
                        let _ = reply.send(Ok(cached));
                        continue;
                    }
                }
                let mut res: Result<PobAnointRankResult, String> =
                    call_bridge(&pob, "rank_anoints", &req);
                if let Ok(ref mut val) = res {
                    val.cached = false;
                    if !current_state_hash.is_empty() && val.error.is_none() {
                        anoint_cache.insert(cache_key, val.clone());
                    }
                    if let Ok(mut st) = status.write() {
                        st.total_calcs += 1;
                        st.last_calc_ms = t0.elapsed().as_millis() as u64;
                    }
                }
                let _ = reply.send(res);
            }
            WorkerCmd::ComputeNodePower { req, reply } => {
                let target_hash = stable_hash_tagged("np", &(&req.node_ids, &req.string_ids));
                let cache_key = (
                    current_state_hash.clone(),
                    req.mode.trim().to_lowercase(),
                    req.limit,
                    target_hash,
                );
                if !current_state_hash.is_empty() {
                    if let Some(mut cached) = node_power_cache.get_lru(&cache_key) {
                        cached.cached = true;
                        cached.calc_ms = 0;
                        let _ = reply.send(Ok(cached));
                        continue;
                    }
                }
                let mut res: Result<PobNodePowerResult, String> =
                    call_bridge(&pob, "compute_node_power", &req);
                if let Ok(ref mut val) = res {
                    val.cached = false;
                    if !current_state_hash.is_empty() && val.error.is_none() {
                        node_power_cache.insert(cache_key, val.clone());
                    }
                    if let Ok(mut st) = status.write() {
                        st.total_calcs += 1;
                        st.last_calc_ms = t0.elapsed().as_millis() as u64;
                    }
                }
                let _ = reply.send(res);
            }
            WorkerCmd::AnalyzeCraft { req, reply } => {
                let raw_hash = stable_hash_tagged("craft_item", &req.raw_text);
                let slot_key = req
                    .slot_name
                    .as_deref()
                    .unwrap_or("")
                    .trim()
                    .to_lowercase();
                let mode_key = if req.mode.trim().eq_ignore_ascii_case("full") {
                    "full".to_string()
                } else {
                    "quick".to_string()
                };
                let cache_key = (
                    current_state_hash.clone(),
                    raw_hash,
                    slot_key,
                    mode_key,
                );
                if !current_state_hash.is_empty() {
                    if let Some(mut cached) = craft_cache.get_lru(&cache_key) {
                        cached.cached = true;
                        cached.elapsed_ms = 0;
                        let _ = reply.send(Ok(cached));
                        continue;
                    }
                }
                let mut res: Result<PobCraftAnalysisResult, String> =
                    call_bridge(&pob, "analyze_craft", &req);
                if let Ok(ref mut val) = res {
                    val.cached = false;
                    if !current_state_hash.is_empty() && val.ok && val.error.is_none() {
                        craft_cache.insert(cache_key, val.clone());
                    }
                    if let Ok(mut st) = status.write() {
                        st.total_calcs += 1;
                        st.last_calc_ms = t0.elapsed().as_millis() as u64;
                    }
                }
                let _ = reply.send(res);
            }
            WorkerCmd::PreviewCraftMod { req, reply } => {
                let res: Result<PobCraftPreviewResult, String> =
                    call_bridge(&pob, "preview_craft_mod", &req);
                if let Ok(ref val) = res {
                    if val.ok {
                        if let Ok(mut st) = status.write() {
                            st.total_calcs += 1;
                            st.last_calc_ms = t0.elapsed().as_millis() as u64;
                        }
                    }
                }
                let _ = reply.send(res);
            }
            WorkerCmd::ExportTreeAtlas { reply } => {
                if let Some(ref cached) = tree_atlas_cache {
                    let _ = reply.send(Ok(cached.clone()));
                    continue;
                }
                let res: Result<PobTreeAtlas, String> =
                    call_bridge_noarg(&pob, "export_tree_atlas");
                if let Ok(ref val) = res {
                    if val.ok && !val.nodes.is_empty() {
                        tree_atlas_cache = Some(val.clone());
                    }
                }
                let _ = reply.send(res);
            }
            WorkerCmd::ListGems { reply } => {
                if let Some(ref cached) = gem_catalog_cache {
                    let _ = reply.send(Ok(cached.clone()));
                    continue;
                }
                let res: Result<PobGemCatalog, String> = call_bridge_noarg(&pob, "list_gems");
                if let Ok(ref val) = res {
                    if val.ok && !val.gems.is_empty() {
                        gem_catalog_cache = Some(val.clone());
                    }
                }
                let _ = reply.send(res);
            }
                WorkerCmd::LuaMemoryKb { reply } => {
                    let res = pob
                        .lua()
                        .load("collectgarbage('collect'); return collectgarbage('count')")
                        .eval::<f64>()
                        .map_err(|e| e.to_string());
                    let _ = reply.send(res);
                }
                WorkerCmd::ReloadBundle { .. } | WorkerCmd::Shutdown { .. } => unreachable!(),
                }
            }
        }
    }
    exit_guard.clean_shutdown = true;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn sample_cnvert_input() -> PobCharacterInput {
        let mut gear = BTreeMap::new();
        gear.insert(
            "Weapon 1".to_string(),
            r#"Item Class: Crossbows
Rarity: Rare
Victory Core
Bombard Crossbow
--------
Physical Damage: 25-83 (augmented)
Elemental Damage: 13-21 (cold), 3-34 (lightning)
Critical Hit Chance: 5.00%
Attacks per Second: 1.55
Reload Time: 0.80
--------
Requires: Level 20, 20 (augmented) Str, 20 (augmented) Dex
--------
Sockets: S S
--------
Item Level: 22
--------
28% increased Physical Damage (rune)
--------
{ Implicit Modifier }
Rain Skills fire an additional Projectile
--------
47% increased Physical Damage
Adds 13 to 21 Cold Damage
Adds 3 to 34 Lightning Damage
Grants 2 Life per Enemy Hit
Leeches 5.63% of Physical Damage as Mana
+7 to Strength"#
                .to_string(),
        );
        gear.insert(
            "Gloves".to_string(),
            r#"Item Class: Gloves
Rarity: Rare
Fate Palm
Sombre Gloves
--------
Energy Shield: 34 (augmented)
--------
Requires: Level 16, 16 Int
--------
Item Level: 24
--------
+19 to maximum Energy Shield
+12% to Fire Resistance
Leech 6.46% of Physical Attack Damage as Life
Gain 5 Mana per enemy killed"#
                .to_string(),
        );
        gear.insert(
            "Ring 1".to_string(),
            r#"Item Class: Rings
Rarity: Unique
Blistering Bond
Ruby Ring
--------
Requires: Level 8
--------
Item Level: 60
--------
+24% to Fire Resistance
--------
+40 to maximum Life
+24% to Fire Resistance
-15% to Cold Resistance"#
                .to_string(),
        );
        gear.insert(
            "Ring 2".to_string(),
            r#"Item Class: Rings
Rarity: Unique
Death Rush
Emerald Ring
--------
Requires: Level 26
--------
Item Level: 80
--------
+121 to Accuracy Rating
--------
+117 to Accuracy Rating
+119 to Evasion Rating
Leech 5% of Physical Attack Damage as Life
You gain Onslaught for 4 seconds on Kill"#
                .to_string(),
        );
        gear.insert(
            "Amulet".to_string(),
            r#"Item Class: Amulets
Rarity: Unique
Rondel of Fragility
Lunar Amulet
--------
Requires: Level 14
--------
Item Level: 44
--------
+28 to maximum Energy Shield
--------
10% increased Skill Speed
14% increased Critical Hit Chance
-10% to all Elemental Resistances
30% increased Damage"#
                .to_string(),
        );
        gear.insert(
            "Body Armour".to_string(),
            r#"Item Class: Body Armours
Rarity: Unique
Gloomform
Waxed Jacket
--------
Evasion Rating: 131 (augmented)
Energy Shield: 62 (augmented)
--------
Requires: Level 11, 12 Dex, 12 Int
--------
Item Level: 72
--------
147% increased Evasion and Energy Shield
+19 to Dexterity
+11% to Fire Resistance
20% reduced Light Radius
Evasion Rating is doubled while Sprinting
Enemies in your Presence are Blinded"#
                .to_string(),
        );
        gear.insert(
            "Helmet".to_string(),
            r#"Item Class: Helmets
Rarity: Rare
Blood Halo
Hooded Mask
--------
Evasion Rating: 56 (augmented)
Energy Shield: 23 (augmented)
--------
Requires: Level 16, 14 Dex, 14 Int
--------
Item Level: 22
--------
21% increased Evasion and Energy Shield
17% increased Critical Hit Chance
+7% to Fire Resistance
+12% to Lightning Resistance"#
                .to_string(),
        );
        gear.insert(
            "Boots".to_string(),
            r#"Item Class: Boots
Rarity: Unique
Gamblesprint
Embossed Boots
--------
Evasion Rating: 141 (augmented)
--------
Requires: Level 16, 21 Dex
--------
Item Level: 79
--------
124% increased Evasion Rating
14% increased Rarity of Items found
+10 to Dexterity
+25% to Lightning Resistance
Gain 0% to 40% increased Movement Speed at random when Hit, until Hit again"#
                .to_string(),
        );
        gear.insert(
            "Belt".to_string(),
            r#"Item Class: Belts
Rarity: Unique
Midnight Braid
Linen Belt
--------
Item Level: 44
--------
33% increased Mana Recovery from Flasks
Has 1 Charm Slot
--------
+49 to maximum Mana
+15% to all Elemental Resistances
50% of Damage taken Recouped as Mana"#
                .to_string(),
        );

        PobCharacterInput {
            class_name: "Mercenary".to_string(),
            ascendancy_name: "Gemling Legionnaire".to_string(),
            level: 39,
            passive_node_ids: Vec::new(),
            passive_string_ids: Vec::new(),
            passive_weapon_sets: BTreeMap::new(),
            attribute_overrides: BTreeMap::new(),
            passive_string_attr_overrides: BTreeMap::new(),
            quest_reward_node_ids: Vec::new(),
            variant_overrides: BTreeMap::new(),
            equipped_gear: gear,
            skills: vec![
                PobSkillGroupInput {
                    label: "Rapid Shot".to_string(),
                    role: "clear".to_string(),
                    enabled: true,
                    include_in_full_dps: true,
                    weapon_set: 0,
                    gems: vec![PobGemInput {
                        name: "Rapid Shot".to_string(),
                        game_id: None,
                        level: 10,
                        quality: 0,
                        enabled: true,
                        count: 1,
                        ..Default::default()
                    }],
                },
                PobSkillGroupInput {
                    label: "Shockburst Shards".to_string(),
                    role: "boss".to_string(),
                    enabled: true,
                    include_in_full_dps: false,
                    weapon_set: 0,
                    gems: vec![PobGemInput {
                        name: "Shockburst Shards".to_string(),
                        game_id: None,
                        level: 10,
                        quality: 0,
                        enabled: true,
                        count: 1,
                        ..Default::default()
                    }],
                },
            ],
            config: PobCombatConfig {
                resistance_penalty: -20,
                auto_resistance_penalty: false,
                enemy_is_boss: "None".to_string(),
                enemy_level: Some(44),
                enemy_distance: 20,
                full_mana: true,
                onslaught: false,
                leeching: true,
                enemy_shocked: true,
                enemy_blinded: true,
                moving: false,
                custom_mods: vec!["+10% to Cold Resistance".to_string()], // Beira quest
                ..Default::default()
            },
        }
    }

    #[test]
    fn pass2_worker_full_bridge_and_gate2_hardening() {
        let handle = PoBEngineHandle::spawn(None);
        let status = handle
            .wait_until_ready(Duration::from_secs(30))
            .expect("warm worker must boot");
        assert!(status.ready);
        println!("Worker ready in {} ms (commit {})", status.boot_ms, status.pob_commit);

        // 1. Sync Cnvert Lv 39 (Clear: Rapid Shot, Boss: Shockburst Shards, Act 3 -20%, Beira +10% Cold)
        let input = sample_cnvert_input();
        let sheet = handle
            .sync_character(input.clone(), false, Duration::from_secs(15))
            .expect("sync_character must succeed");
        println!(
            "Synced Sheet: Clear {} = {:.1} DPS | Boss {:?} = {:?} DPS | Res F/C/L = {}/{}/{} | WorstMaxHit = {} ({}) | EHP = {:.1} | Evade = {:.1}%",
            sheet.clear_skill_name,
            sheet.metrics.combined_dps,
            sheet.boss_skill_name,
            sheet.boss_dps,
            sheet.metrics.fire_res,
            sheet.metrics.cold_res,
            sheet.metrics.light_res,
            sheet.metrics.worst_max_hit,
            sheet.metrics.worst_max_hit_type,
            sheet.metrics.total_ehp,
            sheet.metrics.evade_chance,
        );
        assert_eq!(sheet.metrics.fire_res, 63);
        assert_eq!(sheet.metrics.cold_res, -20);
        assert_eq!(sheet.metrics.light_res, 22);
        assert_eq!(sheet.metrics.worst_max_hit_type, "Cold");
        assert!(sheet.boss_dps.unwrap_or(0.0) > 10.0);
        assert_eq!(sheet.config.custom_mods, vec!["+10% to Cold Resistance"]);

        // 2. Compare Idle Hands + check typed parsedItem
        let idle_raw = r#"Item Class: Gloves
Rarity: Unique
Idle Hands
Sectioned Bracers
--------
Evasion Rating: 116 (augmented)
Energy Shield: 40 (augmented)
--------
Requires: Level 28, 33 Dex
--------
Item Level: 44
--------
+48 to Evasion Rating
+40 to maximum Energy Shield
+18 to Intelligence
You count as on Full Mana while at 90% of maximum Mana or above
12% increased Skill Speed while on Full Mana"#;
        let cmp_idle = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: idle_raw.to_string(),
                    slot_name: None,
                    simulate_fair_sockets: false,
                },
                Duration::from_secs(10),
            )
            .expect("compare_item must succeed");
        let best = cmp_idle.best.as_ref().unwrap();
        assert_eq!(best.slot_name, "Gloves");
        assert!(best.clear_dps_pct > 5.0);
        assert!(best.boss_dps_pct.unwrap_or(0.0) > 5.0);

        // 2b. R1 regression check: Downgrade ring MUST only evaluate Ring 1 & Ring 2 (NO Ring 3!) and return DOWNGRADE!
        let trash_ring_raw = r#"Item Class: Rings
Rarity: Magic
Iron Ring of the Worthy
Iron Ring
--------
Item Level: 12
--------
+2 to Light Radius"#;
        let cmp_trash_ring = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: trash_ring_raw.to_string(),
                    slot_name: None,
                    simulate_fair_sockets: false,
                },
                Duration::from_secs(10),
            )
            .expect("trash ring compare must succeed");
        assert_eq!(
            cmp_trash_ring.all_slots.len(),
            2,
            "R1: Without Unseen Hand, ring compare MUST only test Ring 1 and Ring 2 (not Ring 3)!"
        );
        assert!(
            cmp_trash_ring.all_slots.iter().all(|s| s.slot_name != "Ring 3"),
            "R1: Ring 3 must not appear when AdditionalRingSlot is false"
        );
        let trash_best = cmp_trash_ring.best.as_ref().unwrap();
        assert_eq!(
            trash_best.verdict, "DOWNGRADE",
            "R1: Trash ring replacing Death Rush / Blistering Bond MUST be DOWNGRADE (got {:?} on {}, score={:+.2}, dps={:+.1}%, ehp={:+.1}%, maxHit={:+.1}%, fireRes={:+}, coldRes={:+}, unparsed={}, warnings={:?})",
            trash_best.verdict, trash_best.slot_name, trash_best.composite_score, trash_best.clear_dps_pct, trash_best.ehp_pct, trash_best.worst_max_hit_pct, trash_best.fire_res_delta, trash_best.cold_res_delta, trash_best.unparsed_mod_count, trash_best.warnings
        );
        println!(
            "R1 Downgrade Ring check passed: slots={} best={} verdict={} score={:+.1}",
            cmp_trash_ring.all_slots.len(),
            trash_best.slot_name,
            trash_best.verdict,
            trash_best.composite_score
        );

        // 3. C2 verification: Shield/Quiver MUST be rejected when 2H Crossbow is equipped!
        let shield_raw = r#"Item Class: Shields
Rarity: Rare
Bastion Wall
Splintered Tower Shield
--------
Armour: 80
--------
Item Level: 35
--------
+60 to maximum Life
+35% to Cold Resistance"#;
        let cmp_shield = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: shield_raw.to_string(),
                    slot_name: None,
                    simulate_fair_sockets: false,
                },
                Duration::from_secs(10),
            )
            .expect("compare_item on blocked shield must return structured error, not crash");
        assert!(
            cmp_shield.error.is_some(),
            "Shield MUST be rejected when 2H Crossbow is in Weapon 1! Got: {:?}",
            cmp_shield.best
        );
        println!("C2 Shield vs 2H Crossbow blocked cleanly: {:?}", cmp_shield.error);

        // 4. M1 verification: Normal/white item with ZERO mods must deserialize cleanly as Vec::new() -> JSON []!
        let white_gloves = r#"Item Class: Gloves
Rarity: Normal
Sectioned Bracers
--------
Item Level: 30"#;
        let cmp_white = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: white_gloves.to_string(),
                    slot_name: None,
                    simulate_fair_sockets: false,
                },
                Duration::from_secs(10),
            )
            .expect("white item compare must deserialize cleanly");
        assert!(cmp_white.error.is_none());
        let white_parsed = cmp_white.parsed_item.expect("must have parsed_item");
        assert!(white_parsed.mod_lines.is_empty());
        let white_json = serde_json::to_value(&white_parsed).unwrap();
        assert!(white_json["modLines"].is_array(), "Empty modLines must serialize as JSON array []");

        // 5. C1 + C3 + C4 verification: Weapon 1 local physical/ele/AS mods MUST rank at the top!
        let wep_weights = handle
            .compute_slot_weights(
                PobSlotWeightsRequest {
                    slot_name: "Weapon 1".to_string(),
                    mode: "balanced".to_string(),
                    item_category: None,
                    max_mods: Some(40),
                },
                Duration::from_secs(20),
            )
            .expect("Weapon 1 compute_slot_weights must succeed");
        println!(
            "C1 Weapon 1 Local+Global Weights (cat={} api={} tested={} in {} ms): top 6 = {:?}",
            wep_weights.item_category,
            wep_weights.trade_api_category,
            wep_weights.tested_mods,
            wep_weights.calc_ms,
            wep_weights
                .weights
                .iter()
                .take(6)
                .map(|w| (&w.stat_id, &w.text, w.total_gain_pct))
                .collect::<Vec<_>>()
        );
        assert!(wep_weights.error.is_none());
        assert_eq!(wep_weights.item_category, "Crossbow");
        assert_eq!(wep_weights.trade_api_category, "weapon.crossbow");
        assert!(
            wep_weights.weights.iter().take(8).any(|w| {
                let lo = w.text.to_lowercase();
                lo.contains("physical damage") || lo.contains("adds # to #") || lo.contains("attack speed")
            }),
            "Local Weapon 1 Phys/Flat/Attack Speed mods MUST be evaluated and rank in top 8 (C1)!"
        );

        // C3 verification: Empty Weapon 2 with 2H Crossbow must return a clean error (NOT crash on missing "Targe")!
        let wep2_weights = handle
            .compute_slot_weights(
                PobSlotWeightsRequest {
                    slot_name: "Weapon 2".to_string(),
                    mode: "balanced".to_string(),
                    item_category: None,
                    max_mods: Some(10),
                },
                Duration::from_secs(10),
            )
            .expect("Weapon 2 weight request must return clean error, not crash");
        assert!(wep2_weights.error.is_some());
        println!("C3 Empty Weapon 2 with 2H Crossbow handled cleanly: {:?}", wep2_weights.error);

        // C6 verification: weights_cache MUST NOT collide when max_mods differs!
        let ring_w_10 = handle
            .compute_slot_weights(
                PobSlotWeightsRequest {
                    slot_name: "Ring 1".to_string(),
                    mode: "balanced".to_string(),
                    item_category: None,
                    max_mods: Some(10),
                },
                Duration::from_secs(20),
            )
            .unwrap();
        let ring_w_40 = handle
            .compute_slot_weights(
                PobSlotWeightsRequest {
                    slot_name: "Ring 1".to_string(),
                    mode: "balanced".to_string(),
                    item_category: None,
                    max_mods: Some(40),
                },
                Duration::from_secs(20),
            )
            .unwrap();
        assert!(!ring_w_40.cached, "Different max_mods must NOT collide in weights_cache (C6)");
        assert!(ring_w_40.tested_mods > ring_w_10.tested_mods);

        // 6. C2 + C6 verification: simulate_uniques on Gloves (Lv<=39 vs Lv<=100 cache isolation + zero offhands!)
        let u_gloves_39 = handle
            .simulate_uniques(
                PobUniqueAdvisorRequest {
                    slot_name: Some("Gloves".to_string()),
                    max_level: None,
                    limit: Some(10),
                },
                Duration::from_secs(20),
            )
            .expect("simulate_uniques Gloves must succeed");
        println!(
            "Gloves Unique Advisor (eval={} upgrades={} in {} ms): top 3 = {:?}",
            u_gloves_39.evaluated_count,
            u_gloves_39.upgrade_count,
            u_gloves_39.calc_ms,
            u_gloves_39
                .recommendations
                .iter()
                .take(3)
                .map(|r| (&r.name, r.req_level, r.clear_dps_pct, r.ehp_pct))
                .collect::<Vec<_>>()
        );
        assert!(u_gloves_39.error.is_none());
        assert!(u_gloves_39.recommendations.iter().all(|r| r.req_level <= 39));
        assert!(
            u_gloves_39.recommendations.iter().any(|r| r.name == "Idle Hands"),
            "Idle Hands MUST appear as a simulated Gloves upgrade!"
        );

        let u_gloves_100 = handle
            .simulate_uniques(
                PobUniqueAdvisorRequest {
                    slot_name: Some("Gloves".to_string()),
                    max_level: Some(100),
                    limit: Some(10),
                },
                Duration::from_secs(20),
            )
            .unwrap();
        assert!(!u_gloves_100.cached, "max_level: None vs Some(100) must NOT collide (C6)");
        assert!(u_gloves_100.evaluated_count >= u_gloves_39.evaluated_count);

        // Verify Weapon 2 unique scan with 2H Crossbow returns 0 items (no Shields/Quivers/Foci!)
        let u_wep2 = handle
            .simulate_uniques(
                PobUniqueAdvisorRequest {
                    slot_name: Some("Weapon 2".to_string()),
                    max_level: Some(100),
                    limit: Some(10),
                },
                Duration::from_secs(15),
            )
            .unwrap();
        assert_eq!(u_wep2.evaluated_count, 0, "C2: Zero Weapon 2 uniques allowed when 2H Crossbow is equipped");

        // 7. C5 verification: Malformed XML import MUST recover cleanly without breaking export_build or sync_character!
        let bad_imp = handle
            .import_build(
                PobImportRequest {
                    code_or_xml: "<NotPoB><Broken></NotPoB>".to_string(),
                    name: None,
                },
                Duration::from_secs(10),
            )
            .expect("bad XML must return structured error");
        assert!(bad_imp.error.is_some());
        let bad_pob_xml = handle
            .import_build(
                PobImportRequest {
                    code_or_xml: "<PathOfBuilding2><Tree><Spec nodes=\"bad\"/></Tree></PathOfBuilding2>".to_string(),
                    name: None,
                },
                Duration::from_secs(10),
            )
            .expect("unbundled treeVersion XML must return structured error");
        assert!(bad_pob_xml.error.is_some());
        let bad_pob_load = handle
            .import_build(
                PobImportRequest {
                    code_or_xml: "<PathOfBuilding2><Tree activeSpec=\"1\"><Spec treeVersion=\"1_0\" nodes=\"123\"/></Tree></PathOfBuilding2>".to_string(),
                    name: None,
                },
                Duration::from_secs(10),
            )
            .expect("broken LoadDB XML must recover cleanly via arc_new_build");
        assert!(bad_pob_load.error.is_some());
        println!("C5 Malformed PoB2 XML imports handled cleanly: pre={:?} | post={:?}", bad_pob_xml.error, bad_pob_load.error);

        // Subsequent export_build and sync_character MUST work cleanly!
        let healed = handle
            .sync_character(input.clone(), false, Duration::from_secs(15))
            .expect("sync_character after failed import must heal cleanly");
        assert_eq!(healed.metrics.fire_res, 63);
        let exported = handle
            .export_build(true, Duration::from_secs(10))
            .expect("export_build after recovery must succeed");
        assert!(exported.error.is_none());
        let share_code = exported.share_code.expect("share_code");

        // M5: Roundtrip share code with injected whitespace/newlines!
        let wrapped_code = format!("  {}\n  {}  ", &share_code[..20], &share_code[20..]);
        let roundtrip = handle
            .import_build(
                PobImportRequest {
                    code_or_xml: wrapped_code,
                    name: Some("Whitespace Roundtrip".to_string()),
                },
                Duration::from_secs(15),
            )
            .expect("wrapped share_code import must succeed");
        assert!(roundtrip.error.is_none(), "roundtrip err: {:?}", roundtrip.error);
        assert_eq!(roundtrip.sheet.unwrap().metrics.fire_res, 63);

        // 8. 100-swap GC stress test + clean shutdown status check (C7)
        handle
            .sync_character(input.clone(), true, Duration::from_secs(15))
            .unwrap();
        let mem_before = handle.lua_memory_kb(Duration::from_secs(5)).unwrap();
        let t_stress = Instant::now();
        for i in 0..100 {
            let synth_ring = format!(
                "Item Class: Rings\nRarity: Rare\nStress Ring {i}\nSapphire Ring\n--------\nRequires: Level 20\n--------\nItem Level: 40\n--------\n+{}% to Cold Resistance\n--------\n+{} to maximum Life\n+{}% to Lightning Resistance",
                20 + (i % 15),
                30 + (i % 40),
                10 + (i % 25)
            );
            let res = handle
                .compare_item(
                    PobItemCompareRequest {
                        raw_text: synth_ring,
                        slot_name: Some("Ring 1".to_string()),
                        simulate_fair_sockets: false,
                    },
                    Duration::from_secs(10),
                )
                .unwrap();
            assert!(res.error.is_none());
        }
        let stress_ms = t_stress.elapsed().as_millis();
        let mem_after = handle.lua_memory_kb(Duration::from_secs(5)).unwrap();
        let mem_growth_kb = mem_after - mem_before;
        println!(
            "100 uncached swaps: {} ms ({:.1} ms/swap) | Lua heap: {:.0} KB -> {:.0} KB ({:+.0} KB)",
            stress_ms,
            stress_ms as f64 / 100.0,
            mem_before,
            mem_after,
            mem_growth_kb
        );
        assert!(mem_growth_kb < 15_000.0);

        // 8b. R2 Weapon 2 sync regression check: Bow + Quiver must equip BOTH Weapon 1 and Weapon 2 without error!
        let mut bow_input = input.clone();
        bow_input.equipped_gear.insert(
            "Weapon 1".to_string(),
            "Item Class: Bows\nRarity: Rare\nWind Piercer\nShortbow\n--------\nItem Level: 35\n--------\n60% increased Physical Damage\n12% increased Attack Speed".to_string(),
        );
        bow_input.equipped_gear.insert(
            "Weapon 2".to_string(),
            "Item Class: Quivers\nRarity: Rare\nFeather Fletch\nBroadhead Quiver\n--------\nItem Level: 35\n--------\nAdds 4 to 8 Physical Damage to Attacks\n+40 to maximum Life".to_string(),
        );
        let bow_sheet = handle
            .sync_character(bow_input, true, Duration::from_secs(15))
            .expect("R2: Bow + Quiver sync_character must succeed");
        assert!(
            bow_sheet.equipped_slots.contains_key("Weapon 2"),
            "R2: Weapon 2 Quiver must be equipped alongside Bow"
        );

        handle.shutdown();
        let final_st = handle.status();
        assert!(!final_st.ready && !final_st.booting, "C7: shutdown must clear ready & booting flags immediately");
    }

    #[test]
    fn v51_pass1_runes_anoints_nodepower_breakpoints_and_config() {
        let handle = PoBEngineHandle::spawn(None);
        handle
            .wait_until_ready(Duration::from_secs(30))
            .expect("warm worker boot");

        let mut input = sample_cnvert_input();
        // Give Weapon 1 two Iron Runes so Fair Compare on an unsocketed drop is clearly demonstrated!
        input.equipped_gear.insert(
            "Weapon 1".to_string(),
            "Item Class: Crossbows\nRarity: Rare\nRuned Fang\nDyad Crossbow\n--------\nSockets: S S\n--------\nItem Level: 39\n--------\n40% increased Physical Damage (rune)\n--------\n80% increased Physical Damage\n14% increased Attack Speed\n+2 to Level of all Projectile Skills".to_string(),
        );
        // Add a 30-Spirit buff so Spirit shortfall testing works
        input.skills.push(PobSkillGroupInput {
            label: "Herald of Thunder".to_string(),
            role: "buff".to_string(),
            enabled: true,
            include_in_full_dps: false,
            weapon_set: 0,
            gems: vec![PobGemInput {
                name: "Herald of Thunder".to_string(),
                game_id: None,
                level: 10,
                quality: 0,
                enabled: true,
                count: 1,
                ..Default::default()
            }],
        });

        let sheet = handle
            .sync_character(input.clone(), true, Duration::from_secs(15))
            .expect("sync must succeed");
        assert!(sheet.weapon_2_locked, "2H Crossbow must report weapon_2_locked=true");
        assert!(!sheet.active_slots.is_empty());
        assert!(!sheet.skills.is_empty());

        // 1. Breakpoint warnings: Real endgame Gemini Crossbow (Lv 78, 89 Str, 89 Dex) triggers Level + Str/Dex shortfall warnings!
        let high_req_xbow = "Item Class: Crossbows\nRarity: Rare\nTitan Repeater\nGemini Crossbow\n--------\nRequires: Level 78, 89 Str, 89 Dex\n--------\nItem Level: 79\n--------\n140% increased Physical Damage\n20% increased Attack Speed";
        let cmp_req = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: high_req_xbow.to_string(),
                    slot_name: None,
                    simulate_fair_sockets: true,
                },
                Duration::from_secs(15),
            )
            .expect("high-req compare must succeed");
        let best_req = cmp_req.best.as_ref().expect("best delta");
        println!("Breakpoint warnings: {:?}", best_req.warnings);
        assert!(
            best_req.warnings.iter().any(|w| w.contains("Requires Level 78")),
            "Must flag level requirement shortfall"
        );
        assert!(
            best_req.warnings.iter().any(|w| w.contains("Str") || w.contains("Dex")),
            "Must flag attribute requirement shortfall"
        );

        // 2. Fair-Compare Rune/Socket Simulation: Unsocketed drop vs 2-rune equipped Crossbow!
        let unsocketed_drop = "Item Class: Crossbows\nRarity: Rare\nFresh Drop\nDyad Crossbow\n--------\nItem Level: 39\n--------\n95% increased Physical Damage\n14% increased Attack Speed\n+2 to Level of all Projectile Skills";
        let cmp_fair = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: unsocketed_drop.to_string(),
                    slot_name: None,
                    simulate_fair_sockets: true,
                },
                Duration::from_secs(15),
            )
            .expect("fair compare must succeed");
        let raw_dps = cmp_fair.best.as_ref().unwrap().clear_dps_pct;
        let fc = cmp_fair
            .fair_compare
            .as_ref()
            .expect("unsocketed crossbow drop must produce fairCompare simulation!");
        println!(
            "Fair Compare: raw={:+.1}% DPS -> with {} ({:?}) = {:+.1}% DPS ({}ms)",
            raw_dps, fc.simulated_sockets, fc.added_runes, fc.delta.clear_dps_pct, cmp_fair.calc_ms
        );
        assert_eq!(fc.simulated_sockets, 2);
        assert_eq!(fc.added_runes.len(), 2);
        assert!(
            fc.delta.clear_dps_pct > raw_dps + 5.0,
            "Fair-compare runes must lift unsocketed crossbow DPS substantially (raw={raw_dps}, fair={})",
            fc.delta.clear_dps_pct
        );

        // 3. Rune & Soul Core Advisor across equipped gear
        let runes = handle
            .recommend_runes(
                PobRuneAdvisorRequest {
                    mode: "balanced".to_string(),
                    slot_name: None,
                    limit: Some(12),
                },
                Duration::from_secs(20),
            )
            .expect("recommend_runes must succeed");
        println!(
            "Rune Advisor: evaluated={} recs={} in {}ms | top={:?}",
            runes.evaluated_count,
            runes.recommendations.len(),
            runes.calc_ms,
            runes.recommendations.first().map(|r| (&r.slot_name, &r.rune_name, r.composite_score))
        );
        assert!(runes.evaluated_count > 10);
        assert!(!runes.recommendations.is_empty());

        // 4. Amulet Anoint Ranker (all ~500 PoE 2 Distilled Emotion notables!)
        let anoints = handle
            .rank_anoints(
                PobAnointRankRequest {
                    mode: "balanced".to_string(),
                    limit: Some(10),
                },
                Duration::from_secs(25),
            )
            .expect("rank_anoints must succeed");
        println!(
            "Anoint Ranker: evaluated={} top10 in {}ms | #1={:?}",
            anoints.evaluated_count,
            anoints.calc_ms,
            anoints.recommendations.first().map(|a| (&a.name, &a.recipe, a.clear_dps_pct, a.ehp_pct))
        );
        assert!(anoints.evaluated_count >= 300, "Must evaluate 300+ PoE 2 anoint notables");
        assert!(!anoints.recommendations.is_empty());
        assert_eq!(anoints.recommendations[0].recipe.len(), 3);

        // 5. Passive Tree Node Power
        let np = handle
            .compute_node_power(
                PobNodePowerRequest {
                    mode: "balanced".to_string(),
                    limit: Some(40),
                    node_ids: Vec::new(),
                    string_ids: Vec::new(),
                },
                Duration::from_secs(15),
            )
            .expect("compute_node_power must succeed");
        println!(
            "Node Power: evaluated={} returned={} in {}ms | #1={:?}",
            np.evaluated_count,
            np.nodes.len(),
            np.calc_ms,
            np.nodes.first().map(|n| (&n.name, n.clear_dps_pct, n.ehp_pct, n.normalized_power))
        );
        assert!(np.evaluated_count > 0);
        assert!(!np.nodes.is_empty());
        assert!(np.nodes[0].normalized_power >= 0.0 && np.nodes[0].normalized_power <= 1.0);

        // 6. Extended Combat Config — C3 isolated verification of Rage, Exposure, Armour Broken, Shock, Tailwind!
        let base_dps = sheet.metrics.combined_dps;

        // 6a. Isolated Rage = 30 ALONE must increase Attack DPS via Condition:CanGainRage
        let mut rage_cfg = input.config.clone();
        rage_cfg.rage = Some(30);
        let rage_sheet = handle
            .update_config(rage_cfg, Duration::from_secs(15))
            .expect("isolated Rage config must succeed");
        println!(
            "C3 Isolated Rage(30): {:.1} -> {:.1} (+{:.1}%)",
            base_dps,
            rage_sheet.metrics.combined_dps,
            (rage_sheet.metrics.combined_dps / base_dps.max(1.0) - 1.0) * 100.0
        );
        assert!(
            rage_sheet.metrics.combined_dps > base_dps * 1.15,
            "C3: Rage 30 ALONE must grant substantial More Attack Damage (base={base_dps}, rage={})",
            rage_sheet.metrics.combined_dps
        );

        // 6b. Isolated Armour Broken ALONE must increase Physical Hit DPS against boss/armoured enemy
        let mut ab_cfg = input.config.clone();
        ab_cfg.enemy_armour_broken = true;
        let ab_sheet = handle
            .update_config(ab_cfg, Duration::from_secs(15))
            .expect("isolated Armour Broken config must succeed");
        println!(
            "C3 Isolated ArmourBroken: {:.1} -> {:.1} (+{:.1}%)",
            base_dps,
            ab_sheet.metrics.combined_dps,
            (ab_sheet.metrics.combined_dps / base_dps.max(1.0) - 1.0) * 100.0
        );
        assert!(
            ab_sheet.metrics.combined_dps > base_dps,
            "C3: Armour Broken ALONE must increase Physical Hit DPS (base={base_dps}, ab={})",
            ab_sheet.metrics.combined_dps
        );

        // 6c. Isolated Lightning Exposure ALONE (against Boss with Lightning resist & Lightning attack)
        let mut light_input = input.clone();
        light_input.equipped_gear.insert(
            "Weapon 1".to_string(),
            "Item Class: Crossbows\nRarity: Rare\nStorm Bolt\nDyad Crossbow\n--------\nItem Level: 45\n--------\nAdds 40 to 120 Lightning Damage\n14% increased Attack Speed".to_string(),
        );
        light_input.config.enemy_is_boss = "Boss".to_string();
        let light_base = handle
            .sync_character(light_input.clone(), true, Duration::from_secs(15))
            .expect("lightning base sync");
        let mut exp_cfg = light_input.config.clone();
        exp_cfg.enemy_lightning_exposure = true;
        let exp_sheet = handle
            .update_config(exp_cfg, Duration::from_secs(15))
            .expect("isolated Lightning Exposure must succeed");
        println!(
            "C3 Isolated Lightning Exposure: {:.1} -> {:.1} (+{:.1}%)",
            light_base.metrics.combined_dps,
            exp_sheet.metrics.combined_dps,
            (exp_sheet.metrics.combined_dps / light_base.metrics.combined_dps.max(1.0) - 1.0) * 100.0
        );
        assert!(
            exp_sheet.metrics.combined_dps > light_base.metrics.combined_dps * 1.05,
            "C3: Lightning Exposure ALONE must lower boss lightning res & boost DPS (base={}, exp={})",
            light_base.metrics.combined_dps,
            exp_sheet.metrics.combined_dps
        );

        // 6d. Combined extended combat config round-trip
        handle
            .sync_character(input.clone(), true, Duration::from_secs(15))
            .unwrap();
        let mut ext_cfg = input.config.clone();
        ext_cfg.enemy_shocked = true;
        ext_cfg.shock_effect = Some(40);
        ext_cfg.enemy_armour_broken = true;
        ext_cfg.tailwind_stacks = Some(10);
        ext_cfg.rage = Some(30);
        ext_cfg.use_frenzy_charges = true;
        ext_cfg.frenzy_charges = Some(3);
        let cfg_sheet = handle
            .update_config(ext_cfg, Duration::from_secs(15))
            .expect("extended combat config update must succeed");
        println!(
            "Extended Config DPS: {:.1} -> {:.1} | shock={:?} tailwind={:?} rage={:?} frenzy={}",
            base_dps,
            cfg_sheet.metrics.combined_dps,
            cfg_sheet.config.shock_effect,
            cfg_sheet.config.tailwind_stacks,
            cfg_sheet.config.rage,
            cfg_sheet.config.use_frenzy_charges
        );
        assert!(cfg_sheet.metrics.combined_dps > base_dps, "Shock 40% + Tailwind + Rage must increase DPS");
        assert_eq!(cfg_sheet.config.shock_effect, Some(40));
        assert_eq!(cfg_sheet.config.tailwind_stacks, Some(10));
        assert_eq!(cfg_sheet.config.rage, Some(30));
        assert!(cfg_sheet.config.use_frenzy_charges);
        assert!(cfg_sheet.config.enemy_armour_broken);

        // 7. C4: includeInFullDPS exact serde casing + round-trip through skills list
        let mut c4_input = input.clone();
        c4_input.skills[0].include_in_full_dps = true;
        let serialized_skill = serde_json::to_string(&c4_input.skills[0]).unwrap();
        assert!(
            serialized_skill.contains("\"includeInFullDPS\":true"),
            "C4: include_in_full_dps must serialize as includeInFullDPS, got: {serialized_skill}"
        );
        let c4_sheet = handle
            .sync_character(c4_input, true, Duration::from_secs(15))
            .expect("C4 sync must succeed");
        assert!(
            c4_sheet.skills[0].include_in_full_dps,
            "C4: includeInFullDPS must round-trip as true from Lua get_character_sheet"
        );

        // 8. C1: Weapon Set II Boss skill must evaluate armed (via Weapon 1 Swap mirroring) and yield real boss_dps_pct!
        let mut ws2_input = input.clone();
        ws2_input.skills.push(PobSkillGroupInput {
            label: "Weapon Set II Boss".to_string(),
            role: "boss".to_string(),
            enabled: true,
            include_in_full_dps: false,
            weapon_set: 2,
            gems: vec![PobGemInput {
                name: "High Velocity Rounds".to_string(),
                game_id: None,
                level: 10,
                quality: 0,
                enabled: true,
                count: 1,
                ..Default::default()
            }],
        });
        let ws2_sheet = handle
            .sync_character(ws2_input, true, Duration::from_secs(15))
            .expect("C1 Weapon Set II sync must succeed");
        let ws2_boss_dps = ws2_sheet.boss_dps.unwrap_or(0.0);
        assert!(
            ws2_boss_dps > 100.0,
            "C1: Weapon Set II Boss skill must evaluate armed (got boss_dps={:?})",
            ws2_sheet.boss_dps
        );
        let stronger_xbow = "Item Class: Crossbows\nRarity: Rare\nBoss Wrecker\nDyad Crossbow\n--------\nItem Level: 45\n--------\n160% increased Physical Damage\n25% increased Attack Speed\n+3 to Level of all Projectile Skills";
        let ws2_cmp = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: stronger_xbow.to_string(),
                    slot_name: Some("Weapon 1".to_string()),
                    simulate_fair_sockets: false,
                },
                Duration::from_secs(15),
            )
            .expect("C1 Weapon Set II compare must succeed");
        let ws2_best = ws2_cmp.best.as_ref().expect("best delta");
        let ws2_boss_pct = ws2_best.boss_dps_pct.unwrap_or(0.0);
        println!(
            "C1 Weapon Set II Boss Compare: boss_dps={:.1} | clear_pct={:+.1}% boss_pct={:+.1}%",
            ws2_boss_dps, ws2_best.clear_dps_pct, ws2_boss_pct
        );
        assert!(
            ws2_boss_pct > 5.0,
            "C1: Comparing stronger Crossbow must yield positive boss_dps_pct for Set II boss skill (got {:?})",
            ws2_best.boss_dps_pct
        );

        // 9. C5: Spell Staff must simulate 2 sockets AND Fair Compare must never stack two limit=1 AncientAugment runes
        let staff_raw = "Item Class: Staves\nRarity: Rare\nArcane Spire\nAshen Staff\n--------\nItem Level: 50\n--------\n+2 to Level of all Spell Skills\n60% increased Spell Damage\n20% increased Cast Speed";
        let staff_cmp = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: staff_raw.to_string(),
                    slot_name: None,
                    simulate_fair_sockets: true,
                },
                Duration::from_secs(15),
            )
            .expect("C5 Spell Staff fair compare must succeed");
        if let Some(sfc) = staff_cmp.fair_compare.as_ref() {
            println!(
                "C5 Spell Staff Fair Compare: sockets={} runes={:?}",
                sfc.simulated_sockets, sfc.added_runes
            );
            assert_eq!(sfc.simulated_sockets, 2, "C5: Spell Staff must have 2 natural sockets");
        } else {
            panic!("C5: Unsocketed Spell Staff must produce fair_compare with 2 sockets");
        }

        handle.shutdown();
    }

    #[test]
    fn v52_pass2_gate2_failed_boot_recovers_via_reload_bundle() {
        let broken_dir = std::env::temp_dir().join(format!(
            "arc-pob2-broken-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&broken_dir);
        std::fs::create_dir_all(broken_dir.join("src")).unwrap();
        // Corrupt HeadlessWrapper.lua triggers initial boot error
        std::fs::write(broken_dir.join("src/HeadlessWrapper.lua"), "not valid lua @@@").unwrap();

        let handle = PoBEngineHandle::spawn(Some(broken_dir.clone()));
        // Wait briefly for initial boot failure to settle
        let deadline = Instant::now() + Duration::from_secs(5);
        while handle.status().booting && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(25));
        }
        let st_fail = handle.status();
        assert!(!st_fail.ready, "Broken bundle must not mark engine ready");
        assert!(st_fail.error.is_some(), "Broken bundle must record boot error");

        // Gate #2 CRITICAL-3: Worker MUST still accept ReloadBundle and recover cleanly!
        let real_bundle = resolve_bundled_pob2_dir().expect("bundled pob2-runtime present");
        let st_ok = handle
            .reload_bundle(Some(real_bundle), Duration::from_secs(25))
            .expect("ReloadBundle MUST recover worker after initial boot failure");
        assert!(st_ok.ready, "Recovered worker must be ready");
        assert_eq!(st_ok.reload_gen, 1);
        assert!(st_ok.error.is_none());

        handle.shutdown();
        let _ = std::fs::remove_dir_all(&broken_dir);
    }

    #[test]
    fn v60_math_engine_mana_spirit_shockburst_distance_anoint_and_json_import() {
        let handle = PoBEngineHandle::spawn(None);
        handle
            .wait_until_ready(Duration::from_secs(30))
            .expect("warm worker boot");

        // (d) Verify default PobCombatConfig has full_mana = false and enemy_distance = 40 (4.0m)
        let def_cfg = PobCombatConfig::default();
        assert!(!def_cfg.full_mana, "Default full_mana must be false");
        assert_eq!(def_cfg.enemy_distance, 40, "Default enemy_distance must be 40 (4.0m)");

        // Build a Lv 82 Endgame Gemling with Lv 18 Rapid Shot (+ Close Combat II for distance check),
        // Lv 18 Q20 Shockburst Shards (+ Close Combat II) as Boss,
        // and 4x 30-Spirit buffs exercising real PoE 2 1.0 reservationMultiplier supports:
        // Find Weakness (120% = +6 on Herald of Thunder AND +6 via Wind Dancer's sibling Gale Force),
        // Dialla's Desire (90% = -3 on Charge Regulation), and Charge Profusion II (manaMultiplier only, +0)!
        let mut gear = BTreeMap::new();
        gear.insert(
            "Weapon 1".to_string(),
            "Item Class: Crossbows\nRarity: Rare\nOverdrive Repeater\nIntricate Crossbow\n--------\nQuality: +20% (augmented)\nSockets: S S\n--------\nItem Level: 82\n--------\n40% increased Physical Damage (rune)\n--------\n140% increased Physical Damage\nAdds 24 to 55 Physical Damage\nAdds 15 to 95 Lightning Damage\n25% increased Attack Speed\n+2 to Level of all Projectile Skills".to_string(),
        );
        gear.insert(
            "Body Armour".to_string(),
            "Item Class: Body Armours\nRarity: Rare\nSpirit Vest\nWaxed Jacket\n--------\nItem Level: 80\n--------\n+100 to maximum Life\n+20 to Spirit\n+35% to Fire Resistance\n+35% to Cold Resistance\n+35% to Lightning Resistance".to_string(),
        );

        let make_gem = |name: &str, level: u32, quality: u32| PobGemInput {
            name: name.to_string(),
            game_id: None,
            level,
            quality,
            enabled: true,
            count: 1,
            ..Default::default()
        };

        let base_input = PobCharacterInput {
            class_name: "Mercenary".to_string(),
            ascendancy_name: "Gemling Legionnaire".to_string(),
            level: 82,
            passive_node_ids: Vec::new(),
            passive_string_ids: Vec::new(),
            passive_weapon_sets: BTreeMap::new(),
            attribute_overrides: BTreeMap::new(),
            passive_string_attr_overrides: BTreeMap::new(),
            quest_reward_node_ids: Vec::new(),
            variant_overrides: BTreeMap::new(),
            equipped_gear: gear,
            skills: vec![
                PobSkillGroupInput {
                    label: "Rapid Shot".to_string(),
                    role: "clear".to_string(),
                    enabled: true,
                    include_in_full_dps: true,
                    weapon_set: 0,
                    gems: vec![
                        make_gem("Rapid Shot", 19, 0),
                        make_gem("Rapid Attacks II", 1, 0),
                        make_gem("Elemental Armament II", 1, 0),
                        make_gem("Close Combat II", 1, 0),
                        make_gem("Fork", 1, 0),
                    ],
                },
                PobSkillGroupInput {
                    label: "Shockburst Shards".to_string(),
                    role: "boss".to_string(),
                    enabled: true,
                    include_in_full_dps: false,
                    weapon_set: 0,
                    gems: vec![
                        make_gem("Shockburst Shards", 18, 20),
                        make_gem("Rapid Attacks II", 1, 0),
                        make_gem("Elemental Armament II", 1, 0),
                        make_gem("Close Combat II", 1, 0),
                    ],
                },
                PobSkillGroupInput {
                    label: "Herald of Thunder".to_string(),
                    role: "buff".to_string(),
                    enabled: true,
                    include_in_full_dps: false,
                    weapon_set: 0,
                    gems: vec![
                        make_gem("Herald of Thunder", 18, 0),
                        make_gem("Find Weakness", 1, 0),
                    ],
                },
                PobSkillGroupInput {
                    label: "Wind Dancer".to_string(),
                    role: "buff".to_string(),
                    enabled: true,
                    include_in_full_dps: false,
                    weapon_set: 0,
                    gems: vec![
                        make_gem("Wind Dancer", 18, 0),
                        make_gem("Find Weakness", 1, 0),
                    ],
                },
                PobSkillGroupInput {
                    label: "Combat Frenzy".to_string(),
                    role: "buff".to_string(),
                    enabled: true,
                    include_in_full_dps: false,
                    weapon_set: 0,
                    gems: vec![
                        make_gem("Combat Frenzy", 18, 0),
                        make_gem("Charge Profusion II", 1, 0),
                    ],
                },
                PobSkillGroupInput {
                    label: "Charge Regulation".to_string(),
                    role: "buff".to_string(),
                    enabled: true,
                    include_in_full_dps: false,
                    weapon_set: 0,
                    gems: vec![
                        make_gem("Charge Regulation", 18, 0),
                        make_gem("Dialla's Desire", 1, 0),
                    ],
                },
            ],
            config: PobCombatConfig {
                resistance_penalty: -60,
                auto_resistance_penalty: false,
                enemy_is_boss: "Boss".to_string(),
                enemy_level: Some(82),
                custom_mods: vec![
                    "+30 to Spirit".to_string(),
                    "+30 to Spirit".to_string(),
                    "+40 to Spirit".to_string(),
                ],
                ..Default::default()
            },
        };

        let sheet = handle
            .sync_character(base_input.clone(), true, Duration::from_secs(15))
            .expect("v6.0 baseline sync must succeed");

        println!(
            "v6.0 Baseline: Clear={} ({:.1} DPS @ dist={}, fullMana={}) | Mana: cost={:.1}, burn={:.1}/s, rec={:.1}/s, net={:+.1}/s | Spirit: {}/{} (strict reserved={}, unres={}, warn={:?}) | Boss={} merged={:?} (singleFrag={:?} x {:?} + pulse={:?})",
            sheet.clear_skill_name,
            sheet.metrics.combined_dps,
            sheet.config.enemy_distance,
            sheet.config.full_mana,
            sheet.metrics.mana_cost,
            sheet.metrics.mana_cost_per_sec,
            sheet.metrics.boss_mana_recovery,
            sheet.metrics.mana_sustain_net,
            sheet.metrics.spirit_unreserved,
            sheet.metrics.spirit,
            sheet.metrics.spirit_reserved_strict,
            sheet.metrics.spirit_unreserved_strict,
            sheet.metrics.spirit_headroom_warning,
            sheet.boss_skill_name.as_deref().unwrap_or("-"),
            sheet.boss_dps_merged,
            sheet.boss_dps_single_frag,
            sheet.boss_proj_count,
            sheet.boss_pulse_dps,
        );

        // (a) Real Rapid Shot Mana/sec > 100/s on Lv 17+ and drops >= 28% with Efficiency I
        assert!(
            sheet.metrics.mana_cost >= 8.0,
            "Rapid Shot Lv 18+ per-shot mana cost must be reconstructed (got {})",
            sheet.metrics.mana_cost
        );
        assert!(
            sheet.metrics.mana_cost_per_sec > 100.0,
            "Rapid Shot Lv 18+ sustained mana burn must exceed 100/s (got {:.1}/s)",
            sheet.metrics.mana_cost_per_sec
        );
        assert!(
            sheet.metrics.mana_sustain_net < 0.0,
            "Rapid Shot without Efficiency/leech should show negative mana sustain net (got {:.1}/s)",
            sheet.metrics.mana_sustain_net
        );

        let mut eff_input = base_input.clone();
        eff_input.skills[0].gems.push(make_gem("Efficiency I", 1, 0));
        let eff_sheet = handle
            .sync_character(eff_input, true, Duration::from_secs(15))
            .expect("Efficiency I sync must succeed");
        let drop_pct =
            (1.0 - (eff_sheet.metrics.mana_cost_per_sec / sheet.metrics.mana_cost_per_sec)) * 100.0;
        println!(
            "v6.0 Efficiency I: {:.1}/s -> {:.1}/s (drop {:.1}%)",
            sheet.metrics.mana_cost_per_sec, eff_sheet.metrics.mana_cost_per_sec, drop_pct
        );
        assert!(
            drop_pct >= 28.0,
            "Efficiency I must drop Rapid Shot Mana/sec by >= 28% (got {:.1}%: {:.1}/s -> {:.1}/s)",
            drop_pct,
            sheet.metrics.mana_cost_per_sec,
            eff_sheet.metrics.mana_cost_per_sec
        );

        // (b) Strict PoE 2 1.0 Spirit reservation honors ONLY real `reservationMultiplier` supports:
        // 36 (Herald + Find Weakness 120% = +6) + 36 (Wind Dancer + Find Weakness 120% via sibling Gale Force = +6)
        // + 30 (Combat Frenzy + Charge Profusion II manaMultiplier-only = +0) + 27 (Charge Regulation + Dialla's Desire 90% = -3)
        // = 129 / 120 -> -9 overcap!
        assert_eq!(sheet.metrics.spirit, 120);
        assert_eq!(
            sheet.metrics.spirit_reserved_strict, 129,
            "Strict Spirit must honor Find Weakness 1.20x (+6 x2) & Dialla's Desire 0.90x (-3), while NOT inflating Charge Profusion II -> 129"
        );
        assert_eq!(
            sheet.metrics.spirit_unreserved_strict, -9,
            "Strict unreserved Spirit must report -9 overcap (got {})",
            sheet.metrics.spirit_unreserved_strict
        );
        assert!(
            sheet
                .metrics
                .spirit_headroom_warning
                .as_deref()
                .unwrap_or("")
                .contains("overcap"),
            "Strict Spirit headroom warning must flag overcap, got: {:?}",
            sheet.metrics.spirit_headroom_warning
        );

        // Verify manaMultiplier-only supports (Charge Profusion II & Surprise Attack) NEVER falsely inflate Spirit in PoE 2 1.0,
        // and verify Dialla's Desire (90% = -3 Sp) reduces reservation cleanly in isolation (120 -> 117 / +3 free)!
        let mut no_res_mult_input = base_input.clone();
        no_res_mult_input.skills[2].gems = vec![make_gem("Herald of Thunder", 18, 0)];
        no_res_mult_input.skills[3].gems = vec![
            make_gem("Wind Dancer", 18, 0),
            make_gem("Surprise Attack", 1, 0),
        ];
        no_res_mult_input.skills[4].gems = vec![
            make_gem("Combat Frenzy", 18, 0),
            make_gem("Charge Profusion II", 1, 0),
        ];
        no_res_mult_input.skills[5].gems = vec![make_gem("Charge Regulation", 18, 0)];
        let clean_sp_sheet = handle
            .sync_character(no_res_mult_input.clone(), true, Duration::from_secs(15))
            .expect("manaMultiplier-only Spirit check sync must succeed");
        assert_eq!(
            clean_sp_sheet.metrics.spirit_reserved_strict, 120,
            "Charge Profusion II & Surprise Attack (manaMultiplier only, NO reservationMultiplier) must NOT inflate Spirit (expected 120, got {})",
            clean_sp_sheet.metrics.spirit_reserved_strict
        );
        assert_eq!(clean_sp_sheet.metrics.spirit_unreserved_strict, 0);

        let mut dialla_only_input = no_res_mult_input;
        dialla_only_input.skills[5]
            .gems
            .push(make_gem("Dialla's Desire", 1, 0));
        let dialla_sheet = handle
            .sync_character(dialla_only_input, true, Duration::from_secs(15))
            .expect("Dialla's Desire 90% Spirit check sync must succeed");
        assert_eq!(
            dialla_sheet.metrics.spirit_reserved_strict, 117,
            "Dialla's Desire (90% reservationMultiplier) must reduce 30 Sp -> 27 Sp (total 117/120), got {}",
            dialla_sheet.metrics.spirit_reserved_strict
        );
        assert_eq!(dialla_sheet.metrics.spirit_unreserved_strict, 3);

        // (c) True Shockburst Shards Point-Blank Boss DPS: bossDpsMerged > bossDpsSingleFrag * 5
        let single_frag = sheet
            .boss_dps_single_frag
            .expect("Shockburst Shards must export boss_dps_single_frag");
        let pulse_dps = sheet
            .boss_pulse_dps
            .expect("Shockburst Shards must export boss_pulse_dps");
        let proj_count = sheet
            .boss_proj_count
            .expect("Shockburst Shards must export boss_proj_count");
        let merged = sheet
            .boss_dps_merged
            .expect("Shockburst Shards must export boss_dps_merged");
        assert!(single_frag > 0.0, "singleFrag DPS must be positive");
        assert!(pulse_dps > 0.0, "Pulse DPS (statSet=2) must be positive");
        assert!(
            proj_count >= 10,
            "Q20 Shockburst Shards must have >= 10 fragments (8 base + 2 from Q20), got {proj_count}"
        );
        assert!(
            merged > single_frag * 5.0,
            "Shockburst Shards merged DPS ({merged}) must exceed singleFrag * 5 ({})",
            single_frag * 5.0
        );
        assert!(
            (sheet.boss_dps.unwrap_or(0.0) - merged).abs() < 0.2,
            "sheet.boss_dps must equal boss_dps_merged for Shockburst Shards"
        );
        assert_eq!(sheet.metrics.boss_dps_merged, Some(merged));

        // Verify Clear vs Boss distance separation: Clear Rapid Shot at 4.0m (40) gets NO Close Combat II bonus,
        // whereas moving Clear to 1.2m (12) lifts Clear DPS substantially!
        let mut close_cfg = base_input.config.clone();
        close_cfg.enemy_distance = 12;
        handle
            .sync_character(base_input.clone(), true, Duration::from_secs(15))
            .unwrap();
        let close_sheet = handle
            .update_config(close_cfg, Duration::from_secs(15))
            .expect("update_config to 1.2m must succeed");
        println!(
            "v6.0 Distance Separation: Clear @ 4.0m = {:.1} DPS vs @ 1.2m = {:.1} DPS (+{:.1}%)",
            sheet.metrics.combined_dps,
            close_sheet.metrics.combined_dps,
            (close_sheet.metrics.combined_dps / sheet.metrics.combined_dps.max(1.0) - 1.0) * 100.0
        );
        assert!(
            close_sheet.metrics.combined_dps > sheet.metrics.combined_dps * 1.15,
            "Close Combat II must NOT inflate Clear DPS at default 4.0m distance!"
        );

        // (d) Anoint Ranker: Chakra of Thought must NOT hijack #1 on a mana-starved Rapid Shot build & carries manaWarning!
        handle
            .sync_character(base_input, true, Duration::from_secs(15))
            .unwrap();
        let anoints = handle
            .rank_anoints(
                PobAnointRankRequest {
                    mode: "balanced".to_string(),
                    limit: Some(500),
                },
                Duration::from_secs(25),
            )
            .expect("rank_anoints must succeed");
        assert!(!anoints.recommendations.is_empty());
        assert_ne!(
            anoints.recommendations[0].name, "Chakra of Thought",
            "Chakra of Thought must NOT hijack #1 anoint on a mana-starved Rapid Shot build!"
        );
        if let Some(chakra) = anoints
            .recommendations
            .iter()
            .find(|a| a.name == "Chakra of Thought")
        {
            println!(
                "v6.0 Chakra of Thought demoted: score={:.2}, warn={:?} (vs #1 {} score={:.2})",
                chakra.composite_score,
                chakra.mana_warning,
                anoints.recommendations[0].name,
                anoints.recommendations[0].composite_score
            );
            assert!(
                chakra
                    .mana_warning
                    .as_deref()
                    .unwrap_or("")
                    .contains("Drains Rapid Shot mana"),
                "Chakra of Thought must carry manaWarning, got: {:?}",
                chakra.mana_warning
            );
        }

        // (e) ARC_BRIDGE.import_character_json via PoBEngineHandle::import_character_json
        let sample_char_json = serde_json::json!({
            "character": {
                "name": "ArcTestMerc",
                "class": "Mercenary",
                "league": "Standard",
                "level": 42,
                "equipment": [
                    {
                        "inventoryId": "Ring",
                        "frameType": 2,
                        "name": "Storm Band",
                        "typeLine": "Ruby Ring",
                        "ilvl": 40,
                        "implicitMods": ["+25% to Fire Resistance"],
                        "explicitMods": ["+50 to maximum Life", "+20% to Cold Resistance"]
                    }
                ],
                "jewels": [],
                "skills": [],
                "passives": {
                    "hashes": [],
                    "specialisations": {},
                    "skill_overrides": {},
                    "jewel_data": {},
                    "quest_stats": []
                }
            }
        })
        .to_string();
        let imported = handle
            .import_character_json(sample_char_json)
            .expect("import_character_json must succeed");
        println!(
            "v6.0 import_character_json: ok={:?} name={:?} class={:?} lvl={:?} gear_keys={:?}",
            imported["ok"],
            imported["name"],
            imported["className"],
            imported["level"],
            imported["equippedGear"]
                .as_object()
                .map(|m| m.keys().collect::<Vec<_>>())
        );
        assert_eq!(imported["ok"], Value::Bool(true), "import_character_json err: {imported}");
        assert_eq!(imported["name"], Value::String("ArcTestMerc".to_string()));
        assert_eq!(imported["className"], Value::String("Mercenary".to_string()));
        assert_eq!(imported["level"].as_u64(), Some(42));
        assert!(
            imported["equippedGear"]["Ring 1"].is_string(),
            "Ring 1 must be imported from GGG equipment JSON"
        );
        assert!(
            imported["sheet"]["metrics"]["life"].as_i64().unwrap_or(0) > 100,
            "Imported character sheet must compute live PoB2 metrics"
        );

        handle.shutdown();
    }

    #[test]
    fn v70_waystone_metrics_and_craft_simulator_full_matrix() {
        let handle = PoBEngineHandle::spawn(None);
        handle
            .wait_until_ready(Duration::from_secs(30))
            .expect("warm worker boot");

        // ------------------------------------------------------------------
        // 1. Verify the 4 backwards-compatible Waystone Danger metrics
        // ------------------------------------------------------------------
        let mut input = sample_cnvert_input();
        input.config.custom_mods.push("Damage Penetrates 15% Lightning Resistance".to_string());
        let sheet_lpen = handle
            .sync_character(input.clone(), true, Duration::from_secs(15))
            .expect("sync baseline character (light pen)");
        assert!(
            sheet_lpen.metrics.ele_pen_max > 0.5 && sheet_lpen.metrics.ele_pen_max < 12.0,
            "15% Lightning Pen on Fire-dominant Rapid Shot must be share-weighted (got {})",
            sheet_lpen.metrics.ele_pen_max
        );
        input.config.custom_mods.pop();
        input.config.custom_mods.push("Damage Penetrates 15% Elemental Resistances".to_string());
        let sheet = handle
            .sync_character(input.clone(), true, Duration::from_secs(15))
            .expect("sync baseline character");
        println!(
            "v7.0 Waystone Metrics (Xbow): block={:.1}% esRech={:.1}/s elePenMax={:.1}% (lightPenWeighted={:.1}%) eleDpsShare={:.4}",
            sheet.metrics.block_chance,
            sheet.metrics.es_recharge_rate,
            sheet.metrics.ele_pen_max,
            sheet_lpen.metrics.ele_pen_max,
            sheet.metrics.ele_dps_share,
        );
        assert!(sheet.metrics.block_chance >= 0.0 && sheet.metrics.block_chance <= 100.0);
        assert!(
            sheet.metrics.es_recharge_rate > 0.0,
            "Character with Energy Shield gear must report positive es_recharge_rate (got {})",
            sheet.metrics.es_recharge_rate
        );
        assert!(
            sheet.metrics.ele_pen_max >= 14.5,
            "Custom 15% Elemental Pen must surface at full share weight in ele_pen_max (got {})",
            sheet.metrics.ele_pen_max
        );
        assert!(
            sheet.metrics.ele_dps_share > 0.25 && sheet.metrics.ele_dps_share <= 1.0,
            "Rapid Shot with Fire conversion + Cold/Light flat must have ele_dps_share in (0.25, 1.0] (got {})",
            sheet.metrics.ele_dps_share
        );

        // Verify Shield Block Chance > 0 on a Sword+Shield setup
        let mut shield_input = input.clone();
        shield_input.equipped_gear.insert(
            "Weapon 1".to_string(),
            "Item Class: One Hand Maces\nRarity: Normal\nWooden Club\n--------\nItem Level: 40".to_string(),
        );
        shield_input.equipped_gear.insert(
            "Weapon 2".to_string(),
            "Item Class: Shields\nRarity: Normal\nSplintered Tower Shield\n--------\nChance to Block: 25%\nArmour: 50\n--------\nItem Level: 40".to_string(),
        );
        let shield_sheet = handle
            .sync_character(shield_input, true, Duration::from_secs(15))
            .expect("sync shield character");
        assert!(
            shield_sheet.metrics.block_chance >= 20.0,
            "Tower Shield must produce block_chance >= 20% (got {})",
            shield_sheet.metrics.block_chance
        );

        // Restore Crossbow character for crafting tests
        handle
            .sync_character(input.clone(), true, Duration::from_secs(15))
            .expect("restore xbow character");

        // ------------------------------------------------------------------
        // 2. Real Ctrl+Alt+C Crossbow (2P / 2S -> 1 open Prefix, 1 open Suffix)
        // ------------------------------------------------------------------
        let xbow_ctrl_alt_c = r#"Item Class: Crossbows
Rarity: Rare
Storm Repeater
Bombard Crossbow
--------
Physical Damage: 68-174 (augmented)
Critical Hit Chance: 5.00%
Attacks per Second: 1.75
Reload Time: 0.72
--------
Requires: Level 58, 70 Str, 70 Dex
--------
Item Level: 79
--------
{ Prefix Modifier "Tyrannical" (Tier: 2) — Damage, Physical, Attack }
155(155-169)% increased Physical Damage
{ Prefix Modifier "Flaring" (Tier: 1) — Damage, Physical, Attack }
Adds 24(21-28) to 46(41-52) Physical Damage
{ Suffix Modifier "of Acclaim" (Tier: 2) — Attack, Speed }
18(17-19)% increased Attack Speed
{ Suffix Modifier "of the Bear" (Tier: 7) — Attribute }
+15(13-16) to Strength"#;

        // First call warms mod parse cache; second call (after config change) measures warm quick latency
        let xbow_cold = handle
            .analyze_craft(
                PobCraftAnalysisRequest {
                    raw_text: xbow_ctrl_alt_c.to_string(),
                    slot_name: Some("Weapon 1".to_string()),
                    mode: "quick".to_string(),
                },
                Duration::from_secs(10),
            )
            .expect("xbow craft analysis must succeed");
        assert!(xbow_cold.ok, "err={:?}", xbow_cold.error);
        assert!(xbow_cold.craftable);
        assert!(!xbow_cold.cached);
        assert!(!xbow_cold.inferred_affixes, "Ctrl+Alt+C must not set inferred_affixes");
        assert_eq!(xbow_cold.rarity, "RARE");
        assert_eq!(xbow_cold.item_level, 79);
        assert_eq!(xbow_cold.max_prefixes, 3);
        assert_eq!(xbow_cold.max_suffixes, 3);
        assert_eq!(xbow_cold.prefix_count, 2);
        assert_eq!(xbow_cold.suffix_count, 2);
        assert_eq!(xbow_cold.open_prefixes, 1);
        assert_eq!(xbow_cold.open_suffixes, 1);
        assert_eq!(xbow_cold.weight_mode, "estimated_pool");

        // Whittling target must be lowest-ilvl non-fractured explicit ("of the Bear", level 22!)
        let wt = xbow_cold
            .whittling_target
            .as_ref()
            .expect("whittling target must exist on Rare with 4 non-fractured mods");
        assert_eq!(
            wt.group, "Strength",
            "Lowest-ilvl mod on Crossbow must be Strength ('of the Bear' lvl 22), got {:?}",
            wt
        );

        // Verify ilvl breakpoints detected (ilvl 79 -> ilvl 80-83 unlocks exist on Crossbow!)
        assert!(
            !xbow_cold.ilvl_breakpoints.is_empty(),
            "ilvl 79 Crossbow should detect ilvl 80-83 breakpoints"
        );

        // Verify all key craft actions computed & order-statistic math holds: 1-of-6 >= 1-of-3 >= single draw
        let find_act = |res: &PobCraftAnalysisResult, id: &str| {
            res.actions.iter().find(|a| a.id == id).cloned()
        };
        let exalt = find_act(&xbow_cold, "exalt").expect("exalt action");
        let greater_ex = find_act(&xbow_cold, "greater_exalt").expect("greater_exalt action");
        let perfect_ex = find_act(&xbow_cold, "perfect_exalt").expect("perfect_exalt action");
        let sinistral = find_act(&xbow_cold, "sinistral_exalt").expect("sinistral_exalt action");
        let dextral = find_act(&xbow_cold, "dextral_exalt").expect("dextral_exalt action");
        let homog = find_act(&xbow_cold, "homogenising_exalt").expect("homogenising_exalt action");
        let _homog_gr = find_act(&xbow_cold, "homog_greater_exalt").expect("homog_greater_exalt action");
        let two_draw = find_act(&xbow_cold, "greater_exaltation_omen").expect("greater_exaltation_omen action");
        let _whittle = find_act(&xbow_cold, "whittling_chaos").expect("whittling_chaos action");
        let bone3 = find_act(&xbow_cold, "preserved_bone").expect("preserved_bone action");
        let echoes6 = find_act(&xbow_cold, "abyssal_echoes").expect("abyssal_echoes action");

        assert!(perfect_ex.ev_score >= exalt.ev_score - 0.05);
        assert!(greater_ex.ev_score >= exalt.ev_score - 0.05);
        assert!(two_draw.ev_score > exalt.ev_score, "2-draw Greater Exaltation EV must exceed single Exalt");
        assert!(
            echoes6.ev_score >= bone3.ev_score,
            "1-of-6 Abyssal Echoes EV ({}) must be >= 1-of-3 Bone EV ({})",
            echoes6.ev_score,
            bone3.ev_score
        );
        assert!(
            bone3.ev_score >= exalt.ev_score,
            "1-of-3 Abyssal Bone EV ({}) must be >= single Exalt EV ({})",
            bone3.ev_score,
            exalt.ev_score
        );
        assert!(sinistral.pool_size > 0 && dextral.pool_size > 0 && homog.pool_size > 0);
        // Occupied groups must NOT appear in exalt pool
        assert!(
            !xbow_cold.groups.iter().any(|g| g.pool == "normal" && g.group == "Strength"),
            "Already-occupied Strength group must be excluded from rollable groups"
        );

        // Verify cache HIT returns cached = true
        let xbow_cached = handle
            .analyze_craft(
                PobCraftAnalysisRequest {
                    raw_text: xbow_ctrl_alt_c.to_string(),
                    slot_name: Some("Weapon 1".to_string()),
                    mode: "quick".to_string(),
                },
                Duration::from_secs(10),
            )
            .expect("cached xbow craft analysis");
        assert!(xbow_cached.cached, "Second identical call must hit 64-entry LRU cache");

        // Bump build rev via update_config -> must invalidate craft cache AND measure warm latency
        let mut cfg2 = input.config.clone();
        cfg2.moving = true;
        handle.update_config(cfg2, Duration::from_secs(10)).expect("update_config");
        let xbow_warm = handle
            .analyze_craft(
                PobCraftAnalysisRequest {
                    raw_text: xbow_ctrl_alt_c.to_string(),
                    slot_name: Some("Weapon 1".to_string()),
                    mode: "quick".to_string(),
                },
                Duration::from_secs(10),
            )
            .expect("warm xbow craft analysis after config change");
        assert!(!xbow_warm.cached, "Config update must invalidate craft cache");
        println!(
            "v7.0 Warm Quick Xbow Craft: {} ms (evaluated={} groups, budgetCapped={}, Exalt EV={:+.2}%, Homog EV={:+.2}%, Bone 1-of-3={:+.2}%, Echoes 1-of-6={:+.2}%)",
            xbow_warm.elapsed_ms,
            xbow_warm.evaluated_groups,
            xbow_warm.budget_capped,
            exalt.ev_score,
            homog.ev_score,
            bone3.ev_score,
            echoes6.ev_score,
        );
        assert!(
            xbow_warm.elapsed_ms < 450,
            "Warm quick craft analysis must stay fast (~90ms uncontended, <450ms under 12-way debug test contention; got {} ms)",
            xbow_warm.elapsed_ms
        );

        // Verify Preview Slam (`preview_craft_mod`)
        let top_group = xbow_warm
            .groups
            .iter()
            .find(|g| g.pool == "normal" && g.max_delta_dps_pct > 0.5)
            .expect("must have at least one positive DPS rollable group on Crossbow");
        let prev = handle
            .preview_craft_mod(
                PobCraftPreviewRequest {
                    raw_text: xbow_ctrl_alt_c.to_string(),
                    slot_name: Some("Weapon 1".to_string()),
                    mod_id: top_group.top_mod_id.clone(),
                    mod_text: top_group.top_text.clone(),
                },
                Duration::from_secs(10),
            )
            .expect("preview_craft_mod must succeed");
        println!(
            "v7.0 Preview Slam [{}]: {} (newDps={:.1}, newEhp={:.1}, manaNet={:+.1}, {} ms)",
            prev.mod_id, prev.summary, prev.new_dps, prev.new_ehp, prev.new_mana_net, prev.elapsed_ms
        );
        assert!(prev.ok);
        assert!(prev.delta_dps_pct > 0.0, "Preview slam of top DPS mod must yield positive DPS delta");

        // ------------------------------------------------------------------
        // 3. Caster Wand — CRITICAL Lightning Lockout Blocks Fire/Cold/Chaos/Phys Spell Mods!
        // ------------------------------------------------------------------
        let wand_ctrl_alt_c = r#"Item Class: Wands
Rarity: Rare
Tempest Branch
Attuned Wand
--------
Item Level: 82
--------
Grants Skill: Level 18 Mana Drain
--------
{ Prefix Modifier "Storming" (Tier: 1) — Elemental, Lightning, Caster, Gem }
+4 to Level of all Lightning Spell Skills
{ Suffix Modifier "of Finesse" (Tier: 3) — Caster, Speed }
21(20-23)% increased Cast Speed"#;

        let wand_res = handle
            .analyze_craft(
                PobCraftAnalysisRequest {
                    raw_text: wand_ctrl_alt_c.to_string(),
                    slot_name: None,
                    mode: "quick".to_string(),
                },
                Duration::from_secs(10),
            )
            .expect("wand craft analysis");
        assert!(wand_res.ok && wand_res.craftable);
        assert_eq!(wand_res.prefix_count, 1);
        assert_eq!(wand_res.suffix_count, 1);
        assert!(
            wand_res.lockout_tags.contains(&"no_fire_spell_mods".to_string()),
            "Lightning Spell Skill mod on Wand MUST inject no_fire_spell_mods into lockout_tags, got {:?}",
            wand_res.lockout_tags
        );
        let fire_spell_leaked = wand_res.groups.iter().any(|g| {
            g.group.contains("FireSpell")
                || g.group.contains("ColdSpell")
                || g.group.contains("ChaosSpell")
                || g.group.contains("PhysicalSpell")
        });
        assert!(
            !fire_spell_leaked,
            "Caster element lockout MUST block all Fire/Cold/Chaos/Physical spell mods from rolling on Lightning Wand!"
        );

        // ------------------------------------------------------------------
        // 4. Fractured + Desecrated Ring (full mode: Bloodvials + Fractured Whittling Exclusion)
        // ------------------------------------------------------------------
        let ring_frac_des = r#"Item Class: Rings
Rarity: Rare
Dusk Loop
Ruby Ring
--------
Item Level: 82
--------
{ Implicit Modifier }
+25(20-30)% to Fire Resistance
--------
{ Fractured Prefix Modifier "Hale" (Tier: 13) — Resource, Life }
+15(10-19) to maximum Life
{ Prefix Modifier "Athlete's" (Tier: 4) — Resource, Life }
+65(60-79) to maximum Mana
{ Desecrated Suffix Modifier "of Ulaman" (Tier: 1) — Speed }
5(3-6)% increased Skill Speed
{ Suffix Modifier "of the Salamander" (Tier: 7) — Elemental, Fire, Resistance }
+13(11-15)% to Fire Resistance"#;

        let ring_res = handle
            .analyze_craft(
                PobCraftAnalysisRequest {
                    raw_text: ring_frac_des.to_string(),
                    slot_name: Some("Ring 1".to_string()),
                    mode: "full".to_string(),
                },
                Duration::from_secs(15),
            )
            .expect("ring full craft analysis");
        assert!(ring_res.ok && ring_res.craftable);
        assert!(ring_res.has_fractured, "Must detect Fractured mod");
        assert!(ring_res.desecrated, "Must detect Desecrated mod");
        // Whittling MUST NOT pick the lvl 1 Fractured Hale Life mod!
        let ring_wt = ring_res.whittling_target.as_ref().expect("whittling target on ring");
        assert_ne!(
            ring_wt.group, "IncreasedLife",
            "Fractured lvl 1 Life mod MUST be excluded from whittlingTarget!"
        );
        // Desecrated already present -> MUST NOT offer 2nd Preserved Bone!
        assert!(
            !ring_res.actions.iter().any(|a| a.id == "preserved_bone"),
            "Already-Desecrated Ring must block 2nd Abyssal Bone!"
        );
        // Full mode on Ring with open Suffix & !hasBloodmarked MUST include Bloodvials!
        assert!(
            !ring_res.bloodvials.is_empty(),
            "Ring with open Suffix in full mode must evaluate ModBloodmarked Bloodvials"
        );
        println!(
            "v7.0 Fractured+Desecrated Ring (full, {} ms): whittleTarget={} (lvl {}), bloodvials={}, essences={}",
            ring_res.elapsed_ms,
            ring_wt.group,
            ring_wt.level,
            ring_res.bloodvials.len(),
            ring_res.essences.len(),
        );

        // ------------------------------------------------------------------
        // 5. Unrevealed "Desecrated Prefix" Rare Ring
        // ------------------------------------------------------------------
        let unrev_ring = r#"Item Class: Rings
Rarity: Rare
Abyss Band
Ruby Ring
--------
Item Level: 82
--------
+25% to Fire Resistance
--------
+70 to maximum Life
+32% to Cold Resistance
Desecrated Prefix"#;
        let unrev_res = handle
            .analyze_craft(
                PobCraftAnalysisRequest {
                    raw_text: unrev_ring.to_string(),
                    slot_name: Some("Ring 1".to_string()),
                    mode: "quick".to_string(),
                },
                Duration::from_secs(10),
            )
            .expect("unrevealed desecrated ring");
        assert!(unrev_res.ok && unrev_res.craftable);
        assert!(unrev_res.has_unrevealed_desecrated);
        assert!(unrev_res.inferred_affixes, "Plain Ctrl+C must set inferred_affixes = true");
        assert_eq!(unrev_res.prefix_count, 2, "Life Prefix + Unrevealed Desecrated Prefix = 2 Prefixes");
        assert!(
            unrev_res.actions.iter().any(|a| a.id == "preserved_bone" || a.id == "abyssal_echoes"),
            "Unrevealed Desecrated item must compute 1-of-3 / 1-of-6 Unveil EV"
        );

        // ------------------------------------------------------------------
        // 6. Ruby Jewel (2P / 2S cap + ModJewel + LiquidEmotions in full mode)
        // ------------------------------------------------------------------
        let jewel_raw = r#"Item Class: Jewels
Rarity: Rare
Crimson Eye
Ruby
--------
Item Level: 80
--------
{ Prefix Modifier "Combat" (Tier: 1) — Damage, Attack }
10(8-12)% increased Attack Damage
{ Suffix Modifier "of Potency" (Tier: 1) — Damage, Critical }
15(12-18)% increased Critical Damage Bonus"#;
        let jewel_res = handle
            .analyze_craft(
                PobCraftAnalysisRequest {
                    raw_text: jewel_raw.to_string(),
                    slot_name: None,
                    mode: "full".to_string(),
                },
                Duration::from_secs(15),
            )
            .expect("jewel full craft analysis");
        assert!(jewel_res.ok && jewel_res.craftable);
        assert_eq!(jewel_res.base_type, "Jewel");
        assert_eq!(jewel_res.max_prefixes, 2);
        assert_eq!(jewel_res.max_suffixes, 2);
        assert_eq!(jewel_res.open_prefixes, 1);
        assert_eq!(jewel_res.open_suffixes, 1);
        assert!(!jewel_res.groups.is_empty(), "Ruby Jewel must resolve ModJewel pool");
        assert!(!jewel_res.emotions.is_empty(), "Ruby Jewel in full mode must evaluate LiquidEmotions");

        // ------------------------------------------------------------------
        // 7. Corrupted / Sanctified / Unique Lock Checks
        // ------------------------------------------------------------------
        let corrupted_raw = format!("{xbow_ctrl_alt_c}\n--------\nCorrupted");
        let corr_res = handle
            .analyze_craft(
                PobCraftAnalysisRequest {
                    raw_text: corrupted_raw,
                    slot_name: Some("Weapon 1".to_string()),
                    mode: "quick".to_string(),
                },
                Duration::from_secs(10),
            )
            .expect("corrupted item craft analysis");
        assert!(corr_res.ok);
        assert!(!corr_res.craftable, "Corrupted item MUST set craftable == false");
        assert!(corr_res.corrupted);
        assert!(corr_res.lock_reason.is_some());
        assert!(corr_res.actions.is_empty());

        let unique_raw = r#"Item Class: Rings
Rarity: Unique
Blistering Bond
Ruby Ring
--------
Item Level: 80
--------
+24% to Fire Resistance
--------
+40 to maximum Life
+24% to Fire Resistance"#;
        let uniq_res = handle
            .analyze_craft(
                PobCraftAnalysisRequest {
                    raw_text: unique_raw.to_string(),
                    slot_name: Some("Ring 1".to_string()),
                    mode: "full".to_string(),
                },
                Duration::from_secs(15),
            )
            .expect("unique item craft analysis");
        assert!(uniq_res.ok);
        assert!(!uniq_res.craftable, "Unique item MUST set craftable == false");
        assert!(!uniq_res.corrupted_pool.is_empty(), "Uncorrupted Unique must expose ModCorrupted Vaal outcomes");

        // ------------------------------------------------------------------
        // 8. Magic Armour EssenceDisplayDefences Placeholder Expansion
        // ------------------------------------------------------------------
        let magic_armour = r#"Item Class: Body Armours
Rarity: Magic
Stout Waxed Jacket
--------
Evasion Rating: 110
Energy Shield: 45
--------
Item Level: 75
--------
+70 to maximum Life"#;
        let magic_res = handle
            .analyze_craft(
                PobCraftAnalysisRequest {
                    raw_text: magic_armour.to_string(),
                    slot_name: Some("Body Armour".to_string()),
                    mode: "full".to_string(),
                },
                Duration::from_secs(15),
            )
            .expect("magic armour full craft analysis");
        assert!(magic_res.ok && magic_res.craftable);
        assert_eq!(magic_res.max_prefixes, 1);
        assert_eq!(magic_res.max_suffixes, 1);
        let enh_ess = magic_res
            .essences
            .iter()
            .find(|e| e["name"].as_str().unwrap_or("").contains("Essence of Enhancement"))
            .expect("Magic Body Armour must evaluate Essence of Enhancement");
        println!("v7.0 Magic Armour EssenceDisplayDefences expanded: {enh_ess}");
        assert!(
            enh_ess["modText"].as_str().unwrap_or("").contains("Evasion and Energy Shield"),
            "EssenceDisplayDefences must expand to Evasion and Energy Shield on Waxed Jacket (dex_int_armour), got {enh_ess}"
        );
        assert!(
            enh_ess["evEhpPct"].as_f64().unwrap_or(0.0) > 0.0,
            "Expanded EssenceDisplayDefences must produce real non-zero PoB2 eHP gain!"
        );

        // ------------------------------------------------------------------
        // 9. Sanctified, Mirrored, Flask (1P/1S), and 6-mod Rare (Whittling only)
        // ------------------------------------------------------------------
        let sanct_res = handle
            .analyze_craft(
                PobCraftAnalysisRequest {
                    raw_text: format!("{xbow_ctrl_alt_c}\n--------\nSanctified"),
                    slot_name: Some("Weapon 1".to_string()),
                    mode: "full".to_string(),
                },
                Duration::from_secs(10),
            )
            .expect("sanctified item");
        assert!(sanct_res.ok && !sanct_res.craftable && sanct_res.sanctified);
        assert!(sanct_res.corrupted_pool.is_empty(), "Sanctified item must lock Vaal outcomes too");

        let mirror_res = handle
            .analyze_craft(
                PobCraftAnalysisRequest {
                    raw_text: format!("{xbow_ctrl_alt_c}\n--------\nMirrored"),
                    slot_name: Some("Weapon 1".to_string()),
                    mode: "quick".to_string(),
                },
                Duration::from_secs(10),
            )
            .expect("mirrored item");
        assert!(mirror_res.ok && !mirror_res.craftable && mirror_res.mirrored);

        let flask_raw = r#"Item Class: Life Flasks
Rarity: Magic
Dense Ultimate Life Flask
--------
Item Level: 75
--------
{ Prefix Modifier "Dense" (Tier: 6) — Flask }
44(41-45)% increased Recovery rate"#;
        let flask_res = handle
            .analyze_craft(
                PobCraftAnalysisRequest {
                    raw_text: flask_raw.to_string(),
                    slot_name: None,
                    mode: "quick".to_string(),
                },
                Duration::from_secs(10),
            )
            .expect("magic flask");
        assert!(flask_res.ok && flask_res.craftable);
        assert_eq!(flask_res.max_prefixes, 1);
        assert_eq!(flask_res.max_suffixes, 1);
        assert_eq!(flask_res.open_prefixes, 0);
        assert_eq!(flask_res.open_suffixes, 1);
        assert!(flask_res.actions.iter().any(|a| a.id == "augment"));
        assert!(!flask_res.actions.iter().any(|a| a.id == "exalt" || a.id == "regal"));

        handle.shutdown();
    }

    #[test]
    fn v702_minion_dps_and_tree_respec_optimizer() {
        let handle = PoBEngineHandle::spawn(None);
        handle
            .wait_until_ready(Duration::from_secs(30))
            .expect("warm worker boot");

        // 1. Minion Witch with Rattling Sceptre + Skeletal Arsonist must report positive Minion DPS
        let mut gear = BTreeMap::new();
        gear.insert(
            "Weapon 1".to_string(),
            r#"Item Class: Sceptres
Rarity: Rare
Mind Knell
Rattling Sceptre
--------
Spirit: 100
--------
Requires: Level 48
--------
Item Level: 73
--------
Grants Skill: Level 16 Skeletal Warrior Minion
+124 to maximum Mana
+3 to Level of all Minion Skills
Minions have 32% increased maximum Life"#
                .to_string(),
        );
        let input = PobCharacterInput {
            class_name: "Witch".to_string(),
            ascendancy_name: "Infernalist".to_string(),
            level: 55,
            passive_node_ids: Vec::new(),
            passive_string_ids: Vec::new(),
            passive_weapon_sets: BTreeMap::new(),
            attribute_overrides: BTreeMap::new(),
            passive_string_attr_overrides: BTreeMap::new(),
            quest_reward_node_ids: Vec::new(),
            variant_overrides: BTreeMap::new(),
            equipped_gear: gear,
            skills: vec![PobSkillGroupInput {
                label: "Skeletal Arsonist".to_string(),
                role: "clear".to_string(),
                enabled: true,
                include_in_full_dps: true,
                weapon_set: 0,
                gems: vec![
                    PobGemInput {
                        name: "Skeletal Arsonist".to_string(),
                        game_id: None,
                        level: 14,
                        quality: 0,
                        enabled: true,
                        count: 4,
                        ..Default::default()
                    },
                    PobGemInput {
                        name: "Martial Tempo".to_string(),
                        game_id: None,
                        level: 1,
                        quality: 0,
                        enabled: true,
                        count: 1,
                        ..Default::default()
                    },
                ],
            }],
            config: PobCombatConfig::default(),
        };

        let sheet = handle
            .sync_character(input, true, Duration::from_secs(20))
            .expect("Minion Witch sync_character must succeed");
        assert!(
            sheet.metrics.combined_dps > 10.0,
            "Minion Witch must report positive Minion CombinedDPS (got {})",
            sheet.metrics.combined_dps
        );
        assert!(
            sheet.metrics.is_minion_dps,
            "Minion Witch sheet must flag is_minion_dps = true"
        );

        let np_minion = handle
            .compute_node_power(
                PobNodePowerRequest {
                    mode: "dps".to_string(),
                    limit: Some(40),
                    node_ids: Vec::new(),
                    string_ids: Vec::new(),
                },
                Duration::from_secs(20),
            )
            .expect("Minion compute_node_power must succeed");
        assert!(np_minion.is_minion_dps, "NodePower must propagate is_minion_dps");
        assert!(!np_minion.nodes.is_empty(), "Must discover reachable nodes up to 5 hops");
        assert!(
            np_minion.nodes.iter().any(|n| n.hops >= 2 && !n.path_node_ids.is_empty()),
            "5-hop BFS must include multi-hop Notables with pathNodeIds"
        );
        assert!(
            np_minion.nodes.iter().any(|n| n.clear_dps_pct > 0.5),
            "Minion nodes near Witch start must yield positive Minion DPS gains!"
        );

        // 2. Build with allocated nodes must produce real refundCandidates (respec advisor)
        let mut alloc_ids: Vec<u32> = Vec::new();
        for n in np_minion.nodes.iter().take(3) {
            for pid in &n.path_node_ids {
                if !alloc_ids.contains(pid) {
                    alloc_ids.push(*pid);
                }
            }
        }
        let input2 = PobCharacterInput {
            class_name: "Witch".to_string(),
            ascendancy_name: "Infernalist".to_string(),
            level: 55,
            passive_node_ids: alloc_ids,
            passive_string_ids: Vec::new(),
            passive_weapon_sets: BTreeMap::new(),
            attribute_overrides: BTreeMap::new(),
            passive_string_attr_overrides: BTreeMap::new(),
            quest_reward_node_ids: Vec::new(),
            variant_overrides: BTreeMap::new(),
            equipped_gear: BTreeMap::new(),
            skills: vec![PobSkillGroupInput {
                label: "Skeletal Arsonist".to_string(),
                role: "clear".to_string(),
                enabled: true,
                include_in_full_dps: true,
                weapon_set: 0,
                gems: vec![PobGemInput {
                    name: "Skeletal Arsonist".to_string(),
                    game_id: None,
                    level: 14,
                    quality: 0,
                    enabled: true,
                    count: 4,
                    ..Default::default()
                }],
            }],
            config: PobCombatConfig::default(),
        };
        let _ = handle
            .sync_character(input2, true, Duration::from_secs(20))
            .expect("sync2");
        let np2 = handle
            .compute_node_power(
                PobNodePowerRequest {
                    mode: "balanced".to_string(),
                    limit: Some(30),
                    node_ids: Vec::new(),
                    string_ids: Vec::new(),
                },
                Duration::from_secs(20),
            )
            .expect("compute_node_power with allocated passives");
        assert!(
            !np2.refund_candidates.is_empty(),
            "Must return real refundCandidates for allocated passive branches"
        );
        assert!(np2.refund_candidates[0].points_freed >= 1);

        handle.shutdown();
    }

    #[test]
    fn v707_tree_alignment_switchable_and_version_convert() {
        let handle = PoBEngineHandle::spawn(None);
        let st = handle
            .wait_until_ready(Duration::from_secs(30))
            .expect("PoB2 worker must boot");
        assert!(st.ready);

        // 1. Exported 1_0 atlas must include class-specific switchOptions (Witch/Duelist/etc.)
        //    AND preserve real Ascendancy free notables like Blood Mage's Sanguimancy (8415)!
        let atlas = handle
            .export_tree_atlas(Duration::from_secs(15))
            .expect("export_tree_atlas must succeed");
        assert!(atlas.ok && atlas.nodes.len() > 4500);
        let n4739 = atlas
            .nodes
            .iter()
            .find(|n| n.key == "4739")
            .expect("node 4739 present in 1_0 atlas");
        let sw4739 = n4739
            .switch_options
            .as_ref()
            .expect("node 4739 must export switchOptions");
        let witch_opt = sw4739.get("Witch").expect("Witch switchOption on 4739");
        assert_eq!(witch_opt.name, "Spell and Minion Damage");

        let n64046 = atlas
            .nodes
            .iter()
            .find(|n| n.key == "64046")
            .expect("node 64046 present in 1_0 atlas");
        assert_eq!(
            n64046
                .switch_options
                .as_ref()
                .and_then(|m| m.get("Witch"))
                .map(|o| o.name.as_str()),
            Some("Entropy")
        );
        assert!(
            atlas.nodes.iter().any(|n| n.key == "8415" && n.asc == "Blood Mage"),
            "Blood Mage's Sanguimancy (8415) must remain visible in Ascendancy atlas"
        );
        assert!(
            !atlas.nodes.iter().any(|n| n.name.contains("Tattoo of Ngamahu")),
            "Hidden campaign quest reward nodes must remain excluded"
        );

        // 2. Pure read-only inspect_pob_tree must convert 0_5 XML -> 1_0, extract WeaponSet1/2 & AttributeOverride,
        //    AND leave the active live build untouched!
        let _ = handle
            .sync_character(sample_cnvert_input(), true, Duration::from_secs(20))
            .expect("seed live build");
        let before_sheet = handle
            .get_character_sheet(Duration::from_secs(10))
            .expect("sheet before inspect");
        assert_eq!(before_sheet.class_name, "Mercenary");

        let sample_05_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2>
  <Build level="62" targetVersion="0_1" className="Witch" ascendClassName="Infernalist" mainSocketGroup="1"/>
  <Tree activeSpec="1">
    <Spec title="0.5 Witch Test" treeVersion="0_5" classId="1" ascendClassId="1" classInternalId="1" ascendancyInternalId="Witch1" secondaryAscendClassId="0" nodes="4739,18845,44871">
      <WeaponSet1 nodes="18845"/>
      <WeaponSet2 nodes="44871"/>
    </Spec>
  </Tree>
</PathOfBuilding2>"#;

        let insp = handle
            .inspect_pob_tree(
                PobImportRequest {
                    code_or_xml: sample_05_xml.to_string(),
                    name: None,
                },
                Duration::from_secs(15),
            )
            .expect("inspect_pob_tree must succeed");
        assert!(insp.ok, "inspect_pob_tree error: {:?}", insp.error);
        assert_eq!(insp.tree_version, "1_0", "0_5 target tree must auto-convert to 1_0");
        assert_eq!(insp.converted_from_tree_version.as_deref(), Some("0_5"));
        assert_eq!(insp.class_name, "Witch");
        assert_eq!(insp.passive_weapon_sets.get("18845").copied(), Some(1));
        assert_eq!(insp.passive_weapon_sets.get("44871").copied(), Some(2));

        let after_sheet = handle
            .get_character_sheet(Duration::from_secs(10))
            .expect("sheet after inspect");
        assert_eq!(
            after_sheet.class_name, "Mercenary",
            "Read-only inspect_pob_tree must NEVER mutate live build!"
        );

        // 3. Full import_build on 0_5 XML must also auto-convert to 1_0 & preserve WeaponSet1/2
        let imp = handle
            .import_build(
                PobImportRequest {
                    code_or_xml: sample_05_xml.to_string(),
                    name: Some("0.5 Witch Import".to_string()),
                },
                Duration::from_secs(20),
            )
            .expect("import_build on 0_5 XML must succeed");
        assert!(imp.error.is_none(), "import_build err: {:?}", imp.error);
        let imp_sheet = imp.sheet.expect("imported sheet");
        assert_eq!(imp_sheet.tree_version, "1_0");
        assert_eq!(imp.converted_from_tree_version.as_deref(), Some("0_5"));
        assert_eq!(imp.passive_weapon_sets.get("18845").copied(), Some(1));
        assert_eq!(imp.passive_weapon_sets.get("44871").copied(), Some(2));

        handle.shutdown();
    }

    #[test]
    fn v720_inspect_compare_accuracy_and_multiclass_matrix() {
        let handle = PoBEngineHandle::spawn(None);
        let st = handle
            .wait_until_ready(Duration::from_secs(30))
            .expect("PoB2 worker must boot");
        assert!(st.ready);

        let make_gem = |name: &str, level: u32, count: u32| PobGemInput {
            name: name.to_string(),
            game_id: None,
            level,
            quality: 0,
            enabled: true,
            count,
            ..Default::default()
        };

        // ------------------------------------------------------------------
        // (a) Sceptre + Focus (Infernalist/Witch):
        //     Comparing a rare Sceptre in Weapon 1 while wearing a Focus in Weapon 2
        //     keeps unequips_offhand == false and preserves Focus ES!
        // ------------------------------------------------------------------
        let mut witch_gear = BTreeMap::new();
        witch_gear.insert(
            "Weapon 1".to_string(),
            "Item Class: Sceptres\nRarity: Rare\nAsh Rod\nRattling Sceptre\n--------\nItem Level: 60\n--------\n25% increased Spirit\n+1 to Level of all Minion Skills".to_string(),
        );
        witch_gear.insert(
            "Weapon 2".to_string(),
            "Item Class: Foci\nRarity: Rare\nAegis Focus\nTwig Focus\n--------\nItem Level: 60\n--------\n+95 to maximum Energy Shield\n+30% to Fire Resistance\n+30% to Cold Resistance".to_string(),
        );
        witch_gear.insert(
            "Body Armour".to_string(),
            "Item Class: Body Armours\nRarity: Rare\nOccult Mantle\nTattered Robe\n--------\nItem Level: 60\n--------\n+75 to maximum Life\n+35% to Fire Resistance\n+35% to Cold Resistance\n+35% to Lightning Resistance".to_string(),
        );
        let witch_input = PobCharacterInput {
            class_name: "Witch".to_string(),
            ascendancy_name: "Infernalist".to_string(),
            level: 60,
            passive_node_ids: Vec::new(),
            passive_string_ids: Vec::new(),
            passive_weapon_sets: BTreeMap::new(),
            attribute_overrides: BTreeMap::new(),
            passive_string_attr_overrides: BTreeMap::new(),
            quest_reward_node_ids: Vec::new(),
            variant_overrides: BTreeMap::new(),
            equipped_gear: witch_gear,
            skills: vec![PobSkillGroupInput {
                label: "Skeletal Arsonist".to_string(),
                role: "clear".to_string(),
                enabled: true,
                include_in_full_dps: true,
                weapon_set: 0,
                gems: vec![make_gem("Skeletal Arsonist", 14, 4)],
            }],
            config: PobCombatConfig {
                resistance_penalty: 0,
                auto_resistance_penalty: false,
                ..Default::default()
            },
        };
        let witch_sheet = handle
            .sync_character(witch_input, true, Duration::from_secs(15))
            .expect("Witch Infernalist Sceptre+Focus sync must succeed");
        assert!(
            witch_sheet.metrics.energy_shield >= 100,
            "Witch Focus must contribute significant Energy Shield (got {})",
            witch_sheet.metrics.energy_shield
        );
        let cand_sceptre = "Item Class: Sceptres\nRarity: Rare\nLord's Baton\nRattling Sceptre\n--------\nItem Level: 62\n--------\n35% increased Spirit\n+2 to Level of all Minion Skills\nAllies in your Presence deal 40% increased Damage";
        let cmp_sceptre = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: cand_sceptre.to_string(),
                    slot_name: Some("Weapon 1".to_string()),
                    simulate_fair_sockets: false,
                },
                Duration::from_secs(10),
            )
            .expect("Sceptre compare must succeed");
        let best_sceptre = cmp_sceptre
            .best
            .as_ref()
            .expect("Sceptre compare must return best slot delta");
        assert_eq!(best_sceptre.slot_name, "Weapon 1");
        assert!(
            !best_sceptre.unequips_offhand,
            "Comparing Sceptre in Weapon 1 while wearing Focus must keep unequips_offhand == false (warnings={:?})",
            best_sceptre.warnings
        );
        assert!(
            best_sceptre.es_delta >= 0,
            "Comparing Sceptre while wearing Focus must preserve Focus ES (es_delta={}, base_es={}, after_es={})",
            best_sceptre.es_delta,
            witch_sheet.metrics.energy_shield,
            best_sceptre.after_metrics.energy_shield
        );

        // ------------------------------------------------------------------
        // (b) 1H Wand vs Bow + Quiver, (c) Level Blocker + Resist Cap Break,
        // (d) Jewel compare (Emerald), (e) Fair Compare (0-socket -> 0-socket),
        // (f) Flask & Charm active-buff compare!
        // ------------------------------------------------------------------
        // Find shortest passive tree path from Ranger start to an allocated Jewel socket!
        let atlas = handle
            .export_tree_atlas(Duration::from_secs(15))
            .expect("export_tree_atlas must succeed");
        let ranger_start_key = atlas
            .nodes
            .iter()
            .find(|n| n.classes_start.iter().any(|c| c.eq_ignore_ascii_case("Ranger")))
            .map(|n| n.key.clone())
            .expect("Ranger start node must exist in 1_0 atlas");
        let mut adj: std::collections::HashMap<&str, Vec<&str>> = std::collections::HashMap::new();
        for e in &atlas.edges {
            adj.entry(e.a.as_str()).or_default().push(e.b.as_str());
            adj.entry(e.b.as_str()).or_default().push(e.a.as_str());
        }
        let kind_by_key: std::collections::HashMap<&str, &str> = atlas
            .nodes
            .iter()
            .map(|n| (n.key.as_str(), n.kind.as_str()))
            .collect();
        let asc_by_key: std::collections::HashMap<&str, &str> = atlas
            .nodes
            .iter()
            .map(|n| (n.key.as_str(), n.asc.as_str()))
            .collect();
        let mut prev_map: std::collections::HashMap<&str, &str> = std::collections::HashMap::new();
        let mut q = std::collections::VecDeque::new();
        let mut seen = std::collections::HashSet::new();
        seen.insert(ranger_start_key.as_str());
        q.push_back(ranger_start_key.as_str());
        let mut jewel_key: Option<&str> = None;
        while let Some(cur) = q.pop_front() {
            if kind_by_key.get(cur).copied() == Some("jewel")
                && asc_by_key.get(cur).copied().unwrap_or("").is_empty()
            {
                jewel_key = Some(cur);
                break;
            }
            if let Some(nbrs) = adj.get(cur) {
                for &nx in nbrs {
                    if !seen.contains(nx)
                        && asc_by_key.get(nx).copied().unwrap_or("").is_empty()
                    {
                        seen.insert(nx);
                        prev_map.insert(nx, cur);
                        q.push_back(nx);
                    }
                }
            }
        }
        let jk = jewel_key.expect("1_0 passive tree must contain a reachable Jewel socket from Ranger start");
        let mut jewel_path_ids: Vec<u32> = Vec::new();
        let mut trace = jk;
        while trace != ranger_start_key.as_str() {
            if let Ok(nid) = trace.parse::<u32>() {
                jewel_path_ids.push(nid);
            }
            trace = *prev_map.get(trace).expect("BFS parent must exist");
        }
        jewel_path_ids.reverse();
        assert!(!jewel_path_ids.is_empty());

        let base_body_0sock = "Item Class: Body Armours\nRarity: Rare\nFireguard Vest\nLeather Vest\n--------\nItem Level: 60\n--------\n+90 to maximum Life\n+40% to Fire Resistance\n+40% to Cold Resistance\n+40% to Lightning Resistance";
        let mut ranger_gear = BTreeMap::new();
        ranger_gear.insert(
            "Weapon 1".to_string(),
            "Item Class: Bows\nRarity: Rare\nStorm Arc\nDualstring Bow\n--------\nItem Level: 60\n--------\n100% increased Physical Damage\nAdds 15 to 30 Physical Damage".to_string(),
        );
        ranger_gear.insert(
            "Weapon 2".to_string(),
            "Item Class: Quivers\nRarity: Rare\nKeen Quiver\nBroadhead Quiver\n--------\nItem Level: 60\n--------\nAdds 8 to 16 Physical Damage to Attacks\n+45 to Dexterity".to_string(),
        );
        ranger_gear.insert("Body Armour".to_string(), base_body_0sock.to_string());
        ranger_gear.insert(
            "Ring 1".to_string(),
            "Item Class: Rings\nRarity: Rare\nFlame Band\nRuby Ring\n--------\n+25% to Fire Resistance\n--------\nItem Level: 60\n--------\n+15% to Fire Resistance\n+35% to Cold Resistance\n+35% to Lightning Resistance".to_string(),
        );
        let ranger_input = PobCharacterInput {
            class_name: "Ranger".to_string(),
            ascendancy_name: "Deadeye".to_string(),
            level: 60,
            passive_node_ids: jewel_path_ids,
            passive_string_ids: Vec::new(),
            passive_weapon_sets: BTreeMap::new(),
            attribute_overrides: BTreeMap::new(),
            passive_string_attr_overrides: BTreeMap::new(),
            quest_reward_node_ids: Vec::new(),
            variant_overrides: BTreeMap::new(),
            equipped_gear: ranger_gear,
            skills: vec![PobSkillGroupInput {
                label: "Lightning Arrow".to_string(),
                role: "clear".to_string(),
                enabled: true,
                include_in_full_dps: true,
                weapon_set: 0,
                gems: vec![make_gem("Lightning Arrow", 14, 1)],
            }],
            config: PobCombatConfig {
                resistance_penalty: 0,
                auto_resistance_penalty: false,
                ..Default::default()
            },
        };
        let ranger_sheet = handle
            .sync_character(ranger_input, true, Duration::from_secs(15))
            .expect("Ranger Bow+Quiver+Jewel sync must succeed");
        assert_eq!(ranger_sheet.metrics.fire_res, 75, "Ranger must be Fire-Res capped at 75%");
        assert!(
            ranger_sheet.active_slots.iter().any(|s| s.starts_with("Jewel ")),
            "Allocated tree Jewel socket must appear in active_slots: {:?}",
            ranger_sheet.active_slots
        );

        // (b) 1H Wand vs Bow + Quiver -> unequips_offhand == true!
        let cand_wand = "Item Class: Wands\nRarity: Rare\nSpark Twig\nAttuned Wand\n--------\nItem Level: 60\n--------\n40% increased Spell Damage\n+2 to Level of all Lightning Spell Skills";
        let cmp_wand = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: cand_wand.to_string(),
                    slot_name: None,
                    simulate_fair_sockets: false,
                },
                Duration::from_secs(10),
            )
            .expect("Wand vs Bow+Quiver compare must succeed");
        let best_wand = cmp_wand.best.as_ref().expect("Wand compare must return best");
        assert!(
            best_wand.unequips_offhand,
            "Comparing 1H Wand while wearing Bow + Quiver must set unequips_offhand == true (slot={}, warnings={:?})",
            best_wand.slot_name,
            best_wand.warnings
        );

        // (c1) Level Blocker: Requires Level 95 on Lv 60 char -> verdict == BLOCKED & has_level_blocker == true!
        let cand_lvl95 = "Item Class: Body Armours\nRarity: Rare\nEndgame Shroud\nLeather Vest\n--------\nRequires: Level 95\n--------\nItem Level: 95\n--------\n+200 to maximum Life\n+45% to Fire Resistance\n+45% to Cold Resistance\n+45% to Lightning Resistance";
        let cmp_lvl95 = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: cand_lvl95.to_string(),
                    slot_name: Some("Body Armour".to_string()),
                    simulate_fair_sockets: false,
                },
                Duration::from_secs(10),
            )
            .expect("Lv 95 item compare must succeed");
        let best_lvl95 = cmp_lvl95.best.as_ref().expect("Lv 95 compare must return best");
        assert_eq!(best_lvl95.verdict, "BLOCKED");
        assert!(best_lvl95.has_level_blocker);

        // (c2) Resist Cap Break: Dropping Fire Res 75% -> 40% sets breaks_resist_cap == true and NOT UPGRADE!
        let cand_drop_fire = "Item Class: Body Armours\nRarity: Rare\nGlass Tunic\nLeather Vest\n--------\nItem Level: 60\n--------\n+180 to maximum Life\n+40% to Cold Resistance\n+40% to Lightning Resistance\n+120 to Evasion Rating";
        let cmp_drop_fire = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: cand_drop_fire.to_string(),
                    slot_name: Some("Body Armour".to_string()),
                    simulate_fair_sockets: false,
                },
                Duration::from_secs(10),
            )
            .expect("Resist drop compare must succeed");
        let best_drop_fire = cmp_drop_fire.best.as_ref().expect("Resist drop compare must return best");
        assert!(
            best_drop_fire.breaks_resist_cap,
            "Dropping Fire Res from 75% to {}% must set breaks_resist_cap == true (warnings={:?})",
            best_drop_fire.after_metrics.fire_res,
            best_drop_fire.warnings
        );
        assert_ne!(
            best_drop_fire.verdict, "UPGRADE",
            "Breaking Fire Resistance cap must NEVER return UPGRADE (got {}, warnings={:?})",
            best_drop_fire.verdict,
            best_drop_fire.warnings
        );

        // (d) Jewel compare (Emerald) on allocated passive-tree Jewel socket!
        let cand_emerald = "Item Class: Jewels\nRarity: Rare\nViridian Eye\nEmerald\n--------\nItem Level: 60\n--------\n12% increased Bow Damage\n8% increased Attack Speed with Bows";
        let cmp_jewel = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: cand_emerald.to_string(),
                    slot_name: None,
                    simulate_fair_sockets: false,
                },
                Duration::from_secs(10),
            )
            .expect("Emerald jewel compare must succeed");
        assert!(cmp_jewel.error.is_none(), "Emerald compare error: {:?}", cmp_jewel.error);
        let best_jewel = cmp_jewel.best.as_ref().expect("Emerald jewel compare must return best");
        assert!(
            best_jewel.slot_name.starts_with("Jewel "),
            "Emerald must target an allocated Jewel slot (got {})",
            best_jewel.slot_name
        );

        // (e) Fair Compare (simulate_fair_sockets): 0-socket equipped vs 0-socket identical candidate
        //     must NOT invent a free socket and must NOT promote identical item to UPGRADE!
        let cmp_fair = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: base_body_0sock.to_string(),
                    slot_name: Some("Body Armour".to_string()),
                    simulate_fair_sockets: true,
                },
                Duration::from_secs(10),
            )
            .expect("Fair socket compare must succeed");
        let best_fair = cmp_fair.best.as_ref().expect("Fair compare must return best");
        assert_ne!(best_fair.verdict, "UPGRADE");
        if let Some(ref fc) = cmp_fair.fair_compare {
            assert_eq!(
                fc.simulated_sockets, 0,
                "0-socket equipped vs 0-socket identical candidate must NOT invent a free socket"
            );
            assert!(fc.added_runes.is_empty());
            assert_ne!(fc.delta.verdict, "UPGRADE");
        }

        // (f) Flask & Charm compare -> is_buff_item == true!
        let cand_charm = "Item Class: Charms\nRarity: Magic\nStaunching Thawing Charm\n--------\nLasts 3.00 Seconds\nConsumes 40 of 40 Charges on use\nCurrently has 40 Charges\n--------\nRequirements:\nLevel: 12\n--------\nItem Level: 40\n--------\nUsed when you become Frozen (implicit)\n--------\n20% increased Duration";
        let cmp_charm = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: cand_charm.to_string(),
                    slot_name: None,
                    simulate_fair_sockets: false,
                },
                Duration::from_secs(10),
            )
            .expect("Charm compare must succeed");
        let best_charm = cmp_charm.best.as_ref().expect("Charm compare must return best");
        assert!(best_charm.is_buff_item, "Charm compare must set is_buff_item == true");

        let cand_flask = "Item Class: Life Flasks\nRarity: Magic\nBubbling Colossal Life Flask\n--------\nRecovers 450 Life over 4 Seconds\nConsumes 10 of 75 Charges on use\nCurrently has 75 Charges\n--------\nRequirements:\nLevel: 30\n--------\nItem Level: 45\n--------\n25% increased Amount Recovered";
        let cmp_flask = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: cand_flask.to_string(),
                    slot_name: None,
                    simulate_fair_sockets: false,
                },
                Duration::from_secs(10),
            )
            .expect("Life Flask compare must succeed");
        let best_flask = cmp_flask.best.as_ref().expect("Life Flask compare must return best");
        assert!(best_flask.is_buff_item, "Life Flask compare must set is_buff_item == true");

        // (g) list_gems metadata: Lineage, reservationMultiplier, flat Spirit support, and manaMultiplier-only support!
        let catalog = handle
            .list_gems(Duration::from_secs(10))
            .expect("list_gems must succeed");
        assert!(catalog.ok && catalog.total > 100);
        let find_gem = |nm: &str| {
            catalog
                .gems
                .iter()
                .find(|g| g.name == nm)
                .unwrap_or_else(|| panic!("Expected gem '{nm}' in PoB2 1.0 gem catalog"))
        };
        let dialla = find_gem("Dialla's Desire");
        assert!(dialla.is_lineage, "Dialla's Desire must have is_lineage == true");
        assert!(
            (dialla.reservation_mult - 0.9).abs() < 0.01,
            "Dialla's Desire reservation_mult expected ~0.9, got {}",
            dialla.reservation_mult
        );
        let hulking = find_gem("Hulking Minions");
        assert!(
            (hulking.reservation_mult - 1.3).abs() < 0.01,
            "Hulking Minions reservation_mult expected ~1.3, got {}",
            hulking.reservation_mult
        );
        let clarity = find_gem("Clarity I");
        assert_eq!(
            clarity.support_spirit_flat, 10,
            "Clarity I support_spirit_flat expected 10, got {}",
            clarity.support_spirit_flat
        );
        let charge_prof = find_gem("Charge Profusion II");
        assert!(
            (charge_prof.reservation_mult - 1.0).abs() < 0.01,
            "Charge Profusion II (manaMultiplier only) must have reservation_mult == 1.0, got {}",
            charge_prof.reservation_mult
        );
        let durability = find_gem("Durability I");
        assert!(
            (durability.reservation_mult - 1.1).abs() < 0.01,
            "Durability I reservation_mult expected ~1.1, got {}",
            durability.reservation_mult
        );
        let find_weakness = find_gem("Find Weakness");
        assert!(
            (find_weakness.reservation_mult - 1.2).abs() < 0.01,
            "Find Weakness reservation_mult expected ~1.2, got {}",
            find_weakness.reservation_mult
        );

        handle.shutdown();
    }

    #[test]
    fn v730_import_fidelity_and_full_target_extraction() {
        let handle = PoBEngineHandle::spawn(None);
        let st = handle
            .wait_until_ready(Duration::from_secs(30))
            .expect("PoB2 worker must boot");
        assert!(st.ready);

        // (a) Realistic Lv 65 Witch (Infernalist) XML with Spectre count=7, skillMinion, skillMinionSkill=2,
        //     Raging Spirits count=12, and <Config> scalar inputs + customMods.
        const VAAL_GUARD_ID: &str = "Metadata/Monsters/VaalMonsters/Living/VaalGuardMortarLiving";
        let witch_xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2>
  <Build level="65" targetVersion="0_1" className="Witch" ascendClassName="Infernalist" mainSocketGroup="1"/>
  <Tree activeSpec="1">
    <Spec title="Infernalist Spectres" treeVersion="1_0" classId="1" ascendClassId="1" classInternalId="1" ascendancyInternalId="Witch1" secondaryAscendClassId="0" nodes="4739,18845,44871"/>
  </Tree>
  <Skills activeSkillSet="1">
    <SkillSet id="1" title="Endgame">
      <Skill enabled="true" label="Vaal Guards" includeInFullDPS="true" set1="true" set2="true">
        <Gem gemId="Metadata/Items/Gems/SkillGemSummonSpectre" skillId="SummonSpectrePlayer" variantId="SummonSpectre" nameSpec="Spectre: Vaal Guard" level="16" quality="20" enabled="true" count="7" skillMinion="{VAAL_GUARD_ID}" skillMinionSkill="2"/>
      </Skill>
      <Skill enabled="true" label="SRS" includeInFullDPS="false" set1="true" set2="true">
        <Gem gemId="Metadata/Items/Gems/SkillGemRagingSpirits" skillId="RagingSpiritsPlayer" variantId="RagingSpirits" nameSpec="Raging Spirits" level="16" quality="0" enabled="true" count="12"/>
      </Skill>
    </SkillSet>
  </Skills>
  <Items activeItemSet="1">
    <Item id="1">
Rarity: RARE
Ash Rod
Rattling Sceptre
Item Level: 65
Implicits: 0
40% increased Spirit
+2 to Level of all Minion Skills
    </Item>
    <ItemSet id="1" title="Default">
      <Slot name="Weapon 1" itemId="1"/>
    </ItemSet>
  </Items>
  <Config activeConfigSet="1">
    <ConfigSet id="1" title="Default">
      <Input name="conditionEnemyShocked" boolean="true"/>
      <Input name="usePowerCharges" boolean="true"/>
      <Input name="conditionEnemyIgnited" boolean="true"/>
      <Input name="customMods" string="10% increased Attack and Cast Speed"/>
    </ConfigSet>
  </Config>
</PathOfBuilding2>"#
        );

        // (b) Import build and verify full gem / Spectre / Config / customMods fidelity
        let imp = handle
            .import_build(
                PobImportRequest {
                    code_or_xml: witch_xml,
                    name: Some("v730 Spectre Import".to_string()),
                },
                Duration::from_secs(20),
            )
            .expect("import_build must succeed");
        assert!(imp.error.is_none(), "import_build error: {:?}", imp.error);

        let spectre_gem = imp
            .skills
            .iter()
            .flat_map(|sg| sg.gems.iter())
            .find(|g| g.name.contains("Vaal Guard"))
            .expect("Spectre: Vaal Guard gem must be present after import_build");
        assert_eq!(spectre_gem.count, 7, "Spectre count must be preserved as 7");
        assert_eq!(
            spectre_gem.skill_minion.as_deref(),
            Some(VAAL_GUARD_ID),
            "skillMinion metadata path must be preserved verbatim"
        );
        assert_eq!(
            spectre_gem.skill_minion_skill,
            Some(2),
            "skillMinionSkill must be preserved as 2"
        );

        let srs_gem = imp
            .skills
            .iter()
            .flat_map(|sg| sg.gems.iter())
            .find(|g| g.name == "Raging Spirits")
            .expect("Raging Spirits gem must be present");
        assert_eq!(srs_gem.count, 12, "Raging Spirits count must be preserved as 12");

        let imp_custom_mods = imp
            .custom_mods
            .as_deref()
            .expect("custom_mods must be extracted from imported <Config>");
        assert!(
            imp_custom_mods.contains("10% increased Attack and Cast Speed"),
            "custom_mods must contain imported custom mod line, got: {imp_custom_mods}"
        );
        assert_eq!(
            imp.imported_config_inputs
                .get("conditionEnemyShocked")
                .and_then(|v| v.as_bool()),
            Some(true),
            "imported_config_inputs must preserve conditionEnemyShocked=true"
        );
        assert_eq!(
            imp.imported_config_inputs
                .get("usePowerCharges")
                .and_then(|v| v.as_bool()),
            Some(true),
            "imported_config_inputs must preserve usePowerCharges=true"
        );
        assert_eq!(
            imp.imported_config_inputs
                .get("conditionEnemyIgnited")
                .and_then(|v| v.as_bool()),
            Some(true),
            "imported_config_inputs must preserve non-overlapping conditionEnemyIgnited=true"
        );

        // (c) Feed imported skills + custom_mods + imported_config_inputs back through sync_character (live re-sync!)
        let skill_inputs: Vec<PobSkillGroupInput> = imp
            .skills
            .iter()
            .map(|sg| PobSkillGroupInput {
                label: sg.label.clone(),
                role: if sg.is_main {
                    "clear".to_string()
                } else {
                    String::new()
                },
                enabled: sg.enabled,
                include_in_full_dps: sg.include_in_full_dps,
                weapon_set: sg.weapon_set,
                gems: sg
                    .gems
                    .iter()
                    .map(|g| PobGemInput {
                        name: g.name.clone(),
                        game_id: None,
                        level: g.level,
                        quality: g.quality,
                        enabled: g.enabled,
                        count: g.count,
                        skill_minion: g.skill_minion.clone(),
                        skill_minion_skill: g.skill_minion_skill,
                    })
                    .collect(),
            })
            .collect();

        let custom_mod_lines: Vec<String> = imp_custom_mods
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect();

        let sync_input = PobCharacterInput {
            class_name: "Witch".to_string(),
            ascendancy_name: "Infernalist".to_string(),
            level: 65,
            passive_node_ids: imp.passive_node_ids.clone(),
            passive_string_ids: Vec::new(),
            passive_weapon_sets: imp.passive_weapon_sets.clone(),
            attribute_overrides: imp.attribute_overrides.clone(),
            passive_string_attr_overrides: BTreeMap::new(),
            quest_reward_node_ids: imp.quest_reward_node_ids.clone(),
            variant_overrides: imp.variant_overrides.clone(),
            equipped_gear: imp.equipped_gear_raw.clone(),
            skills: skill_inputs,
            config: PobCombatConfig {
                enemy_shocked: true,
                use_power_charges: true,
                custom_mods: custom_mod_lines,
                imported_config_inputs: imp.imported_config_inputs.clone(),
                ..Default::default()
            },
        };

        let synced_1 = handle
            .sync_character(sync_input.clone(), true, Duration::from_secs(20))
            .expect("first live sync_character after import must succeed");
        let synced_spectre = synced_1
            .skills
            .iter()
            .flat_map(|sg| sg.gems.iter())
            .find(|g| g.name.contains("Vaal Guard"))
            .expect("Spectre: Vaal Guard must survive sync_character");
        assert_eq!(synced_spectre.count, 7, "Spectre count must stay 7 after sync_character");
        assert_eq!(
            synced_spectre.skill_minion.as_deref(),
            Some(VAAL_GUARD_ID),
            "Spectre skillMinion must stay intact after sync_character"
        );
        assert_eq!(
            synced_spectre.skill_minion_skill,
            Some(2),
            "Spectre skillMinionSkill must stay 2 after sync_character"
        );
        assert!(
            synced_1.metrics.full_dps > 0.0 || synced_1.metrics.combined_dps > 0.0,
            "Spectre DPS must remain > 0 after live re-sync (b.spectreList repopulated): full_dps={}, combined_dps={}, total_dps={}",
            synced_1.metrics.full_dps,
            synced_1.metrics.combined_dps,
            synced_1.metrics.total_dps
        );

        // Second sync_character MUST NOT duplicate custom_mods!
        let synced_2 = handle
            .sync_character(sync_input, true, Duration::from_secs(20))
            .expect("second live sync_character must succeed");
        let custom_matches = synced_2
            .config
            .custom_mods
            .iter()
            .filter(|m| m.eq_ignore_ascii_case("10% increased Attack and Cast Speed"))
            .count();
        assert_eq!(
            custom_matches, 1,
            "custom_mods must NOT duplicate across repeated sync_character calls: {:?}",
            synced_2.config.custom_mods
        );

        // (d) Read-only inspect_pob_tree on multi-stage XML (2 Specs, 2 SkillSets, 2 ItemSets, Anoint, Runes, Jewel, Notes)
        let multi_stage_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2>
  <Build level="90" targetVersion="0_1" className="Mercenary" ascendClassName="Gemling Legionnaire" mainSocketGroup="1"/>
  <Tree activeSpec="2">
    <Spec title="Act 1-3 Leveling" treeVersion="1_0" classId="1" ascendClassId="1" classInternalId="1" ascendancyInternalId="Witch1" secondaryAscendClassId="0" nodes="4739,18845"/>
    <Spec title="Endgame Tree" treeVersion="1_0" classId="1" ascendClassId="1" classInternalId="1" ascendancyInternalId="Witch1" secondaryAscendClassId="0" nodes="4739,18845,44871,344">
      <Sockets>
        <Socket nodeId="344" itemId="3"/>
      </Sockets>
    </Spec>
  </Tree>
  <Skills activeSkillSet="2">
    <SkillSet id="1" title="Leveling Skills">
      <Skill enabled="true" label="Early Clear" set1="true" set2="true">
        <Gem nameSpec="Spark" level="8" quality="0" enabled="true" count="1"/>
      </Skill>
    </SkillSet>
    <SkillSet id="2" title="Endgame Skills">
      <Skill enabled="true" label="Main Boss" includeInFullDPS="true" set1="true" set2="true">
        <Gem nameSpec="Rapid Shot" level="20" quality="20" enabled="true" count="1"/>
      </Skill>
    </SkillSet>
  </Skills>
  <Items activeItemSet="2">
    <Item id="1">
Rarity: UNIQUE
Astramentis
Stellar Amulet
Item Level: 84
Implicits: 2
{enchant}Allocates Overzealous
+7 to all Attributes
+95 to all Attributes
    </Item>
    <Item id="2">
Rarity: RARE
Storm Sovereign
Bombard Crossbow
Item Level: 82
Quality: 20
Sockets: S S
Rune: Greater Iron Rune
Rune: Greater Iron Rune
Implicits: 2
{rune}25% increased Physical Damage
{rune}25% increased Physical Damage
155% increased Physical Damage
    </Item>
    <Item id="3">
Rarity: RARE
Commanding Prism
Sapphire
Item Level: 82
Implicits: 0
Minions deal 15% increased Damage
+12% to Fire Resistance
    </Item>
    <ItemSet id="1" title="Campaign">
      <Slot name="Weapon 1" itemId="2"/>
    </ItemSet>
    <ItemSet id="2" title="Endgame">
      <Slot name="Amulet" itemId="1"/>
      <Slot name="Weapon 1" itemId="2"/>
      <Slot name="Jewel 344" itemId="3"/>
    </ItemSet>
  </Items>
  <Notes>^xFFAA00Line 1
https://omen-poe2.github.io/omen/</Notes>
</PathOfBuilding2>"#;

        let insp = handle
            .inspect_pob_tree(
                PobImportRequest {
                    code_or_xml: multi_stage_xml.to_string(),
                    name: None,
                },
                Duration::from_secs(15),
            )
            .expect("read-only inspect_pob_tree must succeed");
        assert!(insp.ok, "inspect_pob_tree error: {:?}", insp.error);
        assert_eq!(insp.specs.len(), 2, "Expected 2 tree specs");
        assert_eq!(insp.skill_sets.len(), 2, "Expected 2 skillSets");
        assert_eq!(insp.item_sets.len(), 2, "Expected 2 itemSets");
        assert_eq!(
            insp.target_anoint.as_deref(),
            Some("Overzealous"),
            "Amulet anoint must be extracted as Overzealous"
        );
        assert!(!insp.target_items.is_empty(), "target_items must be populated");
        assert!(
            insp.target_items
                .iter()
                .all(|it| !it.slot_name.starts_with("Jewel ")),
            "target_items must NOT contain passive-tree 'Jewel <id>' entries: {:?}",
            insp.target_items
        );
        assert!(
            !insp.target_jewels.is_empty(),
            "target_jewels must contain socketed tree jewel"
        );
        assert!(
            insp.notes.contains("Line 1")
                && insp.notes.contains("https://omen-poe2.github.io/omen/")
                && !insp.notes.contains("^xFFAA00"),
            "notes must strip PoB color codes while preserving text & URL: {:?}",
            insp.notes
        );

        // Live build must NOT have been mutated by read-only inspect_pob_tree!
        let live_after = handle
            .get_character_sheet(Duration::from_secs(10))
            .expect("get_character_sheet after inspect must succeed");
        assert_eq!(live_after.level, 65, "Read-only inspect must NOT mutate live level");
        assert_eq!(live_after.class_name, "Witch", "Read-only inspect must NOT mutate live class");
        assert_eq!(
            live_after.ascendancy_name, "Infernalist",
            "Read-only inspect must NOT mutate live ascendancy"
        );

        handle.shutdown();
    }

    #[test]
    fn campaign_spirit_dedup_exact_100_and_gem_metadata_exposed() {
        let handle = PoBEngineHandle::spawn(None);
        let st = handle
            .wait_until_ready(Duration::from_secs(30))
            .expect("PoB2 worker must boot");
        assert!(st.ready);

        // 1. PoB2 XML carrying BOTH native PoE 2 1.0 campaign skull questRewardNodes (46213, 14354, 55625 = 100 Sp)
        //    AND a legacy Omen <CustomModifierBlock> repeating "+30 to Spirit" + "+10% to Cold Resistance"
        //    plus a real custom mod "Enemies are Intimidated".
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2>
  <Build level="69" targetVersion="0_1" className="Mercenary" ascendClassName="Gemling Legionnaire" mainSocketGroup="1"/>
  <Tree activeSpec="1">
    <Spec title="Cnvert Lv69" treeVersion="1_0" classId="3" ascendClassId="3" classInternalId="3" ascendancyInternalId="Mercenary3" secondaryAscendClassId="0" nodes="46213,14354,55625,34570,17386,49123,49308"/>
  </Tree>
  <Skills activeSkillSet="1">
    <SkillSet id="1" title="Default">
      <Skill enabled="true" includeInFullDPS="true" set1="true" set2="true">
        <Gem nameSpec="Rapid Shot" level="16" quality="0" enabled="true" count="1"/>
        <Gem nameSpec="Rapid Attacks II" level="1" quality="0" enabled="true" count="1"/>
        <Gem nameSpec="Elemental Armament II" level="1" quality="0" enabled="true" count="1"/>
      </Skill>
      <Skill enabled="true" set1="true" set2="true">
        <Gem nameSpec="Herald of Thunder" skillId="HeraldOfThunderPlayer" gemId="Metadata/Items/Gems/SkillGemHeraldOfThunder" level="16" quality="0" enabled="true" enableGlobal1="true" enableGlobal2="true" count="1"/>
        <Gem nameSpec="Clarity II" skillId="SupportClarityPlayerTwo" gemId="Metadata/Items/Gems/SkillGemClaritySupportTwo" level="1" quality="0" enabled="true" enableGlobal1="true" enableGlobal2="true" count="1"/>
        <Gem nameSpec="Cannibalism I" skillId="SupportCannibalismPlayer" gemId="Metadata/Items/Gems/SkillGemCannibalismSupport" level="1" quality="0" enabled="true" enableGlobal1="true" enableGlobal2="true" count="1"/>
      </Skill>
      <Skill enabled="true" set1="true" set2="true">
        <Gem nameSpec="Wind Dancer" skillId="WindDancerPlayer" gemId="Metadata/Items/Gems/SkillGemWindDancer" level="16" quality="0" enabled="true" enableGlobal1="true" enableGlobal2="true" count="1"/>
      </Skill>
    </SkillSet>
  </Skills>
  <Items activeItemSet="1">
    <Item id="1">Rarity: RARE
Test Repeater
Alloy Crossbow
Item Level: 69
Sockets: S
--------
Physical Damage: 50-100
</Item>
    <ItemSet id="1" useSecondWeaponSet="false">
      <Slot name="Weapon 1" itemId="1"/>
    </ItemSet>
  </Items>
  <Config activeConfigSet="1">
    <ConfigSet id="1" title="Default">
      <CustomModifierBlock enabled="true" title="Omen Quests &amp; Custom">+10% to Cold Resistance
+20 to maximum Life
+30 to Spirit
+10% to Lightning Resistance
+10% to Fire Resistance
Enemies are Intimidated</CustomModifierBlock>
    </ConfigSet>
  </Config>
</PathOfBuilding2>"#;

        let imp = handle
            .import_build(
                PobImportRequest {
                    code_or_xml: xml.to_string(),
                    name: Some("Cnvert Spirit Dedup".to_string()),
                },
                Duration::from_secs(20),
            )
            .expect("import_build must succeed");
        assert!(imp.error.is_none(), "import_build error: {:?}", imp.error);

        let imp_sheet = imp.sheet.as_ref().expect("import must return sheet");
        assert_eq!(
            imp_sheet.metrics.spirit, 100,
            "3 campaign skulls + overlapping legacy customMods MUST evaluate to exact 100 Spirit (NOT 130!)"
        );
        assert_eq!(
            imp_sheet.metrics.spirit_unreserved, 5,
            "Herald(30) + Clarity II(20) + Cannibalism I(15) + Wind Dancer(30) = 95/100 -> 5 unreserved"
        );
        assert_eq!(
            imp.custom_mods.as_deref(),
            Some("Enemies are Intimidated"),
            "import_pob_xml must strip covered quest customMods while keeping genuine custom mods"
        );

        // 2. Verify live_sync -> sync_character path on identical Cnvert Lv69 state (with stale pobImport.customMods!)
        let mut live = crate::state::LiveState::default();
        live.character.class = "Gemling Legionnaire".into();
        live.character.level = 69;
        live.checked_bonuses = vec!["a1_freythorn".into()];
        live.pob_import = Some(serde_json::json!({
            "className": "Mercenary",
            "ascendClassName": "Gemling Legionnaire",
            "level": 69,
            "nodes": [],
            "questRewardNodes": [46213, 14354, 55625, 34570, 17386, 49123, 49308],
            "customMods": "+10% to Cold Resistance\n+20 to maximum Life\n+30 to Spirit\n+10% to Lightning Resistance\n+10% to Fire Resistance",
            "skills": [
                {
                    "index": 1, "label": "", "enabled": true, "isMain": true, "weaponSet": 0,
                    "gems": [
                        { "name": "Rapid Shot", "level": 16, "quality": 0, "enabled": true },
                        { "name": "Rapid Attacks II", "level": 1, "quality": 0, "enabled": true },
                        { "name": "Elemental Armament II", "level": 1, "quality": 0, "enabled": true }
                    ]
                },
                {
                    "index": 2, "label": "", "enabled": true, "isMain": false, "weaponSet": 0,
                    "gems": [
                        { "name": "Herald of Thunder", "level": 16, "quality": 0, "enabled": true },
                        { "name": "Clarity II", "level": 1, "quality": 0, "enabled": true }
                    ]
                },
                {
                    "index": 3, "label": "", "enabled": true, "isMain": false, "weaponSet": 0,
                    "gems": [{ "name": "Wind Dancer", "level": 16, "quality": 0, "enabled": true }]
                },
                {
                    "index": 4, "label": "", "enabled": true, "isMain": false, "weaponSet": 0,
                    "gems": [{ "name": "Combat Frenzy", "level": 16, "quality": 0, "enabled": true }]
                }
            ]
        }));
        let inp = crate::pob_engine::build_character_input_from_live(&live, None, None);
        let sheet = handle
            .sync_character(inp, true, Duration::from_secs(20))
            .expect("sync_character must succeed");
        assert_eq!(sheet.metrics.spirit, 100, "Live Lv 69 Gemling with 0 gear Spirit MUST report 100 Spirit");
        // Verify gem color / is_support / spirit_cost metadata exposed cleanly on sheet.skills!
        let flat_gems: Vec<&PobImportedGem> = sheet.skills.iter().flat_map(|g| g.gems.iter()).collect();
        let rapid_atk = flat_gems.iter().find(|g| g.name == "Rapid Attacks II").expect("Rapid Attacks II");
        assert_eq!(rapid_atk.color.as_deref(), Some("G"));
        assert!(rapid_atk.is_support);
        assert_eq!(rapid_atk.spirit_cost, 0);
        let ele_arm = flat_gems.iter().find(|g| g.name == "Elemental Armament II").expect("Elemental Armament II");
        assert_eq!(ele_arm.color.as_deref(), Some("R"));
        assert!(ele_arm.is_support);
        let clarity2 = flat_gems.iter().find(|g| g.name == "Clarity II").expect("Clarity II");
        assert_eq!(clarity2.color.as_deref(), Some("B"));
        assert!(clarity2.is_support);
        assert_eq!(clarity2.spirit_cost, 20);
        let hot = flat_gems.iter().find(|g| g.name == "Herald of Thunder").expect("Herald of Thunder");
        assert!(!hot.is_support);
        assert_eq!(hot.spirit_cost, 30);

        handle.shutdown();
    }

    #[test]
    fn v820_dps_checker_swap_fair_runes_and_boss_autodetect() {
        let handle = PoBEngineHandle::spawn(None);
        let st = handle
            .wait_until_ready(Duration::from_secs(30))
            .expect("PoB2 worker must boot");
        assert!(st.ready);

        let equipped_xbow = r#"Rarity: RARE
Soul Core
Cumbrous Crossbow
Crafted: true
Item Level: 71
Quality: 20
Sockets: S S
Rune: Greater Storm Rune
Rune: Greater Storm Rune
LevelReq: 54
Implicits: 3
{enchant}{rune}Adds 2 to 60 Lightning Damage
{enchant}{rune}Bonded: 60% increased Magnitude of Shock you inflict
+1 to Ballista Totem Limit
Adds 53 to 98 Fire Damage
Adds 4 to 109 Lightning Damage
99% increased Elemental Damage with Attacks
14% increased Attack Speed
25% reduced Attribute Requirements
Grants 5 Life per Enemy Hit"#;

        let agony_core = r#"Item Class: Crossbows
Rarity: Rare
Agony Core
Esoteric Crossbow
--------
Physical Damage: 79-236 (augmented)
Fire Damage: 41-70 (fire)
Critical Hit Chance: 6.35% (augmented)
Attacks per Second: 1.45
Reload Time: 0.95
--------
Requires: Level 61, 55 (augmented) Str, 55 (augmented) Dex
--------
Item Level: 71
--------
{ Implicit Modifier }
16(15-20)% chance to double Projectiles of Merging Skills
--------
{ Prefix Modifier "Mercenary's" (Tier: 5) — Damage, Physical, Attack }
43(35-44)% increased Physical Damage
+88(73-97) to Accuracy Rating
{ Prefix Modifier "Scorching" (Tier: 5) — Damage, Elemental, Fire, Attack }
Adds 41(36-49) to 70(54-74) Fire Damage
{ Prefix Modifier "Bloodthirsty" (Tier: 4) — Damage, Physical, Attack }
128(110-134)% increased Physical Damage
{ Suffix Modifier "of the Sharpshooter" (Tier: 3) }
+3 to Level of all Projectile Skills
{ Suffix Modifier "of Disaster" (Tier: 4) — Attack, Critical }
27(27-36)% increased Critical Hit Chance"#;

        let mut gear = BTreeMap::new();
        gear.insert("Weapon 1".to_string(), equipped_xbow.to_string());

        let mk_gem = |name: &str, level: u32| PobGemInput {
            name: name.to_string(),
            game_id: None,
            level,
            quality: 0,
            enabled: true,
            count: 1,
            skill_minion: None,
            skill_minion_skill: None,
        };
        let input = PobCharacterInput {
            class_name: "Mercenary".to_string(),
            ascendancy_name: "Gemling Legionnaire".to_string(),
            level: 69,
            equipped_gear: gear,
            skills: vec![
                PobSkillGroupInput {
                    label: "Galvanic Rounds".to_string(),
                    role: "buff".to_string(),
                    enabled: true,
                    include_in_full_dps: false,
                    weapon_set: 0,
                    gems: vec![mk_gem("Galvanic Rounds", 14), mk_gem("Innervate", 1), mk_gem("Fork", 1)],
                },
                PobSkillGroupInput {
                    label: "Shockburst Shards".to_string(),
                    role: "buff".to_string(),
                    enabled: true,
                    include_in_full_dps: false,
                    weapon_set: 0,
                    gems: vec![
                        mk_gem("Shockburst Shards", 13),
                        mk_gem("Close Combat II", 1),
                        mk_gem("Elemental Confluence", 1),
                        mk_gem("Double Barrel III", 1),
                    ],
                },
                PobSkillGroupInput {
                    label: "Rapid Shot".to_string(),
                    role: "clear".to_string(),
                    enabled: true,
                    include_in_full_dps: false,
                    weapon_set: 0,
                    gems: vec![
                        mk_gem("Rapid Shot", 14),
                        mk_gem("Rapid Attacks II", 1),
                        mk_gem("Efficiency II", 1),
                        mk_gem("Fresh Clip", 1),
                    ],
                },
            ],
            config: PobCombatConfig {
                custom_mods: vec![
                    "+80 to Strength".to_string(),
                    "+110 to Dexterity".to_string(),
                    "+50 to Intelligence".to_string(),
                ],
                ..PobCombatConfig::default()
            },
            ..Default::default()
        };

        let sheet = handle
            .sync_character(input, true, Duration::from_secs(20))
            .expect("sync_character must succeed");

        // 1. Boss skill auto-detected cleanly even when role was "buff"!
        assert_eq!(sheet.clear_skill_name, "Rapid Shot");
        assert_eq!(
            sheet.boss_skill_name.as_deref(),
            Some("Shockburst Shards"),
            "Shockburst Shards must auto-detect as boss skill over Galvanic Rounds (Fork)"
        );
        assert!(
            sheet.boss_dps.unwrap_or(0.0) > 100.0,
            "Auto-detected Shockburst Shards boss DPS must be > 0, got {:?}",
            sheet.boss_dps
        );

        // 2. Equipped Weapon 1 slot summary exposes real PoB2 weaponDps & attackRate!
        let w1 = sheet.equipped_slots.get("Weapon 1").expect("Weapon 1 slot");
        assert!(
            w1.weapon_dps.unwrap_or(0.0) > 250.0,
            "Weapon 1 summary must expose real PoB2 weaponDps, got {:?}",
            w1.weapon_dps
        );
        assert!(w1.attack_rate.unwrap_or(0.0) > 1.2);

        // 3. Self-comparing equipped Weapon 1: ONLY Weapon 1 (no phantom Weapon 1 Swap!) & NO bogus pinnacle-rune Fair Upgrade!
        let self_cmp = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: equipped_xbow.to_string(),
                    slot_name: None,
                    simulate_fair_sockets: true,
                },
                Duration::from_secs(15),
            )
            .expect("self compare");
        assert_eq!(self_cmp.best_slot.as_deref(), Some("Weapon 1"));
        assert!(
            !self_cmp.all_slots.iter().any(|s| s.slot_name == "Weapon 1 Swap"),
            "Single-weapon build must NEVER probe phantom mirrored Weapon 1 Swap slot! slots={:?}",
            self_cmp.all_slots.iter().map(|s| &s.slot_name).collect::<Vec<_>>()
        );
        if let Some(sfc) = self_cmp.fair_compare.as_ref() {
            assert_ne!(
                sfc.delta.verdict, "UPGRADE",
                "Self-comparing equipped Greater Storm Rune weapon must NOT emit bogus UPGRADE! got {:?}",
                (&sfc.added_runes, &sfc.delta.verdict, sfc.delta.clear_dps_pct)
            );
            for rn in &sfc.added_runes {
                assert!(
                    !rn.contains("Thane") && !rn.contains("Saqawal") && !rn.contains("Farrul") && !rn.contains("Perfect ") && !rn.contains("Soul Core"),
                    "Self-compare must NEVER invent pinnacle/Perfect/Soul Core runes! got {:?}",
                    sfc.added_runes
                );
            }
        }

        // 4. Comparing Agony Core: evaluates Weapon 1 ONLY, populates real bossDpsPct, and Fair Compare uses standard <=Lv30 runes (NEVER Thane Myrk's / Saqawal's)!
        let agony_cmp = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: agony_core.to_string(),
                    slot_name: None,
                    simulate_fair_sockets: true,
                },
                Duration::from_secs(15),
            )
            .expect("agony core compare");
        assert_eq!(agony_cmp.best_slot.as_deref(), Some("Weapon 1"));
        assert!(
            !agony_cmp.all_slots.iter().any(|s| s.slot_name == "Weapon 1 Swap"),
            "Agony Core must NOT probe phantom Weapon 1 Swap slot"
        );
        let best = agony_cmp.best.as_ref().expect("best eval");
        assert!(
            best.boss_dps_pct.is_some(),
            "Agony Core compare must include Shockburst Shards bossDpsPct!"
        );
        let fc = agony_cmp.fair_compare.as_ref().expect("Agony Core 0S/0Q should get Fair Compare");
        for rn in &fc.added_runes {
            assert!(
                !rn.contains("Thane") && !rn.contains("Saqawal") && !rn.contains("Farrul") && !rn.contains("Perfect ") && !rn.contains("Soul Core"),
                "Fair Compare must NOT invent pinnacle/Perfect/Soul Core runes when equipped weapon uses Greater Storm Runes! got {:?}",
                fc.added_runes
            );
        }
        println!(
            "v8.2.0 DPS Checker Verified: Clear={} Boss={:?} ({:.1} DPS) | Agony Core Raw={:+.1}% Clear / {:+.1}% Boss | Fair({:?})={:+.1}% Clear / {:+.1}% Boss ({})",
            sheet.clear_skill_name,
            sheet.boss_skill_name,
            sheet.boss_dps.unwrap_or(0.0),
            best.clear_dps_pct,
            best.boss_dps_pct.unwrap_or(0.0),
            fc.added_runes,
            fc.delta.clear_dps_pct,
            fc.delta.boss_dps_pct.unwrap_or(0.0),
            fc.delta.verdict,
        );

        // 5. Pass-2 edge-case guards:
        //    (a) 0%Q candidate with already-optimal Lv30 runes must add +20%Q ONLY (no bogus Re-socket!)
        let zero_q_optimal_runes = equipped_xbow
            .replace("Quality: 20", "Quality: 0")
            .replace("Greater Storm Rune", "Greater Rune of Alacrity")
            .replace("{enchant}{rune}Adds 2 to 60 Lightning Damage", "{enchant}{rune}16% increased Attack Speed")
            .replace("{enchant}{rune}Bonded: 60% increased Magnitude of Shock you inflict", "");
        let zero_q_cmp = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: zero_q_optimal_runes,
                    slot_name: Some("Weapon 1".to_string()),
                    simulate_fair_sockets: true,
                },
                Duration::from_secs(15),
            )
            .expect("zero_q_optimal_runes compare");
        let zfc = zero_q_cmp.fair_compare.as_ref().expect("0%Q candidate must get +20%Q fairCompare");
        assert_eq!(zfc.added_quality, 20);
        assert!(
            zfc.added_runes.is_empty() && !zfc.replaced_pre_socketed,
            "Unchanged optimal runes with +20%Q must NOT emit bogus Re-socket! got added_runes={:?}, replaced={}",
            zfc.added_runes,
            zfc.replaced_pre_socketed
        );

        //    (b) 0%Q candidate with superior 2x Perfect Storm Rune must NEVER be destructively downgraded to Greater!
        let superior_cand = equipped_xbow
            .replace("Quality: 20", "Quality: 0")
            .replace("Greater Storm Rune", "Perfect Storm Rune")
            .replace("Adds 2 to 60 Lightning Damage", "Adds 2 to 72 Lightning Damage");
        let sup_cmp = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: superior_cand,
                    slot_name: Some("Weapon 1".to_string()),
                    simulate_fair_sockets: true,
                },
                Duration::from_secs(15),
            )
            .expect("superior candidate compare");
        let sup_raw = sup_cmp.best.as_ref().expect("superior raw delta");
        let sup_fc = sup_cmp.fair_compare.as_ref().expect("superior 0%Q candidate gets +20%Q fairCompare");
        assert!(
            sup_fc.added_runes.is_empty() && !sup_fc.replaced_pre_socketed,
            "Candidate's own Perfect Storm Runes must be locked & NEVER downgraded! got added_runes={:?}",
            sup_fc.added_runes
        );
        assert!(
            sup_fc.delta.clear_dps_pct >= sup_raw.clear_dps_pct,
            "Adding +20%Q while keeping Perfect Storm Runes must improve DPS ({} vs raw {})",
            sup_fc.delta.clear_dps_pct,
            sup_raw.clear_dps_pct
        );

        handle.shutdown();
    }

    #[test]
    fn v830_compare_forensic_regression_guards() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("pob2-runtime")
            .join("bundle");
        let handle = PoBEngineHandle::spawn(Some(dir));
        let _ = handle.wait_until_ready(Duration::from_secs(30)).expect("worker ready");

        // Sync Cnvert Lv 65 with a strong 50%-catalyzed Breach Ring in Ring 1 and weak Ring 2 so we test multi-slot pinning & Breach 50% vs Normal 20% Catalyst parity
        let mut input = sample_cnvert_input();
        input.level = 65;
        let strong_ring1 = r#"Item Class: Rings
Rarity: Rare
Storm Coil
Breach Ring
--------
Quality (Attack Modifiers): +50% (augmented)
--------
Item Level: 75
--------
+80 to maximum Life
Adds 14 to 28 Lightning Damage to Attacks
+35% to Cold Resistance
+32% to Lightning Resistance"#;
        let weak_ring2 = r#"Item Class: Rings
Rarity: Magic
Iron Ring of the Worthy
Iron Ring
--------
Item Level: 20
--------
+10 to maximum Life"#;
        input.equipped_gear.insert("Ring 1".to_string(), strong_ring1.to_string());
        input.equipped_gear.insert("Ring 2".to_string(), weak_ring2.to_string());
        let _sheet = handle
            .sync_character(input, false, Duration::from_secs(15))
            .expect("sync_character must succeed");

        // 1. Multi-slot self-compare pinning: hovering strong equipped Ring 1 must report alreadyEquippedSlot="Ring 1"
        //    AND pin bestSlot="Ring 1" (NOT promote Ring 2 as a fake UPGRADE!)
        let self_ring = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: strong_ring1.to_string(),
                    slot_name: None,
                    simulate_fair_sockets: true,
                },
                Duration::from_secs(15),
            )
            .expect("self ring compare");
        assert_eq!(
            self_ring.already_equipped_slot.as_deref(),
            Some("Ring 1"),
            "Self-compare must detect Ring 1 as alreadyEquippedSlot"
        );
        assert_eq!(
            self_ring.best_slot.as_deref(),
            Some("Ring 1"),
            "Multi-slot self-compare MUST pin bestSlot to alreadyEquippedSlot (Ring 1), not Ring 2!"
        );

        // 2. Distinct-state copy guard (Pass-2 fix): un-catalyzed copy of same Ring 1 must NOT falsely match alreadyEquippedSlot!
        let uncatalyzed_ring1 = strong_ring1.replace("Quality (Attack Modifiers): +50% (augmented)\n--------\n", "");
        let copy_ring = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: uncatalyzed_ring1,
                    slot_name: None,
                    simulate_fair_sockets: true,
                },
                Duration::from_secs(15),
            )
            .expect("uncatalyzed ring copy compare");
        assert!(
            copy_ring.already_equipped_slot.is_none(),
            "Uncatalyzed copy of Ring 1 has different catalystQuality and MUST NOT match alreadyEquippedSlot! got {:?}",
            copy_ring.already_equipped_slot
        );

        // 3. Breach Ring gets 50% Catalyst cap & Gold Ring clamps to 20% Catalyst cap in Fair Compare (equipped Ring 1 is 50% Attack Breach Ring)
        let breach_ring = r#"Item Class: Rings
Rarity: Rare
Vortex Loop
Breach Ring
--------
Item Level: 78
--------
+65 to maximum Life
Adds 12 to 24 Lightning Damage to Attacks
+30% to Cold Resistance"#;
        let breach_cmp = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: breach_ring.to_string(),
                    slot_name: Some("Ring 1".to_string()),
                    simulate_fair_sockets: true,
                },
                Duration::from_secs(15),
            )
            .expect("breach ring compare");
        let bfc = breach_cmp.fair_compare.as_ref().expect("Breach Ring must get 50% Fair Compare");
        assert_eq!(
            bfc.simulated_catalyst_quality, 50,
            "Breach Ring Fair Compare catalyst cap must be 50%, got {:?}",
            bfc
        );
        let gold_ring = breach_ring.replace("Breach Ring", "Gold Ring");
        let gold_cmp = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: gold_ring,
                    slot_name: Some("Ring 1".to_string()),
                    simulate_fair_sockets: true,
                },
                Duration::from_secs(15),
            )
            .expect("gold ring compare");
        let gfc = gold_cmp.fair_compare.as_ref().expect("Gold Ring must get 20% Fair Compare");
        assert_eq!(
            gfc.simulated_catalyst_quality, 20,
            "Normal Gold Ring Fair Compare catalyst cap must clamp to 20%, got {:?}",
            gfc
        );

        // 4. Darkness Enthroned belt (socketedAugmentTypeOverride) gets Fair Compare rune simulation & never picks socket-bound Aldur runes
        let darkness_belt = r#"Item Class: Belts
Rarity: Unique
Darkness Enthroned
Fine Belt
--------
Sockets: S S
--------
Item Level: 75
--------
Has 2 Abyssal Sockets
50% increased effect of Socketed Items"#;
        let belt_cmp = handle
            .compare_item(
                PobItemCompareRequest {
                    raw_text: darkness_belt.to_string(),
                    slot_name: Some("Belt".to_string()),
                    simulate_fair_sockets: true,
                },
                Duration::from_secs(15),
            )
            .expect("Darkness Enthroned compare");
        if let Some(dfc) = belt_cmp.fair_compare.as_ref() {
            for rn in &dfc.added_runes {
                assert!(
                    !rn.contains("Aldur") && !rn.contains("Masterwork"),
                    "Fair Compare must NEVER select socket-bound Aldur or Masterwork crafting runes! got {:?}",
                    dfc.added_runes
                );
            }
        }

        // 5. compare_items_batch parity: Unidentified items are rejected cleanly (not scored as upgrades)
        let unid_ring = r#"Item Class: Rings
Rarity: Rare
Gold Ring
--------
Item Level: 75
--------
Unidentified"#;
        let batch = handle
            .compare_items_batch(
                PobBatchCompareRequest {
                    items: vec![
                        PobBatchItemInput {
                            id: "unid".to_string(),
                            raw_text: unid_ring.to_string(),
                        },
                        PobBatchItemInput {
                            id: "breach".to_string(),
                            raw_text: breach_ring.to_string(),
                        },
                    ],
                    slot_name: Some("Ring 2".to_string()),
                    mode: "balanced".to_string(),
                    simulate_fair_sockets: true,
                },
                Duration::from_secs(15),
            )
            .expect("batch compare must succeed");
        let unid_entry = batch.results.iter().find(|r| r.id == "unid").expect("unid entry");
        assert!(
            unid_entry.error.is_some()
                || unid_entry
                    .delta
                    .as_ref()
                    .map(|b| b.verdict == "UNIDENTIFIED")
                    .unwrap_or(false),
            "Batch compare must flag Unidentified item cleanly, got {:?}",
            unid_entry
        );
        let breach_entry = batch.results.iter().find(|r| r.id == "breach").expect("breach entry");
        assert!(breach_entry.delta.is_some(), "Breach ring batch entry must evaluate cleanly");

        handle.shutdown();
    }

    #[test]
    fn v840_advisors_refund_runes_slot_weights_and_craft_guards() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("pob2-runtime")
            .join("bundle");
        let handle = PoBEngineHandle::spawn(Some(dir));
        let _ = handle.wait_until_ready(Duration::from_secs(30)).expect("worker ready");

        // Sync endgame Lv 75 character with real allocated passive branches + 5 campaign Quest Reward nodes (46213, 14354, 55625, 34570, 17386)
        let mut input = sample_cnvert_input();
        input.level = 75;
        let _seed_sheet = handle
            .sync_character(input.clone(), false, Duration::from_secs(15))
            .expect("seed sync_character must succeed");
        let np_seed = handle
            .compute_node_power(
                PobNodePowerRequest {
                    mode: "balanced".to_string(),
                    limit: Some(10),
                    node_ids: vec![],
                    string_ids: vec![],
                },
                Duration::from_secs(15),
            )
            .expect("seed compute_node_power");
        let mut alloc_branch: Vec<u32> = Vec::new();
        for n in np_seed.nodes.iter().take(4) {
            for &pid in &n.path_node_ids {
                if !alloc_branch.contains(&pid) {
                    alloc_branch.push(pid);
                }
            }
        }
        input.passive_node_ids = alloc_branch;
        input.quest_reward_node_ids = vec![46213, 14354, 55625, 34570, 17386];
        let _sheet = handle
            .sync_character(input, false, Duration::from_secs(15))
            .expect("sync_character must succeed");

        // 1. P2 P0-1: compute_node_power refundCandidates MUST NOT be empty with >= 4 Quest Rewards, and MUST NEVER include quest reward IDs!
        let np = handle
            .compute_node_power(
                PobNodePowerRequest {
                    mode: "balanced".to_string(),
                    limit: Some(10),
                    node_ids: vec![],
                    string_ids: vec![],
                },
                Duration::from_secs(15),
            )
            .expect("compute_node_power must succeed");
        assert!(
            !np.refund_candidates.is_empty(),
            "Endgame build with 5 Quest Reward nodes MUST still produce refundCandidates!"
        );
        let quest_ids: [u32; 5] = [46213, 14354, 55625, 34570, 17386];
        for rc in &np.refund_candidates {
            assert!(
                !quest_ids.contains(&rc.node_id),
                "Quest reward node {} must NEVER be proposed as a refund candidate!",
                rc.node_id
            );
            for rid in &rc.removed_node_ids {
                assert!(
                    !quest_ids.contains(rid),
                    "Quest reward node {} must NEVER leak into removedNodeIds of refund {}!",
                    rid,
                    rc.name
                );
            }
        }

        // 2. P2 P0-2: recommend_runes MUST NEVER recommend socket-bound (`Legacy of *`, `Aldur`, `Atziri's Soul Core`) or crafting (`Masterwork Rune`) runes!
        let rune_adv = handle
            .recommend_runes(
                PobRuneAdvisorRequest {
                    slot_name: None,
                    mode: "balanced".to_string(),
                    limit: Some(15),
                },
                Duration::from_secs(15),
            )
            .expect("recommend_runes must succeed");
        for r in &rune_adv.recommendations {
            assert!(
                !r.rune_name.contains("Legacy of ")
                    && !r.rune_name.contains("Aldur")
                    && !r.rune_name.contains("Atziri's Soul Core")
                    && r.rune_name != "Masterwork Rune",
                "recommend_runes must NEVER recommend unobtainable socket-bound/crafting rune: {}",
                r.rune_name
            );
        }

        // 3. P2 P0-4: compute_slot_weights for Jewel must return tested_mods > 0 (not 0)!
        let jewel_sw = handle
            .compute_slot_weights(
                PobSlotWeightsRequest {
                    slot_name: "Jewel 1".to_string(),
                    mode: "balanced".to_string(),
                    item_category: None,
                    max_mods: Some(10),
                },
                Duration::from_secs(15),
            )
            .expect("compute_slot_weights for Jewel");
        if jewel_sw.error.is_none() {
            assert!(
                jewel_sw.tested_mods > 0,
                "Jewel slot weights must resolve BaseJewel/AnyJewel and test > 0 mods!"
            );
        }

        // 4. P2 P1-1 & P2-3: Dusk Ring gets 4P/2S dynamic limits, and preview_craft_mod rejects Unidentified items cleanly
        let dusk_ring = "Item Class: Rings\nRarity: Rare\nTwilight Coil\nDusk Ring\n--------\nItem Level: 78\n--------\n+1 Prefix Modifier allowed (implicit)\n-1 Suffix Modifier allowed (implicit)\n--------\n+70 to maximum Life\nAdds 12 to 24 Lightning Damage to Attacks\n+30% to Fire Resistance\n+32% to Cold Resistance";
        let dusk_craft = handle
            .analyze_craft(
                PobCraftAnalysisRequest {
                    raw_text: dusk_ring.to_string(),
                    slot_name: Some("Ring 1".to_string()),
                    mode: "quick".to_string(),
                },
                Duration::from_secs(15),
            )
            .expect("Dusk Ring craft analysis");
        assert!(dusk_craft.ok, "Dusk Ring craft analysis must succeed: {:?}", dusk_craft.error);
        assert_eq!(dusk_craft.max_prefixes, 4, "Dusk Ring must have 4 maxPrefixes!");
        assert_eq!(dusk_craft.max_suffixes, 2, "Dusk Ring must have 2 maxSuffixes!");

        let unid_preview = handle
            .preview_craft_mod(
                PobCraftPreviewRequest {
                    raw_text: "Item Class: Crossbows\nRarity: Rare\nDyad Crossbow\n--------\nItem Level: 78\n--------\nUnidentified".to_string(),
                    slot_name: Some("Weapon 1".to_string()),
                    mod_id: String::new(),
                    mod_text: "+50 to maximum Life".to_string(),
                },
                Duration::from_secs(10),
            )
            .expect("Unidentified preview must return structured error");
        assert!(
            !unid_preview.ok,
            "preview_craft_mod MUST reject Unidentified items cleanly!"
        );

        handle.shutdown();
    }
}
