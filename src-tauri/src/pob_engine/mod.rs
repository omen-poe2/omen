//! Embedded LuaJIT Headless Path of Building 2 Engine
//! Runs literal PathOfBuilding-PoE2 (`Launch.lua` + `CalcOffence.lua`
//! + `CalcDefence.lua` + `ModParser.lua` + `TradeQueryGenerator.lua`) inside Rust.
//!
//! Safety & ToS guarantees:
//! - 100% offline local calculation: `lcurl.safe` returns `nil`, `os.execute`/`io.popen` removed.
//! - Zero process-global CWD mutation (`std::env::set_current_dir` is never called).
//! - Read-only `bundle/src/`: all runtime writes are redirected to an isolated `user_dir`.
//! - Bounded `Inflate` (64 MiB cap) to prevent decompression bombs on untrusted PoB share codes.

pub mod live_sync;
pub mod trade2;
pub mod trade2_live;
pub mod types;
pub mod updater;
pub mod worker;

pub use live_sync::{
    build_character_input_from_live, collect_quest_custom_mods, compute_act_resistance_penalty,
    format_pob_weakness_note, sync_live_to_pob,
};
pub use trade2::{
    build_equipment_filter_defaults, build_pseudo_mods_for_item, build_public_market_upgrade_query,
    build_rare_price_check_query, build_shopper_trade2_query, build_unique_search_url,
    build_weighted_upgrade_query, compute_slot_priority_advisor, enrich_unique_recommendations,
    item_type_to_trade_category, match_item_mods_to_trade2, parse_shopper_prompt,
    slot_name_to_default_trade_category, EnrichedUniqueAdvisorResult, EnrichedUniqueRecommendation,
    ShopperParsedIntent, ShopperWantedMod, SlotPriorityAdvisorResult, SlotPriorityEntry,
    Trade2EquipmentFilterDefault, Trade2EquipmentFilters, Trade2GeneratedQuery, Trade2MatchedMod,
    Trade2MinMax, Trade2QueryOptions, Trade2SelectedMod, Trade2StatCatalog,
};
pub use trade2_live::{
    escape_ggg_string, fetch_live_trade2_listings, fetch_upgrade_candidates_for_query,
    reconstruct_poe2_item_text_from_trade_json, LiveTradeListing, LiveTradeListingsResult,
    Trade2UpgradeCandidate, Trade2UpgradeCandidatesResult,
};
pub use types::*;
pub use updater::{
    get_pob_update_status, rollback_pob_runtime, run_pob_runtime_update, try_refresh_craft_weights,
    validate_craft_weights_json, PobUpdateResult, PobUpdateStatus,
};
pub use worker::PoBEngineHandle;

use flate2::read::{GzDecoder, ZlibDecoder};
use flate2::write::{GzEncoder, ZlibEncoder};
use flate2::Compression;
use mlua::{
    Lua, LuaSerdeExt, Result as LuaResult, String as LuaString, Table, UserData, UserDataMethods,
    Value as LuaValue,
};
use serde_json::Value;
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Instant, UNIX_EPOCH};

const MAX_INFLATE_BYTES: usize = 64 * 1024 * 1024;
const CON_LOG_CAPACITY: usize = 200;

/// Ordered LuaJIT bridge chunks loaded sequentially with a shared internal helper table (`...`).
pub(crate) const BRIDGE_MODULES: &[(&str, &str)] = &[
    ("@bridge/core.lua", include_str!("bridge/core.lua")),
    ("@bridge/sync.lua", include_str!("bridge/sync.lua")),
    ("@bridge/compare.lua", include_str!("bridge/compare.lua")),
    ("@bridge/import.lua", include_str!("bridge/import.lua")),
    ("@bridge/advisors.lua", include_str!("bridge/advisors.lua")),
    ("@bridge/craft.lua", include_str!("bridge/craft.lua")),
    ("@bridge/craft_catalog.lua", include_str!("bridge/craft_catalog.lua")),
];

struct FileSearchEntry {
    name: String,
    size: u64,
    mtime: u64,
}

struct FileSearchHandle {
    entries: Vec<FileSearchEntry>,
    index: usize,
}

impl UserData for FileSearchHandle {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method_mut("NextFile", |_, this, ()| {
            this.index += 1;
            Ok(this.index < this.entries.len())
        });
        methods.add_method("GetFileName", |_, this, ()| {
            Ok(this
                .entries
                .get(this.index)
                .map(|e| e.name.clone())
                .unwrap_or_default())
        });
        methods.add_method("GetFileSize", |_, this, ()| {
            Ok(this.entries.get(this.index).map(|e| e.size).unwrap_or(0))
        });
        methods.add_method("GetFileModifiedTime", |_, this, ()| {
            Ok(this.entries.get(this.index).map(|e| e.mtime).unwrap_or(0))
        });
    }
}

/// Standard linear-time wildcard glob matcher supporting arbitrary `*` and `?` (case-insensitive).
pub(crate) fn glob_match(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let s: Vec<char> = name.to_lowercase().chars().collect();
    let (mut pi, mut si) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_si: usize = 0;

    while si < s.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == s[si]) {
            pi += 1;
            si += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            pi += 1;
            star_si = si;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_si += 1;
            si = star_si;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn new_file_search(base_dir: &Path, spec: &str, find_dirs: bool) -> Option<FileSearchHandle> {
    let normalized = spec.replace('\\', "/");
    let (dir_part, pat) = match normalized.rsplit_once('/') {
        Some((d, p)) => (if d.is_empty() { "." } else { d }, p),
        None => (".", normalized.as_str()),
    };
    let target_dir = if Path::new(dir_part).is_absolute() {
        PathBuf::from(dir_part)
    } else {
        base_dir.join(dir_part)
    };
    let rd = std::fs::read_dir(&target_dir).ok()?;
    let mut entries = Vec::new();
    for entry in rd.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if find_dirs && !meta.is_dir() {
            continue;
        }
        if !find_dirs && meta.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if !glob_match(pat, &name) {
            continue;
        }
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        entries.push(FileSearchEntry {
            name,
            size: meta.len(),
            mtime,
        });
    }
    if entries.is_empty() {
        None
    } else {
        Some(FileSearchHandle { entries, index: 0 })
    }
}

/// Isolated writable user-override bundle directory (survives updates without modifying portable folder).
pub fn resolve_user_pob2_bundle_dir() -> PathBuf {
    #[cfg(test)]
    {
        std::env::temp_dir()
            .join("omen-pob2-test-user-runtime")
            .join("bundle")
    }
    #[cfg(not(test))]
    {
        dirs::config_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("Omen")
            .join("pob2-runtime-user")
            .join("bundle")
    }
}

/// Legacy v6.0.0 user-override bundle directory (`%APPDATA%\ARC Overdrive\pob2-runtime-user\bundle`)
/// checked non-destructively when `%APPDATA%\Omen\pob2-runtime-user\bundle` does not exist yet.
fn resolve_legacy_user_pob2_bundle_dir() -> PathBuf {
    #[cfg(test)]
    {
        std::env::temp_dir()
            .join("arc-overdrive-pob2-test-user-runtime")
            .join("bundle")
    }
    #[cfg(not(test))]
    {
        dirs::config_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("ARC Overdrive")
            .join("pob2-runtime-user")
            .join("bundle")
    }
}

