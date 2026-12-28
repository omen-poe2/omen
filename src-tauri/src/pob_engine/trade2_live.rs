//! 100% GGG ToS-Safe Rate-Limited Live Trade 2 Rare Listings Client.
//!
//! Safety guarantees:
//! - Strictly public read-only Trade 2 endpoints (`POST /api/trade2/search/poe2/{league}` +
//!   single batched `GET /api/trade2/fetch/{top_6_ids}?query={search_id}`).
//! - ZERO `POESESSID`, ZERO cookies, ZERO authentication headers.
//! - Explicit user-triggered only (never runs automatically on `Ctrl+C` clipboard events).
//! - Honors GGG `X-Rate-Limit-Ip`, `X-Rate-Limit-Ip-State`, and `Retry-After` headers with
//!   proactive 1-slot headroom, minimum 1.2s spacing between searches, and bounded 45s LRU cache.

use super::trade2::percent_encode;
use crate::state::PriceCache;
use chrono::{DateTime, Utc};
use once_cell::sync::Lazy;
use regex::Regex;
use reqwest::header::HeaderMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

const USER_AGENT: &str = concat!(
    "Omen-PoE2-Companion/",
    env!("CARGO_PKG_VERSION"),
    " (contact: https://github.com/omen-poe2/omen)"
);
const SEARCH_MIN_SPACING: Duration = Duration::from_millis(1200);
const FETCH_MIN_SPACING: Duration = Duration::from_millis(350);
const CACHE_TTL: Duration = Duration::from_secs(45);
const CACHE_CAPACITY: usize = 64;
const CANDIDATE_CACHE_CAPACITY: usize = 32;
const MAX_FETCH_IDS: usize = 10;
const MAX_UPGRADE_CANDIDATES: usize = 10;

static GGG_MARKUP_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\[(?:[^|\[\]]*\|)?([^\[\]]+)\]").unwrap());
static GGG_TAG_BRACE_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"<[^>]+>\{([^}]+)\}").unwrap());

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LiveTradeListing {
    pub price: f64,
    pub currency: String,
    pub display: String,
    pub exalted_equiv: Option<f64>,
    pub indexed_at: String,
    pub age_label: String,
    pub seller: String,
    pub corrupted: bool,
    pub ilvl: u32,
    pub item_name: String,
    #[serde(default)]
    pub instant_buyout: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listing_method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub whisper: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_name: Option<String>,
    #[serde(default)]
    pub sanctified: bool,
    #[serde(default)]
    pub sockets: u32,
    #[serde(default)]
    pub quality: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LiveTradeListingsResult {
    pub ok: bool,
    pub league: String,
    pub total: u64,
    pub search_id: String,
    pub trade_url: String,
    pub min_price_display: Option<String>,
    pub median_price_display: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_ex: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub median_ex: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fast_ex: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fair_ex: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub high_ex: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fast_display: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fair_display: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub high_display: Option<String>,
    #[serde(default)]
    pub unique_sellers: usize,
    #[serde(default)]
    pub instant_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fast_tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fair_tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub high_tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_fixer_warning: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used_status: Option<String>,
    pub listings: Vec<LiveTradeListing>,
    pub cached: bool,
    pub rate_limited: bool,
    pub retry_after_sec: Option<u64>,
    pub error: Option<String>,
}

pub type LiveTradePriceCheckResult = LiveTradeListingsResult;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateRule {
    pub max_hits: u32,
    pub period_secs: u64,
    pub penalty_secs: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateState {
    pub current_hits: u32,
    pub period_secs: u64,
    pub active_timeout_secs: u64,
}

/// Parses GGG `X-Rate-Limit-Ip` header values like `"5:10:60,15:60:300,30:300:1800"`.
pub fn parse_rate_rules(header_val: &str) -> Vec<RateRule> {
    header_val
        .split(',')
        .filter_map(|part| {
            let mut it = part.trim().split(':');
            let max_hits = it.next()?.trim().parse::<u32>().ok()?;
            let period_secs = it.next()?.trim().parse::<u64>().ok()?;
            let penalty_secs = it.next()?.trim().parse::<u64>().ok()?;
            Some(RateRule {
                max_hits,
                period_secs,
                penalty_secs,
            })
        })
        .collect()
}

/// Parses GGG `X-Rate-Limit-Ip-State` header values like `"4:10:0,5:60:0,5:300:0"`.
pub fn parse_rate_states(header_val: &str) -> Vec<RateState> {
    header_val
        .split(',')
        .filter_map(|part| {
            let mut it = part.trim().split(':');
            let current_hits = it.next()?.trim().parse::<u32>().ok()?;
            let period_secs = it.next()?.trim().parse::<u64>().ok()?;
            let active_timeout_secs = it.next()?.trim().parse::<u64>().ok()?;
            Some(RateState {
                current_hits,
                period_secs,
                active_timeout_secs,
            })
        })
        .collect()
}

/// Computes a conservative cooldown duration (in seconds) from GGG's rate-limit headers
/// across ALL rules listed in `X-Rate-Limit-Rules` (defaulting to `ip`), honoring fractional
/// `Retry-After` and server-mandated penalty windows up to `1800s` (never truncating GGG bans!).
pub fn compute_cooldown_secs_from_headers(headers: &HeaderMap, status_code: u16) -> u64 {
    let mut server_mandated_secs: u64 = 0;
    let mut heuristic_secs: u64 = 0;

    if let Some(ra_f) = headers
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v > 0.0)
    {
        server_mandated_secs = server_mandated_secs.max(ra_f.ceil() as u64);
    }

    let rule_names: Vec<String> = headers
        .get("x-rate-limit-rules")
        .and_then(|v| v.to_str().ok())
        .map(|s| {
            s.split(',')
                .map(|r| r.trim().to_ascii_lowercase())
                .filter(|r| !r.is_empty())
                .collect::<Vec<_>>()
        })
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| vec!["ip".to_string()]);

    for rule_name in &rule_names {
        let rules_hdr = format!("x-rate-limit-{rule_name}");
        let state_hdr = format!("x-rate-limit-{rule_name}-state");
        let rules_str = headers
            .get(rules_hdr.as_str())
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        let state_str = headers
            .get(state_hdr.as_str())
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if rules_str.is_empty() || state_str.is_empty() {
            continue;
        }
        let rules = parse_rate_rules(rules_str);
        let states = parse_rate_states(state_str);
        for (idx, r) in rules.iter().enumerate() {
            // Match rule to state by exact period_secs first, falling back to positional index
            let state_opt = states
                .iter()
                .find(|s| s.period_secs == r.period_secs)
                .or_else(|| states.get(idx));
            let Some(s) = state_opt else { continue };
            if s.active_timeout_secs > 0 {
                server_mandated_secs = server_mandated_secs.max(s.active_timeout_secs);
            } else if r.max_hits > 0 && s.current_hits >= r.max_hits.saturating_sub(1).max(1) {
                let safe_pause = if s.current_hits >= r.max_hits {
                    r.period_secs.min(60)
                } else {
                    (r.period_secs / r.max_hits.max(1) as u64).clamp(2, 15)
                };
                heuristic_secs = heuristic_secs.max(safe_pause);
            }
        }
    }

    if status_code == 429 {
        server_mandated_secs = server_mandated_secs.max(10);
    }
    server_mandated_secs.min(1800).max(heuristic_secs.min(60))
}

#[derive(Default)]
struct RateBucket {
    next_allowed_at: Option<Instant>,
    blocked_until: Option<Instant>,
}

impl RateBucket {
    fn blocked_remaining_secs(&mut self) -> Option<u64> {
        let now = Instant::now();
        if let Some(bu) = self.blocked_until {
            if bu > now {
                return Some((bu - now).as_secs().max(1));
            }
            self.blocked_until = None;
        }
        None
    }

    fn check_and_reserve(&mut self, min_spacing: Duration) -> Result<(), u64> {
        if let Some(rem) = self.blocked_remaining_secs() {
            return Err(rem);
        }
        let now = Instant::now();
        if let Some(na) = self.next_allowed_at {
            if na > now {
                let rem = (na - now).as_secs().max(1);
                return Err(rem);
            }
        }
        self.next_allowed_at = Some(now + min_spacing);
        Ok(())
    }

