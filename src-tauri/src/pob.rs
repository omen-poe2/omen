use crate::pob_engine::{
    PobImportRequest, PobImportedGem, PobImportedSkillGroup, PobTargetItemSetStage,
    PobTargetItemSummary, PobTargetSkillSetStage, PobTargetSpecStage,
};
use crate::state::AppRuntime;
use base64::engine::general_purpose::{STANDARD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use chrono::Utc;
use flate2::read::{DeflateDecoder, ZlibDecoder};
use flate2::write::ZlibEncoder;
use flate2::Compression;
use once_cell::sync::Lazy;
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::{Read, Write};
use std::time::Duration;

const MAX_DECOMPRESS_BYTES: usize = 64 * 1024 * 1024;
const MAX_FETCH_BYTES: usize = 4 * 1024 * 1024;
const MAX_CLIPBOARD_CANDIDATE_BYTES: usize = 512 * 1024;
const MAX_STORED_SOURCE_CODE_BYTES: usize = 262_144;
const MAX_NOTES_BYTES: usize = 32 * 1024;
const CLIPBOARD_PEEK_BYTES: usize = 4096;
const MIN_SHARE_CODE_LEN: usize = 80;

static POB_COLOR_CODE_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\^(?:x[0-9A-Fa-f]{6}|[0-9])").unwrap());
static POB_VARIANT_TAG_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\{variant:([0-9,\s]+)\}").unwrap());
static POB_BRACE_TAG_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\{[^}]*\}").unwrap());

static POBBIN_USER_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^https?://(?:www\.)?pobb\.in/u/([A-Za-z0-9_.-]{1,64})/([A-Za-z0-9_-]{2,128})(?:/raw)?/?(?:[?#].*)?$").unwrap()
});
static POBBIN_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^https?://(?:www\.)?pobb\.in/(?:pob/)?([A-Za-z0-9_-]{2,128})(?:/raw)?/?(?:[?#].*)?$").unwrap()
});
static MAXROLL_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^https?://(?:www\.)?maxroll\.gg/poe2/(?:api/)?pob/([A-Za-z0-9_-]{2,128})/?(?:[?#].*)?$").unwrap()
});
static POENINJA_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^https?://(?:www\.)?poe2?\.ninja/(?:poe2/)?pob/(?:raw/)?([A-Za-z0-9_-]{2,128})/?(?:[?#].*)?$").unwrap()
});
static POBCODES_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^https?://(?:(?:www\.)?pob\.codes/b/|api\.pob\.codes/)([A-Za-z0-9_-]{2,128})(?:/raw)?/?(?:[?#].*)?$").unwrap()
});
static POE2DB_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^https?://(?:www\.)?poe2db\.tw/pob/([A-Za-z0-9_-]{2,128})(?:/raw)?/?(?:[?#].*)?$").unwrap()
});
static PASTEBIN_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^https?://(?:www\.)?pastebin\.com/(?:raw/)?([A-Za-z0-9]{4,64})/?(?:[?#].*)?$").unwrap()
});
static PASTEBINP_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^https?://(?:www\.)?pastebinp\.com/(?:raw/)?([A-Za-z0-9]{4,64})/?(?:[?#].*)?$").unwrap()
});
static RENTRY_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^https?://(?:www\.)?rentry\.co/(?:paste/)?([A-Za-z0-9_-]{2,128})(?:/raw)?/?(?:[?#].*)?$").unwrap()
});
static POB_URI_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^pob2?://([A-Za-z0-9._-]+)/([A-Za-z0-9_./-]{2,160})/?(?:[?#].*)?$").unwrap()
});

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedBuildSite {
    pub site: String,
    pub site_id: String,
    pub id: String,
    pub raw_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PobInputKind {
    SiteUrl(ResolvedBuildSite),
    ShareCode,
    Xml,
    GggCharacterJson,
    Unknown,
}

fn clean_input(raw: &str) -> &str {
    raw.trim_start_matches('\u{feff}').trim()
}

fn is_safe_build_id(id: &str) -> bool {
    let len = id.len();
    (2..=128).contains(&len)
        && !id.contains("..")
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn resolve_protocol_uri(site_token: &str, raw_id: &str) -> Option<ResolvedBuildSite> {
    let id_trimmed = raw_id.trim_matches('/');
    let key = site_token.to_ascii_lowercase();
    match key.as_str() {
        "pobbin" | "pobb.in" => {
            if let Some((u, rest)) = id_trimmed.strip_prefix("u/").and_then(|s| s.split_once('/')) {
                let u_ok = !u.is_empty()
                    && u.len() <= 64
                    && !u.contains("..")
                    && u.chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.');
                if u_ok && is_safe_build_id(rest) {
                    let full_id = format!("u/{u}/{rest}");
                    return Some(ResolvedBuildSite {
                        site: "pobb.in".to_string(),
                        site_id: "POBBin".to_string(),
                        id: full_id.clone(),
                        raw_url: format!("https://pobb.in/{full_id}/raw"),
                        fallback_url: Some(format!("https://pobb.in/pob/{full_id}")),
                    });
                }
                return None;
            }
            let id = id_trimmed
                .strip_prefix("pob/")
                .unwrap_or(id_trimmed)
                .strip_suffix("/raw")
                .unwrap_or(id_trimmed);
            if !is_safe_build_id(id) {
                return None;
            }
            Some(ResolvedBuildSite {
                site: "pobb.in".to_string(),
                site_id: "POBBin".to_string(),
                id: id.to_string(),
                raw_url: format!("https://pobb.in/{id}/raw"),
                fallback_url: Some(format!("https://pobb.in/pob/{id}")),
            })
        }
        "maxroll" | "maxroll.gg" => {
            let id = id_trimmed.trim_start_matches("poe2/pob/");
            if !is_safe_build_id(id) {
                return None;
            }
            Some(ResolvedBuildSite {
                site: "maxroll.gg".to_string(),
                site_id: "Maxroll".to_string(),
                id: id.to_string(),
                raw_url: format!("https://maxroll.gg/poe2/api/pob/{id}"),
                fallback_url: None,
            })
        }
        "poeninja" | "poe.ninja" | "poe2.ninja" => {
            let id = id_trimmed.strip_prefix("raw/").unwrap_or(id_trimmed);
            if !is_safe_build_id(id) {
                return None;
            }
            Some(ResolvedBuildSite {
                site: "poe.ninja".to_string(),
                site_id: "PoeNinja".to_string(),
                id: id.to_string(),
                raw_url: format!("https://poe.ninja/poe2/pob/raw/{id}"),
                fallback_url: None,
            })
        }
        "pobcodes" | "pob.codes" => {
            let id = id_trimmed
                .strip_prefix("b/")
                .unwrap_or(id_trimmed)
                .strip_suffix("/raw")
                .unwrap_or(id_trimmed);
            if !is_safe_build_id(id) {
                return None;
            }
            Some(ResolvedBuildSite {
                site: "pob.codes".to_string(),
                site_id: "PoBCodes".to_string(),
                id: id.to_string(),
                raw_url: format!("https://api.pob.codes/{id}/raw"),
                fallback_url: None,
            })
        }
        "poe2db" | "poe2db.tw" => {
            let id = id_trimmed.strip_suffix("/raw").unwrap_or(id_trimmed);
            if !is_safe_build_id(id) {
                return None;
            }
            Some(ResolvedBuildSite {
                site: "poe2db.tw".to_string(),
                site_id: "PoE2DB".to_string(),
                id: id.to_string(),
                raw_url: format!("https://poe2db.tw/pob/{id}/raw"),
                fallback_url: None,
            })
        }
        "pastebin" | "pastebin.com" => {
            let id = id_trimmed.strip_prefix("raw/").unwrap_or(id_trimmed);
            if !(4..=64).contains(&id.len()) || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
                return None;
            }
            Some(ResolvedBuildSite {
                site: "pastebin.com".to_string(),
                site_id: "pastebin".to_string(),
                id: id.to_string(),
                raw_url: format!("https://pastebin.com/raw/{id}"),
                fallback_url: None,
            })
        }
        "pastebinproxy" | "pastebinp.com" => {
            let id = id_trimmed.strip_prefix("raw/").unwrap_or(id_trimmed);
            if !(4..=64).contains(&id.len()) || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
                return None;
            }
            Some(ResolvedBuildSite {
                site: "pastebinp.com".to_string(),
                site_id: "pastebinProxy".to_string(),
                id: id.to_string(),
                raw_url: format!("https://pastebinp.com/raw/{id}"),
                fallback_url: None,
            })
        }
        "rentry" | "rentry.co" => {
            let id = id_trimmed
                .strip_prefix("paste/")
                .unwrap_or(id_trimmed)
                .strip_suffix("/raw")
                .unwrap_or(id_trimmed);
            if !is_safe_build_id(id) {
                return None;
            }
            Some(ResolvedBuildSite {
                site: "rentry.co".to_string(),
                site_id: "rentry".to_string(),
                id: id.to_string(),
                raw_url: format!("https://rentry.co/{id}/raw"),
                fallback_url: Some(format!("https://rentry.co/paste/{id}/raw")),
            })
        }
        _ => None,
    }
}

/// Normalizes any supported PoE 2 build sharing URL or `pob2://` protocol URI
/// into its canonical HTTPS raw-code endpoint (strictly allowlisted hosts only).
pub fn normalize_build_site_url(raw_input: &str) -> Option<ResolvedBuildSite> {
    let s = clean_input(raw_input);
    if s.is_empty() || s.len() > 512 || s.chars().any(|c| c.is_whitespace()) {
        return None;
    }

    if let Some(caps) = POB_URI_RE.captures(s) {
        return resolve_protocol_uri(&caps[1], &caps[2]);
    }
    if let Some(caps) = POBBIN_USER_RE.captures(s) {
        let user = &caps[1];
        let id = &caps[2];
        if !user.contains("..") && is_safe_build_id(id) {
            let full_id = format!("u/{user}/{id}");
            return Some(ResolvedBuildSite {
                site: "pobb.in".to_string(),
                site_id: "POBBin".to_string(),
                id: full_id.clone(),
                raw_url: format!("https://pobb.in/{full_id}/raw"),
                fallback_url: Some(format!("https://pobb.in/pob/{full_id}")),
            });
        }
    }
    if let Some(caps) = POBBIN_RE.captures(s) {
        let id = &caps[1];
        if id.eq_ignore_ascii_case("pob") || id.eq_ignore_ascii_case("u") {
            return None;
        }
        return Some(ResolvedBuildSite {
            site: "pobb.in".to_string(),
            site_id: "POBBin".to_string(),
            id: id.to_string(),
            raw_url: format!("https://pobb.in/{id}/raw"),
            fallback_url: Some(format!("https://pobb.in/pob/{id}")),
        });
    }
    if let Some(caps) = MAXROLL_RE.captures(s) {
        let id = &caps[1];
        return Some(ResolvedBuildSite {
            site: "maxroll.gg".to_string(),
            site_id: "Maxroll".to_string(),
            id: id.to_string(),
            raw_url: format!("https://maxroll.gg/poe2/api/pob/{id}"),
            fallback_url: None,
        });
    }
    if let Some(caps) = POENINJA_RE.captures(s) {
        let id = &caps[1];
        if id.eq_ignore_ascii_case("raw") || id.eq_ignore_ascii_case("api") {
            return None;
        }
        return Some(ResolvedBuildSite {
            site: "poe.ninja".to_string(),
            site_id: "PoeNinja".to_string(),
            id: id.to_string(),
            raw_url: format!("https://poe.ninja/poe2/pob/raw/{id}"),
            fallback_url: None,
        });
    }
    if let Some(caps) = POBCODES_RE.captures(s) {
        let id = &caps[1];
        return Some(ResolvedBuildSite {
            site: "pob.codes".to_string(),
            site_id: "PoBCodes".to_string(),
            id: id.to_string(),
            raw_url: format!("https://api.pob.codes/{id}/raw"),
            fallback_url: None,
        });
    }
    if let Some(caps) = POE2DB_RE.captures(s) {
        let id = &caps[1];
        if id.eq_ignore_ascii_case("api") {
            return None;
        }
        return Some(ResolvedBuildSite {
            site: "poe2db.tw".to_string(),
            site_id: "PoE2DB".to_string(),
            id: id.to_string(),
            raw_url: format!("https://poe2db.tw/pob/{id}/raw"),
            fallback_url: None,
        });
    }
    if let Some(caps) = PASTEBIN_RE.captures(s) {
        let id = &caps[1];
        if id.eq_ignore_ascii_case("raw") {
            return None;
        }
        return Some(ResolvedBuildSite {
            site: "pastebin.com".to_string(),
            site_id: "pastebin".to_string(),
            id: id.to_string(),
            raw_url: format!("https://pastebin.com/raw/{id}"),
            fallback_url: None,
        });
    }
    if let Some(caps) = PASTEBINP_RE.captures(s) {
        let id = &caps[1];
        if id.eq_ignore_ascii_case("raw") {
            return None;
        }
        return Some(ResolvedBuildSite {
            site: "pastebinp.com".to_string(),
            site_id: "pastebinProxy".to_string(),
            id: id.to_string(),
            raw_url: format!("https://pastebinp.com/raw/{id}"),
            fallback_url: None,
        });
    }
    if let Some(caps) = RENTRY_RE.captures(s) {
        let id = &caps[1];
        if id.eq_ignore_ascii_case("paste") {
            return None;
        }
        return Some(ResolvedBuildSite {
            site: "rentry.co".to_string(),
            site_id: "rentry".to_string(),
            id: id.to_string(),
            raw_url: format!("https://rentry.co/{id}/raw"),
            fallback_url: Some(format!("https://rentry.co/paste/{id}/raw")),
        });
    }

    None
}

/// Returns `true` if `raw_input` is a valid GGG Official Character API JSON document
/// (`{"character": {...}}`) rather than a character list (`{"characters": [...]}`) or generic JSON.
pub fn is_ggg_character_json(raw_input: &str) -> bool {
    let s = clean_input(raw_input);
    if !s.starts_with('{') || !s.ends_with('}') || !s.contains("\"character\"") {
        return false;
    }
    let Ok(val) = serde_json::from_str::<Value>(s) else {
        return false;
    };
    let Some(character) = val.get("character").and_then(|c| c.as_object()) else {
        return false;
    };
    character.contains_key("equipment")
        || character.contains_key("passives")
        || character.contains_key("inventory")
        || (character.contains_key("name") && character.contains_key("class"))
}

/// Extracts a lightweight metadata summary from a GGG Official Character API JSON payload.
pub fn summarize_ggg_character_json(raw_input: &str) -> Option<Value> {
    if !is_ggg_character_json(raw_input) {
        return None;
    }
    let val = serde_json::from_str::<Value>(clean_input(raw_input)).ok()?;
    let ch = val.get("character")?.as_object()?;
    let name = ch.get("name").and_then(|v| v.as_str()).unwrap_or("");
    let class_name = ch.get("class").and_then(|v| v.as_str()).unwrap_or("");
    let league = ch.get("league").and_then(|v| v.as_str()).unwrap_or("");
    let level = ch.get("level").and_then(|v| v.as_u64()).unwrap_or(0);
    let equipment_count = ch
        .get("equipment")
        .and_then(|v| v.as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    let passive_count = ch
        .get("passives")
        .and_then(|p| {
            p.get("hashes")
                .and_then(|h| h.as_array())
                .map(|a| a.len())
                .or_else(|| p.as_array().map(|a| a.len()))
        })
        .unwrap_or(0);
    let has_equipment = ch.get("equipment").map(|v| v.is_array()).unwrap_or(false);
    let has_passives = ch
        .get("passives")
        .map(|v| v.is_object() || v.is_array())
        .unwrap_or(false);

    Some(json!({
        "name": name,
        "class": class_name,
        "league": league,
        "level": level,
        "equipmentCount": equipment_count,
        "passiveCount": passive_count,
        "hasEquipment": has_equipment,
        "hasPassives": has_passives,
    }))
}

fn looks_like_pob_xml(text: &str) -> bool {
    let mut s = clean_input(text);
    if let Some(rest) = s.strip_prefix("<?xml") {
        if let Some(end_idx) = rest.find("?>") {
            s = rest[end_idx + 2..].trim_start();
        }
    }
    s.starts_with("<PathOfBuilding")
}

fn decode_base64_flex(compact: &str) -> Result<Vec<u8>, String> {
    URL_SAFE_NO_PAD
        .decode(compact.trim_end_matches('='))
        .or_else(|_| URL_SAFE.decode(compact))
        .or_else(|_| {
            let mut std_b64 = compact.replace('-', "+").replace('_', "/");
            while std_b64.len() % 4 != 0 {
                std_b64.push('=');
            }
            STANDARD.decode(&std_b64)
        })
        .map_err(|e| e.to_string())
}

fn bounded_decompress_to_string(reader: impl Read) -> Result<String, String> {
    let mut buf = Vec::new();
    reader
        .take((MAX_DECOMPRESS_BYTES + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    if buf.len() > MAX_DECOMPRESS_BYTES {
        return Err("Decompression size limit (64 MiB) exceeded".to_string());
    }
    String::from_utf8(buf).map_err(|e| format!("Invalid UTF-8 in PoB2 XML: {e}"))
}

fn peek_decompressed_prefix(raw_bytes: &[u8], max_bytes: usize) -> Option<String> {
    let mut buf = Vec::new();
    let _ = ZlibDecoder::new(raw_bytes)
        .take(max_bytes as u64)
        .read_to_end(&mut buf);
    if !buf.is_empty() {
        return Some(String::from_utf8_lossy(&buf).into_owned());
    }
    buf.clear();
    let offset = if raw_bytes.len() > 2
        && (raw_bytes[0] & 0x0F) == 8
        && (((raw_bytes[0] as usize) * 256 + (raw_bytes[1] as usize)) % 31) == 0
    {
        2
    } else {
        0
    };
    let _ = DeflateDecoder::new(&raw_bytes[offset..])
        .take(max_bytes as u64)
        .read_to_end(&mut buf);
    if !buf.is_empty() {
        Some(String::from_utf8_lossy(&buf).into_owned())
    } else {
        None
    }
}

fn is_base64_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '-' | '_' | '=')
}

/// Strictly non-intrusive clipboard candidate detector for Wave 2 auto-import prompts.
///
/// Returns `Some(candidate)` ONLY when `text` is:
/// 1. Any of the 8 supported PoB2 build site URLs or `pob2://` URIs, OR
/// 2. A valid PoB2 share code (base64/base64url, length >= 80, starting with `eN` or `eJ`)
///    that inflates cleanly to XML beginning with `<PathOfBuilding`.
///
/// Never matches PoE 2 `Item Class:` text, regular web URLs, prose, or arbitrary base64 blobs.
pub fn detect_pob_clipboard_candidate(text: &str) -> Option<String> {
    if text.len() > MAX_CLIPBOARD_CANDIDATE_BYTES {
        return None;
    }
    let trimmed = clean_input(text);
    if trimmed.is_empty() || trimmed.starts_with("Item Class:") {
        return None;
    }

    // 1. Supported build site URL or pob2:// URI
    if normalize_build_site_url(trimmed).is_some() {
        return Some(trimmed.to_string());
    }

    // 2. Raw PoB2 share code (allow line-wrap \r/\n only, reject spaces/tabs)
    if trimmed.chars().any(|c| c == ' ' || c == '\t') {
        return None;
    }
    let compact: String = trimmed
        .chars()
        .filter(|c| *c != '\r' && *c != '\n')
        .collect();
    if compact.len() < MIN_SHARE_CODE_LEN {
        return None;
    }
    if !(compact.starts_with("eN") || compact.starts_with("eJ")) {
        return None;
    }
    if !compact.chars().all(is_base64_char) {
        return None;
    }

    let raw_bytes = decode_base64_flex(&compact).ok()?;
    if raw_bytes.len() < 4 {
        return None;
    }
    let prefix = peek_decompressed_prefix(&raw_bytes, CLIPBOARD_PEEK_BYTES)?;
    if looks_like_pob_xml(&prefix) {
        Some(compact)
    } else {
        None
    }
}

/// Classifies raw user input into a supported build site URL, PoB2 share code, raw XML,
/// GGG Official Character API JSON, or unknown.
pub fn classify_pob_input(raw_input: &str) -> PobInputKind {
    let s = clean_input(raw_input);
    if s.is_empty() {
        return PobInputKind::Unknown;
    }
    if let Some(site) = normalize_build_site_url(s) {
        return PobInputKind::SiteUrl(site);
    }
    if is_ggg_character_json(s) {
        return PobInputKind::GggCharacterJson;
    }
    if looks_like_pob_xml(s) {
        return PobInputKind::Xml;
    }
    if detect_pob_clipboard_candidate(s).is_some() {
        return PobInputKind::ShareCode;
    }
    PobInputKind::Unknown
}

fn looks_like_html_page(text: &str) -> bool {
    let head = clean_input(text);
    let prefix: String = head.chars().take(64).collect();
    let lower = prefix.to_ascii_lowercase();
    lower.starts_with("<!doctype html") || lower.starts_with("<html")
}

const ALLOWED_POB_SITE_HOSTS: &[&str] = &[
    "pobb.in",
    "www.pobb.in",
    "maxroll.gg",
    "www.maxroll.gg",
    "poe.ninja",
    "www.poe.ninja",
    "poe2.ninja",
    "www.poe2.ninja",
    "pob.codes",
    "www.pob.codes",
    "api.pob.codes",
    "poe2db.tw",
    "www.poe2db.tw",
    "pastebin.com",
    "www.pastebin.com",
    "pastebinp.com",
    "www.pastebinp.com",
    "rentry.co",
    "www.rentry.co",
];

fn is_allowed_pob_redirect_url(url: &reqwest::Url) -> bool {
    if url.scheme() != "https" {
        return false;
    }
    if let Some(port) = url.port() {
        if port != 443 {
            return false;
        }
    }
    if !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let host_lo = host.trim_end_matches('.').to_ascii_lowercase();
    ALLOWED_POB_SITE_HOSTS
        .iter()
        .any(|allowed| *allowed == host_lo)
}

static POB_SITE_HTTP_CLIENT: Lazy<reqwest::Client> = Lazy::new(|| {
    let policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            return attempt.error("Too many HTTP redirects (max 5)");
        }
        if is_allowed_pob_redirect_url(attempt.url()) {
            attempt.follow()
        } else {
            let host = attempt.url().host_str().unwrap_or("<unknown>").to_string();
            attempt.error(format!("Blocked SSRF redirect to disallowed host: {}", host))
        }
    });
    reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .redirect(policy)
        .build()
        .expect("Failed to construct SSRF-hardened PoB2 HTTP client")
});