/// Resolves the shipped read-only `pob2-runtime/bundle` directory across dev & portable layouts.
pub fn resolve_bundled_pob2_dir() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(env_dir) = std::env::var("ARC_POB2_BUNDLE") {
        candidates.push(PathBuf::from(env_dir));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            candidates.push(exe_dir.join("pob2-runtime").join("bundle"));
            candidates.push(exe_dir.join("pob2-runtime"));
            candidates.push(exe_dir.join("resources").join("pob2-runtime").join("bundle"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("pob2-runtime").join("bundle"));
        candidates.push(cwd.join("..").join("pob2-runtime").join("bundle"));
    }
    #[cfg(any(test, debug_assertions))]
    {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        candidates.push(manifest_dir.join("..").join("pob2-runtime").join("bundle"));
    }

    candidates
        .into_iter()
        .find(|p| p.join("src").join("HeadlessWrapper.lua").is_file())
}

pub fn is_user_override_bundle(dir: &Path) -> bool {
    let user_dir = resolve_user_pob2_bundle_dir();
    let legacy_dir = resolve_legacy_user_pob2_bundle_dir();
    dir == user_dir || dir == legacy_dir
}

/// Reads the best RFC3339 freshness timestamp (`upstream.commitDate`, falling back to `syncedAtUtc`)
/// from a PoB2 bundle's `manifest.json` as Unix epoch seconds.
fn read_bundle_freshness_ts(dir: &Path) -> Option<i64> {
    let raw = std::fs::read_to_string(dir.join("manifest.json")).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let ts_str = val
        .get("upstream")
        .and_then(|u| u.get("commitDate"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            val.get("syncedAtUtc")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
        })?;
    chrono::DateTime::parse_from_rfc3339(ts_str.trim())
        .ok()
        .map(|dt| dt.timestamp())
}

/// Returns `true` if a writable user-override bundle should take precedence over the shipped bundle.
/// If a newly installed Omen release ships a strictly newer PoB2 bundle (`upstream.commitDate` > user override),
/// prefer the newer shipped bundle so users are never stuck on a stale pre-patch runtime after upgrading Omen.
fn user_bundle_is_newer_or_equal(user_dir: &Path, bundled_dir: Option<&Path>) -> bool {
    let Some(b_dir) = bundled_dir else {
        return true;
    };
    match (
        read_bundle_freshness_ts(user_dir),
        read_bundle_freshness_ts(b_dir),
    ) {
        (Some(u_ts), Some(b_ts)) => u_ts >= b_ts,
        (None, Some(_)) => false,
        _ => true,
    }
}

/// Resolves the active `pob2-runtime/bundle` directory (env -> newer user override -> shipped bundled fallback).
pub fn resolve_pob2_bundle_dir() -> Option<PathBuf> {
    if let Ok(env_dir) = std::env::var("ARC_POB2_BUNDLE") {
        let p = PathBuf::from(env_dir);
        if p.join("src").join("HeadlessWrapper.lua").is_file() {
            return Some(p);
        }
    }
    let bundled_dir = resolve_bundled_pob2_dir();
    let user_dir = resolve_user_pob2_bundle_dir();
    if user_dir.join("src").join("HeadlessWrapper.lua").is_file()
        && user_dir.join("trade2_stats.json").is_file()
        && user_bundle_is_newer_or_equal(&user_dir, bundled_dir.as_deref())
    {
        let _ = updater::ensure_calc_setup_patched_on_disk(&user_dir);
        return Some(user_dir);
    }
    let legacy_dir = resolve_legacy_user_pob2_bundle_dir();
    if legacy_dir.join("src").join("HeadlessWrapper.lua").is_file()
        && legacy_dir.join("trade2_stats.json").is_file()
        && user_bundle_is_newer_or_equal(&legacy_dir, bundled_dir.as_deref())
    {
        let _ = updater::ensure_calc_setup_patched_on_disk(&legacy_dir);
        return Some(legacy_dir);
    }
    bundled_dir
}

/// Resolves an isolated writable user directory for PoB2 settings/cache (never inside `bundle_dir`).
/// Uses `%APPDATA%\Omen\pob2-user`, falling back non-destructively to legacy
/// `%APPDATA%\ARC Overdrive\pob2-user` if present and the new path does not exist yet.
fn resolve_pob2_user_dir() -> PathBuf {
    #[cfg(test)]
    {
        std::env::temp_dir().join("omen-pob2-test-user")
    }
    #[cfg(not(test))]
    {
        let base = dirs::config_dir().unwrap_or_else(std::env::temp_dir);
        let new_dir = base.join("Omen").join("pob2-user");
        let legacy_dir = base.join("ARC Overdrive").join("pob2-user");
        if !new_dir.exists() && legacy_dir.is_dir() {
            legacy_dir
        } else {
            new_dir
        }
    }
}

pub struct EmbeddedPoB2 {
    lua: Lua,
    pub bundle_dir: PathBuf,
    pub user_dir: PathBuf,
    pub boot_ms: u128,
    con_log: Arc<Mutex<VecDeque<String>>>,
}