    fn apply_cooldown(&mut self, secs: u64) {
        if secs > 0 {
            let until = Instant::now() + Duration::from_secs(secs);
            self.blocked_until = Some(match self.blocked_until {
                Some(prev) if prev > until => prev,
                _ => until,
            });
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Trade2UpgradeCandidate {
    pub id: String,
    pub item_raw: String,
    pub item_name: String,
    #[serde(default)]
    pub raw_name: String,
    pub base_type: String,
    pub rarity: String,
    pub price: f64,
    pub currency: String,
    pub display: String,
    pub exalted_equiv: Option<f64>,
    pub indexed_at: String,
    pub age_label: String,
    pub seller: String,
    #[serde(default)]
    pub account_name: String,
    #[serde(default)]
    pub instant_buyout: bool,
    #[serde(default)]
    pub listing_method: String,
    #[serde(default)]
    pub whisper: String,
    #[serde(default)]
    pub buyout_fee: Option<u64>,
    pub corrupted: bool,
    #[serde(default)]
    pub mirrored: bool,
    #[serde(default)]
    pub sanctified: bool,
    pub ilvl: u32,
    #[serde(default)]
    pub quality: u32,
    pub req_level: u32,
    #[serde(default)]
    pub req_str: u32,
    #[serde(default)]
    pub req_dex: u32,
    #[serde(default)]
    pub req_int: u32,
    pub sockets: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Trade2UpgradeCandidatesResult {
    pub ok: bool,
    pub league: String,
    pub total: u64,
    pub search_id: String,
    pub trade_url: String,
    pub candidates: Vec<Trade2UpgradeCandidate>,
    pub cached: bool,
    pub rate_limited: bool,
    pub retry_after_sec: Option<u64>,
    #[serde(default)]
    pub relaxed_note: Option<String>,
    pub error: Option<String>,
}

struct CachedListingEntry {
    stored_at: Instant,
    result: LiveTradeListingsResult,
}

struct CachedCandidatesEntry {
    stored_at: Instant,
    result: Trade2UpgradeCandidatesResult,
}

#[derive(Default)]
struct Trade2LiveGuard {
    search_bucket: RateBucket,
    fetch_bucket: RateBucket,
    cache_map: HashMap<String, CachedListingEntry>,
    cache_order: VecDeque<String>,
    candidate_cache_map: HashMap<String, CachedCandidatesEntry>,
    candidate_cache_order: VecDeque<String>,
}

impl Trade2LiveGuard {
    fn get_cached(&mut self, key: &str) -> Option<LiveTradeListingsResult> {
        let now = Instant::now();
        if let Some(entry) = self.cache_map.get(key) {
            if now.duration_since(entry.stored_at) <= CACHE_TTL {
                let mut res = entry.result.clone();
                res.cached = true;
                return Some(res);
            }
        }
        // MEDIUM-2 fix: remove expired key from BOTH cache_map AND cache_order so no duplicate keys leak!
        if self.cache_map.remove(key).is_some() {
            self.cache_order.retain(|k| k != key);
        }
        None
    }

    fn put_cached(&mut self, key: String, result: LiveTradeListingsResult) {
        self.cache_order.retain(|k| k != &key);
        while self.cache_order.len() >= CACHE_CAPACITY {
            if let Some(old) = self.cache_order.pop_front() {
                self.cache_map.remove(&old);
            }
        }
        self.cache_order.push_back(key.clone());
        self.cache_map.insert(
            key,
            CachedListingEntry {
                stored_at: Instant::now(),
                result,
            },
        );
    }

    fn get_cached_candidates(&mut self, key: &str) -> Option<Trade2UpgradeCandidatesResult> {
        let now = Instant::now();
        if let Some(entry) = self.candidate_cache_map.get(key) {
            if now.duration_since(entry.stored_at) <= CACHE_TTL {
                let mut res = entry.result.clone();
                res.cached = true;
                return Some(res);
            }
        }
        if self.candidate_cache_map.remove(key).is_some() {
            self.candidate_cache_order.retain(|k| k != key);
        }
        None
    }

    fn put_cached_candidates(&mut self, key: String, result: Trade2UpgradeCandidatesResult) {
        self.candidate_cache_order.retain(|k| k != &key);
        while self.candidate_cache_order.len() >= CANDIDATE_CACHE_CAPACITY {
            if let Some(old) = self.candidate_cache_order.pop_front() {
                self.candidate_cache_map.remove(&old);
            }
        }
        self.candidate_cache_order.push_back(key.clone());
        self.candidate_cache_map.insert(
            key,
            CachedCandidatesEntry {
                stored_at: Instant::now(),
                result,
            },
        );
    }
}

static LIVE_GUARD: Lazy<Mutex<Trade2LiveGuard>> = Lazy::new(|| Mutex::new(Trade2LiveGuard::default()));

/// Converts 1 unit of a PoE 2 Trade 2 currency slug (or display name) into Exalted Orbs,
/// preferring live `PriceCache` rates via `pricing::lookup_currency_ex_sync` and falling back
/// gracefully to offline constants when the cache is unloaded or misses a currency.
pub fn currency_to_exalted_with_cache(cur: &str, cache: Option<&PriceCache>) -> f64 {
    if let Some(pc) = cache {
        if let Some(rate) = crate::pricing::lookup_currency_ex_sync(pc, cur) {
            if rate.is_finite() && rate > 0.0 {
                return rate;
            }
        }
    }
    let div_ex = cache
        .map(|p| if p.divine_price > 1.0 { p.divine_price } else { 300.0 })
        .unwrap_or(300.0);
    let chaos_per_div = cache
        .map(|p| {
            if p.chaos_divine_price > 0.5 {
                p.chaos_divine_price
            } else {
                20.0
            }
        })
        .unwrap_or(20.0);
    match cur.trim().to_ascii_lowercase().as_str() {
        "exalted" | "exalted orb" | "ex" | "exa" => 1.0,
        "divine" | "divine orb" | "div" => div_ex,
        "chaos" | "chaos orb" | "c" => div_ex / chaos_per_div,
        "mirror" | "mirror of kalandra" => div_ex * 1000.0,
        "alchemy" | "alch" | "orb of alchemy" => 0.25,
        "regal" | "regal orb" => 0.3,
        "vaal" | "vaal orb" => 0.5,
        "annul" | "orb of annulment" => 15.0,
        "aug" | "augmentation" | "orb of augmentation" => 0.05,
        "transmute" | "transmutation" | "orb of transmutation" => 0.02,
        _ => 0.0,
    }
}

fn currency_to_exalted(amount: f64, currency: &str, prices: &PriceCache) -> Option<f64> {
    if !amount.is_finite() || amount <= 0.0 {
        return None;
    }
    let rate = currency_to_exalted_with_cache(currency, Some(prices));
    if rate.is_finite() && rate > 0.0 {
        Some(amount * rate)
    } else {
        None
    }
}

fn format_currency_short(amount: f64, currency: &str) -> String {
    let cur_lo = currency.to_ascii_lowercase();
    let short = match cur_lo.as_str() {
        "exalted" => "ex",
        "divine" => "div",
        "chaos" => "c",
        "alchemy" => "alch",
        "regal" => "regal",
        "vaal" => "vaal",
        "annul" => "annul",
        "mirror" => "mirror",
        other => other,
    };
    if amount > 0.0 && amount < 0.005 {
        format!("{:.3} {}", amount, short)
    } else if amount > 0.0 && amount < 0.05 {
        format!("{:.2} {}", amount, short)
    } else if (amount - amount.round()).abs() < 0.05 {
        format!("{:.0} {}", amount.round(), short)
    } else {
        format!("{:.1} {}", amount, short)
    }
}

fn format_exalted_summary(ex: f64, div_ex: f64) -> String {
    if div_ex > 1.0 && ex >= div_ex * 0.9 {
        let div = ex / div_ex;
        if div >= 10.0 {
            format!("{:.0} div", div.round())
        } else {
            format!("{:.1} div", (div * 10.0).round() / 10.0)
        }
    } else if ex >= 10.0 {
        format!("{:.0} ex", ex.round())
    } else {
        format!("{:.1} ex", (ex * 10.0).round() / 10.0)
    }
}

fn format_quick_list_tag(prefix: &str, ex: f64, div_ex: f64) -> String {
    if div_ex > 1.0 && ex >= div_ex * 0.9 {
        let div = ex / div_ex;
        if div >= 10.0 || (div - div.round()).abs() < 0.05 {
            format!("{prefix} {:.0} divine", div.round().max(1.0))
        } else {
            format!("{prefix} {:.1} divine", (div * 10.0).round() / 10.0)
        }
    } else if ex >= 10.0 || (ex - ex.round()).abs() < 0.05 {
        format!("{prefix} {:.0} exalted", ex.round().max(1.0))
    } else {
        format!("{prefix} {:.1} exalted", (ex * 10.0).round() / 10.0)
    }
}

fn percentile_sorted(vals: &[f64], p: f64) -> f64 {
    if vals.is_empty() {
        return 0.0;
    }
    if vals.len() == 1 {
        return vals[0];
    }
    let pos = p.clamp(0.0, 1.0) * (vals.len() - 1) as f64;
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    let frac = pos - lo as f64;
    vals[lo] + frac * (vals[hi] - vals[lo])
}

#[derive(Debug, Clone, Default)]
pub struct MarketValuationSummary {
    pub min_ex: Option<f64>,
    pub median_ex: Option<f64>,
    pub fast_ex: Option<f64>,
    pub fair_ex: Option<f64>,
    pub high_ex: Option<f64>,
    pub min_price_display: Option<String>,
    pub median_price_display: Option<String>,
    pub fast_display: Option<String>,
    pub fair_display: Option<String>,
    pub high_display: Option<String>,
    pub fast_tag: Option<String>,
    pub fair_tag: Option<String>,
    pub high_tag: Option<String>,
    pub unique_sellers: usize,
    pub instant_count: usize,
    pub confidence: Option<String>,
    pub price_fixer_warning: Option<String>,
}

/// Computes robust market valuation with seller deduplication (`account_name`),
/// IQR + `< 0.35 * median` whisper-only price-fixer exclusion, P25/P50/P75 Fast/Fair/High
/// pricing band, Quick-List `~b/o` / `~price` tags, and market confidence scoring.
pub fn compute_market_valuation(
    listings: &[LiveTradeListing],
    div_ex: f64,
) -> MarketValuationSummary {
    let eff_div = if div_ex.is_finite() && div_ex > 1.0 {
        div_ex
    } else {
        300.0
    };

    // 1. Deduplicate by unique seller account_name (keeping cheapest listing per seller;
    //    on exact price tie, prefer instant_buyout so real buyouts are never misclassified as whisper outliers).
    let mut by_seller: HashMap<String, (f64, bool)> = HashMap::new();
    for (idx, l) in listings.iter().enumerate() {
        let Some(ex) = l.exalted_equiv.filter(|v| v.is_finite() && *v > 0.0) else {
            continue;
        };
        let key = l
            .account_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                let s = l.seller.trim();
                (!s.is_empty()).then_some(s)
            })
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_else(|| format!("__anon_{idx}"));

        match by_seller.get_mut(&key) {
            Some(prev) => {
                if ex < prev.0 || ((ex - prev.0).abs() < 1e-9 && l.instant_buyout && !prev.1) {
                    *prev = (ex, l.instant_buyout);
                }
            }
            None => {
                by_seller.insert(key, (ex, l.instant_buyout));
            }
        }
    }

    let mut deduped: Vec<(f64, bool)> = by_seller.into_values().collect();
    deduped.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let unique_sellers = deduped.len();
    let instant_count = deduped.iter().filter(|(_, is_inst)| *is_inst).count();

    if deduped.is_empty() {
        return MarketValuationSummary {
            min_price_display: listings.first().map(|l| l.display.clone()),
            unique_sellers: 0,
            instant_count: 0,
            confidence: Some("low".to_string()),
            ..Default::default()
        };
    }

    let all_ex: Vec<f64> = deduped.iter().map(|(v, _)| *v).collect();
    let mut price_fixer_warning: Option<String> = None;

    // 2. Filter IQR / extreme low whisper-only outliers (n >= 4) and extreme upper troll outliers (n >= 5)
    let clean_ex: Vec<f64> = if deduped.len() >= 4 {
        let raw_med = percentile_sorted(&all_ex, 0.50);
        let raw_q1 = percentile_sorted(&all_ex, 0.25);
        let raw_q3 = percentile_sorted(&all_ex, 0.75);
        let iqr = (raw_q3 - raw_q1).max(0.0);
        let lower_fence = raw_q1 - 1.5 * iqr;
        let upper_fence = raw_q3 + 3.0 * iqr;
        let check_upper = deduped.len() >= 5;

        let mut low_whisper_excluded = false;
        let kept: Vec<f64> = deduped
            .iter()
            .filter(|&&(ex, is_instant)| {
                if check_upper {
                    let is_extreme_high = (iqr > 0.0 && ex > upper_fence)
                        || (iqr == 0.0 && raw_med > 0.0 && ex > raw_med * 4.0);
                    if is_extreme_high {
                        return false;
                    }
                }
                if is_instant {
                    return true;
                }
                let is_extreme_low = ex < 0.35 * raw_med
                    || (iqr > 0.0 && ex < lower_fence && ex < 0.55 * raw_med);
                if is_extreme_low {
                    low_whisper_excluded = true;
                }
                !is_extreme_low
            })
            .map(|(v, _)| *v)
            .collect();

        if kept.len() >= 2 && kept.len() < deduped.len() {
            if low_whisper_excluded {
                price_fixer_warning =
                    Some("Low whisper outlier(s) excluded from estimate".to_string());
            }
            kept
        } else {
            all_ex
        }
    } else {
        all_ex
    };

    let round_ex = |v: f64| {
        if v < 1.0 {
            (v * 1000.0).round() / 1000.0
        } else {
            (v * 10.0).round() / 10.0
        }
    };
    let min_v = clean_ex[0];
    let fast_v = percentile_sorted(&clean_ex, 0.25);
    let fair_v = percentile_sorted(&clean_ex, 0.50);
    let high_v = percentile_sorted(&clean_ex, 0.75);

    let clean_n = clean_ex.len();
    let spread = if fast_v > 0.0 { high_v / fast_v } else { 999.0 };
    let confidence = if clean_n >= 5 && spread <= 2.2 {
        "high"
    } else if clean_n >= 3 {
        "medium"
    } else {
        "low"
    };

    MarketValuationSummary {
        min_ex: Some(round_ex(min_v)),
        median_ex: Some(round_ex(fair_v)),
        fast_ex: Some(round_ex(fast_v)),
        fair_ex: Some(round_ex(fair_v)),
        high_ex: Some(round_ex(high_v)),
        min_price_display: Some(format_exalted_summary(min_v, eff_div)),
        median_price_display: Some(format_exalted_summary(fair_v, eff_div)),
        fast_display: Some(format_exalted_summary(fast_v, eff_div)),
        fair_display: Some(format_exalted_summary(fair_v, eff_div)),
        high_display: Some(format_exalted_summary(high_v, eff_div)),
        fast_tag: Some(format_quick_list_tag("~b/o", fast_v, eff_div)),
        fair_tag: Some(format_quick_list_tag("~b/o", fair_v, eff_div)),
        high_tag: Some(format_quick_list_tag("~price", high_v, eff_div)),
        unique_sellers,
        instant_count,
        confidence: Some(confidence.to_string()),
        price_fixer_warning,
    }
}

fn extract_quality_from_trade_item(item: &Value) -> u32 {
    let Some(props) = item["properties"].as_array() else {
        return 0;
    };
    for prop in props {
        let pname = escape_ggg_string(prop["name"].as_str().unwrap_or(""));
        if pname == "Quality" {
            if let Some(raw_v) = prop.pointer("/values/0/0").and_then(|v| v.as_str()) {
                let cleaned = clean_prop_val(raw_v);
                let digits: String = cleaned
                    .trim_start_matches('+')
                    .trim_end_matches('%')
                    .trim()
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect();
                if let Ok(q) = digits.parse::<u32>() {
                    return q;
                }
            }
        }
    }
    0
}

fn extract_icon_url_from_trade_item(item: &Value) -> Option<String> {
    item["icon"]
        .as_str()
        .map(str::trim)
        .filter(|s| s.starts_with("https://"))
        .map(String::from)
}

fn format_age_label(iso: &str) -> String {
    if let Ok(dt) = DateTime::parse_from_rfc3339(iso) {
        let secs = (Utc::now() - dt.with_timezone(&Utc)).num_seconds().max(0);
        if secs < 60 {
            return format!("{}s ago", secs);
        }
        let mins = secs / 60;
        if mins < 60 {
            return format!("{}m ago", mins);
        }
        let hrs = mins / 60;
        if hrs < 48 {
            return format!("{}h ago", hrs);
        }
        return format!("{}d ago", hrs / 24);
    }
    String::new()
}

/// Executes a strictly public, rate-limited PoE 2 Trade 2 rare-listing lookup (up to 10 items
/// in a single GGG batch fetch). Automatically falls back from `"securable"` (Instant Buyout) to
/// `"available"` ONLY when `"securable"` returns 0 matches, and surfaces `usedStatus` + robust
/// seller-deduped IQR Fast/Fair/High valuation & Quick-List stash tags.
pub async fn fetch_live_trade2_listings(
    client: &reqwest::Client,
    league: &str,
    query_json: &Value,
    fallback_trade_url: &str,
    prices: &PriceCache,
) -> LiveTradeListingsResult {
    let league = league.trim();
    let initial_status = query_json
        .pointer("/query/status/option")
        .and_then(|v| v.as_str())
        .unwrap_or("available")
        .to_string();
    let cache_key = format!("{}::{}", league.to_ascii_lowercase(), query_json);

    let err_res = |trade_url: String,
                   total: u64,
                   search_id: String,
                   used_status: Option<String>,
                   rl: bool,
                   ra: Option<u64>,
                   msg: String| {
        LiveTradeListingsResult {
            ok: false,
            league: league.to_string(),
            total,
            search_id,
            trade_url,
            used_status,
            rate_limited: rl,
            retry_after_sec: ra,
            error: Some(msg),
            ..Default::default()
        }
    };

    // 1. Check 45s cache, ensure fetch bucket isn't already in cooldown, and reserve search slot
    // (lock released BEFORE any network I/O!)
    {
        let mut guard = LIVE_GUARD.lock().await;
        if let Some(hit) = guard.get_cached(&cache_key) {
            return hit;
        }
        if let Some(wait_sec) = guard.fetch_bucket.blocked_remaining_secs() {
            return err_res(
                fallback_trade_url.to_string(),
                0,
                String::new(),
                Some(initial_status),
                true,
                Some(wait_sec),
                format!("Trade 2 fetch cooldown ({wait_sec}s) — click Open Trade 2 or retry shortly"),
            );
        }
        if let Err(wait_sec) = guard.search_bucket.check_and_reserve(SEARCH_MIN_SPACING) {
            return err_res(
                fallback_trade_url.to_string(),
                0,
                String::new(),
                Some(initial_status),
                true,
                Some(wait_sec),
                format!(
                    "Trade 2 rate-limit cooldown ({wait_sec}s) — click Open Trade 2 or retry shortly"
                ),
            );
        }
    }

    let search_url = format!(
        "https://www.pathofexile.com/api/trade2/search/poe2/{}",
        percent_encode(league)
    );

    let mut active_query = query_json.clone();
    let mut used_status = initial_status.clone();
    let mut search_val_opt: Option<Value> = None;

    for attempt in 0..2 {
        if attempt > 0 {
            let wait_ms = {
                let mut guard = LIVE_GUARD.lock().await;
                match guard.search_bucket.check_and_reserve(SEARCH_MIN_SPACING) {
                    Ok(()) => 0u64,
                    Err(w) if w <= 4 => w * 1000 + 150,
                    Err(_) => break,
                }
            };
            if wait_ms > 0 {
                tokio::time::sleep(Duration::from_millis(wait_ms)).await;
                let mut guard = LIVE_GUARD.lock().await;
                if guard
                    .search_bucket
                    .check_and_reserve(SEARCH_MIN_SPACING)
                    .is_err()
                {
                    break;
                }
            }
        }

        let search_resp = match client
            .post(&search_url)
            .header("User-Agent", USER_AGENT)
            .header("Accept", "application/json")
            .timeout(Duration::from_secs(10))
            .json(&active_query)
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                return err_res(
                    fallback_trade_url.to_string(),
                    0,
                    String::new(),
                    Some(used_status),
                    false,
                    None,
                    format!("Trade 2 search request failed: {e}"),
                );
            }
        };

        let status = search_resp.status().as_u16();
        let cooldown = compute_cooldown_secs_from_headers(search_resp.headers(), status);
        {
            let mut guard = LIVE_GUARD.lock().await;
            guard.search_bucket.apply_cooldown(cooldown);
        }

        if status == 429 {
            return err_res(
                fallback_trade_url.to_string(),
                0,
                String::new(),
                Some(used_status),
                true,
                Some(cooldown.max(5)),
                format!("GGG Trade 2 rate limit (HTTP 429, wait {}s)", cooldown.max(5)),
            );
        }

        if !search_resp.status().is_success() {
            let err_body = search_resp.text().await.unwrap_or_default();
            let snippet: String = err_body.chars().take(160).collect();
            return err_res(
                fallback_trade_url.to_string(),
                0,
                String::new(),
                Some(used_status),
                false,
                None,
                format!("Trade 2 search HTTP {status}: {snippet}"),
            );
        }

        let sv: Value = match search_resp.json().await {
            Ok(v) => v,
            Err(e) => {
                return err_res(
                    fallback_trade_url.to_string(),
                    0,
                    String::new(),
                    Some(used_status),
                    false,
                    None,
                    format!("Invalid Trade 2 search JSON: {e}"),
                );
            }
        };

        let tot = sv["total"].as_u64().unwrap_or(0);
        let has_results = sv["result"]
            .as_array()
            .map(|a| !a.is_empty())
            .unwrap_or(false);
        if attempt == 0 && (tot == 0 || !has_results) && used_status == "securable" {
            // Fall back cleanly to "available" ONLY when "securable" returns 0 matches!
            if let Some(qobj) = active_query.get_mut("query").and_then(|v| v.as_object_mut()) {
                qobj.insert("status".to_string(), serde_json::json!({ "option": "available" }));
                used_status = "available".to_string();
                search_val_opt = Some(sv);
                continue;
            }
        }
        search_val_opt = Some(sv);
        break;
    }

