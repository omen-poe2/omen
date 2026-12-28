//! Zero-API-call exact single-item PoE 2 Trade 2 direct link builder (v8.7.0).
//!
//! Generates native `/trade2/search/poe2/{league}/{H4sI...}` Gzip + Base64URL links
//! that resolve straight to the exact seller listing (`total = 1`) with ZERO extra
//! GGG API calls and a clean `?q=` fallback if compression fails.

use super::catalog::Trade2StatCatalog;
use super::matching::match_item_mods_to_trade2;
use super::percent_encode;
use crate::pob_engine::trade2_live::Trade2UpgradeCandidate;
use crate::pob_engine::types::{
    PobParsedArmourInfo, PobParsedItemInfo, PobParsedModLine, PobParsedWeaponInfo,
};
use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use serde_json::{json, Map, Value};
use std::io::{Read, Write};

fn json_clean_num(v: f64) -> Value {
    if (v - v.round()).abs() < 1e-6 && v.abs() < 1e15 {
        json!(v.round() as i64)
    } else {
        json!((v * 100.0).round() / 100.0)
    }
}

fn infer_item_type_from_text_and_base(item_raw: &str, base_type: &str) -> (String, String) {
    for line in item_raw.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("Item Class:") {
            let cls = rest.trim().to_ascii_lowercase();
            let mapped = match cls.as_str() {
                "crossbows" | "crossbow" => ("Crossbow", ""),
                "bows" | "bow" => ("Bow", ""),
                "quarterstaves" | "quarterstaff" | "warstaves" | "warstaff" => {
                    ("Quarterstaff", "Warstaff")
                }
                "staves" | "staff" => ("Staff", ""),
                "wands" | "wand" => ("Wand", ""),
                "sceptres" | "sceptre" => ("Sceptre", ""),
                "spears" | "spear" => ("Spear", ""),
                "flails" | "flail" => ("Flail", ""),
                "daggers" | "dagger" => ("Dagger", ""),
                "claws" | "claw" => ("Claw", ""),
                "talismans" | "talisman" => ("Talisman", ""),
                "traps" | "trap" => ("Trap", ""),
                "one hand maces" | "one hand mace" => ("One Hand Mace", ""),
                "two hand maces" | "two hand mace" => ("Two Hand Mace", ""),
                "one hand swords" | "one hand sword" => ("One Hand Sword", ""),
                "two hand swords" | "two hand sword" => ("Two Hand Sword", ""),
                "one hand axes" | "one hand axe" => ("One Hand Axe", ""),
                "two hand axes" | "two hand axe" => ("Two Hand Axe", ""),
                "bucklers" | "buckler" => ("Buckler", "Evasion"),
                "shields" | "shield" | "tower shields" | "crest shields" | "targes" => {
                    ("Shield", "")
                }
                "foci" | "focus" => ("Focus", ""),
                "quivers" | "quiver" => ("Quiver", ""),
                "helmets" | "helmet" => ("Helmet", ""),
                "body armours" | "body armour" => ("Body Armour", ""),
                "gloves" => ("Gloves", ""),
                "boots" => ("Boots", ""),
                "amulets" | "amulet" => ("Amulet", ""),
                "rings" | "ring" => ("Ring", ""),
                "belts" | "belt" => ("Belt", ""),
                "jewels" | "jewel" => ("Jewel", ""),
                "life flasks" => ("Flask", "Life"),
                "mana flasks" => ("Flask", "Mana"),
                "charms" | "charm" => ("Charm", ""),
                _ => ("", ""),
            };
            if !mapped.0.is_empty() {
                return (mapped.0.to_string(), mapped.1.to_string());
            }
        }
    }

    let b = base_type.to_ascii_lowercase();
    if b.contains("crossbow") {
        return ("Crossbow".to_string(), String::new());
    }
    if b.contains("quarterstaff") || b.contains("warstaff") {
        return ("Quarterstaff".to_string(), "Warstaff".to_string());
    }
    if b.contains("staff") {
        return ("Staff".to_string(), String::new());
    }
    if b.contains("wand") {
        return ("Wand".to_string(), String::new());
    }
    if b.contains("sceptre") {
        return ("Sceptre".to_string(), String::new());
    }
    if b.contains("bow") {
        return ("Bow".to_string(), String::new());
    }
    if b.contains("spear") {
        return ("Spear".to_string(), String::new());
    }
    if b.contains("flail") {
        return ("Flail".to_string(), String::new());
    }
    if b.contains("dagger") || b.contains("shank") {
        return ("Dagger".to_string(), String::new());
    }
    if b.contains("claw") {
        return ("Claw".to_string(), String::new());
    }
    if b.contains("talisman") {
        return ("Talisman".to_string(), String::new());
    }
    if b.contains("buckler") {
        return ("Buckler".to_string(), "Evasion".to_string());
    }
    if b.contains("shield") || b.contains("targe") {
        return ("Shield".to_string(), String::new());
    }
    if b.contains("focus") {
        return ("Focus".to_string(), String::new());
    }
    if b.contains("quiver") {
        return ("Quiver".to_string(), String::new());
    }
    if b.contains("ring") {
        return ("Ring".to_string(), String::new());
    }
    if b.contains("amulet") {
        return ("Amulet".to_string(), String::new());
    }
    if b.contains("belt") || b.contains("sash") {
        return ("Belt".to_string(), String::new());
    }
    if b.contains("boots")
        || b.contains("greaves")
        || b.contains("shoes")
        || b.contains("sabatons")
        || b.contains("sandals")
        || b.contains("leggings")
    {
        return ("Boots".to_string(), String::new());
    }
    if b.contains("gloves")
        || b.contains("gauntlets")
        || b.contains("mitts")
        || b.contains("bracers")
        || b.contains("wraps")
        || b.contains("cuffs")
    {
        return ("Gloves".to_string(), String::new());
    }
    if b.contains("helm")
        || b.contains("mask")
        || b.contains("hood")
        || b.contains("crown")
        || b.contains("circlet")
        || b.contains("tiara")
        || b.contains("cap")
    {
        return ("Helmet".to_string(), String::new());
    }
    if matches!(
        b.as_str(),
        "ruby" | "emerald" | "sapphire" | "diamond" | "time-lost ruby" | "time-lost emerald"
            | "time-lost sapphire" | "time-lost diamond"
    ) || b.contains("jewel")
    {
        return ("Jewel".to_string(), String::new());
    }
    if b.contains("flask") {
        return ("Flask".to_string(), String::new());
    }
    if b.contains("charm") {
        return ("Charm".to_string(), String::new());
    }
    (String::new(), String::new())
}

