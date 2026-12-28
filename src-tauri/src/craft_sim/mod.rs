//! Omen Craft Studio (v9.0) — Native Compiled Rust PoE 2 `1.0.1.1` Craft Engine
//!
//! Architecture:
//! - Zero Monte Carlo in LuaJIT: all item state transitions, 9-category currency/omen emulation,
//!   analytical + stratified Goal Calculator, multi-core Rust Simulator (`std::thread::scope`),
//!   and Recombinator odds run natively in compiled Rust against cached PoB2 mod pools &
//!   Schema v2 empirical spawn weights.
//! - 100% offline & deterministic when seeded.

pub mod actions;
pub mod calculator;
pub mod item_state;
pub mod recombinator;
pub mod simulator;

use crate::state::write_file_atomic;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

pub use actions::*;
pub use calculator::*;
pub use item_state::*;
pub use recombinator::*;
pub use simulator::*;

/// Fast deterministic SplitMix64 + XorShift64* PRNG (zero external crate dependencies).
#[derive(Debug, Clone)]
pub struct FastRng {
    state: u64,
}

impl FastRng {
    pub fn from_seed(seed: u64) -> Self {
        let mut x = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^= x >> 31;
        if x == 0 {
            x = 0xDEAD_BEEF_CAFE_BABEu64;
        }
        Self { state: x }
    }

    pub fn from_entropy() -> Self {
        let mut buf = [0u8; 8];
        if getrandom::getrandom(&mut buf).is_ok() {
            Self::from_seed(u64::from_le_bytes(buf))
        } else {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0x1234_5678_9ABC_DEF0);
            Self::from_seed(now)
        }
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Uniform float in `[0.0, 1.0)`.
    #[inline]
    pub fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
    }

    /// Uniform integer in `[0, bound)`. Returns 0 if `bound == 0`.
    #[inline]
    pub fn gen_range_usize(&mut self, bound: usize) -> usize {
        if bound <= 1 {
            return 0;
        }
        (self.next_u64() % (bound as u64)) as usize
    }

    /// Uniform integer in `[lo, hi]` inclusive.
    #[inline]
    pub fn gen_range_i64(&mut self, lo: i64, hi: i64) -> i64 {
        if hi <= lo {
            return lo;
        }
        let span = (hi - lo) as u64 + 1;
        lo + (self.next_u64() % span) as i64
    }

    /// Uniform float rolled to integer if both bounds are integral, else 2-decimal precision.
    #[inline]
    pub fn roll_range(&mut self, lo: f64, hi: f64) -> f64 {
        let (a, b) = if lo <= hi { (lo, hi) } else { (hi, lo) };
        if (b - a).abs() < 1e-6 {
            return a;
        }
        let is_int = (a.fract().abs() < 1e-6) && (b.fract().abs() < 1e-6);
        if is_int {
            self.gen_range_i64(a.round() as i64, b.round() as i64) as f64
        } else {
            let v = a + self.next_f64() * (b - a);
            (v * 100.0).round() / 100.0
        }
    }

    /// Pick index by positive floating-point weights. Returns `None` if empty or total <= 0.
    pub fn weighted_index<T>(&mut self, items: &[T], weight_fn: impl Fn(&T) -> f64) -> Option<usize> {
        if items.is_empty() {
            return None;
        }
        let mut total = 0.0;
        for it in items {
            let w = weight_fn(it);
            if w > 0.0 && w.is_finite() {
                total += w;
            }
        }
        if total <= 0.0 {
            return None;
        }
        let mut target = self.next_f64() * total;
        let mut last_valid = None;
        for (idx, it) in items.iter().enumerate() {
            let w = weight_fn(it);
            if w > 0.0 && w.is_finite() {
                last_valid = Some(idx);
                if target < w {
                    return Some(idx);
                }
                target -= w;
            }
        }
        last_valid
    }
}

/// Currency cost map (lowercase canonical name -> Exalted Orb unit price + Divine rate).
#[derive(Debug, Clone, Default)]
pub struct CraftPriceTable {
    pub divine_ex: f64,
    pub prices_ex: HashMap<String, f64>,
}

impl CraftPriceTable {
    pub fn lookup_ex(&self, name: &str) -> f64 {
        let key = name.trim().to_lowercase();
        if key == "exalted orb" {
            return 1.0;
        }
        if key == "divine orb" {
            return if self.divine_ex > 0.0 { self.divine_ex } else { 150.0 };
        }
        if let Some(&v) = self.prices_ex.get(&key) {
            if v > 0.0 && v.is_finite() {
                return v;
            }
        }
        // Fallback conservative defaults when live cache has not loaded yet
        match key.as_str() {
            "orb of transmutation" | "orb of augmentation" => 0.05,
            "greater orb of transmutation" | "greater orb of augmentation" => 0.35,
            "perfect orb of transmutation" | "perfect orb of augmentation" => 2.0,
            "regal orb" | "orb of alchemy" => 0.25,
            "greater regal orb" => 1.5,
            "perfect regal orb" => 6.0,
            "greater exalted orb" => 4.0,
            "perfect exalted orb" => 18.0,
            "chaos orb" => 4.0,
            "greater chaos orb" => 15.0,
            "perfect chaos orb" => 55.0,
            "orb of annulment" => 6.0,
            "vaal orb" | "artificer's orb" => 0.5,
            "fracturing orb" => 180.0,
            "architect's orb" => 45.0,
            "hinekora's lock" => 900.0,
            s if s.starts_with("omen of ") => 18.0,
            s if s.ends_with(" saga") => 22.0,
            s if s.contains("ancient ") && (s.contains("bone") || s.contains("rib")) => 25.0,
            s if s.contains("preserved ") => 5.0,
            s if s.contains("gnawed ") => 1.0,
            s if s.contains("perfect essence") => 14.0,
            s if s.contains("greater essence") => 3.5,
            s if s.contains("lesser essence") => 0.3,
            s if s.contains("essence of") => 1.5,
            s if s.contains("bloodvial") => 12.0,
            s if s.contains("flux") => 8.0,
            s if s.contains("sanguar") => 15.0,
            s if s.contains("forgemark") => 10.0,
            _ => 1.0,
        }
    }

    pub fn sum_cost_ex(&self, names: &[String]) -> f64 {
        let mut total = 0.0;
        for n in names {
            total += self.lookup_ex(n);
        }
        (total * 100.0).round() / 100.0
    }

    pub fn to_div(&self, ex: f64) -> f64 {
        let div = if self.divine_ex > 0.0 { self.divine_ex } else { 150.0 };
        ((ex / div) * 100.0).round() / 100.0
    }
}

/// Persistent local Craft Stash entry (`%APPDATA%\Omen\craft_stash.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CraftStashEntry {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub notes: String,
    pub saved_at: String,
    pub item: CraftItemState,
    #[serde(default)]
    pub raw_text: String,
    #[serde(default)]
    pub local_stats: CraftLocalStats,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftStashFile {
    #[serde(default = "default_stash_schema")]
    pub schema_version: u32,
    #[serde(default)]
    pub items: Vec<CraftStashEntry>,
}

fn default_stash_schema() -> u32 {
    1
}

pub fn load_craft_stash(path: &Path) -> CraftStashFile {
    let Ok(bytes) = std::fs::read(path) else {
        return CraftStashFile::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

pub fn save_craft_stash(path: &Path, stash: &CraftStashFile) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(stash).map_err(|e| format!("serialize craft stash: {e}"))?;
    write_file_atomic(path, &bytes).map_err(|e| format!("write craft stash: {e}"))
}

#[cfg(test)]
mod tests;