    let search_val = match search_val_opt {
        Some(v) => v,
        None => {
            return err_res(
                fallback_trade_url.to_string(),
                0,
                String::new(),
                Some(used_status),
                false,
                None,
                "Trade 2 search failed to return a response".to_string(),
            );
        }
    };

    let search_id = search_val["id"].as_str().unwrap_or("").to_string();
    let total = search_val["total"].as_u64().unwrap_or(0);
    let direct_trade_url = if !search_id.is_empty() {
        format!(
            "https://www.pathofexile.com/trade2/search/poe2/{}/{}",
            percent_encode(league),
            percent_encode(&search_id)
        )
    } else {
        fallback_trade_url.to_string()
    };

    let ids: Vec<String> = search_val["result"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str())
                .filter(|s| {
                    !s.is_empty()
                        && s.len() <= 80
                        && s.chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                })
                .take(MAX_FETCH_IDS)
                .map(|s| s.to_string())
                .collect()
        })
        .unwrap_or_default();

    if ids.is_empty() {
        let empty_res = LiveTradeListingsResult {
            ok: true,
            league: league.to_string(),
            total,
            search_id,
            trade_url: direct_trade_url,
            used_status: Some(used_status),
            confidence: Some("low".to_string()),
            ..Default::default()
        };
        let mut guard = LIVE_GUARD.lock().await;
        guard.put_cached(cache_key, empty_res.clone());
        return empty_res;
    }

    // 2. Reserve fetch bucket slot (separate GGG rule bucket!)
    {
        let mut guard = LIVE_GUARD.lock().await;
        if let Err(wait_sec) = guard.fetch_bucket.check_and_reserve(FETCH_MIN_SPACING) {
            return LiveTradeListingsResult {
                ok: true,
                league: league.to_string(),
                total,
                search_id,
                trade_url: direct_trade_url,
                used_status: Some(used_status),
                rate_limited: true,
                retry_after_sec: Some(wait_sec),
                error: Some(format!(
                    "Found {total} matches (fetch cooldown {wait_sec}s — click Open Trade 2 to view)"
                )),
                ..Default::default()
            };
        }
    }

    let fetch_url = format!(
        "https://www.pathofexile.com/api/trade2/fetch/{}?query={}&realm=poe2",
        ids.join(","),
        percent_encode(&search_id)
    );
    let fetch_resp = match client
        .get(&fetch_url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/json")
        .timeout(Duration::from_secs(10))
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            return err_res(
                direct_trade_url,
                total,
                search_id,
                Some(used_status),
                false,
                None,
                format!("Trade 2 fetch failed: {e}"),
            );
        }
    };

    let fetch_status = fetch_resp.status().as_u16();
    let fetch_cd = compute_cooldown_secs_from_headers(fetch_resp.headers(), fetch_status);
    {
        let mut guard = LIVE_GUARD.lock().await;
        guard.fetch_bucket.apply_cooldown(fetch_cd);
    }

    if fetch_status == 429 || !fetch_resp.status().is_success() {
        return err_res(
            direct_trade_url,
            total,
            search_id,
            Some(used_status),
            fetch_status == 429,
            if fetch_status == 429 {
                Some(fetch_cd.max(5))
            } else {
                None
            },
            format!("Trade 2 fetch HTTP {fetch_status} ({total} matches found)"),
        );
    }

    let fetch_val: Value = match fetch_resp.json().await {
        Ok(v) => v,
        Err(e) => {
            return err_res(
                direct_trade_url,
                total,
                search_id,
                Some(used_status),
                false,
                None,
                format!("Invalid Trade 2 fetch JSON: {e}"),
            );
        }
    };

    let query_is_securable = used_status == "securable";
    let mut listings = Vec::new();
    if let Some(arr) = fetch_val["result"].as_array() {
        for entry in arr {
            let price_obj = &entry["listing"]["price"];
            let amount = match price_obj["amount"].as_f64() {
                Some(a) if a.is_finite() && a > 0.0 => a,
                _ => continue,
            };
            let currency = price_obj["currency"].as_str().unwrap_or("").to_string();
            let ex_eq = currency_to_exalted(amount, &currency, prices);
            let indexed_at = entry["listing"]["indexed"]
                .as_str()
                .unwrap_or("")
                .to_string();
            let account_name = entry["listing"]["account"]["name"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from);
            let seller = entry["listing"]["account"]["lastCharacterName"]
                .as_str()
                .or_else(|| entry["listing"]["account"]["name"].as_str())
                .unwrap_or("")
                .to_string();
            let listing_method = entry["listing"]["method"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from);
            let buyout_fee = entry["listing"]["fee"].as_u64();
            let instant_buyout = query_is_securable
                || listing_method
                    .as_deref()
                    .map(|m| {
                        m.eq_ignore_ascii_case("buyout") || m.eq_ignore_ascii_case("securable")
                    })
                    .unwrap_or(false)
                || buyout_fee.map(|f| f > 0).unwrap_or(false);
            let whisper = entry["listing"]["whisper"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from);
            let item = &entry["item"];
            let name = item["name"].as_str().unwrap_or("").trim();
            let btype = item["typeLine"].as_str().unwrap_or("").trim();
            let item_name = if !name.is_empty() && !btype.is_empty() {
                format!("{name} {btype}")
            } else if !btype.is_empty() {
                btype.to_string()
            } else {
                name.to_string()
            };
            let sanctified = item["sanctified"].as_bool().unwrap_or(false);
            let sockets = item["sockets"]
                .as_array()
                .map(|a| a.len() as u32)
                .unwrap_or(0);
            let quality = extract_quality_from_trade_item(item);
            let icon_url = extract_icon_url_from_trade_item(item);

            listings.push(LiveTradeListing {
                price: amount,
                display: format_currency_short(amount, &currency),
                currency,
                exalted_equiv: ex_eq,
                age_label: format_age_label(&indexed_at),
                indexed_at,
                seller,
                corrupted: item["corrupted"].as_bool().unwrap_or(false),
                ilvl: item["ilvl"].as_u64().unwrap_or(0) as u32,
                item_name,
                instant_buyout,
                listing_method,
                whisper,
                account_name,
                sanctified,
                sockets,
                quality,
                icon_url,
            });
        }
    }

    let div_ex = if prices.divine_price.is_finite() && prices.divine_price > 1.0 {
        prices.divine_price
    } else {
        300.0
    };
    let val = compute_market_valuation(&listings, div_ex);
    for l in &mut listings {
        l.exalted_equiv = l.exalted_equiv.map(|v| {
            if v < 1.0 {
                (v * 1000.0).round() / 1000.0
            } else {
                (v * 10.0).round() / 10.0
            }
        });
    }

    let result = LiveTradeListingsResult {
        ok: true,
        league: league.to_string(),
        total,
        search_id,
        trade_url: direct_trade_url,
        min_price_display: val.min_price_display,
        median_price_display: val.median_price_display,
        min_ex: val.min_ex,
        median_ex: val.median_ex,
        fast_ex: val.fast_ex,
        fair_ex: val.fair_ex,
        high_ex: val.high_ex,
        fast_display: val.fast_display,
        fair_display: val.fair_display,
        high_display: val.high_display,
        unique_sellers: val.unique_sellers,
        instant_count: val.instant_count,
        confidence: val.confidence,
        fast_tag: val.fast_tag,
        fair_tag: val.fair_tag,
        high_tag: val.high_tag,
        price_fixer_warning: val.price_fixer_warning,
        used_status: Some(used_status),
        listings,
        cached: false,
        rate_limited: false,
        retry_after_sec: None,
        error: None,
    };

    {
        let mut guard = LIVE_GUARD.lock().await;
        guard.put_cached(cache_key, result.clone());
    }

    result
}

