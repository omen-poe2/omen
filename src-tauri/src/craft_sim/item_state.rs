//! Canonical PoE 2 `1.0.1.1` Craft Item State, Local Stat/Pseudo Calculator,
//! Diff Generator, and PoB2/Clipboard Item-Text Serializer.

use crate::pob_engine::{
    CraftBaseEntry, CraftModRange, CraftStudioModPool, CraftStudioModTier, PobCraftParsedItem,
};
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

static RANGE_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\((-?\d+(?:\.\d+)?)-(-?\d+(?:\.\d+)?)\)").unwrap());
static NUM_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(-?\d+(?:\.\d+)?)").unwrap());

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CraftAffix {
    #[serde(default)]
    pub mod_id: String,
    /// `"Prefix"` or `"Suffix"`
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub affix: String,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub level: u32,
    #[serde(default)]
    pub tier_rank: u32,
    #[serde(default)]
    pub total_tiers: u32,
    /// `"normal"`, `"desecrated"`, `"bloodmarked"`, `"essence"`, `"forgemarked"`
    #[serde(default)]
    pub pool: String,
    /// Template lines with `(lo-hi)` ranges preserved so Divine/Sanctify can re-roll accurately.
    #[serde(default)]
    pub template_lines: Vec<String>,
    #[serde(default)]
    pub ranges: Vec<CraftModRange>,
    #[serde(default)]
    pub values: Vec<f64>,
    #[serde(default)]
    pub fractured: bool,
    #[serde(default)]
    pub desecrated: bool,
    #[serde(default)]
    pub unrevealed: bool,
    #[serde(default)]
    pub bloodmarked: bool,
    #[serde(default)]
    pub forgemarked: bool,
    #[serde(default)]
    pub mod_tags: Vec<String>,
    #[serde(default)]
    pub granted_tags: Vec<String>,
    #[serde(default = "default_one")]
    pub sanctified_mult: f64,
}

fn default_one() -> f64 {
    1.0
}

impl CraftAffix {
    pub fn from_tier(tier: &CraftStudioModTier, kind: &str, pool: &str, values: Vec<f64>) -> Self {
        let vals = if values.len() == tier.ranges.len() {
            values
        } else {
            tier.ranges
                .iter()
                .map(|r| ((r.lo + r.hi) * 0.5).round())
                .collect()
        };
        let template_lines = if !tier.lines.is_empty() {
            tier.lines.clone()
        } else if !tier.text.is_empty() {
            tier.text
                .split(" / ")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        } else {
            Vec::new()
        };
        Self {
            mod_id: tier.mod_id.clone(),
            kind: kind.to_string(),
            affix: tier.affix.clone(),
            group: String::new(),
            level: tier.level,
            tier_rank: tier.tier_rank,
            total_tiers: tier.total_tiers,
            pool: pool.to_string(),
            template_lines,
            ranges: tier.ranges.clone(),
            values: vals,
            fractured: false,
            desecrated: pool == "desecrated",
            unrevealed: false,
            bloodmarked: pool == "bloodmarked",
            forgemarked: false,
            mod_tags: tier.mod_tags.clone(),
            granted_tags: tier.granted_tags.clone(),
            sanctified_mult: 1.0,
        }
    }

    pub fn render_lines(&self, advanced: bool) -> Vec<String> {
        if self.unrevealed {
            return vec![if self.kind.eq_ignore_ascii_case("Prefix") {
                "Unrevealed Desecrated Prefix".to_string()
            } else {
                "Unrevealed Desecrated Suffix".to_string()
            }];
        }
        let mut val_idx = 0usize;
        let mult = if self.sanctified_mult > 0.0 && (self.sanctified_mult - 1.0).abs() > 1e-4 {
            self.sanctified_mult
        } else {
            1.0
        };
        let mut out = Vec::with_capacity(self.template_lines.len());
        for tpl in &self.template_lines {
            let mut res = String::with_capacity(tpl.len() + 16);
            let mut last = 0usize;
            for caps in RANGE_RE.captures_iter(tpl) {
                let m = caps.get(0).unwrap();
                res.push_str(&tpl[last..m.start()]);
                let lo: f64 = caps[1].parse().unwrap_or(0.0);
                let hi: f64 = caps[2].parse().unwrap_or(lo);
                let raw_v = self.values.get(val_idx).copied().unwrap_or((lo + hi) * 0.5);
                let v = apply_scale(raw_v, mult, lo, hi);
                val_idx += 1;
                if advanced {
                    res.push_str(&format!("{}({}-{})", format_num(v), format_num(lo), format_num(hi)));
                } else {
                    res.push_str(&format_num(v));
                }
                last = m.end();
            }
            res.push_str(&tpl[last..]);
            out.push(res);
        }
        out
    }

