use crate::pob_engine::PobImportRequest;
use crate::state::AppRuntime;
use base64::engine::general_purpose::{STANDARD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use chrono::Utc;
use flate2::read::{DeflateDecoder, ZlibDecoder};
use once_cell::sync::Lazy;
use quick_xml::events::Event;
use quick_xml::Reader;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::io::Read;
use std::time::Duration;

const MAX_DECOMPRESS_BYTES: usize = 64 * 1024 * 1024;
const MAX_FETCH_BYTES: usize = 4 * 1024 * 1024;
const MAX_CLIPBOARD_CANDIDATE_BYTES: usize = 512 * 1024;
const CLIPBOARD_PEEK_BYTES: usize = 4096;
const MIN_SHARE_CODE_LEN: usize = 80;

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
        .header("User-Agent", "Omen-PoE2-Companion/7.0")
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
                // Include Weapon Set I / II specialisation passives (`specialisations.set1` / `set2`)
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
                                    if ws == 1 || ws == 2 {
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
                            if matches!(nm, "Strength" | "Dexterity" | "Intelligence") {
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
                let cls = ch.get("class").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let lvl = ch.get("level").and_then(|v| v.as_i64()).unwrap_or(0);
                let char_name = ch.get("name").and_then(|v| v.as_str()).unwrap_or("Target Character");
                return json!({
                    "ok": true,
                    "engine": "target-character-json",
                    "importedAt": Utc::now().to_rfc3339(),
                    "level": lvl,
                    "className": cls,
                    "ascendClassName": cls,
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
                    "pobCalc": sheet,
                    "importMs": imp.import_ms,
                });
                if let (Some((site_name, site_url)), Some(obj)) = (fetched_site, out.as_object_mut())
                {
                    obj.insert("sourceSite".to_string(), Value::String(site_name));
                    obj.insert("sourceUrl".to_string(), Value::String(site_url));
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
                    "passiveWeaponSets": insp.passive_weapon_sets,
                    "skills": insp.skills,
                    "itemCount": insp.item_count,
                    "inspectMs": insp.inspect_ms,
                });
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
    let mut reader = Reader::from_str(&xml_text);
    reader.config_mut().trim_text(true);

    struct ParsedXmlSpec {
        title: String,
        tree_version: String,
        nodes: Vec<String>,
        weapon_sets: Map<String, Value>,
        attr_overrides: Map<String, Value>,
    }

    let mut root_seen = false;
    let mut level: i32 = 0;
    let mut class_name = String::new();
    let mut ascend_class_name = String::new();
    let mut active_spec_1based: usize = 1;
    let mut specs: Vec<ParsedXmlSpec> = Vec::new();
    let mut item_count: usize = 0;
    let mut in_tree = false;
    let mut in_spec = false;
    let mut in_items = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                if !root_seen {
                    root_seen = true;
                    if tag != "PathOfBuilding2" {
                        return json!({
                            "ok": false,
                            "error": format!("Unsupported XML root <{}> — expected a Path of Building 2 (<PathOfBuilding2>) export.", tag)
                        });
                    }
                }
                match tag.as_str() {
                    "Build" => {
                        for attr in e.attributes().flatten() {
                            let k = String::from_utf8_lossy(attr.key.as_ref());
                            let v = attr.unescape_value().unwrap_or_default();
                            match k.as_ref() {
                                "level" => level = v.parse::<i32>().unwrap_or(0),
                                "className" => class_name = v.into_owned(),
                                "ascendClassName" => ascend_class_name = v.into_owned(),
                                _ => {}
                            }
                        }
                    }
                    "Tree" => {
                        in_tree = true;
                        for attr in e.attributes().flatten() {
                            if attr.key.as_ref() == b"activeSpec" {
                                if let Ok(v) = attr.unescape_value() {
                                    active_spec_1based = v.parse::<usize>().unwrap_or(1).max(1);
                                }
                            }
                        }
                    }
                    "Spec" if in_tree => {
                        let mut title = String::new();
                        let mut tree_version = String::new();
                        let mut nodes_str = String::new();
                        for attr in e.attributes().flatten() {
                            let k = String::from_utf8_lossy(attr.key.as_ref());
                            let v = attr.unescape_value().unwrap_or_default();
                            if k == "title" {
                                title = v.into_owned();
                            } else if k == "treeVersion" {
                                tree_version = v.into_owned();
                            } else if k == "nodes" {
                                nodes_str = v.into_owned();
                            }
                        }
                        let mut seen = HashSet::new();
                        let nodes: Vec<String> = nodes_str
                            .split(',')
                            .map(|n| n.trim())
                            .filter(|n| !n.is_empty() && n.chars().all(|ch| ch.is_ascii_digit()))
                            .filter(|n| seen.insert(n.to_string()))
                            .map(|n| n.to_string())
                            .collect();
                        specs.push(ParsedXmlSpec {
                            title,
                            tree_version,
                            nodes,
                            weapon_sets: Map::new(),
                            attr_overrides: Map::new(),
                        });
                        in_spec = true;
                    }
                    "WeaponSet1" | "WeaponSet2" if in_tree && in_spec => {
                        let ws_num: u64 = if tag == "WeaponSet1" { 1 } else { 2 };
                        if let Some(cur_spec) = specs.last_mut() {
                            for attr in e.attributes().flatten() {
                                if attr.key.as_ref() == b"nodes" {
                                    let v = attr.unescape_value().unwrap_or_default();
                                    for nid in v.split(',').map(|s| s.trim()).filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())) {
                                        cur_spec.weapon_sets.insert(nid.to_string(), json!(ws_num));
                                    }
                                }
                            }
                        }
                    }
                    "AttributeOverride" if in_tree && in_spec => {
                        if let Some(cur_spec) = specs.last_mut() {
                            for attr in e.attributes().flatten() {
                                let k = String::from_utf8_lossy(attr.key.as_ref());
                                let v = attr.unescape_value().unwrap_or_default();
                                let attr_lbl = match k.as_ref() {
                                    "strNodes" => Some("Strength"),
                                    "dexNodes" => Some("Dexterity"),
                                    "intNodes" => Some("Intelligence"),
                                    _ => None,
                                };
                                if let Some(lbl) = attr_lbl {
                                    for nid in v.split(',').map(|s| s.trim()).filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())) {
                                        cur_spec.attr_overrides.insert(nid.to_string(), Value::String(lbl.to_string()));
                                    }
                                }
                            }
                        }
                    }
                    "Items" => {
                        in_items = true;
                    }
                    "Item" if in_items => {
                        item_count += 1;
                    }
                    _ => {}
                }
            }
            Ok(Event::End(ref e)) => match e.name().as_ref() {
                b"Tree" => {
                    in_tree = false;
                    in_spec = false;
                }
                b"Spec" => in_spec = false,
                b"Items" => in_items = false,
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => {
                return json!({
                    "ok": false,
                    "error": format!("Failed to parse PoB2 XML: {}", e)
                });
            }
            _ => {}
        }
    }

    let chosen = specs
        .get(active_spec_1based.saturating_sub(1))
        .filter(|sp| !sp.nodes.is_empty())
        .or_else(|| specs.iter().max_by_key(|sp| sp.nodes.len()));

    let chosen_spec = match chosen {
        Some(sp) if !sp.nodes.is_empty() => sp,
        _ => {
            return json!({
                "ok": false,
                "error": "PoB2 code decoded cleanly, but no allocated passive nodes were found in <Tree><Spec nodes='...'>."
            });
        }
    };
    let spec_title = chosen_spec.title.clone();
    let spec_nodes = chosen_spec.nodes.clone();

    let name_map = rt.get_node_names();
    let mut resolved_names = Map::new();
    for nk in &spec_nodes {
        if let Some(nm) = name_map.get(nk) {
            resolved_names.insert(nk.clone(), Value::String(nm.clone()));
        }
    }

    let fallback_skills = extract_skills_from_pob_xml(&xml_text);
    let mut out = json!({
        "ok": true,
        "engine": "quick-xml-fallback",
        "importedAt": Utc::now().to_rfc3339(),
        "level": level,
        "className": class_name,
        "ascendClassName": ascend_class_name,
        "treeVersion": chosen_spec.tree_version,
        "specTitle": spec_title,
        "nodeCount": spec_nodes.len(),
        "nodes": spec_nodes,
        "nodeNames": Value::Object(resolved_names),
        "passiveWeaponSets": Value::Object(chosen_spec.weapon_sets.clone()),
        "attributeOverrides": Value::Object(chosen_spec.attr_overrides.clone()),
        "skills": fallback_skills,
        "itemCount": item_count
    });
    if let (Some((site_name, site_url)), Some(obj)) = (fetched_site, out.as_object_mut()) {
        obj.insert("sourceSite".to_string(), Value::String(site_name));
        obj.insert("sourceUrl".to_string(), Value::String(site_url));
    }
    out
}

