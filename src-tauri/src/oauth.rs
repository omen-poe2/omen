//! Official GGG OAuth 2.1 Public Client (RFC 7636 PKCE S256) & Windows DPAPI Token Storage.
//!
//! 100% GGG ToS-safe:
//! - NEVER hardcodes or spoofs another app's `client_id` (explicitly blocks `"pob"`).
//! - Reads `client_id` solely from user configuration or `OMEN_GGG_OAUTH_CLIENT_ID`
//!   (with legacy `ARC_GGG_OAUTH_CLIENT_ID` fallback).
//! - Uses official documented endpoints (`https://www.pathofexile.com/oauth/*` &
//!   `https://api.pathofexile.com/character/poe2`) with compliant `User-Agent`,
//!   strict loopback redirect (`127.0.0.1`), CSRF state verification, DPAPI at-rest
//!   encryption, and `Retry-After` / `X-Rate-Limit-*` awareness.

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::Html;
use axum::routing::get;
use axum::Router;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::oneshot;

pub const GGG_AUTHORIZE_URL: &str = "https://www.pathofexile.com/oauth/authorize";
pub const GGG_TOKEN_URL: &str = "https://www.pathofexile.com/oauth/token";
pub const GGG_API_BASE_URL: &str = "https://api.pathofexile.com";
pub const GGG_OAUTH_SCOPES: &str = "account:profile account:characters";
pub const DEFAULT_REDIRECT_PORT: u16 = 49085;
pub const FALLBACK_REDIRECT_PORTS: &[u16] = &[49085, 49086, 49087];
pub const REGISTRATION_GUIDE_PATH: &str = "docs/GGG_OAUTH_REGISTRATION.md";

const LOGIN_TIMEOUT_SECS: u64 = 300;
const MAX_AUTO_RETRY_AFTER_SECS: u64 = 5;
const DPAPI_ENTROPY: &[u8] = b"ARC_Overdrive_v6_GGG_OAuth_DPAPI_v1";