fn is_meta_or_footer_line(lo: &str) -> bool {
    matches!(
        lo,
        "corrupted"
            | "twice corrupted"
            | "sanctified"
            | "mirrored"
            | "unidentified"
            | "requirements:"
    ) || lo.starts_with("rarity:")
        || lo.starts_with("item class:")
        || lo.starts_with("item level:")
        || lo.starts_with("levelreq:")
        || lo.starts_with("requires:")
        || lo.starts_with("requires level")
        || lo.starts_with("level:")
        || lo.starts_with("str:")
        || lo.starts_with("dex:")
        || lo.starts_with("int:")
        || lo.starts_with("quality:")
        || lo.starts_with("quality (")
        || lo.starts_with("sockets:")
        || lo.starts_with("rune:")
        || lo.starts_with("implicits:")
        || lo.starts_with("armour:")
        || lo.starts_with("evasion")
        || lo.starts_with("energy shield:")
        || lo.starts_with("runic ward:")
        || lo.starts_with("ward:")
        || lo.starts_with("block chance:")
        || lo.starts_with("chance to block:")
        || lo.starts_with("physical damage:")
        || lo.starts_with("elemental damage:")
        || lo.starts_with("chaos damage:")
        || lo.starts_with("fire damage:")
        || lo.starts_with("cold damage:")
        || lo.starts_with("lightning damage:")
        || lo.starts_with("critical hit chance:")
        || lo.starts_with("critical strike chance:")
        || lo.starts_with("attacks per second:")
        || lo.starts_with("reload time:")
        || lo.starts_with("charm slots:")
        || lo.starts_with("spirit:")
        || lo.starts_with("radius:")
        || lo.starts_with("limited to:")
        || lo.starts_with("grants skill:")
        || lo.starts_with("note:")
        || lo.starts_with("place into")
}