/// Cleans GGG PoE 2 Trade 2 inline glossary markup (`[Fire|Fire Resistance]` -> `Fire Resistance`,
/// `[Energy Shield]` -> `Energy Shield`, `<tag>{Text}` -> `Text`), matching PoB2's `escapeGGGString`.
pub fn escape_ggg_string(raw: &str) -> String {
    let mut s = GGG_TAG_BRACE_RE.replace_all(raw, "$1").into_owned();
    for _ in 0..3 {
        let next = GGG_MARKUP_RE.replace_all(&s, "$1").into_owned();
        if next == s {
            break;
        }
        s = next;
    }
    s.trim().to_string()
}

fn clean_prop_val(raw: &str) -> String {
    raw.replace("(augmented)", "")
        .replace("(unmet)", "")
        .trim()
        .to_string()
}

fn decode_trade_rarity(item: &Value) -> Option<&'static str> {
    if let Some(r) = item["rarity"].as_str().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        return match r.to_ascii_lowercase().as_str() {
            "normal" => Some("Normal"),
            "magic" => Some("Magic"),
            "rare" => Some("Rare"),
            "unique" => Some("Unique"),
            "relic" => Some("Relic"),
            _ => None,
        };
    }
    // PoE 2 frameType mapping matching ImportTab.lua:1328 (0..3, 9..14)
    match item["frameType"].as_u64() {
        Some(0 | 11) => Some("Normal"),
        Some(1 | 12) => Some("Magic"),
        Some(2 | 13) => Some("Rare"),
        Some(3 | 14) => Some("Unique"),
        Some(9 | 10) => Some("Relic"),
        _ => None,
    }
}

struct TradeItemReqs {
    level: u32,
    str_req: u32,
    dex_req: u32,
    int_req: u32,
}

fn extract_reqs_from_trade_item(item: &Value) -> TradeItemReqs {
    let mut out = TradeItemReqs {
        level: 0,
        str_req: 0,
        dex_req: 0,
        int_req: 0,
    };
    if let Some(reqs) = item["requirements"].as_array() {
        for r in reqs {
            let name = escape_ggg_string(r["name"].as_str().unwrap_or(""));
            let val_u32 = r
                .pointer("/values/0/0")
                .and_then(|v| v.as_str())
                .and_then(|s| {
                    let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
                    digits.parse::<u32>().ok()
                })
                .unwrap_or(0);
            match name.to_ascii_lowercase().as_str() {
                "level" => out.level = val_u32,
                "str" | "strength" => out.str_req = val_u32,
                "dex" | "dexterity" => out.dex_req = val_u32,
                "int" | "intelligence" => out.int_req = val_u32,
                _ => {}
            }
        }
    }
    out
}

fn is_valid_pob_line_flag(flag: &str) -> bool {
    matches!(
        flag,
        "fractured"
            | "crafted"
            | "desecrated"
            | "mutated"
            | "enchant"
            | "rune"
            | "implicit"
            | "scourge"
            | "crucible"
            | "synthesised"
            | "exarch"
            | "eater"
            | "custom"
            | "corrupted"
    )
}

fn collect_trade_mod_lines(arr: Option<&Vec<Value>>, prefix: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Some(items) = arr else {
        return out;
    };
    for entry in items {
        let (desc, flag_tags) = if let Some(s) = entry.as_str() {
            (s, String::new())
        } else if let Some(obj) = entry.as_object() {
            let d = obj
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let mut tags = String::new();
            if let Some(flags) = obj.get("flags").and_then(|v| v.as_object()) {
                for (k, v) in flags {
                    if v.as_bool() == Some(true) && is_valid_pob_line_flag(k.as_str()) {
                        let tag = format!("{{{k}}}");
                        if !prefix.contains(&tag) {
                            tags.push_str(&tag);
                        }
                    }
                }
            }
            (d, tags)
        } else {
            continue;
        };
        let cleaned = escape_ggg_string(desc);
        for sub in cleaned.split('\n') {
            let t = sub.trim();
            if !t.is_empty() {
                out.push((t.to_string(), format!("{prefix}{flag_tags}{t}")));
            }
        }
    }
    out
}