fn default_redirect_port() -> u16 {
    DEFAULT_REDIRECT_PORT
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OAuthConfig {
    #[serde(default)]
    pub client_id: Option<String>,
    #[serde(default = "default_redirect_port")]
    pub redirect_port: u16,
}

impl Default for OAuthConfig {
    fn default() -> Self {
        Self {
            client_id: None,
            redirect_port: DEFAULT_REDIRECT_PORT,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OAuthToken {
    pub access_token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub token_type: String,
    #[serde(default)]
    pub scope: String,
    #[serde(default)]
    pub expires_at_unix: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub: Option<String>,
}

impl OAuthToken {
    /// Returns `true` if the access token is expired or within a 60-second expiry margin.
    pub fn is_expired(&self) -> bool {
        if self.expires_at_unix <= 0 {
            return false;
        }
        Utc::now().timestamp() >= self.expires_at_unix.saturating_sub(60)
    }

    pub fn expires_at_utc(&self) -> Option<String> {
        if self.expires_at_unix <= 0 {
            return None;
        }
        DateTime::<Utc>::from_timestamp(self.expires_at_unix, 0).map(|dt| dt.to_rfc3339())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PkcePair {
    pub code_verifier: String,
    pub code_challenge: String,
    pub state: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RateLimitRule {
    pub hits: u32,
    pub period_secs: u64,
    pub timeout_secs: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RateLimitSnapshot {
    pub retry_after_secs: Option<u64>,
    pub policy: Option<String>,
    pub rules: Vec<RateLimitRule>,
    pub states: Vec<RateLimitRule>,
}

/// Validates a GGG OAuth `client_id`, refusing empty values, invalid characters,
/// and any attempt to spoof `"pob"` (GGG ToS compliance guard).
pub fn validate_client_id(raw_client_id: &str) -> Result<String, String> {
    let trimmed = raw_client_id.trim();
    if trimmed.is_empty() {
        return Err(format!(
            "GGG OAuth Client ID is not configured. See {} to register Omen with oauth@grindinggear.com.",
            REGISTRATION_GUIDE_PATH
        ));
    }
    if trimmed.eq_ignore_ascii_case("pob") {
        return Err(format!(
            "Refusing to use spoofed client_id 'pob' (GGG ToS violation). Register an official Omen Client ID — see {}.",
            REGISTRATION_GUIDE_PATH
        ));
    }
    if trimmed.len() > 128
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err("Invalid GGG OAuth Client ID format (expected ASCII letters, digits, '-', '_', or '.').".to_string());
    }
    Ok(trimmed.to_string())
}

/// Resolves the active GGG OAuth Client ID from user config first, then `OMEN_GGG_OAUTH_CLIENT_ID`
/// (compile-time or runtime), then legacy `ARC_GGG_OAUTH_CLIENT_ID`. Never returns an empty or spoofed `"pob"` ID.
pub fn resolve_client_id(cfg: &OAuthConfig) -> Option<String> {
    if let Some(ref cid) = cfg.client_id {
        if let Ok(valid) = validate_client_id(cid) {
            return Some(valid);
        }
    }
    if let Some(env_cid) = option_env!("OMEN_GGG_OAUTH_CLIENT_ID") {
        if let Ok(valid) = validate_client_id(env_cid) {
            return Some(valid);
        }
    }
    if let Ok(env_cid) = std::env::var("OMEN_GGG_OAUTH_CLIENT_ID") {
        if let Ok(valid) = validate_client_id(&env_cid) {
            return Some(valid);
        }
    }
    if let Some(env_cid) = option_env!("ARC_GGG_OAUTH_CLIENT_ID") {
        if let Ok(valid) = validate_client_id(env_cid) {
            return Some(valid);
        }
    }
    if let Ok(env_cid) = std::env::var("ARC_GGG_OAUTH_CLIENT_ID") {
        if let Ok(valid) = validate_client_id(&env_cid) {
            return Some(valid);
        }
    }
    None
}

/// Non-destructively copies a legacy DPAPI-encrypted `oauth_token.bin` to the new Omen location
/// if the new token file does not exist yet.
pub fn migrate_legacy_token_file(legacy_path: &Path, new_path: &Path) {
    if !new_path.exists() && legacy_path.is_file() {
        if let Some(parent) = new_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::copy(legacy_path, new_path);
    }
}

/// Returns the default DPAPI token storage path: `%APPDATA%\Omen\oauth_token.bin`,
/// performing a seamless non-destructive one-time migration from legacy
/// `%APPDATA%\ARC_Overdrive\oauth_token.bin` when present.
pub fn default_token_path() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    let new_path = base.join("Omen").join("oauth_token.bin");
    let legacy_path = base.join("ARC_Overdrive").join("oauth_token.bin");
    migrate_legacy_token_file(&legacy_path, &new_path);
    new_path
}

/// Default contact identifier embedded in the GGG-compliant OAuth `User-Agent` header
/// when `OMEN_GGG_OAUTH_CONTACT` is not set at compile time or runtime.
pub const DEFAULT_OAUTH_CONTACT: &str = "https://github.com/omen-poe2/omen";

/// Resolves the maintainer contact string for GGG's required `User-Agent` header
/// (`OMEN_GGG_OAUTH_CONTACT` compile-time or runtime env var, falling back to the public repo URL).
pub fn resolve_oauth_contact() -> String {
    if let Some(c) = option_env!("OMEN_GGG_OAUTH_CONTACT") {
        let t = c.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    if let Ok(c) = std::env::var("OMEN_GGG_OAUTH_CONTACT") {
        let t = c.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    DEFAULT_OAUTH_CONTACT.to_string()
}

/// Builds a GGG-compliant OAuth User-Agent string:
/// `OAuth <client_id>/<version> (contact: <contact>)`
pub fn oauth_user_agent(client_id: &str) -> String {
    format!(
        "OAuth {}/{} (contact: {})",
        client_id.trim(),
        env!("CARGO_PKG_VERSION"),
        resolve_oauth_contact()
    )
}

/// Returns a structured UI-ready OAuth status payload without exposing raw access/refresh tokens.
pub fn oauth_status(cfg: &OAuthConfig, token_path: &Path) -> Value {
    let port = if cfg.redirect_port == 0 {
        DEFAULT_REDIRECT_PORT
    } else {
        cfg.redirect_port
    };
    let redirect_uri = format!("http://127.0.0.1:{port}/oauth/callback");

    let Some(client_id) = resolve_client_id(cfg) else {
        return json!({
            "ok": true,
            "configured": false,
            "authenticated": false,
            "redirectPort": port,
            "redirectUri": redirect_uri,
            "registrationGuide": REGISTRATION_GUIDE_PATH,
            "message": "Ready for GGG OAuth Client ID — register Omen with oauth@grindinggear.com."
        });
    };

    match load_stored_token(token_path) {
        Some(tok) => {
            let expired = tok.is_expired();
            json!({
                "ok": true,
                "configured": true,
                "clientId": client_id,
                "authenticated": !expired,
                "hasStoredToken": true,
                "expired": expired,
                "hasRefreshToken": tok.refresh_token.is_some(),
                "username": tok.username,
                "scope": tok.scope,
                "expiresAtUnix": tok.expires_at_unix,
                "expiresAtUtc": tok.expires_at_utc(),
                "redirectPort": port,
                "redirectUri": redirect_uri,
                "registrationGuide": REGISTRATION_GUIDE_PATH,
            })
        }
        None => json!({
            "ok": true,
            "configured": true,
            "clientId": client_id,
            "authenticated": false,
            "hasStoredToken": false,
            "expired": false,
            "hasRefreshToken": false,
            "redirectPort": port,
            "redirectUri": redirect_uri,
            "registrationGuide": REGISTRATION_GUIDE_PATH,
        }),
    }
}

/// Computes the RFC 7636 PKCE `S256` code challenge (`BASE64URL-ENCODE(SHA256(ASCII(code_verifier)))`).
pub fn compute_pkce_s256_challenge(code_verifier: &str) -> String {
    let digest = Sha256::digest(code_verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

/// Generates a cryptographically secure 32-byte RFC 7636 PKCE verifier/challenge pair and
/// 32-byte CSRF `state` token using OS CSPRNG (`getrandom`).
pub fn generate_pkce_pair() -> Result<PkcePair, String> {
    let mut verifier_raw = [0u8; 32];
    let mut state_raw = [0u8; 32];
    getrandom::getrandom(&mut verifier_raw)
        .map_err(|e| format!("CSPRNG failed for PKCE verifier: {e}"))?;
    getrandom::getrandom(&mut state_raw)
        .map_err(|e| format!("CSPRNG failed for OAuth CSRF state: {e}"))?;

    let code_verifier = URL_SAFE_NO_PAD.encode(verifier_raw);
    let code_challenge = compute_pkce_s256_challenge(&code_verifier);
    let state = URL_SAFE_NO_PAD.encode(state_raw);

    Ok(PkcePair {
        code_verifier,
        code_challenge,
        state,
    })
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Builds the official GGG OAuth 2.1 authorization URL with `S256` PKCE and read-only scopes
/// (`account:profile account:characters`).
pub fn build_authorize_url(
    client_id: &str,
    redirect_uri: &str,
    state: &str,
    code_challenge: &str,
) -> String {
    format!(
        "{}?client_id={}&response_type=code&scope={}&state={}&redirect_uri={}&code_challenge={}&code_challenge_method=S256",
        GGG_AUTHORIZE_URL,
        urlencoding::encode(client_id.trim()),
        urlencoding::encode(GGG_OAUTH_SCOPES),
        urlencoding::encode(state),
        urlencoding::encode(redirect_uri),
        urlencoding::encode(code_challenge),
    )
}

// ============================================================================
// Windows DPAPI Encryption / Decryption (CryptProtectData / CryptUnprotectData)
// ============================================================================

#[cfg(windows)]
pub fn dpapi_protect(plaintext: &[u8]) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    if plaintext.is_empty() {
        return Err("Refusing to encrypt empty token payload".to_string());
    }
    if plaintext.len() > u32::MAX as usize {
        return Err("Token payload too large for DPAPI".to_string());
    }

    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: plaintext.len() as u32,
        pbData: plaintext.as_ptr() as *mut u8,
    };
    let entropy_blob = CRYPT_INTEGER_BLOB {
        cbData: DPAPI_ENTROPY.len() as u32,
        pbData: DPAPI_ENTROPY.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };

    let ok = unsafe {
        CryptProtectData(
            &in_blob,
            std::ptr::null(),
            &entropy_blob,
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if ok == 0 || out_blob.pbData.is_null() {
        return Err("Windows DPAPI CryptProtectData failed".to_string());
    }

    let result = unsafe {
        let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
        let copied = slice.to_vec();
        LocalFree(out_blob.pbData as _);
        copied
    };
    Ok(result)
}

#[cfg(windows)]
pub fn dpapi_unprotect(ciphertext: &[u8]) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    if ciphertext.is_empty() {
        return Err("Empty DPAPI ciphertext".to_string());
    }
    if ciphertext.len() > u32::MAX as usize {
        return Err("Ciphertext too large for DPAPI".to_string());
    }

    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: ciphertext.len() as u32,
        pbData: ciphertext.as_ptr() as *mut u8,
    };
    let entropy_blob = CRYPT_INTEGER_BLOB {
        cbData: DPAPI_ENTROPY.len() as u32,
        pbData: DPAPI_ENTROPY.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };

    let ok = unsafe {
        CryptUnprotectData(
            &in_blob,
            std::ptr::null_mut(),
            &entropy_blob,
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if ok == 0 || out_blob.pbData.is_null() {
        return Err("Windows DPAPI CryptUnprotectData failed".to_string());
    }

    let result = unsafe {
        let slice = std::slice::from_raw_parts_mut(out_blob.pbData, out_blob.cbData as usize);
        let copied = slice.to_vec();
        // Scrub DPAPI buffer before freeing
        for b in slice.iter_mut() {
            std::ptr::write_volatile(b, 0);
        }
        LocalFree(out_blob.pbData as _);
        copied
    };
    Ok(result)
}

#[cfg(not(windows))]
pub fn dpapi_protect(_plaintext: &[u8]) -> Result<Vec<u8>, String> {
    Err("Encrypted OAuth token storage requires Windows DPAPI (disabled on non-Windows platforms).".to_string())
}

#[cfg(not(windows))]
pub fn dpapi_unprotect(_ciphertext: &[u8]) -> Result<Vec<u8>, String> {
    Err("Encrypted OAuth token storage requires Windows DPAPI (disabled on non-Windows platforms).".to_string())
}

/// Encrypts `token` with Windows DPAPI and writes it atomically to `token_path`.
pub fn save_stored_token(token_path: &Path, token: &OAuthToken) -> Result<(), String> {
    let mut json_bytes =
        serde_json::to_vec(token).map_err(|e| format!("Failed to serialize OAuth token: {e}"))?;
    let encrypted = dpapi_protect(&json_bytes);
    for b in json_bytes.iter_mut() {
        *b = 0;
    }
    let encrypted = encrypted?;

    if let Some(parent) = token_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create OAuth token directory: {e}"))?;
    }
    let tmp_path = token_path.with_extension("bin.tmp");
    std::fs::write(&tmp_path, &encrypted)
        .map_err(|e| format!("Failed to write encrypted OAuth token: {e}"))?;
    if let Err(rename_err) = std::fs::rename(&tmp_path, token_path) {
        // Windows rename fails if destination already exists on older FS paths; overwrite directly
        let write_res = std::fs::write(token_path, &encrypted);
        let _ = std::fs::remove_file(&tmp_path);
        write_res.map_err(|e| {
            format!("Failed to persist encrypted OAuth token ({rename_err}; fallback: {e})")
        })?;
    }
    Ok(())
}

/// Loads and DPAPI-decrypts a stored `OAuthToken` from `token_path`.
pub fn load_stored_token(token_path: &Path) -> Option<OAuthToken> {
    let ciphertext = std::fs::read(token_path).ok()?;
    let mut plaintext = dpapi_unprotect(&ciphertext).ok()?;
    let parsed = serde_json::from_slice::<OAuthToken>(&plaintext).ok();
    for b in plaintext.iter_mut() {
        *b = 0;
    }
    parsed
}

/// Overwrites and deletes the stored encrypted OAuth token file.
pub fn logout_token(token_path: &Path) {
    if let Ok(meta) = std::fs::metadata(token_path) {
        if meta.is_file() && meta.len() > 0 && meta.len() <= 1024 * 1024 {
            let zeroes = vec![0u8; meta.len() as usize];
            let _ = std::fs::write(token_path, zeroes);
        }
    }
    let _ = std::fs::remove_file(token_path);
}

// ============================================================================
// Loopback OAuth 2.1 PKCE Login Flow & Token Exchange
// ============================================================================

#[derive(Deserialize)]
struct OAuthTokenWire {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    token_type: String,
    #[serde(default)]
    scope: String,
    #[serde(default)]
    expires_in: i64,
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    sub: Option<String>,
}

impl OAuthTokenWire {
    fn into_token(self) -> OAuthToken {
        let expires_at_unix = if self.expires_in > 0 {
            Utc::now().timestamp().saturating_add(self.expires_in)
        } else {
            0
        };
        OAuthToken {
            access_token: self.access_token,
            refresh_token: self.refresh_token,
            token_type: if self.token_type.is_empty() {
                "Bearer".to_string()
            } else {
                self.token_type
            },
            scope: self.scope,
            expires_at_unix,
            username: self.username,
            sub: self.sub,
        }
    }
}

struct CallbackOutcome {
    code: Result<String, String>,
}

#[derive(Clone)]
struct CallbackState {
    expected_state: String,
    tx: Arc<Mutex<Option<oneshot::Sender<CallbackOutcome>>>>,
}

async fn oauth_callback_handler(
    State(st): State<CallbackState>,
    Query(params): Query<HashMap<String, String>>,
) -> (StatusCode, Html<&'static str>) {
    let outcome = if let Some(err) = params.get("error") {
        let desc = params
            .get("error_description")
            .map(|s| format!(": {s}"))
            .unwrap_or_default();
        Err(format!("GGG OAuth authorization denied ({err}{desc})"))
    } else {
        let got_state = params.get("state").map(String::as_str).unwrap_or("");
        if !constant_time_eq(got_state.as_bytes(), st.expected_state.as_bytes()) {
            Err("OAuth state mismatch (CSRF check failed)".to_string())
        } else {
            match params.get("code").map(|s| s.trim()).filter(|s| !s.is_empty()) {
                Some(code) => Ok(code.to_string()),
                None => Err("Missing authorization code in OAuth callback".to_string()),
            }
        }
    };

    let is_ok = outcome.is_ok();
    if let Ok(mut guard) = st.tx.lock() {
        if let Some(tx) = guard.take() {
            let _ = tx.send(CallbackOutcome { code: outcome });
        }
    }

    if is_ok {
        (
            StatusCode::OK,
            Html(
                "<!DOCTYPE html><html><head><meta charset='utf-8'><title>Omen — Connected</title>\
                 <style>body{font-family:system-ui,sans-serif;background:#0d1117;color:#e6edf3;display:flex;align-items:center;justify-content:center;height:100vh;margin:0}\
                 .card{background:#161b22;border:1px solid #30363d;border-radius:12px;padding:28px 36px;max-width:440px;text-align:center}\
                 h1{color:#34d399;margin:0 0 10px;font-size:20px}p{color:#9ca3af;line-height:1.5;margin:0}</style></head>\
                 <body><div class='card'><h1>Omen Connected</h1>\
                 <p>Official Path of Exile 2 authorization succeeded. You can close this browser tab and return to Omen.</p></div></body></html>",
            ),
        )
    } else {
        (
            StatusCode::BAD_REQUEST,
            Html(
                "<!DOCTYPE html><html><head><meta charset='utf-8'><title>Omen — Authorization Failed</title>\
                 <style>body{font-family:system-ui,sans-serif;background:#0d1117;color:#e6edf3;display:flex;align-items:center;justify-content:center;height:100vh;margin:0}\
                 .card{background:#161b22;border:1px solid #30363d;border-radius:12px;padding:28px 36px;max-width:440px;text-align:center}\
                 h1{color:#f87171;margin:0 0 10px;font-size:20px}p{color:#9ca3af;line-height:1.5;margin:0}</style></head>\
                 <body><div class='card'><h1>Authorization Not Completed</h1>\
                 <p>The Path of Exile authorization request was cancelled or invalid. You can close this tab and try again from Omen.</p></div></body></html>",
            ),
        )
    }
}

async fn bind_loopback_listener(ports: &[u16]) -> Result<(TcpListener, u16), String> {
    let mut last_err = String::new();
    for &port in ports {
        match TcpListener::bind(("127.0.0.1", port)).await {
            Ok(listener) => {
                let bound_port = listener
                    .local_addr()
                    .map(|a| a.port())
                    .unwrap_or(port);
                return Ok((listener, bound_port));
            }
            Err(e) => {
                last_err = format!("127.0.0.1:{port}: {e}");
            }
        }
    }
    Err(format!(
        "Could not bind OAuth loopback callback port ({:?}): {}",
        ports, last_err
    ))
}

async fn exchange_authorization_code(
    client_id: &str,
    code: &str,
    redirect_uri: &str,
    code_verifier: &str,
) -> Result<OAuthToken, String> {
    let form_body = format!(
        "client_id={}&grant_type=authorization_code&code={}&redirect_uri={}&scope={}&code_verifier={}",
        urlencoding::encode(client_id),
        urlencoding::encode(code),
        urlencoding::encode(redirect_uri),
        urlencoding::encode(GGG_OAUTH_SCOPES),
        urlencoding::encode(code_verifier),
    );

    let http = build_oauth_http_client()?;
    let resp = http
        .post(GGG_TOKEN_URL)
        .header("User-Agent", oauth_user_agent(client_id))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("Accept", "application/json")
        .body(form_body)
        .send()
        .await
        .map_err(|e| format!("Failed to reach GGG OAuth token endpoint: {e}"))?;

    let status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|e| format!("Failed reading GGG OAuth token response: {e}"))?;

    if !status.is_success() {
        return Err(format!(
            "GGG OAuth token exchange failed (HTTP {}): {}",
            status.as_u16(),
            text.chars().take(240).collect::<String>()
        ));
    }

    let wire: OAuthTokenWire = serde_json::from_str(&text)
        .map_err(|e| format!("Failed to parse GGG OAuth token JSON: {e}"))?;
    if wire.access_token.trim().is_empty() {
        return Err("GGG OAuth token response did not include an access_token".to_string());
    }
    Ok(wire.into_token())
}

/// Starts an official GGG OAuth 2.1 PKCE login flow on loopback ports `49085`, `49086`, or `49087`.
///
/// Returns `(authorize_url, completion_handle)` immediately so the UI/caller can open
/// `authorize_url` in the system browser while `completion_handle` awaits the loopback callback,
/// exchanges the code with `S256` PKCE verification, and persists the token encrypted via DPAPI.
pub async fn start_pkce_login(
    client_id: String,
    token_path: PathBuf,
) -> Result<(String, tokio::task::JoinHandle<Result<OAuthToken, String>>), String> {
    start_pkce_login_with_ports(client_id, token_path, FALLBACK_REDIRECT_PORTS).await
}

/// Variant of `start_pkce_login` accepting custom loopback candidate ports.
pub async fn start_pkce_login_with_ports(
    client_id: String,
    token_path: PathBuf,
    ports: &[u16],
) -> Result<(String, tokio::task::JoinHandle<Result<OAuthToken, String>>), String> {
    let valid_client_id = validate_client_id(&client_id)?;
    let (listener, bound_port) = bind_loopback_listener(ports).await?;
    let redirect_uri = format!("http://127.0.0.1:{bound_port}/oauth/callback");
    let pkce = generate_pkce_pair()?;
    let auth_url = build_authorize_url(
        &valid_client_id,
        &redirect_uri,
        &pkce.state,
        &pkce.code_challenge,
    );

    let (tx, rx) = oneshot::channel::<CallbackOutcome>();
    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();

    let cb_state = CallbackState {
        expected_state: pkce.state.clone(),
        tx: Arc::new(Mutex::new(Some(tx))),
    };
    let router = Router::new()
        .route("/oauth/callback", get(oauth_callback_handler))
        .with_state(cb_state);

    let server_task = tokio::spawn(async move {
        let _ = axum::serve(listener, router)
            .with_graceful_shutdown(async move {
                let _ = shutdown_rx.await;
            })
            .await;
    });

    let handle = tokio::spawn(async move {
        let wait_res = tokio::time::timeout(Duration::from_secs(LOGIN_TIMEOUT_SECS), rx).await;
        // Signal graceful loopback server shutdown regardless of outcome
        let _ = shutdown_tx.send(());
        let _ = tokio::time::timeout(Duration::from_secs(2), server_task).await;

        let code = match wait_res {
            Ok(Ok(outcome)) => outcome.code?,
            Ok(Err(_)) => return Err("OAuth callback server closed unexpectedly".to_string()),
            Err(_) => {
                return Err(format!(
                    "OAuth login timed out after {} seconds without callback.",
                    LOGIN_TIMEOUT_SECS
                ))
            }
        };

        let token = exchange_authorization_code(
            &valid_client_id,
            &code,
            &redirect_uri,
            &pkce.code_verifier,
        )
        .await?;
        save_stored_token(&token_path, &token)?;
        Ok(token)
    });

    Ok((auth_url, handle))
}

/// Refreshes an expired GGG OAuth token using `grant_type=refresh_token` and persists it via DPAPI.
pub async fn refresh_oauth_token(
    client_id: &str,
    refresh_token: &str,
    token_path: &Path,
) -> Result<OAuthToken, String> {
    let valid_client_id = validate_client_id(client_id)?;
    let rt = refresh_token.trim();
    if rt.is_empty() {
        return Err("No refresh_token available — please sign in again.".to_string());
    }

    let form_body = format!(
        "client_id={}&grant_type=refresh_token&refresh_token={}",
        urlencoding::encode(&valid_client_id),
        urlencoding::encode(rt),
    );
    let http = build_oauth_http_client()?;
    let resp = http
        .post(GGG_TOKEN_URL)
        .header("User-Agent", oauth_user_agent(&valid_client_id))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("Accept", "application/json")
        .body(form_body)
        .send()
        .await
        .map_err(|e| format!("Failed to reach GGG OAuth token refresh endpoint: {e}"))?;

    let status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|e| format!("Failed reading GGG OAuth refresh response: {e}"))?;
    if !status.is_success() {
        return Err(format!(
            "GGG OAuth refresh failed (HTTP {}): {}",
            status.as_u16(),
            text.chars().take(240).collect::<String>()
        ));
    }

    let wire: OAuthTokenWire = serde_json::from_str(&text)
        .map_err(|e| format!("Failed to parse refreshed OAuth token JSON: {e}"))?;
    let mut token = wire.into_token();
    if token.refresh_token.is_none() {
        token.refresh_token = Some(rt.to_string());
    }
    save_stored_token(token_path, &token)?;
    Ok(token)
}

// ============================================================================
// Official GGG PoE 2 Character API + Rate-Limit Header Parsing
// ============================================================================

fn build_oauth_http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("Failed to construct HTTP client: {e}"))
}

fn parse_triplet_list(header_val: &str) -> Vec<RateLimitRule> {
    header_val
        .split(',')
        .filter_map(|part| {
            let mut it = part.trim().split(':');
            let hits = it.next()?.trim().parse::<u32>().ok()?;
            let period_secs = it.next()?.trim().parse::<u64>().ok()?;
            let timeout_secs = it.next()?.trim().parse::<u64>().ok()?;
            Some(RateLimitRule {
                hits,
                period_secs,
                timeout_secs,
            })
        })
        .collect()
}

/// Parses GGG's `Retry-After` and `X-Rate-Limit-*` response headers.
pub fn parse_rate_limit_headers(headers: &reqwest::header::HeaderMap) -> RateLimitSnapshot {
    let header_str = |name: &str| -> Option<&str> {
        headers.get(name).and_then(|v| v.to_str().ok())
    };

    let retry_after_secs = header_str("retry-after").and_then(|s| s.trim().parse::<u64>().ok());
    let policy = header_str("x-rate-limit-policy").map(|s| s.trim().to_string());

    let mut rules = Vec::new();
    let mut states = Vec::new();
    for rule_name in ["x-rate-limit-account", "x-rate-limit-ip", "x-rate-limit-client"] {
        if let Some(v) = header_str(rule_name) {
            rules.extend(parse_triplet_list(v));
        }
    }
    for state_name in [
        "x-rate-limit-account-state",
        "x-rate-limit-ip-state",
        "x-rate-limit-client-state",
    ] {
        if let Some(v) = header_str(state_name) {
            states.extend(parse_triplet_list(v));
        }
    }

    RateLimitSnapshot {
        retry_after_secs,
        policy,
        rules,
        states,
    }
}

async fn ggg_api_get_text(
    client_id: &str,
    access_token: &str,
    url: &str,
) -> Result<String, String> {
    let valid_client_id = validate_client_id(client_id)?;
    let token = access_token.trim();
    if token.is_empty() {
        return Err("Missing GGG OAuth access token — please connect your account first.".to_string());
    }

    let http = build_oauth_http_client()?;
    let ua = oauth_user_agent(&valid_client_id);

    for attempt in 0..=1 {
        let resp = http
            .get(url)
            .header("Authorization", format!("Bearer {token}"))
            .header("User-Agent", &ua)
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| format!("GGG API request failed: {e}"))?;

        let status = resp.status();
        let rl = parse_rate_limit_headers(resp.headers());

        if status.as_u16() == 429 {
            let wait_secs = rl
                .retry_after_secs
                .or_else(|| rl.states.iter().map(|s| s.timeout_secs).max())
                .unwrap_or(5)
                .max(1);
            if attempt == 0 && wait_secs <= MAX_AUTO_RETRY_AFTER_SECS {
                tokio::time::sleep(Duration::from_secs(wait_secs)).await;
                continue;
            }
            return Err(format!(
                "GGG API rate limited (HTTP 429) — retry after {}s.",
                wait_secs
            ));
        }

        let body = resp
            .text()
            .await
            .map_err(|e| format!("Failed reading GGG API response body: {e}"))?;

        if status.as_u16() == 401 {
            return Err(
                "GGG OAuth token expired or revoked (HTTP 401) — please reconnect your account."
                    .to_string(),
            );
        }
        if status.as_u16() == 403 {
            return Err(
                "GGG API denied access (HTTP 403) — verify account privacy and OAuth scopes."
                    .to_string(),
            );
        }
        if !status.is_success() {
            return Err(format!(
                "GGG API error (HTTP {}): {}",
                status.as_u16(),
                body.chars().take(240).collect::<String>()
            ));
        }

        // Proactively honor active rate-limit state timeout if GGG signaled a cooldown window
        if let Some(active_timeout) = rl
            .states
            .iter()
            .map(|s| s.timeout_secs)
            .filter(|&t| t > 0 && t <= MAX_AUTO_RETRY_AFTER_SECS)
            .max()
        {
            tokio::time::sleep(Duration::from_secs(active_timeout)).await;
        }

        return Ok(body);
    }

    Err("GGG API rate limited (HTTP 429) — please try again shortly.".to_string())
}

/// Fetches the authenticated account's Path of Exile 2 character list via
/// `GET https://api.pathofexile.com/character/poe2`.
pub async fn fetch_poe2_characters(client_id: &str, access_token: &str) -> Result<Value, String> {
    let url = format!("{}/character/poe2", GGG_API_BASE_URL);
    let body = ggg_api_get_text(client_id, access_token, &url).await?;
    serde_json::from_str::<Value>(&body)
        .map_err(|e| format!("Invalid JSON from GGG /character/poe2 endpoint: {e}"))
}

/// Fetches a single Path of Exile 2 character payload via
/// `GET https://api.pathofexile.com/character/poe2/<name>`, returning raw JSON string ready
/// for `ARC_BRIDGE.import_character_json`.
pub async fn fetch_poe2_character(
    client_id: &str,
    access_token: &str,
    name: &str,
) -> Result<String, String> {
    let trimmed_name = name.trim();
    if trimmed_name.is_empty() {
        return Err("Character name cannot be empty.".to_string());
    }
    let encoded_name = urlencoding::encode(trimmed_name);
    let url = format!("{}/character/poe2/{}", GGG_API_BASE_URL, encoded_name);
    let body = ggg_api_get_text(client_id, access_token, &url).await?;

    // Sanity-check valid JSON containing a `character` object before passing downstream
    let parsed = serde_json::from_str::<Value>(&body)
        .map_err(|e| format!("Invalid JSON from GGG /character/poe2/{trimmed_name}: {e}"))?;
    if !parsed.get("character").map(|c| c.is_object()).unwrap_or(false) {
        return Err("GGG character response did not contain a `character` object.".to_string());
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_rfc7636_pkce_s256_vector_and_csprng_pair() {
        // Official RFC 7636 Appendix B test vector
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let expected_challenge = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
        assert_eq!(compute_pkce_s256_challenge(verifier), expected_challenge);

        let pair_a = generate_pkce_pair().expect("generate pkce A");
        let pair_b = generate_pkce_pair().expect("generate pkce B");
        assert_eq!(pair_a.code_verifier.len(), 43);
        assert_eq!(pair_a.code_challenge.len(), 43);
        assert_eq!(pair_a.state.len(), 43);
        assert_ne!(pair_a.code_verifier, pair_b.code_verifier);
        assert_ne!(pair_a.state, pair_b.state);
        assert_eq!(
            compute_pkce_s256_challenge(&pair_a.code_verifier),
            pair_a.code_challenge
        );
    }

    #[test]
    fn constructs_valid_ggg_authorize_url() {
        let url = build_authorize_url(
            "arc-overdrive-desktop",
            "http://127.0.0.1:49085/oauth/callback",
            "csrf_state_123",
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM",
        );
        assert!(url.starts_with("https://www.pathofexile.com/oauth/authorize?"));
        assert!(url.contains("client_id=arc-overdrive-desktop"));
        assert!(url.contains("response_type=code"));
        assert!(url.contains("scope=account%3Aprofile%20account%3Acharacters"));
        assert!(url.contains("state=csrf_state_123"));
        assert!(url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A49085%2Foauth%2Fcallback"));
        assert!(url.contains("code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"));
        assert!(url.contains("code_challenge_method=S256"));
    }

    #[test]
    fn guards_against_missing_or_spoofed_client_id() {
        assert!(validate_client_id("").is_err());
        assert!(validate_client_id("   ").is_err());
        assert!(validate_client_id("pob").is_err());
        assert!(validate_client_id("POB").is_err());
        assert!(validate_client_id("bad id with spaces").is_err());
        assert_eq!(
            validate_client_id("arc_overdrive_v6").unwrap(),
            "arc_overdrive_v6"
        );

        let tmp_tok = std::env::temp_dir().join("arc-overdrive-oauth-missing-cid.bin");
        let cfg_empty = OAuthConfig::default();
        let st = oauth_status(&cfg_empty, &tmp_tok);
        assert_eq!(st["configured"], false);
        assert_eq!(st["authenticated"], false);
        assert_eq!(st["registrationGuide"], REGISTRATION_GUIDE_PATH);

        let cfg_spoof = OAuthConfig {
            client_id: Some("pob".to_string()),
            redirect_port: DEFAULT_REDIRECT_PORT,
        };
        assert!(resolve_client_id(&cfg_spoof).is_none());
        let st_spoof = oauth_status(&cfg_spoof, &tmp_tok);
        assert_eq!(st_spoof["configured"], false);
    }

    #[cfg(windows)]
    #[test]
    fn dpapi_roundtrip_and_token_file_storage() {
        let secret = b"top-secret-ggg-oauth-payload-12345";
        let encrypted = dpapi_protect(secret).expect("DPAPI protect");
        assert_ne!(encrypted.as_slice(), secret);
        assert!(!String::from_utf8_lossy(&encrypted).contains("top-secret-ggg-oauth"));
        let decrypted = dpapi_unprotect(&encrypted).expect("DPAPI unprotect");
        assert_eq!(decrypted.as_slice(), secret);

        let tmp_dir = std::env::temp_dir().join(format!(
            "arc-overdrive-oauth-dpapi-{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let token_path = tmp_dir.join("oauth_token.bin");
        let tok = OAuthToken {
            access_token: "acc_tok_sample_999".to_string(),
            refresh_token: Some("ref_tok_sample_888".to_string()),
            token_type: "Bearer".to_string(),
            scope: GGG_OAUTH_SCOPES.to_string(),
            expires_at_unix: Utc::now().timestamp() + 3600,
            username: Some("ExileTest#1234".to_string()),
            sub: Some("sub-abc".to_string()),
        };

        save_stored_token(&token_path, &tok).expect("save token");
        let raw_disk = std::fs::read(&token_path).expect("read encrypted file");
        assert!(
            !String::from_utf8_lossy(&raw_disk).contains("acc_tok_sample_999"),
            "Token on disk must be DPAPI encrypted, never plaintext!"
        );

        let loaded = load_stored_token(&token_path).expect("load token");
        assert_eq!(loaded, tok);
        assert!(!loaded.is_expired());

        logout_token(&token_path);
        assert!(!token_path.exists());
        assert!(load_stored_token(&token_path).is_none());

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn parses_ggg_rate_limit_headers() {
        let mut hm = reqwest::header::HeaderMap::new();
        hm.insert("retry-after", "12".parse().unwrap());
        hm.insert(
            "x-rate-limit-policy",
            "character-request-limit-poe2".parse().unwrap(),
        );
        hm.insert("x-rate-limit-account", "10:60:60,30:300:120".parse().unwrap());
        hm.insert("x-rate-limit-account-state", "4:60:0,9:300:0".parse().unwrap());

        let snap = parse_rate_limit_headers(&hm);
        assert_eq!(snap.retry_after_secs, Some(12));
        assert_eq!(snap.policy.as_deref(), Some("character-request-limit-poe2"));
        assert_eq!(snap.rules.len(), 2);
        assert_eq!(snap.rules[0].hits, 10);
        assert_eq!(snap.rules[0].period_secs, 60);
        assert_eq!(snap.states.len(), 2);
        assert_eq!(snap.states[1].hits, 9);
    }

    #[tokio::test]
    async fn start_pkce_login_blocks_missing_or_spoofed_client_id_and_enforces_csrf_state() {
        let tmp_tok = std::env::temp_dir().join("arc-overdrive-oauth-loopback-test.bin");

        // Must reject empty or spoofed "pob" client_id BEFORE opening any socket
        assert!(start_pkce_login_with_ports("".to_string(), tmp_tok.clone(), &[0])
            .await
            .is_err());
        assert!(start_pkce_login_with_ports("pob".to_string(), tmp_tok.clone(), &[0])
            .await
            .is_err());

        // Bind an ephemeral loopback port (0) and verify CSRF state mismatch is rejected
        let (auth_url, handle) =
            start_pkce_login_with_ports("arc_overdrive_test".to_string(), tmp_tok.clone(), &[0])
                .await
                .expect("start loopback login");
        assert!(auth_url.contains("client_id=arc_overdrive_test"));
        assert!(auth_url.contains("code_challenge_method=S256"));

        // Extract bound redirect_uri from auth_url and invoke callback with wrong state
        let marker = "redirect_uri=";
        let start = auth_url.find(marker).expect("redirect_uri param") + marker.len();
        let rest = &auth_url[start..];
        let end = rest.find('&').unwrap_or(rest.len());
        let redirect_uri = urlencoding::decode(&rest[..end])
            .expect("decode redirect_uri")
            .into_owned();

        let resp = reqwest::Client::new()
            .get(format!("{redirect_uri}?code=fake123&state=wrong_csrf_state"))
            .send()
            .await
            .expect("callback GET");
        assert_eq!(resp.status().as_u16(), 400);

        let result = handle.await.expect("join handle");
        assert!(
            result.is_err(),
            "Mismatched OAuth state must fail login flow"
        );
        assert!(
            result.unwrap_err().contains("state mismatch"),
            "Error should report CSRF state mismatch"
        );
    }

    #[test]
    fn omen_user_agent_and_legacy_token_migration() {
        assert_eq!(
            oauth_user_agent("omen-desktop"),
            format!(
                "OAuth omen-desktop/{} (contact: {})",
                env!("CARGO_PKG_VERSION"),
                resolve_oauth_contact()
            )
        );

        let root = std::env::temp_dir().join(format!(
            "omen-oauth-migrate-{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let legacy_path = root.join("ARC_Overdrive").join("oauth_token.bin");
        let new_path = root.join("Omen").join("oauth_token.bin");

        #[cfg(windows)]
        {
            let tok = OAuthToken {
                access_token: "legacy_v6_access".to_string(),
                refresh_token: Some("legacy_v6_refresh".to_string()),
                token_type: "Bearer".to_string(),
                scope: GGG_OAUTH_SCOPES.to_string(),
                expires_at_unix: Utc::now().timestamp() + 3600,
                username: Some("LegacyExile#1".to_string()),
                sub: None,
            };
            save_stored_token(&legacy_path, &tok).expect("save legacy token");
            migrate_legacy_token_file(&legacy_path, &new_path);
            assert!(legacy_path.is_file(), "legacy token file must remain intact");
            assert!(new_path.is_file(), "migrated token file must exist");
            let loaded = load_stored_token(&new_path).expect("migrated DPAPI token must decrypt");
            assert_eq!(loaded, tok);
        }

        let _ = std::fs::remove_dir_all(&root);
    }
}