async fn fetch_url_text_bounded(client: &reqwest::Client, url: &str) -> Result<String, String> {
    let parsed_url = reqwest::Url::parse(url).map_err(|_| "Invalid build site URL".to_string())?;
    if !is_allowed_pob_redirect_url(&parsed_url) {
        return Err("Refused request to non-allowlisted build host".to_string());
    }
    let resp = client
        .get(parsed_url)
        .header("User-Agent", concat!("Omen-PoE2-Companion/", env!("CARGO_PKG_VERSION")))
        .header("Accept", "text/plain, application/xml, text/xml, */*;q=0.5")
        .send()
        .await
        .map_err(|e| format!("HTTP request failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }
    if let Some(len) = resp.content_length() {
        if len as usize > MAX_FETCH_BYTES {
            return Err("Remote build payload exceeds 4 MiB safety limit".to_string());
        }
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Could not read response body: {e}"))?;
    if bytes.len() > MAX_FETCH_BYTES {
        return Err("Remote build payload exceeds 4 MiB safety limit".to_string());
    }
    let text = String::from_utf8(bytes.to_vec())
        .map_err(|_| "Remote build response is not valid UTF-8".to_string())?;
    let trimmed = clean_input(&text).to_string();
    if trimmed.is_empty() {
        return Err("Remote build response was empty".to_string());
    }
    if looks_like_html_page(&trimmed) {
        return Err("Site returned an HTML page instead of a raw PoB2 build code".to_string());
    }
    Ok(trimmed)
}

async fn fetch_build_site_payload(
    client: &reqwest::Client,
    site: &ResolvedBuildSite,
) -> Result<(String, String), String> {
    match fetch_url_text_bounded(client, &site.raw_url).await {
        Ok(body) => Ok((body, site.raw_url.clone())),
        Err(primary_err) => {
            if let Some(ref fb) = site.fallback_url {
                if let Ok(body) = fetch_url_text_bounded(client, fb).await {
                    return Ok((body, fb.clone()));
                }
            }
            Err(format!(
                "Could not fetch {} ({}) — {} Copy the raw PoB2 code directly from Path of Building 2.",
                site.site, site.raw_url, primary_err
            ))
        }
    }
}

pub async fn decode_pob2_code(rt: &AppRuntime, raw_input: &str) -> Value {
    decode_pob2_code_inner(rt, raw_input, true).await
}

/// Maps any PoE 2 1.0 base class or ascendancy name (as returned by GGG `"class"` field)
/// into `(base_class_name, ascendancy_name)`.
fn resolve_poe2_class_and_ascendancy(raw: &str) -> (String, String) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (String::new(), String::new());
    }
    match trimmed.to_ascii_lowercase().as_str() {
        // 10 PoE 2 1.0 Base Classes
        "ranger" => ("Ranger".to_string(), String::new()),
        "huntress" => ("Huntress".to_string(), String::new()),
        "warrior" => ("Warrior".to_string(), String::new()),
        "duelist" => ("Duelist".to_string(), String::new()),
        "mercenary" => ("Mercenary".to_string(), String::new()),
        "druid" => ("Druid".to_string(), String::new()),
        "witch" => ("Witch".to_string(), String::new()),
        "sorceress" => ("Sorceress".to_string(), String::new()),
        "shadow" => ("Shadow".to_string(), String::new()),
        "monk" => ("Monk".to_string(), String::new()),
        // 27 PoE 2 1.0 Ascendancies -> Parent Base Class
        "deadeye" => ("Ranger".to_string(), "Deadeye".to_string()),
        "pathfinder" => ("Ranger".to_string(), "Pathfinder".to_string()),
        "amazon" => ("Huntress".to_string(), "Amazon".to_string()),
        "spirit walker" => ("Huntress".to_string(), "Spirit Walker".to_string()),
        "ritualist" => ("Huntress".to_string(), "Ritualist".to_string()),
        "titan" => ("Warrior".to_string(), "Titan".to_string()),
        "warbringer" => ("Warrior".to_string(), "Warbringer".to_string()),
        "smith of kitava" => ("Warrior".to_string(), "Smith of Kitava".to_string()),
        "master at arms" => ("Duelist".to_string(), "Master at Arms".to_string()),
        "knight" => ("Duelist".to_string(), "Knight".to_string()),
        "tactician" => ("Mercenary".to_string(), "Tactician".to_string()),
        "witchhunter" => ("Mercenary".to_string(), "Witchhunter".to_string()),
        "gemling legionnaire" => ("Mercenary".to_string(), "Gemling Legionnaire".to_string()),
        "oracle" => ("Druid".to_string(), "Oracle".to_string()),
        "shaman" => ("Druid".to_string(), "Shaman".to_string()),
        "infernalist" => ("Witch".to_string(), "Infernalist".to_string()),
        "blood mage" => ("Witch".to_string(), "Blood Mage".to_string()),
        "lich" => ("Witch".to_string(), "Lich".to_string()),
        "abyssal lich" => ("Witch".to_string(), "Abyssal Lich".to_string()),
        "stormweaver" => ("Sorceress".to_string(), "Stormweaver".to_string()),
        "chronomancer" => ("Sorceress".to_string(), "Chronomancer".to_string()),
        "disciple of varashta" => ("Sorceress".to_string(), "Disciple of Varashta".to_string()),
        "assassin" => ("Shadow".to_string(), "Assassin".to_string()),
        "infiltrator" => ("Shadow".to_string(), "Infiltrator".to_string()),
        "martial artist" => ("Monk".to_string(), "Martial Artist".to_string()),
        "invoker" => ("Monk".to_string(), "Invoker".to_string()),
        "acolyte of chayula" => ("Monk".to_string(), "Acolyte of Chayula".to_string()),
        _ => (trimmed.to_string(), String::new()),
    }
}

/// Pure read-only PoB2 share code / URL / XML / GGG Character JSON decoder for Target Build diffing.
/// NEVER mutates the live embedded PoB2 engine or overwrites the user's current gear/skills/tree.
pub async fn decode_pob2_target_readonly(rt: &AppRuntime, raw_input: &str) -> Value {
    let trimmed = clean_input(raw_input).to_string();
    if is_ggg_character_json(&trimmed) {
        if let Ok(parsed) = serde_json::from_str::<Value>(&trimmed) {
            let ch = parsed.get("character").unwrap_or(&parsed);
            let mut nodes: Vec<String> = Vec::new();
            let mut seen = HashSet::new();
            let mut weapon_sets = Map::new();
            let mut attr_overrides = Map::new();
            if let Some(passives) = ch.get("passives") {
                if let Some(arr) = passives.get("hashes").and_then(|h| h.as_array()) {
                    for v in arr {
                        if let Some(id) = v.as_u64() {
                            let s = id.to_string();
                            if seen.insert(s.clone()) {
                                nodes.push(s);
                            }
                        }
                    }
                }
                // Include Weapon Set I / II / III specialisation passives (`specialisations.set1`..`set3`)
                if let Some(specs) = passives.get("specialisations").and_then(|s| s.as_object()) {
                    for (set_name, arr_val) in specs {
                        let ws_num = set_name
                            .strip_prefix("set")
                            .and_then(|r| r.chars().next())
                            .and_then(|c| c.to_digit(10));
                        if let (Some(ws), Some(arr)) = (ws_num, arr_val.as_array()) {
                            for v in arr {
                                if let Some(id) = v.as_u64() {
                                    let s = id.to_string();
                                    if seen.insert(s.clone()) {
                                        nodes.push(s.clone());
                                    }
                                    if ws == 1 || ws == 2 || ws == 3 {
                                        weapon_sets.insert(s, json!(ws));
                                    }
                                }
                            }
                        }
                    }
                }
                if let Some(ovs) = passives.get("skill_overrides").and_then(|o| o.as_object()) {
                    for (nid, info) in ovs {
                        if let Some(nm) = info.get("name").and_then(|n| n.as_str()) {
                            if matches!(
                                nm,
                                "Strength"
                                    | "Dexterity"
                                    | "Intelligence"
                                    | "Damage"
                                    | "Defences"
                                    | "Cost Efficiency"
                            ) {
                                attr_overrides.insert(nid.clone(), Value::String(nm.to_string()));
                            }
                        }
                    }
                }
            }
            if !nodes.is_empty() {
                let name_map = rt.get_node_names();
                let mut resolved_names = Map::new();
                for nk in &nodes {
                    if let Some(nm) = name_map.get(nk) {
                        resolved_names.insert(nk.clone(), Value::String(nm.clone()));
                    }
                }
                let raw_cls = ch.get("class").and_then(|v| v.as_str()).unwrap_or("");
                let (class_name, ascend_class_name) = resolve_poe2_class_and_ascendancy(raw_cls);
                let lvl = ch.get("level").and_then(|v| v.as_i64()).unwrap_or(0);
                let char_name = ch.get("name").and_then(|v| v.as_str()).unwrap_or("Target Character");
                return json!({
                    "ok": true,
                    "engine": "target-character-json",
                    "importedAt": Utc::now().to_rfc3339(),
                    "level": lvl,
                    "className": class_name,
                    "ascendClassName": ascend_class_name,
                    "specTitle": format!("{} (Lv {})", char_name, lvl),
                    "nodeCount": nodes.len(),
                    "nodes": nodes,
                    "nodeNames": Value::Object(resolved_names),
                    "passiveWeaponSets": Value::Object(weapon_sets),
                    "attributeOverrides": Value::Object(attr_overrides),
                });
            }
        }
    }
    decode_pob2_code_inner(rt, raw_input, false).await
}

async fn decode_pob2_code_inner(rt: &AppRuntime, raw_input: &str, mutate_live_engine: bool) -> Value {
    let mut s = clean_input(raw_input).to_string();
    if s.is_empty() {
        return json!({
            "ok": false,
            "error": "Empty input — paste a PoB2 share code, build site link (pobb.in, maxroll.gg, poe.ninja, pob.codes, poe2db.tw, pastebin.com, rentry.co, pob2://), PoB2 XML, or GGG Character JSON."
        });
    }

    // Typed detection for GGG Official Character API JSON (`{"character": ...}`)
    if is_ggg_character_json(&s) {
        let summary = summarize_ggg_character_json(&s);
        return json!({
            "ok": false,
            "inputKind": "gggCharacterJson",
            "isGggCharacterJson": true,
            "characterSummary": summary,
            "error": "Detected GGG Character API JSON — import via the GGG Character JSON importer."
        });
    }

    // Universal 8-site + pob2:// protocol URI fetch (using SSRF-hardened redirect allowlist client)
    let mut fetched_site: Option<(String, String)> = None;
    if let Some(resolved) = normalize_build_site_url(&s) {
        match fetch_build_site_payload(&POB_SITE_HTTP_CLIENT, &resolved).await {
            Ok((payload, used_url)) => {
                fetched_site = Some((resolved.site.clone(), used_url));
                s = payload;
            }
            Err(err_msg) => {
                return json!({
                    "ok": false,
                    "sourceSite": resolved.site,
                    "sourceUrl": resolved.raw_url,
                    "error": err_msg
                });
            }
        }
    }

    // Handle case where fetched site content itself is GGG Character API JSON
    if is_ggg_character_json(&s) {
        let summary = summarize_ggg_character_json(&s);
        return json!({
            "ok": false,
            "inputKind": "gggCharacterJson",
            "isGggCharacterJson": true,
            "characterSummary": summary,
            "error": "Fetched payload is GGG Character API JSON — import via the GGG Character JSON importer."
        });
    }

    // Primary path (Defect #8 + C3 fix): Full lossless import via embedded PoB2 engine (Tree + Items + Skills + Config!)
    if mutate_live_engine && rt.pob_engine.status().ready {
        let engine = rt.pob_engine.clone();
        let code_owned = s.clone();
        let imp_res = tokio::task::spawn_blocking(move || {
            engine.import_build(
                PobImportRequest {
                    code_or_xml: code_owned,
                    name: Some("Omen Imported Build".to_string()),
                },
                Duration::from_secs(20),
            )
        })
        .await;

        if let Ok(Ok(imp)) = imp_res {
            if let Some(ref err_msg) = imp.error {
                // Only fall through to quick-xml for legacy unbundled PoB2 treeVersions (e.g. 0_1..0_3);
                // NEVER fall through on invalid base64, inflate bomb, PoE 1 XML, or malformed XML (C3!).
                if !err_msg.contains("Unsupported PoB2 treeVersion") {
                    return json!({ "ok": false, "error": err_msg });
                }
            } else if let Some(sheet) = imp.sheet {
                let name_map = rt.get_node_names();
                let mut resolved_names = Map::new();
                let nodes_str: Vec<String> = imp
                    .passive_node_ids
                    .iter()
                    .map(|n| {
                        let ns = n.to_string();
                        if let Some(nm) = name_map.get(&ns) {
                            resolved_names.insert(ns.clone(), Value::String(nm.clone()));
                        }
                        ns
                    })
                    .collect();
                let item_count = imp.equipped_gear_raw.len();
                let default_title = if sheet.ascendancy_name.is_empty() {
                    sheet.class_name.clone()
                } else {
                    format!("{} ({})", sheet.ascendancy_name, sheet.class_name)
                };
                let spec_title = imp
                    .spec_title
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("Default"))
                    .map(String::from)
                    .unwrap_or(default_title);
                let sheet_tree_version = sheet.tree_version.clone();
                let converted_from_old_tree = imp.converted_from_tree_version.is_some();
                let mut out = json!({
                    "ok": true,
                    "engine": "pob2-luajit",
                    "importedAt": Utc::now().to_rfc3339(),
                    "level": sheet.level,
                    "className": sheet.class_name,
                    "ascendClassName": sheet.ascendancy_name,
                    "treeVersion": sheet.tree_version,
                    "convertedFromTreeVersion": imp.converted_from_tree_version,
                    "specTitle": spec_title,
                    "nodeCount": nodes_str.len(),
                    "nodes": nodes_str,
                    "nodeNames": Value::Object(resolved_names),
                    "attributeOverrides": imp.attribute_overrides,
                    "passiveWeaponSets": imp.passive_weapon_sets,
                    "questRewardNodes": imp.quest_reward_node_ids,
                    "variantOverrides": imp.variant_overrides,
                    "itemCount": item_count,
                    "equippedGearRaw": imp.equipped_gear_raw,
                    "skills": imp.skills,
                    "customMods": imp.custom_mods,
                    "importedConfigInputs": imp.imported_config_inputs,
                    "pobCalc": sheet,
                    "importMs": imp.import_ms,
                });
                let stage_bundle = extract_target_bundle_from_share_code_sync(&s);
                let needs_luajit_specs = converted_from_old_tree
                    || stage_bundle.is_null()
                    || stage_bundle
                        .get("specs")
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter().any(|sp| {
                                let tv = sp
                                    .get("treeVersion")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("");
                                let empty_nodes = sp
                                    .get("nodes")
                                    .and_then(|v| v.as_array())
                                    .map(|n| n.is_empty())
                                    .unwrap_or(true);
                                empty_nodes || (!tv.is_empty() && tv != sheet_tree_version)
                            })
                        })
                        .unwrap_or(false);
                let luajit_stage_specs = if needs_luajit_specs {
                    let eng_insp = rt.pob_engine.clone();
                    let code_insp = s.clone();
                    tokio::task::spawn_blocking(move || {
                        eng_insp.inspect_pob_tree(
                            PobImportRequest {
                                code_or_xml: code_insp,
                                name: None,
                            },
                            Duration::from_secs(12),
                        )
                    })
                    .await
                    .ok()
                    .and_then(|r| r.ok())
                    .filter(|insp| insp.ok && !insp.specs.is_empty())
                    .map(|insp| {
                        let specs_json: Vec<Value> =
                            insp.specs.iter().map(spec_stage_to_json).collect();
                        let active_idx = if insp.active_spec_index > 0 {
                            insp.active_spec_index
                        } else {
                            1
                        };
                        (active_idx, specs_json)
                    })
                } else {
                    None
                };

                if let Some(obj) = out.as_object_mut() {
                    if let Some(b_obj) = stage_bundle.as_object() {
                        for key in [
                            "activeSpecIndex",
                            "specs",
                            "activeSkillSetId",
                            "skillSets",
                            "activeItemSetId",
                            "itemSets",
                        ] {
                            if let Some(val) = b_obj.get(key) {
                                obj.insert(key.to_string(), val.clone());
                            }
                        }
                        if let Some(notes_str) = b_obj
                            .get("notes")
                            .and_then(|v| v.as_str())
                            .map(str::trim)
                            .filter(|n| !n.is_empty())
                        {
                            obj.insert("notes".to_string(), Value::String(notes_str.to_string()));
                        }
                    }
                    // Prefer LuaJIT-converted specs & activeSpecIndex over raw pure-Rust 0_4/0_5 or <URL> specs
                    if let Some((active_idx, specs_json)) = luajit_stage_specs {
                        obj.insert("activeSpecIndex".to_string(), json!(active_idx));
                        obj.insert("specs".to_string(), Value::Array(specs_json));
                    }
                    if s.len() <= MAX_STORED_SOURCE_CODE_BYTES {
                        obj.insert("sourceCode".to_string(), Value::String(s.clone()));
                    }
                    if let Some((site_name, site_url)) = fetched_site {
                        obj.insert("sourceSite".to_string(), Value::String(site_name));
                        obj.insert("sourceUrl".to_string(), Value::String(site_url));
                    }
                }
                return out;
            }
        }
    }

    // v7.0.7: Pure read-only PoB2 tree inspection for Target Builds (auto-converts 0_4/0_5 -> 1_0,
    // decodes <URL>, <WeaponSet1/2> & <AttributeOverride> WITHOUT mutating the user's live character!)
    if !mutate_live_engine && rt.pob_engine.status().ready {
        let engine = rt.pob_engine.clone();
        let code_owned = s.clone();
        let insp_res = tokio::task::spawn_blocking(move || {
            engine.inspect_pob_tree(
                PobImportRequest {
                    code_or_xml: code_owned,
                    name: None,
                },
                Duration::from_secs(12),
            )
        })
        .await;

        if let Ok(Ok(insp)) = insp_res {
            if insp.ok && !insp.passive_node_ids.is_empty() {
                let name_map = rt.get_node_names();
                let mut resolved_names = Map::new();
                let nodes_str: Vec<String> = insp
                    .passive_node_ids
                    .iter()
                    .map(|n| {
                        let ns = n.to_string();
                        if let Some(nm) = name_map.get(&ns) {
                            resolved_names.insert(ns.clone(), Value::String(nm.clone()));
                        }
                        ns
                    })
                    .collect();
                let specs_json: Vec<Value> = insp
                    .specs
                    .iter()
                    .map(spec_stage_to_json)
                    .collect();
                let active_spec_idx = if insp.active_spec_index > 0 {
                    insp.active_spec_index
                } else if !insp.specs.is_empty() {
                    1
                } else {
                    0
                };
                // If multi-spec build carries tree jewel sockets, extract the lightweight itemId->jewel map
                // synchronously so switching Spec stages in /api/pob-target also swaps targetJewels cleanly!
                let all_jewels_by_id = if insp.specs.len() > 1
                    && insp.specs.iter().any(|sp| !sp.jewel_socket_items.is_empty())
                {
                    decompress_share_code_to_xml(&s)
                        .and_then(|xml| extract_target_bundle_from_pob_xml(&xml).ok())
                        .map(|b| b.all_jewels_by_item_id)
                        .unwrap_or_default()
                } else {
                    BTreeMap::new()
                };
                let mut out = json!({
                    "ok": true,
                    "engine": "pob2-luajit-readonly",
                    "importedAt": Utc::now().to_rfc3339(),
                    "level": insp.level,
                    "className": insp.class_name,
                    "ascendClassName": insp.ascend_class_name,
                    "treeVersion": insp.tree_version,
                    "convertedFromTreeVersion": insp.converted_from_tree_version,
                    "specTitle": insp.spec_title,
                    "nodeCount": nodes_str.len(),
                    "nodes": nodes_str,
                    "nodeNames": Value::Object(resolved_names),
                    "attributeOverrides": insp.attribute_overrides,
                    "variantOverrides": insp.variant_overrides,
                    "passiveWeaponSets": insp.passive_weapon_sets,
                    "skills": insp.skills,
                    "itemCount": insp.item_count,
                    "activeSpecIndex": active_spec_idx,
                    "specs": specs_json,
                    "activeSkillSetId": insp.active_skill_set_id,
                    "skillSets": insp.skill_sets,
                    "activeItemSetId": insp.active_item_set_id,
                    "itemSets": insp.item_sets,
                    "targetItems": insp.target_items,
                    "targetAnoint": insp.target_anoint,
                    "targetJewels": insp.target_jewels,
                    "notes": insp.notes,
                    "inspectMs": insp.inspect_ms,
                });
                if !all_jewels_by_id.is_empty() {
                    if let Some(obj) = out.as_object_mut() {
                        obj.insert(
                            "allJewelsByItemId".to_string(),
                            json!(all_jewels_by_id),
                        );
                    }
                }
                if let (Some((site_name, site_url)), Some(obj)) = (fetched_site, out.as_object_mut())
                {
                    obj.insert("sourceSite".to_string(), Value::String(site_name));
                    obj.insert("sourceUrl".to_string(), Value::String(site_url));
                }
                return out;
            } else if let Some(ref err_msg) = insp.error {
                if !err_msg.contains("Unsupported PoB2 treeVersion") {
                    return json!({ "ok": false, "error": err_msg });
                }
            }
        }
    }

    // Bounded quick-xml fallback (for engine still warming up OR legacy PoB2 treeVersion 0_1..0_3)
    let fallback_source_code = if mutate_live_engine && s.len() <= MAX_STORED_SOURCE_CODE_BYTES {
        Some(s.clone())
    } else {
        None
    };
    let xml_text = if s.starts_with('<') {
        if s.len() > MAX_DECOMPRESS_BYTES {
            return json!({ "ok": false, "error": "XML input exceeds 64 MiB limit." });
        }
        s
    } else {
        let compact: String = s.chars().filter(|c| !c.is_whitespace()).collect();
        let bytes = decode_base64_flex(&compact);

        let raw_bytes = match bytes {
            Ok(b) if b.len() >= 4 => b,
            Ok(_) => return json!({ "ok": false, "error": "PoB2 code is too short." }),
            Err(e) => {
                return json!({ "ok": false, "error": format!("Invalid Base64 in PoB2 code: {}", e) })
            }
        };

        // Bounded RFC 1950 zlib first, then bounded raw deflate fallback (C3!)
        match bounded_decompress_to_string(ZlibDecoder::new(&raw_bytes[..])) {
            Ok(out) if !out.is_empty() => out,
            Err(e) if e.contains("limit") => return json!({ "ok": false, "error": e }),
            _ => {
                let offset = if raw_bytes.len() > 2
                    && (raw_bytes[0] & 0x0F) == 8
                    && (((raw_bytes[0] as usize) * 256 + (raw_bytes[1] as usize)) % 31) == 0
                {
                    2
                } else {
                    0
                };
                match bounded_decompress_to_string(DeflateDecoder::new(&raw_bytes[offset..])) {
                    Ok(out) if !out.is_empty() => out,
                    Ok(_) => {
                        return json!({ "ok": false, "error": "Decompressed PoB2 code is empty." })
                    }
                    Err(e) => {
                        return json!({
                            "ok": false,
                            "error": format!("Could not decompress PoB2 code: {}", e)
                        })
                    }
                }
            }
        }
    };

    // Parse PoB2 XML with quick-xml — strictly require `<PathOfBuilding2>` root element (C3!)
    let bundle = match extract_target_bundle_from_pob_xml(&xml_text) {
        Ok(b) => b,
        Err(err_msg) => return json!({ "ok": false, "error": err_msg }),
    };

    if bundle.nodes.is_empty() {
        return json!({
            "ok": false,
            "error": "PoB2 code decoded cleanly, but no allocated passive nodes were found in <Tree><Spec nodes='...'>."
        });
    }

    let name_map = rt.get_node_names();
    let mut resolved_names = Map::new();
    for nk in &bundle.nodes {
        if let Some(nm) = name_map.get(nk) {
            resolved_names.insert(nk.clone(), Value::String(nm.clone()));
        }
    }

    let specs_json: Vec<Value> = bundle.specs.iter().map(spec_stage_to_json).collect();
    let mut out = json!({
        "ok": true,
        "engine": "quick-xml-fallback",
        "importedAt": Utc::now().to_rfc3339(),
        "level": bundle.level,
        "className": bundle.class_name,
        "ascendClassName": bundle.ascend_class_name,
        "treeVersion": bundle.tree_version,
        "specTitle": bundle.spec_title,
        "nodeCount": bundle.nodes.len(),
        "nodes": bundle.nodes,
        "nodeNames": Value::Object(resolved_names),
        "passiveWeaponSets": bundle.passive_weapon_sets,
        "attributeOverrides": bundle.attribute_overrides,
        "variantOverrides": bundle.variant_overrides,
        "skills": bundle.skills,
        "itemCount": bundle.item_count,
        "activeSpecIndex": bundle.active_spec_index,
        "specs": specs_json,
        "activeSkillSetId": bundle.active_skill_set_id,
        "skillSets": bundle.skill_sets,
        "activeItemSetId": bundle.active_item_set_id,
        "itemSets": bundle.item_sets,
        "targetItems": bundle.target_items,
        "targetAnoint": bundle.target_anoint,
        "targetJewels": bundle.target_jewels,
        "notes": bundle.notes,
    });
    if !bundle.all_jewels_by_item_id.is_empty() {
        if let Some(obj) = out.as_object_mut() {
            obj.insert(
                "allJewelsByItemId".to_string(),
                json!(bundle.all_jewels_by_item_id),
            );
        }
    }
    if let Some(obj) = out.as_object_mut() {
        if let Some(src_code) = fallback_source_code {
            obj.insert("sourceCode".to_string(), Value::String(src_code));
        }
        if let Some((site_name, site_url)) = fetched_site {
            obj.insert("sourceSite".to_string(), Value::String(site_name));
            obj.insert("sourceUrl".to_string(), Value::String(site_url));
        }
    }
    out
}