    pub fn display_text(&self, advanced: bool) -> String {
        self.render_lines(advanced).join(" / ")
    }
}

fn apply_scale(v: f64, mult: f64, lo: f64, hi: f64) -> f64 {
    let scaled = v * mult;
    let is_int = lo.fract().abs() < 1e-6 && hi.fract().abs() < 1e-6;
    if is_int {
        scaled.round()
    } else {
        (scaled * 100.0).round() / 100.0
    }
}

pub fn format_num(v: f64) -> String {
    if (v - v.round()).abs() < 1e-6 {
        format!("{}", v.round() as i64)
    } else {
        let s = format!("{:.2}", v);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftUnveilOption {
    pub mod_id: String,
    pub kind: String,
    pub affix: String,
    pub group: String,
    pub level: u32,
    pub tier_rank: u32,
    pub total_tiers: u32,
    pub pool: String,
    pub text: String,
    pub lines: Vec<String>,
    pub ranges: Vec<CraftModRange>,
    pub values: Vec<f64>,
    pub mod_tags: Vec<String>,
    pub granted_tags: Vec<String>,
    #[serde(default)]
    pub delta_dps_pct: f64,
    #[serde(default)]
    pub delta_ehp_pct: f64,
    #[serde(default)]
    pub delta_score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftPendingUnveil {
    pub kind: String,
    pub rerolled: bool,
    pub options: Vec<CraftUnveilOption>,
    #[serde(default = "default_unveil_pool_kind")]
    pub pool_kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lord_tag: Option<String>,
    #[serde(default = "default_unveil_min_level")]
    pub min_level: u32,
    #[serde(default = "default_unveil_max_level")]
    pub max_level: u32,
}

fn default_unveil_pool_kind() -> String {
    "desecrate_all".to_string()
}
fn default_unveil_min_level() -> u32 {
    1
}
fn default_unveil_max_level() -> u32 {
    100
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftItemState {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub base_name: String,
    #[serde(default)]
    pub item_type: String,
    #[serde(default)]
    pub sub_type: String,
    /// `"NORMAL"`, `"MAGIC"`, `"RARE"`, `"UNIQUE"`
    #[serde(default = "default_normal")]
    pub rarity: String,
    #[serde(default = "default_ilvl")]
    pub item_level: u32,
    #[serde(default)]
    pub quality: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalyst_type: Option<String>,
    #[serde(default)]
    pub catalyst_quality: u32,
    #[serde(default)]
    pub sockets: u32,
    #[serde(default)]
    pub socketed_runes: Vec<String>,
    #[serde(default)]
    pub corrupted: bool,
    #[serde(default)]
    pub double_corrupted: bool,
    #[serde(default)]
    pub sanctified: bool,
    #[serde(default)]
    pub mirrored: bool,
    #[serde(default)]
    pub desecrated: bool,
    #[serde(default)]
    pub reforged_once: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forgemark_tier: Option<String>,
    #[serde(default = "default_three")]
    pub max_prefixes: u32,
    #[serde(default = "default_three")]
    pub max_suffixes: u32,
    #[serde(default)]
    pub implicits: Vec<String>,
    #[serde(default)]
    pub enchants: Vec<String>,
    #[serde(default)]
    pub affixes: Vec<CraftAffix>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_unveil: Option<CraftPendingUnveil>,
    #[serde(default)]
    pub locked_preview: Option<String>,
}

fn default_normal() -> String {
    "NORMAL".to_string()
}
fn default_ilvl() -> u32 {
    82
}
fn default_three() -> u32 {
    3
}

impl CraftItemState {
    pub fn from_base(base: &CraftBaseEntry, item_level: u32, max_prefixes: u32, max_suffixes: u32) -> Self {
        let implicits = if base.implicit.trim().is_empty() {
            Vec::new()
        } else {
            base.implicit
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .map(|l| resolve_mid_ranges(&l))
                .collect()
        };
        Self {
            name: base.name.clone(),
            base_name: base.name.clone(),
            item_type: base.item_type.clone(),
            sub_type: base.sub_type.clone(),
            rarity: "NORMAL".to_string(),
            item_level: item_level.clamp(1, 100),
            quality: 0,
            catalyst_type: None,
            catalyst_quality: 0,
            sockets: 0,
            socketed_runes: Vec::new(),
            corrupted: false,
            double_corrupted: false,
            sanctified: false,
            mirrored: false,
            desecrated: false,
            reforged_once: false,
            forgemark_tier: None,
            max_prefixes,
            max_suffixes,
            implicits,
            enchants: Vec::new(),
            affixes: Vec::new(),
            pending_unveil: None,
            locked_preview: None,
        }
    }

    pub fn from_parsed(parsed: &PobCraftParsedItem, pool: Option<&CraftStudioModPool>) -> Self {
        let mut affixes = Vec::new();
        for a in &parsed.affixes {
            let mut template_lines = a.lines.clone();
            let mut ranges = Vec::new();
            let mut tier_rank = a.tier.unwrap_or(0);
            let mut total_tiers = 0u32;
            let mut values = a.rolled_values.clone();
            if let Some(pl) = pool {
                if let Some((grp, tier)) = find_tier_in_pool(pl, &a.mod_id) {
                    if !tier.lines.is_empty() {
                        template_lines = tier.lines.clone();
                    }
                    ranges = tier.ranges.clone();
                    tier_rank = tier.tier_rank;
                    total_tiers = tier.total_tiers;
                    if values.len() != ranges.len() {
                        values = ranges.iter().map(|r| ((r.lo + r.hi) * 0.5).round()).collect();
                    }
                    let _ = grp;
                }
            }
            if ranges.is_empty() && !values.is_empty() {
                for &v in &values {
                    ranges.push(CraftModRange { lo: v, hi: v });
                }
            }
            affixes.push(CraftAffix {
                mod_id: a.mod_id.clone(),
                kind: a.kind.clone(),
                affix: a.affix.clone(),
                group: a.group.clone(),
                level: a.level,
                tier_rank,
                total_tiers,
                pool: if a.desecrated {
                    "desecrated".to_string()
                } else if a.bloodmarked {
                    "bloodmarked".to_string()
                } else {
                    "normal".to_string()
                },
                template_lines,
                ranges,
                values,
                fractured: a.fractured,
                desecrated: a.desecrated,
                unrevealed: false,
                bloodmarked: a.bloodmarked,
                forgemarked: false,
                mod_tags: a.mod_tags.clone(),
                granted_tags: a.granted_tags.clone(),
                sanctified_mult: 1.0,
            });
        }
        for _ in 0..parsed.unrevealed_prefixes {
            affixes.push(CraftAffix {
                mod_id: "UnrevealedDesecratedPrefix".to_string(),
                kind: "Prefix".to_string(),
                affix: "Desecrated".to_string(),
                group: "UnrevealedPrefix".to_string(),
                pool: "desecrated".to_string(),
                desecrated: true,
                unrevealed: true,
                sanctified_mult: 1.0,
                ..Default::default()
            });
        }
        for _ in 0..parsed.unrevealed_suffixes {
            affixes.push(CraftAffix {
                mod_id: "UnrevealedDesecratedSuffix".to_string(),
                kind: "Suffix".to_string(),
                affix: "Desecrated".to_string(),
                group: "UnrevealedSuffix".to_string(),
                pool: "desecrated".to_string(),
                desecrated: true,
                unrevealed: true,
                sanctified_mult: 1.0,
                ..Default::default()
            });
        }
        Self {
            name: if parsed.name.is_empty() {
                parsed.base_name.clone()
            } else {
                parsed.name.clone()
            },
            base_name: parsed.base_name.clone(),
            item_type: parsed.item_type.clone(),
            sub_type: parsed.sub_type.clone(),
            rarity: parsed.rarity.to_uppercase(),
            item_level: parsed.item_level.clamp(1, 100),
            quality: parsed.quality,
            catalyst_type: parsed.catalyst_type.clone(),
            catalyst_quality: parsed.catalyst_quality,
            sockets: parsed.sockets,
            socketed_runes: parsed.socketed_runes.clone(),
            corrupted: parsed.corrupted,
            double_corrupted: parsed.double_corrupted,
            sanctified: parsed.sanctified,
            mirrored: parsed.mirrored,
            desecrated: parsed.desecrated,
            reforged_once: false,
            forgemark_tier: None,
            max_prefixes: parsed.max_prefixes,
            max_suffixes: parsed.max_suffixes,
            implicits: parsed.implicits.clone(),
            enchants: parsed.enchants.clone(),
            affixes,
            pending_unveil: None,
            locked_preview: None,
        }
    }

    pub fn effective_limits(&self) -> (usize, usize) {
        if self.rarity.eq_ignore_ascii_case("MAGIC") {
            if self.item_type.eq_ignore_ascii_case("Jewel") {
                let mp = (1i32 + (self.max_prefixes as i32 - 2)).max(0) as usize;
                let ms = (1i32 + (self.max_suffixes as i32 - 2)).max(0) as usize;
                return (mp, ms);
            }
            if self.max_prefixes + self.max_suffixes >= 5
                || self.max_prefixes > 2
                || self.max_suffixes > 2
            {
                let mp = (1i32 + (self.max_prefixes as i32 - 3)).max(0) as usize;
                let ms = (1i32 + (self.max_suffixes as i32 - 3)).max(0) as usize;
                return (mp, ms);
            }
            return (
                self.max_prefixes.min(1) as usize,
                self.max_suffixes.min(1) as usize,
            );
        }
        if self.rarity.eq_ignore_ascii_case("NORMAL") {
            return (0, 0);
        }
        (self.max_prefixes as usize, self.max_suffixes as usize)
    }

    pub fn prefix_count(&self) -> usize {
        self.affixes
            .iter()
            .filter(|a| a.kind.eq_ignore_ascii_case("Prefix"))
            .count()
    }

    pub fn suffix_count(&self) -> usize {
        self.affixes
            .iter()
            .filter(|a| a.kind.eq_ignore_ascii_case("Suffix"))
            .count()
    }

    pub fn open_prefixes(&self) -> usize {
        let (max_p, _) = self.effective_limits();
        max_p.saturating_sub(self.prefix_count())
    }

    pub fn open_suffixes(&self) -> usize {
        let (_, max_s) = self.effective_limits();
        max_s.saturating_sub(self.suffix_count())
    }

    pub fn occupied_groups(&self) -> HashSet<String> {
        self.affixes
            .iter()
            .filter(|a| !a.group.is_empty() && !a.unrevealed)
            .map(|a| a.group.clone())
            .collect()
    }

    pub fn lockout_tags(&self) -> HashSet<String> {
        let mut out = HashSet::new();
        for a in &self.affixes {
            for gt in &a.granted_tags {
                if gt.starts_with("no_") {
                    out.insert(gt.clone());
                }
            }
        }
        out
    }

    pub fn existing_homog_tags(&self) -> HashSet<String> {
        let mut out = HashSet::new();
        for a in &self.affixes {
            for mt in &a.mod_tags {
                if !is_non_homog_tag(mt) {
                    out.insert(mt.clone());
                }
            }
        }
        out
    }

    pub fn has_fractured(&self) -> bool {
        self.affixes.iter().any(|a| a.fractured || a.bloodmarked)
    }

    pub fn has_desecrated(&self) -> bool {
        self.desecrated || self.affixes.iter().any(|a| a.desecrated || a.unrevealed)
    }

    pub fn has_bloodmarked(&self) -> bool {
        self.affixes.iter().any(|a| a.bloodmarked)
    }

    pub fn is_locked(&self) -> bool {
        self.corrupted || self.double_corrupted || self.sanctified || self.mirrored
    }

    pub fn lowest_removable_level(&self) -> Option<u32> {
        self.affixes
            .iter()
            .filter(|a| !a.fractured && !a.bloodmarked && !a.unrevealed && a.level > 0)
            .map(|a| a.level)
            .min()
    }

    /// Emits authentic PoE 2 item text compatible with both PoB2's `Item.lua` parser
    /// and Craft of Exile's `?game=poe2&eimport=` (`Ctrl+Alt+C` when `advanced == true`).
    pub fn to_poe2_item_text(&self, base: Option<&CraftBaseEntry>, advanced: bool) -> String {
        let mut lines: Vec<String> = Vec::with_capacity(32);
        let item_class = item_type_to_poe2_class(&self.item_type);
        lines.push(format!("Item Class: {}", item_class));
        let rarity_label = match self.rarity.to_uppercase().as_str() {
            "MAGIC" => "Magic",
            "RARE" => "Rare",
            "UNIQUE" => "Unique",
            _ => "Normal",
        };
        lines.push(format!("Rarity: {}", rarity_label));
        if rarity_label == "Rare" || rarity_label == "Unique" {
            let title = if self.name.is_empty() || self.name == self.base_name {
                "Omen Craft"
            } else {
                self.name.as_str()
            };
            lines.push(title.to_string());
        }
        lines.push(self.base_name.clone());
        lines.push("--------".to_string());

        if let Some(cat) = &self.catalyst_type {
            if self.catalyst_quality > 0 {
                let pretty = capitalize_first(cat);
                lines.push(format!("Quality ({} Modifiers): +{}% (augmented)", pretty, self.catalyst_quality));
            }
        } else if self.quality > 0 {
            lines.push(format!("Quality: +{}% (augmented)", self.quality));
        }

        if let Some(b) = base {
            if b.req_level > 0 || b.req_str > 0 || b.req_dex > 0 || b.req_int > 0 {
                let mut req_parts = Vec::new();
                if b.req_level > 0 {
                    req_parts.push(format!("Level {}", b.req_level));
                }
                if b.req_str > 0 {
                    req_parts.push(format!("{} Str", b.req_str));
                }
                if b.req_dex > 0 {
                    req_parts.push(format!("{} Dex", b.req_dex));
                }
                if b.req_int > 0 {
                    req_parts.push(format!("{} Int", b.req_int));
                }
                lines.push(format!("Requires: {}", req_parts.join(", ")));
            }
        }

        let sock_cnt = self.sockets.max(self.socketed_runes.len() as u32);
        if sock_cnt > 0 {
            let s_str = vec!["S"; sock_cnt as usize].join(" ");
            lines.push(format!("Sockets: {}", s_str));
            for rn in &self.socketed_runes {
                if !rn.is_empty() && rn != "None" {
                    lines.push(format!("Rune: {}", rn));
                }
            }
        }
        lines.push("--------".to_string());
        lines.push(format!("Item Level: {}", self.item_level));

        if !self.enchants.is_empty() {
            lines.push("--------".to_string());
            for enc in &self.enchants {
                if advanced {
                    lines.push("{ Enchant Modifier }".to_string());
                }
                if enc.contains("(enchant)") {
                    lines.push(enc.clone());
                } else {
                    lines.push(format!("{} (enchant)", enc));
                }
            }
        }

        if !self.implicits.is_empty() {
            lines.push("--------".to_string());
            for imp in &self.implicits {
                if advanced {
                    lines.push("{ Implicit Modifier }".to_string());
                }
                if imp.contains("(implicit)") {
                    lines.push(imp.clone());
                } else {
                    lines.push(format!("{} (implicit)", imp));
                }
            }
        }

        if !self.affixes.is_empty() {
            lines.push("--------".to_string());
            for af in &self.affixes {
                if advanced {
                    let mut pfx_tags = Vec::new();
                    if af.fractured {
                        pfx_tags.push("Fractured");
                    }
                    if af.desecrated {
                        pfx_tags.push("Desecrated");
                    }
                    if af.bloodmarked {
                        pfx_tags.push("Bloodmarked");
                    }
                    let prefix_str = if pfx_tags.is_empty() {
                        String::new()
                    } else {
                        format!("{} ", pfx_tags.join(" "))
                    };
                    let tier_str = if af.tier_rank > 0 {
                        format!(" (Tier: {})", af.tier_rank)
                    } else {
                        String::new()
                    };
                    let affix_name = if af.affix.is_empty() {
                        af.group.as_str()
                    } else {
                        af.affix.as_str()
                    };
                    lines.push(format!(
                        "{{ {}{} Modifier \"{}\"{} }}",
                        prefix_str, af.kind, affix_name, tier_str
                    ));
                }
                for ln in af.render_lines(advanced) {
                    let mut out_ln = ln;
                    if af.fractured && !out_ln.contains("(fractured)") {
                        out_ln.push_str(" (fractured)");
                    }
                    if af.desecrated && !af.unrevealed && !out_ln.contains("(desecrated)") {
                        out_ln.push_str(" (desecrated)");
                    }
                    lines.push(out_ln);
                }
            }
        }

        if self.corrupted || self.double_corrupted || self.sanctified || self.mirrored {
            lines.push("--------".to_string());
            if self.double_corrupted {
                lines.push("Twice Corrupted".to_string());
            } else if self.corrupted {
                lines.push("Corrupted".to_string());
            }
            if self.sanctified {
                lines.push("Sanctified".to_string());
            }
            if self.mirrored {
                lines.push("Mirrored".to_string());
            }
        }

        lines.join("\n")
    }
}

pub fn resolve_mid_ranges(line: &str) -> String {
    RANGE_RE
        .replace_all(line, |caps: &regex::Captures| {
            let lo: f64 = caps[1].parse().unwrap_or(0.0);
            let hi: f64 = caps[2].parse().unwrap_or(lo);
            let mid = (lo + hi) * 0.5;
            if lo.fract().abs() < 1e-6 && hi.fract().abs() < 1e-6 {
                format!("{}", mid.round() as i64)
            } else {
                format_num(mid)
            }
        })
        .to_string()
}

pub fn find_tier_in_pool<'a>(
    pool: &'a CraftStudioModPool,
    mod_id: &str,
) -> Option<(&'a crate::pob_engine::CraftStudioModGroup, &'a CraftStudioModTier)> {
    for grp in &pool.groups {
        for t in &grp.tiers {
            if t.mod_id == mod_id {
                return Some((grp, t));
            }
        }
    }
    None
}

pub fn is_non_homog_tag(tag: &str) -> bool {
    matches!(
        tag,
        "unveiled_mod"
            | "amanamu_mod"
            | "ulaman_mod"
            | "kurgal_mod"
            | "conquerors_karui_mod"
            | "conquerors_ezomyte_mod"
            | "conquerors_maraketh_mod"
            | "conquerors_vampire_mod"
            | "historic_abyss_jewel_1"
            | "historic_abyss_jewel_2"
            | "heart_unique_jewel_prefix"
            | "heart_unique_jewel_suffix"
    )
}

fn capitalize_first(s: &str) -> String {
    let mut ch = s.chars();
    match ch.next() {
        None => String::new(),
        Some(f) => f.to_uppercase().collect::<String>() + ch.as_str(),
    }
}

pub fn item_type_to_poe2_class(item_type: &str) -> &str {
    match item_type {
        "Crossbow" => "Crossbows",
        "Bow" => "Bows",
        "One Hand Sword" => "One Hand Swords",
        "Two Hand Sword" => "Two Hand Swords",
        "One Hand Axe" => "One Hand Axes",
        "Two Hand Axe" => "Two Hand Axes",
        "One Hand Mace" => "One Hand Maces",
        "Two Hand Mace" => "Two Hand Maces",
        "Quarterstaff" => "Quarterstaves",
        "Staff" => "Staves",
        "Wand" => "Wands",
        "Sceptre" => "Sceptres",
        "Dagger" => "Daggers",
        "Claw" => "Claws",
        "Spear" => "Spears",
        "Flail" => "Flails",
        "Talisman" => "Talismans",
        "Trap" => "Traps",
        "Body Armour" => "Body Armours",
        "Helmet" => "Helmets",
        "Gloves" => "Gloves",
        "Boots" => "Boots",
        "Tower Shield" => "Tower Shields",
        "Crest Shield" => "Crest Shields",
        "Targe" => "Targes",
        "Buckler" => "Bucklers",
        "Focus" => "Foci",
        "Quiver" => "Quivers",
        "Ring" => "Rings",
        "Amulet" => "Amulets",
        "Belt" => "Belts",
        "Jewel" => "Jewels",
        "Flask" => "Life Flasks",
        "Charm" => "Charms",
        other => other,
    }
}

/// Instant local item property & pseudo calculation (no Lua round-trip required!).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftLocalStats {
    pub pdps: f64,
    pub edps: f64,
    pub total_dps: f64,
    pub aps: f64,
    pub crit_chance: f64,
    pub armour: f64,
    pub evasion: f64,
    pub energy_shield: f64,
    pub ward: f64,
    pub total_life: f64,
    pub total_mana: f64,
    pub total_ele_res: f64,
    pub chaos_res: f64,
    pub move_speed: f64,
    pub spirit: f64,
    pub prefix_count: usize,
    pub suffix_count: usize,
    pub open_prefixes: usize,
    pub open_suffixes: usize,
}

pub fn compute_local_stats(item: &CraftItemState, base: Option<&CraftBaseEntry>) -> CraftLocalStats {
    let mut s = CraftLocalStats {
        prefix_count: item.prefix_count(),
        suffix_count: item.suffix_count(),
        open_prefixes: item.open_prefixes(),
        open_suffixes: item.open_suffixes(),
        ..Default::default()
    };

    let mut add_phys_min = 0.0;
    let mut add_phys_max = 0.0;
    let mut inc_phys_pct = 0.0;
    let mut add_ele_min = 0.0;
    let mut add_ele_max = 0.0;
    let mut inc_as_pct = 0.0;
    let mut add_crit_flat = 0.0;
    let mut inc_crit_pct = 0.0;

    let mut add_arm = 0.0;
    let mut inc_arm_pct = 0.0;
    let mut add_eva = 0.0;
    let mut inc_eva_pct = 0.0;
    let mut add_es = 0.0;
    let mut inc_es_pct = 0.0;
    let mut inc_spirit_pct = 0.0;
    let mut add_spirit = 0.0;

    let is_weapon = base.map(|b| b.phys_max > 0.0 || b.attack_rate > 0.0).unwrap_or(false);
    let is_armour = base
        .map(|b| b.armour > 0 || b.evasion > 0 || b.energy_shield > 0 || b.ward > 0)
        .unwrap_or(false);

    let mut all_lines: Vec<String> = Vec::new();
    for imp in &item.implicits {
        all_lines.push(imp.clone());
    }
    for af in &item.affixes {
        if !af.unrevealed {
            for ln in af.render_lines(false) {
                all_lines.push(ln);
            }
        }
    }

    for ln in &all_lines {
        let lo = ln.to_lowercase();
        let nums: Vec<f64> = NUM_RE
            .captures_iter(&lo)
            .filter_map(|c| c[1].parse::<f64>().ok())
            .collect();
        if nums.is_empty() {
            continue;
        }
        let n0 = nums[0];
        let n1 = nums.get(1).copied().unwrap_or(n0);

        if is_weapon && lo.starts_with("adds ") && !lo.contains("to attacks") && !lo.contains("to spells") {
            if lo.contains("physical damage") {
                add_phys_min += n0;
                add_phys_max += n1;
            } else if lo.contains("fire damage")
                || lo.contains("cold damage")
                || lo.contains("lightning damage")
            {
                add_ele_min += n0;
                add_ele_max += n1;
            }
        } else if is_weapon && lo.contains("% increased physical damage") && !lo.contains("global") {
            inc_phys_pct += n0;
        } else if is_weapon && lo.contains("% increased attack speed") {
            inc_as_pct += n0;
        } else if is_weapon && lo.contains("to critical hit chance") {
            add_crit_flat += n0;
        } else if is_weapon && lo.contains("% increased critical hit chance") {
            inc_crit_pct += n0;
        }

        if is_armour && lo.contains("to armour") && !lo.contains("%") {
            add_arm += n0;
        }
        if is_armour && lo.contains("to evasion rating") && !lo.contains("%") {
            add_eva += n0;
        }
        if is_armour && lo.contains("to maximum energy shield") && !lo.contains("%") {
            add_es += n0;
        }
        if is_armour && lo.contains("% increased armour") {
            inc_arm_pct += n0;
            if lo.contains("evasion") {
                inc_eva_pct += n0;
            }
            if lo.contains("energy shield") {
                inc_es_pct += n0;
            }
        } else if is_armour && lo.contains("% increased evasion") {
            inc_eva_pct += n0;
            if lo.contains("energy shield") {
                inc_es_pct += n0;
            }
        } else if is_armour && lo.contains("% increased energy shield") {
            inc_es_pct += n0;
        }

        if lo.contains("to maximum life") && !lo.contains("%") {
            s.total_life += n0;
        } else if lo.contains("to maximum mana") && !lo.contains("%") {
            s.total_mana += n0;
        } else if lo.contains("to all elemental resistances")
            && !lo.contains("maximum")
            && !lo.contains("minion")
            && !lo.contains("enem")
        {
            s.total_ele_res += n0 * 3.0;
        } else if lo.contains("resistances")
            && !lo.contains("maximum")
            && !lo.contains("minion")
            && !lo.contains("enem")
        {
            let mut ele_hits = 0.0;
            if lo.contains("fire") {
                ele_hits += 1.0;
            }
            if lo.contains("cold") {
                ele_hits += 1.0;
            }
            if lo.contains("lightning") {
                ele_hits += 1.0;
            }
            if ele_hits > 0.0 {
                s.total_ele_res += n0 * ele_hits;
            }
            if lo.contains("chaos") {
                s.chaos_res += n0;
            }
        } else if (lo.contains("to fire resistance")
            || lo.contains("to cold resistance")
            || lo.contains("to lightning resistance"))
            && !lo.contains("maximum")
            && !lo.contains("minion")
            && !lo.contains("enem")
        {
            s.total_ele_res += n0;
        } else if lo.contains("to chaos resistance")
            && !lo.contains("maximum")
            && !lo.contains("minion")
            && !lo.contains("enem")
        {
            s.chaos_res += n0;
        } else if lo.contains("% increased movement speed") {
            s.move_speed += n0;
        } else if lo.contains("% increased spirit") {
            inc_spirit_pct += n0;
        } else if lo.contains("to spirit") && !lo.contains("%") {
            add_spirit += n0;
        }
    }

    if let Some(b) = base {
        let q = item.quality as f64;
        if is_weapon && b.attack_rate > 0.0 {
            let aps = b.attack_rate * (1.0 + inc_as_pct / 100.0);
            let phys_mult = (1.0 + inc_phys_pct / 100.0) * (1.0 + q / 100.0);
            let p_min = (b.phys_min + add_phys_min) * phys_mult;
            let p_max = (b.phys_max + add_phys_max) * phys_mult;
            let pdps = ((p_min + p_max) * 0.5) * aps;
            let edps = ((add_ele_min + add_ele_max) * 0.5) * aps;
            s.aps = (aps * 100.0).round() / 100.0;
            s.pdps = (pdps * 10.0).round() / 10.0;
            s.edps = (edps * 10.0).round() / 10.0;
            s.total_dps = ((pdps + edps) * 10.0).round() / 10.0;
            s.crit_chance = (((b.crit_chance + add_crit_flat) * (1.0 + inc_crit_pct / 100.0)) * 100.0).round() / 100.0;
        }
        if is_armour {
            let q_mult = 1.0 + q / 100.0;
            if b.armour > 0 || add_arm > 0.0 {
                s.armour = ((b.armour as f64 + add_arm) * (1.0 + inc_arm_pct / 100.0) * q_mult).round();
            }
            if b.evasion > 0 || add_eva > 0.0 {
                s.evasion = ((b.evasion as f64 + add_eva) * (1.0 + inc_eva_pct / 100.0) * q_mult).round();
            }
            if b.energy_shield > 0 || add_es > 0.0 {
                s.energy_shield = ((b.energy_shield as f64 + add_es) * (1.0 + inc_es_pct / 100.0) * q_mult).round();
            }
            s.ward = b.ward as f64;
        }
        if b.spirit > 0 || add_spirit > 0.0 {
            s.spirit = ((b.spirit as f64 + add_spirit) * (1.0 + inc_spirit_pct / 100.0)).round();
        }
    }

    s
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftDiffLine {
    /// `"added"`, `"removed"`, `"changed"`, `"meta"`
    pub change: String,
    pub kind: String,
    pub text: String,
}

pub fn diff_items(before: &CraftItemState, after: &CraftItemState) -> Vec<CraftDiffLine> {
    let mut out = Vec::new();
    if before.rarity != after.rarity {
        out.push(CraftDiffLine {
            change: "meta".to_string(),
            kind: "Rarity".to_string(),
            text: format!("{} -> {}", before.rarity, after.rarity),
        });
    }
    if before.corrupted != after.corrupted && after.corrupted {
        out.push(CraftDiffLine {
            change: "meta".to_string(),
            kind: "Status".to_string(),
            text: if after.double_corrupted {
                "Twice Corrupted".to_string()
            } else {
                "Corrupted".to_string()
            },
        });
    }
    if before.sanctified != after.sanctified && after.sanctified {
        out.push(CraftDiffLine {
            change: "meta".to_string(),
            kind: "Status".to_string(),
            text: "Sanctified".to_string(),
        });
    }
    if before.sockets != after.sockets {
        out.push(CraftDiffLine {
            change: "meta".to_string(),
            kind: "Sockets".to_string(),
            text: format!("{} -> {}", before.sockets, after.sockets),
        });
    }
    if before.quality != after.quality {
        out.push(CraftDiffLine {
            change: "meta".to_string(),
            kind: "Quality".to_string(),
            text: format!("+{}% -> +{}%", before.quality, after.quality),
        });
    }

    for imp in &after.implicits {
        if !before.implicits.contains(imp) {
            out.push(CraftDiffLine {
                change: "added".to_string(),
                kind: "Implicit".to_string(),
                text: imp.clone(),
            });
        }
    }
    for imp in &before.implicits {
        if !after.implicits.contains(imp) {
            out.push(CraftDiffLine {
                change: "removed".to_string(),
                kind: "Implicit".to_string(),
                text: imp.clone(),
            });
        }
    }

    for a in &before.affixes {
        let same_id = after.affixes.iter().find(|b| b.mod_id == a.mod_id && b.kind == a.kind);
        match same_id {
            None => out.push(CraftDiffLine {
                change: "removed".to_string(),
                kind: a.kind.clone(),
                text: a.display_text(false),
            }),
            Some(b) => {
                if a.display_text(false) != b.display_text(false) || a.fractured != b.fractured {
                    out.push(CraftDiffLine {
                        change: "changed".to_string(),
                        kind: b.kind.clone(),
                        text: format!(
                            "{} -> {}{}",
                            a.display_text(false),
                            b.display_text(false),
                            if b.fractured && !a.fractured { " [Fractured]" } else { "" }
                        ),
                    });
                }
            }
        }
    }
    for b in &after.affixes {
        let existed = before.affixes.iter().any(|a| a.mod_id == b.mod_id && a.kind == b.kind);
        if !existed {
            out.push(CraftDiffLine {
                change: "added".to_string(),
                kind: b.kind.clone(),
                text: b.display_text(false),
            });
        }
    }
    out
}