/// Reconstructs PoE 2 PoB2-native item text from an official `/api/trade2/fetch` `item` JSON object
/// (1:1 parity with PoB2's `TradeQueryRequests.lua` + `ImportTab.lua` + `Item.lua`, including
/// `grantedSkills`, Jewel `"J"` vs Rune `"S"` sockets, `Runic Ward`, `duplicated`, full `frameType`
/// 0..14, `Requires: Level L, S Str, D Dex, I Int` + weapon properties for duplicate-base resolution,
/// and `{implicit}` tagging with `Implicits: 0` so multi-line implicits never shift explicits!).
pub fn reconstruct_poe2_item_text_from_trade_json(item: &Value) -> Option<String> {
    // Never simulate unidentified items (missing explicit mods)
    if item["identified"].as_bool() == Some(false) {
        return None;
    }

    let rarity = decode_trade_rarity(item)?;

    let name = escape_ggg_string(item["name"].as_str().unwrap_or(""));
    let type_line = escape_ggg_string(
        item["typeLine"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| item["baseType"].as_str())
            .unwrap_or(""),
    );
    if type_line.is_empty() {
        return None;
    }

    let mut lines: Vec<String> = Vec::with_capacity(28);
    lines.push(format!("Rarity: {rarity}"));
    if !name.is_empty() {
        lines.push(name);
    }
    lines.push(type_line);

    let mut armour = None;
    let mut evasion = None;
    let mut es = None;
    let mut ward = None;
    let mut spirit = None;
    let mut charm_slots = None;
    let mut quality = None;
    let mut catalyst_quality: Option<(String, String)> = None;
    let mut radius = None;
    let mut limit = None;
    let mut phys_dmg = None;
    let mut crit_chance = None;
    let mut aps = None;

    if let Some(props) = item["properties"].as_array() {
        for prop in props {
            let pname = escape_ggg_string(prop["name"].as_str().unwrap_or(""));
            let val_opt = prop
                .pointer("/values/0/0")
                .and_then(|v| v.as_str())
                .map(clean_prop_val)
                .filter(|s| !s.is_empty());
            let Some(val) = val_opt else { continue };
            match pname.as_str() {
                "Armour" => armour = Some(val),
                "Evasion Rating" | "Evasion" => evasion = Some(val),
                "Energy Shield" => es = Some(val),
                "Runic Ward" | "Ward" => ward = Some(val),
                "Spirit" => spirit = Some(val),
                "Charm Slots" => charm_slots = Some(val),
                "Physical Damage" => phys_dmg = Some(val),
                "Critical Hit Chance" => crit_chance = Some(val),
                "Attacks per Second" => aps = Some(val),
                "Quality" => {
                    let q = val.trim_start_matches('+').trim_end_matches('%').trim();
                    if !q.is_empty() {
                        quality = Some(q.to_string());
                    }
                }
                "Radius" => radius = Some(val),
                "Limited to" => limit = Some(val),
                _ if pname.starts_with("Quality (") && pname.ends_with("Modifiers)") => {
                    let q_num = val.trim_start_matches('+').trim_end_matches('%').trim();
                    if !q_num.is_empty() && q_num.chars().all(|c| c.is_ascii_digit()) {
                        catalyst_quality = Some((pname, format!("+{q_num}%")));
                    }
                }
                _ => {}
            }
        }
    }

    if let Some(v) = charm_slots {
        lines.push(format!("Charm Slots: {v}"));
    }
    if let Some(v) = spirit {
        lines.push(format!("Spirit: {v}"));
    }
    if let Some(v) = armour {
        lines.push(format!("Armour: {v}"));
    }
    if let Some(v) = evasion {
        lines.push(format!("Evasion: {v}"));
    }
    if let Some(v) = es {
        lines.push(format!("Energy Shield: {v}"));
    }
    if let Some(v) = ward {
        lines.push(format!("Runic Ward: {v}"));
    }
    if let Some(v) = phys_dmg {
        lines.push(format!("Physical Damage: {v}"));
    }
    if let Some(v) = crit_chance {
        lines.push(format!("Critical Hit Chance: {v}"));
    }
    if let Some(v) = aps {
        lines.push(format!("Attacks per Second: {v}"));
    }
    if let Some(ilvl) = item["ilvl"].as_u64() {
        lines.push(format!("Item Level: {ilvl}"));
    }
    if let Some(q) = quality {
        lines.push(format!("Quality: {q}"));
    }
    if let Some((cat_name, cat_val)) = catalyst_quality {
        lines.push(format!("{cat_name}: {cat_val}"));
    }
    if let Some(sockets) = item["sockets"].as_array() {
        if !sockets.is_empty() {
            let sock_tokens: Vec<&str> = sockets
                .iter()
                .take(6)
                .map(|s| {
                    if s["type"].as_str().map(|t| t.eq_ignore_ascii_case("jewel")).unwrap_or(false) {
                        "J"
                    } else {
                        "S"
                    }
                })
                .collect();
            lines.push(format!("Sockets: {}", sock_tokens.join(" ")));
        }
    }
    // Emit `Rune: <baseType>` lines from `socketedItems` right after `Sockets: ...` (matching
    // ImportTab.lua:1726-1740, skipping Jewel sockets) so PoB2 Item.lua sets `canRebuildRunes = true`
    // and never double-scales augment effects.
    if let Some(socketed) = item["socketedItems"].as_array() {
        let sockets_arr = item["sockets"].as_array();
        for si in socketed {
            let is_jewel_socket = si["socket"]
                .as_u64()
                .and_then(|idx| sockets_arr.and_then(|arr| arr.get(idx as usize)))
                .and_then(|s| s["type"].as_str())
                .map(|t| t.eq_ignore_ascii_case("jewel"))
                .unwrap_or(false);
            if is_jewel_socket {
                continue;
            }
            let bt = escape_ggg_string(
                si["baseType"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| si["typeLine"].as_str())
                    .unwrap_or(""),
            );
            if bt.is_empty() {
                continue;
            }
            let bt_lo = bt.to_ascii_lowercase();
            if matches!(bt_lo.as_str(), "diamond" | "emerald" | "ruby" | "sapphire")
                || bt_lo.starts_with("time-lost ")
                || bt_lo.contains("jewel")
            {
                continue;
            }
            lines.push(format!("Rune: {bt}"));
        }
    }
    // Emit `Requires: Level L, S Str, D Dex, I Int` matching Item.lua:853-860 so duplicate bases resolve accurately!
    let reqs = extract_reqs_from_trade_item(item);
    if reqs.level > 0 || reqs.str_req > 0 || reqs.dex_req > 0 || reqs.int_req > 0 {
        let mut parts = Vec::new();
        parts.push(format!("Level {}", reqs.level));
        if reqs.str_req > 0 {
            parts.push(format!("{} Str", reqs.str_req));
        }
        if reqs.dex_req > 0 {
            parts.push(format!("{} Dex", reqs.dex_req));
        }
        if reqs.int_req > 0 {
            parts.push(format!("{} Int", reqs.int_req));
        }
        lines.push(format!("Requires: {}", parts.join(", ")));
    }
    if let Some(v) = radius {
        lines.push(format!("Radius: {v}"));
    }
    if let Some(v) = limit {
        lines.push(format!("Limited to: {v}"));
    }

    // Granted Skills (Sceptres, Staves, Wands, Shields, Uniques — ImportTab.lua:1643-1654)
    let mut granted_skill_lines: Vec<String> = Vec::new();
    if let Some(gs_arr) = item["grantedSkills"].as_array() {
        for gs in gs_arr {
            let gname = escape_ggg_string(gs["name"].as_str().unwrap_or("Grants Skill"));
            if let Some(gval) = gs
                .pointer("/values/0/0")
                .and_then(|v| v.as_str())
                .map(escape_ggg_string)
                .filter(|s| !s.is_empty())
            {
                granted_skill_lines.push(format!("{{implicit}}{gname}: {gval}"));
            }
        }
    }

    let enchant_lines = collect_trade_mod_lines(item["enchantMods"].as_array(), "{enchant}");
    let rune_lines = collect_trade_mod_lines(item["runeMods"].as_array(), "{enchant}{rune}");
    let implicit_lines = collect_trade_mod_lines(item["implicitMods"].as_array(), "{implicit}");
    let fractured_lines = collect_trade_mod_lines(item["fracturedMods"].as_array(), "{fractured}");
    let desecrated_lines =
        collect_trade_mod_lines(item["desecratedMods"].as_array(), "{desecrated}");
    let crafted_lines = collect_trade_mod_lines(item["craftedMods"].as_array(), "{crafted}");
    let mutated_lines = collect_trade_mod_lines(item["mutatedMods"].as_array(), "{mutated}");
    let explicit_lines = collect_trade_mod_lines(item["explicitMods"].as_array(), "");

    // Gate #3 L1: Use `Implicits: 0` + explicit `{implicit}` / `{enchant}` / `{enchant}{rune}` tags
    // so PoB2 Item.lua's multi-line implicit combiner NEVER shifts the first explicit into implicits!
    lines.push("Implicits: 0".to_string());
    lines.extend(granted_skill_lines);
    lines.extend(enchant_lines.into_iter().map(|(_, full)| full));
    lines.extend(rune_lines.into_iter().map(|(_, full)| full));
    lines.extend(implicit_lines.into_iter().map(|(_, full)| full));

    // Track specialized (fractured/desecrated/crafted/mutated) lines as a multiset so GGG duplicating
    // them inside `explicitMods` is skipped cleanly while identical pure+hybrid lines inside
    // `explicitMods` itself are never dropped.
    let mut specialized_counts: HashMap<String, usize> = HashMap::new();
    for (plain, full) in fractured_lines
        .into_iter()
        .chain(desecrated_lines)
        .chain(crafted_lines)
        .chain(mutated_lines)
    {
        *specialized_counts.entry(plain).or_insert(0) += 1;
        lines.push(full);
    }
    for (plain, full) in explicit_lines {
        if let Some(cnt) = specialized_counts.get_mut(&plain) {
            if *cnt > 0 {
                *cnt -= 1;
                continue;
            }
        }
        lines.push(full);
    }

    if item["mirrored"].as_bool() == Some(true) || item["duplicated"].as_bool() == Some(true) {
        lines.push("Mirrored".to_string());
    }
    if item["doubleCorrupted"].as_bool() == Some(true) {
        lines.push("Twice Corrupted".to_string());
    } else if item["corrupted"].as_bool() == Some(true) {
        lines.push("Corrupted".to_string());
    }
    if item["sanctified"].as_bool() == Some(true) {
        lines.push("Sanctified".to_string());
    }

    Some(lines.join("\n"))
}

/// Pure relaxation step for 0-match Trade 2 search queries (v8.7.0 Bug 5 fix):
/// - `count` group with `min >= 2`: lowers `min` to `1` (or `min - 1` when `>= 3`).
/// - `and` group with numeric bounds: lowers `min` / raises negative `max` by ~20%.
/// - `and` group with `>= 3` un-numbered filters: converts to `count` with `min = (n - 1).max(2)`.
/// - `and` group with `1..=2` un-numbered filters: converts to `count` with `min = 1`.
/// ALWAYS preserves `status`, `base_type`, `category`, `req_filters`, and `trade_filters`.
pub fn try_relax_zero_result_query(active_query: &mut Value) -> Option<String> {
    let group_type = active_query
        .pointer("/query/stats/0/type")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    if group_type == "count" {
        let cur_min = active_query
            .pointer("/query/stats/0/value/min")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        if cur_min >= 2 {
            let next_min = if cur_min >= 3 { cur_min - 1 } else { 1 };
            if let Some(vobj) = active_query
                .pointer_mut("/query/stats/0/value")
                .and_then(|v| v.as_object_mut())
            {
                vobj.insert("min".to_string(), serde_json::json!(next_min));
                return Some(format!(
                    "Strict {cur_min}+ mod match had 0 listings - auto-relaxed to {next_min}+ mod (kept Instant Buyout, level & budget)."
                ));
            }
        }
    } else if group_type == "and" {
        let mut relaxed_nums = false;
        let mut filter_count = 0usize;
        if let Some(farr) = active_query
            .pointer_mut("/query/stats/0/filters")
            .and_then(|v| v.as_array_mut())
        {
            filter_count = farr.len();
            for f in farr.iter_mut() {
                if let Some(vobj) = f.get_mut("value").and_then(|v| v.as_object_mut()) {
                    if let Some(mn) = vobj.get("min").and_then(|v| v.as_f64()) {
                        if mn > 1.0 {
                            let next_mn = if mn <= 5.0 {
                                (mn - 1.0).max(1.0)
                            } else {
                                (mn * 0.80).floor().max(1.0)
                            };
                            if next_mn < mn {
                                vobj.insert("min".to_string(), serde_json::json!(next_mn));
                                relaxed_nums = true;
                            }
                        }
                    }
                    if let Some(mx) = vobj.get("max").and_then(|v| v.as_f64()) {
                        if mx < -1.0 {
                            let next_mx = (mx * 0.80).ceil().min(-1.0);
                            if next_mx > mx {
                                vobj.insert("max".to_string(), serde_json::json!(next_mx));
                                relaxed_nums = true;
                            }
                        }
                    }
                }
            }
        }
        if relaxed_nums {
            return Some(
                "0 exact-roll listings - auto-relaxed requested mod minimums by ~20% (kept Instant Buyout, level & budget)."
                    .to_string(),
            );
        } else if filter_count >= 3 {
            let target_min = (filter_count - 1).max(2);
            if let Some(sobj) = active_query
                .pointer_mut("/query/stats/0")
                .and_then(|v| v.as_object_mut())
            {
                sobj.insert("type".to_string(), serde_json::json!("count"));
                sobj.insert("value".to_string(), serde_json::json!({ "min": target_min }));
                return Some(format!(
                    "0 listings matched all {filter_count} requested mods together - auto-relaxed to matching any {target_min} of {filter_count} (kept Instant Buyout, level & budget)."
                ));
            }
        } else if filter_count >= 1 {
            if let Some(sobj) = active_query
                .pointer_mut("/query/stats/0")
                .and_then(|v| v.as_object_mut())
            {
                sobj.insert("type".to_string(), serde_json::json!("count"));
                sobj.insert("value".to_string(), serde_json::json!({ "min": 1 }));
                return Some(if filter_count == 2 {
                    "0 listings matched both requested mods together - auto-relaxed to matching at least 1 of 2 (kept Instant Buyout, level & budget).".to_string()
                } else {
                    "0 listings matched the strict mod group - auto-relaxed to count min: 1 (kept Instant Buyout, level & budget).".to_string()
                });
            }
        }
    }
    None
}