fn extract_explicit_mod_lines(item_raw: &str) -> Vec<PobParsedModLine> {
    let mut out = Vec::new();
    if item_raw.trim().is_empty() {
        return out;
    }

    if !item_raw.contains("--------") {
        let raw_lines: Vec<&str> = item_raw
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        let implicits_idx = raw_lines
            .iter()
            .position(|l| l.to_ascii_lowercase().starts_with("implicits:"));
        let mut skip_header_name_lines: usize = 0;
        let slice = if let Some(idx) = implicits_idx {
            &raw_lines[idx + 1..]
        } else {
            &raw_lines[..]
        };

        for line in slice {
            let lo = line.to_ascii_lowercase();
            if implicits_idx.is_none() && lo.starts_with("rarity:") {
                let rar = lo.trim_start_matches("rarity:").trim();
                skip_header_name_lines = if rar == "normal" || rar == "magic" {
                    1
                } else {
                    2
                };
                continue;
            }
            if matches!(
                lo.as_str(),
                "corrupted" | "twice corrupted" | "sanctified" | "mirrored" | "unidentified"
            ) {
                break;
            }
            if is_meta_or_footer_line(&lo) {
                skip_header_name_lines = 0;
                continue;
            }
            if skip_header_name_lines > 0 {
                skip_header_name_lines -= 1;
                continue;
            }
            // Pure explicit mods have no leading `{implicit}`/`{enchant}`/`{rune}`/`{fractured}`/`{desecrated}`/`{crafted}` tag
            if line.starts_with('{') {
                continue;
            }
            out.push(PobParsedModLine {
                line: (*line).to_string(),
                category: "explicit".to_string(),
                parsed: true,
                ..Default::default()
            });
        }
        return out;
    }

    let sections: Vec<&str> = item_raw.split("--------").collect();
    for sec in sections.iter().skip(1) {
        let lines: Vec<&str> = sec
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        if lines.is_empty() {
            continue;
        }
        let first_lo = lines[0].to_ascii_lowercase();
        if is_meta_or_footer_line(&first_lo) {
            continue;
        }
        for line in lines {
            let lo = line.to_ascii_lowercase();
            if is_meta_or_footer_line(&lo) {
                continue;
            }
            if lo.ends_with("(implicit)")
                || lo.ends_with("(rune)")
                || lo.ends_with("(enchant)")
                || lo.ends_with("(fractured)")
                || lo.ends_with("(desecrated)")
                || lo.ends_with("(crafted)")
                || lo.ends_with("(mutated)")
            {
                continue;
            }
            out.push(PobParsedModLine {
                line: line.to_string(),
                category: "explicit".to_string(),
                parsed: true,
                ..Default::default()
            });
        }
    }
    out
}

fn tiebreaker_priority(trade_text: &str, raw_line: &str) -> i32 {
    let lo = format!("{trade_text} {raw_line}").to_ascii_lowercase();
    if lo.contains("level of") {
        100
    } else if lo.contains("movement speed") && !lo.contains("penalty") {
        95
    } else if lo.contains("spirit") {
        90
    } else if lo.contains("maximum life") {
        85
    } else if lo.contains("resistance") {
        80
    } else if lo.contains("critical") {
        75
    } else if lo.contains("attack speed") || lo.contains("cast speed") || lo.contains("skill speed")
    {
        70
    } else if lo.contains("physical damage") || lo.contains("more spell") {
        65
    } else {
        50
    }
}