fn decompress_share_code_to_xml(raw_code: &str) -> Option<String> {
    let s = clean_input(raw_code);
    if s.is_empty() {
        return None;
    }
    if s.starts_with('<') {
        if s.len() > MAX_DECOMPRESS_BYTES {
            return None;
        }
        return Some(s.to_string());
    }
    let compact: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    let raw_bytes = decode_base64_flex(&compact).ok()?;
    if raw_bytes.len() < 4 {
        return None;
    }
    match bounded_decompress_to_string(ZlibDecoder::new(&raw_bytes[..])) {
        Ok(out) if !out.is_empty() => Some(out),
        _ => {
            let offset = if raw_bytes.len() > 2
                && (raw_bytes[0] & 0x0F) == 8
                && (((raw_bytes[0] as usize) * 256 + (raw_bytes[1] as usize)) % 31) == 0
            {
                2
            } else {
                0
            };
            match bounded_decompress_to_string(DeflateDecoder::new(&raw_bytes[offset..])) {
                Ok(out) if !out.is_empty() => Some(out),
                _ => None,
            }
        }
    }
}

fn spec_stage_to_json(sp: &PobTargetSpecStage) -> Value {
    let stage_nodes: Vec<String> = sp.passive_node_ids.iter().map(|n| n.to_string()).collect();
    json!({
        "index": sp.index,
        "title": sp.title,
        "treeVersion": sp.tree_version,
        "className": sp.class_name,
        "ascendClassName": sp.ascend_class_name,
        "nodes": stage_nodes,
        "passiveNodeIds": sp.passive_node_ids,
        "nodeCount": stage_nodes.len(),
        "passiveWeaponSets": sp.passive_weapon_sets,
        "attributeOverrides": sp.attribute_overrides,
        "variantOverrides": sp.variant_overrides,
        "jewelSocketItems": sp.jewel_socket_items,
    })
}

fn poe2_class_name_from_integer_id(int_id: u32) -> Option<&'static str> {
    match int_id {
        1 => Some("Witch"),
        2 => Some("Ranger"),
        3 => Some("Duelist"),
        4 => Some("Shadow"),
        6 => Some("Warrior"),
        7 => Some("Sorceress"),
        8 => Some("Huntress"),
        9 => Some("Mercenary"),
        10 => Some("Monk"),
        11 => Some("Druid"),
        _ => None,
    }
}

fn poe2_class_and_asc_from_internal_id(internal_id: &str) -> Option<(&'static str, &'static str)> {
    match internal_id {
        "Ranger1" => Some(("Ranger", "Deadeye")),
        "Ranger3" => Some(("Ranger", "Pathfinder")),
        "Huntress1" => Some(("Huntress", "Amazon")),
        "Huntress2" => Some(("Huntress", "Spirit Walker")),
        "Huntress3" => Some(("Huntress", "Ritualist")),
        "Warrior1" => Some(("Warrior", "Titan")),
        "Warrior2" => Some(("Warrior", "Warbringer")),
        "Warrior3" => Some(("Warrior", "Smith of Kitava")),
        "Duelist1" => Some(("Duelist", "Master at Arms")),
        "Duelist2" => Some(("Duelist", "Knight")),
        "Mercenary1" => Some(("Mercenary", "Tactician")),
        "Mercenary2" => Some(("Mercenary", "Witchhunter")),
        "Mercenary3" => Some(("Mercenary", "Gemling Legionnaire")),
        "Druid1" => Some(("Druid", "Oracle")),
        "Druid2" => Some(("Druid", "Shaman")),
        "Witch1" => Some(("Witch", "Infernalist")),
        "Witch2" => Some(("Witch", "Blood Mage")),
        "Witch3" => Some(("Witch", "Lich")),
        "Witch3b" => Some(("Witch", "Abyssal Lich")),
        "Sorceress1" => Some(("Sorceress", "Stormweaver")),
        "Sorceress2" => Some(("Sorceress", "Chronomancer")),
        "Sorceress3" => Some(("Sorceress", "Disciple of Varashta")),
        "Shadow1" => Some(("Shadow", "Assassin")),
        "Shadow2" => Some(("Shadow", "Infiltrator")),
        "Monk1" => Some(("Monk", "Martial Artist")),
        "Monk2" => Some(("Monk", "Invoker")),
        "Monk3" => Some(("Monk", "Acolyte of Chayula")),
        _ => None,
    }
}

fn resolve_spec_class_and_ascendancy(
    tree_version: &str,
    class_id: Option<u32>,
    ascend_class_id: Option<u32>,
    class_internal_id: Option<u32>,
    ascendancy_internal_id: Option<&str>,
) -> (Option<String>, Option<String>) {
    let resolved_int_id = class_internal_id.or_else(|| {
        class_id.map(|cid| match tree_version {
            "0_1" => match cid {
                0 => 2,
                1 => 6,
                2 => 9,
                3 => 1,
                4 => 7,
                5 => 10,
                other => other,
            },
            "0_2" | "0_3" => match cid {
                0 => 2,
                1 => 8,
                2 => 6,
                3 => 9,
                4 => 1,
                5 => 7,
                6 => 10,
                other => other,
            },
            _ => cid,
        })
    });

    let mut cls_name = resolved_int_id
        .and_then(poe2_class_name_from_integer_id)
        .map(String::from);

    let asc_name = if let Some(asc_int) = ascendancy_internal_id {
        let trimmed = asc_int.trim();
        if trimmed.is_empty() {
            Some(String::new())
        } else if let Some((c, a)) = poe2_class_and_asc_from_internal_id(trimmed) {
            if cls_name.is_none() {
                cls_name = Some(c.to_string());
            }
            Some(a.to_string())
        } else {
            None
        }
    } else if let Some(aid) = ascend_class_id {
        if aid == 0 {
            Some(String::new())
        } else {
            let legacy_04 = matches!(tree_version, "0_1" | "0_2" | "0_3" | "0_4");
            let mapped = match (resolved_int_id, aid) {
                (Some(2), 1) => Some("Deadeye"),
                (Some(2), 2) => Some("Pathfinder"),
                (Some(8), 1) => Some("Amazon"),
                (Some(8), 2) => Some(if legacy_04 { "Ritualist" } else { "Spirit Walker" }),
                (Some(8), 3) => Some("Ritualist"),
                (Some(6), 1) => Some("Titan"),
                (Some(6), 2) => Some("Warbringer"),
                (Some(6), 3) => Some("Smith of Kitava"),
                (Some(3), 1) => Some("Master at Arms"),
                (Some(3), 2) => Some("Knight"),
                (Some(9), 1) => Some("Tactician"),
                (Some(9), 2) => Some("Witchhunter"),
                (Some(9), 3) => Some("Gemling Legionnaire"),
                (Some(11), 1) => Some("Oracle"),
                (Some(11), 2) => Some("Shaman"),
                (Some(1), 1) => Some("Infernalist"),
                (Some(1), 2) => Some("Blood Mage"),
                (Some(1), 3) => Some("Lich"),
                (Some(1), 4) => Some("Abyssal Lich"),
                (Some(7), 1) => Some("Stormweaver"),
                (Some(7), 2) => Some("Chronomancer"),
                (Some(7), 3) => Some("Disciple of Varashta"),
                (Some(4), 1) => Some("Assassin"),
                (Some(4), 2) => Some("Infiltrator"),
                (Some(10), 1) => Some(if legacy_04 { "Invoker" } else { "Martial Artist" }),
                (Some(10), 2) => Some(if legacy_04 { "Acolyte of Chayula" } else { "Invoker" }),
                (Some(10), 3) => Some("Acolyte of Chayula"),
                _ => None,
            };
            mapped.map(String::from)
        }
    } else {
        None
    };

    (cls_name, asc_name)
}

fn parse_gem_element(e: &BytesStart<'_>) -> Option<PobImportedGem> {
    let mut nm = String::new();
    let mut level: u32 = 1;
    let mut quality: u32 = 0;
    let mut enabled = true;
    let mut count: u32 = 1;
    let mut skill_minion: Option<String> = None;
    let mut skill_minion_skill: Option<u32> = None;

    for attr in e.attributes().flatten() {
        let k = attr.key.as_ref();
        let v = attr.unescape_value().unwrap_or_default();
        let vt = v.trim();
        match k {
            b"nameSpec" => nm = vt.to_string(),
            b"level" => level = vt.parse::<u32>().unwrap_or(1),
            b"quality" => quality = vt.parse::<u32>().unwrap_or(0),
            b"enabled" => enabled = vt != "false",
            b"count" => count = vt.parse::<u32>().unwrap_or(1).clamp(1, 30),
            b"skillMinion" => {
                if !vt.is_empty() {
                    skill_minion = Some(vt.to_string());
                }
            }
            b"skillMinionSkill" => {
                if let Ok(n) = vt.parse::<u32>() {
                    if n > 0 {
                        skill_minion_skill = Some(n);
                    }
                }
            }
            _ => {}
        }
    }
    if nm.is_empty() {
        return None;
    }
    Some(PobImportedGem {
        name: nm,
        level,
        quality,
        enabled,
        count,
        color: None,
        is_support: false,
        spirit_cost: 0,
        req_str: 0,
        req_dex: 0,
        req_int: 0,
        skill_minion,
        skill_minion_skill,
    })
}

fn clean_pob_notes(raw: &str) -> String {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let stripped = POB_COLOR_CODE_RE.replace_all(&normalized, "");
    let trimmed = stripped.trim();
    if trimmed.len() <= MAX_NOTES_BYTES {
        return trimmed.to_string();
    }
    let mut end = MAX_NOTES_BYTES;
    while end > 0 && !trimmed.is_char_boundary(end) {
        end -= 1;
    }
    trimmed[..end].to_string()
}