/// Resolves the final Trade 2 search JSON after attempt 0/1 loop, preserving a valid
/// attempt-0 `total: 0` response (`last_search_val`) whenever attempt 1 broke on cooldown (v8.7.0 Bug 4 fix).
pub fn resolve_search_val_after_retry(
    search_val_opt: Option<Value>,
    last_search_val: Option<Value>,
    relaxed_note: Option<String>,
) -> Option<(Value, Option<String>)> {
    if let Some(sv) = search_val_opt {
        Some((sv, relaxed_note))
    } else {
        last_search_val.map(|sv| (sv, None))
    }
}

/// Strictly public, user-triggered, rate-limited PoE 2 Trade 2 candidate fetcher for Pass 3 Market
/// Upgrade Scanner: runs AT MOST 1 search + 1 single batched fetch (`<= 10` items), shares the global
/// `LIVE_GUARD` rate-limit buckets, caches candidates for 45s (so re-filtering costs 0 GGG calls),
/// and reconstructs every listing into PoB2-native item text.
pub async fn fetch_upgrade_candidates_for_query(
    client: &reqwest::Client,
    league: &str,
    query_json: &Value,
    fallback_trade_url: &str,
    prices: &PriceCache,
    max_candidates: usize,
) -> Trade2UpgradeCandidatesResult {
    let league = league.trim();
    let max_n = max_candidates.clamp(1, MAX_UPGRADE_CANDIDATES);
    let cache_key = format!("cand::{}::{}::{}", league.to_ascii_lowercase(), max_n, query_json);

    let err_out = |trade_url: String, total: u64, search_id: String, rl: bool, ra: Option<u64>, msg: String| {
        Trade2UpgradeCandidatesResult {
            ok: false,
            league: league.to_string(),
            total,
            search_id,
            trade_url,
            candidates: Vec::new(),
            cached: false,
            rate_limited: rl,
            retry_after_sec: ra,
            relaxed_note: None,
            error: Some(msg),
        }
    };

    // 1. Check 45s candidate cache & reserve shared search bucket BEFORE any network I/O
    {
        let mut guard = LIVE_GUARD.lock().await;
        if let Some(hit) = guard.get_cached_candidates(&cache_key) {
            return hit;
        }
        if let Some(wait_sec) = guard.fetch_bucket.blocked_remaining_secs() {
            return err_out(
                fallback_trade_url.to_string(),
                0,
                String::new(),
                true,
                Some(wait_sec),
                format!("Trade 2 fetch cooldown ({wait_sec}s) — click Open Trade 2 or retry shortly"),
            );
        }
        if let Err(wait_sec) = guard.search_bucket.check_and_reserve(SEARCH_MIN_SPACING) {
            return err_out(
                fallback_trade_url.to_string(),
                0,
                String::new(),
                true,
                Some(wait_sec),
                format!("Trade 2 rate-limit cooldown ({wait_sec}s) — click Open Trade 2 or retry shortly"),
            );
        }
    }

    let search_url = format!(
        "https://www.pathofexile.com/api/trade2/search/poe2/{}",
        percent_encode(league)
    );

    // Helper: gracefully simplify query once if GGG returns HTTP 400 "too complex" or 0 matches on strict mods
    // ALWAYS preserves status ("securable"), base_type, category, level cap, and budget!
    let mut active_query = query_json.clone();
    let mut search_val_opt: Option<Value> = None;
    let mut last_search_val: Option<Value> = None;
    let mut relaxed_note: Option<String> = None;
    let mut pending_relaxed_note: Option<String> = None;

    for attempt in 0..2 {
        if attempt > 0 {
            // Respect search_bucket spacing before any automatic fallback retry!
            let wait_ms = {
                let mut guard = LIVE_GUARD.lock().await;
                match guard.search_bucket.check_and_reserve(SEARCH_MIN_SPACING) {
                    Ok(()) => 0u64,
                    Err(w) if w <= 4 => w * 1000 + 150,
                    Err(_) => break,
                }
            };
            if wait_ms > 0 {
                tokio::time::sleep(Duration::from_millis(wait_ms)).await;
                let mut guard = LIVE_GUARD.lock().await;
                if guard.search_bucket.check_and_reserve(SEARCH_MIN_SPACING).is_err() {
                    break;
                }
            }
        }

        let search_resp = match client
            .post(&search_url)
            .header("User-Agent", USER_AGENT)
            .header("Accept", "application/json")
            .timeout(Duration::from_secs(12))
            .json(&active_query)
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                if last_search_val.is_some() {
                    break;
                }
                return err_out(
                    fallback_trade_url.to_string(),
                    0,
                    String::new(),
                    false,
                    None,
                    format!("Trade 2 search request failed: {e}"),
                );
            }
        };

        let status = search_resp.status().as_u16();
        let cooldown = compute_cooldown_secs_from_headers(search_resp.headers(), status);
        {
            let mut guard = LIVE_GUARD.lock().await;
            guard.search_bucket.apply_cooldown(cooldown);
        }

        if status == 429 {
            if last_search_val.is_some() {
                break;
            }
            let wait = cooldown.max(5);
            return err_out(
                fallback_trade_url.to_string(),
                0,
                String::new(),
                true,
                Some(wait),
                format!("GGG Trade 2 rate limit (HTTP 429, wait {wait}s)"),
            );
        }

        if !search_resp.status().is_success() {
            let err_body = search_resp.text().await.unwrap_or_default();
            if attempt == 0 && status == 400 && err_body.to_ascii_lowercase().contains("too complex") {
                // Fallback: drop stat filters to bare category + level + price + sort so guest queries never fail!
                if let Some(qobj) = active_query.get_mut("query").and_then(|v| v.as_object_mut()) {
                    qobj.insert("stats".to_string(), serde_json::json!([{ "type": "and", "filters": [] }]));
                }
                if active_query.pointer("/sort/statgroup.0").is_some() {
                    active_query["sort"] = serde_json::json!({ "price": "asc" });
                }
                continue;
            }
            if last_search_val.is_some() {
                break;
            }
            let snippet: String = err_body.chars().take(160).collect();
            return err_out(
                fallback_trade_url.to_string(),
                0,
                String::new(),
                false,
                None,
                format!("Trade 2 search HTTP {status}: {snippet}"),
            );
        }

        let sv: Value = match search_resp.json().await {
            Ok(v) => v,
            Err(e) => {
                if last_search_val.is_some() {
                    break;
                }
                return err_out(
                    fallback_trade_url.to_string(),
                    0,
                    String::new(),
                    false,
                    None,
                    format!("Invalid Trade 2 search JSON: {e}"),
                );
            }
        };

        if attempt > 0 {
            relaxed_note = pending_relaxed_note.take();
        }
        let tot = sv["total"].as_u64().unwrap_or(0);
        if attempt == 0 && tot == 0 {
            // Preserve valid attempt-0 `total: 0` response before cooldown-gated retry (Bug 4 fix!)
            last_search_val = Some(sv.clone());
            if let Some(note) = try_relax_zero_result_query(&mut active_query) {
                pending_relaxed_note = Some(note);
                continue;
            }
        }
        search_val_opt = Some(sv);
        break;
    }

    let (search_val, relaxed_note) =
        match resolve_search_val_after_retry(search_val_opt, last_search_val, relaxed_note) {
            Some(pair) => pair,
            None => {
                return err_out(
                    fallback_trade_url.to_string(),
                    0,
                    String::new(),
                    false,
                    None,
                    "Trade 2 search retry throttled - click Scan Market Upgrades again in a moment"
                        .to_string(),
                );
            }
        };

    let search_id = search_val["id"].as_str().unwrap_or("").to_string();
    let total = search_val["total"].as_u64().unwrap_or(0);
    let direct_trade_url = if !search_id.is_empty() {
        format!(
            "https://www.pathofexile.com/trade2/search/poe2/{}/{}",
            percent_encode(league),
            percent_encode(&search_id)
        )
    } else {
        fallback_trade_url.to_string()
    };

    let ids: Vec<String> = search_val["result"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str())
                .filter(|s| !s.is_empty() && s.len() <= 80 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'))
                .take(max_n)
                .map(|s| s.to_string())
                .collect()
        })
        .unwrap_or_default();

    if ids.is_empty() {
        let empty_res = Trade2UpgradeCandidatesResult {
            ok: true,
            league: league.to_string(),
            total,
            search_id,
            trade_url: direct_trade_url,
            candidates: Vec::new(),
            cached: false,
            rate_limited: false,
            retry_after_sec: None,
            relaxed_note,
            error: None,
        };
        let mut guard = LIVE_GUARD.lock().await;
        guard.put_cached_candidates(cache_key, empty_res.clone());
        return empty_res;
    }

    // 2. Reserve shared fetch bucket slot for a SINGLE batched fetch (<= 10 IDs)
    {
        let mut guard = LIVE_GUARD.lock().await;
        if let Err(wait_sec) = guard.fetch_bucket.check_and_reserve(FETCH_MIN_SPACING) {
            return Trade2UpgradeCandidatesResult {
                ok: false,
                league: league.to_string(),
                total,
                search_id,
                trade_url: direct_trade_url,
                candidates: Vec::new(),
                cached: false,
                rate_limited: true,
                retry_after_sec: Some(wait_sec),
                relaxed_note,
                error: Some(format!(
                    "Found {total} matches (fetch cooldown {wait_sec}s — click Open Trade 2 or retry shortly)"
                )),
            };
        }
    }

    let fetch_url = format!(
        "https://www.pathofexile.com/api/trade2/fetch/{}?query={}&realm=poe2",
        ids.join(","),
        percent_encode(&search_id)
    );
    let fetch_resp = match client
        .get(&fetch_url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/json")
        .timeout(Duration::from_secs(12))
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            return err_out(
                direct_trade_url,
                total,
                search_id,
                false,
                None,
                format!("Trade 2 fetch failed: {e}"),
            );
        }
    };

    let fetch_status = fetch_resp.status().as_u16();
    let fetch_cd = compute_cooldown_secs_from_headers(fetch_resp.headers(), fetch_status);
    {
        let mut guard = LIVE_GUARD.lock().await;
        guard.fetch_bucket.apply_cooldown(fetch_cd);
    }

    if fetch_status == 429 || !fetch_resp.status().is_success() {
        return err_out(
            direct_trade_url,
            total,
            search_id,
            fetch_status == 429,
            if fetch_status == 429 { Some(fetch_cd.max(5)) } else { None },
            format!("Trade 2 fetch HTTP {fetch_status} ({total} matches found)"),
        );
    }

    let fetch_val: Value = match fetch_resp.json().await {
        Ok(v) => v,
        Err(e) => {
            return err_out(
                direct_trade_url,
                total,
                search_id,
                false,
                None,
                format!("Invalid Trade 2 fetch JSON: {e}"),
            );
        }
    };

    let mut candidates = Vec::new();
    if let Some(arr) = fetch_val["result"].as_array() {
        for (idx, entry) in arr.iter().enumerate() {
            let item = &entry["item"];
            let Some(item_raw) = reconstruct_poe2_item_text_from_trade_json(item) else {
                continue;
            };
            let listing_id = entry["id"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("cand-{idx}"));
            let price_obj = &entry["listing"]["price"];
            let amount = price_obj["amount"]
                .as_f64()
                .filter(|a| a.is_finite() && *a > 0.0)
                .unwrap_or(0.0);
            let currency = price_obj["currency"].as_str().unwrap_or("").to_string();
            let ex_eq = if amount > 0.0 {
                currency_to_exalted(amount, &currency, prices).map(|v| (v * 10.0).round() / 10.0)
            } else {
                None
            };
            let display = if amount > 0.0 && !currency.is_empty() {
                format_currency_short(amount, &currency)
            } else {
                "Unpriced".to_string()
            };
            let indexed_at = entry["listing"]["indexed"]
                .as_str()
                .unwrap_or("")
                .to_string();
            let seller = entry["listing"]["account"]["lastCharacterName"]
                .as_str()
                .or_else(|| entry["listing"]["account"]["name"].as_str())
                .unwrap_or("")
                .to_string();
            let account_name = entry["listing"]["account"]["name"]
                .as_str()
                .unwrap_or("")
                .to_string();
            let listing_method = entry["listing"]["method"]
                .as_str()
                .unwrap_or("")
                .to_string();
            let buyout_fee = entry["listing"]["fee"].as_u64();
            let query_is_securable = active_query
                .pointer("/query/status/option")
                .and_then(|v| v.as_str())
                == Some("securable");
            let instant_buyout = query_is_securable
                || listing_method.eq_ignore_ascii_case("buyout")
                || listing_method.eq_ignore_ascii_case("securable")
                || buyout_fee.map(|f| f > 0).unwrap_or(false);
            let whisper = entry["listing"]["whisper"]
                .as_str()
                .unwrap_or("")
                .to_string();
            let name = escape_ggg_string(item["name"].as_str().unwrap_or(""));
            let raw_name = name.clone();
            let type_line = escape_ggg_string(item["typeLine"].as_str().unwrap_or(""));
            let base_type = escape_ggg_string(
                item["baseType"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or(&type_line),
            );
            let item_name = if !name.is_empty() && !type_line.is_empty() {
                format!("{name} {type_line}")
            } else if !type_line.is_empty() {
                type_line.clone()
            } else {
                name
            };
            let rarity = decode_trade_rarity(item).unwrap_or("Rare").to_string();
            let reqs = extract_reqs_from_trade_item(item);
            let quality = extract_quality_from_trade_item(item);
            let mirrored = item["mirrored"].as_bool().unwrap_or(false)
                || item["duplicated"].as_bool().unwrap_or(false);
            let sanctified = item["sanctified"].as_bool().unwrap_or(false);
            let sockets = item["sockets"]
                .as_array()
                .map(|a| a.len() as u32)
                .unwrap_or(0);
            let icon_url = extract_icon_url_from_trade_item(item);

            candidates.push(Trade2UpgradeCandidate {
                id: listing_id,
                item_raw,
                item_name,
                raw_name,
                base_type,
                rarity,
                price: amount,
                currency,
                display,
                exalted_equiv: ex_eq,
                age_label: format_age_label(&indexed_at),
                indexed_at,
                seller,
                account_name,
                instant_buyout,
                listing_method,
                whisper,
                buyout_fee,
                corrupted: item["corrupted"].as_bool().unwrap_or(false),
                mirrored,
                sanctified,
                ilvl: item["ilvl"].as_u64().unwrap_or(0) as u32,
                quality,
                req_level: reqs.level,
                req_str: reqs.str_req,
                req_dex: reqs.dex_req,
                req_int: reqs.int_req,
                sockets,
                icon_url,
            });
        }
    }

    let result = Trade2UpgradeCandidatesResult {
        ok: true,
        league: league.to_string(),
        total,
        search_id,
        trade_url: direct_trade_url,
        candidates,
        cached: false,
        rate_limited: false,
        retry_after_sec: None,
        relaxed_note,
        error: None,
    };

    {
        let mut guard = LIVE_GUARD.lock().await;
        guard.put_cached_candidates(cache_key, result.clone());
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::{HeaderName, HeaderValue};

    #[test]
    fn trade2_rate_limit_header_parser_and_backoff_guards() {
        let rules = parse_rate_rules("5:10:60,15:60:300,30:300:1800");
        assert_eq!(rules.len(), 3);
        assert_eq!(rules[0].max_hits, 5);
        assert_eq!(rules[0].period_secs, 10);
        assert_eq!(rules[0].penalty_secs, 60);

        let states = parse_rate_states("4:10:0,5:60:0,5:300:0");
        assert_eq!(states.len(), 3);
        assert_eq!(states[0].current_hits, 4);

        // Near-limit state (4 of 5 hits) must proactively pause >= 2s BEFORE hitting 429!
        let mut hdrs = HeaderMap::new();
        hdrs.insert(
            HeaderName::from_static("x-rate-limit-ip"),
            HeaderValue::from_static("5:10:60,15:60:300"),
        );
        hdrs.insert(
            HeaderName::from_static("x-rate-limit-ip-state"),
            HeaderValue::from_static("4:10:0,5:60:0"),
        );
        let cd = compute_cooldown_secs_from_headers(&hdrs, 200);
        assert!(cd >= 2 && cd <= 15, "Near-limit headroom cooldown must be 2..=15s, got {cd}");

        // Explicit Retry-After (incl. fractional float and >180s GGG penalty windows!) must be honored accurately!
        let mut hdrs429 = HeaderMap::new();
        hdrs429.insert(
            HeaderName::from_static("retry-after"),
            HeaderValue::from_static("300"),
        );
        assert_eq!(compute_cooldown_secs_from_headers(&hdrs429, 429), 300);

        let mut hdrs_frac = HeaderMap::new();
        hdrs_frac.insert(
            HeaderName::from_static("retry-after"),
            HeaderValue::from_static("1.5"),
        );
        assert_eq!(compute_cooldown_secs_from_headers(&hdrs_frac, 200), 2);

        // X-Rate-Limit-Rules with custom rule name ("Client") must be parsed and honored!
        let mut hdrs_client = HeaderMap::new();
        hdrs_client.insert(
            HeaderName::from_static("x-rate-limit-rules"),
            HeaderValue::from_static("Ip,Client"),
        );
        hdrs_client.insert(
            HeaderName::from_static("x-rate-limit-client"),
            HeaderValue::from_static("10:60:300"),
        );
        hdrs_client.insert(
            HeaderName::from_static("x-rate-limit-client-state"),
            HeaderValue::from_static("10:60:240"),
        );
        assert_eq!(compute_cooldown_secs_from_headers(&hdrs_client, 429), 240);

        // MEDIUM-2: Cache LRU stays 1-to-1 with zero duplicate keys on re-insertion/eviction!
        let mut guard = Trade2LiveGuard::default();
        let dummy = LiveTradeListingsResult {
            ok: true,
            league: "Standard".into(),
            total: 1,
            search_id: "abc".into(),
            ..Default::default()
        };
        guard.put_cached("k1".into(), dummy.clone());
        guard.put_cached("k1".into(), dummy.clone());
        assert_eq!(guard.cache_order.len(), 1);
        assert_eq!(guard.cache_map.len(), 1);

        // Rate bucket enforces spacing and cooldown cleanly
        let mut bucket = RateBucket::default();
        assert!(bucket.check_and_reserve(Duration::from_millis(1200)).is_ok());
        assert!(bucket.check_and_reserve(Duration::from_millis(1200)).is_err());
        bucket.apply_cooldown(12);
        let rem = bucket.check_and_reserve(Duration::from_millis(1200)).unwrap_err();
        assert!(rem >= 10);
    }

    #[test]
    fn v52_pass3_trade2_json_item_text_reconstruction_all_types() {
        assert_eq!(
            escape_ggg_string("+32% to [Fire|Fire Resistance] and [Energy Shield]"),
            "+32% to Fire Resistance and Energy Shield"
        );

        // 1. Rare Gloves with GGG markup, runes, fractured mod, desecrated mod, sockets, requirements
        let gloves_json = serde_json::json!({
            "identified": true,
            "rarity": "Rare",
            "name": "Storm Clutch",
            "typeLine": "Bolstered Mitts",
            "baseType": "Bolstered Mitts",
            "ilvl": 44,
            "corrupted": false,
            "sockets": [{ "group": 0, "type": "rune" }],
            "properties": [
                { "name": "Quality", "values": [["+20% (augmented)", 1]] },
                { "name": "Armour", "values": [["64 (augmented)", 1]] },
                { "name": "Evasion Rating", "values": [["72 (augmented)", 1]] }
            ],
            "requirements": [
                { "name": "Level", "values": [["38", 0]] },
                { "name": "Str", "values": [["30", 0]] }
            ],
            "runeMods": ["+12% to [Cold|Cold Resistance]"],
            "fracturedMods": ["+58 to maximum Life"],
            "explicitMods": [
                "12% increased Attack Speed",
                { "description": "+30% to [Fire|Fire Resistance]", "flags": {} }
            ],
            "desecratedMods": ["Adds 6 to 11 [Lightning|Lightning Damage] to Attacks"]
        });
        let raw = reconstruct_poe2_item_text_from_trade_json(&gloves_json)
            .expect("reconstruct gloves");
        assert!(raw.contains("Rarity: Rare\nStorm Clutch\nBolstered Mitts"));
        assert!(raw.contains("Armour: 64"));
        assert!(raw.contains("Evasion: 72"));
        assert!(raw.contains("Quality: 20"));
        assert!(raw.contains("Sockets: S"));
        assert!(raw.contains("Requires: Level 38, 30 Str"));
        assert!(raw.contains("Implicits: 0\n{enchant}{rune}+12% to Cold Resistance"));
        assert!(raw.contains("{fractured}+58 to maximum Life"));
        assert!(raw.contains("+30% to Fire Resistance"));
        assert!(raw.contains("{desecrated}Adds 6 to 11 Lightning Damage to Attacks"));

        // 2. Unidentified item MUST be rejected (returns None)
        let unid_json = serde_json::json!({
            "identified": false,
            "rarity": "Rare",
            "name": "",
            "typeLine": "Dyad Crossbow"
        });
        assert!(reconstruct_poe2_item_text_from_trade_json(&unid_json).is_none());

        // 3. Multi-line implicit uses {implicit} tags + Implicits: 0 + grantedSkills + Jewel socket J + Runic Ward + duplicated!
        let ring_json = serde_json::json!({
            "identified": true,
            "frameType": 13,
            "name": "Tempest Loop",
            "typeLine": "Prismatic Ring",
            "sockets": [{ "group": 0, "type": "rune" }, { "group": 1, "type": "jewel" }],
            "properties": [
                { "name": "[Ward|Runic Ward]", "values": [["140", 0]] },
                { "name": "Quality (Attack Modifiers)", "values": [["+20%", 1]] }
            ],
            "grantedSkills": [
                { "name": "Grants Skill", "values": [["Level 14 Purity of Fire", 0]] }
            ],
            "implicitMods": ["+10% to Fire Resistance\n+10% to Cold Resistance"],
            "explicitMods": ["+65 to maximum Life"],
            "duplicated": true,
            "corrupted": true
        });
        let ring_raw = reconstruct_poe2_item_text_from_trade_json(&ring_json).unwrap();
        assert!(ring_raw.contains("Rarity: Rare"));
        assert!(ring_raw.contains("Runic Ward: 140"));
        assert!(ring_raw.contains("Quality (Attack Modifiers): +20%"));
        assert!(ring_raw.contains("Sockets: S J"));
        assert!(ring_raw.contains("{implicit}Grants Skill: Level 14 Purity of Fire"));
        assert!(ring_raw.contains("{implicit}+10% to Fire Resistance\n{implicit}+10% to Cold Resistance\n+65 to maximum Life"));
        assert!(ring_raw.contains("Mirrored\nCorrupted"));
        assert_eq!(escape_ggg_string("<default>{This item can be anointed}"), "This item can be anointed");
    }

    #[test]
    fn currency_to_exalted_uses_live_cache_with_offline_fallback() {
        // Offline fallback when cache is None
        assert_eq!(currency_to_exalted_with_cache("exalted", None), 1.0);
        assert_eq!(currency_to_exalted_with_cache("annul", None), 15.0);
        assert_eq!(currency_to_exalted_with_cache("vaal", None), 0.5);

        // Live cache overrides hardcoded fallbacks cleanly
        let mut cache = PriceCache::default();
        cache.divine_price = 340.0;
        cache.chaos_divine_price = 17.0;
        cache.by_name.insert(
            "orb of annulment".to_string(),
            crate::state::PriceItemRecord {
                name: "Orb of Annulment".to_string(),
                text: "Orb of Annulment".to_string(),
                current_price: 42.0,
                category_api_id: "currency".to_string(),
                icon_url: String::new(),
                item_id: None,
                chaos_price: 2.1,
                divine_price: 0.1235,
                sparkline_7d: Vec::new(),
                change_7d_pct: None,
                volume: None,
                source: "poe2scout".to_string(),
            },
        );
        assert_eq!(currency_to_exalted_with_cache("divine", Some(&cache)), 340.0);
        assert_eq!(currency_to_exalted_with_cache("chaos", Some(&cache)), 20.0);
        assert_eq!(currency_to_exalted_with_cache("annul", Some(&cache)), 42.0);
        assert_eq!(currency_to_exalted(2.0, "annul", &cache), Some(84.0));
        // Uncached currency still falls back safely
        assert_eq!(currency_to_exalted_with_cache("alchemy", Some(&cache)), 0.25);
    }

    #[test]
    fn format_currency_short_preserves_small_positive_fractional_amounts() {
        assert_eq!(format_currency_short(0.04, "divine"), "0.04 div");
        assert_eq!(format_currency_short(0.01, "divine"), "0.01 div");
        assert_eq!(format_currency_short(0.004, "divine"), "0.004 div");
        assert_eq!(format_currency_short(0.5, "divine"), "0.5 div");
        assert_eq!(format_currency_short(1.0, "divine"), "1 div");
        assert_eq!(format_currency_short(2.5, "exalted"), "2.5 ex");
    }

    #[test]
    fn v800_seller_dedup_price_fixer_exclusion_iqr_tags_and_confidence() {
        let mk_listing = |acct: &str, ex: f64, instant: bool| LiveTradeListing {
            price: ex,
            currency: "exalted".into(),
            display: format!("{:.0} ex", ex),
            exalted_equiv: Some(ex),
            seller: acct.into(),
            account_name: Some(acct.into()),
            instant_buyout: instant,
            ..Default::default()
        };

        // 1 price-fixer with 4 fake 1ex whisper-only listings + 5 honest unique sellers at 12, 15, 16, 18, 22 ex!
        let listings = vec![
            mk_listing("PriceFixerAccount", 1.0, false),
            mk_listing("PriceFixerAccount", 1.0, false),
            mk_listing("PriceFixerAccount", 2.0, false),
            mk_listing("PriceFixerAccount", 2.0, false),
            mk_listing("SellerA", 12.0, true),
            mk_listing("SellerB", 15.0, true),
            mk_listing("SellerC", 16.0, true),
            mk_listing("SellerD", 18.0, true),
            mk_listing("SellerE", 22.0, false),
        ];

        let val = compute_market_valuation(&listings, 300.0);
        // 4 listings from PriceFixerAccount deduplicate to 1 -> 6 unique sellers total
        assert_eq!(val.unique_sellers, 6);
        assert_eq!(val.instant_count, 4);
        // Price-fixer's 1ex whisper-only listing (< 0.35 * median) MUST be excluded with warning!
        assert_eq!(
            val.price_fixer_warning.as_deref(),
            Some("Low whisper outlier(s) excluded from estimate")
        );
        // Remaining 5 honest prices: [12, 15, 16, 18, 22] -> P25=15, P50=16, P75=18
        assert_eq!(val.min_ex, Some(12.0));
        assert_eq!(val.fast_ex, Some(15.0));
        assert_eq!(val.fair_ex, Some(16.0));
        assert_eq!(val.high_ex, Some(18.0));
        assert_eq!(val.fast_display.as_deref(), Some("15 ex"));
        assert_eq!(val.fair_display.as_deref(), Some("16 ex"));
        assert_eq!(val.high_display.as_deref(), Some("18 ex"));
        assert_eq!(val.fast_tag.as_deref(), Some("~b/o 15 exalted"));
        assert_eq!(val.fair_tag.as_deref(), Some("~b/o 16 exalted"));
        assert_eq!(val.high_tag.as_deref(), Some("~price 18 exalted"));
        // 6 unique sellers >= 5 and spread = 18/15 = 1.2 <= 2.2 -> "high" confidence!
        assert_eq!(val.confidence.as_deref(), Some("high"));

        // Instant buyout low listing is NOT excluded as a fake whisper price-fixer
        let instant_cheap = vec![
            mk_listing("SnipeBuyout", 2.0, true),
            mk_listing("Seller2", 14.0, true),
            mk_listing("Seller3", 15.0, true),
            mk_listing("Seller4", 16.0, true),
        ];
        let val_inst = compute_market_valuation(&instant_cheap, 300.0);
        assert!(val_inst.price_fixer_warning.is_none());
        assert_eq!(val_inst.min_ex, Some(2.0));
        assert_eq!(val_inst.confidence.as_deref(), Some("medium"));

        // High-value divine formatting in Quick-List tags (div_ex = 300 -> 450 ex = 1.5 divine)
        let div_listings = vec![
            mk_listing("DivA", 360.0, true),
            mk_listing("DivB", 450.0, true),
            mk_listing("DivC", 600.0, true),
        ];
        let val_div = compute_market_valuation(&div_listings, 300.0);
        assert_eq!(val_div.fair_display.as_deref(), Some("1.5 div"));
        assert_eq!(val_div.fair_tag.as_deref(), Some("~b/o 1.5 divine"));
        assert_eq!(val_div.high_tag.as_deref(), Some("~price 1.8 divine"));
        assert_eq!(val_div.confidence.as_deref(), Some("medium"));

        // Low confidence when < 3 unique sellers
        let tiny = vec![mk_listing("Solo", 10.0, true)];
        let val_tiny = compute_market_valuation(&tiny, 300.0);
        assert_eq!(val_tiny.confidence.as_deref(), Some("low"));
    }

    #[test]
    fn v830_reconstruct_emits_runes_and_preserves_duplicate_explicits() {
        let item_json = serde_json::json!({
            "rarity": "Rare",
            "name": "Storm Song",
            "baseType": "Dyad Crossbow",
            "ilvl": 78,
            "sockets": [
                { "group": 0, "type": "rune" },
                { "group": 0, "type": "rune" }
            ],
            "socketedItems": [
                { "baseType": "Greater Storm Rune", "typeLine": "Greater Storm Rune" },
                { "baseType": "Greater Storm Rune", "typeLine": "Greater Storm Rune" },
                { "baseType": "Sapphire", "typeLine": "Sapphire" }
            ],
            "implicitMods": ["Loads an additional bolt"],
            "runeMods": ["Adds 2 to 60 Lightning Damage", "Adds 2 to 60 Lightning Damage"],
            "fracturedMods": ["+35% to Fire Resistance"],
            "explicitMods": [
                "+35% to Fire Resistance",
                "120% increased Physical Damage",
                "120% increased Physical Damage"
            ]
        });
        let raw = reconstruct_poe2_item_text_from_trade_json(&item_json)
            .expect("reconstruct must produce valid PoB2 text");
        let rune_lines: Vec<&str> = raw.lines().filter(|l| l.starts_with("Rune: ")).collect();
        assert_eq!(
            rune_lines,
            vec!["Rune: Greater Storm Rune", "Rune: Greater Storm Rune"],
            "v8.3.0: socketed runes must emit Rune: headers (and skip Jewels), got:\n{}",
            raw
        );
        // Fractured line deduplicates once against explicitMods, while duplicate pure+hybrid explicit lines are preserved!
        let fire_cnt = raw.lines().filter(|l| l.contains("+35% to Fire Resistance")).count();
        assert_eq!(fire_cnt, 1, "Fractured line must not duplicate into explicitMods:\n{}", raw);
        let phys_cnt = raw.lines().filter(|l| l.trim() == "120% increased Physical Damage").count();
        assert_eq!(phys_cnt, 2, "Identical pure+hybrid explicit lines must BOTH be preserved:\n{}", raw);
    }
}