fn extract_tiebreaker_filters(
    cand: &Trade2UpgradeCandidate,
    catalog: &Trade2StatCatalog,
) -> Vec<Value> {
    let mod_lines = extract_explicit_mod_lines(&cand.item_raw);
    if mod_lines.is_empty() {
        return Vec::new();
    }

    let (item_type, sub_type) = infer_item_type_from_text_and_base(&cand.item_raw, &cand.base_type);
    let raw_lo = cand.item_raw.to_ascii_lowercase();
    let has_weapon = raw_lo.contains("physical damage:")
        || raw_lo.contains("attacks per second:")
        || matches!(
            item_type.as_str(),
            "Crossbow"
                | "Bow"
                | "Quarterstaff"
                | "Spear"
                | "Flail"
                | "Dagger"
                | "Claw"
                | "Talisman"
                | "One Hand Mace"
                | "Two Hand Mace"
                | "One Hand Sword"
                | "Two Hand Sword"
                | "One Hand Axe"
                | "Two Hand Axe"
        );
    let has_armour = raw_lo.contains("armour:")
        || raw_lo.contains("evasion")
        || raw_lo.contains("energy shield:")
        || matches!(
            item_type.as_str(),
            "Helmet" | "Body Armour" | "Gloves" | "Boots" | "Shield" | "Buckler" | "Focus"
        );

    let parsed = PobParsedItemInfo {
        name: cand.item_name.clone(),
        title: cand.raw_name.clone(),
        base_name: cand.base_type.clone(),
        rarity: cand.rarity.to_ascii_uppercase(),
        item_type,
        sub_type,
        item_level: cand.ilvl,
        quality: cand.quality,
        corrupted: cand.corrupted,
        sanctified: cand.sanctified,
        mirrored: cand.mirrored,
        sockets: cand.sockets,
        weapon: has_weapon.then_some(PobParsedWeaponInfo {
            total_dps: 1.0,
            phys_dps: 1.0,
            ele_dps: 0.0,
            chaos_dps: 0.0,
            attack_rate: 1.0,
            crit_chance: 5.0,
        }),
        armour: has_armour.then_some(PobParsedArmourInfo {
            armour: 1,
            evasion: 1,
            energy_shield: 1,
            ward: 0,
            block_chance: 0.0,
        }),
        mod_lines,
        ..Default::default()
    };

    let matched = match_item_mods_to_trade2(&parsed);
    let mut scored: Vec<(i32, f64, String, f64)> = Vec::new();
    for m in matched {
        if !m.stat_id.starts_with("explicit.") || m.inverted {
            continue;
        }
        if m.trade_text.contains("# to #") {
            continue;
        }
        if !catalog.valid_ids.is_empty() && !catalog.is_valid_stat_id(&m.stat_id) {
            continue;
        }
        let Some(val) = m.value.filter(|v| v.is_finite()) else {
            continue;
        };
        let prio = tiebreaker_priority(&m.trade_text, &m.raw_line);
        scored.push((prio, val.abs(), m.stat_id, val));
    }

    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal))
            .then_with(|| a.2.cmp(&b.2))
    });

    scored
        .into_iter()
        .take(2)
        .map(|(_, _, stat_id, val)| {
            json!({
                "id": stat_id,
                "value": {
                    "min": json_clean_num(val.floor()),
                    "max": json_clean_num(val.ceil())
                }
            })
        })
        .collect()
}

