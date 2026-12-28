//! 1-Click PoB2 Runtime & Official Trade 2 Catalog Updater (v5.2 Pass 2).
//!
//! Safety & ToS guarantees:
//! - Strictly user-triggered (zero background auto-downloads or unattended polling).
//! - Public unauthenticated endpoints only (`api.github.com`, `codeload.github.com`,
//!   `www.pathofexile.com/api/trade2/data/{stats,items}`) — ZERO cookies or `POESESSID`.
//! - Stages into `%APPDATA%\Omen\pob2-runtime-user\staging-*`, never modifies the
//!   read-only shipped portable `pob2-runtime\bundle\` folder.
//! - Enforces strict Tar-Slip / path-traversal checks, file-type allowlisting (pure `.lua` +
//!   `manifest.xml` only; zero `.dll`/`.exe`/symlinks), bounded download/extract caps, full
//!   Pluto/SimpleGraphic LuaJIT syntax normalization, and pre-flight `EmbeddedPoB2::boot()`
//!   validation BEFORE atomically swapping and hot-reloading the live engine.
//! - Instant 1-click rollback to shipped bundled runtime.

use super::{
    resolve_bundled_pob2_dir, resolve_pob2_bundle_dir, resolve_user_pob2_bundle_dir,
    sync_live_to_pob, EmbeddedPoB2, Trade2StatCatalog,
};
use crate::pricing::ensure_price_cache;
use crate::state::{AppRuntime, SharedRuntime};
use chrono::Utc;
use flate2::read::GzDecoder;
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const USER_AGENT: &str = concat!(
    "Omen-PoE2-Companion/",
    env!("CARGO_PKG_VERSION"),
    " (contact: https://github.com/omen-poe2/omen)"
);
const POB2_GITHUB_COMMITS_API: &str =
    "https://api.github.com/repos/PathOfBuildingCommunity/PathOfBuilding-PoE2/commits/dev";
const POB2_TRADE_STATS_URL: &str = "https://www.pathofexile.com/api/trade2/data/stats";
const POB2_TRADE_ITEMS_URL: &str = "https://www.pathofexile.com/api/trade2/data/items";

// Real upstream PoB2 tarball is ~460 MiB (~555 MiB uncompressed) because upstream commits DDS/PNG
// assets directly to Git. Stream directly to a temp file (<1 MiB RAM) with generous headroom
// while still hard-bounding compressed download, total decompressed stream, and entry count.
const MAX_TARBALL_BYTES: u64 = 1024 * 1024 * 1024;
const MAX_DECOMPRESSED_TAR_BYTES: u64 = 1536 * 1024 * 1024;
const MAX_EXTRACTED_BYTES: u64 = 180 * 1024 * 1024;
const MAX_SINGLE_FILE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_EXTRACTED_FILES: usize = 4500;
const MAX_TOTAL_TAR_ENTRIES: usize = 25_000;
const MIN_TRADE_STAT_ENTRIES: usize = 3000;
const MIN_TRADE_ITEM_ENTRIES: usize = 500;
const MAX_CRAFT_WEIGHTS_BYTES: u64 = 4 * 1024 * 1024;
#[cfg(not(test))]
const DEFAULT_CRAFT_WEIGHTS_URL: &str =
    "https://raw.githubusercontent.com/omen-poe2/omen/main/pob2-runtime/craft_weights.json";

struct StagingDirGuard {
    path: PathBuf,
    armed: bool,
}
impl StagingDirGuard {
    fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }
    fn defuse(&mut self) {
        self.armed = false;
    }
}
impl Drop for StagingDirGuard {
    fn drop(&mut self) {
        if self.armed {
            let p = self.path.clone();
            // Offload potentially large directory removal so Drop never stalls a Tokio worker thread
            let _ = std::thread::Builder::new()
                .name("arc-staging-cleanup".to_string())
                .spawn(move || {
                    let _ = std::fs::remove_dir_all(p);
                });
        }
    }
}

/// Hard-bounded `Read` wrapper for gzip decompression (Gate #2 CRITICAL-2):
/// returns `InvalidData` rather than silent EOF once `max_bytes` decompressed bytes are read,
/// stopping decompression bombs on skipped non-allowlisted entries and giant PAX/GNU headers.
struct LimitedReader<R: Read> {
    inner: R,
    read_so_far: u64,
    max_bytes: u64,
}
impl<R: Read> LimitedReader<R> {
    fn new(inner: R, max_bytes: u64) -> Self {
        Self {
            inner,
            read_so_far: 0,
            max_bytes,
        }
    }
}
impl<R: Read> Read for LimitedReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.read_so_far = self.read_so_far.saturating_add(n as u64);
        if self.read_so_far > self.max_bytes {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "Decompressed PoB2 tar stream exceeded {} MiB safety limit",
                    self.max_bytes / (1024 * 1024)
                ),
            ));
        }
        Ok(n)
    }
}

fn rename_dir_with_retry(from: &Path, to: &Path) -> Result<(), String> {
    let mut last_err = None;
    for attempt in 0..5 {
        match std::fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                if attempt < 4 {
                    std::thread::sleep(Duration::from_millis(100 * (attempt as u64 + 1)));
                }
            }
        }
    }
    Err(format!(
        "Rename {} -> {} failed: {}",
        from.display(),
        to.display(),
        last_err.map(|e| e.to_string()).unwrap_or_default()
    ))
}

