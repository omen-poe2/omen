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
    CompareItemsMulti {
        req: PobMultiCompareRequest,
        reply: Reply<PobMultiCompareResult>,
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
    GetCraftBaseCatalog {
        reply: Reply<CraftBaseCatalog>,
    },
    GetCraftModPool {
        req: PobCraftPoolRequest,
        reply: Reply<CraftStudioModPool>,
    },
    ParseCraftItem {
        req: PobCraftParseRequest,
        reply: Reply<PobCraftParsedItem>,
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
            WorkerCmd::CompareItemsMulti { reply, .. } => {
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
            WorkerCmd::GetCraftBaseCatalog { reply } => {
                let _ = reply.send(Err(msg.to_string()));
            }
            WorkerCmd::GetCraftModPool { reply, .. } => {
                let _ = reply.send(Err(msg.to_string()));
            }
            WorkerCmd::ParseCraftItem { reply, .. } => {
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

    pub fn compare_items_multi(
        &self,
        mut req: PobMultiCompareRequest,
        timeout: Duration,
    ) -> Result<PobMultiCompareResult, String> {
        req.items.truncate(12);
        self.send_and_wait(|reply| WorkerCmd::CompareItemsMulti { req, reply }, timeout)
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

    pub fn get_craft_base_catalog(&self, timeout: Duration) -> Result<CraftBaseCatalog, String> {
        self.send_and_wait(|reply| WorkerCmd::GetCraftBaseCatalog { reply }, timeout)
    }

    pub fn get_craft_mod_pool(
        &self,
        req: PobCraftPoolRequest,
        timeout: Duration,
    ) -> Result<CraftStudioModPool, String> {
        self.send_and_wait(|reply| WorkerCmd::GetCraftModPool { req, reply }, timeout)
    }

    pub fn parse_craft_item(
        &self,
        req: PobCraftParseRequest,
        timeout: Duration,
    ) -> Result<PobCraftParsedItem, String> {
        self.send_and_wait(|reply| WorkerCmd::ParseCraftItem { req, reply }, timeout)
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
    // Complete key (C6 + v8.7): (state_hash, slot_lower, mode_lower, item_category_lower, jewel_base_lower, max_mods)
    let mut weights_cache: BoundedCache<(String, String, String, String, String, Option<u32>), PobSlotWeightsResult> =
        BoundedCache::new(WEIGHTS_CACHE_MAX);
    // Complete key (C6 + v8.7): (state_hash, slot_lower, mode_lower, Option<max_level>, Option<limit>)
    let mut unique_cache: BoundedCache<(String, String, String, Option<u32>, Option<u32>), PobUniqueAdvisorResult> =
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
    // Bounded 64-entry LRU cache for Craft Studio mod pools: (state_hash, base_lower, ilvl, include_pob, slot_lower)
    let mut craft_pool_cache: BoundedCache<(String, String, u32, bool, String), CraftStudioModPool> =
        BoundedCache::new(CRAFT_CACHE_MAX);
    let mut craft_catalog_cache: Option<CraftBaseCatalog> = None;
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
                        craft_catalog_cache = None;
                        craft_pool_cache.clear();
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
            WorkerCmd::CompareItemsMulti { mut req, reply } => {
                req.items.truncate(12);
                let res: Result<PobMultiCompareResult, String> =
                    call_bridge(&pob, "compare_items_multi", &req);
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
                    req.jewel_base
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
                    req.mode
                        .as_deref()
                        .unwrap_or("balanced")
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
            WorkerCmd::GetCraftBaseCatalog { reply } => {
                if let Some(ref cached) = craft_catalog_cache {
                    let _ = reply.send(Ok(cached.clone()));
                    continue;
                }
                let res: Result<CraftBaseCatalog, String> =
                    call_bridge_noarg(&pob, "get_craft_base_catalog");
                if let Ok(ref val) = res {
                    if val.ok && !val.bases.is_empty() {
                        craft_catalog_cache = Some(val.clone());
                    }
                }
                let _ = reply.send(res);
            }
            WorkerCmd::GetCraftModPool { req, reply } => {
                let state_key = if req.include_pob_impact {
                    current_state_hash.clone()
                } else {
                    String::new()
                };
                let slot_key = req
                    .slot_name
                    .as_deref()
                    .unwrap_or("")
                    .trim()
                    .to_lowercase();
                let cache_key = (
                    state_key,
                    req.base_name.trim().to_lowercase(),
                    req.item_level,
                    req.include_pob_impact,
                    slot_key,
                );
                if let Some(mut cached) = craft_pool_cache.get_lru(&cache_key) {
                    cached.cached = true;
                    cached.elapsed_ms = 0;
                    let _ = reply.send(Ok(cached));
                    continue;
                }
                let mut res: Result<CraftStudioModPool, String> =
                    call_bridge(&pob, "get_craft_mod_pool", &req);
                if let Ok(ref mut val) = res {
                    val.cached = false;
                    if val.ok && val.error.is_none() {
                        craft_pool_cache.insert(cache_key, val.clone());
                    }
                    if let Ok(mut st) = status.write() {
                        st.total_calcs += 1;
                        st.last_calc_ms = t0.elapsed().as_millis() as u64;
                    }
                }
                let _ = reply.send(res);
            }
            WorkerCmd::ParseCraftItem { req, reply } => {
                let res: Result<PobCraftParsedItem, String> =
                    call_bridge(&pob, "parse_craft_item", &req);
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
#[path = "worker_tests.rs"]
mod tests;