/// Builds the exact single-item Trade 2 `query` inner object (`status`, `type`, optional Unique `name`,
/// `filters.{trade_filters,type_filters,misc_filters,equipment_filters}`, and up to 2 explicit stat tiebreakers).
pub fn build_direct_single_item_query(
    cand: &Trade2UpgradeCandidate,
    catalog: &Trade2StatCatalog,
) -> Value {
    let mut query_inner = Map::new();
    query_inner.insert(
        "status".to_string(),
        json!({ "option": if cand.instant_buyout { "securable" } else { "any" } }),
    );

    let base_trimmed = cand.base_type.trim();
    if !base_trimmed.is_empty() {
        query_inner.insert("type".to_string(), json!(base_trimmed));
    }

    let raw_name_trimmed = cand.raw_name.trim();
    if cand.rarity.eq_ignore_ascii_case("Unique") && !raw_name_trimmed.is_empty() {
        query_inner.insert("name".to_string(), json!(raw_name_trimmed));
    }

    let mut filters = Map::new();

    // trade_filters: seller account (`input`, NEVER `option`!) + exact price & currency
    let mut trade_f = Map::new();
    let acct = cand.account_name.trim();
    if !acct.is_empty() {
        trade_f.insert("account".to_string(), json!({ "input": acct }));
    }
    let cur = cand.currency.trim();
    if cand.price.is_finite() && cand.price > 0.0 && !cur.is_empty() {
        let p_num = json_clean_num(cand.price);
        trade_f.insert(
            "price".to_string(),
            json!({
                "option": cur,
                "min": p_num,
                "max": p_num
            }),
        );
    }
    if !trade_f.is_empty() {
        filters.insert(
            "trade_filters".to_string(),
            json!({ "filters": Value::Object(trade_f) }),
        );
    }

    // type_filters: ilvl lives under `type_filters` in PoE 2 1.0 `/api/trade2/data/filters`!
    if cand.ilvl > 0 {
        filters.insert(
            "type_filters".to_string(),
            json!({
                "filters": {
                    "ilvl": { "min": cand.ilvl, "max": cand.ilvl }
                }
            }),
        );
    }

    // misc_filters: corrupted exact match
    filters.insert(
        "misc_filters".to_string(),
        json!({
            "filters": {
                "corrupted": { "option": if cand.corrupted { "true" } else { "false" } }
            }
        }),
    );

    // equipment_filters: rune_sockets exact match when socketed
    if cand.sockets > 0 {
        filters.insert(
            "equipment_filters".to_string(),
            json!({
                "filters": {
                    "rune_sockets": { "min": cand.sockets, "max": cand.sockets }
                }
            }),
        );
    }

    query_inner.insert("filters".to_string(), Value::Object(filters));

    let tiebreakers = extract_tiebreaker_filters(cand, catalog);
    query_inner.insert(
        "stats".to_string(),
        json!([{
            "type": "and",
            "filters": tiebreakers
        }]),
    );

    Value::Object(query_inner)
}

fn encode_gzip_base64url(payload: &str) -> Result<String, String> {
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(payload.as_bytes())
        .map_err(|e| format!("gzip write failed: {e}"))?;
    let gz_bytes = enc
        .finish()
        .map_err(|e| format!("gzip finish failed: {e}"))?;
    Ok(URL_SAFE_NO_PAD.encode(gz_bytes))
}

/// Decodes a native PoE 2 Trade 2 `H4sI...` Gzip + Base64URL query token back into JSON.
pub fn decode_direct_trade_url_token(token: &str) -> Result<Value, String> {
    let bytes = URL_SAFE_NO_PAD
        .decode(token)
        .or_else(|_| URL_SAFE.decode(token))
        .map_err(|e| format!("base64url decode failed: {e}"))?;
    let mut dec = GzDecoder::new(bytes.as_slice());
    let mut json_str = String::new();
    dec.read_to_string(&mut json_str)
        .map_err(|e| format!("gzip decode failed: {e}"))?;
    serde_json::from_str(&json_str).map_err(|e| format!("json parse failed: {e}"))
}

/// Builds a zero-API-call native PoE 2 Trade 2 direct single-item search URL
/// (`https://www.pathofexile.com/trade2/search/poe2/{league}/{H4sI...}`) with `?q=` fallback.
pub fn build_direct_single_item_trade_url(
    cand: &Trade2UpgradeCandidate,
    league: &str,
    catalog: &Trade2StatCatalog,
) -> String {
    let query_inner = build_direct_single_item_query(cand, catalog);
    let encoded_league = percent_encode(league.trim());
    let json_str = query_inner.to_string();
    match encode_gzip_base64url(&json_str) {
        Ok(token) if !token.is_empty() => format!(
            "https://www.pathofexile.com/trade2/search/poe2/{}/{}",
            encoded_league, token
        ),
        _ => {
            let wrapped = json!({
                "query": query_inner,
                "sort": { "price": "asc" }
            });
            format!(
                "https://www.pathofexile.com/trade2/search/poe2/{}?q={}",
                encoded_league,
                percent_encode(&wrapped.to_string())
            )
        }
    }
}