fn prune_stale_updater_dirs(parent: &Path, keep_name: &str) {
    let Ok(rd) = std::fs::read_dir(parent) else {
        return;
    };
    for entry in rd.filter_map(|e| e.ok()) {
        let name = entry.file_name();
        let Some(name_s) = name.to_str() else {
            continue;
        };
        if name_s == keep_name {
            continue;
        }
        if name_s.starts_with("staging-")
            || name_s.starts_with("bundle.prev")
            || name_s.starts_with("bundle.rollback")
        {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

fn is_worker_timeout_error(err: &str) -> bool {
    let lo = err.to_ascii_lowercase();
    lo.contains("timed out") || lo.contains("expired before execution")
}

static UPDATE_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

struct UpdateBusyGuard;
impl Drop for UpdateBusyGuard {
    fn drop(&mut self) {
        UPDATE_IN_PROGRESS.store(false, Ordering::SeqCst);
    }
}

fn acquire_update_guard() -> Result<UpdateBusyGuard, String> {
    UPDATE_IN_PROGRESS
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .map(|_| UpdateBusyGuard)
        .map_err(|_| "A PoB2 runtime update is already in progress".to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PobRemoteReleaseInfo {
    pub commit: String,
    pub short_commit: String,
    pub commit_date: String,
    pub subject: String,
    pub update_available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PobUpdateStatus {
    pub ok: bool,
    pub using_user_override: bool,
    pub bundled_available: bool,
    pub update_in_progress: bool,
    pub bundle_path: String,
    pub commit: String,
    pub synced_at_utc: String,
    pub tree_version: String,
    pub trade_stat_count: usize,
    pub league: String,
    pub reload_gen: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote: Option<PobRemoteReleaseInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PobUpdateResult {
    pub ok: bool,
    pub mode: String,
    pub commit: String,
    pub synced_at_utc: String,
    pub lua_file_count: usize,
    pub normalized_files: usize,
    pub trade_stat_entries: usize,
    pub trade_item_entries: usize,
    pub league: String,
    pub reload_gen: u64,
    pub using_user_override: bool,
    pub elapsed_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

fn read_manifest_json(bundle_dir: &Path) -> Option<Value> {
    let raw = std::fs::read_to_string(bundle_dir.join("manifest.json")).ok()?;
    serde_json::from_str(&raw).ok()
}

fn is_allowed_tree_subdir(sub: &str) -> bool {
    if matches!(sub, "legion" | "0_4" | "0_5") {
        return true;
    }
    if !sub.bytes().all(|b| b.is_ascii_digit() || b == b'_') {
        return false;
    }
    if let Some((maj, min)) = sub.split_once('_') {
        if !maj.is_empty() && !min.is_empty() && !min.contains('_') {
            if let (Ok(maj_n), Ok(_min_n)) = (maj.parse::<u32>(), min.parse::<u32>()) {
                return maj_n >= 1;
            }
        }
    }
    false
}

/// Checks if a relative path inside the PoB2 repo tarball is strictly allowlisted for headless execution.
/// Rejects path traversal (`..`, `.`), empty segments, absolute paths, backslashes, drive letters, and non-allowlisted files.
pub fn is_allowed_pob2_rel_path(rel: &str) -> bool {
    if rel.is_empty()
        || rel.contains('\0')
        || rel.contains('\\')
        || rel.contains(':')
        || rel.starts_with('/')
    {
        return false;
    }
    let parts: Vec<&str> = rel.split('/').collect();
    if parts.iter().any(|seg| seg.is_empty() || *seg == "." || *seg == "..") {
        return false;
    }
    let p = Path::new(rel);
    for comp in p.components() {
        match comp {
            Component::Normal(_) => {}
            _ => return false,
        }
    }
    if rel == "manifest.xml" {
        return true;
    }
    if !rel.ends_with(".lua") {
        return false;
    }
    match parts.as_slice() {
        ["src", _file] => true,
        ["src", "Modules", ..] => true,
        ["src", "Classes", ..] => true,
        ["src", "Data", ..] => true,
        ["src", "TreeData", sub, ..] if is_allowed_tree_subdir(sub) => true,
        ["runtime", "lua", ..] => true,
        _ => false,
    }
}

// =========================================================================
// PURE-RUST PLUTO / SIMPLEGRAPHIC LUAJIT 2.1 SYNTAX NORMALIZER
// Exact 1-to-1 port of tools/sync_pob2_runtime.py (UTF-8 char-safe!).
// =========================================================================

fn match_long_bracket(chars: &[char], pos: usize) -> Option<usize> {
    if pos >= chars.len() || chars[pos] != '[' {
        return None;
    }
    let mut j = pos + 1;
    while j < chars.len() && chars[j] == '=' {
        j += 1;
    }
    if j < chars.len() && chars[j] == '[' {
        Some(j - pos - 1)
    } else {
        None
    }
}

fn find_char_subseq(hay: &[char], needle: &[char], start: usize) -> Option<usize> {
    if needle.is_empty() || start + needle.len() > hay.len() {
        return None;
    }
    for i in start..=(hay.len() - needle.len()) {
        if &hay[i..i + needle.len()] == needle {
            return Some(i);
        }
    }
    None
}

fn mask_lua_chars(chars: &[char]) -> Vec<char> {
    let n = chars.len();
    let mut out = chars.to_vec();
    let mut i = 0;
    while i < n {
        let c = chars[i];
        // Line or block comment
        if c == '-' && i + 1 < n && chars[i + 1] == '-' {
            if let Some(eq) = match_long_bracket(chars, i + 2) {
                let mut close_seq = Vec::with_capacity(eq + 2);
                close_seq.push(']');
                for _ in 0..eq {
                    close_seq.push('=');
                }
                close_seq.push(']');
                let stop = find_char_subseq(chars, &close_seq, i + 4 + eq)
                    .map(|idx| idx + close_seq.len())
                    .unwrap_or(n);
                for ch in &mut out[i..stop] {
                    if *ch != '\r' && *ch != '\n' {
                        *ch = ' ';
                    }
                }
                i = stop;
                continue;
            } else {
                let mut j = i;
                while j < n && chars[j] != '\r' && chars[j] != '\n' {
                    out[j] = ' ';
                    j += 1;
                }
                i = j;
                continue;
            }
        }
        // Long string `[=*[ ... ]=*]`
        if c == '[' {
            if let Some(eq) = match_long_bracket(chars, i) {
                let mut close_seq = Vec::with_capacity(eq + 2);
                close_seq.push(']');
                for _ in 0..eq {
                    close_seq.push('=');
                }
                close_seq.push(']');
                let stop = find_char_subseq(chars, &close_seq, i + 2 + eq)
                    .map(|idx| idx + close_seq.len())
                    .unwrap_or(n);
                for ch in &mut out[i..stop] {
                    if *ch != '\r' && *ch != '\n' {
                        *ch = ' ';
                    }
                }
                i = stop;
                continue;
            }
        }
        // Quoted string
        if c == '\'' || c == '"' {
            let quote = c;
            let mut j = i + 1;
            while j < n {
                let ch = chars[j];
                if ch == '\\' {
                    if out[j] != '\r' && out[j] != '\n' {
                        out[j] = ' ';
                    }
                    if j + 2 < n && chars[j + 1] == '\r' && chars[j + 2] == '\n' {
                        // Escaped CRLF line continuation (`\\\r\n`) stays inside the quoted string
                        // while preserving `\r\n` verbatim so line offsets stay aligned.
                        j += 3;
                    } else {
                        if j + 1 < n && out[j + 1] != '\r' && out[j + 1] != '\n' {
                            out[j + 1] = ' ';
                        }
                        j += 2;
                    }
                    continue;
                }
                if ch == quote {
                    j += 1;
                    break;
                }
                if ch == '\r' || ch == '\n' {
                    break;
                }
                out[j] = ' ';
                j += 1;
            }
            i = j;
            continue;
        }
        i += 1;
    }
    out
}

fn mask_lua(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    mask_lua_chars(&chars).into_iter().collect()
}

fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn find_lhs_start(masked: &[char], q_pos: usize) -> usize {
    if q_pos == 0 {
        return 0;
    }
    let mut i = q_pos as isize - 1;
    while i >= 0 && (masked[i as usize] == ' ' || masked[i as usize] == '\t') {
        i -= 1;
    }
    while i >= 0 {
        let ch = masked[i as usize];
        if ch == ')' || ch == ']' {
            let close_ch = ch;
            let open_ch = if ch == ')' { '(' } else { '[' };
            let mut depth = 1i32;
            i -= 1;
            while i >= 0 && depth > 0 {
                let cur = masked[i as usize];
                if cur == close_ch {
                    depth += 1;
                } else if cur == open_ch {
                    depth -= 1;
                }
                i -= 1;
            }
            if i >= 0 {
                let prev = masked[i as usize];
                if is_ident_char(prev) || prev == '.' || prev == ':' || prev == ')' || prev == ']' {
                    continue;
                }
            }
            break;
        } else if is_ident_char(ch) || ch == '.' || ch == ':' {
            i -= 1;
        } else {
            break;
        }
    }
    (i + 1).max(0) as usize
}

fn find_bracket_end(masked: &[char], open_pos: usize) -> usize {
    let open_ch = masked[open_pos];
    let close_ch = match open_ch {
        '[' => ']',
        '(' => ')',
        '{' => '}',
        _ => return open_pos + 1,
    };
    let mut depth = 1i32;
    let mut i = open_pos + 1;
    while i < masked.len() && depth > 0 {
        if masked[i] == open_ch {
            depth += 1;
        } else if masked[i] == close_ch {
            depth -= 1;
        }
        i += 1;
    }
    i
}

fn consume_method_call(raw: &[char], masked: &[char], pos: usize) -> Option<(String, usize)> {
    let n = masked.len();
    if pos >= n || masked[pos] != ':' {
        return None;
    }
    let mut p = pos + 1;
    while p < n && (masked[p] == ' ' || masked[p] == '\t') {
        p += 1;
    }
    if p >= n || !is_ident_start(masked[p]) {
        return None;
    }
    while p < n && is_ident_char(masked[p]) {
        p += 1;
    }
    while p < n && (masked[p] == ' ' || masked[p] == '\t') {
        p += 1;
    }
    if p >= n || masked[p] != '(' {
        return None;
    }
    let end_p = find_bracket_end(masked, p);
    let s: String = raw[pos..end_p].iter().collect();
    Some((s, end_p))
}

fn consume_postfix_chain(raw: &[char], masked: &[char], start: usize) -> (Vec<String>, usize) {
    let n = raw.len();
    let mut i = start;
    let mut segments: Vec<String> = Vec::new();
    let mut cur_parts = String::new();

    let consume_one = |pos: usize, after_qdot: bool| -> Option<(String, usize)> {
        if pos >= n {
            return None;
        }
        if after_qdot {
            if masked[pos] == '[' || masked[pos] == '(' {
                let end_p = find_bracket_end(masked, pos);
                return Some((raw[pos..end_p].iter().collect(), end_p));
            }
            if masked[pos] == ':' {
                return consume_method_call(raw, masked, pos);
            }
            if is_ident_start(masked[pos]) {
                let mut p = pos + 1;
                while p < n && is_ident_char(masked[p]) {
                    p += 1;
                }
                let ident: String = raw[pos..p].iter().collect();
                return Some((format!(".{ident}"), p));
            }
            return None;
        }

        if masked[pos] == '.' && (pos + 1 >= n || masked[pos + 1] != '.') {
            if pos + 1 < n && is_ident_start(masked[pos + 1]) {
                let mut p = pos + 2;
                while p < n && is_ident_char(masked[p]) {
                    p += 1;
                }
                return Some((raw[pos..p].iter().collect(), p));
            }
            return None;
        }
        if masked[pos] == '[' || masked[pos] == '(' {
            let end_p = find_bracket_end(masked, pos);
            return Some((raw[pos..end_p].iter().collect(), end_p));
        }
        if masked[pos] == ':' && (pos + 1 >= n || masked[pos + 1] != ':') {
            return consume_method_call(raw, masked, pos);
        }
        None
    };

    while i < n {
        if i + 1 < n && masked[i] == '?' && masked[i + 1] == '.' {
            if !cur_parts.is_empty() {
                segments.push(std::mem::take(&mut cur_parts));
            }
            match consume_one(i + 2, true) {
                Some((tok, nxt)) => {
                    cur_parts.push_str(&tok);
                    i = nxt;
                }
                None => break,
            }
        } else if !cur_parts.is_empty() {
            match consume_one(i, false) {
                Some((tok, nxt)) => {
                    cur_parts.push_str(&tok);
                    i = nxt;
                }
                None => break,
            }
        } else {
            break;
        }
    }
    if !cur_parts.is_empty() {
        segments.push(cur_parts);
    }
    (segments, i)
}

fn rewrite_optional_chaining(mut raw: String, mut masked: String) -> (String, String, usize) {
    let mut changes = 0usize;
    for _ in 0..16 {
        let m_chars: Vec<char> = masked.chars().collect();
        let Some(q_pos) = find_char_subseq(&m_chars, &['?', '.'], 0) else {
            break;
        };
        let r_chars: Vec<char> = raw.chars().collect();
        let lhs_start = find_lhs_start(&m_chars, q_pos);
        let lhs: String = r_chars[lhs_start..q_pos].iter().collect();
        let (segments, end_pos) = consume_postfix_chain(&r_chars, &m_chars, q_pos);
        if segments.is_empty() {
            break;
        }
        let mut stmts = Vec::with_capacity(segments.len() * 2);
        for (idx, seg) in segments.iter().enumerate() {
            stmts.push("if _o == nil then return nil end".to_string());
            if idx + 1 < segments.len() {
                stmts.push(format!("_o = _o{seg}"));
            } else {
                stmts.push(format!("return _o{seg}"));
            }
        }
        let repl = format!("((function(_o) {} end)({}))", stmts.join(" "), lhs);
        let prefix: String = r_chars[..lhs_start].iter().collect();
        let suffix: String = r_chars[end_pos..].iter().collect();
        raw = format!("{prefix}{repl}{suffix}");
        masked = mask_lua(&raw);
        changes += 1;
    }
    (raw, masked, changes)
}

static LAM_HEAD_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\|([A-Za-z0-9_,\s.]*)\|[ \t]*->[ \t]*").unwrap());

fn rewrite_short_lambdas(mut raw: String, mut masked: String) -> (String, String, usize) {
    let mut changes = 0usize;
    for _ in 0..16 {
        let Some(caps) = LAM_HEAD_RE.captures(&masked) else {
            break;
        };
        let m_full = caps.get(0).unwrap();
        let m_params = caps.get(1).unwrap();
        // Convert byte offsets on masked (which has identical char layout to raw) via char counts
        let start_char = masked[..m_full.start()].chars().count();
        let p_start_char = masked[..m_params.start()].chars().count();
        let p_end_char = masked[..m_params.end()].chars().count();
        let expr_start_char = masked[..m_full.end()].chars().count();

        let r_chars: Vec<char> = raw.chars().collect();
        let m_chars: Vec<char> = masked.chars().collect();
        let params: String = r_chars[p_start_char..p_end_char].iter().collect();

        let (mut dp, mut db, mut dk) = (0i32, 0i32, 0i32);
        let mut i = expr_start_char;
        while i < m_chars.len() {
            let ch = m_chars[i];
            if ch == '\r' || ch == '\n' {
                break;
            }
            match ch {
                '(' => dp += 1,
                ')' => {
                    if dp == 0 {
                        break;
                    }
                    dp -= 1;
                }
                '{' => db += 1,
                '}' => {
                    if db == 0 {
                        break;
                    }
                    db -= 1;
                }
                '[' => dk += 1,
                ']' => {
                    if dk == 0 {
                        break;
                    }
                    dk -= 1;
                }
                ',' | ';' if dp == 0 && db == 0 && dk == 0 => break,
                _ => {}
            }
            i += 1;
        }
        // Trim trailing whitespace/comments via masked chars so trailing `-- comment` stays AFTER `end` (LOW-3)
        let mut expr_end_char = i;
        while expr_end_char > expr_start_char
            && matches!(m_chars[expr_end_char - 1], ' ' | '\t')
        {
            expr_end_char -= 1;
        }
        let expr: String = r_chars[expr_start_char..expr_end_char].iter().collect();
        let trail_start_char = expr_end_char;
        let prefix: String = r_chars[..start_char].iter().collect();
        let suffix: String = r_chars[trail_start_char..].iter().collect();
        raw = format!("{prefix}function({params}) return {expr} end{suffix}");
        masked = mask_lua(&raw);
        changes += 1;
    }
    (raw, masked, changes)
}

static CONST_LINE_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^([ \t]*)const([ \t]+[A-Za-z_])").unwrap());
static COMPOUND_STMT_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(?P<sep>^|\bdo\b|\bthen\b|\belse\b|;)(?P<ws>[ \t]*)(?P<lhs>[A-Za-z_][A-Za-z0-9_]*(?:\.[A-Za-z_][A-Za-z0-9_]*|\[[^\]\r\n]+\])*)[ \t]*(?P<op>\+=|-=|\*=|/=|%=|\.\.=)[ \t]*(?P<rhs>[^\r\n]*)",
    )
    .unwrap()
});
static RHS_END_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[ \t]*(?:\b(?:elseif|else|end)\b|;)").unwrap());

fn rewrite_compound_line(mut body: String, mut m_body: String) -> (String, usize) {
    let mut changes = 0usize;
    for _ in 0..4 {
        let Some(caps) = COMPOUND_STMT_RE.captures(&m_body) else {
            break;
        };
        let sep = caps.name("sep").unwrap();
        let ws = caps.name("ws").unwrap();
        let lhs_m = caps.name("lhs").unwrap();
        let op_m = caps.name("op").unwrap();
        let rhs_m = caps.name("rhs").unwrap();

        let rhs_masked_full = &m_body[rhs_m.start()..rhs_m.end()];
        let rhs_code_byte_len = RHS_END_RE
            .find(rhs_masked_full)
            .map(|m| m.start())
            .unwrap_or(rhs_masked_full.len());
        let rhs_trimmed_masked = rhs_masked_full[..rhs_code_byte_len].trim_end_matches([' ', '\t']);

        // Map all byte offsets on m_body to char indices on body (UTF-8 safe!)
        let r_chars: Vec<char> = body.chars().collect();
        let sep_end_c = m_body[..sep.end()].chars().count();
        let ws_start_c = m_body[..ws.start()].chars().count();
        let ws_end_c = m_body[..ws.end()].chars().count();
        let lhs_start_c = m_body[..lhs_m.start()].chars().count();
        let lhs_end_c = m_body[..lhs_m.end()].chars().count();
        let rhs_start_c = m_body[..rhs_m.start()].chars().count();
        let rhs_code_end_c = rhs_start_c + rhs_trimmed_masked.chars().count();

        let prefix: String = r_chars[..sep_end_c].iter().collect();
        let ws_str: String = r_chars[ws_start_c..ws_end_c].iter().collect();
        let lhs_str: String = r_chars[lhs_start_c..lhs_end_c].iter().collect();
        let op_str = &op_m.as_str()[..op_m.as_str().len() - 1];
        let rhs_code: String = r_chars[rhs_start_c..rhs_code_end_c].iter().collect();
        let tail: String = r_chars[rhs_code_end_c..].iter().collect();

        body = format!("{prefix}{ws_str}{lhs_str} = {lhs_str} {op_str} ({rhs_code}){tail}");
        m_body = mask_lua(&body);
        changes += 1;
    }
    (body, changes)
}

static LUA_TOK_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\b(?:function|for|while|repeat|do|if|until|end|continue)\b").unwrap());
static LUA_IDENT_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\b[A-Za-z_][A-Za-z0-9_]*\b").unwrap());
static BEFORE_CONT_SKIP_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\b(?:goto|local)[ \t]+$").unwrap());
static AFTER_CONT_SKIP_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[ \t]*(?:=|\()").unwrap());

fn rewrite_continues(text: &str, masked: &str) -> (String, usize) {
    if !masked.contains("continue") {
        return (text.to_string(), 0);
    }
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Kind {
        Loop,
        Repeat,
        Block,
        Function,
    }
    struct Frame {
        kind: Kind,
        label: Option<String>,
        repeat_body_start: Option<usize>,
    }

    let r_chars: Vec<char> = text.chars().collect();
    let m_chars: Vec<char> = masked.chars().collect();
    let mut stack: Vec<Frame> = Vec::new();
    let mut expect_loop_do = false;
    let mut loop_label_counter = 0usize;
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut changes = 0usize;

    // Precompute byte->char map for O(1) lookups across large Lua files
    let mut byte_to_char = vec![0usize; masked.len() + 1];
    for (ci, (bi, ch)) in masked.char_indices().enumerate() {
        byte_to_char[bi] = ci;
        byte_to_char[bi + ch.len_utf8()] = ci + 1;
    }

    for m in LUA_TOK_RE.find_iter(masked) {
        let sb = m.start();
        let eb = m.end();
        let sc = byte_to_char[sb];
        let ec = byte_to_char[eb];
        let tok = m.as_str();
        if sc > 0 && (m_chars[sc - 1] == '.' || m_chars[sc - 1] == ':') {
            continue;
        }
        match tok {
            "for" | "while" => {
                stack.push(Frame {
                    kind: Kind::Loop,
                    label: None,
                    repeat_body_start: None,
                });
                expect_loop_do = true;
            }
            "repeat" => {
                stack.push(Frame {
                    kind: Kind::Repeat,
                    label: None,
                    repeat_body_start: Some(ec),
                });
                expect_loop_do = false;
            }
            "do" => {
                if expect_loop_do {
                    expect_loop_do = false;
                } else {
                    stack.push(Frame {
                        kind: Kind::Block,
                        label: None,
                        repeat_body_start: None,
                    });
                }
            }
            "if" => {
                stack.push(Frame {
                    kind: Kind::Block,
                    label: None,
                    repeat_body_start: None,
                });
            }
            "function" => {
                stack.push(Frame {
                    kind: Kind::Function,
                    label: None,
                    repeat_body_start: None,
                });
            }
            "continue" => {
                let b_lo = sc.saturating_sub(16);
                let a_hi = (ec + 8).min(m_chars.len());
                let before: String = m_chars[b_lo..sc].iter().collect();
                let after: String = m_chars[ec..a_hi].iter().collect();
                if BEFORE_CONT_SKIP_RE.is_match(&before)
                    || before.ends_with("::")
                    || after.starts_with("::")
                    || AFTER_CONT_SKIP_RE.is_match(&after)
                {
                    continue;
                }
                let mut found_idx = None;
                for idx in (0..stack.len()).rev() {
                    match stack[idx].kind {
                        Kind::Function => break,
                        Kind::Loop | Kind::Repeat => {
                            found_idx = Some(idx);
                            break;
                        }
                        Kind::Block => {}
                    }
                }
                if let Some(idx) = found_idx {
                    if stack[idx].label.is_none() {
                        loop_label_counter += 1;
                        stack[idx].label = Some(format!("__arc_cont_{loop_label_counter}"));
                    }
                    let lbl = stack[idx].label.as_ref().unwrap().clone();
                    edits.push((sc, ec, format!("goto {lbl}")));
                    changes += 1;
                }
            }
            "end" | "until" => {
                if let Some(popped) = stack.pop() {
                    if let Some(lbl) = popped.label {
                        match popped.kind {
                            Kind::Loop => {
                                edits.push((sc, sc, format!("::{lbl}:: ")));
                            }
                            Kind::Repeat => {
                                // Only wrap `repeat` body in `do ... end` if a `local` was declared in the
                                // body AND none of the body's `local` identifiers are referenced by the `until`
                                // condition (LuaJIT keeps `repeat` locals in scope inside `until cond`).
                                let mut wrap_do = false;
                                if let Some(body_start) = popped.repeat_body_start {
                                    let body_str: String = m_chars[body_start..sc].iter().collect();
                                    let until_end = (ec + 256).min(m_chars.len());
                                    let until_tail: String = m_chars[ec..until_end]
                                        .iter()
                                        .take_while(|&&c| c != '\n' && c != '\r')
                                        .collect();
                                    let mut body_locals: Vec<String> = Vec::new();
                                    let mut saw_any_local = false;
                                    let mut collecting_locals = false;
                                    let mut expect_comma = false;
                                    let mut last_end = 0usize;
                                    let body_bytes = body_str.as_bytes();
                                    for bm in LUA_IDENT_RE.find_iter(&body_str) {
                                        let s = bm.start();
                                        let e = bm.end();
                                        let w = bm.as_str();
                                        let is_member = s > 0
                                            && (body_bytes[s - 1] == b'.'
                                                || body_bytes[s - 1] == b':');
                                        if collecting_locals {
                                            if is_member {
                                                collecting_locals = false;
                                            } else if !expect_comma {
                                                if w == "function" {
                                                    // `local function foo(...)` binds `foo`
                                                    last_end = e;
                                                    continue;
                                                }
                                                body_locals.push(w.to_string());
                                                expect_comma = true;
                                                last_end = e;
                                                continue;
                                            } else if body_str[last_end..s].trim() == "," {
                                                body_locals.push(w.to_string());
                                                last_end = e;
                                                continue;
                                            } else {
                                                collecting_locals = false;
                                            }
                                        }
                                        if !collecting_locals && !is_member && w == "local" {
                                            saw_any_local = true;
                                            collecting_locals = true;
                                            expect_comma = false;
                                            last_end = e;
                                        }
                                    }
                                    let has_body_local = saw_any_local || !body_locals.is_empty();
                                    let used_in_until = body_locals.iter().any(|nm| {
                                        LUA_IDENT_RE
                                            .find_iter(&until_tail)
                                            .any(|m| m.as_str() == nm)
                                    });
                                    if has_body_local && !used_in_until {
                                        wrap_do = true;
                                        edits.push((body_start, body_start, " do".to_string()));
                                    }
                                }
                                if wrap_do {
                                    edits.push((sc, sc, format!("::{lbl}:: end ")));
                                } else {
                                    edits.push((sc, sc, format!("::{lbl}:: ")));
                                }
                            }
                            Kind::Block | Kind::Function => {}
                        }
                    }
                }
            }
            _ => {}
        }
    }

    if edits.is_empty() {
        return (text.to_string(), 0);
    }
    edits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    let mut out = r_chars;
    for (sc, ec, rep) in edits {
        let rep_chars: Vec<char> = rep.chars().collect();
        out.splice(sc..ec, rep_chars);
    }
    (out.into_iter().collect(), changes)
}

/// Rewrites SimpleGraphic/Pluto LuaJIT extensions (`const`, `+=`, `?.`, `|x| -> expr`, `continue`)
/// to standard LuaJIT 2.1 syntax while staying 100% immune to comments and string literals.
pub fn normalize_lua_pluto_syntax(text: &str) -> (String, usize) {
    if !["const ", "+=", "-=", "*=", "/=", "%=", "..=", "?.", "->", "continue"]
        .iter()
        .any(|tok| text.contains(tok))
    {
        return (text.to_string(), 0);
    }

    let masked_full = mask_lua(text);
    let mut out = String::with_capacity(text.len() + 64);
    let mut changes = 0usize;

    let raw_lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mask_lines: Vec<&str> = masked_full.split_inclusive('\n').collect();

    for (raw_ln, m_ln) in raw_lines.into_iter().zip(mask_lines.into_iter()) {
        let eol = if raw_ln.ends_with("\r\n") {
            "\r\n"
        } else if raw_ln.ends_with('\n') {
            "\n"
        } else {
            ""
        };
        let mut body = raw_ln[..raw_ln.len() - eol.len()].to_string();
        let mut m_body = m_ln[..m_ln.len() - eol.len()].to_string();

        if m_body.trim().is_empty() {
            out.push_str(raw_ln);
            continue;
        }

        if let Some(caps) = CONST_LINE_RE.captures(&m_body) {
            let ws_len = caps.get(1).unwrap().as_str().chars().count();
            let r_chars: Vec<char> = body.chars().collect();
            let prefix: String = r_chars[..ws_len].iter().collect();
            let suffix: String = r_chars[ws_len + 5..].iter().collect();
            body = format!("{prefix}local{suffix}");
            m_body = mask_lua(&body);
            changes += 1;
        }

        if m_body.contains("->") && m_body.contains('|') {
            let (nb, nm, n) = rewrite_short_lambdas(body, m_body);
            body = nb;
            m_body = nm;
            changes += n;
        }

        if m_body.contains("?.") {
            let (nb, nm, n) = rewrite_optional_chaining(body, m_body);
            body = nb;
            m_body = nm;
            changes += n;
        }

        if ["+=", "-=", "*=", "/=", "%=", "..="]
            .iter()
            .any(|op| m_body.contains(op))
        {
            let (nb, n) = rewrite_compound_line(body, m_body);
            body = nb;
            changes += n;
        }

        out.push_str(&body);
        out.push_str(eol);
    }

    if out.contains("continue") {
        let masked_after = mask_lua(&out);
        let (joined, cont_n) = rewrite_continues(&out, &masked_after);
        out = joined;
        changes += cont_n;
    }

    (out, changes)
}

/// Safely extracts allowlisted headless PoB2 Lua files from any `.tar.gz` `Read` stream into `dest_dir`,
/// enforcing a hard cap on TOTAL decompressed bytes (stopping decompression bombs on skipped files and
/// giant PAX/GNU headers), total entry count, single-file size, and strict path/extension allowlisting.
pub fn extract_pob2_tar_gz_reader_with_limit<R: Read>(
    reader: R,
    dest_dir: &Path,
    max_decompressed_bytes: u64,
) -> Result<(usize, usize, BTreeMap<String, usize>), String> {
    let gz = GzDecoder::new(reader);
    let limited = LimitedReader::new(gz, max_decompressed_bytes);
    let mut archive = tar::Archive::new(limited);
    let mut total_entries = 0usize;
    let mut extracted_files = 0usize;
    let mut total_bytes = 0u64;
    let mut normalized_map: BTreeMap<String, usize> = BTreeMap::new();

    let entries = archive
        .entries()
        .map_err(|e| format!("Invalid PoB2 tar.gz archive: {e}"))?;

    for entry_res in entries {
        total_entries += 1;
        if total_entries > MAX_TOTAL_TAR_ENTRIES {
            return Err("PoB2 archive exceeded maximum entry count safety limit".to_string());
        }
        let entry = entry_res.map_err(|e| format!("Corrupt or oversized tar entry: {e}"))?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let raw_path_owned = entry
            .path()
            .map_err(|e| format!("Invalid tar entry path: {e}"))?;
        let Some(raw_path_str) = raw_path_owned.to_str() else {
            continue;
        };
        let raw_path = raw_path_str.replace('\\', "/");

        // Strip single GitHub repo root folder prefix (e.g., `PathOfBuildingCommunity-PathOfBuilding-PoE2-abc123/`)
        let rel = match raw_path.split_once('/') {
            Some((_, rest)) => rest,
            None => continue,
        };
        if !is_allowed_pob2_rel_path(rel) {
            continue;
        }

        extracted_files += 1;
        if extracted_files > MAX_EXTRACTED_FILES {
            return Err("PoB2 archive exceeded safety file limit".to_string());
        }
        let size = entry.header().size().unwrap_or(0);
        if size > MAX_SINGLE_FILE_BYTES {
            return Err(format!("PoB2 archive entry {rel} exceeds 64 MiB single-file limit"));
        }

        let dst = dest_dir.join(rel);
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create dir {}: {e}", parent.display()))?;
        }

        let mut buf = Vec::with_capacity(size.min(4 * 1024 * 1024) as usize);
        entry
            .take(MAX_SINGLE_FILE_BYTES + 1)
            .read_to_end(&mut buf)
            .map_err(|e| format!("Failed reading {rel}: {e}"))?;
        if (buf.len() as u64) > MAX_SINGLE_FILE_BYTES {
            return Err(format!("PoB2 archive entry {rel} exceeded 64 MiB stream limit"));
        }
        total_bytes = total_bytes.saturating_add(buf.len() as u64);
        if total_bytes > MAX_EXTRACTED_BYTES {
            return Err("PoB2 archive exceeded 180 MiB extracted size limit".to_string());
        }

        if rel.ends_with(".lua") {
            let text = String::from_utf8_lossy(&buf);
            let (mut fixed, mut n_chg) = normalize_lua_pluto_syntax(&text);
            if rel.eq_ignore_ascii_case("src/Modules/CalcSetup.lua") {
                let (patched, p_chg) = patch_calc_setup_offhand_matrix(&fixed);
                if p_chg {
                    fixed = patched;
                    n_chg += 1;
                }
            }
            if n_chg > 0 {
                std::fs::write(&dst, fixed.as_bytes())
                    .map_err(|e| format!("Failed writing {rel}: {e}"))?;
                normalized_map.insert(rel.to_string(), n_chg);
            } else {
                std::fs::write(&dst, &buf).map_err(|e| format!("Failed writing {rel}: {e}"))?;
            }
        } else {
            std::fs::write(&dst, &buf).map_err(|e| format!("Failed writing {rel}: {e}"))?;
        }
    }

    Ok((extracted_files, normalized_map.len(), normalized_map))
}

/// Auto-reapplies Omen's PoE 2 1.0.1 `CalcSetup.lua` offhand override matrix whenever upstream PoB2
/// still ships the buggy `overrideTwoHand = not (env.data.weaponTypeInfo[...]).oneHand` check
/// (which falsely treats `Sceptre` as 2H, leaves `Bow`+`Quiver` equipped under 1H swaps, and
/// lets `Warstaff`/`Quarterstaff` match `InstrumentsOfPower`), AND upgrades existing
/// `OMEN_V720_OFFHAND_MATRIX` blocks in-place so PoB2 PR #2844 Shield subtypes (`Tower Shield`,
/// `Crest Shield`, `Targe`) and `Quarterstaff` are handled seamlessly on existing user bundles.
///
/// Strictly idempotent and safe: if `OMEN_V860_OFFHAND_MATRIX` is already present OR upstream has
/// already refactored the block, returns `(src, false)` untouched.
pub fn patch_calc_setup_offhand_matrix(src: &str) -> (String, bool) {
    if src.contains("OMEN_V860_OFFHAND_MATRIX") {
        return (src.to_string(), false);
    }

    const V720_MARKER: &str = "-- OMEN_V720_OFFHAND_MATRIX";
    const START_NEEDLE: &str = "local overrideTwoHand = override.repItem and override.repItem.base.type and not (env.data.weaponTypeInfo[override.repItem.base.type] or {}).oneHand";
    const END_NEEDLE: &str = "local allowOffHand = ";
    const IF_NOT_ALLOW: &str = "if not allowOffHand then";

    let (line_start, indent, block_end) = if let Some(v720_pos) = src.find(V720_MARKER) {
        let ls = src[..v720_pos].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let ind: String = src[ls..v720_pos]
            .chars()
            .take_while(|c| *c == '\t' || *c == ' ')
            .collect();
        let after_v720 = &src[v720_pos..];
        let Some(if_rel) = after_v720.find(IF_NOT_ALLOW) else {
            return (src.to_string(), false);
        };
        if if_rel > 4000 {
            return (src.to_string(), false);
        }
        let if_abs = v720_pos + if_rel;
        let be = src[..if_abs].rfind('\n').map(|i| i + 1).unwrap_or(if_abs);
        if be <= ls || !src[ls..be].trim_end().ends_with("end") {
            return (src.to_string(), false);
        }
        (ls, ind, be)
    } else {
        if src.contains("repType ~= \"Sceptre\"") {
            return (src.to_string(), false);
        }
        let Some(start_needle_pos) = src.find(START_NEEDLE) else {
            return (src.to_string(), false);
        };
        let ls = src[..start_needle_pos]
            .rfind('\n')
            .map(|i| i + 1)
            .unwrap_or(0);
        let ind: String = src[ls..start_needle_pos]
            .chars()
            .take_while(|c| *c == '\t' || *c == ' ')
            .collect();

        let after_start = &src[start_needle_pos..];
        let Some(end_needle_rel) = after_start.find(END_NEEDLE) else {
            return (src.to_string(), false);
        };
        // Sanity bound: upstream block is ~8 lines (~1.2 KiB); abort if match spans unreasonably far.
        if end_needle_rel > 2500 {
            return (src.to_string(), false);
        }
        let end_abs = start_needle_pos + end_needle_rel;
        let be = src[end_abs..]
            .find('\n')
            .map(|i| end_abs + i + 1)
            .unwrap_or(src.len());
        (ls, ind, be)
    };

    // Confirm the immediately following non-blank line is `if not allowOffHand then`
    let tail_trimmed = src[block_end..].trim_start();
    if !tail_trimmed.starts_with(IF_NOT_ALLOW) {
        return (src.to_string(), false);
    }

    let eol = if src.contains("\r\n") { "\r\n" } else { "\n" };
    let patch_lines = [
        "-- OMEN_V860_OFFHAND_MATRIX: Sceptre 1H + Bow/Quiver + Quarterstaff/Warstaff + Shield subtypes offhand rules",
        "if override.repItem and override.repItem.base and override.repSlotName and override.repSlotName:match(\"^Weapon 1\") and slotName == override.repSlotName:gsub(\"^Weapon 1\", \"Weapon 2\") and item and item.base then",
        "\tlocal repBase = override.repItem.base",
        "\tlocal repType = repBase.type",
        "\tlocal offBase = item.base",
        "\tlocal offType = offBase.type or item.type",
        "\tlocal offIsShield = (offType == \"Shield\" or offType == \"Buckler\" or offType == \"Tower Shield\" or offType == \"Crest Shield\" or offType == \"Targe\" or (offBase.tags and offBase.tags.shield == true))",
        "\tlocal isTwoHand = (repType ~= \"Sceptre\") and (",
        "\t\t(repBase.tags and repBase.tags.twohand == true)",
        "\t\tor repType == \"Staff\"",
        "\t\tor repType == \"Quarterstaff\"",
        "\t\tor repType == \"Talisman\"",
        "\t\tor repType == \"Trap\"",
        "\t\tor repType == \"Crossbow\"",
        "\t\tor repType == \"Bow\"",
        "\t\tor (env.data.weaponTypeInfo[repType] ~= nil and not env.data.weaponTypeInfo[repType].oneHand)",
        "\t)",
        "\tlocal allowOffHand = false",
        "\tif isTwoHand then",
        "\t\tlocal allowLordOfTheWilds = lordOfTheWilds and repType == \"Talisman\" and offType == \"Sceptre\" and item.rarity ~= \"UNIQUE\" and item.rarity ~= \"RELIC\"",
        "\t\tlocal allowInstrumentsOfPower = instrumentsOfPower and repType == \"Staff\" and repBase.subType ~= \"Warstaff\" and offType == \"Focus\"",
        "\t\tlocal allowGiantsBlood = giantsBlood and offType ~= \"Quiver\" and (repType == \"Two Hand Sword\" or repType == \"Two Hand Axe\" or repType == \"Two Hand Mace\")",
        "\t\t\tand (offIsShield or offType == \"Focus\" or offType == \"Sceptre\"",
        "\t\t\t\tor (offBase.tags and offBase.tags.one_hand_weapon and offType ~= \"Spear\")",
        "\t\t\t\tor (offBase.tags and (offBase.tags.axe or offBase.tags.mace or offBase.tags.sword)))",
        "\t\tlocal allowArcaneArchery = weaponFlagState.arcaneArchery and repType == \"Bow\" and offType == \"Wand\"",
        "\t\tlocal allowQuiver = (repType == \"Bow\" and offType == \"Quiver\")",
        "\t\tallowOffHand = allowLordOfTheWilds or allowInstrumentsOfPower or allowGiantsBlood or allowQuiver or allowArcaneArchery",
        "\telse",
        "\t\tallowOffHand = (offIsShield or offType == \"Focus\" or offType == \"Sceptre\")",
        "\t\t\tor (offBase.tags and offBase.tags.one_hand_weapon and repType ~= \"Wand\" and repType ~= \"Sceptre\" and offType ~= \"Spear\")",
        "\t\t\tor (giantsBlood and offBase.tags and (offBase.tags.axe or offBase.tags.mace or offBase.tags.sword) and repType ~= \"Wand\" and repType ~= \"Sceptre\")",
        "\tend",
    ];

    let mut replacement = String::with_capacity(2400);
    for pl in patch_lines {
        replacement.push_str(&indent);
        replacement.push_str(pl);
        replacement.push_str(eol);
    }

    let mut out = String::with_capacity(src.len() + replacement.len());
    out.push_str(&src[..line_start]);
    out.push_str(&replacement);
    out.push_str(&src[block_end..]);
    (out, true)
}

/// Best-effort in-place patch of `src/Modules/CalcSetup.lua` inside a writable bundle directory.
pub fn ensure_calc_setup_patched_on_disk(bundle_dir: &Path) -> bool {
    let calc_path = bundle_dir.join("src").join("Modules").join("CalcSetup.lua");
    let Ok(raw) = std::fs::read_to_string(&calc_path) else {
        return false;
    };
    let (patched, changed) = patch_calc_setup_offhand_matrix(&raw);
    if !changed {
        return false;
    }
    std::fs::write(&calc_path, patched.as_bytes()).is_ok()
}

/// Convenience wrapper for extracting from an in-memory `.tar.gz` byte slice.
pub fn extract_pob2_tar_gz(
    tar_gz_bytes: &[u8],
    dest_dir: &Path,
) -> Result<(usize, usize, BTreeMap<String, usize>), String> {
    extract_pob2_tar_gz_reader_with_limit(tar_gz_bytes, dest_dir, MAX_DECOMPRESSED_TAR_BYTES)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<usize, String> {
    let mut lua_count = 0usize;
    std::fs::create_dir_all(dst)
        .map_err(|e| format!("Failed creating {}: {e}", dst.display()))?;
    for entry in std::fs::read_dir(src).map_err(|e| format!("Read dir {}: {e}", src.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let ty = entry.file_type().map_err(|e| e.to_string())?;
        let name = entry.file_name();
        let dst_path = dst.join(&name);
        if ty.is_dir() {
            lua_count += copy_dir_recursive(&entry.path(), &dst_path)?;
        } else if ty.is_file() {
            std::fs::copy(entry.path(), &dst_path)
                .map_err(|e| format!("Copy {}: {e}", entry.path().display()))?;
            if name.to_string_lossy().ends_with(".lua") {
                lua_count += 1;
            }
        }
    }
    Ok(lua_count)
}

fn validate_trade2_catalog_json(bytes: &[u8], min_entries: usize, label: &str) -> Result<usize, String> {
    let parsed: Value = serde_json::from_slice(bytes)
        .map_err(|e| format!("Invalid {label} JSON from pathofexile.com: {e}"))?;
    let groups = parsed
        .get("result")
        .and_then(|v| v.as_array())
        .ok_or_else(|| format!("Unexpected {label} schema (missing result array)"))?;
    let count: usize = groups
        .iter()
        .filter_map(|g| g.get("entries").and_then(|e| e.as_array()).map(|a| a.len()))
        .sum();
    if count < min_entries {
        return Err(format!(
            "{label} catalog has too few entries ({count} < {min_entries})"
        ));
    }
    Ok(count)
}

/// Validates a `craft_weights.json` overlay payload (`schemaVersion == 1` or `2`).
/// Ensures every entry in `"weights"` (and optional Schema v2 `"tagOverrides"`) is a finite
/// positive number so malformed remote files can never corrupt or overwrite a working local overlay.
pub fn validate_craft_weights_json(raw_bytes: &[u8]) -> Result<usize, String> {
    if raw_bytes.len() as u64 > MAX_CRAFT_WEIGHTS_BYTES {
        return Err(format!(
            "craft_weights.json exceeds {} MiB safety limit",
            MAX_CRAFT_WEIGHTS_BYTES / (1024 * 1024)
        ));
    }
    let val: Value = serde_json::from_slice(raw_bytes)
        .map_err(|e| format!("Invalid craft_weights.json syntax: {e}"))?;
    let Some(obj) = val.as_object() else {
        return Err("craft_weights.json root must be a JSON object".to_string());
    };
    let schema_ver = obj
        .get("schemaVersion")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    if schema_ver != 1 && schema_ver != 2 {
        return Err(format!(
            "Unsupported craft_weights.json schemaVersion: {schema_ver} (expected 1 or 2)"
        ));
    }
    let Some(weights) = obj.get("weights").and_then(|v| v.as_object()) else {
        return Err("craft_weights.json missing 'weights' object".to_string());
    };
    let mut valid_count = 0usize;
    for (mod_id, w_val) in weights {
        if mod_id.trim().is_empty() {
            return Err("craft_weights.json contains empty modId key".to_string());
        }
        let Some(n) = w_val.as_f64() else {
            return Err(format!(
                "craft_weights.json weight for '{mod_id}' must be numeric"
            ));
        };
        if !n.is_finite() || n <= 0.0 {
            return Err(format!(
                "craft_weights.json weight for '{mod_id}' must be finite and > 0 (got {n})"
            ));
        }
        valid_count += 1;
    }
    if let Some(ov_raw) = obj.get("tagOverrides") {
        let Some(ov_map) = ov_raw.as_object() else {
            return Err("craft_weights.json 'tagOverrides' must be a JSON object".to_string());
        };
        for (mod_id, tags_val) in ov_map {
            if mod_id.trim().is_empty() {
                return Err("craft_weights.json tagOverrides contains empty modId key".to_string());
            }
            let Some(tags_obj) = tags_val.as_object() else {
                return Err(format!(
                    "craft_weights.json tagOverrides['{mod_id}'] must be an object"
                ));
            };
            for (tag, tw_val) in tags_obj {
                if tag.trim().is_empty() {
                    return Err(format!(
                        "craft_weights.json tagOverrides['{mod_id}'] contains empty tag key"
                    ));
                }
                let Some(n) = tw_val.as_f64() else {
                    return Err(format!(
                        "craft_weights.json tagOverrides['{mod_id}']['{tag}'] must be numeric"
                    ));
                };
                if !n.is_finite() || n <= 0.0 {
                    return Err(format!(
                        "craft_weights.json tagOverrides['{mod_id}']['{tag}'] must be finite and > 0 (got {n})"
                    ));
                }
            }
        }
    }
    Ok(valid_count)
}

/// Optional best-effort download/refresh for `craft_weights.json`.
/// Only overwrites `dest_dir/craft_weights.json` after full `schemaVersion == 1 | 2` validation.
/// Uses `url_override` -> `OMEN_CRAFT_WEIGHTS_URL` -> official hosted `omen-poe2/omen` weights URL
/// (disabled cleanly when `OMEN_CRAFT_WEIGHTS_URL=off` or in unit tests without an explicit URL).
pub async fn try_refresh_craft_weights(
    client: &reqwest::Client,
    dest_dir: &Path,
    url_override: Option<&str>,
) -> Result<Option<usize>, String> {
    let url = url_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            std::env::var("OMEN_CRAFT_WEIGHTS_URL")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .or_else(|| {
            #[cfg(not(test))]
            {
                Some(DEFAULT_CRAFT_WEIGHTS_URL.to_string())
            }
            #[cfg(test)]
            {
                None
            }
        });
    let Some(remote_url) = url else {
        return Ok(None);
    };
    if remote_url.eq_ignore_ascii_case("off") || remote_url.eq_ignore_ascii_case("disabled") {
        return Ok(None);
    }
    let is_allowed_scheme = if remote_url.starts_with("https://") {
        true
    } else {
        #[cfg(test)]
        {
            remote_url.starts_with("http://127.0.0.1")
                || remote_url.starts_with("http://localhost")
        }
        #[cfg(not(test))]
        {
            false
        }
    };
    if !is_allowed_scheme {
        return Err("craft_weights URL must use https://".to_string());
    }
    let bytes = download_bounded_bytes(client, &remote_url, MAX_CRAFT_WEIGHTS_BYTES, 15).await?;
    let count = validate_craft_weights_json(&bytes)?;
    let dest_path = dest_dir.join("craft_weights.json");
    let tmp_path = dest_dir.join(format!(
        ".craft_weights.{}.tmp",
        Utc::now().timestamp_millis()
    ));
    let write_res = tokio::task::spawn_blocking(move || {
        std::fs::write(&tmp_path, &bytes)
            .map_err(|e| format!("Failed writing temp craft_weights.json: {e}"))?;
        if let Err(e) = std::fs::rename(&tmp_path, &dest_path) {
            // Windows rename can fail if destination exists; fall back safely via replace
            if dest_path.exists() {
                let _ = std::fs::remove_file(&dest_path);
                if let Err(e2) = std::fs::rename(&tmp_path, &dest_path) {
                    let _ = std::fs::remove_file(&tmp_path);
                    return Err(format!("Failed activating craft_weights.json: {e2}"));
                }
            } else {
                let _ = std::fs::remove_file(&tmp_path);
                return Err(format!("Failed activating craft_weights.json: {e}"));
            }
        }
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| format!("craft_weights write join error: {e}"))?;
    write_res?;
    Ok(Some(count))
}

fn verify_core_pob2_files(bundle_dir: &Path) -> Result<(), String> {
    let required = [
        "src/HeadlessWrapper.lua",
        "src/Modules/CalcOffence.lua",
        "src/Modules/CalcDefence.lua",
        "src/Modules/ModParser.lua",
        "src/Classes/TradeQueryGenerator.lua",
        "src/Data/Misc.lua",
        "trade2_stats.json",
    ];
    for rel in required {
        if !bundle_dir.join(rel).is_file() {
            return Err(format!("Staged bundle missing critical PoB2 file: {rel}"));
        }
    }
    let tree_dir = bundle_dir.join("src/TreeData");
    let has_tree = std::fs::read_dir(&tree_dir)
        .ok()
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .any(|e| e.path().is_dir() && e.path().join("tree.lua").is_file())
        })
        .unwrap_or(false);
    if !has_tree {
        return Err("Staged bundle missing critical PoB2 TreeData/*/tree.lua".to_string());
    }
    Ok(())
}

async fn fetch_remote_pob2_commit(client: &reqwest::Client) -> Result<PobRemoteReleaseInfo, String> {
    let resp = client
        .get(POB2_GITHUB_COMMITS_API)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(12))
        .send()
        .await
        .map_err(|e| format!("GitHub check failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("GitHub API returned HTTP {}", resp.status()));
    }
    let val: Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid GitHub JSON: {e}"))?;
    let sha = val
        .get("sha")
        .and_then(|v| v.as_str())
        .filter(|s| (7..=64).contains(&s.len()) && s.chars().all(|c| c.is_ascii_hexdigit()))
        .ok_or_else(|| "GitHub response missing valid commit SHA".to_string())?
        .to_string();
    let commit_date = val
        .pointer("/commit/committer/date")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let subject = val
        .pointer("/commit/message")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .lines()
        .next()
        .unwrap_or("")
        .to_string();
    Ok(PobRemoteReleaseInfo {
        short_commit: sha.chars().take(12).collect(),
        commit: sha,
        commit_date,
        subject,
        update_available: false,
    })
}

async fn download_bounded_bytes(
    client: &reqwest::Client,
    url: &str,
    max_bytes: u64,
    timeout_secs: u64,
) -> Result<Vec<u8>, String> {
    let mut resp = client
        .get(url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "*/*")
        .timeout(Duration::from_secs(timeout_secs))
        .send()
        .await
        .map_err(|e| format!("Download failed ({url}): {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {} from {url}", resp.status()));
    }
    if let Some(cl) = resp.content_length() {
        if cl > max_bytes {
            return Err(format!("Remote file exceeds safety limit ({cl} bytes)"));
        }
    }
    let mut out = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Stream read failed: {e}"))?
    {
        if (out.len() as u64).saturating_add(chunk.len() as u64) > max_bytes {
            return Err("Download exceeded safety size limit".to_string());
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

async fn download_bounded_to_file(
    client: &reqwest::Client,
    url: &str,
    dest_file: &Path,
    max_bytes: u64,
    timeout_secs: u64,
) -> Result<u64, String> {
    let mut resp = client
        .get(url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "*/*")
        .timeout(Duration::from_secs(timeout_secs))
        .send()
        .await
        .map_err(|e| format!("Download failed ({url}): {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {} from {url}", resp.status()));
    }
    if let Some(cl) = resp.content_length() {
        if cl > max_bytes {
            return Err(format!("Remote file exceeds safety limit ({cl} bytes)"));
        }
    }
    let file = std::fs::File::create(dest_file)
        .map_err(|e| format!("Failed creating temp download file: {e}"))?;
    let mut writer = std::io::BufWriter::with_capacity(256 * 1024, file);
    let mut written: u64 = 0;
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Stream read failed: {e}"))?
    {
        written = written.saturating_add(chunk.len() as u64);
        if written > max_bytes {
            return Err("Download exceeded safety size limit".to_string());
        }
        writer
            .write_all(&chunk)
            .map_err(|e| format!("Failed writing temp tarball: {e}"))?;
    }
    writer
        .flush()
        .map_err(|e| format!("Failed flushing temp tarball: {e}"))?;
    Ok(written)
}

/// Returns current active PoB2 runtime metadata + optional GitHub remote check (`check_remote`).
pub async fn get_pob_update_status(rt: &AppRuntime, check_remote: bool) -> PobUpdateStatus {
    let st = rt.pob_engine.status();
    let active_dir = if !st.bundle_path.is_empty() {
        PathBuf::from(&st.bundle_path)
    } else {
        resolve_pob2_bundle_dir().unwrap_or_default()
    };
    let manifest_dir = active_dir.clone();
    let (manifest, trade_stat_count) = tokio::task::spawn_blocking(move || {
        (
            read_manifest_json(&manifest_dir),
            Trade2StatCatalog::global().total_entries,
        )
    })
    .await
    .unwrap_or((None, 0));
    let synced_at = manifest
        .as_ref()
        .and_then(|m| m.get("syncedAtUtc"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let full_local_commit = manifest
        .as_ref()
        .and_then(|m| m.pointer("/upstream/commit"))
        .and_then(|v| v.as_str())
        .unwrap_or(&st.pob_commit)
        .to_string();
    let league = rt
        .price_cache
        .read()
        .map(|p| p.league.clone())
        .unwrap_or_else(|_| "Conquerors of Wraeclast".to_string());

    let mut remote = None;
    let mut error = None;
    if check_remote {
        match fetch_remote_pob2_commit(&rt.http_client).await {
            Ok(mut r) => {
                let local_full = full_local_commit.trim();
                let local_short = st.pob_commit.trim();
                let matches_local = (!local_full.is_empty()
                    && (local_full.starts_with(&r.short_commit) || r.commit.starts_with(local_full)))
                    || (!local_short.is_empty()
                        && local_short != "unknown"
                        && r.commit.starts_with(local_short));
                r.update_available = !matches_local;
                remote = Some(r);
            }
            Err(e) => error = Some(e),
        }
    }

    PobUpdateStatus {
        ok: true,
        using_user_override: st.using_user_override,
        bundled_available: resolve_bundled_pob2_dir().is_some(),
        update_in_progress: UPDATE_IN_PROGRESS.load(Ordering::SeqCst),
        bundle_path: st.bundle_path,
        commit: st.pob_commit,
        synced_at_utc: synced_at,
        tree_version: if st.tree_version.is_empty() {
            "1_0".to_string()
        } else {
            st.tree_version
        },
        trade_stat_count,
        league,
        reload_gen: st.reload_gen,
        remote,
        error,
    }
}

/// Runs a 1-click user-triggered PoB2 Runtime and/or Trade 2 Catalog update with atomic staging,
/// streaming tarball download (<1 MiB RAM), decompression-bomb protection, pre-flight LuaJIT boot
/// validation, hot-reload, and safe recovery on failure.
pub async fn run_pob_runtime_update(rt: &SharedRuntime, mode: &str) -> PobUpdateResult {
    let t0 = Instant::now();
    let mode_clean = if mode.eq_ignore_ascii_case("trade_only") {
        "trade_only"
    } else {
        "full"
    };

    let _busy = match acquire_update_guard() {
        Ok(g) => g,
        Err(e) => {
            return PobUpdateResult {
                ok: false,
                mode: mode_clean.to_string(),
                commit: String::new(),
                synced_at_utc: String::new(),
                lua_file_count: 0,
                normalized_files: 0,
                trade_stat_entries: 0,
                trade_item_entries: 0,
                league: String::new(),
                reload_gen: rt.pob_engine.status().reload_gen,
                using_user_override: rt.pob_engine.status().using_user_override,
                elapsed_ms: t0.elapsed().as_millis() as u64,
                error: Some(e),
            };
        }
    };

    let cached_trade_count = tokio::task::spawn_blocking(|| Trade2StatCatalog::global().total_entries)
        .await
        .unwrap_or(0);

    let err_res = |msg: String| PobUpdateResult {
        ok: false,
        mode: mode_clean.to_string(),
        commit: rt.pob_engine.status().pob_commit,
        synced_at_utc: String::new(),
        lua_file_count: 0,
        normalized_files: 0,
        trade_stat_entries: cached_trade_count,
        trade_item_entries: 0,
        league: rt
            .price_cache
            .read()
            .map(|p| p.league.clone())
            .unwrap_or_default(),
        reload_gen: rt.pob_engine.status().reload_gen,
        using_user_override: rt.pob_engine.status().using_user_override,
        elapsed_ms: t0.elapsed().as_millis() as u64,
        error: Some(msg),
    };

    // Build dedicated download client with 300s timeout for ~460 MiB upstream PoB2 tarballs
    let dl_client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(300))
        .build()
        .unwrap_or_else(|_| rt.http_client.clone());

    let user_bundle_dir = resolve_user_pob2_bundle_dir();
    let user_parent = user_bundle_dir
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(std::env::temp_dir);
    let ts_tag = format!("{}-{}", std::process::id(), Utc::now().timestamp_millis());
    let staging_name = format!("staging-{ts_tag}");
    let staging_dir = user_parent.join(&staging_name);
    let prev_dir = user_parent.join(format!("bundle.prev-{ts_tag}"));

    // Prepare staging directory & best-effort prune stale leftovers off the async executor (MEDIUM-2/4)
    let up_prune = user_parent.clone();
    let st_create = staging_dir.clone();
    let keep_sn = staging_name.clone();
    let prep_res = tokio::task::spawn_blocking(move || {
        prune_stale_updater_dirs(&up_prune, &keep_sn);
        std::fs::create_dir_all(&st_create)
            .map_err(|e| format!("Failed creating staging directory: {e}"))
    })
    .await
    .map_err(|e| format!("Staging prep thread error: {e}"))
    .and_then(|r| r);
    if let Err(e) = prep_res {
        return err_res(e);
    }
    let mut staging_guard = StagingDirGuard::new(staging_dir.clone());

    // 1. Fetch official Trade 2 stats + items schemas (public unauthenticated endpoints)
    let stats_bytes =
        match download_bounded_bytes(&dl_client, POB2_TRADE_STATS_URL, 20 * 1024 * 1024, 30).await {
            Ok(b) => b,
            Err(e) => return err_res(e),
        };
    let items_bytes =
        match download_bounded_bytes(&dl_client, POB2_TRADE_ITEMS_URL, 20 * 1024 * 1024, 30).await {
            Ok(b) => b,
            Err(e) => return err_res(e),
        };

    // Validate multi-MB Trade 2 JSON catalogs off the async executor (MEDIUM-2)
    let val_res = tokio::task::spawn_blocking(move || {
        let s_cnt = validate_trade2_catalog_json(&stats_bytes, MIN_TRADE_STAT_ENTRIES, "trade2_stats")?;
        let i_cnt = validate_trade2_catalog_json(&items_bytes, MIN_TRADE_ITEM_ENTRIES, "trade2_items")?;
        Ok::<_, String>((stats_bytes, items_bytes, s_cnt, i_cnt))
    })
    .await
    .map_err(|e| format!("Catalog validate thread error: {e}"))
    .and_then(|r| r);
    let (stats_bytes, items_bytes, stat_entries, item_entries) = match val_res {
        Ok(v) => v,
        Err(e) => return err_res(e),
    };

    // 2. Populate Lua engine files in staging_dir (either copy current active bundle or stream latest PoB2 tarball)
    let (commit_full, commit_date, commit_subject, lua_file_count, normalized_files, norm_map) =
        if mode_clean == "trade_only" {
            let Some(cur_dir) = resolve_pob2_bundle_dir() else {
                return err_res("No existing PoB2 bundle found to copy".to_string());
            };
            let cur_clone = cur_dir.clone();
            let st_clone = staging_dir.clone();
            let copy_res = tokio::task::spawn_blocking(move || {
                let prev_manifest = read_manifest_json(&cur_clone);
                let copied_lua = copy_dir_recursive(&cur_clone, &st_clone)?;
                let _ = ensure_calc_setup_patched_on_disk(&st_clone);
                Ok::<_, String>((prev_manifest, copied_lua))
            })
            .await
            .map_err(|e| format!("Copy thread error: {e}"))
            .and_then(|r| r);
            let (prev_manifest, copied_lua) = match copy_res {
                Ok(v) => v,
                Err(e) => return err_res(e),
            };
            let cm = prev_manifest
                .as_ref()
                .and_then(|m| m.pointer("/upstream/commit"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let cd = prev_manifest
                .as_ref()
                .and_then(|m| m.pointer("/upstream/commitDate"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let cs = prev_manifest
                .as_ref()
                .and_then(|m| m.pointer("/upstream/subject"))
                .and_then(|v| v.as_str())
                .unwrap_or("Trade 2 catalog refresh")
                .to_string();
            (cm, cd, cs, copied_lua, 0usize, BTreeMap::new())
        } else {
            let remote = match fetch_remote_pob2_commit(&dl_client).await {
                Ok(r) => r,
                Err(e) => return err_res(e),
            };
            let tar_url = format!(
                "https://codeload.github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/tar.gz/{}",
                remote.commit
            );
            // Stream directly to a temp file (<1 MiB RAM, Gate #2 CRITICAL-1)
            let dl_tar_path = staging_dir.join(".download.tar.gz");
            if let Err(e) = download_bounded_to_file(
                &dl_client,
                &tar_url,
                &dl_tar_path,
                MAX_TARBALL_BYTES,
                300,
            )
            .await
            {
                return err_res(e);
            }
            let st_clone = staging_dir.clone();
            let tar_clone = dl_tar_path.clone();
            let extract_res = tokio::task::spawn_blocking(move || {
                let res = std::fs::File::open(&tar_clone)
                    .map_err(|e| format!("Failed opening downloaded PoB2 tarball: {e}"))
                    .and_then(|f| {
                        let buf_r = std::io::BufReader::with_capacity(256 * 1024, f);
                        extract_pob2_tar_gz_reader_with_limit(
                            buf_r,
                            &st_clone,
                            MAX_DECOMPRESSED_TAR_BYTES,
                        )
                    });
                let _ = std::fs::remove_file(&tar_clone);
                res
            })
            .await
            .map_err(|e| format!("Extraction thread error: {e}"))
            .and_then(|r| r);
            match extract_res {
                Ok((files_n, norm_n, norm_m)) => (
                    remote.commit,
                    remote.commit_date,
                    remote.subject,
                    files_n,
                    norm_n,
                    norm_m,
                ),
                Err(e) => return err_res(e),
            }
        };

    // 3. Write validated Trade 2 catalogs + manifest.json + verify core PoB2 files off the async thread
    let synced_at = Utc::now().to_rfc3339();
    let manifest_val = json!({
        "schemaVersion": 1,
        "syncedAtUtc": synced_at,
        "upstream": {
            "repo": "https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2.git",
            "branch": "dev",
            "commit": commit_full,
            "commitDate": commit_date,
            "subject": commit_subject
        },
        "bundle": {
            "luaFileCount": lua_file_count,
            "normalizedCompoundOpFiles": norm_map,
            "tradeStatEntries": stat_entries,
            "tradeItemEntries": item_entries
        }
    });
    let st_write = staging_dir.clone();
    let write_res = tokio::task::spawn_blocking(move || {
        std::fs::write(st_write.join("trade2_stats.json"), &stats_bytes)
            .and_then(|_| std::fs::write(st_write.join("trade2_items.json"), &items_bytes))
            .map_err(|e| format!("Failed writing Trade 2 catalogs: {e}"))?;
        let m_str = serde_json::to_string_pretty(&manifest_val)
            .map_err(|e| format!("Failed serializing manifest.json: {e}"))?;
        std::fs::write(st_write.join("manifest.json"), m_str)
            .map_err(|e| format!("Failed writing manifest.json: {e}"))?;
        verify_core_pob2_files(&st_write)?;
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| format!("Staging write thread error: {e}"))
    .and_then(|r| r);
    if let Err(e) = write_res {
        return err_res(e);
    }

    // 3b. Preserve any existing local craft_weights.json and attempt optional best-effort remote refresh
    // (never fails the main PoB2 update if remote craft_weights.json isn't published/configured).
    let prev_weights_src = resolve_pob2_bundle_dir().and_then(|cur| {
        let in_bundle = cur.join("craft_weights.json");
        if in_bundle.is_file() {
            return Some(in_bundle);
        }
        let beside = cur.parent().map(|p| p.join("craft_weights.json"))?;
        if beside.is_file() {
            Some(beside)
        } else {
            None
        }
    });
    if let Some(src_w) = prev_weights_src {
        let dst_w = staging_dir.join("craft_weights.json");
        let _ = tokio::task::spawn_blocking(move || {
            if let Ok(bytes) = std::fs::read(&src_w) {
                if validate_craft_weights_json(&bytes).is_ok() {
                    let _ = std::fs::write(&dst_w, &bytes);
                }
            }
        })
        .await;
    }
    let _ = try_refresh_craft_weights(&dl_client, &staging_dir, None).await;

    // 4. Pre-flight isolated LuaJIT boot verification BEFORE touching live user_bundle_dir!
    let preflight_dir = staging_dir.clone();
    let preflight_res = tokio::task::spawn_blocking(move || {
        let engine = EmbeddedPoB2::boot(preflight_dir)?;
        engine.load_bridge()?;
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| format!("Pre-flight thread error: {e}"))
    .and_then(|r| r);

    if let Err(e) = preflight_res {
        return err_res(format!(
            "Updated PoB2 bundle failed pre-flight LuaJIT boot (existing engine kept safe): {e}"
        ));
    }

    // 5. Atomic directory swap with Windows Defender retry backoff off the async executor (MEDIUM-2/4)
    let st_swap = staging_dir.clone();
    let ub_swap = user_bundle_dir.clone();
    let pv_swap = prev_dir.clone();
    let swap_res = tokio::task::spawn_blocking(move || {
        let had_prev = ub_swap.exists();
        if had_prev {
            rename_dir_with_retry(&ub_swap, &pv_swap)
                .map_err(|e| format!("Failed moving previous user bundle aside: {e}"))?;
        }
        if let Err(e) = rename_dir_with_retry(&st_swap, &ub_swap) {
            if had_prev {
                let _ = rename_dir_with_retry(&pv_swap, &ub_swap);
            }
            return Err(format!("Failed activating staged bundle: {e}"));
        }
        Ok::<bool, String>(had_prev)
    })
    .await
    .map_err(|e| format!("Swap thread error: {e}"))
    .and_then(|r| r);

    let had_prev = match swap_res {
        Ok(hp) => hp,
        Err(e) => return err_res(e),
    };
    staging_guard.defuse();

    // 6. Hot-reload live PoB2 worker (60s timeout, Gate #2 MEDIUM-3) + invalidate tree atlas cache!
    let before_gen = rt.pob_engine.status().reload_gen;
    let reload_target = user_bundle_dir.clone();
    let engine_h = rt.pob_engine.clone();
    let reload_res = tokio::task::spawn_blocking(move || {
        engine_h.reload_bundle(Some(reload_target), Duration::from_secs(60))
    })
    .await
    .map_err(|e| format!("Reload join error: {e}"))
    .and_then(|r| r);

    let new_st = match reload_res {
        Ok(st) => {
            let pv_del = prev_dir.clone();
            let _ = tokio::task::spawn_blocking(move || {
                let _ = std::fs::remove_dir_all(&pv_del);
            })
            .await;
            st
        }
        Err(e) => {
            // Gate #2 MEDIUM-3: NEVER delete/revert user_bundle_dir on a client-side wait timeout
            // or if the worker already advanced reload_gen (worker may still be reading or finished!).
            let cur_gen = rt.pob_engine.status().reload_gen;
            if !is_worker_timeout_error(&e) && cur_gen == before_gen {
                let ub_rb = user_bundle_dir.clone();
                let pv_rb = prev_dir.clone();
                let _ = tokio::task::spawn_blocking(move || {
                    let _ = std::fs::remove_dir_all(&ub_rb);
                    if had_prev {
                        let _ = rename_dir_with_retry(&pv_rb, &ub_rb);
                    }
                })
                .await;
            }
            return err_res(e);
        }
    };

    if let Ok(mut tc) = rt.tree_atlas_cache.write() {
        *tc = None;
    }

    // Force-refresh live league name & poe2scout pricing too
    ensure_price_cache(rt, true).await;
    let league = rt
        .price_cache
        .read()
        .map(|p| p.league.clone())
        .unwrap_or_else(|_| "Conquerors of Wraeclast".to_string());

    let rt_sync = rt.clone();
    let _ = tokio::task::spawn_blocking(move || {
        let _ = sync_live_to_pob(&rt_sync, true);
        rt_sync.save_live_state(true);
    })
    .await;

    PobUpdateResult {
        ok: true,
        mode: mode_clean.to_string(),
        commit: new_st.pob_commit,
        synced_at_utc: synced_at,
        lua_file_count,
        normalized_files,
        trade_stat_entries: stat_entries,
        trade_item_entries: item_entries,
        league,
        reload_gen: new_st.reload_gen,
        using_user_override: new_st.using_user_override,
        elapsed_ms: t0.elapsed().as_millis() as u64,
        error: None,
    }
}

/// Instant 1-click rollback from `%APPDATA%\Omen\pob2-runtime-user\bundle`
/// back to the shipped read-only bundled `pob2-runtime\bundle`.
pub async fn rollback_pob_runtime(rt: &SharedRuntime) -> Result<PobUpdateStatus, String> {
    let _busy = acquire_update_guard()?;
    let bundled = resolve_bundled_pob2_dir()
        .ok_or_else(|| "Shipped bundled pob2-runtime/bundle was not found".to_string())?;
    let user_dir = resolve_user_pob2_bundle_dir();
    let ts_tag = format!("{}-{}", std::process::id(), Utc::now().timestamp_millis());
    let rollback_backup = user_dir
        .parent()
        .map(|p| p.join(format!("bundle.rollback-{ts_tag}")))
        .unwrap_or_else(|| std::env::temp_dir().join(format!("arc-bundle.rollback-{ts_tag}")));

    let ud_mv = user_dir.clone();
    let rb_mv = rollback_backup.clone();
    let moved_user = tokio::task::spawn_blocking(move || {
        if ud_mv.exists() {
            rename_dir_with_retry(&ud_mv, &rb_mv)
                .map_err(|e| format!("Failed staging rollback of user runtime override: {e}"))?;
            Ok::<bool, String>(true)
        } else {
            Ok::<bool, String>(false)
        }
    })
    .await
    .map_err(|e| format!("Rollback prep join error: {e}"))??;

    let before_gen = rt.pob_engine.status().reload_gen;
    let engine_h = rt.pob_engine.clone();
    let bundled_clone = bundled.clone();
    let reload_res = tokio::task::spawn_blocking(move || {
        engine_h.reload_bundle(Some(bundled_clone), Duration::from_secs(60))
    })
    .await
    .map_err(|e| format!("Rollback join error: {e}"))
    .and_then(|r| r);

    if let Err(e) = reload_res {
        let cur_gen = rt.pob_engine.status().reload_gen;
        if moved_user && !is_worker_timeout_error(&e) && cur_gen == before_gen {
            let ud_rst = user_dir.clone();
            let rb_rst = rollback_backup.clone();
            let _ = tokio::task::spawn_blocking(move || {
                let _ = rename_dir_with_retry(&rb_rst, &ud_rst);
            })
            .await;
        }
        return Err(e);
    }
    if moved_user {
        let rb_del = rollback_backup.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let _ = std::fs::remove_dir_all(&rb_del);
        })
        .await;
    }

    if let Ok(mut tc) = rt.tree_atlas_cache.write() {
        *tc = None;
    }
    let rt_sync = rt.clone();
    let _ = tokio::task::spawn_blocking(move || {
        let _ = sync_live_to_pob(&rt_sync, true);
        rt_sync.save_live_state(true);
    })
    .await;
    Ok(get_pob_update_status(rt, false).await)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::GzEncoder;
    use flate2::Compression;

    #[test]
    fn v52_pass2_allowlist_blocks_tar_slip_and_binaries() {
        assert!(is_allowed_pob2_rel_path("manifest.xml"));
        assert!(is_allowed_pob2_rel_path("src/HeadlessWrapper.lua"));
        assert!(is_allowed_pob2_rel_path("src/Modules/CalcOffence.lua"));
        assert!(is_allowed_pob2_rel_path("src/Classes/Item.lua"));
        assert!(is_allowed_pob2_rel_path("src/Data/Misc.lua"));
        assert!(is_allowed_pob2_rel_path("src/TreeData/1_0/tree.lua"));
        assert!(is_allowed_pob2_rel_path("src/TreeData/1_1/tree.lua"));
        assert!(is_allowed_pob2_rel_path("src/TreeData/legion/tree-legion.lua"));
        assert!(is_allowed_pob2_rel_path("runtime/lua/xml.lua"));

        assert!(!is_allowed_pob2_rel_path("../evil.lua"));
        assert!(!is_allowed_pob2_rel_path("src/../../evil.lua"));
        assert!(!is_allowed_pob2_rel_path("/etc/passwd"));
        assert!(!is_allowed_pob2_rel_path("C:/Windows/evil.lua"));
        assert!(!is_allowed_pob2_rel_path("runtime/lcurl.dll"));
        assert!(!is_allowed_pob2_rel_path("src/Modules/helper.exe"));
        assert!(!is_allowed_pob2_rel_path("src/Assets/art.dds"));
        assert!(!is_allowed_pob2_rel_path("src/TreeData/0_1/tree.lua"));
        assert!(!is_allowed_pob2_rel_path("src/Modules/./a.lua"));
        assert!(!is_allowed_pob2_rel_path("src/TreeData/+1_+0/tree.lua"));
    }

    #[test]
    fn v52_pass2_pluto_lua_normalizer_preserves_strings_and_rewrites_extensions() {
        let src = r#"
const MAX_VAL = 10
local s = "do not touch += or ?. or continue"
-- comment += ?. continue
local total = 0
for i = 1, 5 do
    if i == 3 then continue end
    total += i * 2
end
local fn = |a, b| -> a + b -- trailing comment preserved (LOW-3)
local val = obj?.nested?.x
"#;
        let (fixed, n) = normalize_lua_pluto_syntax(src);
        assert!(n >= 5, "Expected >= 5 rewrites, got {n}:\n{fixed}");
        assert!(fixed.contains("local MAX_VAL = 10"));
        assert!(fixed.contains("\"do not touch += or ?. or continue\""));
        assert!(fixed.contains("-- comment += ?. continue"));
        assert!(fixed.contains("total = total + (i * 2)"));
        assert!(fixed.contains("function(a, b) return a + b end -- trailing comment preserved (LOW-3)"));
        assert!(fixed.contains("if _o == nil then return nil end"));
        assert!(fixed.contains("goto __arc_cont_1"));
        assert!(fixed.contains("::__arc_cont_1:: end"));

        // Verify normalized Lua actually compiles cleanly inside LuaJIT!
        let lua = mlua::Lua::new();
        let res = lua.load(&fixed).into_function();
        assert!(res.is_ok(), "Normalized Lua must compile cleanly in LuaJIT: {:?}", res.err());
    }

    #[test]
    fn v52_pass2_tar_gz_extraction_rejects_traversal_and_normalizes_lua() {
        let mut tar_buf = Vec::new();
        {
            let enc = GzEncoder::new(&mut tar_buf, Compression::default());
            let mut builder = tar::Builder::new(enc);

            let add_file = |b: &mut tar::Builder<GzEncoder<&mut Vec<u8>>>, path: &str, data: &[u8]| {
                let mut header = tar::Header::new_gnu();
                header.set_size(data.len() as u64);
                header.set_mode(0o644);
                header.set_cksum();
                b.append_data(&mut header, path, data).unwrap();
            };

            add_file(&mut builder, "PoB2-abc/src/Modules/Demo.lua", b"local x = 1\nx += 2\nreturn x\n");
            add_file(&mut builder, "PoB2-abc/runtime/bad.dll", b"MZ-evil");
            add_file(&mut builder, "PoB2-abc/src/Assets/big.dds", b"DDS");
            builder.finish().unwrap();
        }

        let tmp = std::env::temp_dir().join(format!(
            "arc-overdrive-updater-test-{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let (cnt, norm_cnt, _) = extract_pob2_tar_gz(&tar_buf, &tmp).expect("extract ok");
        assert_eq!(cnt, 1);
        assert_eq!(norm_cnt, 1);
        let demo = std::fs::read_to_string(tmp.join("src/Modules/Demo.lua")).unwrap();
        assert!(demo.contains("x = x + (2)"));
        assert!(!tmp.join("runtime/bad.dll").exists());
        assert!(!tmp.join("src/Assets/big.dds").exists());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v52_pass2_decompression_bomb_on_skipped_asset_is_rejected() {
        let mut tar_buf = Vec::new();
        {
            let enc = GzEncoder::new(&mut tar_buf, Compression::best());
            let mut builder = tar::Builder::new(enc);
            // Non-allowlisted .dds file containing 256 KiB of zeros (compresses to < 1 KiB!)
            let zeros = vec![0u8; 256 * 1024];
            let mut header = tar::Header::new_gnu();
            header.set_size(zeros.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder
                .append_data(&mut header, "PoB2-abc/src/Assets/bomb.dds", zeros.as_slice())
                .unwrap();
            builder.finish().unwrap();
        }
        let tmp = std::env::temp_dir().join(format!(
            "arc-overdrive-bomb-test-{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        // Hard limit of 64 KiB decompressed MUST abort even though bomb.dds is non-allowlisted!
        let err = extract_pob2_tar_gz_reader_with_limit(tar_buf.as_slice(), &tmp, 64 * 1024)
            .expect_err("Decompression bomb on skipped non-allowlisted file must fail");
        assert!(
            err.to_ascii_lowercase().contains("limit"),
            "Expected safety limit error, got: {err}"
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v70_craft_weights_json_validation() {
        let empty_ok = br#"{"schemaVersion":1,"source":"default","updatedAt":"2026-12-21T00:00:00Z","weights":{}}"#;
        assert_eq!(validate_craft_weights_json(empty_ok).unwrap(), 0);

        let populated_ok = br#"{"schemaVersion":1,"source":"poe2db","weights":{"IncreasedLife1":1000,"FireResist8":250.5}}"#;
        assert_eq!(validate_craft_weights_json(populated_ok).unwrap(), 2);

        let v2_ok = br#"{"schemaVersion":2,"gamePatch":"1.0.1.1","source":"poe2db-empirical-v2","weights":{"Strength1":1000,"LocalIncreasedPhysicalDamagePercent8":25},"tagOverrides":{"Strength1":{"crossbow":500,"sceptre":250}}}"#;
        assert_eq!(validate_craft_weights_json(v2_ok).unwrap(), 2);

        let bad_ver = br#"{"schemaVersion":3,"weights":{"IncreasedLife1":1000}}"#;
        assert!(validate_craft_weights_json(bad_ver).is_err());

        let bad_ov_val = br#"{"schemaVersion":2,"weights":{"Strength1":1000},"tagOverrides":{"Strength1":{"crossbow":0}}}"#;
        assert!(validate_craft_weights_json(bad_ov_val).is_err());

        let bad_ov_type = br#"{"schemaVersion":2,"weights":{"Strength1":1000},"tagOverrides":{"Strength1":[500]}}"#;
        assert!(validate_craft_weights_json(bad_ov_type).is_err());

        let bad_val = br#"{"schemaVersion":1,"weights":{"IncreasedLife1":0}}"#;
        assert!(validate_craft_weights_json(bad_val).is_err());

        let bad_neg = br#"{"schemaVersion":1,"weights":{"IncreasedLife1":-5}}"#;
        assert!(validate_craft_weights_json(bad_neg).is_err());

        let bad_type = br#"{"schemaVersion":1,"weights":{"IncreasedLife1":"1000"}}"#;
        assert!(validate_craft_weights_json(bad_type).is_err());

        // Validate shipped pob2-runtime/craft_weights.json directly!
        let shipped = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("pob2-runtime")
            .join("craft_weights.json");
        let bytes = std::fs::read(&shipped).expect("shipped craft_weights.json must exist");
        let count = validate_craft_weights_json(&bytes).expect("shipped craft_weights.json must be valid Schema v2");
        assert!(count >= 1000, "Expected >= 1000 shipped empirical weights, got {count}");
    }

    #[test]
    fn v721_calc_setup_offhand_matrix_auto_patch_and_idempotency() {
        let upstream_lf = "\
\t\t\t-- if we are replacing the main hand weapon, we should unequip the off hand weapon if it's not allowed
\t\t\tlocal overrideTwoHand = override.repItem and override.repItem.base.type and not (env.data.weaponTypeInfo[override.repItem.base.type] or {}).oneHand
\t\t\tif overrideTwoHand and override.repSlotName and override.repSlotName:match(\"^Weapon 1\") and slotName:match(\"^Weapon 2\") then
\t\t\t\tlocal allowLordOfTheWilds = lordOfTheWilds and override.repItem.base.type == \"Talisman\" and item and item.base.type == \"Sceptre\" and item.rarity ~= \"UNIQUE\" and item.rarity ~= \"RELIC\"
\t\t\t\tlocal allowInstrumentsOfPower = instrumentsOfPower and override.repItem.base.type == \"Staff\" and item and item.base.type == \"Focus\"
\t\t\t\tlocal allowGiantsBlood = giantsBlood and item and item.type ~= \"Quiver\" and (override.repItem.base.type == \"Two Hand Sword\" or override.repItem.base.type == \"Two Hand Axe\" or override.repItem.base.type == \"Two Hand Mace\")
\t\t\t\tlocal allowArcaneArchery = weaponFlagState.arcaneArchery and override.repItem.base.type == \"Bow\" and item and item.base.type == \"Wand\"
\t\t\t\tlocal allowQuiver = (override.repItem.base.type == \"Bow\" and item and item.base.type == \"Quiver\")
\t\t\t\tlocal allowOffHand = allowLordOfTheWilds or allowInstrumentsOfPower or allowGiantsBlood or allowQuiver or allowArcaneArchery
\t\t\t\tif not allowOffHand then
\t\t\t\t\tgoto continue
\t\t\t\tend
\t\t\tend
";
        let (patched_lf, chg1) = patch_calc_setup_offhand_matrix(upstream_lf);
        assert!(chg1, "Upstream buggy CalcSetup.lua block must be patched");
        assert!(patched_lf.contains("OMEN_V860_OFFHAND_MATRIX"));
        assert!(patched_lf.contains("local offIsShield ="));
        assert!(patched_lf.contains("offType == \"Tower Shield\""));
        assert!(patched_lf.contains("offType == \"Crest Shield\""));
        assert!(patched_lf.contains("offType == \"Targe\""));
        assert!(patched_lf.contains("repType == \"Quarterstaff\""));
        assert!(patched_lf.contains("repType ~= \"Sceptre\""));
        assert!(patched_lf.contains("repBase.subType ~= \"Warstaff\""));
        assert!(patched_lf.contains("slotName == override.repSlotName:gsub(\"^Weapon 1\", \"Weapon 2\")"));
        assert!(patched_lf.contains("if not allowOffHand then"));
        assert!(!patched_lf.contains("local overrideTwoHand ="));

        // Strictly idempotent on second pass
        let (patched_again, chg2) = patch_calc_setup_offhand_matrix(&patched_lf);
        assert!(!chg2);
        assert_eq!(patched_again, patched_lf);

        // Preserves CRLF on Windows-style files
        let upstream_crlf = upstream_lf.replace('\n', "\r\n");
        let (patched_crlf, chg_crlf) = patch_calc_setup_offhand_matrix(&upstream_crlf);
        assert!(chg_crlf);
        assert!(patched_crlf.contains("\r\n\t\t\tif override.repItem"));

        // Safe no-op if upstream refactors CalcSetup.lua differently in the future
        let future_upstream = "\t\t\t-- upstream fixed it themselves\n\t\t\tlocal ok = checkOffhand()\n";
        let (untouched, chg_future) = patch_calc_setup_offhand_matrix(future_upstream);
        assert!(!chg_future);
        assert_eq!(untouched, future_upstream);

        // End-to-end tarball extraction auto-patches src/Modules/CalcSetup.lua
        let mut tar_buf = Vec::new();
        {
            let enc = GzEncoder::new(&mut tar_buf, Compression::default());
            let mut builder = tar::Builder::new(enc);
            let bytes = upstream_lf.as_bytes();
            let mut header = tar::Header::new_gnu();
            header.set_size(bytes.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder
                .append_data(&mut header, "PoB2-test/src/Modules/CalcSetup.lua", bytes)
                .unwrap();
            builder.finish().unwrap();
        }
        let tmp = std::env::temp_dir().join(format!(
            "omen-calcsetup-patch-test-{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let (cnt, norm_cnt, _) = extract_pob2_tar_gz(&tar_buf, &tmp).expect("extract ok");
        assert_eq!(cnt, 1);
        assert_eq!(norm_cnt, 1);
        let disk_txt = std::fs::read_to_string(tmp.join("src/Modules/CalcSetup.lua")).unwrap();
        assert!(disk_txt.contains("OMEN_V860_OFFHAND_MATRIX"));
        assert!(disk_txt.contains("local offIsShield ="));
        assert!(disk_txt.contains("repType ~= \"Sceptre\""));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v860_calc_setup_offhand_matrix_upgrade_and_crlf_string_guard() {
        // (a) Upgrade an already-patched OMEN_V720_OFFHAND_MATRIX CalcSetup.lua block in-place -> OMEN_V860_OFFHAND_MATRIX
        let v720_patched = "\
\t\t\t-- if we are replacing the main hand weapon, we should unequip the off hand weapon if it's not allowed
\t\t\t-- OMEN_V720_OFFHAND_MATRIX: Sceptre 1H + Bow/Quiver + Warstaff/Keystone offhand rules
\t\t\tif override.repItem and override.repItem.base and override.repSlotName and override.repSlotName:match(\"^Weapon 1\") and slotName == override.repSlotName:gsub(\"^Weapon 1\", \"Weapon 2\") and item and item.base then
\t\t\t\tlocal repBase = override.repItem.base
\t\t\t\tlocal repType = repBase.type
\t\t\t\tlocal offBase = item.base
\t\t\t\tlocal offType = offBase.type or item.type
\t\t\t\tlocal isTwoHand = (repType ~= \"Sceptre\") and (
\t\t\t\t\t(repBase.tags and repBase.tags.twohand == true)
\t\t\t\t\tor repType == \"Staff\"
\t\t\t\t\tor repType == \"Talisman\"
\t\t\t\t\tor repType == \"Trap\"
\t\t\t\t\tor repType == \"Crossbow\"
\t\t\t\t\tor repType == \"Bow\"
\t\t\t\t\tor (env.data.weaponTypeInfo[repType] ~= nil and not env.data.weaponTypeInfo[repType].oneHand)
\t\t\t\t)
\t\t\t\tlocal allowOffHand = false
\t\t\t\tif isTwoHand then
\t\t\t\t\tallowOffHand = false
\t\t\t\telse
\t\t\t\t\tallowOffHand = (offType == \"Shield\" or offType == \"Buckler\" or offType == \"Focus\" or offType == \"Sceptre\")
\t\t\t\tend
\t\t\t\tif not allowOffHand then
\t\t\t\t\tgoto continue
\t\t\t\tend
\t\t\tend
";
        let (upgraded, chg_up) = patch_calc_setup_offhand_matrix(v720_patched);
        assert!(chg_up, "Existing OMEN_V720_OFFHAND_MATRIX block must upgrade in-place");
        assert!(upgraded.contains("OMEN_V860_OFFHAND_MATRIX"));
        assert!(!upgraded.contains("OMEN_V720_OFFHAND_MATRIX"));
        assert!(upgraded.contains("local offIsShield ="));
        assert!(upgraded.contains("offType == \"Tower Shield\""));
        assert!(upgraded.contains("offType == \"Crest Shield\""));
        assert!(upgraded.contains("offType == \"Targe\""));
        assert!(upgraded.contains("repType == \"Quarterstaff\""));
        assert!(upgraded.contains("\t\t\t\tif not allowOffHand then\n\t\t\t\t\tgoto continue"));

        // Verify upgraded block compiles cleanly in LuaJIT inside a loop with ::continue::
        let lua_check = format!("for _ = 1, 1 do\n{upgraded}\n::continue::\nend\n");
        let lua = mlua::Lua::new();
        assert!(
            lua.load(&lua_check).into_function().is_ok(),
            "Upgraded OMEN_V860_OFFHAND_MATRIX block must compile cleanly in LuaJIT:\n{lua_check}"
        );

        // Strictly idempotent after upgrade (LF and CRLF)
        let (again, chg_again) = patch_calc_setup_offhand_matrix(&upgraded);
        assert!(!chg_again);
        assert_eq!(again, upgraded);

        let v720_crlf = v720_patched.replace('\n', "\r\n");
        let (upgraded_crlf, chg_crlf) = patch_calc_setup_offhand_matrix(&v720_crlf);
        assert!(chg_crlf);
        assert!(upgraded_crlf.contains("OMEN_V860_OFFHAND_MATRIX\r\n") || upgraded_crlf.contains("OMEN_V860_OFFHAND_MATRIX"));
        assert!(upgraded_crlf.contains("\r\n\t\t\t\tlocal offIsShield ="));
        assert!(!upgraded_crlf.contains("OMEN_V720_OFFHAND_MATRIX"));

        // (b) CRLF escaped-newline string literal guard (KeywordPopups.lua Talismans regression!)
        let crlf_popup = concat!(
            "return {\r\n",
            "\t[\"Talismans\"] = {\r\n",
            "\t\t[\"description\"] = \"Talismans allow you to Shapeshift.\\13\\\r\n",
            "\\13\\\r\n",
            "While you have a Talisman equipped, Persistent Skills will continue to function.\",\r\n",
            "\t\t[\"name\"] = \"Talismans\",\r\n",
            "\t},\r\n",
            "}\r\n",
        );
        let (norm_popup, n_chg) = normalize_lua_pluto_syntax(crlf_popup);
        assert_eq!(
            n_chg, 0,
            "CRLF multi-line string literal must produce 0 Pluto normalizer edits, got {n_chg}:\n{norm_popup}"
        );
        assert!(
            norm_popup.contains("will continue to function."),
            "English 'continue' inside CRLF multi-line Lua string must NEVER be corrupted:\n{norm_popup}"
        );
        assert!(!norm_popup.contains("goto __arc_cont_"));
        assert!(
            lua.load(&norm_popup).into_function().is_ok(),
            "Normalized KeywordPopups snippet must compile cleanly in LuaJIT"
        );

        // (c) repeat...until continue local-var scan: keep `x` in scope for `until x >= 3`,
        //     and safely wrap in `do ... end` when a body local is NOT referenced by `until`.
        let rep_used = "local i = 0\nrepeat\n\ti = i + 1\n\tlocal done = (i >= 3)\n\tif i == 2 then continue end\nuntil done\nreturn i\n";
        let (rep_used_fixed, n_rep1) = normalize_lua_pluto_syntax(rep_used);
        assert_eq!(n_rep1, 1);
        assert!(
            !rep_used_fixed.contains("repeat do"),
            "repeat local referenced in `until` must NOT be hidden inside `do ... end`:\n{rep_used_fixed}"
        );
        let f_rep1 = lua.load(&rep_used_fixed).into_function().expect("repeat used-in-until compiles");
        assert_eq!(f_rep1.call::<i64>(()).unwrap(), 3);

        let rep_unused = "local i, sum = 0, 0\nrepeat\n\ti = i + 1\n\tif i == 2 then continue end\n\tlocal step = i * 10\n\tsum = sum + step\nuntil i >= 3\nreturn sum\n";
        let (rep_unused_fixed, n_rep2) = normalize_lua_pluto_syntax(rep_unused);
        assert_eq!(n_rep2, 1);
        assert!(
            rep_unused_fixed.contains("repeat do"),
            "repeat local declared after `continue` and NOT used in `until` MUST wrap in `do ... end`:\n{rep_unused_fixed}"
        );
        let f_rep2 = lua.load(&rep_unused_fixed).into_function().expect("repeat unused-in-until compiles");
        assert_eq!(f_rep2.call::<i64>(()).unwrap(), 40);
    }
}