fn normalize_pob_rarity(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "unique" => "Unique".to_string(),
        "rare" => "Rare".to_string(),
        "magic" => "Magic".to_string(),
        "normal" => "Normal".to_string(),
        "relic" => "Relic".to_string(),
        other if !other.is_empty() => {
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        }
        _ => String::new(),
    }
}

fn infer_item_type(slot_name: &str, base_name: &str, explicit_class: Option<&str>) -> String {
    if let Some(cls) = explicit_class {
        let t = cls.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    let slot_lo = slot_name.trim().to_ascii_lowercase();
    if slot_lo.starts_with("jewel") {
        return "Jewel".to_string();
    }
    if slot_lo == "amulet" {
        return "Amulet".to_string();
    }
    if slot_lo.starts_with("ring") {
        return "Ring".to_string();
    }
    if slot_lo == "belt" {
        return "Belt".to_string();
    }
    if slot_lo == "helmet" || slot_lo == "helm" {
        return "Helmet".to_string();
    }
    if slot_lo == "body armour" || slot_lo == "bodyarmour" {
        return "Body Armour".to_string();
    }
    if slot_lo == "gloves" {
        return "Gloves".to_string();
    }
    if slot_lo == "boots" {
        return "Boots".to_string();
    }
    if slot_lo.starts_with("flask") {
        return "Flask".to_string();
    }
    if slot_lo.starts_with("charm") {
        return "Charm".to_string();
    }
    let base_lo = base_name.to_ascii_lowercase();
    for (needle, label) in [
        ("crossbow", "Crossbow"),
        ("quarterstaff", "Quarterstaff"),
        ("warstaff", "Quarterstaff"),
        ("staff", "Staff"),
        ("bow", "Bow"),
        ("quiver", "Quiver"),
        ("wand", "Wand"),
        ("sceptre", "Sceptre"),
        ("focus", "Focus"),
        ("buckler", "Buckler"),
        ("shield", "Shield"),
        ("targe", "Shield"),
        ("spear", "Spear"),
        ("mace", "Mace"),
        ("hammer", "Mace"),
        ("maul", "Mace"),
        ("club", "Mace"),
        ("flail", "Flail"),
        ("sword", "Sword"),
        ("axe", "Axe"),
        ("dagger", "Dagger"),
        ("claw", "Claw"),
        ("talisman", "Talisman"),
        ("jewel", "Jewel"),
        ("diamond", "Jewel"),
        ("ruby", "Jewel"),
        ("emerald", "Jewel"),
        ("sapphire", "Jewel"),
        ("amulet", "Amulet"),
        ("ring", "Ring"),
        ("belt", "Belt"),
        ("sash", "Belt"),
    ] {
        if base_lo.contains(needle) {
            return label.to_string();
        }
    }
    if slot_lo.starts_with("weapon 2") {
        "Offhand".to_string()
    } else if slot_lo.starts_with("weapon") {
        "Weapon".to_string()
    } else {
        slot_name.trim().to_string()
    }
}

fn is_pob_only_item_header_line(line: &str) -> bool {
    let lo = line.to_ascii_lowercase();
    lo.starts_with("unique id:")
        || lo.starts_with("crafted:")
        || lo.starts_with("prefix:")
        || lo.starts_with("suffix:")
        || lo.starts_with("variant:")
        || lo.starts_with("base variant:")
        || lo.starts_with("selected base variant:")
        || lo.starts_with("selected variant:")
        || lo.starts_with("selected variant group:")
        || lo.starts_with("has alt variant")
        || lo.starts_with("selected alt variant")
        || lo.starts_with("has variants:")
        || lo.starts_with("selected variants:")
        || lo.starts_with("armourdata:")
        || lo.starts_with("league:")
        || lo.starts_with("source:")
        || lo.starts_with("levelreq:")
        || lo.starts_with("catalyst:")
        || lo.starts_with("catalystquality:")
        || lo.starts_with("itemid:")
        || lo.starts_with("radius:")
        || lo.starts_with("limited to:")
        || lo.starts_with("note:")
        || lo.starts_with("shaper item")
        || lo.starts_with("elder item")
        || lo.starts_with("fractured item")
        || lo.starts_with("synthesised item")
}

fn is_game_item_meta_line(line: &str) -> bool {
    let lo = line.to_ascii_lowercase();
    lo.starts_with("quality:")
        || lo.starts_with("sockets:")
        || lo.starts_with("item level:")
        || lo.starts_with("requires:")
        || lo.starts_with("requirements:")
        || lo.starts_with("level:")
        || lo.starts_with("str:")
        || lo.starts_with("dex:")
        || lo.starts_with("int:")
        || lo.starts_with("spirit:")
        || lo.starts_with("armour:")
        || lo.starts_with("evasion:")
        || lo.starts_with("evasion rating:")
        || lo.starts_with("energy shield:")
        || lo.starts_with("block chance:")
        || lo.starts_with("chance to block:")
        || lo.starts_with("physical damage:")
        || lo.starts_with("elemental damage:")
        || lo.starts_with("chaos damage:")
        || lo.starts_with("critical hit chance:")
        || lo.starts_with("critical strike chance:")
        || lo.starts_with("attacks per second:")
        || lo.starts_with("reload time:")
        || lo.starts_with("weapon range:")
        || lo.starts_with("charms:")
        || lo.starts_with("charm slots:")
        || lo.starts_with("charm limit:")
}

fn is_item_footer_line(line: &str) -> bool {
    matches!(
        line.to_ascii_lowercase().as_str(),
        "corrupted" | "mirrored" | "sanctified" | "twice corrupted" | "unidentified"
    )
}

fn strip_mod_parenthetical_suffix(s: &str) -> &str {
    let mut cur = s.trim();
    loop {
        let lo = cur.to_ascii_lowercase();
        let mut stripped = None;
        for suf in [
            "(enchant)",
            "(implicit)",
            "(crafted)",
            "(fractured)",
            "(desecrated)",
            "(mutated)",
            "(rune)",
        ] {
            if lo.ends_with(suf) {
                stripped = Some(cur[..cur.len() - suf.len()].trim_end());
                break;
            }
        }
        if let Some(next) = stripped {
            cur = next;
        } else {
            break;
        }
    }
    cur
}

fn ensure_mod_suffix(clean_mod: &str, suffix: &str) -> String {
    if clean_mod
        .to_ascii_lowercase()
        .ends_with(&suffix.to_ascii_lowercase())
    {
        clean_mod.to_string()
    } else {
        format!("{clean_mod} {suffix}")
    }
}

fn parse_pob_item_to_summary(
    slot_name: &str,
    raw_text: &str,
    xml_variants: &[u32],
) -> PobTargetItemSummary {
    let lines: Vec<&str> = raw_text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();

    let mut selected_variants: BTreeSet<u32> = xml_variants.iter().copied().collect();
    let mut explicit_item_class: Option<String> = None;
    let mut rarity = String::new();
    let mut runes: Vec<String> = Vec::new();

    // Pass 1: collect selected variant numbers, rarity, item class, and Rune: lines
    for &line in &lines {
        let lo = line.to_ascii_lowercase();
        if let Some(rest) = line
            .strip_prefix("Item Class:")
            .or_else(|| line.strip_prefix("Item class:"))
        {
            let v = rest.trim();
            if !v.is_empty() {
                explicit_item_class = Some(v.to_string());
            }
        } else if lo.starts_with("rarity:") {
            if let Some((_, val)) = line.split_once(':') {
                rarity = normalize_pob_rarity(val);
            }
        } else if lo.starts_with("selected variant:")
            || lo.starts_with("selected alt variant")
            || lo.starts_with("selected variants:")
        {
            if let Some((_, val)) = line.split_once(':') {
                for tok in val.split([',', ' ']) {
                    if let Ok(n) = tok.trim().parse::<u32>() {
                        if n > 0 {
                            selected_variants.insert(n);
                        }
                    }
                }
            }
        } else if lo.starts_with("selected variant group:") {
            if let Some((_, val)) = line.split_once(':') {
                if let Some((_, rhs)) = val.split_once('=') {
                    if let Ok(n) = rhs.trim().parse::<u32>() {
                        if n > 0 {
                            selected_variants.insert(n);
                        }
                    }
                }
            }
        } else if lo.starts_with("rune:") {
            if let Some((_, val)) = line.split_once(':') {
                let r = val.trim();
                if !r.is_empty() && !r.eq_ignore_ascii_case("none") {
                    runes.push(r.to_string());
                }
            }
        }
    }

    // Pass 2: walk lines to capture title, base_name, clean meta, filtered mods, anoint & clean raw
    let mut title = String::new();
    let mut base_name = String::new();
    let mut header_done = false;
    let mut implicits_remaining: usize = 0;
    let mut meta_raw_lines: Vec<String> = Vec::new();
    let mut implicit_raw_lines: Vec<String> = Vec::new();
    let mut explicit_raw_lines: Vec<String> = Vec::new();
    let mut footer_raw_lines: Vec<String> = Vec::new();
    let mut key_mods: Vec<String> = Vec::new();
    let mut anoint: Option<String> = None;

    let expects_two_name_lines = matches!(rarity.as_str(), "Rare" | "Unique" | "Relic");

    for &line in &lines {
        let lo = line.to_ascii_lowercase();
        if lo.starts_with("item class:") || lo.starts_with("rarity:") {
            continue;
        }
        if line == "--------" {
            if !title.is_empty() {
                header_done = true;
            }
            continue;
        }
        if lo.starts_with("implicits:") {
            header_done = true;
            if let Some((_, val)) = line.split_once(':') {
                implicits_remaining = val.trim().parse::<usize>().unwrap_or(0);
            }
            continue;
        }
        if lo.starts_with("rune:") {
            header_done = true;
            if let Some((_, val)) = line.split_once(':') {
                let r = val.trim();
                if !r.is_empty() && !r.eq_ignore_ascii_case("none") {
                    meta_raw_lines.push(format!("Rune: {r}"));
                }
            }
            continue;
        }
        if is_pob_only_item_header_line(line) {
            header_done = true;
            continue;
        }
        if is_game_item_meta_line(line) {
            header_done = true;
            if lo.starts_with("quality:") {
                if let Some((_, val)) = line.split_once(':') {
                    let vt = val.trim();
                    if vt.chars().all(|c| c.is_ascii_digit()) && !vt.is_empty() {
                        meta_raw_lines.push(format!("Quality: +{vt}%"));
                    } else {
                        meta_raw_lines.push(line.to_string());
                    }
                }
            } else {
                meta_raw_lines.push(line.to_string());
            }
            continue;
        }
        if is_item_footer_line(line) {
            header_done = true;
            footer_raw_lines.push(line.to_string());
            continue;
        }

        // Capture title / baseName lines right after Rarity:
        if !header_done {
            if title.is_empty() {
                title = line.to_string();
                if !expects_two_name_lines {
                    base_name = title.clone();
                    header_done = true;
                }
                continue;
            } else if base_name.is_empty() {
                base_name = line.to_string();
                header_done = true;
                continue;
            }
        }

        // Modifier line
        let in_implicit_slot = if implicits_remaining > 0 {
            implicits_remaining -= 1;
            true
        } else {
            false
        };

        // Resolve {variant:...} when Selected Variant is specified
        if !selected_variants.is_empty() {
            if let Some(caps) = POB_VARIANT_TAG_RE.captures(line) {
                let matches_selected = caps[1]
                    .split(',')
                    .filter_map(|tok| tok.trim().parse::<u32>().ok())
                    .any(|v| selected_variants.contains(&v));
                if !matches_selected {
                    continue;
                }
            }
        }

        let is_enchant = lo.contains("{enchant}") || lo.ends_with("(enchant)");
        let is_rune = lo.contains("{rune}") || lo.ends_with("(rune)");
        let is_crafted = lo.contains("{crafted}") || lo.ends_with("(crafted)");
        let is_fractured = lo.contains("{fractured}") || lo.ends_with("(fractured)");
        let is_desecrated = lo.contains("{desecrated}") || lo.ends_with("(desecrated)");
        let has_implicit_suffix = lo.ends_with("(implicit)");

        let stripped_braces = POB_BRACE_TAG_RE.replace_all(line, "");
        let clean_mod_with_suf = stripped_braces.trim();
        if clean_mod_with_suf.is_empty()
            || (clean_mod_with_suf.starts_with('(') && clean_mod_with_suf.ends_with(')'))
        {
            continue;
        }

        let clean_mod = strip_mod_parenthetical_suffix(clean_mod_with_suf).trim();
        if clean_mod.is_empty() {
            continue;
        }

        // Extract Amulet / item Anoint (`Allocates <Notable>`) using UTF-8-safe prefix check
        if clean_mod
            .get(..10)
            .map(|p| p.eq_ignore_ascii_case("allocates "))
            .unwrap_or(false)
        {
            let notable = clean_mod[10..].trim();
            if !notable.is_empty() {
                anoint = Some(notable.to_string());
            }
        }

        key_mods.push(clean_mod.to_string());

        if is_enchant {
            implicit_raw_lines.push(ensure_mod_suffix(clean_mod, "(enchant)"));
        } else if is_rune {
            implicit_raw_lines.push(ensure_mod_suffix(clean_mod, "(rune)"));
        } else if in_implicit_slot || has_implicit_suffix {
            implicit_raw_lines.push(ensure_mod_suffix(clean_mod, "(implicit)"));
        } else if is_crafted {
            explicit_raw_lines.push(ensure_mod_suffix(clean_mod, "(crafted)"));
        } else if is_fractured {
            explicit_raw_lines.push(ensure_mod_suffix(clean_mod, "(fractured)"));
        } else if is_desecrated {
            explicit_raw_lines.push(ensure_mod_suffix(clean_mod, "(desecrated)"));
        } else {
            explicit_raw_lines.push(clean_mod.to_string());
        }
    }

    if base_name.is_empty() {
        base_name = title.clone();
    }

    let item_type = infer_item_type(slot_name, &base_name, explicit_item_class.as_deref());

    // Assemble clean Ctrl+C / PoB2-compatible raw item text for Compare / Trade2 Shop
    let mut raw_sections: Vec<String> = Vec::new();
    let mut header_block = Vec::new();
    if let Some(ref cls) = explicit_item_class {
        header_block.push(format!("Item Class: {cls}"));
    }
    if !rarity.is_empty() {
        header_block.push(format!("Rarity: {rarity}"));
    }
    if !title.is_empty() {
        header_block.push(title.clone());
    }
    if !base_name.is_empty() && base_name != title {
        header_block.push(base_name.clone());
    }
    if !header_block.is_empty() {
        raw_sections.push(header_block.join("\n"));
    }
    if !meta_raw_lines.is_empty() {
        raw_sections.push(meta_raw_lines.join("\n"));
    }
    if !implicit_raw_lines.is_empty() {
        raw_sections.push(implicit_raw_lines.join("\n"));
    }
    if !explicit_raw_lines.is_empty() {
        raw_sections.push(explicit_raw_lines.join("\n"));
    }
    if !footer_raw_lines.is_empty() {
        raw_sections.push(footer_raw_lines.join("\n"));
    }
    let clean_raw = raw_sections.join("\n--------\n");

    PobTargetItemSummary {
        slot_name: slot_name.to_string(),
        title,
        base_name,
        rarity,
        item_type,
        anoint,
        runes,
        key_mods,
        raw: clean_raw,
    }
}

fn slot_sort_order(slot_name: &str) -> (u32, String) {
    let rank = match slot_name {
        "Weapon 1" => 1,
        "Weapon 2" => 2,
        "Weapon 1 Swap" => 3,
        "Weapon 2 Swap" => 4,
        "Helmet" => 10,
        "Body Armour" => 11,
        "Gloves" => 12,
        "Boots" => 13,
        "Amulet" => 14,
        "Ring 1" => 15,
        "Ring 2" => 16,
        "Ring 3" => 17,
        "Belt" => 18,
        "Flask 1" => 20,
        "Flask 2" => 21,
        "Charm 1" => 30,
        "Charm 2" => 31,
        "Charm 3" => 32,
        "Charm 4" => 33,
        "Charm 5" => 34,
        "Charm 6" => 35,
        "Arm 1" => 40,
        "Arm 2" => 41,
        "Leg 1" => 42,
        "Leg 2" => 43,
        "Prospero's Coin 1" => 44,
        "Prospero's Coin 2" => 45,
        _ => 100,
    };
    (rank, slot_name.to_string())
}

fn extract_tree_jewel_node_id(slot_name: &str) -> Option<String> {
    let trimmed = slot_name.trim();
    let rest = trimmed.to_ascii_lowercase();
    let rest = rest.strip_prefix("jewel ")?;
    let digits = rest.trim();
    if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
        Some(digits.to_string())
    } else {
        None
    }
}

struct ParsedTargetBundle {
    level: i32,
    class_name: String,
    ascend_class_name: String,
    tree_version: String,
    spec_title: String,
    nodes: Vec<String>,
    passive_weapon_sets: BTreeMap<String, u32>,
    attribute_overrides: BTreeMap<String, String>,
    variant_overrides: BTreeMap<String, u64>,
    active_spec_index: u32,
    specs: Vec<PobTargetSpecStage>,
    skills: Vec<PobImportedSkillGroup>,
    active_skill_set_id: String,
    skill_sets: Vec<PobTargetSkillSetStage>,
    active_item_set_id: String,
    item_sets: Vec<PobTargetItemSetStage>,
    target_items: Vec<PobTargetItemSummary>,
    target_anoint: Option<String>,
    target_jewels: BTreeMap<String, PobTargetItemSummary>,
    all_jewels_by_item_id: BTreeMap<String, PobTargetItemSummary>,
    item_count: usize,
    notes: String,
}