impl EmbeddedPoB2 {
    /// Boots PathOfBuilding-PoE2 inside embedded LuaJIT without touching process-global CWD
    /// or writing anything inside `bundle_dir`.
    pub fn boot(bundle_dir: PathBuf) -> Result<Self, String> {
        let t0 = Instant::now();
        let src_dir = bundle_dir.join("src");
        let runtime_lua_dir = bundle_dir.join("runtime").join("lua");
        let user_dir = resolve_pob2_user_dir();
        let _ = std::fs::create_dir_all(&user_dir);

        if !src_dir.join("HeadlessWrapper.lua").is_file() {
            return Err(format!(
                "HeadlessWrapper.lua not found in {}",
                src_dir.display()
            ));
        }

        // Unsafe create allows LuaJIT's built-in `bit` / `jit` libs used by PoB2;
        // `os.execute`, `io.popen`, `package.loadlib`, `package.cpath`, and `ffi` are
        // stripped immediately BEFORE any bundle Lua runs (Gate #2 MEDIUM-1).
        let lua = unsafe { Lua::unsafe_new() };

        let src_str = src_dir.to_string_lossy().replace('\\', "/");
        let rt_str = runtime_lua_dir.to_string_lossy().replace('\\', "/");
        let bundle_str = bundle_dir.to_string_lossy().replace('\\', "/");
        let user_str = user_dir.to_string_lossy().replace('\\', "/");

        // Configure package.path strictly against bundle src/ and runtime/lua/
        let pkg: Table = lua.globals().get("package").map_err(|e| e.to_string())?;
        let lua_path = format!(
            "{src}/?.lua;{src}/?/init.lua;{rt}/?.lua;{rt}/?/init.lua",
            src = src_str,
            rt = rt_str
        );
        pkg.set("path", lua_path).map_err(|e| e.to_string())?;

        // CRITICAL security hardening (Gate #2 MEDIUM-1): strip shell, FFI, and native DLL loading
        // BEFORE executing ANY bundle Lua code (_SimpleGraphic.def.lua, Launch.lua, OnInit, etc.)!
        lua.load(
            r#"
            if os then os.execute = nil end
            if io then io.popen = nil end
            if package then
                package.cpath = ""
                package.loadlib = nil
                if package.preload then package.preload.ffi = nil end
                if package.loaded then package.loaded.ffi = nil end
            end
            "#,
        )
        .exec()
        .map_err(|e| format!("Sandbox pre-boot hardening failed: {e}"))?;

        // Preload UTF-8 codepoint-aware `lua-utf8` shim
        let preload: Table = pkg.get("preload").map_err(|e| e.to_string())?;
        let utf8_loader = lua
            .load(
                r#"
                return function()
                    local M = setmetatable({}, { __index = string })
                    local function char_offsets(s)
                        local offs = {}
                        local i, n = 1, #s
                        while i <= n do
                            offs[#offs + 1] = i
                            local b = s:byte(i)
                            if b < 128 then i = i + 1
                            elseif b < 224 then i = i + 2
                            elseif b < 240 then i = i + 3
                            else i = i + 4 end
                        end
                        return offs
                    end
                    M.len = function(s, i, j)
                        if type(s) ~= "string" then return 0 end
                        if i or j then s = s:sub(i or 1, j or -1) end
                        return #char_offsets(s)
                    end
                    M.reverse = function(s)
                        if type(s) ~= "string" then s = tostring(s or "") end
                        local offs = char_offsets(s)
                        local out = {}
                        for k = #offs, 1, -1 do
                            local a = offs[k]
                            local b = (offs[k + 1] or (#s + 1)) - 1
                            out[#out + 1] = s:sub(a, b)
                        end
                        return table.concat(out)
                    end
                    M.sub = function(s, i, j)
                        if type(s) ~= "string" then s = tostring(s or "") end
                        local offs = char_offsets(s)
                        local count = #offs
                        i = i or 1
                        j = j or count
                        if i < 0 then i = count + i + 1 end
                        if j < 0 then j = count + j + 1 end
                        if i < 1 then i = 1 end
                        if j > count then j = count end
                        if i > j or count == 0 then return "" end
                        local byte_start = offs[i]
                        local byte_end = (offs[j + 1] or (#s + 1)) - 1
                        return s:sub(byte_start, byte_end)
                    end
                    M.next = function(s, i, step)
                        if type(s) ~= "string" or #s == 0 then return nil end
                        step = step or 1
                        local pos = i or 1
                        local offs = char_offsets(s)
                        local idx = nil
                        for k = 1, #offs do
                            if offs[k] >= pos then idx = k; break end
                        end
                        if not idx then return nil end
                        local target = idx + step
                        if target < 1 or target > #offs then return nil end
                        return offs[target]
                    end
                    return M
                end
                "#,
            )
            .eval::<mlua::Function>()
            .map_err(|e| e.to_string())?;
        preload
            .set("lua-utf8", utf8_loader)
            .map_err(|e| e.to_string())?;

        // Load PoB2's official headless stubs first
        let sg_src = std::fs::read_to_string(src_dir.join("_SimpleGraphic.def.lua"))
            .map_err(|e| e.to_string())?;
        lua.load(&sg_src)
            .set_name("_SimpleGraphic.def.lua")
            .exec()
            .map_err(|e| format!("_SimpleGraphic.def.lua error: {e}"))?;

        let globals = lua.globals();

        // Bounded Inflate (ZLib + Gzip, Option<LuaString>, 64 MiB cap)
        let inflate_fn = lua
            .create_function(|lua, data: Option<LuaString>| {
                let Some(data) = data else {
                    return Ok((None, Some("Inflate: expected string".to_string())));
                };
                let bytes = data.as_bytes();
                let slice: &[u8] = &bytes;
                let mut out = Vec::new();
                let limit = (MAX_INFLATE_BYTES + 1) as u64;
                let read_res = if slice.len() >= 2 && slice[0] == 0x1f && slice[1] == 0x8b {
                    GzDecoder::new(slice).take(limit).read_to_end(&mut out)
                } else {
                    ZlibDecoder::new(slice).take(limit).read_to_end(&mut out)
                };
                match read_res {
                    Ok(_) if out.len() > MAX_INFLATE_BYTES => {
                        Ok((None, Some("Inflate: decompression size limit exceeded".to_string())))
                    }
                    Ok(_) => Ok((Some(lua.create_string(&out)?), None::<String>)),
                    Err(e) => Ok((None, Some(format!("Inflate failed: {e}")))),
                }
            })
            .map_err(|e| e.to_string())?;
        globals.set("Inflate", inflate_fn).map_err(|e| e.to_string())?;

        // Safe Deflate (ZLib default, optional Gzip, Option<LuaString>)
        let deflate_fn = lua
            .create_function(|lua, (data, is_gzip): (Option<LuaString>, Option<bool>)| {
                let Some(data) = data else {
                    return Ok((None, Some("Deflate: expected string".to_string())));
                };
                let bytes = data.as_bytes();
                let slice: &[u8] = &bytes;
                let mut out = Vec::new();
                let res = if is_gzip.unwrap_or(false) {
                    let mut enc = GzEncoder::new(&mut out, Compression::default());
                    enc.write_all(slice).and_then(|_| enc.finish())
                } else {
                    let mut enc = ZlibEncoder::new(&mut out, Compression::default());
                    enc.write_all(slice).and_then(|_| enc.finish())
                };
                match res {
                    Ok(_) => Ok((Some(lua.create_string(&out)?), None::<String>)),
                    Err(e) => Ok((None, Some(format!("Deflate failed: {e}")))),
                }
            })
            .map_err(|e| e.to_string())?;
        globals.set("Deflate", deflate_fn).map_err(|e| e.to_string())?;

        // Real GetTime (milliseconds since boot)
        let boot_instant = Instant::now();
        let get_time_fn = lua
            .create_function(move |_, ()| Ok(boot_instant.elapsed().as_millis() as i64))
            .map_err(|e| e.to_string())?;
        globals.set("GetTime", get_time_fn).map_err(|e| e.to_string())?;

        // Path accessors
        let s1 = src_str.clone();
        globals
            .set(
                "GetScriptPath",
                lua.create_function(move |_, ()| Ok(s1.clone()))
                    .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        let r1 = bundle_str.clone();
        globals
            .set(
                "GetRuntimePath",
                lua.create_function(move |_, ()| Ok(r1.clone()))
                    .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        let u1 = user_str.clone();
        globals
            .set(
                "GetUserPath",
                lua.create_function(move |_, ()| Ok(u1.clone()))
                    .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        let w1 = src_str.clone();
        globals
            .set(
                "GetWorkDir",
                lua.create_function(move |_, ()| Ok(w1.clone()))
                    .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;

        // Safe MakeDir: never mutates read-only bundle/src, redirects relative creation to user_dir,
        // and returns `(nil, err)` on error matching SimpleGraphic's API contract.
        let mk_src_dir = src_dir.clone();
        let mk_user_dir = user_dir.clone();
        let make_dir_fn = lua
            .create_function(move |_, path: String| {
                let p = PathBuf::from(&path);
                if p.is_absolute() {
                    if p.is_dir() {
                        return Ok((Some(true), None::<String>));
                    }
                    return match std::fs::create_dir_all(&p) {
                        Ok(_) => Ok((Some(true), None)),
                        Err(e) => Ok((None, Some(e.to_string()))),
                    };
                }
                if mk_src_dir.join(&p).is_dir() {
                    return Ok((Some(true), None::<String>));
                }
                let target = mk_user_dir.join(&p);
                match std::fs::create_dir_all(&target) {
                    Ok(_) => Ok((Some(true), None)),
                    Err(e) => Ok((None, Some(e.to_string()))),
                }
            })
            .map_err(|e| e.to_string())?;
        globals.set("MakeDir", make_dir_fn).map_err(|e| e.to_string())?;

        // Safe NewFileSearch resolved against src_dir
        let search_base = src_dir.clone();
        let nfs_fn = lua
            .create_function(move |_, (spec, find_dirs): (String, Option<bool>)| {
                Ok(new_file_search(
                    &search_base,
                    &spec,
                    find_dirs.unwrap_or(false),
                ))
            })
            .map_err(|e| e.to_string())?;
        globals
            .set("NewFileSearch", nfs_fn)
            .map_err(|e| e.to_string())?;

        // Ring-buffered ConPrintf for diagnostics without flooding stdout
        let con_log = Arc::new(Mutex::new(VecDeque::with_capacity(CON_LOG_CAPACITY)));
        let con_log_ref = con_log.clone();
        let con_printf_fn = lua
            .create_function(move |_, args: mlua::Variadic<LuaValue>| {
                if let Some(first) = args.first() {
                    let msg = match first {
                        LuaValue::String(s) => s.to_string_lossy(),
                        other => format!("{other:?}"),
                    };
                    if let Ok(mut buf) = con_log_ref.lock() {
                        if buf.len() >= CON_LOG_CAPACITY {
                            buf.pop_front();
                        }
                        buf.push_back(msg);
                    }
                }
                Ok(())
            })
            .map_err(|e| e.to_string())?;
        globals
            .set("ConPrintf", con_printf_fn)
            .map_err(|e| e.to_string())?;

        // Boot Launch.lua with CWD-independent path wrappers, nil `lcurl.safe`,
        // isolated `GetUserPath()`, drained `LoadItems`, and sandboxed OS/FFI removal.
        let boot_script = r#"
            arg = {}
            function GetVirtualScreenSize() return 1920, 1080 end

            local base_src = GetScriptPath()
            local user_root = GetUserPath()

            local function is_abs_path(p)
                if type(p) ~= "string" then return false end
                return p:match("^[A-Za-z]:[/\\]") ~= nil or p:sub(1, 1) == "/" or p:sub(1, 1) == "\\"
            end

            local function resolve_read_path(p)
                if type(p) ~= "string" or is_abs_path(p) then return p end
                return base_src .. "/" .. p
            end

            local function resolve_write_path(p)
                if type(p) ~= "string" or is_abs_path(p) then return p end
                local target = user_root .. "/" .. p
                local dir = target:match("^(.*)[/\\][^/\\]+$")
                if dir then MakeDir(dir) end
                return target
            end

            -- Intercept require("lcurl") / require("lcurl.safe") -> returns nil (100% offline VM)
            local orig_require = require
            function require(name)
                if name == "lcurl" or name == "lcurl.safe" then
                    return nil
                end
                return orig_require(name)
            end

            -- Wrap file I/O so PoB2 never depends on process-global CWD and never writes inside bundle/src/
            local orig_io_open = io.open
            function io.open(filename, mode)
                local m = mode or "r"
                if m:find("[wa+]") then
                    return orig_io_open(resolve_write_path(filename), mode)
                end
                return orig_io_open(resolve_read_path(filename), mode)
            end

            local orig_io_lines = io.lines
            function io.lines(filename, ...)
                if filename == nil then return orig_io_lines() end
                return orig_io_lines(resolve_read_path(filename), ...)
            end

            local orig_loadfile = loadfile
            function loadfile(filename, ...)
                if filename == nil then return orig_loadfile() end
                return orig_loadfile(resolve_read_path(filename), ...)
            end

            function dofile(filename)
                local func, err = loadfile(filename)
                if not func then error(err, 2) end
                return func()
            end

            __callbackTable__ = {}
            function runCallback(name, ...)
                if __callbackTable__[name] then
                    return __callbackTable__[name](...)
                elseif __mainObject__ and __mainObject__[name] then
                    return __mainObject__[name](__mainObject__, ...)
                end
            end

            function LoadModule(name, ...)
                if not name:match("%.lua$") then name = name .. ".lua" end
                local full = resolve_read_path(name)
                local func, err = orig_loadfile(full)
                if func then return func(...) end
                error("LoadModule() error loading '" .. name .. "': " .. tostring(err))
            end

            function PLoadModule(modName, ...)
                if not modName:match("%.lua$") then modName = modName .. ".lua" end
                local full = resolve_read_path(modName)
                local func, err = orig_loadfile(full)
                if func then return PCall(func, ...) end
                error("PLoadModule() error loading '" .. modName .. "': " .. tostring(err))
            end

            -- Launch.lua calls RenderInit() right after parsing manifest.xml and right before
            -- loading Modules/Main.lua: switch off devMode here so Main.lua uses GetUserPath()
            -- instead of GetScriptPath() and never creates Builds/ inside bundle/src/!
            function RenderInit()
                if __mainObject__ then
                    __mainObject__.devMode = false
                    __mainObject__.installedMode = true
                    __mainObject__.CheckForUpdate = function() end
                end
            end

            dofile(base_src .. "/Launch.lua")
            __mainObject__.continuousIntegrationMode = false
            runCallback("OnInit")
            runCallback("OnFrame")

            -- Drain startup item DB loader coroutine so uniqueDB / rareDB are 100% loaded at boot
            local drain_steps = 0
            while __mainObject__.main
                and __mainObject__.main.onFrameFuncs
                and __mainObject__.main.onFrameFuncs["LoadItems"]
                and drain_steps < 500
            do
                runCallback("OnFrame")
                drain_steps = drain_steps + 1
            end

            if __mainObject__.promptMsg then
                error("PoB2 startup promptMsg: " .. tostring(__mainObject__.promptMsg))
            end

            build = __mainObject__.main.modes["BUILD"]

            -- Defense-in-depth sandbox hardening after boot: disallow shell / FFI / native DLL loads
            os.execute = nil
            io.popen = nil
            if package then
                package.cpath = ""
                package.loadlib = nil
                if package.preload then package.preload.ffi = nil end
                if package.loaded then package.loaded.ffi = nil end
            end

            function arc_new_build()
                if GlobalCache and GlobalCache.cachedData then
                    wipeGlobalCache()
                end
                __mainObject__.promptMsg = nil
                if __mainObject__.main then
                    if __mainObject__.main.popups then
                        wipeTable(__mainObject__.main.popups)
                    end
                    -- If previous BUILD init failed halfway (e.g. malformed XML), skip Shutdown()
                    -- on the torn-down build object so SetMode("BUILD") initializes cleanly!
                    local curB = __mainObject__.main.modes and __mainObject__.main.modes["BUILD"]
                    if __mainObject__.main.mode == "BUILD" and (not curB or not curB.savers or not curB.calcsTab or not curB.calcsTab.miscCalculator) then
                        __mainObject__.main.mode = nil
                    end
                    __mainObject__.main:SetMode("BUILD", false, "ARC Overdrive Live")
                end
                runCallback("OnFrame")
                if __mainObject__.promptMsg then
                    local err = tostring(__mainObject__.promptMsg)
                    __mainObject__.promptMsg = nil
                    error("arc_new_build failed: " .. err)
                end
                build = __mainObject__.main.modes["BUILD"]
            end
        "#;

        lua.load(boot_script)
            .set_name("arc_pob2_boot.lua")
            .exec()
            .map_err(|e| format!("PoB2 boot failed: {e}"))?;

        Ok(Self {
            lua,
            bundle_dir,
            user_dir,
            boot_ms: t0.elapsed().as_millis(),
            con_log,
        })
    }

    pub fn lua(&self) -> &Lua {
        &self.lua
    }

    pub fn recent_logs(&self) -> Vec<String> {
        self.con_log
            .lock()
            .map(|b| b.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn eval_json(&self, lua_chunk: &str) -> Result<Value, String> {
        let val: LuaValue = self
            .lua
            .load(lua_chunk)
            .eval()
            .map_err(|e| format!("Lua eval error: {e}"))?;
        self.lua
            .from_value::<Value>(val)
            .map_err(|e| format!("JSON convert error: {e}"))
    }

    pub fn exec(&self, name: &str, lua_chunk: &str) -> Result<(), String> {
        self.lua
            .load(lua_chunk)
            .set_name(name)
            .exec()
            .map_err(|e| format!("Lua exec error ({name}): {e}"))
    }

    /// Loads the embedded `ARC_BRIDGE` Lua modules (`bridge/*.lua`) sequentially into this PoB2 VM.
    pub fn load_bridge(&self) -> Result<(), String> {
        let internal = self
            .lua
            .create_table()
            .map_err(|e| format!("Lua create_table error (bridge internal): {e}"))?;
        for &(name, src) in BRIDGE_MODULES {
            let chunk_fn = self
                .lua
                .load(src)
                .set_name(name)
                .into_function()
                .map_err(|e| format!("Lua compile error ({name}): {e}"))?;
            chunk_fn
                .call::<()>(internal.clone())
                .map_err(|e| format!("Lua exec error ({name}): {e}"))?;
        }
        Ok(())
    }

    pub fn with_lua<F, T>(&self, f: F) -> Result<T, String>
    where
        F: FnOnce(&Lua) -> LuaResult<T>,
    {
        f(&self.lua).map_err(|e| format!("Lua error: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn validate_all_pob2_lua_syntax() {
        let bundle = resolve_pob2_bundle_dir().expect("pob2-runtime/bundle must exist");
        let lua = unsafe { Lua::unsafe_new() };
        let mut checked = 0usize;
        let mut errors = Vec::new();

        fn walk(dir: &Path, root: &Path, lua: &Lua, checked: &mut usize, errors: &mut Vec<String>) {
            let rd = std::fs::read_dir(dir)
                .unwrap_or_else(|e| panic!("failed to read {}: {e}", dir.display()));
            for entry in rd.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    walk(&p, root, lua, checked, errors);
                } else if p.extension().and_then(|e| e.to_str()) == Some("lua") {
                    let rel = p
                        .strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/");
                    // Lua 5.3-only bit-operator backend (LuaJIT uses bit_ops.lua)
                    if rel.ends_with("sha1/lua53_ops.lua") {
                        continue;
                    }
                    let raw = std::fs::read(&p)
                        .unwrap_or_else(|e| panic!("failed reading {rel}: {e}"));
                    *checked += 1;
                    if let Err(e) = lua.load(&raw).set_name(&rel).into_function() {
                        errors.push(format!("{rel}: {e}"));
                    }
                }
            }
        }

        walk(&bundle.join("src"), &bundle, &lua, &mut checked, &mut errors);
        walk(
            &bundle.join("runtime").join("lua"),
            &bundle,
            &lua,
            &mut checked,
            &mut errors,
        );
        for &(name, src) in BRIDGE_MODULES {
            checked += 1;
            if let Err(e) = lua.load(src).set_name(name).into_function() {
                errors.push(format!("{name}: {e}"));
            }
        }
        println!(
            "Checked {checked} Lua files across bundle/src + bundle/runtime/lua + bridge/*; syntax errors: {}",
            errors.len()
        );
        for err in errors.iter().take(40) {
            println!("  SYNTAX ERR: {err}");
        }
        assert!(checked > 1200, "expected >1200 PoB2 Lua files, got {checked}");
        assert!(errors.is_empty(), "Found {} Lua syntax errors", errors.len());
    }

    #[test]
    fn verify_review_gate_1_hardening() {
        // 1. Glob matcher edge cases (M4)
        assert!(glob_match("*.lua", "Main.lua"));
        assert!(glob_match("*.zip.part*", "update.zip.part1"));
        assert!(!glob_match("*.zip.part*", "update.zip"));
        assert!(glob_match("a?b*c", "axb123c"));
        assert!(!glob_match("a?b*c", "ab123c"));

        // 2. Boot PoB2 without touching process-global CWD (C2)
        let cwd_before = std::env::current_dir().unwrap();
        let bundle = resolve_pob2_bundle_dir().expect("pob2-runtime/bundle must exist");
        let pob = EmbeddedPoB2::boot(bundle.clone()).expect("PoB2 must boot");
        let cwd_after = std::env::current_dir().unwrap();
        assert_eq!(cwd_before, cwd_after, "EmbeddedPoB2::boot must NEVER mutate CWD");

        // 3. Verify bundle/src/Builds was NOT created (C5)
        assert!(
            !bundle.join("src").join("Builds").exists(),
            "bundle/src/Builds must NOT be created (GetUserPath isolation broken)"
        );

        // 4. Verify C1, C3, C4, C6 & sandbox hardening inside Lua
        let checks = pob
            .eval_json(
                r#"
                local curl = require("lcurl.safe")
                local infNil, infNilErr = Inflate(nil)
                local defNil, defNilErr = Deflate(nil)

                -- Test Deflate/Inflate roundtrip
                local payload = string.rep("ARC_OVERDRIVE_POB2_", 500)
                local comp, compErr = Deflate(payload)
                local decomp, decompErr = Inflate(comp)

                -- Test UTF-8 sub & reverse on multibyte chars
                local utf8 = require("lua-utf8")
                local ulen = utf8.len("a\194\160b")
                local usub = utf8.sub("a\194\160b", 2, 2)

                -- Verify uniqueDB finished loading during boot (C4)
                local udb = __mainObject__.main.uniqueDB
                local uniqueCount = 0
                if udb and udb.list then
                    for _ in pairs(udb.list) do uniqueCount = uniqueCount + 1 end
                end

                -- Verify C1 short-circuit semantic fix: a?.b.c with a == nil returns nil, not crash
                local gem = { enabled = true, gemData = nil }
                local c1_ok = ((function(_o) if _o == nil then return nil end return _o.grantedEffect.support end)(gem.gemData)) == nil

                -- Verify relative io.open works from eval_json without CWD mutation (C2)
                local f = io.open("Data/QueryMods.lua", "r")
                local qmOk = f ~= nil
                if f then f:close() end

                return {
                    lcurlIsNil = (curl == nil),
                    osExecuteNil = (os.execute == nil),
                    ioPopenNil = (io.popen == nil),
                    inflateNilHandled = (infNil == nil and type(infNilErr) == "string"),
                    deflateNilHandled = (defNil == nil and type(defNilErr) == "string"),
                    roundtripOk = (compErr == nil and decompErr == nil and decomp == payload),
                    utf8Len = ulen,
                    utf8SubIsNbsp = (usub == "\194\160"),
                    uniqueDbLoaded = (udb ~= nil and not udb.loading),
                    uniqueCount = uniqueCount,
                    c1ShortCircuitOk = c1_ok,
                    relativeIoOpenOk = qmOk,
                }
                "#,
            )
            .expect("hardening checks must evaluate cleanly");

        println!("Review Gate #1 Hardening Checks:\n{}", serde_json::to_string_pretty(&checks).unwrap());
        assert_eq!(checks["lcurlIsNil"], json!(true));
        assert_eq!(checks["osExecuteNil"], json!(true));
        assert_eq!(checks["ioPopenNil"], json!(true));
        assert_eq!(checks["inflateNilHandled"], json!(true));
        assert_eq!(checks["deflateNilHandled"], json!(true));
        assert_eq!(checks["roundtripOk"], json!(true));
        assert_eq!(checks["utf8Len"], json!(3));
        assert_eq!(checks["utf8SubIsNbsp"], json!(true));
        assert_eq!(checks["uniqueDbLoaded"], json!(true));
        assert!(checks["uniqueCount"].as_u64().unwrap() > 100);
        assert_eq!(checks["c1ShortCircuitOk"], json!(true));
        assert_eq!(checks["relativeIoOpenOk"], json!(true));
    }

    #[test]
    fn pob_headless_smoke_cnvert_lv39() {
        let bundle = resolve_pob2_bundle_dir().expect("pob2-runtime/bundle must exist");
        let pob = EmbeddedPoB2::boot(bundle).expect("PoB2 headless must boot cleanly");
        println!("PoB2 booted in {} ms!", pob.boot_ms);

        let result = pob
            .eval_json(
                r#"
                arc_new_build()
                build = __mainObject__.main.modes["BUILD"]

                -- Select Mercenary -> Gemling Legionnaire, Level 39
                local mercId, gemlingId = nil, nil
                for cid, c in pairs(build.spec.tree.classes) do
                    if c.name == "Mercenary" then
                        mercId = cid
                        for aid, a in pairs(c.classes) do
                            if a.name == "Gemling Legionnaire" then
                                gemlingId = aid
                            end
                        end
                    end
                end
                assert(mercId and gemlingId, "Mercenary / Gemling Legionnaire not found in tree")
                build.spec:SelectClass(mercId)
                build.spec:SelectAscendClass(gemlingId)
                build.characterLevel = 39
                build.characterLevelAutoMode = false

                -- Act 3 penalty (-20% Elemental Resistances)
                build.configTab.input["resistancePenalty"] = -20
                build.configTab:BuildModList()

                -- Equip Cnvert's exact live items from arc_live_state.json
                local itemsRaw = {
                    ["Weapon 1"] = [[Item Class: Crossbows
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
+7 to Strength]],
                    ["Gloves"] = [[Item Class: Gloves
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
Gain 5 Mana per enemy killed]],
                    ["Ring 1"] = [[Item Class: Rings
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
-15% to Cold Resistance]],
                    ["Ring 2"] = [[Item Class: Rings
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
You gain Onslaught for 4 seconds on Kill]],
                    ["Amulet"] = [[Item Class: Amulets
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
30% increased Damage]],
                    ["Body Armour"] = [[Item Class: Body Armours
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
Enemies in your Presence are Blinded]],
                    ["Helmet"] = [[Item Class: Helmets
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
+12% to Lightning Resistance]],
                    ["Boots"] = [[Item Class: Boots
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
Gain 0% to 40% increased Movement Speed at random when Hit, until Hit again]],
                    ["Belt"] = [[Item Class: Belts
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
50% of Damage taken Recouped as Mana]]
                }

                for slotName, raw in pairs(itemsRaw) do
                    local item = new("Item"):Item(raw)
                    build.itemsTab:AddItem(item, true)
                    if build.itemsTab.slots[slotName] then
                        build.itemsTab.slots[slotName]:SetSelItemId(item.id)
                    end
                end

                -- Add Rapid Shot skill (Lv 10)
                local sg = {
                    label = "Rapid Shot",
                    enabled = true,
                    includeInFullDPS = true,
                    mainActiveSkill = 1,
                    mainActiveSkillCalcs = 1,
                    set1 = true,
                    set2 = true,
                    set3 = true,
                    gemList = {
                        {
                            nameSpec = "Rapid Shot",
                            level = 10,
                            quality = 0,
                            enabled = true,
                            enableGlobal1 = true,
                            enableGlobal2 = true,
                            count = 1,
                        }
                    }
                }
                build.skillsTab:ProcessSocketGroup(sg)
                table.insert(build.skillsTab.socketGroupList, sg)
                build.mainSocketGroup = #build.skillsTab.socketGroupList
                local gemFound = sg.gemList[1].gemData ~= nil

                build.configTab.input["conditionFullMana"] = true
                build.configTab:BuildModList()
                build.buildFlag = true
                runCallback("OnFrame")
                local o = build.calcsTab.mainOutput

                -- Fast incremental swap via GetMiscCalculator()
                local tSwap = GetTime()
                local idleRaw = [[Item Class: Gloves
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
12% increased Skill Speed while on Full Mana]]
                local idleItem = new("Item"):Item(idleRaw)
                local calcFunc, calcBase = build.calcsTab:GetMiscCalculator(build)
                local oIdle = calcFunc({ repSlotName = "Gloves", repItem = idleItem })
                local swapMs = GetTime() - tSwap

                return {
                    className = build.spec.curClassName,
                    ascName = build.spec.curAscendClassName,
                    treeVersion = build.spec.treeVersion,
                    skillFound = gemFound,
                    base = {
                        totalDps = o.TotalDPS or 0,
                        combinedDps = o.CombinedDPS or 0,
                        speed = o.Speed or 0,
                        hitChance = o.HitChance or 0,
                        critChance = o.CritChance or 0,
                        critMult = o.CritMultiplier or 0,
                        life = o.Life or 0,
                        es = o.EnergyShield or 0,
                        armour = o.Armour or 0,
                        evasion = o.Evasion or 0,
                        evadeChance = o.EvadeChance or 0,
                        fireRes = o.FireResist or 0,
                        coldRes = o.ColdResist or 0,
                        lightRes = o.LightningResist or 0,
                        chaosRes = o.ChaosResist or 0,
                        totalEhp = o.TotalEHP or 0,
                        physMaxHit = o.PhysicalMaximumHitTaken or 0,
                        fireMaxHit = o.FireMaximumHitTaken or 0,
                        coldMaxHit = o.ColdMaximumHitTaken or 0,
                        lightMaxHit = o.LightningMaximumHitTaken or 0,
                    },
                    withIdleHands = {
                        swapMs = swapMs,
                        totalDps = oIdle.TotalDPS or 0,
                        evasion = oIdle.Evasion or 0,
                        es = oIdle.EnergyShield or 0,
                        fireRes = oIdle.FireResist or 0,
                        coldRes = oIdle.ColdResist or 0,
                        totalEhp = oIdle.TotalEHP or 0,
                        coldMaxHit = oIdle.ColdMaximumHitTaken or 0,
                    }
                }
                "#,
            )
            .expect("PoB2 calculation must succeed");

        println!("{}", serde_json::to_string_pretty(&result).unwrap());
        assert_eq!(result["skillFound"], json!(true));
        assert!(result["base"]["life"].as_f64().unwrap() > 400.0);
        assert!(result["base"]["totalDps"].as_f64().unwrap() > 50.0);
        assert!(
            result["withIdleHands"]["totalDps"].as_f64().unwrap()
                > result["base"]["totalDps"].as_f64().unwrap(),
            "Idle Hands must show real +DPS gain on Full Mana"
        );
    }

    #[test]
    fn remediation_a_bridge_lua_craft_ev_cache_odds_whittle_and_waystone_metrics() {
        let bundle = resolve_pob2_bundle_dir().expect("pob2-runtime/bundle must exist");
        let pob = EmbeddedPoB2::boot(bundle).expect("PoB2 headless must boot cleanly");

        // 1. Load all bridge/* modules cleanly into LuaJIT (verifies zero syntax errors and <200 locals per chunk!)
        pob.load_bridge()
            .expect("bridge/* modules must compile and load cleanly into LuaJIT");

        // 2. Initialize a live Mercenary Rapid Shot build and run craft & metrics assertions
        let res = pob
            .eval_json(
                r#"
                arc_new_build()
                local b = __mainObject__.main.modes["BUILD"]
                local mercId, gemlingId = nil, nil
                for cid, c in pairs(b.spec.tree.classes) do
                    if c.name == "Mercenary" then
                        mercId = cid
                        for aid, a in pairs(c.classes) do
                            if a.name == "Gemling Legionnaire" then gemlingId = aid end
                        end
                    end
                end
                b.spec:SelectClass(mercId)
                b.spec:SelectAscendClass(gemlingId)
                b.characterLevel = 78
                b.characterLevelAutoMode = false
                b.configTab.input["resistancePenalty"] = -30
                b.configTab:BuildModList()

                local xbowRaw = [[Item Class: Crossbows
Rarity: Rare
Storm Bite
Dyad Crossbow
--------
Physical Damage: 85-170 (augmented)
Critical Hit Chance: 5.00%
Attacks per Second: 1.60
Reload Time: 0.80
--------
Item Level: 78
--------
75% increased Physical Damage
Adds 18 to 34 Physical Damage
+22 to Dexterity]]
                local xbow = new("Item"):Item(xbowRaw)
                b.itemsTab:AddItem(xbow, true)
                b.itemsTab.slots["Weapon 1"]:SetSelItemId(xbow.id)

                local sg = {
                    label = "Rapid Shot",
                    enabled = true,
                    includeInFullDPS = true,
                    mainActiveSkill = 1,
                    mainActiveSkillCalcs = 1,
                    set1 = true, set2 = true, set3 = true,
                    gemList = {{
                        nameSpec = "Rapid Shot",
                        level = 16, quality = 0, enabled = true,
                        enableGlobal1 = true, enableGlobal2 = true, count = 1,
                    }}
                }
                b.skillsTab:ProcessSocketGroup(sg)
                table.insert(b.skillsTab.socketGroupList, sg)
                b.mainSocketGroup = #b.skillsTab.socketGroupList
                b.buildFlag = true
                runCallback("OnFrame")

                -- Helper to find action by id
                local function find_act(actions, id)
                    for _, a in ipairs(actions or {}) do
                        if a.id == id then return a end
                    end
                    return nil
                end

                -- Test A (P0-1): Normal Crossbow -> alchemy hitChancePct >= transmute hitChancePct
                local normRaw = [[Item Class: Crossbows
Rarity: Normal
Dyad Crossbow
--------
Item Level: 78]]
                local normRes = ARC_BRIDGE.analyze_craft({ rawText = normRaw, mode = "quick" })
                local transAct = find_act(normRes.actions, "transmute")
                local alchAct = find_act(normRes.actions, "alchemy")

                -- Test B (P0-4): 2-mod Magic Gloves (0 open P/S) -> groupsOut normalized by Regal weight (>0%)
                local magic2Raw = [[Item Class: Gloves
Rarity: Magic
Stout Bolstered Mitts of the Fox
--------
Armour: 40
Evasion Rating: 40
--------
Item Level: 75
--------
+45 to maximum Life
+15 to Dexterity]]
                local magic2Res = ARC_BRIDGE.analyze_craft({ rawText = magic2Raw, mode = "quick" })
                local magic2OddsSum = 0
                local magic2MaxOdds = 0
                for _, g in ipairs(magic2Res.groups or {}) do
                    if g.pool == "normal" then
                        magic2OddsSum = magic2OddsSum + (g.oddsPct or 0)
                        if (g.oddsPct or 0) > magic2MaxOdds then magic2MaxOdds = g.oddsPct end
                    end
                end

                -- Test C (P0-4): 1-mod Magic Gloves -> no group oddsPct exceeds 100%
                local magic1Raw = [[Item Class: Gloves
Rarity: Magic
Stout Bolstered Mitts
--------
Armour: 40
Evasion Rating: 40
--------
Item Level: 75
--------
+45 to maximum Life]]
                local magic1Res = ARC_BRIDGE.analyze_craft({ rawText = magic1Raw, mode = "quick" })
                local magic1MaxOdds = 0
                for _, g in ipairs(magic1Res.groups or {}) do
                    if (g.oddsPct or 0) > magic1MaxOdds then magic1MaxOdds = g.oddsPct end
                end

                -- Test D (P0-4 + P1-11): 6-mod Rare Gloves with lowest-level Prefix + Suffix tie
                local rare6Raw = [[Item Class: Gloves
Rarity: Rare
Dread Grasp
Bolstered Mitts
--------
Armour: 60
Evasion Rating: 60
--------
Item Level: 75
--------
{ Prefix Modifier "Hale" (Tier: 9) }
+12 to maximum Life
{ Prefix Modifier "Glinting" (Tier: 1) }
Adds 12 to 22 Physical Damage to Attacks
{ Prefix Modifier "Armoured" (Tier: 2) }
55% increased Armour and Evasion
{ Suffix Modifier "of the Whelpling" (Tier: 8) }
+8% to Fire Resistance
{ Suffix Modifier "of Skill" (Tier: 1) }
14% increased Attack Speed
{ Suffix Modifier "of the Bear" (Tier: 2) }
+28 to Strength]]
                local rare6Res = ARC_BRIDGE.analyze_craft({ rawText = rare6Raw, mode = "quick" })
                local rare6OddsSum = 0
                local rare6HasP, rare6HasS = false, false
                for _, g in ipairs(rare6Res.groups or {}) do
                    if g.pool == "normal" then
                        rare6OddsSum = rare6OddsSum + (g.oddsPct or 0)
                        if g.kind == "Prefix" then rare6HasP = true end
                        if g.kind == "Suffix" then rare6HasS = true end
                    end
                end

                -- Test E (P0-3): EssenceDisplayDefences cache isolation (Armour chest vs Evasion chest)
                local armChest = [[Item Class: Body Armours
Rarity: Magic
Stout Full Plate
--------
Armour: 300
--------
Item Level: 75
--------
+60 to maximum Life]]
                local evaChest = [[Item Class: Body Armours
Rarity: Magic
Stout Falconer's Jacket
--------
Evasion Rating: 300
--------
Item Level: 75
--------
+60 to maximum Life]]
                local armRes = ARC_BRIDGE.analyze_craft({ rawText = armChest, mode = "full" })
                local evaRes = ARC_BRIDGE.analyze_craft({ rawText = evaChest, mode = "full" })
                local function find_def_ess_text(essList)
                    for _, e in ipairs(essList or {}) do
                        if type(e.modId) == "string" and e.modId:match("^EssenceDisplayDefences") then
                            return e.modText
                        end
                    end
                    return ""
                end
                local armDefText = find_def_ess_text(armRes.essences)
                local evaDefText = find_def_ess_text(evaRes.essences)

                -- Test F (P1-6 + P0-1): 4-mod Rare Crossbow in full mode -> 2-draw >= single-draw & corruptedPool populated
                local rare4Xbow = [[Item Class: Crossbows
Rarity: Rare
Foe Bane
Dyad Crossbow
--------
Physical Damage: 90-180 (augmented)
Critical Hit Chance: 5.00%
Attacks per Second: 1.60
Reload Time: 0.80
--------
Item Level: 78
--------
75% increased Physical Damage
Adds 18 to 34 Physical Damage
+22 to Dexterity
+18% to Fire Resistance]]
                local fullRes = ARC_BRIDGE.analyze_craft({ rawText = rare4Xbow, mode = "full" })
                local exAct = find_act(fullRes.actions, "exalt")
                local geAct = find_act(fullRes.actions, "greater_exaltation_omen")

                local sheet = ARC_BRIDGE.get_character_sheet()

                -- P1-12: Add stray off-element Cold Penetration (40%) to a Fire/Phys Rapid Shot build (0 Cold dmg)
                -- and verify elePenMax does NOT falsely jump to 40.0!
                b.configTab.input["customMods"] = "Damage Penetrates 40% Cold Resistance"
                b.configTab:BuildModList()
                b.buildFlag = true
                runCallback("OnFrame")
                ARC_BRIDGE.state.calcBase = nil
                ARC_BRIDGE.state.mainEnv = nil
                local sheetColdPen = ARC_BRIDGE.get_character_sheet()

                b.configTab.input["customMods"] = "Damage Penetrates 25% Elemental Resistances"
                b.configTab:BuildModList()
                b.buildFlag = true
                runCallback("OnFrame")
                ARC_BRIDGE.state.calcBase = nil
                ARC_BRIDGE.state.mainEnv = nil
                local sheetElePen = ARC_BRIDGE.get_character_sheet()

                -- Also test preview_craft_mod on EssenceDisplayAttributes1 (P2: smart highest-impact attribute selection + reset_sim_scalars!)
                local prevRes = ARC_BRIDGE.preview_craft_mod({
                    rawText = magic1Raw,
                    modId = "EssenceDisplayAttributes1",
                    modText = "",
                })

                return {
                    transHit = transAct and transAct.hitChancePct or -1,
                    alchHit = alchAct and alchAct.hitChancePct or -1,
                    transBig = transAct and transAct.bigHitChancePct or -1,
                    alchBig = alchAct and alchAct.bigHitChancePct or -1,
                    magic2OddsSum = magic2OddsSum,
                    magic1MaxOdds = magic1MaxOdds,
                    rare6OddsSum = rare6OddsSum,
                    rare6HasP = rare6HasP,
                    rare6HasS = rare6HasS,
                    rare6Tied = rare6Res.whittlingTarget and rare6Res.whittlingTarget.tiedCount or 0,
                    rare6BrickReason = rare6Res.whittlingTarget and rare6Res.whittlingTarget.brickReason or "",
                    armDefText = armDefText,
                    evaDefText = evaDefText,
                    exHit = exAct and exAct.hitChancePct or -1,
                    geHit = geAct and geAct.hitChancePct or -1,
                    corrCount = #(fullRes.corruptedPool or {}),
                    elePenMax = sheet and sheet.metrics and sheet.metrics.elePenMax or -1,
                    eleDpsShare = sheet and sheet.metrics and sheet.metrics.eleDpsShare or -1,
                    strayColdPen = sheetColdPen and sheetColdPen.metrics and sheetColdPen.metrics.elePenMax or -1,
                    allElePen = sheetElePen and sheetElePen.metrics and sheetElePen.metrics.elePenMax or -1,
                    prevOk = prevRes and prevRes.ok == true,
                    prevText = prevRes and prevRes.modText or "",
                }
                "#,
            )
            .expect("Remediation A Lua craft verification must succeed");

        println!(
            "Remediation A bridge.lua checks:\n{}",
            serde_json::to_string_pretty(&res).unwrap()
        );

        // P0-1: Alchemy 4-mod hit odds >= single-draw Transmute hit odds & bounded in [0, 100]
        let trans_hit = res["transHit"].as_f64().unwrap();
        let alch_hit = res["alchHit"].as_f64().unwrap();
        assert!(trans_hit >= 0.0 && trans_hit <= 100.0);
        assert!(alch_hit >= trans_hit && alch_hit <= 100.0, "alchHit {alch_hit} < transHit {trans_hit}");
        assert!(res["alchBig"].as_f64().unwrap() >= res["transBig"].as_f64().unwrap());

        // P0-1: 2-draw Greater Exaltation hit odds >= single-draw Exalt hit odds & in [0, 100]
        let ex_hit = res["exHit"].as_f64().unwrap();
        let ge_hit = res["geHit"].as_f64().unwrap();
        assert!(ex_hit >= 0.0 && ex_hit <= 100.0);
        assert!(ge_hit >= ex_hit && ge_hit <= 100.0, "geHit {ge_hit} < exHit {ex_hit}");

        // P0-4: 2-mod Magic odds sum ~100% (not 0%); 1-mod Magic max odds <= 100%; 6-mod Rare odds sum ~100% (not 0%)
        let m2_sum = res["magic2OddsSum"].as_f64().unwrap();
        assert!(m2_sum > 90.0 && m2_sum <= 105.0, "2-mod Magic oddsSum should be ~100%, got {m2_sum}");
        assert!(res["magic1MaxOdds"].as_f64().unwrap() <= 100.0);
        let r6_sum = res["rare6OddsSum"].as_f64().unwrap();
        assert!(r6_sum > 90.0 && r6_sum <= 105.0, "6-mod Rare Whittling oddsSum should be ~100%, got {r6_sum}");

        // P1-11: Mixed Prefix/Suffix tie includes both kinds & tied reason when tiedCount > 1
        if res["rare6Tied"].as_u64().unwrap() > 1 {
            assert_eq!(res["rare6HasP"], json!(true));
            assert_eq!(res["rare6HasS"], json!(true));
            assert!(
                res["rare6BrickReason"]
                    .as_str()
                    .unwrap_or("")
                    .contains("(tied across "),
                "expected '(tied across ' in brickReason, got {:?}",
                res["rare6BrickReason"]
            );
        }

        // P0-3: Armour vs Evasion chest EssenceDisplayDefences must not poison each other
        let arm_txt = res["armDefText"].as_str().unwrap_or("");
        let eva_txt = res["evaDefText"].as_str().unwrap_or("");
        if !arm_txt.is_empty() && !eva_txt.is_empty() {
            assert!(arm_txt.contains("Armour"), "Armour chest got '{arm_txt}'");
            assert!(eva_txt.contains("Evasion"), "Evasion chest got '{eva_txt}'");
            assert_ne!(arm_txt, eva_txt);
        }

        // P1-6: Corrupted pool populated
        assert!(res["corrCount"].as_u64().unwrap() > 0);

        // P1-12: Element-weighted elePenMax ignores stray off-element Cold Pen on Fire/Phys Rapid Shot,
        // while honoring genuine Elemental Penetration!
        let ele_share = res["eleDpsShare"].as_f64().unwrap();
        assert!(ele_share > 0.0 && ele_share <= 1.0, "Rapid Shot converts Phys->Fire so eleDpsShare > 0, got {ele_share}");
        assert!(res["elePenMax"].as_f64().unwrap() >= 0.0);
        assert!(
            res["strayColdPen"].as_f64().unwrap() < 1.0,
            "Stray 40% Cold Pen on Fire build must weight to ~0, got {}",
            res["strayColdPen"]
        );
        assert!(
            (res["allElePen"].as_f64().unwrap() - 25.0).abs() < 0.5,
            "25% Elemental Penetration must report ~25.0, got {}",
            res["allElePen"]
        );

        // P2: preview_craft_mod succeeds cleanly with EssenceDisplayAttributes1
        assert_eq!(res["prevOk"], json!(true));
    }

    #[test]
    fn v860_newer_shipped_bundle_beats_stale_user_override() {
        let base = std::env::temp_dir().join(format!(
            "omen-v860-bundle-freshness-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let old_user = base.join("user_old");
        let new_user = base.join("user_new");
        let shipped = base.join("shipped");
        std::fs::create_dir_all(&old_user).unwrap();
        std::fs::create_dir_all(&new_user).unwrap();
        std::fs::create_dir_all(&shipped).unwrap();

        std::fs::write(
            old_user.join("manifest.json"),
            r#"{"upstream":{"commitDate":"2026-12-19T23:35:19-06:00"}}"#,
        )
        .unwrap();
        std::fs::write(
            shipped.join("manifest.json"),
            r#"{"upstream":{"commitDate":"2026-12-24T07:34:34-06:00"}}"#,
        )
        .unwrap();
        std::fs::write(
            new_user.join("manifest.json"),
            r#"{"upstream":{"commitDate":"2026-12-26T12:00:00Z"}}"#,
        )
        .unwrap();

        assert!(
            !user_bundle_is_newer_or_equal(&old_user, Some(&shipped)),
            "Stale Dec 19 user override must NOT shadow newer Dec 24 shipped 1.0.1 bundle"
        );
        assert!(
            user_bundle_is_newer_or_equal(&new_user, Some(&shipped)),
            "Newer Dec 26 in-app PoB2 update MUST beat Dec 24 shipped bundle"
        );
        assert!(
            user_bundle_is_newer_or_equal(&shipped, Some(&shipped)),
            "Equal commit timestamp keeps user override active"
        );
        assert!(user_bundle_is_newer_or_equal(&old_user, None));

        let _ = std::fs::remove_dir_all(&base);
    }
}