/// Synchronously extracts passive node IDs from a PoB2 share code or raw `<PathOfBuilding2>` XML.
/// Used as a safe fallback when a community `.guide.json` provides `pobShareCode` without explicit `tree.passives`.
pub fn extract_nodes_from_share_code_sync(raw_code: &str) -> Vec<String> {
    let s = clean_input(raw_code);
    if s.is_empty() {
        return Vec::new();
    }
    let xml_text = if s.starts_with('<') {
        if s.len() > MAX_DECOMPRESS_BYTES {
            return Vec::new();
        }
        s.to_string()
    } else {
        let compact: String = s.chars().filter(|c| !c.is_whitespace()).collect();
        let Ok(raw_bytes) = decode_base64_flex(&compact) else {
            return Vec::new();
        };
        if raw_bytes.len() < 4 {
            return Vec::new();
        }
        match bounded_decompress_to_string(ZlibDecoder::new(&raw_bytes[..])) {
            Ok(out) if !out.is_empty() => out,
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
                    _ => return Vec::new(),
                }
            }
        }
    };

    let mut reader = Reader::from_str(&xml_text);
    reader.config_mut().trim_text(true);
    let mut root_seen = false;
    let mut in_tree = false;
    let mut active_spec_1based: usize = 1;
    let mut specs: Vec<Vec<String>> = Vec::new();
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                let name = e.name();
                if !root_seen {
                    root_seen = true;
                    if name.as_ref() != b"PathOfBuilding2" {
                        return Vec::new();
                    }
                    continue;
                }
                match name.as_ref() {
                    b"Tree" => {
                        in_tree = true;
                        for attr in e.attributes().flatten() {
                            if attr.key.as_ref() == b"activeSpec" {
                                if let Ok(v) = attr.unescape_value() {
                                    if let Ok(n) = v.trim().parse::<usize>() {
                                        if n >= 1 {
                                            active_spec_1based = n;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    b"Spec" if in_tree => {
                        let mut nodes: Vec<String> = Vec::new();
                        for attr in e.attributes().flatten() {
                            if attr.key.as_ref() == b"nodes" {
                                if let Ok(v) = attr.unescape_value() {
                                    for tok in v.split(',') {
                                        let t = tok.trim();
                                        if !t.is_empty() && t.chars().all(|c| c.is_ascii_digit()) {
                                            nodes.push(t.to_string());
                                        }
                                    }
                                }
                            }
                        }
                        if !nodes.is_empty() {
                            specs.push(nodes);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::End(ref e)) if e.name().as_ref() == b"Tree" => in_tree = false,
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    specs
        .get(active_spec_1based.saturating_sub(1))
        .filter(|ns| !ns.is_empty())
        .or_else(|| specs.iter().max_by_key(|ns| ns.len()))
        .cloned()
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
/// Respects `<Skills activeSkillSet="...">`, `<Build mainSocketGroup="...">`, and `<Skill set1/set2>`.
pub fn extract_skills_from_pob_xml(xml_text: &str) -> Vec<crate::pob_engine::PobImportedSkillGroup> {
    use crate::pob_engine::{PobImportedGem, PobImportedSkillGroup};

    let mut reader = Reader::from_str(xml_text);
    reader.config_mut().trim_text(true);

    struct RawSkill {
        label: String,
        enabled: bool,
        include_in_full_dps: bool,
        weapon_set: u32,
        gems: Vec<PobImportedGem>,
    }

    let mut root_seen = false;
    let mut main_socket_group: usize = 1;
    let mut in_skills = false;
    let mut active_skill_set_id = String::from("1");
    let mut current_skill_set_id: Option<String> = None;
    let mut skill_sets: Vec<(String, Vec<RawSkill>)> = Vec::new();
    let mut direct_skills: Vec<RawSkill> = Vec::new();
    let mut cur_skill: Option<RawSkill> = None;
    let mut buf = Vec::new();

    let push_cur_skill = |cur_skill: &mut Option<RawSkill>,
                          current_skill_set_id: &Option<String>,
                          skill_sets: &mut Vec<(String, Vec<RawSkill>)>,
                          direct_skills: &mut Vec<RawSkill>| {
        if let Some(sk) = cur_skill.take() {
            if current_skill_set_id.is_some() {
                if let Some((_, list)) = skill_sets.last_mut() {
                    list.push(sk);
                }
            } else {
                direct_skills.push(sk);
            }
        }
    };

    loop {
        buf.clear();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let name = e.name();
                if !root_seen {
                    root_seen = true;
                    if name.as_ref() != b"PathOfBuilding2" {
                        return Vec::new();
                    }
                    continue;
                }
                match name.as_ref() {
                    b"Build" => {
                        for attr in e.attributes().flatten() {
                            if attr.key.as_ref() == b"mainSocketGroup" {
                                if let Ok(v) = attr.unescape_value() {
                                    if let Ok(n) = v.trim().parse::<usize>() {
                                        if n >= 1 {
                                            main_socket_group = n;
                                        }
                                    }
                                }
                            }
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
                        let mut sid = (skill_sets.len() + 1).to_string();
                        for attr in e.attributes().flatten() {
                            if attr.key.as_ref() == b"id" {
                                if let Ok(v) = attr.unescape_value() {
                                    let t = v.trim();
                                    if !t.is_empty() {
                                        sid = t.to_string();
                                    }
                                }
                            }
                        }
                        current_skill_set_id = Some(sid.clone());
                        skill_sets.push((sid, Vec::new()));
                    }
                    b"Skill" if in_skills => {
                        let mut label = String::new();
                        let mut enabled = true;
                        let mut include_in_full_dps = false;
                        let mut set1 = true;
                        let mut set2 = true;
                        for attr in e.attributes().flatten() {
                            let k = attr.key.as_ref();
                            let v = attr.unescape_value().unwrap_or_default();
                            match k {
                                b"label" => label = v.trim().to_string(),
                                b"enabled" => enabled = v.trim() != "false",
                                b"includeInFullDPS" => include_in_full_dps = v.trim() == "true",
                                b"set1" => set1 = v.trim() != "false",
                                b"set2" => set2 = v.trim() != "false",
                                _ => {}
                            }
                        }
                        let weapon_set = if set1 && !set2 {
                            1
                        } else if !set1 && set2 {
                            2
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
                        let mut nm = String::new();
                        let mut level: u32 = 1;
                        let mut quality: u32 = 0;
                        let mut enabled = true;
                        for attr in e.attributes().flatten() {
                            let k = attr.key.as_ref();
                            let v = attr.unescape_value().unwrap_or_default();
                            match k {
                                b"nameSpec" => nm = v.trim().to_string(),
                                b"level" => level = v.trim().parse::<u32>().unwrap_or(1),
                                b"quality" => quality = v.trim().parse::<u32>().unwrap_or(0),
                                b"enabled" => enabled = v.trim() != "false",
                                _ => {}
                            }
                        }
                        if !nm.is_empty() {
                            if let Some(ref mut sk) = cur_skill {
                                sk.gems.push(PobImportedGem {
                                    name: nm,
                                    level,
                                    quality,
                                    enabled,
                                });
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(ref e)) => {
                let name = e.name();
                if !root_seen {
                    root_seen = true;
                    if name.as_ref() != b"PathOfBuilding2" {
                        return Vec::new();
                    }
                    continue;
                }
                match name.as_ref() {
                    b"Build" => {
                        for attr in e.attributes().flatten() {
                            if attr.key.as_ref() == b"mainSocketGroup" {
                                if let Ok(v) = attr.unescape_value() {
                                    if let Ok(n) = v.trim().parse::<usize>() {
                                        if n >= 1 {
                                            main_socket_group = n;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    b"Gem" if in_skills && cur_skill.is_some() => {
                        let mut nm = String::new();
                        let mut level: u32 = 1;
                        let mut quality: u32 = 0;
                        let mut enabled = true;
                        for attr in e.attributes().flatten() {
                            let k = attr.key.as_ref();
                            let v = attr.unescape_value().unwrap_or_default();
                            match k {
                                b"nameSpec" => nm = v.trim().to_string(),
                                b"level" => level = v.trim().parse::<u32>().unwrap_or(1),
                                b"quality" => quality = v.trim().parse::<u32>().unwrap_or(0),
                                b"enabled" => enabled = v.trim() != "false",
                                _ => {}
                            }
                        }
                        if !nm.is_empty() {
                            if let Some(ref mut sk) = cur_skill {
                                sk.gems.push(PobImportedGem {
                                    name: nm,
                                    level,
                                    quality,
                                    enabled,
                                });
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::End(ref e)) => match e.name().as_ref() {
                b"Skill" if in_skills => {
                    push_cur_skill(
                        &mut cur_skill,
                        &current_skill_set_id,
                        &mut skill_sets,
                        &mut direct_skills,
                    );
                }
                b"SkillSet" if in_skills => {
                    push_cur_skill(
                        &mut cur_skill,
                        &current_skill_set_id,
                        &mut skill_sets,
                        &mut direct_skills,
                    );
                    current_skill_set_id = None;
                }
                b"Skills" => {
                    push_cur_skill(
                        &mut cur_skill,
                        &current_skill_set_id,
                        &mut skill_sets,
                        &mut direct_skills,
                    );
                    current_skill_set_id = None;
                    in_skills = false;
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    let chosen_skills: Vec<RawSkill> = if !skill_sets.is_empty() {
        skill_sets
            .iter()
            .position(|(id, _)| id == &active_skill_set_id)
            .map(|idx| skill_sets.swap_remove(idx).1)
            .unwrap_or_else(|| skill_sets.into_iter().next().map(|(_, v)| v).unwrap_or_default())
    } else {
        direct_skills
    };

    let mut out = Vec::new();
    for (raw_i, sk) in chosen_skills.into_iter().enumerate() {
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
}

/// Synchronously extracts structured target skill groups + support gems from a PoB2 share code or XML.
/// Used for portable `.guide.json` packs with `pobShareCode` and fast read-only target diffs.
pub fn extract_skills_from_share_code_sync(
    raw_code: &str,
) -> Vec<crate::pob_engine::PobImportedSkillGroup> {
    let s = clean_input(raw_code);
    if s.is_empty() {
        return Vec::new();
    }
    let xml_text = if s.starts_with('<') {
        if s.len() > MAX_DECOMPRESS_BYTES {
            return Vec::new();
        }
        s.to_string()
    } else {
        let compact: String = s.chars().filter(|c| !c.is_whitespace()).collect();
        let Ok(raw_bytes) = decode_base64_flex(&compact) else {
            return Vec::new();
        };
        if raw_bytes.len() < 4 {
            return Vec::new();
        }
        match bounded_decompress_to_string(ZlibDecoder::new(&raw_bytes[..])) {
            Ok(out) if !out.is_empty() => out,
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
                    _ => return Vec::new(),
                }
            }
        }
    };
    extract_skills_from_pob_xml(&xml_text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::ZlibEncoder;
    use flate2::Compression;
    use std::io::Write;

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
}