fn extract_target_bundle_from_pob_xml(xml_text: &str) -> Result<ParsedTargetBundle, String> {
    let mut reader = Reader::from_str(xml_text);
    reader.config_mut().trim_text(false);

    struct RawSkill {
        label: String,
        enabled: bool,
        include_in_full_dps: bool,
        weapon_set: u32,
        gems: Vec<PobImportedGem>,
    }
    struct RawSkillSet {
        id: String,
        title: String,
        skills: Vec<RawSkill>,
    }
    struct RawItem {
        raw_text: String,
        xml_variants: Vec<u32>,
    }
    struct RawItemSet {
        id: String,
        title: String,
        slots: Vec<(String, u32)>,
    }

    let mut root_seen = false;
    let mut level: i32 = 0;
    let mut class_name = String::new();
    let mut ascend_class_name = String::new();
    let mut main_socket_group: usize = 1;

    // Tree / Specs
    let mut in_tree = false;
    let mut in_spec = false;
    let mut in_sockets = false;
    let mut in_attr_override = false;
    let mut active_spec_1based: usize = 1;
    let mut specs: Vec<PobTargetSpecStage> = Vec::new();
    let mut specs_has_url: Vec<bool> = Vec::new();
    let mut specs_explicit_class_asc: Vec<(bool, bool)> = Vec::new();

    // Skills / SkillSets
    let mut in_skills = false;
    let mut active_skill_set_id = String::from("1");
    let mut current_skill_set_idx: Option<usize> = None;
    let mut raw_skill_sets: Vec<RawSkillSet> = Vec::new();
    let mut direct_skills: Vec<RawSkill> = Vec::new();
    let mut cur_skill: Option<RawSkill> = None;

    // Items / ItemSets
    let mut in_items = false;
    let mut active_item_set_id = String::from("1");
    let mut items_by_id: BTreeMap<u32, RawItem> = BTreeMap::new();
    let mut cur_item: Option<(u32, Vec<u32>, String)> = None;
    let mut raw_item_sets: Vec<RawItemSet> = Vec::new();
    let mut current_item_set_idx: Option<usize> = None;
    let mut direct_item_slots: Vec<(String, u32)> = Vec::new();

    // Notes
    let mut in_notes = false;
    let mut notes_buf = String::new();

    let mut buf = Vec::new();

    let push_cur_skill = |cur_skill: &mut Option<RawSkill>,
                          current_skill_set_idx: Option<usize>,
                          raw_skill_sets: &mut Vec<RawSkillSet>,
                          direct_skills: &mut Vec<RawSkill>| {
        if let Some(sk) = cur_skill.take() {
            if let Some(idx) = current_skill_set_idx {
                if let Some(ss) = raw_skill_sets.get_mut(idx) {
                    ss.skills.push(sk);
                }
            } else {
                direct_skills.push(sk);
            }
        }
    };

    let parse_spec = |e: &BytesStart<'_>, next_index: u32| -> (PobTargetSpecStage, (bool, bool)) {
        let mut title = String::new();
        let mut tree_version = String::new();
        let mut nodes_str = String::new();
        let mut class_id: Option<u32> = None;
        let mut ascend_class_id: Option<u32> = None;
        let mut class_internal_id: Option<u32> = None;
        let mut ascendancy_internal_id: Option<String> = None;
        for attr in e.attributes().flatten() {
            let k = attr.key.as_ref();
            let v = attr.unescape_value().unwrap_or_default();
            let vt = v.trim();
            match k {
                b"title" => title = vt.to_string(),
                b"treeVersion" => tree_version = vt.to_string(),
                b"nodes" => nodes_str = v.into_owned(),
                b"classId" => class_id = vt.parse::<u32>().ok(),
                b"ascendClassId" => ascend_class_id = vt.parse::<u32>().ok(),
                b"classInternalId" => class_internal_id = vt.parse::<u32>().ok(),
                b"ascendancyInternalId" => ascendancy_internal_id = Some(vt.to_string()),
                _ => {}
            }
        }
        let (resolved_cls, resolved_asc) = resolve_spec_class_and_ascendancy(
            &tree_version,
            class_id,
            ascend_class_id,
            class_internal_id,
            ascendancy_internal_id.as_deref(),
        );
        let has_explicit_cls = resolved_cls.is_some();
        let has_explicit_asc = resolved_asc.is_some();
        let mut seen = HashSet::new();
        let passive_node_ids: Vec<u32> = nodes_str
            .split(',')
            .map(str::trim)
            .filter(|n| !n.is_empty() && n.chars().all(|ch| ch.is_ascii_digit()))
            .filter_map(|n| n.parse::<u32>().ok())
            .filter(|n| seen.insert(*n))
            .collect();
        (
            PobTargetSpecStage {
                index: next_index,
                title,
                tree_version,
                class_name: resolved_cls.unwrap_or_default(),
                ascend_class_name: resolved_asc.unwrap_or_default(),
                passive_node_ids,
                passive_weapon_sets: BTreeMap::new(),
                attribute_overrides: BTreeMap::new(),
                variant_overrides: BTreeMap::new(),
                jewel_socket_items: BTreeMap::new(),
            },
            (has_explicit_cls, has_explicit_asc),
        )
    };

    let apply_build_attrs = |e: &BytesStart<'_>,
                             level: &mut i32,
                             class_name: &mut String,
                             ascend_class_name: &mut String,
                             main_socket_group: &mut usize| {
        for attr in e.attributes().flatten() {
            let k = attr.key.as_ref();
            let v = attr.unescape_value().unwrap_or_default();
            let vt = v.trim();
            match k {
                b"level" => *level = vt.parse::<i32>().unwrap_or(0),
                b"className" => *class_name = vt.to_string(),
                b"ascendClassName" => *ascend_class_name = vt.to_string(),
                b"mainSocketGroup" => {
                    if let Ok(n) = vt.parse::<usize>() {
                        if n >= 1 {
                            *main_socket_group = n;
                        }
                    }
                }
                _ => {}
            }
        }
    };

    let apply_weapon_set_attrs = |e: &BytesStart<'_>, ws_num: u32, cur_spec: &mut PobTargetSpecStage| {
        for attr in e.attributes().flatten() {
            if attr.key.as_ref() == b"nodes" {
                let v = attr.unescape_value().unwrap_or_default();
                for nid in v
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
                {
                    cur_spec.passive_weapon_sets.insert(nid.to_string(), ws_num);
                    if let Ok(nid_u32) = nid.parse::<u32>() {
                        if !cur_spec.passive_node_ids.contains(&nid_u32) {
                            cur_spec.passive_node_ids.push(nid_u32);
                        }
                    }
                }
            }
        }
    };

    let apply_variant_override_attrs = |e: &BytesStart<'_>, cur_spec: &mut PobTargetSpecStage| {
        let mut node_id = String::new();
        let mut effect_id: u64 = 0;
        for attr in e.attributes().flatten() {
            let k = attr.key.as_ref();
            let v = attr.unescape_value().unwrap_or_default();
            let vt = v.trim();
            match k {
                b"nodeId" => node_id = vt.to_string(),
                b"effectId" => effect_id = vt.parse::<u64>().unwrap_or(0),
                _ => {}
            }
        }
        if !node_id.is_empty()
            && node_id.chars().all(|c| c.is_ascii_digit())
            && effect_id > 0
        {
            cur_spec.variant_overrides.insert(node_id, effect_id);
        }
    };

    let apply_attr_override_attrs = |e: &BytesStart<'_>, cur_spec: &mut PobTargetSpecStage| {
        for attr in e.attributes().flatten() {
            let k = attr.key.as_ref();
            let v = attr.unescape_value().unwrap_or_default();
            let attr_lbl = match k {
                b"strNodes" => Some("Strength"),
                b"dexNodes" => Some("Dexterity"),
                b"intNodes" => Some("Intelligence"),
                _ => None,
            };
            if let Some(lbl) = attr_lbl {
                for nid in v
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
                {
                    cur_spec
                        .attribute_overrides
                        .insert(nid.to_string(), lbl.to_string());
                }
            }
        }
    };

    let apply_other_override_attrs = |e: &BytesStart<'_>, cur_spec: &mut PobTargetSpecStage| {
        let mut node_id = String::new();
        let mut dn = String::new();
        for attr in e.attributes().flatten() {
            let k = attr.key.as_ref();
            let v = attr.unescape_value().unwrap_or_default();
            let vt = v.trim();
            match k {
                b"id" => node_id = vt.to_string(),
                b"dn" => dn = vt.to_string(),
                _ => {}
            }
        }
        if !node_id.is_empty()
            && node_id.chars().all(|c| c.is_ascii_digit())
            && !dn.is_empty()
        {
            cur_spec.attribute_overrides.insert(node_id, dn);
        }
    };

    let apply_socket_attrs = |e: &BytesStart<'_>, cur_spec: &mut PobTargetSpecStage| {
        let mut node_id = String::new();
        let mut item_id: u32 = 0;
        for attr in e.attributes().flatten() {
            let k = attr.key.as_ref();
            let v = attr.unescape_value().unwrap_or_default();
            let vt = v.trim();
            match k {
                b"nodeId" => node_id = vt.to_string(),
                b"itemId" => item_id = vt.parse::<u32>().unwrap_or(0),
                _ => {}
            }
        }
        if !node_id.is_empty()
            && node_id.chars().all(|c| c.is_ascii_digit())
            && item_id > 0
        {
            cur_spec.jewel_socket_items.insert(node_id, item_id);
        }
    };

    let parse_slot_attrs = |e: &BytesStart<'_>| -> Option<(String, u32)> {
        let mut slot_name = String::new();
        let mut item_id: u32 = 0;
        for attr in e.attributes().flatten() {
            let k = attr.key.as_ref();
            let v = attr.unescape_value().unwrap_or_default();
            let vt = v.trim();
            match k {
                b"name" => slot_name = vt.to_string(),
                b"itemId" => item_id = vt.parse::<u32>().unwrap_or(0),
                _ => {}
            }
        }
        if !slot_name.is_empty() && item_id > 0 {
            Some((slot_name, item_id))
        } else {
            None
        }
    };

    loop {
        buf.clear();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let name_bytes = e.name().as_ref().to_vec();
                if !root_seen {
                    root_seen = true;
                    if name_bytes.as_slice() != b"PathOfBuilding2" {
                        let tag = String::from_utf8_lossy(&name_bytes);
                        return Err(format!(
                            "Unsupported XML root <{tag}> — expected a Path of Building 2 (<PathOfBuilding2>) export."
                        ));
                    }
                    continue;
                }
                match name_bytes.as_slice() {
                    b"Build" => apply_build_attrs(
                        e,
                        &mut level,
                        &mut class_name,
                        &mut ascend_class_name,
                        &mut main_socket_group,
                    ),
                    b"Tree" => {
                        in_tree = true;
                        for attr in e.attributes().flatten() {
                            if attr.key.as_ref() == b"activeSpec" {
                                if let Ok(v) = attr.unescape_value() {
                                    active_spec_1based = v.trim().parse::<usize>().unwrap_or(1).max(1);
                                }
                            }
                        }
                    }
                    b"Spec" if in_tree => {
                        let idx = (specs.len() + 1) as u32;
                        let (sp, expl) = parse_spec(e, idx);
                        specs.push(sp);
                        specs_has_url.push(false);
                        specs_explicit_class_asc.push(expl);
                        in_spec = true;
                        in_attr_override = false;
                    }
                    b"URL" if in_tree && in_spec => {
                        if let Some(flag) = specs_has_url.last_mut() {
                            *flag = true;
                        }
                    }
                    b"Sockets" if in_tree && in_spec => {
                        in_sockets = true;
                    }
                    b"Socket" if in_tree && in_spec && in_sockets => {
                        if let Some(cur_spec) = specs.last_mut() {
                            apply_socket_attrs(e, cur_spec);
                        }
                    }
                    b"WeaponSet1" if in_tree && in_spec => {
                        if let Some(cur_spec) = specs.last_mut() {
                            apply_weapon_set_attrs(e, 1, cur_spec);
                        }
                    }
                    b"WeaponSet2" if in_tree && in_spec => {
                        if let Some(cur_spec) = specs.last_mut() {
                            apply_weapon_set_attrs(e, 2, cur_spec);
                        }
                    }
                    b"WeaponSet3" if in_tree && in_spec => {
                        if let Some(cur_spec) = specs.last_mut() {
                            apply_weapon_set_attrs(e, 3, cur_spec);
                        }
                    }
                    b"AttributeOverride" if in_tree && in_spec => {
                        in_attr_override = true;
                        if let Some(cur_spec) = specs.last_mut() {
                            apply_attr_override_attrs(e, cur_spec);
                        }
                    }
                    b"other" if in_tree && in_spec && in_attr_override => {
                        if let Some(cur_spec) = specs.last_mut() {
                            apply_other_override_attrs(e, cur_spec);
                        }
                    }
                    b"VariantOverride" if in_tree && in_spec => {
                        if let Some(cur_spec) = specs.last_mut() {
                            apply_variant_override_attrs(e, cur_spec);
                        }
                    }
                    b"Skills" => {
                        in_skills = true;
                        for attr in e.attributes().flatten() {
                            if attr.key.as_ref() == b"activeSkillSet" {
                                if let Ok(v) = attr.unescape_value() {
                                    let t = v.trim();
                                    if !t.is_empty() {
                                        active_skill_set_id = t.to_string();
                                    }
                                }
                            }
                        }
                    }
                    b"SkillSet" if in_skills => {
                        let mut sid = (raw_skill_sets.len() + 1).to_string();
                        let mut title = String::new();
                        for attr in e.attributes().flatten() {
                            let k = attr.key.as_ref();
                            let v = attr.unescape_value().unwrap_or_default();
                            let vt = v.trim();
                            match k {
                                b"id" if !vt.is_empty() => sid = vt.to_string(),
                                b"title" => title = vt.to_string(),
                                _ => {}
                            }
                        }
                        raw_skill_sets.push(RawSkillSet {
                            id: sid,
                            title,
                            skills: Vec::new(),
                        });
                        current_skill_set_idx = Some(raw_skill_sets.len() - 1);
                    }
                    b"Skill" if in_skills => {
                        let mut label = String::new();
                        let mut enabled = true;
                        let mut include_in_full_dps = false;
                        let mut set1 = true;
                        let mut set2 = true;
                        let mut set3 = false;
                        for attr in e.attributes().flatten() {
                            let k = attr.key.as_ref();
                            let v = attr.unescape_value().unwrap_or_default();
                            let vt = v.trim();
                            match k {
                                b"label" => label = vt.to_string(),
                                b"enabled" => enabled = vt != "false",
                                b"includeInFullDPS" => include_in_full_dps = vt == "true",
                                b"set1" => set1 = vt != "false",
                                b"set2" => set2 = vt != "false",
                                b"set3" => set3 = vt == "true",
                                _ => {}
                            }
                        }
                        let weapon_set = if set1 && !set2 && !set3 {
                            1
                        } else if !set1 && set2 && !set3 {
                            2
                        } else if !set1 && !set2 && set3 {
                            3
                        } else {
                            0
                        };
                        cur_skill = Some(RawSkill {
                            label,
                            enabled,
                            include_in_full_dps,
                            weapon_set,
                            gems: Vec::new(),
                        });
                    }
                    b"Gem" if in_skills && cur_skill.is_some() => {
                        if let Some(gm) = parse_gem_element(e) {
                            if let Some(ref mut sk) = cur_skill {
                                sk.gems.push(gm);
                            }
                        }
                    }
                    b"Items" => {
                        in_items = true;
                        for attr in e.attributes().flatten() {
                            if attr.key.as_ref() == b"activeItemSet" {
                                if let Ok(v) = attr.unescape_value() {
                                    let t = v.trim();
                                    if !t.is_empty() {
                                        active_item_set_id = t.to_string();
                                    }
                                }
                            }
                        }
                    }
                    b"Item" if in_items => {
                        let mut item_id: u32 = 0;
                        let mut variants: Vec<u32> = Vec::new();
                        for attr in e.attributes().flatten() {
                            let k = attr.key.as_ref();
                            let v = attr.unescape_value().unwrap_or_default();
                            let vt = v.trim();
                            match k {
                                b"id" => item_id = vt.parse::<u32>().unwrap_or(0),
                                b"variant"
                                | b"variantAlt"
                                | b"variantAlt2"
                                | b"variantAlt3"
                                | b"variantAlt4"
                                | b"variantAlt5" => {
                                    if let Ok(n) = vt.parse::<u32>() {
                                        if n > 0 {
                                            variants.push(n);
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                        if item_id > 0 {
                            cur_item = Some((item_id, variants, String::new()));
                        }
                    }
                    b"ItemSet" if in_items => {
                        let mut iid = (raw_item_sets.len() + 1).to_string();
                        let mut title = String::new();
                        for attr in e.attributes().flatten() {
                            let k = attr.key.as_ref();
                            let v = attr.unescape_value().unwrap_or_default();
                            let vt = v.trim();
                            match k {
                                b"id" if !vt.is_empty() => iid = vt.to_string(),
                                b"title" => title = vt.to_string(),
                                _ => {}
                            }
                        }
                        raw_item_sets.push(RawItemSet {
                            id: iid,
                            title,
                            slots: Vec::new(),
                        });
                        current_item_set_idx = Some(raw_item_sets.len() - 1);
                    }
                    b"Slot" if in_items => {
                        if let Some(pair) = parse_slot_attrs(e) {
                            if let Some(idx) = current_item_set_idx {
                                if let Some(iset) = raw_item_sets.get_mut(idx) {
                                    iset.slots.push(pair);
                                }
                            } else {
                                direct_item_slots.push(pair);
                            }
                        }
                    }
                    b"Notes" if !in_tree && !in_skills && !in_items => {
                        in_notes = true;
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(ref e)) => {
                let name_bytes = e.name().as_ref().to_vec();
                if !root_seen {
                    root_seen = true;
                    if name_bytes.as_slice() != b"PathOfBuilding2" {
                        let tag = String::from_utf8_lossy(&name_bytes);
                        return Err(format!(
                            "Unsupported XML root <{tag}> — expected a Path of Building 2 (<PathOfBuilding2>) export."
                        ));
                    }
                    continue;
                }
                match name_bytes.as_slice() {
                    b"Build" => apply_build_attrs(
                        e,
                        &mut level,
                        &mut class_name,
                        &mut ascend_class_name,
                        &mut main_socket_group,
                    ),
                    b"Spec" if in_tree => {
                        let idx = (specs.len() + 1) as u32;
                        let (sp, expl) = parse_spec(e, idx);
                        specs.push(sp);
                        specs_has_url.push(false);
                        specs_explicit_class_asc.push(expl);
                    }
                    b"URL" if in_tree && in_spec => {
                        if let Some(flag) = specs_has_url.last_mut() {
                            *flag = true;
                        }
                    }
                    b"Socket" if in_tree && in_spec && in_sockets => {
                        if let Some(cur_spec) = specs.last_mut() {
                            apply_socket_attrs(e, cur_spec);
                        }
                    }
                    b"WeaponSet1" if in_tree && in_spec => {
                        if let Some(cur_spec) = specs.last_mut() {
                            apply_weapon_set_attrs(e, 1, cur_spec);
                        }
                    }
                    b"WeaponSet2" if in_tree && in_spec => {
                        if let Some(cur_spec) = specs.last_mut() {
                            apply_weapon_set_attrs(e, 2, cur_spec);
                        }
                    }
                    b"WeaponSet3" if in_tree && in_spec => {
                        if let Some(cur_spec) = specs.last_mut() {
                            apply_weapon_set_attrs(e, 3, cur_spec);
                        }
                    }
                    b"AttributeOverride" if in_tree && in_spec => {
                        if let Some(cur_spec) = specs.last_mut() {
                            apply_attr_override_attrs(e, cur_spec);
                        }
                    }
                    b"other" if in_tree && in_spec && in_attr_override => {
                        if let Some(cur_spec) = specs.last_mut() {
                            apply_other_override_attrs(e, cur_spec);
                        }
                    }
                    b"VariantOverride" if in_tree && in_spec => {
                        if let Some(cur_spec) = specs.last_mut() {
                            apply_variant_override_attrs(e, cur_spec);
                        }
                    }
                    b"SkillSet" if in_skills => {
                        let mut sid = (raw_skill_sets.len() + 1).to_string();
                        let mut title = String::new();
                        for attr in e.attributes().flatten() {
                            let k = attr.key.as_ref();
                            let v = attr.unescape_value().unwrap_or_default();
                            let vt = v.trim();
                            match k {
                                b"id" if !vt.is_empty() => sid = vt.to_string(),
                                b"title" => title = vt.to_string(),
                                _ => {}
                            }
                        }
                        raw_skill_sets.push(RawSkillSet {
                            id: sid,
                            title,
                            skills: Vec::new(),
                        });
                    }
                    b"Gem" if in_skills && cur_skill.is_some() => {
                        if let Some(gm) = parse_gem_element(e) {
                            if let Some(ref mut sk) = cur_skill {
                                sk.gems.push(gm);
                            }
                        }
                    }
                    b"ItemSet" if in_items => {
                        let mut iid = (raw_item_sets.len() + 1).to_string();
                        let mut title = String::new();
                        for attr in e.attributes().flatten() {
                            let k = attr.key.as_ref();
                            let v = attr.unescape_value().unwrap_or_default();
                            let vt = v.trim();
                            match k {
                                b"id" if !vt.is_empty() => iid = vt.to_string(),
                                b"title" => title = vt.to_string(),
                                _ => {}
                            }
                        }
                        raw_item_sets.push(RawItemSet {
                            id: iid,
                            title,
                            slots: Vec::new(),
                        });
                    }
                    b"Slot" if in_items => {
                        if let Some(pair) = parse_slot_attrs(e) {
                            if let Some(idx) = current_item_set_idx {
                                if let Some(iset) = raw_item_sets.get_mut(idx) {
                                    iset.slots.push(pair);
                                }
                            } else {
                                direct_item_slots.push(pair);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(ref e)) => {
                if let Some((_, _, ref mut text_buf)) = cur_item {
                    if let Ok(t) = e.unescape() {
                        text_buf.push_str(&t);
                    }
                } else if in_notes && notes_buf.len() < MAX_NOTES_BYTES * 2 {
                    if let Ok(t) = e.unescape() {
                        notes_buf.push_str(&t);
                    }
                }
            }
            Ok(Event::CData(ref e)) => {
                if let Some((_, _, ref mut text_buf)) = cur_item {
                    text_buf.push_str(&String::from_utf8_lossy(e.as_ref()));
                } else if in_notes && notes_buf.len() < MAX_NOTES_BYTES * 2 {
                    notes_buf.push_str(&String::from_utf8_lossy(e.as_ref()));
                }
            }
            Ok(Event::End(ref e)) => match e.name().as_ref() {
                b"Tree" => {
                    in_tree = false;
                    in_spec = false;
                    in_sockets = false;
                    in_attr_override = false;
                }
                b"Spec" => {
                    in_spec = false;
                    in_sockets = false;
                    in_attr_override = false;
                }
                b"Sockets" => in_sockets = false,
                b"AttributeOverride" => in_attr_override = false,
                b"Skill" if in_skills => {
                    push_cur_skill(
                        &mut cur_skill,
                        current_skill_set_idx,
                        &mut raw_skill_sets,
                        &mut direct_skills,
                    );
                }
                b"SkillSet" if in_skills => {
                    push_cur_skill(
                        &mut cur_skill,
                        current_skill_set_idx,
                        &mut raw_skill_sets,
                        &mut direct_skills,
                    );
                    current_skill_set_idx = None;
                }
                b"Skills" => {
                    push_cur_skill(
                        &mut cur_skill,
                        current_skill_set_idx,
                        &mut raw_skill_sets,
                        &mut direct_skills,
                    );
                    current_skill_set_idx = None;
                    in_skills = false;
                }
                b"Item" if in_items => {
                    if let Some((item_id, xml_variants, raw_text)) = cur_item.take() {
                        items_by_id.insert(
                            item_id,
                            RawItem {
                                raw_text,
                                xml_variants,
                            },
                        );
                    }
                }
                b"ItemSet" if in_items => {
                    current_item_set_idx = None;
                }
                b"Items" => {
                    cur_item = None;
                    current_item_set_idx = None;
                    in_items = false;
                }
                b"Notes" if !in_tree && !in_skills && !in_items => {
                    in_notes = false;
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("Failed to parse PoB2 XML: {e}")),
            _ => {}
        }
    }

    if !root_seen {
        return Err("Empty or invalid PoB2 XML document.".to_string());
    }

    // Fill fallback titles and inherit <Build> class/ascendancy only for specs that omitted them
    let multi_specs = specs.len() > 1;
    for (i, sp) in specs.iter_mut().enumerate() {
        let (expl_cls, expl_asc) = specs_explicit_class_asc
            .get(i)
            .copied()
            .unwrap_or((false, false));
        if !expl_cls && sp.class_name.is_empty() {
            sp.class_name = class_name.clone();
        }
        if !expl_asc && sp.ascend_class_name.is_empty() {
            sp.ascend_class_name = ascend_class_name.clone();
        }
        if sp.title.is_empty() {
            sp.title = if multi_specs {
                format!("Tree {}", sp.index)
            } else {
                "Default".to_string()
            };
        }
    }

    // Resolve active spec (never override activeSpecIndex when the chosen spec carries a <URL> child!)
    let req_pos = active_spec_1based.saturating_sub(1);
    let chosen_spec_pos = specs
        .get(req_pos)
        .filter(|sp| {
            !sp.passive_node_ids.is_empty()
                || specs_has_url.get(req_pos).copied().unwrap_or(false)
        })
        .map(|_| req_pos)
        .or_else(|| {
            specs
                .iter()
                .enumerate()
                .max_by_key(|(i, sp)| {
                    (
                        sp.passive_node_ids.len(),
                        usize::from(specs_has_url.get(*i).copied().unwrap_or(false)),
                    )
                })
                .map(|(i, _)| i)
        });
    let (
        active_spec_index,
        spec_title,
        tree_version,
        nodes,
        passive_weapon_sets,
        attribute_overrides,
        variant_overrides,
        active_spec_sockets,
    ) = if let Some(pos) = chosen_spec_pos {
        let sp = &specs[pos];
        if !sp.class_name.is_empty() && class_name.is_empty() {
            class_name = sp.class_name.clone();
        }
        let expl_asc = specs_explicit_class_asc
            .get(pos)
            .map(|x| x.1)
            .unwrap_or(false);
        if expl_asc {
            ascend_class_name = sp.ascend_class_name.clone();
        }
        (
            sp.index,
            sp.title.clone(),
            sp.tree_version.clone(),
            sp.passive_node_ids.iter().map(|n| n.to_string()).collect(),
            sp.passive_weapon_sets.clone(),
            sp.attribute_overrides.clone(),
            sp.variant_overrides.clone(),
            sp.jewel_socket_items.clone(),
        )
    } else {
        (
            0,
            String::new(),
            String::new(),
            Vec::new(),
            BTreeMap::new(),
            BTreeMap::new(),
            BTreeMap::new(),
            BTreeMap::new(),
        )
    };

    // Convert raw skill groups to PobImportedSkillGroup list
    let finalize_skills = |raw_list: Vec<RawSkill>| -> Vec<PobImportedSkillGroup> {
        let mut out = Vec::new();
        for (raw_i, sk) in raw_list.into_iter().enumerate() {
            if sk.gems.is_empty() {
                continue;
            }
            if sk.gems.len() == 1 && is_trivial_default_attack_name(&sk.gems[0].name) {
                continue;
            }
            out.push(PobImportedSkillGroup {
                index: (out.len() + 1) as u32,
                label: sk.label,
                enabled: sk.enabled,
                is_main: (raw_i + 1) == main_socket_group,
                is_boss: false,
                include_in_full_dps: sk.include_in_full_dps,
                weapon_set: sk.weapon_set,
                gems: sk.gems,
            });
        }
        out
    };

    let mut skill_sets: Vec<PobTargetSkillSetStage> = Vec::new();
    if !raw_skill_sets.is_empty() {
        let multi = raw_skill_sets.len() > 1;
        for ss in raw_skill_sets {
            let title = if !ss.title.is_empty() {
                ss.title
            } else if multi {
                format!("Skill Set {}", ss.id)
            } else {
                "Default".to_string()
            };
            skill_sets.push(PobTargetSkillSetStage {
                id: ss.id,
                title,
                skills: finalize_skills(ss.skills),
            });
        }
    } else if !direct_skills.is_empty() {
        skill_sets.push(PobTargetSkillSetStage {
            id: "1".to_string(),
            title: "Default".to_string(),
            skills: finalize_skills(direct_skills),
        });
    }

    let chosen_skill_set = skill_sets
        .iter()
        .find(|ss| ss.id == active_skill_set_id)
        .or_else(|| skill_sets.first());
    let (resolved_skill_set_id, active_skills) = match chosen_skill_set {
        Some(ss) => (ss.id.clone(), ss.skills.clone()),
        None => (String::new(), Vec::new()),
    };

    // Convert raw item sets -> PobTargetItemSetStage + capture any ItemSet tree jewel slots
    if raw_item_sets.is_empty() && !direct_item_slots.is_empty() {
        raw_item_sets.push(RawItemSet {
            id: "1".to_string(),
            title: "Default".to_string(),
            slots: direct_item_slots,
        });
    }

    let mut item_sets: Vec<PobTargetItemSetStage> = Vec::new();
    let mut item_set_jewels_by_set: BTreeMap<String, BTreeMap<String, PobTargetItemSummary>> =
        BTreeMap::new();
    let multi_items = raw_item_sets.len() > 1;

    for raw_set in raw_item_sets {
        let mut seen_slots: BTreeMap<String, PobTargetItemSummary> = BTreeMap::new();
        let mut set_jewels: BTreeMap<String, PobTargetItemSummary> = BTreeMap::new();
        for (slot_name, item_id) in raw_set.slots {
            let Some(raw_item) = items_by_id.get(&item_id) else {
                continue;
            };
            if let Some(node_id) = extract_tree_jewel_node_id(&slot_name) {
                let mut summary = parse_pob_item_to_summary(
                    &format!("Jewel {node_id}"),
                    &raw_item.raw_text,
                    &raw_item.xml_variants,
                );
                summary.item_type = "Jewel".to_string();
                set_jewels.insert(node_id, summary);
                continue;
            }
            let summary =
                parse_pob_item_to_summary(&slot_name, &raw_item.raw_text, &raw_item.xml_variants);
            seen_slots.insert(slot_name, summary);
        }
        let mut items_vec: Vec<PobTargetItemSummary> = seen_slots.into_values().collect();
        items_vec.sort_by_key(|it| slot_sort_order(&it.slot_name));

        let set_anoint = items_vec
            .iter()
            .find(|it| it.slot_name.eq_ignore_ascii_case("Amulet"))
            .and_then(|it| it.anoint.clone())
            .or_else(|| items_vec.iter().find_map(|it| it.anoint.clone()));

        let title = if !raw_set.title.is_empty() {
            raw_set.title
        } else if multi_items {
            format!("Item Set {}", raw_set.id)
        } else {
            "Default".to_string()
        };
        if !set_jewels.is_empty() {
            item_set_jewels_by_set.insert(raw_set.id.clone(), set_jewels);
        }
        item_sets.push(PobTargetItemSetStage {
            id: raw_set.id,
            title,
            items: items_vec,
            anoint: set_anoint,
        });
    }

    let chosen_item_set = item_sets
        .iter()
        .find(|is| is.id == active_item_set_id)
        .or_else(|| item_sets.first());
    let (resolved_item_set_id, target_items, target_anoint) = match chosen_item_set {
        Some(is) => (is.id.clone(), is.items.clone(), is.anoint.clone()),
        None => (String::new(), Vec::new(), None),
    };

    // Build all_jewels_by_item_id across ALL specs + target_jewels for the active spec
    let mut all_jewels_by_item_id: BTreeMap<String, PobTargetItemSummary> = BTreeMap::new();
    for sp in &specs {
        for (node_id, &item_id) in &sp.jewel_socket_items {
            if let Some(raw_item) = items_by_id.get(&item_id) {
                let mut summary = parse_pob_item_to_summary(
                    &format!("Jewel {node_id}"),
                    &raw_item.raw_text,
                    &raw_item.xml_variants,
                );
                summary.item_type = "Jewel".to_string();
                all_jewels_by_item_id.insert(item_id.to_string(), summary);
            }
        }
    }

    let mut target_jewels: BTreeMap<String, PobTargetItemSummary> = BTreeMap::new();
    for (node_id, item_id) in &active_spec_sockets {
        if let Some(raw_item) = items_by_id.get(item_id) {
            let mut summary = parse_pob_item_to_summary(
                &format!("Jewel {node_id}"),
                &raw_item.raw_text,
                &raw_item.xml_variants,
            );
            summary.item_type = "Jewel".to_string();
            target_jewels.insert(node_id.clone(), summary);
        }
    }
    if let Some(extra_jewels) = item_set_jewels_by_set.get(&resolved_item_set_id) {
        for (node_id, summary) in extra_jewels {
            target_jewels
                .entry(node_id.clone())
                .or_insert_with(|| summary.clone());
        }
    }

    let notes = clean_pob_notes(&notes_buf);

    Ok(ParsedTargetBundle {
        level,
        class_name,
        ascend_class_name,
        tree_version,
        spec_title,
        nodes,
        passive_weapon_sets,
        attribute_overrides,
        variant_overrides,
        active_spec_index,
        specs,
        skills: active_skills,
        active_skill_set_id: resolved_skill_set_id,
        skill_sets,
        active_item_set_id: resolved_item_set_id,
        item_sets,
        target_items,
        target_anoint,
        target_jewels,
        all_jewels_by_item_id,
        item_count: items_by_id.len(),
        notes,
    })
}

/// Fast (<2ms), pure-Rust synchronous extractor for Target Build intelligence from ANY PoB2 share code
/// or raw `<PathOfBuilding2>` XML (zero Lua mutation!). Used by `.guide.json` packs with `pobShareCode`
/// and by `quick-xml-fallback` parity.
pub fn extract_target_bundle_from_share_code_sync(raw_code: &str) -> Value {
    let Some(xml_text) = decompress_share_code_to_xml(raw_code) else {
        return Value::Null;
    };
    let Ok(bundle) = extract_target_bundle_from_pob_xml(&xml_text) else {
        return Value::Null;
    };
    let specs_json: Vec<Value> = bundle.specs.iter().map(spec_stage_to_json).collect();
    let mut out = json!({
        "ok": true,
        "level": bundle.level,
        "className": bundle.class_name,
        "ascendClassName": bundle.ascend_class_name,
        "treeVersion": bundle.tree_version,
        "specTitle": bundle.spec_title,
        "nodes": bundle.nodes,
        "nodeCount": bundle.nodes.len(),
        "passiveWeaponSets": bundle.passive_weapon_sets,
        "attributeOverrides": bundle.attribute_overrides,
        "variantOverrides": bundle.variant_overrides,
        "activeSpecIndex": bundle.active_spec_index,
        "specs": specs_json,
        "skills": bundle.skills,
        "activeSkillSetId": bundle.active_skill_set_id,
        "skillSets": bundle.skill_sets,
        "activeItemSetId": bundle.active_item_set_id,
        "itemSets": bundle.item_sets,
        "targetItems": bundle.target_items,
        "targetAnoint": bundle.target_anoint,
        "targetJewels": bundle.target_jewels,
        "itemCount": bundle.item_count,
        "notes": bundle.notes,
    });
    if !bundle.all_jewels_by_item_id.is_empty() {
        if let Some(obj) = out.as_object_mut() {
            obj.insert(
                "allJewelsByItemId".to_string(),
                json!(bundle.all_jewels_by_item_id),
            );
        }
    }
    out
}

/// Synchronously extracts passive node IDs from a PoB2 share code or raw `<PathOfBuilding2>` XML.
/// Used as a safe fallback when a community `.guide.json` provides `pobShareCode` without explicit `tree.passives`.
pub fn extract_nodes_from_share_code_sync(raw_code: &str) -> Vec<String> {
    let Some(xml_text) = decompress_share_code_to_xml(raw_code) else {
        return Vec::new();
    };
    extract_target_bundle_from_pob_xml(&xml_text)
        .map(|b| b.nodes)
        .unwrap_or_default()
}

pub fn is_trivial_default_attack_name(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "crossbow shot"
            | "default attack"
            | "bow shot"
            | "staff strike"
            | "mace strike"
            | "quarterstaff strike"
            | "spear stab"
            | "spear throw"
            | "sword slash"
            | "dagger stab"
            | "grenade"
            | "unarmed strike"
    )
}

/// Synchronously extracts structured target skill groups + support gems from raw `<PathOfBuilding2>` XML.
/// Respects `<Skills activeSkillSet="...">`, `<Build mainSocketGroup="...">`, `<Skill set1/set2/set3>`,
/// and preserves gem `count`, `skillMinion`, and `skillMinionSkill`.
pub fn extract_skills_from_pob_xml(xml_text: &str) -> Vec<crate::pob_engine::PobImportedSkillGroup> {
    extract_target_bundle_from_pob_xml(xml_text)
        .map(|b| b.skills)
        .unwrap_or_default()
}

/// Synchronously extracts structured target skill groups + support gems from a PoB2 share code or XML.
/// Used for portable `.guide.json` packs with `pobShareCode` and fast read-only target diffs.
pub fn extract_skills_from_share_code_sync(
    raw_code: &str,
) -> Vec<crate::pob_engine::PobImportedSkillGroup> {
    let Some(xml_text) = decompress_share_code_to_xml(raw_code) else {
        return Vec::new();
    };
    extract_skills_from_pob_xml(&xml_text)
}

fn escape_xml_attr(val: &str) -> String {
    let mut out = String::with_capacity(val.len());
    for ch in val.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

fn rewrite_xml_open_tag_attr(
    tag_slice: &str,
    tag_name_len: usize,
    attr_name: &str,
    new_val: &str,
) -> String {
    let escaped = escape_xml_attr(new_val);
    let bytes = tag_slice.as_bytes();
    let len = bytes.len();
    if len < 2 + tag_name_len {
        return tag_slice.to_string();
    }

    // Locate closing '>' and determine whether tag is self-closing ('/>')
    let gt_pos = len - 1;
    let mut slash_pos: Option<usize> = None;
    let mut k = gt_pos;
    while k > 1 + tag_name_len {
        k -= 1;
        if bytes[k].is_ascii_whitespace() {
            continue;
        }
        if bytes[k] == b'/' {
            slash_pos = Some(k);
        }
        break;
    }
    let content_end = slash_pos.unwrap_or(gt_pos);

    // Scan existing attributes inside `<TagName ... >`
    let mut i = 1 + tag_name_len;
    while i < content_end {
        while i < content_end && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= content_end {
            break;
        }
        let name_start = i;
        while i < content_end
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'/'
            && bytes[i] != b'>'
        {
            i += 1;
        }
        let name_end = i;
        while i < content_end && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < content_end && bytes[i] == b'=' {
            i += 1;
            while i < content_end && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < content_end && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let quote = bytes[i];
                let val_quote_start = i;
                i += 1;
                while i < content_end && bytes[i] != quote {
                    i += 1;
                }
                let val_quote_end = if i < content_end { i + 1 } else { content_end };
                i = val_quote_end;
                if &tag_slice[name_start..name_end] == attr_name {
                    let mut out = String::with_capacity(tag_slice.len() + escaped.len() + 2);
                    out.push_str(&tag_slice[..val_quote_start]);
                    out.push('"');
                    out.push_str(&escaped);
                    out.push('"');
                    out.push_str(&tag_slice[val_quote_end..]);
                    return out;
                }
            } else {
                let val_start = i;
                while i < content_end && !bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                if &tag_slice[name_start..name_end] == attr_name {
                    let mut out = String::with_capacity(tag_slice.len() + escaped.len() + 2);
                    out.push_str(&tag_slice[..val_start]);
                    out.push('"');
                    out.push_str(&escaped);
                    out.push('"');
                    out.push_str(&tag_slice[i..]);
                    return out;
                }
            }
        }
    }

    // Attribute not present: insert cleanly right before '>' or '/>'
    let prefix_trimmed = tag_slice[..content_end].trim_end();
    let suffix = &tag_slice[prefix_trimmed.len()..];
    format!("{prefix_trimmed} {attr_name}=\"{escaped}\"{suffix}")
}

/// Losslessly rewrites top-level `<Tree activeSpec="N">`, `<Skills activeSkillSet="ID">`, and
/// `<Items activeItemSet="ID">` attributes in PoB2 XML (inserting any missing attribute cleanly)
/// without modifying comments, CDATA, `<Notes>`, or nested tags.
pub fn rewrite_pob_xml_active_sets(
    xml: &str,
    spec_idx: Option<u32>,
    skill_set_id: Option<&str>,
    item_set_id: Option<&str>,
) -> String {
    let spec_val = spec_idx.filter(|&n| n >= 1).map(|n| n.to_string());
    let skill_val = skill_set_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    let item_val = item_set_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);

    if spec_val.is_none() && skill_val.is_none() && item_val.is_none() {
        return xml.to_string();
    }

    let bytes = xml.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len + 64);
    let mut pos = 0usize;
    let mut depth = 0usize;

    while pos < len {
        let Some(rel_lt) = xml[pos..].find('<') else {
            out.push_str(&xml[pos..]);
            break;
        };
        let lt = pos + rel_lt;
        if lt > pos {
            out.push_str(&xml[pos..lt]);
        }

        if xml[lt..].starts_with("<!--") {
            let end = xml[lt + 4..]
                .find("-->")
                .map(|idx| lt + 4 + idx + 3)
                .unwrap_or(len);
            out.push_str(&xml[lt..end]);
            pos = end;
            continue;
        }
        if xml[lt..].starts_with("<![CDATA[") {
            let end = xml[lt + 9..]
                .find("]]>")
                .map(|idx| lt + 9 + idx + 3)
                .unwrap_or(len);
            out.push_str(&xml[lt..end]);
            pos = end;
            continue;
        }
        if xml[lt..].starts_with("<?") {
            let end = xml[lt + 2..]
                .find("?>")
                .map(|idx| lt + 2 + idx + 2)
                .unwrap_or(len);
            out.push_str(&xml[lt..end]);
            pos = end;
            continue;
        }
        if xml[lt..].starts_with("<!") {
            let end = xml[lt + 2..]
                .find('>')
                .map(|idx| lt + 2 + idx + 1)
                .unwrap_or(len);
            out.push_str(&xml[lt..end]);
            pos = end;
            continue;
        }
        if xml[lt..].starts_with("</") {
            let end = xml[lt + 2..]
                .find('>')
                .map(|idx| lt + 2 + idx + 1)
                .unwrap_or(len);
            out.push_str(&xml[lt..end]);
            depth = depth.saturating_sub(1);
            pos = end;
            continue;
        }

        let mut i = lt + 1;
        while i < len
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'/'
            && bytes[i] != b'>'
        {
            i += 1;
        }
        let tag_name = &xml[lt + 1..i];
        let valid_tag_start = tag_name
            .as_bytes()
            .first()
            .map(|&b| b.is_ascii_alphabetic() || b == b'_')
            .unwrap_or(false);
        if !valid_tag_start {
            out.push('<');
            pos = lt + 1;
            continue;
        }

        let mut in_quote: Option<u8> = None;
        while i < len {
            let b = bytes[i];
            if let Some(q) = in_quote {
                if b == q {
                    in_quote = None;
                }
            } else if b == b'"' || b == b'\'' {
                in_quote = Some(b);
            } else if b == b'>' {
                break;
            }
            i += 1;
        }
        if i >= len {
            out.push_str(&xml[lt..]);
            break;
        }
        let tag_end = i + 1;
        let tag_slice = &xml[lt..tag_end];

        let mut is_self_closing = false;
        let mut k = i;
        while k > lt + 1 + tag_name.len() {
            k -= 1;
            if bytes[k].is_ascii_whitespace() {
                continue;
            }
            if bytes[k] == b'/' {
                is_self_closing = true;
            }
            break;
        }

        let is_target_depth = depth == 1 || depth == 0;
        if is_target_depth {
            match tag_name {
                "Tree" if spec_val.is_some() => {
                    let rewritten = rewrite_xml_open_tag_attr(
                        tag_slice,
                        tag_name.len(),
                        "activeSpec",
                        spec_val.as_deref().unwrap(),
                    );
                    out.push_str(&rewritten);
                }
                "Skills" if skill_val.is_some() => {
                    let rewritten = rewrite_xml_open_tag_attr(
                        tag_slice,
                        tag_name.len(),
                        "activeSkillSet",
                        skill_val.as_deref().unwrap(),
                    );
                    out.push_str(&rewritten);
                }
                "Items" if item_val.is_some() => {
                    let rewritten = rewrite_xml_open_tag_attr(
                        tag_slice,
                        tag_name.len(),
                        "activeItemSet",
                        item_val.as_deref().unwrap(),
                    );
                    out.push_str(&rewritten);
                }
                _ => out.push_str(tag_slice),
            }
        } else {
            out.push_str(tag_slice);
        }

        if !is_self_closing {
            depth += 1;
        }
        pos = tag_end;
    }

    out
}

/// Inflates a PoB2 share code (or accepts raw XML directly), rewrites active Spec / SkillSet /
/// ItemSet attributes cleanly, and re-deflates back to a compact base64url PoB2 share code
/// (or returns rewritten XML directly when the input was XML).
pub fn rewrite_pob_code_active_sets(
    code_or_xml: &str,
    spec_idx: Option<u32>,
    skill_set_id: Option<&str>,
    item_set_id: Option<&str>,
) -> Result<String, String> {
    let trimmed = clean_input(code_or_xml);
    if trimmed.is_empty() {
        return Err("Empty PoB2 share code or XML".to_string());
    }
    let is_raw_xml = trimmed.starts_with('<');
    let xml = if is_raw_xml {
        if trimmed.len() > MAX_DECOMPRESS_BYTES {
            return Err("PoB2 XML exceeds 64 MiB safety limit".to_string());
        }
        trimmed.to_string()
    } else {
        decompress_share_code_to_xml(trimmed)
            .ok_or_else(|| "Failed to decode or inflate PoB2 share code".to_string())?
    };

    let rewritten_xml = rewrite_pob_xml_active_sets(&xml, spec_idx, skill_set_id, item_set_id);

    if is_raw_xml {
        return Ok(rewritten_xml);
    }

    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    enc.write_all(rewritten_xml.as_bytes())
        .map_err(|e| format!("Failed to compress rewritten PoB2 XML: {e}"))?;
    let compressed = enc
        .finish()
        .map_err(|e| format!("Failed to finalize compressed PoB2 XML: {e}"))?;
    Ok(URL_SAFE_NO_PAD.encode(compressed))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_share_code(xml: &str, level: Compression) -> String {
        let mut enc = ZlibEncoder::new(Vec::new(), level);
        enc.write_all(xml.as_bytes()).unwrap();
        let compressed = enc.finish().unwrap();
        URL_SAFE_NO_PAD.encode(compressed)
    }

    #[test]
    fn normalizes_all_8_supported_build_sites_and_pob2_uris() {
        let cases = [
            (
                "https://pobb.in/AbCdEf1234",
                "pobb.in",
                "https://pobb.in/AbCdEf1234/raw",
                Some("https://pobb.in/pob/AbCdEf1234"),
            ),
            (
                "https://pobb.in/pob/AbCdEf1234",
                "pobb.in",
                "https://pobb.in/AbCdEf1234/raw",
                Some("https://pobb.in/pob/AbCdEf1234"),
            ),
            (
                "https://pobb.in/u/ArcRunner/Build99",
                "pobb.in",
                "https://pobb.in/u/ArcRunner/Build99/raw",
                Some("https://pobb.in/pob/u/ArcRunner/Build99"),
            ),
            (
                "https://maxroll.gg/poe2/pob/xy1234ab",
                "maxroll.gg",
                "https://maxroll.gg/poe2/api/pob/xy1234ab",
                None,
            ),
            (
                "https://poe.ninja/poe2/pob/4f8a9c",
                "poe.ninja",
                "https://poe.ninja/poe2/pob/raw/4f8a9c",
                None,
            ),
            (
                "https://poe2.ninja/pob/4f8a9c?ref=copy",
                "poe.ninja",
                "https://poe.ninja/poe2/pob/raw/4f8a9c",
                None,
            ),
            (
                "https://pob.codes/b/GemlingMaxAS",
                "pob.codes",
                "https://api.pob.codes/GemlingMaxAS/raw",
                None,
            ),
            (
                "https://poe2db.tw/pob/1a2b3c4d",
                "poe2db.tw",
                "https://poe2db.tw/pob/1a2b3c4d/raw",
                None,
            ),
            (
                "https://pastebin.com/AbCd1234",
                "pastebin.com",
                "https://pastebin.com/raw/AbCd1234",
                None,
            ),
            (
                "https://pastebinp.com/AbCd1234",
                "pastebinp.com",
                "https://pastebinp.com/raw/AbCd1234",
                None,
            ),
            (
                "https://rentry.co/arcoverdrive",
                "rentry.co",
                "https://rentry.co/arcoverdrive/raw",
                Some("https://rentry.co/paste/arcoverdrive/raw"),
            ),
            (
                "pob2://pobbin/AbCdEf1234",
                "pobb.in",
                "https://pobb.in/AbCdEf1234/raw",
                Some("https://pobb.in/pob/AbCdEf1234"),
            ),
            (
                "pob2://Maxroll/xy1234ab",
                "maxroll.gg",
                "https://maxroll.gg/poe2/api/pob/xy1234ab",
                None,
            ),
            (
                "pob2://poeninja/4f8a9c",
                "poe.ninja",
                "https://poe.ninja/poe2/pob/raw/4f8a9c",
                None,
            ),
            (
                "pob2://pobcodes/GemlingMaxAS",
                "pob.codes",
                "https://api.pob.codes/GemlingMaxAS/raw",
                None,
            ),
            (
                "pob2://poe2db/1a2b3c4d",
                "poe2db.tw",
                "https://poe2db.tw/pob/1a2b3c4d/raw",
                None,
            ),
            (
                "pob2://pastebin/AbCd1234",
                "pastebin.com",
                "https://pastebin.com/raw/AbCd1234",
                None,
            ),
            (
                "pob2://rentry/arcoverdrive",
                "rentry.co",
                "https://rentry.co/arcoverdrive/raw",
                Some("https://rentry.co/paste/arcoverdrive/raw"),
            ),
        ];

        for (input, expected_site, expected_raw, expected_fb) in cases {
            let resolved = normalize_build_site_url(input)
                .unwrap_or_else(|| panic!("Expected URL to normalize: {input}"));
            assert_eq!(resolved.site, expected_site, "site mismatch for {input}");
            assert_eq!(
                resolved.raw_url, expected_raw,
                "raw_url mismatch for {input}"
            );
            assert_eq!(
                resolved.fallback_url.as_deref(),
                expected_fb,
                "fallback_url mismatch for {input}"
            );
        }

        // Reject arbitrary/unlisted or traversal URLs (SSRF safety!)
        assert!(normalize_build_site_url("https://evil.example.com/pob/abc").is_none());
        assert!(normalize_build_site_url("http://127.0.0.1:8765/api/state").is_none());
        assert!(normalize_build_site_url("https://pobb.in/../etc/passwd").is_none());
        assert!(normalize_build_site_url("pob2://pobbin/../../secret").is_none());
        assert!(normalize_build_site_url("https://pobb.in/pob").is_none());
    }

    #[test]
    fn detects_valid_pob_clipboard_candidates_and_ignores_noise() {
        let sample_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2>
    <Build level="92" className="Mercenary" ascendClassName="Gemling Legionnaire" />
    <Tree activeSpec="1"><Spec title="Default" nodes="100,200,300,400,500,600,700,800,900,1000,1100,1200,1300,1400,1500" /></Tree>
    <Items /><Skills />
</PathOfBuilding2>"#;

        let code_default = make_share_code(sample_xml, Compression::default());
        assert!(code_default.starts_with("eJ"), "zlib default starts with eJ: {code_default}");
        assert!(code_default.len() >= MIN_SHARE_CODE_LEN);
        assert_eq!(
            detect_pob_clipboard_candidate(&code_default),
            Some(code_default.clone())
        );

        let code_best = make_share_code(sample_xml, Compression::best());
        assert!(code_best.starts_with("eN"), "zlib best starts with eN: {code_best}");
        assert!(code_best.len() >= MIN_SHARE_CODE_LEN);
        assert_eq!(
            detect_pob_clipboard_candidate(&code_best),
            Some(code_best.clone())
        );

        // Supported URLs should also be detected
        assert_eq!(
            detect_pob_clipboard_candidate("  https://maxroll.gg/poe2/pob/abc12345  "),
            Some("https://maxroll.gg/poe2/pob/abc12345".to_string())
        );
        assert_eq!(
            detect_pob_clipboard_candidate("https://poe.ninja/poe2/pob/z9y8x7"),
            Some("https://poe.ninja/poe2/pob/z9y8x7".to_string())
        );
        assert_eq!(
            detect_pob_clipboard_candidate("pob2://pobcodes/TestBuild99"),
            Some("pob2://pobcodes/TestBuild99".to_string())
        );

        // Non-PoB zlib payload starting with eJ/eN must NOT match
        let fake_code = make_share_code(
            "{\"hello\": \"world\", \"notes\": \"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ!@#$%^&*()-_=+[]{}|;:',.<>?/~`9876543210zyxwvutsrqponmlkjihgfedcba\"}",
            Compression::best(),
        );
        assert!(fake_code.starts_with("eN"));
        assert!(fake_code.len() >= MIN_SHARE_CODE_LEN);
        assert!(detect_pob_clipboard_candidate(&fake_code).is_none());

        // PoE 2 item copy, normal URLs, and short text must NEVER match
        assert!(
            detect_pob_clipboard_candidate("Item Class: Crossbows\nRarity: Rare\nStorm Ruin\nIntricate Crossbow")
                .is_none()
        );
        assert!(detect_pob_clipboard_candidate("https://www.pathofexile.com/trade2").is_none());
        assert!(detect_pob_clipboard_candidate("eNshort").is_none());
        assert!(detect_pob_clipboard_candidate("Just some copied sentence with spaces").is_none());
    }

    #[test]
    fn detects_and_summarizes_ggg_character_json_only() {
        let valid_char = r#"{
            "character": {
                "name": "ArcRhoa",
                "class": "Gemling Legionnaire",
                "league": "Conquerors of Wraeclast",
                "level": 88,
                "equipment": [{"baseType": "Intricate Crossbow"}, {"baseType": "Corsair Coat"}],
                "passives": { "hashes": [1234, 5678, 9012] }
            }
        }"#;
        assert!(is_ggg_character_json(valid_char));
        assert_eq!(classify_pob_input(valid_char), PobInputKind::GggCharacterJson);

        let summary = summarize_ggg_character_json(valid_char).expect("summary");
        assert_eq!(summary["name"], "ArcRhoa");
        assert_eq!(summary["class"], "Gemling Legionnaire");
        assert_eq!(summary["level"], 88);
        assert_eq!(summary["equipmentCount"], 2);
        assert_eq!(summary["passiveCount"], 3);
        assert_eq!(summary["hasEquipment"], true);
        assert_eq!(summary["hasPassives"], true);

        // Character LIST response must NOT match single-character JSON
        let char_list = r#"{"characters":[{"name":"ArcRhoa","level":88}]}"#;
        assert!(!is_ggg_character_json(char_list));

        let empty_list = r#"{"characters":[]}"#;
        assert!(!is_ggg_character_json(empty_list));

        // Arbitrary JSON with non-object character must NOT match
        assert!(!is_ggg_character_json(r#"{"character": null}"#));
        assert!(!is_ggg_character_json(r#"{"character": "Bob"}"#));
        assert!(!is_ggg_character_json(r#"{"other": 123}"#));
    }

    #[test]
    fn blocks_ssrf_redirects_and_allows_8_build_sites() {
        let _ = Lazy::force(&POB_SITE_HTTP_CLIENT);

        let allowed = [
            "https://pobb.in/AbCdEf1234/raw",
            "https://www.pobb.in/AbCdEf1234/raw",
            "https://maxroll.gg/poe2/api/pob/xy1234ab",
            "https://poe.ninja/poe2/pob/raw/4f8a9c",
            "https://poe2.ninja/poe2/pob/raw/4f8a9c",
            "https://api.pob.codes/GemlingMaxAS/raw",
            "https://pob.codes/b/GemlingMaxAS",
            "https://poe2db.tw/pob/1a2b3c4d/raw",
            "https://pastebin.com/raw/AbCd1234",
            "https://pastebinp.com/raw/AbCd1234",
            "https://rentry.co/arcoverdrive/raw",
        ];
        for u in allowed {
            let parsed = reqwest::Url::parse(u).unwrap();
            assert!(is_allowed_pob_redirect_url(&parsed), "Should allow {u}");
        }

        let blocked = [
            "http://127.0.0.1:8765/api/state",
            "https://127.0.0.1/api/state",
            "http://169.254.169.254/latest/meta-data/",
            "https://169.254.169.254/latest/meta-data/",
            "https://[::1]/secret",
            "https://localhost/api/state",
            "https://10.0.0.1/internal",
            "https://192.168.1.1/router",
            "https://evil.example.com/pob/abc",
            "https://pobb.in.evil.com/abc/raw",
            "http://pobb.in/AbCdEf1234/raw",
            "https://user:pass@pobb.in/AbCdEf1234/raw",
            "https://pobb.in:8765/AbCdEf1234/raw",
        ];
        for u in blocked {
            let parsed = reqwest::Url::parse(u).unwrap();
            assert!(!is_allowed_pob_redirect_url(&parsed), "MUST block SSRF target {u}");
        }
    }

    #[test]
    fn extracts_target_skills_from_share_code_respecting_active_skill_set() {
        let sample_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2>
    <Build level="85" className="Witch" ascendClassName="Infernalist" mainSocketGroup="3" />
    <Tree activeSpec="1"><Spec title="Default" nodes="100,200,300" /></Tree>
    <Skills activeSkillSet="1">
        <SkillSet id="1">
            <Skill enabled="true" label="" set1="true" set2="true" source="Tree:13174">
                <Gem nameSpec="Demon Magus" level="19" quality="0" enabled="true" />
                <Gem nameSpec="Flame Wall" level="20" quality="0" enabled="true" />
                <Gem nameSpec="Loyalty" level="1" quality="0" enabled="true" />
                <Gem nameSpec="Meat Shield II" level="1" quality="0" enabled="true" />
            </Skill>
            <Skill enabled="true" label="" set1="true" set2="false">
                <Gem nameSpec="Crossbow Shot" level="1" quality="0" enabled="true" />
            </Skill>
            <Skill enabled="true" label="Vaal Guard (6L)" includeInFullDPS="true" set1="true" set2="true">
                <Gem nameSpec="Spectre: Vaal Guard" level="20" quality="20" enabled="true" />
                <Gem nameSpec="Multishot II" level="1" quality="0" enabled="true" />
                <Gem nameSpec="Feeding Frenzy II" level="1" quality="0" enabled="true" />
                <Gem nameSpec="Concentrated Area" level="1" quality="0" enabled="true" />
                <Gem nameSpec="Muster" level="1" quality="0" enabled="true" />
                <Gem nameSpec="Ballistics" level="1" quality="0" enabled="true" />
            </Skill>
        </SkillSet>
        <SkillSet id="2">
            <Skill enabled="true" label="Old Set">
                <Gem nameSpec="Contagion" level="10" quality="0" enabled="true" />
            </Skill>
        </SkillSet>
    </Skills>
</PathOfBuilding2>"#;

        let code = make_share_code(sample_xml, Compression::default());
        let skills = extract_skills_from_share_code_sync(&code);
        assert_eq!(skills.len(), 2, "Expected 2 real skill groups (trivial Crossbow Shot & inactive SkillSet 2 skipped): {:?}", skills);
        assert_eq!(skills[0].gems[0].name, "Demon Magus");
        assert_eq!(skills[0].gems[1].name, "Flame Wall");
        assert_eq!(skills[0].gems.len(), 4);
        assert_eq!(skills[1].label, "Vaal Guard (6L)");
        assert!(skills[1].is_main);
        assert!(skills[1].include_in_full_dps);
        assert_eq!(skills[1].gems[0].name, "Spectre: Vaal Guard");
        assert_eq!(skills[1].gems[0].quality, 20);
        assert_eq!(skills[1].gems.len(), 6);
        assert_eq!(skills[1].gems[5].name, "Ballistics");
    }

    #[test]
    fn extracts_full_target_bundle_multi_stage_items_jewels_gems_and_notes() {
        let sample_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2>
    <Build level="92" className="Witch" ascendClassName="Infernalist" mainSocketGroup="2" />
    <Tree activeSpec="2">
        <Spec title="Act 1-3 Leveling" treeVersion="1_0" nodes="101,102,103">
            <Sockets>
                <Socket nodeId="10101" itemId="10" />
            </Sockets>
        </Spec>
        <Spec title="Endgame Minions" treeVersion="1_0" nodes="201,202,203,26725">
            <WeaponSet1 nodes="202" />
            <WeaponSet2 nodes="203" />
            <AttributeOverride strNodes="201" intNodes="202" />
            <Sockets>
                <Socket nodeId="26725" itemId="11" />
                <Socket nodeId="99999" itemId="0" />
            </Sockets>
            <Notes>
                <Note nodeId="201">Per-node tree comment MUST NOT pollute build Notes</Note>
            </Notes>
        </Spec>
    </Tree>
    <Skills activeSkillSet="2">
        <SkillSet id="1" title="Leveling">
            <Skill enabled="true" label="Early Contagion" set1="true" set2="true">
                <Gem nameSpec="Contagion" level="6" quality="0" enabled="true" count="1" />
            </Skill>
        </SkillSet>
        <SkillSet id="2" title="Endgame">
            <Skill enabled="true" label="" set1="true" set2="false">
                <Gem nameSpec="Default Attack" level="1" quality="0" enabled="true" />
            </Skill>
            <Skill enabled="true" label="Vaal Guards" includeInFullDPS="true" set1="true" set2="true">
                <Gem nameSpec="Spectre: Vaal Guard" level="20" quality="20" enabled="true" count="7" skillMinion="VaalGuard" skillMinionSkill="2" />
                <Gem nameSpec="Feeding Frenzy II" level="1" quality="0" enabled="true" />
            </Skill>
        </SkillSet>
    </Skills>
    <Items activeItemSet="2">
        <Item id="1">
Rarity: RARE
Starter Amulet
Amber Amulet
Unique ID: deadbeef01
Item Level: 40
Implicits: 1
+12 to Strength
+35 to maximum Life
        </Item>
        <Item id="2">
Rarity: UNIQUE
Astramentis
Stellar Amulet
Unique ID: deadbeef02
Item Level: 84
Quality: 20
Variant: Pre 0.2
Variant: Current
Selected Variant: 2
Implicits: 2
{enchant}Allocates Warlord Leader
{tags:attribute}+7 to all Attributes
{variant:1}{tags:attribute}+120 to all Attributes
{variant:2}{tags:attribute}+98 to all Attributes
-4 Physical Damage taken from Attack Hits
Corrupted
        </Item>
        <Item id="3">
Rarity: RARE
Storm Sovereign
Bombard Crossbow
Unique ID: deadbeef03
Crafted: true
Prefix: LocalIncreasedPhysicalDamagePercent5
Item Level: 82
Quality: 20
Sockets: S S
Rune: Greater Iron Rune
Rune: Greater Iron Rune
Implicits: 2
{rune}25% increased Physical Damage
{rune}25% increased Physical Damage
{tags:damage,physical,attack}155% increased Physical Damage
{tags:gem}+5 to Level of all Projectile Skills
        </Item>
        <Item id="10">
Rarity: RARE
Leveling Eye
Ruby
Unique ID: deadbeef10
Item Level: 45
Implicits: 0
{tags:elemental,fire,resistance}+12% to Fire Resistance
        </Item>
        <Item id="11">
Rarity: RARE
Commanding Prism
Sapphire
Unique ID: deadbeef11
Item Level: 82
Implicits: 0
{tags:minion,damage}Minions deal 15% increased Damage
{tags:life}Minions have 14% increased maximum Life
        </Item>
        <ItemSet id="1" title="Budget">
            <Slot name="Amulet" itemId="1" />
        </ItemSet>
        <ItemSet id="2" title="Endgame Gear">
            <Slot name="Amulet" itemId="2" />
            <Slot name="Weapon 1" itemId="3" />
            <Slot name="Helmet" itemId="0" />
        </ItemSet>
    </Items>
    <Notes>^xFF9900Endgame Plan:
^7Swap to ^1Vaal Guards^7 once you hit 300 Spirit &amp; allocate ^x34D399Warlord Leader^7.</Notes>
</PathOfBuilding2>"#;

        let code = make_share_code(sample_xml, Compression::default());
        let bundle = extract_target_bundle_from_share_code_sync(&code);
        assert_eq!(bundle["ok"], true);
        assert_eq!(bundle["level"], 92);
        assert_eq!(bundle["className"], "Witch");
        assert_eq!(bundle["ascendClassName"], "Infernalist");

        // Multi-Spec verification
        assert_eq!(bundle["activeSpecIndex"], 2);
        assert_eq!(bundle["specTitle"], "Endgame Minions");
        assert_eq!(bundle["specs"].as_array().unwrap().len(), 2);
        assert_eq!(bundle["nodes"], json!(["201", "202", "203", "26725"]));
        assert_eq!(bundle["specs"][1]["nodes"], json!(["201", "202", "203", "26725"]));
        assert_eq!(bundle["specs"][1]["passiveNodeIds"], json!([201, 202, 203, 26725]));
        assert_eq!(bundle["passiveWeaponSets"]["202"], 1);
        assert_eq!(bundle["passiveWeaponSets"]["203"], 2);
        assert_eq!(bundle["attributeOverrides"]["201"], "Strength");
        assert_eq!(bundle["attributeOverrides"]["202"], "Intelligence");
        assert_eq!(bundle["specs"][0]["jewelSocketItems"]["10101"], 10);
        assert_eq!(bundle["specs"][1]["jewelSocketItems"]["26725"], 11);

        // Multi-SkillSet + count/skillMinion/skillMinionSkill verification
        assert_eq!(bundle["activeSkillSetId"], "2");
        assert_eq!(bundle["skillSets"].as_array().unwrap().len(), 2);
        assert_eq!(bundle["skillSets"][0]["title"], "Leveling");
        assert_eq!(bundle["skillSets"][1]["title"], "Endgame");
        let active_skills = bundle["skills"].as_array().unwrap();
        assert_eq!(active_skills.len(), 1, "Trivial Default Attack must be skipped");
        assert_eq!(active_skills[0]["isMain"], true);
        let spectre = &active_skills[0]["gems"][0];
        assert_eq!(spectre["name"], "Spectre: Vaal Guard");
        assert_eq!(spectre["count"], 7);
        assert_eq!(spectre["skillMinion"], "VaalGuard");
        assert_eq!(spectre["skillMinionSkill"], 2);

        // Multi-ItemSet + Amulet Anoint + Variant resolution + Runes + Clean raw/keyMods
        assert_eq!(bundle["activeItemSetId"], "2");
        assert_eq!(bundle["itemSets"].as_array().unwrap().len(), 2);
        assert_eq!(bundle["itemSets"][0]["title"], "Budget");
        assert_eq!(bundle["itemSets"][1]["title"], "Endgame Gear");
        assert_eq!(bundle["targetAnoint"], "Warlord Leader");
        assert_eq!(bundle["itemSets"][1]["anoint"], "Warlord Leader");

        let target_items = bundle["targetItems"].as_array().unwrap();
        assert_eq!(target_items.len(), 2, "Expected Weapon 1 + Amulet (empty Helmet itemId=0 skipped)");
        let xbow = target_items.iter().find(|it| it["slotName"] == "Weapon 1").unwrap();
        assert_eq!(xbow["title"], "Storm Sovereign");
        assert_eq!(xbow["baseName"], "Bombard Crossbow");
        assert_eq!(xbow["rarity"], "Rare");
        assert_eq!(xbow["runes"], json!(["Greater Iron Rune", "Greater Iron Rune"]));
        let xbow_mods = xbow["keyMods"].as_array().unwrap();
        assert!(xbow_mods.iter().any(|m| m == "155% increased Physical Damage"));
        assert!(xbow_mods.iter().any(|m| m == "+5 to Level of all Projectile Skills"));
        assert!(!xbow["raw"].as_str().unwrap().contains("Unique ID:"));
        assert!(!xbow["raw"].as_str().unwrap().contains("Crafted: true"));
        assert!(!xbow["raw"].as_str().unwrap().contains("{tags:"));

        let amulet = target_items.iter().find(|it| it["slotName"] == "Amulet").unwrap();
        assert_eq!(amulet["title"], "Astramentis");
        assert_eq!(amulet["anoint"], "Warlord Leader");
        let amu_mods = amulet["keyMods"].as_array().unwrap();
        assert!(amu_mods.iter().any(|m| m == "+98 to all Attributes"), "Selected Variant 2 must be kept");
        assert!(!amu_mods.iter().any(|m| m == "+120 to all Attributes"), "Non-selected Variant 1 must be stripped");
        assert!(!amulet["raw"].as_str().unwrap().contains("Selected Variant:"));
        assert!(!amulet["raw"].as_str().unwrap().contains("+120 to all Attributes"));
        assert!(amulet["raw"].as_str().unwrap().contains("Allocates Warlord Leader (enchant)"));
        assert!(amulet["raw"].as_str().unwrap().contains("Corrupted"));

        // <Sockets> Jewels verification
        let jewel = &bundle["targetJewels"]["26725"];
        assert_eq!(jewel["title"], "Commanding Prism");
        assert_eq!(jewel["itemType"], "Jewel");
        assert_eq!(jewel["slotName"], "Jewel 26725");
        assert!(jewel["keyMods"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m == "Minions deal 15% increased Damage"));
        assert!(bundle["allJewelsByItemId"]["10"].is_object());
        assert!(bundle["allJewelsByItemId"]["11"].is_object());

        // <Notes> PoB color code stripping, entity unescaping, and <Tree><Spec><Notes> isolation
        assert_eq!(
            bundle["notes"],
            "Endgame Plan:\nSwap to Vaal Guards once you hit 300 Spirit & allocate Warlord Leader."
        );
        assert!(
            !bundle["notes"]
                .as_str()
                .unwrap()
                .contains("Per-node tree comment"),
            "<Tree><Spec><Notes> must NEVER leak into top-level build Notes"
        );

        // Multi-byte UTF-8 mod line starting near byte 10 must NEVER panic in Anoint check
        let utf8_item = parse_pob_item_to_summary(
            "Amulet",
            "Rarity: Rare\nUTF8 Test\nAmber Amulet\n--------\n+10% — multi-byte em-dash at byte 7\nAllocates Overzealous (enchant)",
            &[],
        );
        assert_eq!(utf8_item.anoint.as_deref(), Some("Overzealous"));

        // Verify 32 KiB Notes cap on UTF-8 boundary
        let giant_note = format!("^x123456{}", "A".repeat(40_000));
        let cleaned_giant = clean_pob_notes(&giant_note);
        assert_eq!(cleaned_giant.len(), MAX_NOTES_BYTES);
    }

    #[test]
    fn rewrites_pob_xml_and_share_code_active_sets_cleanly() {
        let multi_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2>
    <Build level="92" className="Duelist" ascendClassName="Knight" mainSocketGroup="1" />
    <Tree activeSpec="3">
        <Spec title="Leveling" treeVersion="1_0" nodes="101,102,103" />
        <Spec title="Maps" treeVersion="1_0" nodes="201,202,203,204" />
        <Spec title="Endgame" treeVersion="1_0" nodes="301,302,303,304,305" />
    </Tree>
    <Skills sortGemsByDPS="true" activeSkillSet="3">
        <SkillSet id="1" title="Leveling">
            <Skill enabled="true" label="Early">
                <Gem nameSpec="Bloodied Blade" level="10" quality="0" enabled="true" />
            </Skill>
        </SkillSet>
        <SkillSet id="2" title="Maps">
            <Skill enabled="true" label="Mid">
                <Gem nameSpec="Charged Slash" level="16" quality="10" enabled="true" />
            </Skill>
        </SkillSet>
        <SkillSet id="3" title="Endgame">
            <Skill enabled="true" label="Late">
                <Gem nameSpec="Eviscerate" level="20" quality="20" enabled="true" />
            </Skill>
        </SkillSet>
    </Skills>
    <Items useSecondWeaponSet="false">
        <Item id="1">
Rarity: RARE
Starter Sword
Temporal Blade
Implicits: 0
+20 to Strength
        </Item>
        <Item id="2">
Rarity: RARE
Endgame Sword
Temporal Blade
Implicits: 0
+60 to Strength
        </Item>
        <ItemSet id="1" title="Budget">
            <Slot name="Weapon 1" itemId="1" />
        </ItemSet>
        <ItemSet id="2" title="Endgame">
            <Slot name="Weapon 1" itemId="2" />
        </ItemSet>
    </Items>
    <Notes>Keep &lt;Tree activeSpec="99"&gt; text untouched.</Notes>
</PathOfBuilding2>"#;

        // 1. Direct XML rewrite: update activeSpec & activeSkillSet, insert missing activeItemSet
        let rewritten_xml =
            rewrite_pob_xml_active_sets(multi_xml, Some(1), Some("2"), Some("2"));
        assert!(rewritten_xml.contains(r#"<Tree activeSpec="1">"#));
        assert!(rewritten_xml.contains(r#"<Skills sortGemsByDPS="true" activeSkillSet="2">"#));
        assert!(rewritten_xml.contains(r#"<Items useSecondWeaponSet="false" activeItemSet="2">"#));
        assert!(
            rewritten_xml.contains(r#"&lt;Tree activeSpec="99"&gt;"#),
            "Notes text must never be mutated"
        );

        let bundle_xml = extract_target_bundle_from_share_code_sync(&rewritten_xml);
        assert_eq!(bundle_xml["ok"], true);
        assert_eq!(bundle_xml["activeSpecIndex"], 1);
        assert_eq!(bundle_xml["specTitle"], "Leveling");
        assert_eq!(bundle_xml["nodes"], json!(["101", "102", "103"]));
        assert_eq!(bundle_xml["activeSkillSetId"], "2");
        assert_eq!(bundle_xml["skills"][0]["gems"][0]["name"], "Charged Slash");
        assert_eq!(bundle_xml["activeItemSetId"], "2");
        assert_eq!(bundle_xml["targetItems"][0]["title"], "Endgame Sword");

        // 2. Compressed share code roundtrip: inflate -> rewrite -> re-deflate
        let orig_code = make_share_code(multi_xml, Compression::default());
        let switched_code =
            rewrite_pob_code_active_sets(&orig_code, Some(2), Some("1"), Some("2"))
                .expect("rewrite_pob_code_active_sets should succeed");
        assert!(
            !switched_code.starts_with('<'),
            "Share code input must return a compressed base64url share code"
        );

        let bundle_code = extract_target_bundle_from_share_code_sync(&switched_code);
        assert_eq!(bundle_code["ok"], true);
        assert_eq!(bundle_code["activeSpecIndex"], 2);
        assert_eq!(bundle_code["specTitle"], "Maps");
        assert_eq!(bundle_code["nodes"], json!(["201", "202", "203", "204"]));
        assert_eq!(bundle_code["activeSkillSetId"], "1");
        assert_eq!(bundle_code["skills"][0]["gems"][0]["name"], "Bloodied Blade");
        assert_eq!(bundle_code["activeItemSetId"], "2");
        assert_eq!(bundle_code["targetItems"][0]["title"], "Endgame Sword");

        // 3. Raw XML input returns raw XML directly
        let raw_out = rewrite_pob_code_active_sets(multi_xml, Some(2), None, None)
            .expect("raw XML rewrite");
        assert!(raw_out.trim_start().starts_with("<?xml"));
        assert!(raw_out.contains(r#"<Tree activeSpec="2">"#));
        assert!(raw_out.contains(r#"activeSkillSet="3""#));
    }

    #[test]
    fn v870_xml_variant_overrides_per_spec_ascendancy_and_weapon_set_nodes() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2>
    <Build level="88" className="Duelist" ascendClassName="Master at Arms" mainSocketGroup="1" />
    <Tree activeSpec="2">
        <Spec title="Act 1" treeVersion="1_0" classInternalId="3" ascendancyInternalId="" nodes="101,102" />
        <Spec title="Master at Arms" treeVersion="1_0" classInternalId="3" ascendancyInternalId="Duelist1" nodes="30726,57008">
            <Overrides>
                <VariantOverride nodeId="30726" effectId="19496" />
                <VariantOverride nodeId="57008" effectId="60964" />
            </Overrides>
            <WeaponSet1 nodes="9001,9002" />
            <WeaponSet2 nodes="9003" />
        </Spec>
        <Spec title="Knight Respec" treeVersion="1_0" classId="3" ascendClassId="2" nodes="201,202" />
    </Tree>
</PathOfBuilding2>"#;

        let bundle = extract_target_bundle_from_pob_xml(xml).expect("parse v870 xml");
        assert_eq!(bundle.specs.len(), 3);
        assert_eq!(bundle.specs[0].class_name, "Duelist");
        assert_eq!(bundle.specs[0].ascend_class_name, "");
        assert_eq!(bundle.specs[1].class_name, "Duelist");
        assert_eq!(bundle.specs[1].ascend_class_name, "Master at Arms");
        assert_eq!(bundle.specs[2].class_name, "Duelist");
        assert_eq!(bundle.specs[2].ascend_class_name, "Knight");

        // Variant overrides parsed on both active spec and bundle
        assert_eq!(bundle.specs[1].variant_overrides.get("30726"), Some(&19496));
        assert_eq!(bundle.specs[1].variant_overrides.get("57008"), Some(&60964));
        assert_eq!(bundle.variant_overrides.get("30726"), Some(&19496));
        assert_eq!(bundle.variant_overrides.get("57008"), Some(&60964));

        // WeaponSet1/2 nodes automatically added to passive_node_ids AND passive_weapon_sets
        for ws_nid in [9001u32, 9002u32, 9003u32] {
            assert!(
                bundle.specs[1].passive_node_ids.contains(&ws_nid),
                "WeaponSet node {ws_nid} must be inserted into passive_node_ids"
            );
            assert!(
                bundle.nodes.contains(&ws_nid.to_string()),
                "WeaponSet node {ws_nid} must appear in bundle.nodes"
            );
        }
        assert_eq!(bundle.passive_weapon_sets.get("9001"), Some(&1));
        assert_eq!(bundle.passive_weapon_sets.get("9003"), Some(&2));

        let synced = extract_target_bundle_from_share_code_sync(xml);
        assert_eq!(synced["variantOverrides"]["30726"], json!(19496));
        assert_eq!(synced["specs"][0]["ascendClassName"], json!(""));
        assert_eq!(synced["specs"][1]["ascendClassName"], json!("Master at Arms"));
        assert_eq!(synced["specs"][2]["ascendClassName"], json!("Knight"));
    }
}
