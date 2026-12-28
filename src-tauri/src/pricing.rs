use crate::state::{AppRuntime, LensIconCatalogEntry, PriceCache, PriceItemRecord};
use chrono::Utc;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::time::Duration;

const USER_AGENT: &str = concat!("Omen-PoE2-Companion/", env!("CARGO_PKG_VERSION"));
const HISTORY_LRU_TTL_MINUTES: i64 = 30;
const HISTORY_LRU_MAX_ENTRIES: usize = 128;

#[inline]
fn round1(v: f64) -> f64 {
    if v.is_finite() {
        (v * 10.0).round() / 10.0
    } else {
        0.0
    }
}

#[inline]
fn round2(v: f64) -> f64 {
    if v.is_finite() {
        (v * 100.0).round() / 100.0
    } else {
        0.0
    }
}

#[inline]
fn round3(v: f64) -> f64 {
    if v.is_finite() {
        (v * 1000.0).round() / 1000.0
    } else {
        0.0
    }
}

#[inline]
fn round4(v: f64) -> f64 {
    if v.is_finite() {
        (v * 10000.0).round() / 10000.0
    } else {
        0.0
    }
}

#[inline]
fn round_unit_ex(v: f64) -> f64 {
    if !v.is_finite() || v <= 0.0 {
        0.0
    } else if v < 1.0 {
        round4(v)
    } else {
        round2(v)
    }
}

#[inline]
fn round_price(v: f64) -> f64 {
    if !v.is_finite() {
        0.0
    } else if v.abs() < 1.0 && v != 0.0 {
        round4(v)
    } else {
        round2(v)
    }
}

fn normalize_sparkline_7d(raw: &[f64]) -> Vec<f64> {
    let clean: Vec<f64> = raw.iter().copied().filter(|v| v.is_finite()).collect();
    if clean.is_empty() {
        return Vec::new();
    }
    if clean.len() <= 7 {
        return clean.into_iter().map(round_price).collect();
    }
    let last_idx = clean.len() - 1;
    let mut out = Vec::with_capacity(7);
    for i in 0..7 {
        let idx = (i * last_idx + 3) / 6;
        out.push(round_price(clean[idx.min(last_idx)]));
    }
    out
}

fn compute_change_7d_pct(points: &[f64]) -> Option<f64> {
    if points.len() < 2 {
        return None;
    }
    let first = *points.first()?;
    let last = *points.last()?;
    if first.is_finite() && last.is_finite() && first > 0.0 {
        Some(round1(((last - first) / first) * 100.0))
    } else {
        None
    }
}

fn parse_log_timestamp(entry: &Value) -> Option<i64> {
    let t_val = entry
        .get("Time")
        .or_else(|| entry.get("time"))
        .or_else(|| entry.get("Timestamp"))
        .or_else(|| entry.get("timestamp"))
        .or_else(|| entry.get("Date"))
        .or_else(|| entry.get("date"))?;
    if let Some(n) = t_val.as_i64() {
        return Some(n);
    }
    if let Some(f) = t_val.as_f64() {
        if f.is_finite() {
            return Some(f as i64);
        }
    }
    if let Some(s) = t_val.as_str() {
        let trimmed = s.trim();
        if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(trimmed) {
            return Some(dt.timestamp_millis());
        }
        if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M:%S") {
            return Some(naive.and_utc().timestamp_millis());
        }
        if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M:%S") {
            return Some(naive.and_utc().timestamp_millis());
        }
        if let Ok(d) = chrono::NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
            return Some(d.and_hms_opt(0, 0, 0)?.and_utc().timestamp_millis());
        }
        if let Ok(n) = trimmed.parse::<i64>() {
            return Some(n);
        }
    }
    None
}

fn parse_price_logs(val: &Value) -> (Vec<f64>, Option<f64>) {
    let arr_opt = val
        .as_array()
        .or_else(|| val.get("PriceLogs").and_then(|v| v.as_array()))
        .or_else(|| val.get("priceLogs").and_then(|v| v.as_array()))
        .or_else(|| val.get("PriceHistory").and_then(|v| v.as_array()))
        .or_else(|| val.get("priceHistory").and_then(|v| v.as_array()))
        .or_else(|| val.get("history").and_then(|v| v.as_array()))
        .or_else(|| val.get("data").and_then(|v| v.as_array()));

    let Some(arr) = arr_opt else {
        return (Vec::new(), None);
    };

    let mut entries: Vec<(Option<i64>, f64)> = Vec::with_capacity(arr.len());
    for entry in arr {
        let p = entry
            .as_f64()
            .or_else(|| entry.get("Price").and_then(|v| v.as_f64()))
            .or_else(|| entry.get("price").and_then(|v| v.as_f64()))
            .or_else(|| entry.get("Value").and_then(|v| v.as_f64()))
            .or_else(|| entry.get("value").and_then(|v| v.as_f64()));
        if let Some(v) = p {
            if v.is_finite() && v > 0.0 {
                entries.push((parse_log_timestamp(entry), v));
            }
        }
    }

    if entries.is_empty() {
        return (Vec::new(), None);
    }

    // Ensure chronological (oldest -> newest) order whenever timestamps are present
    // so newest-first APIs (e.g. poe2scout PriceLogs) never invert sparklines or change_7d_pct!
    let all_have_ts = entries.iter().all(|(ts, _)| ts.is_some());
    if all_have_ts {
        entries.sort_by_key(|(ts, _)| ts.unwrap());
    } else {
        let first_ts = entries.iter().find_map(|(ts, _)| *ts);
        let last_ts = entries.iter().rev().find_map(|(ts, _)| *ts);
        if let (Some(ft), Some(lt)) = (first_ts, last_ts) {
            if ft > lt {
                entries.reverse();
            }
        }
    }

    let raw_prices: Vec<f64> = entries.into_iter().map(|(_, p)| p).collect();
    let spark = normalize_sparkline_7d(&raw_prices);
    let pct = compute_change_7d_pct(&raw_prices);
    (spark, pct)
}

fn parse_poe2scout_item(
    it: &Value,
    div_ex: f64,
    ex_per_chaos: f64,
    fallback_category: &str,
) -> Option<PriceItemRecord> {
    let price = it
        .get("CurrentPrice")
        .and_then(|v| v.as_f64())
        .or_else(|| it.get("currentPrice").and_then(|v| v.as_f64()))
        .or_else(|| it.get("Price").and_then(|v| v.as_f64()))?;
    if !price.is_finite() || price <= 0.0 {
        return None;
    }

    let name = it
        .get("Name")
        .or_else(|| it.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let text = it
        .get("Text")
        .or_else(|| it.get("text"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if name.is_empty() && text.is_empty() {
        return None;
    }

    let cat_raw = it
        .get("CategoryApiId")
        .or_else(|| it.get("categoryApiId"))
        .or_else(|| it.get("Category"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let category_api_id = if !cat_raw.is_empty() {
        cat_raw.to_string()
    } else {
        fallback_category.to_string()
    };

    let icon_url = it
        .get("IconUrl")
        .or_else(|| it.get("iconUrl"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let item_id = it
        .get("ItemId")
        .or_else(|| it.get("itemId"))
        .or_else(|| it.get("Id"))
        .or_else(|| it.get("id"))
        .and_then(|v| v.as_u64());

    let volume = it
        .get("Volume")
        .or_else(|| it.get("volume"))
        .or_else(|| it.get("Quantity"))
        .or_else(|| it.get("quantity"))
        .or_else(|| it.get("ListingCount"))
        .and_then(|v| {
            v.as_u64().or_else(|| {
                v.as_f64()
                    .filter(|f| f.is_finite() && *f >= 0.0)
                    .map(|f| f.round() as u64)
            })
        });

    let (sparkline_7d, mut change_7d_pct) = it
        .get("PriceLogs")
        .or_else(|| it.get("priceLogs"))
        .map(parse_price_logs)
        .unwrap_or_else(|| (Vec::new(), None));

    if change_7d_pct.is_none() {
        change_7d_pct = it
            .get("Change7d")
            .or_else(|| it.get("TotalChange"))
            .or_else(|| it.get("PriceChange"))
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite())
            .map(round1);
    }

    Some(PriceItemRecord {
        name: if !name.is_empty() { name } else { text.clone() },
        text: if !text.is_empty() { text } else { name_fallback(it) },
        current_price: price,
        category_api_id,
        icon_url,
        item_id,
        chaos_price: if ex_per_chaos > 0.0 {
            round2(price / ex_per_chaos)
        } else {
            0.0
        },
        divine_price: if div_ex > 0.0 {
            round4(price / div_ex)
        } else {
            0.0
        },
        sparkline_7d,
        change_7d_pct,
        volume,
        source: "poe2scout".to_string(),
    })
}

fn name_fallback(it: &Value) -> String {
    it.get("Name")
        .or_else(|| it.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string()
}

fn merge_record(
    by_name: &mut HashMap<String, PriceItemRecord>,
    by_text: &mut HashMap<String, PriceItemRecord>,
    rec: PriceItemRecord,
    enrich_only_if_exists: bool,
) {
    let nk = rec.name.trim().to_lowercase();
    let tk = rec.text.trim().to_lowercase();

    if !nk.is_empty() {
        if let Some(existing) = by_name.get_mut(&nk) {
            if existing.sparkline_7d.is_empty() && !rec.sparkline_7d.is_empty() {
                existing.sparkline_7d = rec.sparkline_7d.clone();
            }
            if existing.change_7d_pct.is_none() && rec.change_7d_pct.is_some() {
                existing.change_7d_pct = rec.change_7d_pct;
            }
            if existing.volume.is_none() && rec.volume.is_some() {
                existing.volume = rec.volume;
            }
            if existing.item_id.is_none() && rec.item_id.is_some() {
                existing.item_id = rec.item_id;
            }
            if existing.icon_url.is_empty() && !rec.icon_url.is_empty() {
                existing.icon_url = rec.icon_url.clone();
            }
            if existing.category_api_id.is_empty() && !rec.category_api_id.is_empty() {
                existing.category_api_id = rec.category_api_id.clone();
            }
            let existing_tk = existing.text.trim().to_lowercase();
            let updated_clone = existing.clone();
            if !existing_tk.is_empty() {
                by_text.insert(existing_tk.clone(), updated_clone.clone());
            }
            if !tk.is_empty() && tk != existing_tk {
                by_text.insert(tk, updated_clone);
            }
            return;
        }
    }

    if !tk.is_empty() {
        if let Some(existing) = by_text.get_mut(&tk) {
            if existing.sparkline_7d.is_empty() && !rec.sparkline_7d.is_empty() {
                existing.sparkline_7d = rec.sparkline_7d.clone();
            }
            if existing.change_7d_pct.is_none() && rec.change_7d_pct.is_some() {
                existing.change_7d_pct = rec.change_7d_pct;
            }
            if existing.volume.is_none() && rec.volume.is_some() {
                existing.volume = rec.volume;
            }
            if existing.item_id.is_none() && rec.item_id.is_some() {
                existing.item_id = rec.item_id;
            }
            if existing.icon_url.is_empty() && !rec.icon_url.is_empty() {
                existing.icon_url = rec.icon_url.clone();
            }
            if existing.category_api_id.is_empty() && !rec.category_api_id.is_empty() {
                existing.category_api_id = rec.category_api_id.clone();
            }
            let existing_nk = existing.name.trim().to_lowercase();
            let updated_clone = existing.clone();
            if !existing_nk.is_empty() {
                by_name.insert(existing_nk.clone(), updated_clone.clone());
            }
            if !nk.is_empty() && nk != existing_nk {
                by_name.insert(nk, updated_clone);
            }
            return;
        }
    }

    if enrich_only_if_exists && (!rec.current_price.is_finite() || rec.current_price <= 0.0) {
        return;
    }

    if !nk.is_empty() {
        by_name.insert(nk, rec.clone());
    }
    if !tk.is_empty() {
        by_text.insert(tk, rec);
    }
}

fn parse_poe2scout_currencies_by_category(
    val: &Value,
    div_ex: f64,
    ex_per_chaos: f64,
) -> Vec<PriceItemRecord> {
    let mut out = Vec::new();
    if let Some(obj) = val.as_object() {
        for (cat_key, items_val) in obj {
            if let Some(arr) = items_val.as_array() {
                for it in arr {
                    if let Some(rec) = parse_poe2scout_item(it, div_ex, ex_per_chaos, cat_key) {
                        out.push(rec);
                    }
                }
            }
        }
    } else if let Some(arr) = val.as_array() {
        for entry in arr {
            if let Some(nested) = entry
                .get("Items")
                .or_else(|| entry.get("items"))
                .or_else(|| entry.get("Currencies"))
                .or_else(|| entry.get("currencies"))
                .and_then(|v| v.as_array())
            {
                let cat_key = entry
                    .get("CategoryApiId")
                    .or_else(|| entry.get("ApiId"))
                    .or_else(|| entry.get("Name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("currency");
                for it in nested {
                    if let Some(rec) = parse_poe2scout_item(it, div_ex, ex_per_chaos, cat_key) {
                        out.push(rec);
                    }
                }
            } else if let Some(rec) = parse_poe2scout_item(entry, div_ex, ex_per_chaos, "currency") {
                out.push(rec);
            }
        }
    }
    out
}

fn ninja_category_slug(ninja_type: &str) -> &'static str {
    match ninja_type {
        "Currency" => "currency",
        "Runes" => "runes",
        "SoulCores" => "soul_cores",
        "Omens" | "Ritual" => "omens",
        "Essences" => "essences",
        "Fragments" => "fragments",
        "Idols" => "idols",
        "Forgemarks" => "forgemarks",
        "Abyss" | "Delirium" | "Breach" | "Expedition" | "Verisium" => "currency",
        "UncutGems" => "uncut_gems",
        "LineageSupportGems" => "lineagesupportgems",
        "UniqueWeapons" | "UniqueArmours" | "UniqueAccessories" | "UniqueFlasks"
        | "UniqueJewels" | "UniqueCharms" | "UniqueSanctumRelics" | "UniqueTablets" => "unique",
        "PrecursorTablets" => "tablets",
        _ => "currency",
    }
}

fn normalize_ninja_icon_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return trimmed.to_string();
    }
    if trimmed.starts_with("/poe2/") || trimmed.starts_with("/images/") {
        return format!("https://assets.poe.ninja{}", trimmed);
    }
    if trimmed.starts_with('/') {
        return format!("https://web.poecdn.com{}", trimmed);
    }
    trimmed.to_string()
}

fn slug_to_display_name(slug: &str) -> String {
    let s = slug.trim().to_ascii_lowercase();
    if s.is_empty() {
        return String::new();
    }
    if let Some(rest) = s.strip_prefix("uncut-") {
        let parts: Vec<&str> = rest.split('-').collect();
        if parts.len() == 3 && parts[1] == "gem" {
            if let Ok(lvl) = parts[2].parse::<u32>() {
                let kind = match parts[0] {
                    "skill" => Some("Skill"),
                    "spirit" => Some("Spirit"),
                    "support" => Some("Support"),
                    _ => None,
                };
                if let Some(k) = kind {
                    return format!("Uncut {} Gem (Level {})", k, lvl);
                }
            }
        }
    }
    s.split('-')
        .filter(|w| !w.is_empty())
        .enumerate()
        .map(|(idx, w)| match w {
            "jewellers" => "Jeweller's".to_string(),
            "medveds" => "Medved's".to_string(),
            "olroths" => "Olroth's".to_string(),
            "uhtreds" => "Uhtred's".to_string(),
            "voranas" => "Vorana's".to_string(),
            "runefathers" => "Runefather's".to_string(),
            "runebinders" => "Runebinder's".to_string(),
            "artificers" => "Artificer's".to_string(),
            "gemcutters" => "Gemcutter's".to_string(),
            "arcanists" => "Arcanist's".to_string(),
            "armourers" => "Armourer's".to_string(),
            "glassblowers" => "Glassblower's".to_string(),
            "of" | "the" | "to" | "and" if idx > 0 => w.to_string(),
            other => {
                let mut ch = other.chars();
                match ch.next() {
                    Some(first) => format!("{}{}", first.to_ascii_uppercase(), ch.as_str()),
                    None => String::new(),
                }
            }
        })
        .collect::<Vec<String>>()
        .join(" ")
}

struct NinjaExchangeParsed {
    records: Vec<PriceItemRecord>,
    icons: Vec<LensIconCatalogEntry>,
    core_ex_per_div: Option<f64>,
    core_chaos_per_div: Option<f64>,
}

fn parse_poe_ninja_exchange_full(
    val: &Value,
    ninja_type: &str,
    div_ex: f64,
    ex_per_chaos: f64,
) -> NinjaExchangeParsed {
    let mut out = Vec::new();
    let mut icons = Vec::new();
    let mut seen_icons: HashSet<(String, String)> = HashSet::new();
    let cat_slug = ninja_category_slug(ninja_type);

    let core_ex_per_div = val
        .pointer("/core/rates/exalted")
        .and_then(|v| v.as_f64())
        .filter(|v| v.is_finite() && *v > 1.0);
    let core_chaos_per_div = val
        .pointer("/core/rates/chaos")
        .and_then(|v| v.as_f64())
        .filter(|v| v.is_finite() && *v > 0.5);

    // Build lookup maps from `items`, `core.items` (divine/exalted/chaos), and `currencyDetails`
    let mut id_to_meta: HashMap<String, (String, String)> = HashMap::new();
    let mut name_to_icon: HashMap<String, String> = HashMap::new();

    for arr_opt in [
        val.get("items").and_then(|v| v.as_array()),
        val.pointer("/core/items").and_then(|v| v.as_array()),
    ] {
        if let Some(items_arr) = arr_opt {
            for it in items_arr {
                let id = it.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
                let name = it.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
                let img_raw = it
                    .get("image")
                    .or_else(|| it.get("icon"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim();
                let icon = normalize_ninja_icon_url(img_raw);
                if !id.is_empty() && !name.is_empty() {
                    id_to_meta
                        .entry(id.to_string())
                        .or_insert_with(|| (name.to_string(), icon.clone()));
                }
                if !name.is_empty() && !icon.is_empty() {
                    name_to_icon.entry(name.to_lowercase()).or_insert_with(|| icon.clone());
                    if seen_icons.insert((name.to_lowercase(), icon.clone())) {
                        icons.push(LensIconCatalogEntry {
                            key: name.to_string(),
                            name: name.to_string(),
                            base_type: String::new(),
                            category: ninja_type.to_string(),
                            icon_url: icon,
                            is_unique: false,
                        });
                    }
                }
            }
        }
    }
    if let Some(details_arr) = val.get("currencyDetails").and_then(|v| v.as_array()) {
        for det in details_arr {
            let name = det.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
            let icon = normalize_ninja_icon_url(
                det.get("icon").and_then(|v| v.as_str()).unwrap_or(""),
            );
            if !name.is_empty() && !icon.is_empty() {
                name_to_icon.entry(name.to_lowercase()).or_insert_with(|| icon.clone());
                if seen_icons.insert((name.to_lowercase(), icon.clone())) {
                    icons.push(LensIconCatalogEntry {
                        key: name.to_string(),
                        name: name.to_string(),
                        base_type: String::new(),
                        category: ninja_type.to_string(),
                        icon_url: icon,
                        is_unique: false,
                    });
                }
            }
        }
    }

    let core_primary = val
        .pointer("/core/primary")
        .and_then(|v| v.as_str())
        .unwrap_or("divine")
        .to_ascii_lowercase();

    let Some(lines) = val.get("lines").and_then(|v| v.as_array()) else {
        return NinjaExchangeParsed {
            records: out,
            icons,
            core_ex_per_div,
            core_chaos_per_div,
        };
    };

    let eff_div = core_ex_per_div.unwrap_or(if div_ex.is_finite() && div_ex > 1.0 {
        div_ex
    } else {
        300.0
    });
    let fallback_chaos_per_div =
        if ex_per_chaos.is_finite() && ex_per_chaos > 0.01 && div_ex.is_finite() && div_ex > 1.0 {
            div_ex / ex_per_chaos
        } else {
            20.0
        };
    let eff_chaos_per_div = core_chaos_per_div.unwrap_or(fallback_chaos_per_div);
    let eff_ex_per_chaos = if eff_chaos_per_div > 0.5 {
        eff_div / eff_chaos_per_div
    } else if ex_per_chaos.is_finite() && ex_per_chaos > 0.01 {
        ex_per_chaos
    } else {
        eff_div / 20.0
    };

    for line in lines {
        let id_str = line
            .get("id")
            .or_else(|| line.get("detailsId"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();

        let mut name = line
            .get("currencyTypeName")
            .or_else(|| line.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();

        let mut icon_url = normalize_ninja_icon_url(
            line.get("icon").and_then(|v| v.as_str()).unwrap_or(""),
        );

        if name.is_empty() && !id_str.is_empty() {
            if let Some((mapped_name, mapped_icon)) = id_to_meta.get(id_str) {
                name = mapped_name.clone();
                if icon_url.is_empty() {
                    icon_url = mapped_icon.clone();
                }
            } else {
                name = slug_to_display_name(id_str);
            }
        }
        if name.is_empty() {
            continue;
        }
        if icon_url.is_empty() {
            if let Some(ic) = name_to_icon.get(&name.to_lowercase()) {
                icon_url = ic.clone();
            }
        }

        // Parse sparkline + totalChange from `sparkline`, `receiveSparkLine`, or `paySparkLine`
        let spark_obj = line
            .get("sparkline")
            .or_else(|| line.get("receiveSparkLine"))
            .or_else(|| line.get("paySparkLine"));

        let mut sparkline_7d = Vec::new();
        let mut change_7d_pct: Option<f64> = None;
        if let Some(so) = spark_obj {
            if let Some(data_arr) = so.get("data").and_then(|v| v.as_array()) {
                let pts: Vec<f64> = data_arr
                    .iter()
                    .filter_map(|v| v.as_f64())
                    .filter(|v| v.is_finite())
                    .collect();
                sparkline_7d = normalize_sparkline_7d(&pts);
            }
            change_7d_pct = so
                .get("totalChange")
                .and_then(|v| v.as_f64())
                .filter(|v| v.is_finite())
                .map(round1);
        }

        // Resolve volume / trade count
        let volume = line
            .get("count")
            .or_else(|| line.get("listingCount"))
            .or_else(|| line.pointer("/receive/count"))
            .or_else(|| line.get("volumePrimaryValue"))
            .and_then(|v| {
                v.as_u64().or_else(|| {
                    v.as_f64()
                        .filter(|f| f.is_finite() && *f >= 0.0)
                        .map(|f| f.round() as u64)
                })
            });

        // Resolve Exalted equivalent price using payload core rates when present
        let ex_price = if let Some(ex_eq) = line
            .get("exaltedEquivalent")
            .or_else(|| line.get("exaltedValue"))
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite() && *v > 0.0)
        {
            ex_eq
        } else if let Some(pv) = line
            .get("primaryValue")
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite() && *v > 0.0)
        {
            match core_primary.as_str() {
                "exalted" | "exalted-orb" => pv,
                "chaos" | "chaos-orb" => pv * eff_ex_per_chaos,
                _ => pv * eff_div,
            }
        } else if let Some(div_v) = line
            .get("divineValue")
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite() && *v > 0.0)
        {
            div_v * eff_div
        } else if let Some(ch_eq) = line
            .get("chaosEquivalent")
            .or_else(|| line.get("chaosValue"))
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite() && *v > 0.0)
        {
            ch_eq * eff_ex_per_chaos
        } else {
            0.0
        };

        out.push(PriceItemRecord {
            name: name.clone(),
            text: name,
            current_price: ex_price,
            category_api_id: cat_slug.to_string(),
            icon_url,
            item_id: None,
            chaos_price: if ex_price > 0.0 && eff_ex_per_chaos > 0.0 {
                round2(ex_price / eff_ex_per_chaos)
            } else {
                0.0
            },
            divine_price: if ex_price > 0.0 && eff_div > 0.0 {
                round4(ex_price / eff_div)
            } else {
                0.0
            },
            sparkline_7d,
            change_7d_pct,
            volume,
            source: "poe.ninja".to_string(),
        });
    }

    NinjaExchangeParsed {
        records: out,
        icons,
        core_ex_per_div,
        core_chaos_per_div,
    }
}

#[cfg(test)]
fn parse_poe_ninja_exchange_payload(
    val: &Value,
    ninja_type: &str,
    div_ex: f64,
    ex_per_chaos: f64,
) -> Vec<PriceItemRecord> {
    parse_poe_ninja_exchange_full(val, ninja_type, div_ex, ex_per_chaos).records
}

fn parse_poe_ninja_stash_payload(
    val: &Value,
    ninja_type: &str,
    div_ex: f64,
    ex_per_chaos: f64,
) -> (Vec<PriceItemRecord>, Vec<LensIconCatalogEntry>) {
    let mut best_by_name: HashMap<String, PriceItemRecord> = HashMap::new();
    let mut icons: Vec<LensIconCatalogEntry> = Vec::new();
    let mut seen_icons: HashSet<(String, String)> = HashSet::new();
    let cat_slug = ninja_category_slug(ninja_type);
    let is_unique = ninja_type.starts_with("Unique");

    let Some(lines) = val.get("lines").and_then(|v| v.as_array()) else {
        return (Vec::new(), Vec::new());
    };

    for line in lines {
        let name = line
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if name.is_empty() {
            continue;
        }
        let base_type = line
            .get("baseType")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let details_id = line
            .get("detailsId")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let icon_url = normalize_ninja_icon_url(
            line.get("icon").and_then(|v| v.as_str()).unwrap_or(""),
        );
        let div_val = line
            .get("primaryValue")
            .or_else(|| line.get("divineValue"))
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite() && *v > 0.0);

        if !icon_url.is_empty() && seen_icons.insert((name.to_lowercase(), icon_url.clone())) {
            let key = if !details_id.is_empty() {
                details_id
            } else if !base_type.is_empty() {
                format!("{} ({})", name, base_type)
            } else {
                name.clone()
            };
            icons.push(LensIconCatalogEntry {
                key,
                name: name.clone(),
                base_type: base_type.clone(),
                category: ninja_type.to_string(),
                icon_url: icon_url.clone(),
                is_unique,
            });
        }

        let Some(pv_div) = div_val else {
            continue;
        };
        let ex_price = pv_div * div_ex;

        let mut sparkline_7d = Vec::new();
        let mut change_7d_pct: Option<f64> = None;
        if let Some(so) = line.get("sparkline") {
            if let Some(data_arr) = so.get("data").and_then(|v| v.as_array()) {
                let pts: Vec<f64> = data_arr
                    .iter()
                    .filter_map(|v| v.as_f64())
                    .filter(|v| v.is_finite())
                    .collect();
                sparkline_7d = normalize_sparkline_7d(&pts);
            }
            change_7d_pct = so
                .get("totalChange")
                .and_then(|v| v.as_f64())
                .filter(|v| v.is_finite())
                .map(round1);
        }
        let volume = line
            .get("count")
            .or_else(|| line.get("listingCount"))
            .and_then(|v| {
                v.as_u64().or_else(|| {
                    v.as_f64()
                        .filter(|f| f.is_finite() && *f >= 0.0)
                        .map(|f| f.round() as u64)
                })
            });

        let text = if !base_type.is_empty() && !base_type.eq_ignore_ascii_case(&name) {
            format!("{} {}", name, base_type)
        } else {
            name.clone()
        };

        let rec = PriceItemRecord {
            name: name.clone(),
            text,
            current_price: ex_price,
            category_api_id: cat_slug.to_string(),
            icon_url,
            item_id: None,
            chaos_price: if ex_per_chaos > 0.0 {
                round2(ex_price / ex_per_chaos)
            } else {
                0.0
            },
            divine_price: round4(pv_div),
            sparkline_7d,
            change_7d_pct,
            volume,
            source: "poe.ninja".to_string(),
        };

        // Keep the cheapest variant as the headline floor price (avoids 3-socket/corrupted spikes)
        let nk = name.to_lowercase();
        match best_by_name.get(&nk) {
            Some(existing) if existing.current_price <= rec.current_price => {}
            _ => {
                best_by_name.insert(nk, rec);
            }
        }
    }

    (best_by_name.into_values().collect(), icons)
}

async fn fetch_poe2scout_currencies_by_category(
    client: &reqwest::Client,
    lg_esc: &str,
    div_ex: f64,
    ex_per_chaos: f64,
) -> Vec<PriceItemRecord> {
    let url = format!(
        "https://api.poe2scout.com/poe2/Leagues/{}/Currencies/ByCategory",
        lg_esc
    );
    let Ok(resp) = client
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .timeout(Duration::from_secs(6))
        .send()
        .await
    else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(val) = resp.json::<Value>().await else {
        return Vec::new();
    };
    parse_poe2scout_currencies_by_category(&val, div_ex, ex_per_chaos)
}

async fn fetch_poe_ninja_exchange(
    client: &reqwest::Client,
    lg_esc: &str,
    ninja_type: &str,
    div_ex: f64,
    ex_per_chaos: f64,
) -> NinjaExchangeParsed {
    let url = format!(
        "https://poe.ninja/poe2/api/economy/exchange/current/overview?league={}&type={}",
        lg_esc, ninja_type
    );
    let empty = NinjaExchangeParsed {
        records: Vec::new(),
        icons: Vec::new(),
        core_ex_per_div: None,
        core_chaos_per_div: None,
    };
    let Ok(resp) = client
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/json")
        .timeout(Duration::from_secs(7))
        .send()
        .await
    else {
        return empty;
    };
    if !resp.status().is_success() {
        return empty;
    }
    let Ok(val) = resp.json::<Value>().await else {
        return empty;
    };
    parse_poe_ninja_exchange_full(&val, ninja_type, div_ex, ex_per_chaos)
}

async fn fetch_poe_ninja_stash(
    client: &reqwest::Client,
    lg_esc: &str,
    ninja_type: &str,
    div_ex: f64,
    ex_per_chaos: f64,
) -> (Vec<PriceItemRecord>, Vec<LensIconCatalogEntry>) {
    let url = format!(
        "https://poe.ninja/poe2/api/economy/stash/current/item/overview?league={}&type={}",
        lg_esc, ninja_type
    );
    let Ok(resp) = client
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/json")
        .timeout(Duration::from_secs(7))
        .send()
        .await
    else {
        return (Vec::new(), Vec::new());
    };
    if !resp.status().is_success() {
        return (Vec::new(), Vec::new());
    }
    let Ok(val) = resp.json::<Value>().await else {
        return (Vec::new(), Vec::new());
    };
    parse_poe_ninja_stash_payload(&val, ninja_type, div_ex, ex_per_chaos)
}

pub async fn ensure_price_cache(rt: &AppRuntime, force: bool) {
    let league_override = rt.configured_league_override();
    {
        if let Ok(cache) = rt.price_cache.read() {
            let override_matches = league_override
                .as_deref()
                .map(|ov| cache.league.eq_ignore_ascii_case(ov))
                .unwrap_or(true);
            if !force && cache.loaded && override_matches {
                if let Some(loaded_at) = cache.loaded_at {
                    if (Utc::now() - loaded_at).num_minutes() < 15 {
                        return;
                    }
                }
            }
        }
    }

    let (prev_league, mut league, mut divine_price, mut chaos_divine) = rt
        .price_cache
        .read()
        .map(|c| {
            (
                c.league.clone(),
                c.league.clone(),
                c.divine_price,
                c.chaos_divine_price,
            )
        })
        .unwrap_or_else(|_| {
            (
                "Conquerors of Wraeclast".to_string(),
                "Conquerors of Wraeclast".to_string(),
                300.0,
                20.0,
            )
        });

    // 1. Active PoE 2 realm league (respect explicit user league_override when configured)
    if let Some(ov) = league_override {
        league = ov;
    } else if let Ok(resp) = rt
        .http_client
        .get("https://api.poe2scout.com/Realms")
        .header("User-Agent", USER_AGENT)
        .timeout(Duration::from_secs(6))
        .send()
        .await
    {
        if let Ok(realms) = resp.json::<Vec<Value>>().await {
            if let Some(poe2) = realms.iter().find(|r| r["GameApiId"] == "poe2") {
                if let Some(dl) = poe2["DefaultLeagueValue"].as_str() {
                    if !dl.is_empty() {
                        league = dl.to_string();
                    }
                }
            }
        }
    }

    // 2. Divine / Chaos ratio
    if let Ok(resp) = rt
        .http_client
        .get("https://api.poe2scout.com/poe2/Leagues")
        .header("User-Agent", USER_AGENT)
        .timeout(Duration::from_secs(6))
        .send()
        .await
    {
        if let Ok(leagues) = resp.json::<Vec<Value>>().await {
            if let Some(cur) = leagues.iter().find(|l| {
                l["Value"]
                    .as_str()
                    .map(|v| v.eq_ignore_ascii_case(&league))
                    .unwrap_or(false)
            }) {
                if let Some(dp) = cur["DivinePrice"].as_f64().filter(|v| v.is_finite() && *v > 0.0) {
                    divine_price = round1(dp);
                }
                if let Some(cdp) = cur["ChaosDivinePrice"]
                    .as_f64()
                    .filter(|v| v.is_finite() && *v > 0.0)
                {
                    chaos_divine = round1(cdp);
                }
            }
        }
    }

    let div_ex = if divine_price.is_finite() && divine_price > 1.0 {
        divine_price
    } else {
        300.0
    };
    let chaos_per_div = if chaos_divine.is_finite() && chaos_divine > 0.5 {
        chaos_divine
    } else {
        20.0
    };
    let ex_per_chaos = div_ex / chaos_per_div;
    let lg_esc = urlencoding::encode(&league).into_owned();

    // 3. Primary league items price table + concurrent Currencies/ByCategory + poe.ninja exchange & stash enrichment
    let items_url = format!("https://api.poe2scout.com/poe2/Leagues/{}/Items", lg_esc);
    let primary_fut = async {
        match rt
            .http_client
            .get(&items_url)
            .header("User-Agent", USER_AGENT)
            .timeout(Duration::from_secs(8))
            .send()
            .await
        {
            Ok(resp) => resp
                .json::<Vec<Value>>()
                .await
                .map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        }
    };

    let (
        primary_res,
        by_cat_recs,
        ninja_currency,
        ninja_runes,
        ninja_soul_cores,
        ninja_ritual,
        ninja_essences,
        ninja_fragments,
        ninja_idols,
        ninja_forgemarks,
        ninja_abyss,
        ninja_delirium,
        ninja_breach,
        ninja_uncut_gems,
        ninja_expedition,
        ninja_verisium,
        stash_weapons,
        stash_armours,
        stash_accessories,
        stash_flasks,
        stash_jewels,
        stash_charms,
        stash_relics,
        stash_u_tablets,
        stash_p_tablets,
    ) = tokio::join!(
        primary_fut,
        fetch_poe2scout_currencies_by_category(&rt.http_client, &lg_esc, div_ex, ex_per_chaos),
        fetch_poe_ninja_exchange(&rt.http_client, &lg_esc, "Currency", div_ex, ex_per_chaos),
        fetch_poe_ninja_exchange(&rt.http_client, &lg_esc, "Runes", div_ex, ex_per_chaos),
        fetch_poe_ninja_exchange(&rt.http_client, &lg_esc, "SoulCores", div_ex, ex_per_chaos),
        fetch_poe_ninja_exchange(&rt.http_client, &lg_esc, "Ritual", div_ex, ex_per_chaos),
        fetch_poe_ninja_exchange(&rt.http_client, &lg_esc, "Essences", div_ex, ex_per_chaos),
        fetch_poe_ninja_exchange(&rt.http_client, &lg_esc, "Fragments", div_ex, ex_per_chaos),
        fetch_poe_ninja_exchange(&rt.http_client, &lg_esc, "Idols", div_ex, ex_per_chaos),
        fetch_poe_ninja_exchange(&rt.http_client, &lg_esc, "Forgemarks", div_ex, ex_per_chaos),
        fetch_poe_ninja_exchange(&rt.http_client, &lg_esc, "Abyss", div_ex, ex_per_chaos),
        fetch_poe_ninja_exchange(&rt.http_client, &lg_esc, "Delirium", div_ex, ex_per_chaos),
        fetch_poe_ninja_exchange(&rt.http_client, &lg_esc, "Breach", div_ex, ex_per_chaos),
        fetch_poe_ninja_exchange(&rt.http_client, &lg_esc, "UncutGems", div_ex, ex_per_chaos),
        fetch_poe_ninja_exchange(&rt.http_client, &lg_esc, "Expedition", div_ex, ex_per_chaos),
        fetch_poe_ninja_exchange(&rt.http_client, &lg_esc, "Verisium", div_ex, ex_per_chaos),
        fetch_poe_ninja_stash(&rt.http_client, &lg_esc, "UniqueWeapons", div_ex, ex_per_chaos),
        fetch_poe_ninja_stash(&rt.http_client, &lg_esc, "UniqueArmours", div_ex, ex_per_chaos),
        fetch_poe_ninja_stash(&rt.http_client, &lg_esc, "UniqueAccessories", div_ex, ex_per_chaos),
        fetch_poe_ninja_stash(&rt.http_client, &lg_esc, "UniqueFlasks", div_ex, ex_per_chaos),
        fetch_poe_ninja_stash(&rt.http_client, &lg_esc, "UniqueJewels", div_ex, ex_per_chaos),
        fetch_poe_ninja_stash(&rt.http_client, &lg_esc, "UniqueCharms", div_ex, ex_per_chaos),
        fetch_poe_ninja_stash(&rt.http_client, &lg_esc, "UniqueSanctumRelics", div_ex, ex_per_chaos),
        fetch_poe_ninja_stash(&rt.http_client, &lg_esc, "UniqueTablets", div_ex, ex_per_chaos),
        fetch_poe_ninja_stash(&rt.http_client, &lg_esc, "PrecursorTablets", div_ex, ex_per_chaos),
    );

    if let Some(nx_div) = ninja_currency.core_ex_per_div {
        if !divine_price.is_finite() || divine_price <= 1.0 || primary_res.is_err() {
            divine_price = round1(nx_div);
        }
    }
    if let Some(nx_ch) = ninja_currency.core_chaos_per_div {
        if !chaos_divine.is_finite() || chaos_divine <= 0.5 || primary_res.is_err() {
            chaos_divine = round1(nx_ch);
        }
    }
    let final_div_ex = if divine_price.is_finite() && divine_price > 1.0 {
        divine_price
    } else {
        300.0
    };
    let final_chaos_per_div = if chaos_divine.is_finite() && chaos_divine > 0.5 {
        chaos_divine
    } else {
        20.0
    };
    let final_ex_per_chaos = final_div_ex / final_chaos_per_div;
    let needs_div_rescale =
        final_div_ex > 1.0 && div_ex > 1.0 && ((final_div_ex / div_ex) - 1.0).abs() > 0.005;
    let div_scale = if needs_div_rescale {
        final_div_ex / div_ex
    } else {
        1.0
    };

    let mut by_name: HashMap<String, PriceItemRecord> = HashMap::new();
    let mut by_text: HashMap<String, PriceItemRecord> = HashMap::new();
    let mut icon_catalog: HashMap<String, LensIconCatalogEntry> = HashMap::new();
    let mut primary_err = String::new();

    match primary_res {
        Ok(items) => {
            for it in &items {
                if let Some(rec) = parse_poe2scout_item(it, final_div_ex, final_ex_per_chaos, "") {
                    merge_record(&mut by_name, &mut by_text, rec, false);
                }
            }
        }
        Err(e) => {
            primary_err = e;
        }
    }

    // Merge poe2scout Currencies/ByCategory (fills missing Runes/Soul Cores/Omens/Essences/Fragments)
    for mut rec in by_cat_recs {
        if rec.current_price.is_finite() && rec.current_price > 0.0 {
            rec.chaos_price = round2(rec.current_price / final_ex_per_chaos);
            rec.divine_price = round4(rec.current_price / final_div_ex);
        }
        merge_record(&mut by_name, &mut by_text, rec, false);
    }

    // Merge poe.ninja exchange data (enriches sparklines/volume + fills gaps + populates icon catalog)
    for batch in [
        ninja_currency,
        ninja_runes,
        ninja_soul_cores,
        ninja_ritual,
        ninja_essences,
        ninja_fragments,
        ninja_idols,
        ninja_forgemarks,
        ninja_abyss,
        ninja_delirium,
        ninja_breach,
        ninja_uncut_gems,
        ninja_expedition,
        ninja_verisium,
    ] {
        let batch_used_prejoin_div = batch.core_ex_per_div.is_none();
        for ic in batch.icons {
            icon_catalog.entry(ic.key.clone()).or_insert(ic);
        }
        for mut rec in batch.records {
            if batch_used_prejoin_div
                && needs_div_rescale
                && rec.current_price.is_finite()
                && rec.current_price > 0.0
            {
                rec.current_price *= div_scale;
            }
            if rec.current_price.is_finite() && rec.current_price > 0.0 {
                rec.chaos_price = round2(rec.current_price / final_ex_per_chaos);
                rec.divine_price = round4(rec.current_price / final_div_ex);
            }
            merge_record(&mut by_name, &mut by_text, rec, true);
        }
    }

    // Merge poe.ninja stash uniques & precursor tablets (adds unique poecdn icons + floor prices)
    for (recs, icons) in [
        stash_weapons,
        stash_armours,
        stash_accessories,
        stash_flasks,
        stash_jewels,
        stash_charms,
        stash_relics,
        stash_u_tablets,
        stash_p_tablets,
    ] {
        for ic in icons {
            icon_catalog.entry(ic.key.clone()).or_insert(ic);
        }
        for mut rec in recs {
            if needs_div_rescale && rec.current_price.is_finite() && rec.current_price > 0.0 {
                rec.current_price *= div_scale;
            }
            if rec.current_price.is_finite() && rec.current_price > 0.0 {
                rec.chaos_price = round2(rec.current_price / final_ex_per_chaos);
                rec.divine_price = round4(rec.current_price / final_div_ex);
            }
            merge_record(&mut by_name, &mut by_text, rec, true);
        }
    }

    divine_price = final_div_ex;
    chaos_divine = final_chaos_per_div;

    if !by_name.is_empty() {
        if let Ok(mut cache) = rt.price_cache.write() {
            if prev_league != league {
                cache.history_lru.clear();
            } else if cache.loaded {
                // Per-item stickiness on same-league refresh: low-volume uniques/items
                // that temporarily drop out of a poe.ninja snapshot keep their last good price.
                for (k, prev_rec) in &cache.by_name {
                    by_name.entry(k.clone()).or_insert_with(|| prev_rec.clone());
                }
                for (k, prev_rec) in &cache.by_text {
                    by_text.entry(k.clone()).or_insert_with(|| prev_rec.clone());
                }
                for (k, prev_ic) in &cache.icon_catalog {
                    icon_catalog.entry(k.clone()).or_insert_with(|| prev_ic.clone());
                }
            }
            let total_items = by_name.len();
            cache.league = league;
            cache.divine_price = divine_price;
            cache.chaos_divine_price = chaos_divine;
            cache.by_name = by_name;
            cache.by_text = by_text;
            cache.icon_catalog = icon_catalog;
            cache.item_count = total_items;
            cache.loaded = true;
            cache.loaded_at = Some(Utc::now());
            cache.error.clear();
        }
    } else if let Ok(mut cache) = rt.price_cache.write() {
        cache.league = league;
        cache.error = if primary_err.is_empty() {
            "Economy price sources unavailable".to_string()
        } else {
            primary_err
        };
        cache.loaded_at = Some(Utc::now() - chrono::Duration::minutes(12));
    }
}

/// Extracts the canonical base Delirium emotion stem (`"ire"`, `"fear"`, `"isolation"`, etc.)
/// from PoE 2 1.0 Liquid / EA Distilled / bare tree-recipe names.
fn extract_emotion_base(key_lo: &str) -> Option<&'static str> {
    let mut s = key_lo.trim();
    for prefix in [
        "diluted liquid ",
        "concentrated liquid ",
        "potent liquid ",
        "distilled ",
        "liquid ",
    ] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.trim();
            break;
        }
    }
    match s {
        "ire" => Some("ire"),
        "guilt" => Some("guilt"),
        "greed" => Some("greed"),
        "paranoia" => Some("paranoia"),
        "envy" => Some("envy"),
        "disgust" => Some("disgust"),
        "despair" => Some("despair"),
        "fear" => Some("fear"),
        "suffering" => Some("suffering"),
        "isolation" => Some("isolation"),
        "melancholy" => Some("melancholy"),
        "ferocity" => Some("ferocity"),
        "contempt" => Some("contempt"),
        _ => None,
    }
}

/// Returns the canonical PoE 2 1.0 Delirium Liquid Emotion display name from any variant
/// (bare `"Isolation"`, EA `"Distilled Isolation"`, `"Liquid Isolation"`, or `"Concentrated Liquid Isolation"`).
pub fn canonical_emotion_display_name(raw: &str) -> String {
    let key = raw.trim().to_ascii_lowercase();
    match extract_emotion_base(&key) {
        Some("ire") => "Diluted Liquid Ire".to_string(),
        Some("guilt") => "Diluted Liquid Guilt".to_string(),
        Some("greed") => "Diluted Liquid Greed".to_string(),
        Some("paranoia") => "Liquid Paranoia".to_string(),
        Some("envy") => "Liquid Envy".to_string(),
        Some("disgust") => "Liquid Disgust".to_string(),
        Some("despair") => "Liquid Despair".to_string(),
        Some("fear") => "Concentrated Liquid Fear".to_string(),
        Some("suffering") => "Concentrated Liquid Suffering".to_string(),
        Some("isolation") => "Concentrated Liquid Isolation".to_string(),
        Some("melancholy") => "Potent Liquid Melancholy".to_string(),
        Some("ferocity") => "Potent Liquid Ferocity".to_string(),
        Some("contempt") => "Potent Liquid Contempt".to_string(),
        _ => raw.trim().to_string(),
    }
}

fn emotion_cache_aliases(base: &str) -> Vec<String> {
    let canonical = match base {
        "ire" => "diluted liquid ire",
        "guilt" => "diluted liquid guilt",
        "greed" => "diluted liquid greed",
        "paranoia" => "liquid paranoia",
        "envy" => "liquid envy",
        "disgust" => "liquid disgust",
        "despair" => "liquid despair",
        "fear" => "concentrated liquid fear",
        "suffering" => "concentrated liquid suffering",
        "isolation" => "concentrated liquid isolation",
        "melancholy" => "potent liquid melancholy",
        "ferocity" => "potent liquid ferocity",
        "contempt" => "potent liquid contempt",
        _ => return Vec::new(),
    };
    let mut out = vec![canonical.to_string()];
    let liq = format!("liquid {}", base);
    if liq != canonical {
        out.push(liq);
    }
    out.push(format!("distilled {}", base));
    out.push(base.to_string());
    out
}

/// Synchronous currency-to-Exalted lookup against live `PriceCache`.
/// Handles canonical core currencies (`exalted`, `divine`, `chaos`), full names,
/// PoE 2 1.0 Delirium Liquid/Distilled Emotions, and GGG Trade 2 short currency slugs.
pub fn lookup_currency_ex_sync(cache: &PriceCache, name: &str) -> Option<f64> {
    let key = name.trim().to_ascii_lowercase();
    if key.is_empty() {
        return None;
    }

    match key.as_str() {
        "exalted orb" | "exalted" | "ex" | "exa" => return Some(1.0),
        "divine orb" | "divine" | "div" => {
            return Some(if cache.divine_price.is_finite() && cache.divine_price > 1.0 {
                cache.divine_price
            } else {
                300.0
            });
        }
        "chaos orb" | "chaos" | "c" => {
            let div_px = if cache.divine_price.is_finite() && cache.divine_price > 1.0 {
                cache.divine_price
            } else {
                300.0
            };
            let val = if cache.chaos_divine_price.is_finite() && cache.chaos_divine_price > 0.5 {
                div_px / cache.chaos_divine_price
            } else {
                div_px / 20.0
            };
            return Some(val);
        }
        _ => {}
    }

    if let Some(rec) = cache.by_name.get(&key).or_else(|| cache.by_text.get(&key)) {
        if rec.current_price.is_finite() && rec.current_price > 0.0 {
            return Some(rec.current_price);
        }
    }

    // PoE 2 1.0 Delirium Liquid / EA Distilled / bare tree-recipe emotion alias resolution
    if let Some(base) = extract_emotion_base(&key) {
        for cand in emotion_cache_aliases(base) {
            if let Some(rec) = cache.by_name.get(&cand).or_else(|| cache.by_text.get(&cand)) {
                if rec.current_price.is_finite() && rec.current_price > 0.0 {
                    return Some(rec.current_price);
                }
            }
        }
    }

    // Trade 2 API short currency slugs -> full PoE 2 item display name
    let alias: Option<&str> = match key.as_str() {
        "mirror" => Some("mirror of kalandra"),
        "alchemy" | "alch" => Some("orb of alchemy"),
        "regal" => Some("regal orb"),
        "vaal" => Some("vaal orb"),
        "annul" => Some("orb of annulment"),
        "aug" | "augmentation" => Some("orb of augmentation"),
        "transmute" | "transmutation" => Some("orb of transmutation"),
        "chance" => Some("orb of chance"),
        "artificer" => Some("artificer's orb"),
        "gcp" | "gemcutter" => Some("gemcutter's prism"),
        "fracturing" => Some("fracturing orb"),
        "greater-exalted" => Some("greater exalted orb"),
        "perfect-exalted" => Some("perfect exalted orb"),
        "greater-chaos" => Some("greater chaos orb"),
        "perfect-chaos" => Some("perfect chaos orb"),
        "greater-regal" => Some("greater regal orb"),
        "perfect-regal" => Some("perfect regal orb"),
        "greater-transmutation" => Some("greater orb of transmutation"),
        "perfect-transmutation" => Some("perfect orb of transmutation"),
        "greater-augmentation" => Some("greater orb of augmentation"),
        "perfect-augmentation" => Some("perfect orb of augmentation"),
        "architect" => Some("architect's orb"),
        "hinekora" => Some("hinekora's lock"),
        _ => None,
    };

    if let Some(canonical) = alias {
        if let Some(rec) = cache
            .by_name
            .get(canonical)
            .or_else(|| cache.by_text.get(canonical))
        {
            if rec.current_price.is_finite() && rec.current_price > 0.0 {
                return Some(rec.current_price);
            }
        }
    }

    None
}

pub fn build_trade2_url(
    league: &str,
    name: &str,
    base_type: &str,
    rarity: &str,
    item_class: &str,
) -> String {
    let lg_esc = urlencoding::encode(league);
    let mut query = serde_json::Map::new();
    query.insert("status".to_string(), json!({ "option": "securable" }));

    let rar_low = rarity.to_lowercase();
    let cls_low = item_class.to_lowercase();
    let name_low = name.to_lowercase();
    let is_bulk = rar_low == "currency"
        || [
            "currency",
            "rune",
            "omen",
            "soul core",
            "tablet",
            "waystone",
            "fragment",
            "socketable",
            "augment",
            "idol",
            "distilled",
            "liquid",
            "essence",
            "catalyst",
            "incubator",
            "wombgift",
            "relic",
            "logbook",
            "inscribed",
            "barya",
            "pinnacle",
            "bloodvial",
            "forgemark",
        ]
        .iter()
        .any(|k| cls_low.contains(k))
        || name_low.starts_with("bloodvial of ")
        || (name_low.contains("thesis") && !name_low.contains("synthesis"))
        || name_low.contains("infuser")
        || name_low.contains("destabiliser")
        || name_low.contains("destabilizer")
        || name_low.contains("crystallised corruption")
        || name_low.contains("crystallized corruption")
        || name_low.contains("vaal siphoner")
        || name_low.contains("orb of extraction")
        || name_low.contains("orb of sacrifice");

    if rar_low == "unique" && !name.is_empty() {
        query.insert("name".to_string(), json!(name));
        if !base_type.is_empty() {
            query.insert("type".to_string(), json!(base_type));
        }
    } else if is_bulk {
        if !name.is_empty() {
            query.insert("type".to_string(), json!(name));
        }
    } else {
        if !base_type.is_empty() {
            query.insert("type".to_string(), json!(base_type));
        } else if !name.is_empty() {
            query.insert("term".to_string(), json!(name));
        }
        if matches!(rar_low.as_str(), "rare" | "magic" | "normal") {
            query.insert(
                "filters".to_string(),
                json!({
                    "type_filters": { "filters": { "rarity": { "option": rar_low } } }
                }),
            );
        }
    }

    let q_obj = json!({
        "query": Value::Object(query),
        "sort": { "price": "asc" }
    });
    let q_json = q_obj.to_string();
    let q_enc = urlencoding::encode(&q_json);
    format!(
        "https://www.pathofexile.com/trade2/search/poe2/{}?q={}",
        lg_esc, q_enc
    )
}

async fn fetch_lazy_item_history(
    rt: &AppRuntime,
    league: &str,
    item_id: u64,
) -> (Vec<f64>, Option<f64>) {
    // 1. Check 30-min bounded LRU cache
    if let Ok(cache) = rt.price_cache.read() {
        if let Some((cached_at, spark, pct)) = cache.history_lru.get(&item_id) {
            if (Utc::now() - *cached_at).num_minutes() < HISTORY_LRU_TTL_MINUTES {
                return (spark.clone(), *pct);
            }
        }
    }

    // 2. Best-effort fetch from poe2scout item history endpoint (4s timeout)
    let lg_esc = urlencoding::encode(league);
    let url = format!(
        "https://api.poe2scout.com/poe2/Leagues/{}/Items/{}/History",
        lg_esc, item_id
    );
    let (spark, pct) = match rt
        .http_client
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .timeout(Duration::from_secs(4))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => match resp.json::<Value>().await {
            Ok(val) => parse_price_logs(&val),
            Err(_) => (Vec::new(), None),
        },
        _ => (Vec::new(), None),
    };

    // 3. Insert into history_lru (evict oldest if >= 128 entries)
    if let Ok(mut cache) = rt.price_cache.write() {
        if cache.history_lru.len() >= HISTORY_LRU_MAX_ENTRIES
            && !cache.history_lru.contains_key(&item_id)
        {
            if let Some(oldest_key) = cache
                .history_lru
                .iter()
                .min_by_key(|(_, (ts, _, _))| *ts)
                .map(|(k, _)| *k)
            {
                cache.history_lru.remove(&oldest_key);
            }
        }
        cache
            .history_lru
            .insert(item_id, (Utc::now(), spark.clone(), pct));
    }

    (spark, pct)
}

pub async fn lookup_item_price_with_stack(
    rt: &AppRuntime,
    name: &str,
    base_type: &str,
    rarity: &str,
    item_class: &str,
    stack: u32,
) -> Value {
    ensure_price_cache(rt, false).await;

    let stack_qty = stack.max(1);
    let n_key = name.trim().to_lowercase();
    let b_key = base_type.trim().to_lowercase();
    let combo = if !n_key.is_empty() && !b_key.is_empty() {
        format!("{} {}", n_key, b_key)
    } else {
        String::new()
    };
    let is_generic_rarity = matches!(
        rarity.to_lowercase().as_str(),
        "rare" | "magic" | "normal"
    );
    let is_currency_like = rarity.eq_ignore_ascii_case("currency")
        || item_class.to_ascii_lowercase().contains("currency");

    let (league, divine_price, chaos_divine_price, cache_err, found_rec) = {
        let cache = match rt.price_cache.read() {
            Ok(g) => g,
            Err(_) => return json!({ "found": false, "label": "Error" }),
        };

        let mut matched: Option<PriceItemRecord> = if cache.loaded {
            if !combo.is_empty() && cache.by_text.contains_key(&combo) {
                cache.by_text.get(&combo).cloned()
            } else if !n_key.is_empty() && cache.by_name.contains_key(&n_key) {
                cache.by_name.get(&n_key).cloned()
            } else if !n_key.is_empty() && cache.by_text.contains_key(&n_key) {
                cache.by_text.get(&n_key).cloned()
            } else if !b_key.is_empty() && !is_generic_rarity && cache.by_text.contains_key(&b_key)
            {
                cache.by_text.get(&b_key).cloned()
            } else {
                extract_emotion_base(&n_key)
                    .or_else(|| extract_emotion_base(&b_key))
                    .and_then(|base| {
                        emotion_cache_aliases(base).into_iter().find_map(|cand| {
                            cache
                                .by_name
                                .get(&cand)
                                .or_else(|| cache.by_text.get(&cand))
                                .cloned()
                        })
                    })
            }
        } else {
            None
        };

        // Synthesize core currency record when upstream omits self-denominated Exalted/Divine/Chaos
        if matched.is_none() && is_currency_like {
            let core_key = if !n_key.is_empty() { &n_key } else { &b_key };
            if matches!(
                core_key.as_str(),
                "exalted orb" | "divine orb" | "chaos orb"
            ) {
                if let Some(ex_val) = lookup_currency_ex_sync(&cache, core_key) {
                    let div_rate = if cache.divine_price.is_finite() && cache.divine_price > 1.0 {
                        cache.divine_price
                    } else {
                        300.0
                    };
                    let cpd = if cache.chaos_divine_price > 0.5 {
                        cache.chaos_divine_price
                    } else {
                        20.0
                    };
                    let epc = div_rate / cpd;
                    let canonical_name = match core_key.as_str() {
                        "exalted orb" => "Exalted Orb",
                        "divine orb" => "Divine Orb",
                        _ => "Chaos Orb",
                    };
                    matched = Some(PriceItemRecord {
                        name: canonical_name.to_string(),
                        text: canonical_name.to_string(),
                        current_price: ex_val,
                        category_api_id: "currency".to_string(),
                        icon_url: String::new(),
                        item_id: None,
                        chaos_price: round2(ex_val / epc),
                        divine_price: round4(ex_val / div_rate),
                        sparkline_7d: Vec::new(),
                        change_7d_pct: None,
                        volume: None,
                        source: "poe2scout".to_string(),
                    });
                }
            }
        }

        (
            cache.league.clone(),
            cache.divine_price,
            cache.chaos_divine_price,
            cache.error.clone(),
            matched,
        )
    };

    let trade_url = build_trade2_url(&league, name, base_type, rarity, item_class);
    let div_rate = if divine_price.is_finite() && divine_price > 1.0 {
        divine_price
    } else {
        300.0
    };
    let chaos_per_div = if chaos_divine_price.is_finite() && chaos_divine_price > 0.5 {
        chaos_divine_price
    } else {
        20.0
    };
    let ex_per_chaos = div_rate / chaos_per_div;

    if let Some(mut rec) = found_rec {
        if rec.sparkline_7d.is_empty() {
            if let Some(item_id) = rec.item_id {
                let (spark, pct) = fetch_lazy_item_history(rt, &league, item_id).await;
                if !spark.is_empty() {
                    rec.sparkline_7d = spark;
                }
                if rec.change_7d_pct.is_none() && pct.is_some() {
                    rec.change_7d_pct = pct;
                }
            }
        }

        let unit_ex = round_unit_ex(rec.current_price);
        let div_v6 = round2(rec.current_price / div_rate);
        let unit_div = round3(rec.current_price / div_rate);
        let unit_chaos = round2(rec.current_price / ex_per_chaos);
        let stack_ex = round2(rec.current_price * stack_qty as f64);
        let stack_div = round2((rec.current_price * stack_qty as f64) / div_rate);

        let label = if div_v6 >= 1.0 {
            format!("{} Div (~{} Ex)", div_v6, unit_ex)
        } else {
            format!("{} Ex", unit_ex)
        };
        let matched_name = if !rec.text.is_empty() {
            &rec.text
        } else {
            &rec.name
        };

        return json!({
            "found": true,
            "league": league,
            "divinePrice": round1(div_rate),
            "chaosPerDiv": chaos_per_div,
            "exalted": unit_ex,
            "divine": div_v6,
            "unitEx": unit_ex,
            "unitDiv": unit_div,
            "unitChaos": unit_chaos,
            "stackQty": stack_qty,
            "stackEx": stack_ex,
            "stackDiv": stack_div,
            "change7dPct": rec.change_7d_pct,
            "sparkline7d": rec.sparkline_7d,
            "volume": rec.volume,
            "source": rec.source,
            "label": label,
            "matchedName": matched_name,
            "category": rec.category_api_id,
            "iconUrl": rec.icon_url,
            "tradeUrl": trade_url
        });
    }

    json!({
        "found": false,
        "league": league,
        "divinePrice": round1(div_rate),
        "chaosPerDiv": chaos_per_div,
        "stackQty": stack_qty,
        "label": if rarity.eq_ignore_ascii_case("rare") { "Rare (Check Trade)" } else { "Unlisted" },
        "tradeUrl": trade_url,
        "error": cache_err
    })
}

pub async fn lookup_item_price(
    rt: &AppRuntime,
    name: &str,
    base_type: &str,
    rarity: &str,
    item_class: &str,
) -> Value {
    lookup_item_price_with_stack(rt, name, base_type, rarity, item_class, 1).await
}

fn normalize_economy_category_filter(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "currency" | "currencies" | "forgemark" | "forgemarks" | "abyss" | "incursion"
        | "vaal" | "uncut_gems" | "uncutgems" => "currency",
        "rune" | "runes" | "idol" | "idols" => "runes",
        "soul_core" | "soul_cores" | "soulcore" | "soulcores" | "soul cores" | "thesis"
        | "theses" => "soul_cores",
        "omen" | "omens" | "ritual" => "omens",
        "essence" | "essences" => "essences",
        "fragment" | "fragments" | "breach" | "delirium" => "fragments",
        "lineage" | "lineage_gems" | "lineagesupportgems" | "lineage_supports" => "lineage_gems",
        _ => "all",
    }
}

pub(crate) fn classify_exchange_category(rec: &PriceItemRecord) -> Option<&'static str> {
    let cat = rec.category_api_id.trim().to_ascii_lowercase();
    let name = rec.name.trim().to_ascii_lowercase();
    let text = rec.text.trim().to_ascii_lowercase();

    let is_thesis = (name.contains("thesis") || text.contains("thesis"))
        && !name.contains("synthesis")
        && !text.contains("synthesis");

    if cat.contains("soul")
        || name.contains("soul core")
        || text.contains("soul core")
        || is_thesis
    {
        return Some("soul_cores");
    }
    if cat == "lineagesupportgems"
        || cat == "lineage_gems"
        || cat == "lineage"
        || cat.contains("lineage")
    {
        return Some("lineage_gems");
    }
    if cat.contains("rune")
        || cat == "idol"
        || cat == "idols"
        || name.ends_with(" rune")
        || name.contains("greater rune")
        || name.contains("lesser rune")
        || name.ends_with(" idol")
        || name.starts_with("idol of ")
    {
        return Some("runes");
    }
    if cat.contains("omen")
        || cat == "ritual"
        || name.starts_with("omen of ")
        || name.ends_with(" saga")
    {
        return Some("omens");
    }
    if cat.contains("essence") || name.contains("essence of ") || name.ends_with(" essence") {
        return Some("essences");
    }
    if cat.contains("fragment")
        || cat.contains("breach")
        || cat.contains("splinter")
        || cat.contains("ultimatum")
        || name.contains("breachstone")
        || name.contains("simulacrum")
        || name.contains("splinter")
        || name.contains("crisis fragment")
        || name.contains("audience with the king")
    {
        return Some("fragments");
    }
    if cat == "currency"
        || cat == "currencies"
        || cat == "catalyst"
        || cat == "catalysts"
        || cat == "delirium"
        || cat == "abyss"
        || cat == "forgemarks"
        || cat == "forgemark"
        || cat == "incursion"
        || cat == "vaal"
        || cat.starts_with("incursion")
        || cat == "uncut_gems"
        || cat == "uncutgems"
        || cat.contains("emotion")
        || name.contains(" orb")
        || name.starts_with("orb of ")
        || name == "mirror of kalandra"
        || name.contains("distilled ")
        || name.contains("liquid ")
        || name.contains("catalyst")
        || name.contains("prism")
        || name.contains("bauble")
        || name.contains("whetstone")
        || name.contains("armourer's scrap")
        || name.contains("arcanist's etcher")
        || name.starts_with("bloodvial of ")
        || name.starts_with("sanguar ")
        || name.ends_with(" flux")
        || name.ends_with(" alloy")
        || name.contains("verisium")
        || name.contains("infuser")
        || name.contains("destabiliser")
        || name.contains("destabilizer")
        || name.contains("crystallised corruption")
        || name.contains("crystallized corruption")
        || name.contains("orb of extraction")
        || name.contains("vaal siphoner")
        || name.contains("orb of sacrifice")
        || text.contains("infuser")
        || text.contains("destabiliser")
        || text.contains("crystallised corruption")
        || text.contains("orb of extraction")
        || text.contains("vaal siphoner")
        || text.contains("orb of sacrifice")
    {
        return Some("currency");
    }

    None
}

fn economy_priority_rank(name_lo: &str) -> usize {
    const STAPLES: &[&str] = &[
        "mirror of kalandra",
        "divine orb",
        "perfect jeweller's orb",
        "greater jeweller's orb",
        "fracturing orb",
        "orb of annulment",
        "orb of chance",
        "chaos orb",
        "exalted orb",
        "perfect exalted orb",
        "greater exalted orb",
        "vaal orb",
        "regal orb",
        "orb of alchemy",
        "artificer's orb",
        "gemcutter's prism",
        "omen of whittling",
        "omen of sinistral erasure",
        "omen of dextral erasure",
        "omen of sinistral annulment",
        "omen of dextral annulment",
        "omen of corruption",
        "soul core of azcapa",
        "soul core of citaqualotl",
        "soul core of zalatl",
        "soul core of jiquani",
        "soul core of ticaba",
        "iron rune",
        "storm rune",
        "glacial rune",
        "desert rune",
        "vision rune",
    ];
    STAPLES
        .iter()
        .position(|s| *s == name_lo)
        .unwrap_or(usize::MAX)
}

#[allow(dead_code)]
pub async fn get_economy_rates(rt: &AppRuntime, category: &str) -> Value {
    get_economy_rates_with_force(rt, category, false).await
}

pub async fn get_economy_rates_with_force(
    rt: &AppRuntime,
    category: &str,
    force: bool,
) -> Value {
    ensure_price_cache(rt, force).await;
    let req_cat = normalize_economy_category_filter(category);
    let active_league = rt.active_league();

    let (league, divine_price, chaos_divine_price, updated_at, item_count, stale, cache_error, records) = {
        let cache = match rt.price_cache.read() {
            Ok(g) => g,
            Err(_) => {
                return json!({
                    "ok": false,
                    "stale": true,
                    "error": "Price cache unavailable",
                    "league": "",
                    "divinePrice": 300.0,
                    "chaosPerDiv": 20.0,
                    "updatedAt": Value::Null,
                    "itemCount": 0,
                    "category": req_cat,
                    "items": []
                });
            }
        };

        let mut list: Vec<PriceItemRecord> = cache.by_name.values().cloned().collect();
        let seen_names: HashSet<String> = list
            .iter()
            .map(|r| r.name.trim().to_ascii_lowercase())
            .collect();

        let div_rate = if cache.divine_price.is_finite() && cache.divine_price > 1.0 {
            cache.divine_price
        } else {
            300.0
        };
        let cpd = if cache.chaos_divine_price.is_finite() && cache.chaos_divine_price > 0.5 {
            cache.chaos_divine_price
        } else {
            20.0
        };
        let epc = div_rate / cpd;

        // Ensure flagship reference currencies always appear in `currency` / `all`
        for (cname, price_ex) in [
            ("Divine Orb", div_rate),
            ("Chaos Orb", epc),
            ("Exalted Orb", 1.0),
        ] {
            if !seen_names.contains(&cname.to_ascii_lowercase()) {
                list.push(PriceItemRecord {
                    name: cname.to_string(),
                    text: cname.to_string(),
                    current_price: price_ex,
                    category_api_id: "currency".to_string(),
                    icon_url: String::new(),
                    item_id: None,
                    chaos_price: round2(price_ex / epc),
                    divine_price: round4(price_ex / div_rate),
                    sparkline_7d: Vec::new(),
                    change_7d_pct: None,
                    volume: None,
                    source: "poe2scout".to_string(),
                });
            }
        }

        (
            cache.league.clone(),
            cache.divine_price,
            cache.chaos_divine_price,
            cache.loaded_at.map(|dt| dt.to_rfc3339()),
            cache.item_count,
            !cache.loaded,
            cache.error.clone(),
            list,
        )
    };

    let div_rate = if divine_price.is_finite() && divine_price > 1.0 {
        divine_price
    } else {
        300.0
    };
    let chaos_per_div = if chaos_divine_price.is_finite() && chaos_divine_price > 0.5 {
        chaos_divine_price
    } else {
        20.0
    };
    let ex_per_chaos = div_rate / chaos_per_div;

    let mut filtered: Vec<(&'static str, usize, PriceItemRecord)> = Vec::new();
    let mut dedup: HashSet<String> = HashSet::new();

    for rec in records {
        if !rec.current_price.is_finite() || rec.current_price <= 0.0 {
            continue;
        }
        let Some(exch_cat) = classify_exchange_category(&rec) else {
            continue;
        };
        if req_cat != "all" && exch_cat != req_cat {
            continue;
        }
        let key = rec.name.trim().to_ascii_lowercase();
        if key.is_empty() || !dedup.insert(key.clone()) {
            continue;
        }
        let rank = economy_priority_rank(&key);
        filtered.push((exch_cat, rank, rec));
    }

    filtered.sort_by(|a, b| {
        a.1.cmp(&b.1)
            .then_with(|| {
                b.2.current_price
                    .partial_cmp(&a.2.current_price)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| b.2.volume.unwrap_or(0).cmp(&a.2.volume.unwrap_or(0)))
            .then_with(|| a.2.name.cmp(&b.2.name))
    });
    filtered.truncate(36);

    let items: Vec<Value> = filtered
        .into_iter()
        .map(|(cat, _, rec)| {
            let unit_ex = round_unit_ex(rec.current_price);
            let unit_div = round3(rec.current_price / div_rate);
            let unit_chaos = round2(rec.current_price / ex_per_chaos);
            let display_text = if !rec.text.is_empty() {
                rec.text
            } else {
                rec.name.clone()
            };
            json!({
                "name": rec.name,
                "text": display_text,
                "category": cat,
                "unitEx": unit_ex,
                "unitDiv": unit_div,
                "unitChaos": unit_chaos,
                "change7dPct": rec.change_7d_pct,
                "sparkline7d": rec.sparkline_7d,
                "volume": rec.volume,
                "source": rec.source,
                "iconUrl": rec.icon_url,
            })
        })
        .collect();

    json!({
        "ok": true,
        "stale": stale,
        "error": cache_error,
        "league": if !league.is_empty() { league } else { active_league },
        "divinePrice": round1(div_rate),
        "chaosPerDiv": chaos_per_div,
        "updatedAt": updated_at,
        "itemCount": item_count,
        "category": req_cat,
        "items": items
    })
}

/// Human-friendly PoE 2 price formatting (Divine >= 1 Div, Chaos >= 1 Chaos, else Exalted).
pub fn format_human_price(ex_price: f64, div_rate: f64, chaos_per_div: f64) -> String {
    if !ex_price.is_finite() || ex_price <= 0.0 {
        return "?".to_string();
    }
    let div_r = if div_rate.is_finite() && div_rate > 1.0 { div_rate } else { 300.0 };
    let cpd = if chaos_per_div.is_finite() && chaos_per_div > 0.5 { chaos_per_div } else { 20.0 };
    let div = ex_price / div_r;
    if div >= 1.0 {
        if div >= 100.0 {
            return format!("{:.0} Div", div);
        }
        let s = format!("{:.2}", div);
        let trimmed = s.trim_end_matches('0').trim_end_matches('.');
        return format!("{} Div", trimmed);
    }
    let chaos = div * cpd;
    if chaos >= 1.0 {
        if chaos >= 10.0 {
            return format!("{:.0} Chaos", chaos);
        }
        return format!("{:.1} Chaos", chaos);
    }
    if ex_price >= 10.0 {
        format!("{:.0} Ex", ex_price)
    } else if ex_price >= 0.95 {
        format!("{:.1} Ex", ex_price)
    } else if ex_price >= 0.01 {
        format!("{:.2} Ex", ex_price)
    } else {
        "<0.01 Ex".to_string()
    }
}

/// Total-worth human formatting: sub-Divine Chaos totals also show Exalted equivalent (`12 Chaos · 180 Ex`).
pub fn format_total_human_price(ex_price: f64, div_rate: f64, chaos_per_div: f64) -> String {
    let base = format_human_price(ex_price, div_rate, chaos_per_div);
    if !ex_price.is_finite() || ex_price <= 0.0 {
        return base;
    }
    let div_r = if div_rate.is_finite() && div_rate > 1.0 { div_rate } else { 300.0 };
    let cpd = if chaos_per_div.is_finite() && chaos_per_div > 0.5 { chaos_per_div } else { 20.0 };
    let div = ex_price / div_r;
    if div >= 1.0 {
        return base;
    }
    let chaos = div * cpd;
    if chaos >= 1.0 && ex_price >= 10.0 {
        format!("{} · {:.0} Ex", base, ex_price)
    } else {
        base
    }
}

fn classify_mechanic_bucket(rec: &PriceItemRecord, ninja_cat_hint: Option<&str>, is_unique_hint: bool) -> &'static str {
    let hint = ninja_cat_hint.unwrap_or("").to_ascii_lowercase();
    let cat = rec.category_api_id.trim().to_ascii_lowercase();
    let name = rec.name.trim().to_ascii_lowercase();

    if is_unique_hint || cat == "unique" || hint.starts_with("unique") {
        if hint == "uniquetablets" || name.contains("tablet") {
            return "tablets";
        }
        return "uniques";
    }
    if hint == "precursortablets" || cat == "tablets" || name.contains("precursor tablet") || name.ends_with(" tablet") {
        return "tablets";
    }
    if hint == "ritual" || cat == "omens" || cat == "ritual" || name.starts_with("omen of ") || name.ends_with(" saga") || name.contains("audience with the king") {
        return "ritual";
    }
    if hint == "expedition" || hint == "verisium" || cat == "expedition" || cat == "verisium"
        || name.contains("verisium") || name.ends_with(" alloy") || name.ends_with(" flux")
        || name.contains("expedition logbook") || name.contains("coinage") || name.contains("artifact")
        || name.contains("starlit ore") || name.contains("crest of")
    {
        return "expedition";
    }
    if hint == "abyss" || cat == "abyss" || name.contains("desecrat") || name.contains("rib") || name.contains("jawbone") || name.contains("collarbone") || name.contains("preserved ") || name.contains("ancient collarbone") || name.contains("gnawed ") || name.contains("abyssal ") {
        return "abyss";
    }
    if hint == "breach" || cat == "breach" || name.contains("catalyst") || name.contains("breach splinter") || name.contains("breachstone") {
        return "breach";
    }
    if hint == "delirium" || cat == "delirium" || name.contains("liquid ") || name.contains("distilled ") || name.contains("simulacrum") {
        return "delirium";
    }
    if hint == "forgemarks" || hint == "idols" || cat == "forgemarks" || cat == "idols"
        || name.starts_with("bloodvial of ") || name.starts_with("sanguar ") || name.contains("bloodstone")
        || name.ends_with(" idol") || name.starts_with("idol of ")
    {
        return "forgemarks";
    }
    if cat == "incursion" || cat == "vaal" || cat == "lineagesupportgems"
        || name.contains("infuser") || name.contains("destabiliser") || name.contains("destabilizer")
        || name.contains("crystallised corruption") || name.contains("crystallized corruption")
        || name.contains("orb of extraction") || name.contains("vaal siphoner") || name.contains("orb of sacrifice")
        || (name.contains("thesis") && !name.contains("synthesis"))
    {
        return "temple";
    }
    if hint == "essences" || cat == "essences" || name.contains("essence of ") || name.ends_with(" essence") {
        return "essences";
    }
    if hint == "runes" || hint == "soulcores" || cat == "runes" || cat == "soul_cores" || name.ends_with(" rune") || name.contains("soul core") {
        return "runes";
    }
    "currency"
}

/// Builds the full Currency Exchange Helper & 12-Mechanic Value Cheat-Sheet payload from `PriceCache`.
pub fn build_economy_cheatsheet(cache: &PriceCache, active_league: &str) -> Value {
    let league = if !cache.league.trim().is_empty() {
        cache.league.clone()
    } else {
        active_league.to_string()
    };
    let div_rate = if cache.divine_price.is_finite() && cache.divine_price > 1.0 {
        cache.divine_price
    } else {
        300.0
    };
    let chaos_per_div = if cache.chaos_divine_price.is_finite() && cache.chaos_divine_price > 0.5 {
        cache.chaos_divine_price
    } else {
        20.0
    };
    let ex_per_chaos = div_rate / chaos_per_div;

    // Index icon_catalog hints by lowercase item name
    let mut meta_by_name: HashMap<String, (&str, &str, &str, bool)> = HashMap::new();
    for ic in cache.icon_catalog.values() {
        let nk = ic.name.trim().to_ascii_lowercase();
        meta_by_name
            .entry(nk)
            .or_insert((&ic.category, &ic.base_type, &ic.icon_url, ic.is_unique));
    }

    let mut records: Vec<PriceItemRecord> = cache.by_name.values().cloned().collect();
    let seen_names: HashSet<String> = records.iter().map(|r| r.name.trim().to_ascii_lowercase()).collect();
    for (cname, price_ex) in [
        ("Divine Orb", div_rate),
        ("Chaos Orb", ex_per_chaos),
        ("Exalted Orb", 1.0),
    ] {
        let nk = cname.to_ascii_lowercase();
        if !seen_names.contains(&nk) {
            let ic_url = meta_by_name.get(&nk).map(|m| m.2.to_string()).unwrap_or_default();
            records.push(PriceItemRecord {
                name: cname.to_string(),
                text: cname.to_string(),
                current_price: price_ex,
                category_api_id: "currency".to_string(),
                icon_url: ic_url,
                item_id: None,
                chaos_price: round2(price_ex / ex_per_chaos),
                divine_price: round4(price_ex / div_rate),
                sparkline_7d: Vec::new(),
                change_7d_pct: None,
                volume: None,
                source: "poe2scout".to_string(),
            });
        }
    }

    let bucket_defs: &[(&str, &str, &str)] = &[
        ("currency", "Currency", "Core orbs, jewellers, fracturing & mirrors"),
        ("ritual", "Ritual Omens", "Omens, Sagas & Audience with the King"),
        ("expedition", "Expedition", "Verisium, Alloys, Flux, Crests & Logbooks"),
        ("abyss", "Abyss", "Desecration Bones & Abyssal crafting mats"),
        ("breach", "Breach", "Catalysts, Breach Splinters & Breachstones"),
        ("delirium", "Delirium", "PoE 2 1.0 Liquid Emotions & Simulacrum"),
        ("forgemarks", "Forgemarks & Idols", "1.0.1 Bloodvials, Sanguar oils & Idols"),
        ("runes", "Runes & Cores", "Socketable Runes & Soul Cores"),
        ("essences", "Essences", "Normal, Greater, Perfect & Sanguar Essences"),
        ("tablets", "Tablets", "Precursor & Unique Atlas Tablets"),
        ("temple", "Vaal Temple", "Infusers, Destabilisers, Theses & Lineage"),
        ("uniques", "Top Uniques", "Highest-value Uniques (floor variant)"),
    ];

    let mut buckets: HashMap<&'static str, Vec<Value>> = HashMap::new();
    for (id, _, _) in bucket_defs {
        buckets.insert(*id, Vec::new());
    }

    let mut dedup: HashSet<String> = HashSet::new();
    let mut liquid_candidates: Vec<(f64, u64, Value)> = Vec::new();
    let mut unit_price_map: HashMap<String, (String, f64, String, Option<f64>)> = HashMap::new();

    for rec in records {
        if !rec.current_price.is_finite() || rec.current_price <= 0.0 {
            continue;
        }
        let nk = rec.name.trim().to_ascii_lowercase();
        if nk.is_empty() || !dedup.insert(nk.clone()) {
            continue;
        }
        let hint = meta_by_name.get(&nk);
        let ninja_cat = hint.map(|h| h.0);
        let base_type = hint.map(|h| h.1).unwrap_or("");
        let icon_url = if !rec.icon_url.is_empty() {
            rec.icon_url.clone()
        } else {
            hint.map(|h| h.2.to_string()).unwrap_or_default()
        };
        let is_unique = hint.map(|h| h.3).unwrap_or(false)
            || rec.category_api_id.eq_ignore_ascii_case("unique");

        let bucket = classify_mechanic_bucket(&rec, ninja_cat, is_unique);
        let unit_ex = round_unit_ex(rec.current_price);
        let unit_div = round4(rec.current_price / div_rate);
        let unit_chaos = round2(rec.current_price / ex_per_chaos);
        let price_label = format_human_price(rec.current_price, div_rate, chaos_per_div);
        let rarity = if is_unique { "Unique" } else { "Currency" };
        let trade_url = build_trade2_url(&league, &rec.name, base_type, rarity, bucket);

        let row = json!({
            "name": rec.name,
            "baseType": base_type,
            "category": bucket,
            "isUnique": is_unique,
            "unitEx": unit_ex,
            "unitChaos": unit_chaos,
            "unitDiv": unit_div,
            "priceLabel": price_label,
            "change7dPct": rec.change_7d_pct,
            "sparkline7d": rec.sparkline_7d,
            "volume": rec.volume,
            "source": rec.source,
            "iconUrl": icon_url,
            "tradeUrl": trade_url,
        });

        unit_price_map.insert(
            nk.clone(),
            (rec.name.clone(), rec.current_price, icon_url.clone(), rec.change_7d_pct),
        );

        if !is_unique && rec.current_price >= ex_per_chaos * 0.5 && rec.volume.unwrap_or(0) >= 15 {
            liquid_candidates.push((rec.current_price, rec.volume.unwrap_or(0), row.clone()));
        }

        if let Some(vec) = buckets.get_mut(bucket) {
            vec.push(row);
        }
    }

    // Sort every bucket by unitEx DESC (preserving staple priority for currency)
    let mechanics: Vec<Value> = bucket_defs
        .iter()
        .map(|(id, label, subtitle)| {
            let mut items = buckets.remove(*id).unwrap_or_default();
            items.sort_by(|a, b| {
                if *id == "currency" {
                    let ra = economy_priority_rank(&a["name"].as_str().unwrap_or("").to_ascii_lowercase());
                    let rb = economy_priority_rank(&b["name"].as_str().unwrap_or("").to_ascii_lowercase());
                    if ra != rb {
                        return ra.cmp(&rb);
                    }
                }
                let pa = a["unitEx"].as_f64().unwrap_or(0.0);
                let pb = b["unitEx"].as_f64().unwrap_or(0.0);
                pb.partial_cmp(&pa).unwrap_or(std::cmp::Ordering::Equal)
            });
            let total_count = items.len();
            items.truncate(40);
            json!({
                "id": id,
                "label": label,
                "subtitle": subtitle,
                "count": total_count,
                "items": items,
            })
        })
        .collect();

    // What 1 Divine Orb buys across core currencies
    let buy_targets = [
        "chaos orb",
        "exalted orb",
        "orb of annulment",
        "vaal orb",
        "orb of chance",
        "regal orb",
        "orb of alchemy",
        "gemcutter's prism",
        "artificer's orb",
        "greater exalted orb",
        "greater jeweller's orb",
        "perfect jeweller's orb",
    ];
    let mut what_one_div_buys: Vec<Value> = Vec::new();
    for key in buy_targets {
        if let Some((name, ex_px, icon_url, chg)) = unit_price_map.get(key) {
            if *ex_px > 0.0 {
                let per_div = div_rate / *ex_px;
                let units_str = if per_div >= 100.0 {
                    format!("{:.0}", per_div)
                } else if per_div >= 10.0 {
                    format!("{:.1}", per_div)
                } else {
                    format!("{:.2}", per_div)
                };
                what_one_div_buys.push(json!({
                    "name": name,
                    "unitsPerDiv": round2(per_div),
                    "unitsLabel": units_str,
                    "unitEx": round_unit_ex(*ex_px),
                    "priceLabel": format_human_price(*ex_px, div_rate, chaos_per_div),
                    "change7dPct": chg,
                    "iconUrl": icon_url,
                }));
            }
        }
    }

    liquid_candidates.sort_by(|a, b| {
        let sa = a.0 * (a.1 as f64).ln().max(1.0);
        let sb = b.0 * (b.1 as f64).ln().max(1.0);
        sb.partial_cmp(&sa).unwrap_or(std::cmp::Ordering::Equal)
    });
    let top_liquidations: Vec<Value> = liquid_candidates
        .into_iter()
        .take(12)
        .map(|(_, _, v)| v)
        .collect();

    json!({
        "ok": true,
        "stale": !cache.loaded,
        "error": cache.error,
        "league": league,
        "updatedAt": cache.loaded_at.map(|dt| dt.to_rfc3339()),
        "itemCount": cache.item_count,
        "iconCatalogCount": cache.icon_catalog.len(),
        "divinePrice": round1(div_rate),
        "chaosPerDiv": round1(chaos_per_div),
        "exPerChaos": round2(ex_per_chaos),
        "exchangeHelper": {
            "whatOneDivBuys": what_one_div_buys,
            "topLiquidations": top_liquidations,
            "quickConversions": [
                { "label": "1 Div", "div": 1.0, "chaos": round1(chaos_per_div), "ex": round1(div_rate) },
                { "label": "5 Div", "div": 5.0, "chaos": round1(chaos_per_div * 5.0), "ex": round1(div_rate * 5.0) },
                { "label": "10 Div", "div": 10.0, "chaos": round1(chaos_per_div * 10.0), "ex": round1(div_rate * 10.0) },
                { "label": "100 Chaos", "div": round2(100.0 / chaos_per_div), "chaos": 100.0, "ex": round1(100.0 * ex_per_chaos) },
                { "label": "100 Ex", "div": round3(100.0 / div_rate), "chaos": round1(100.0 / ex_per_chaos), "ex": 100.0 }
            ]
        },
        "mechanics": mechanics,
    })
}

pub async fn get_economy_cheatsheet(rt: &AppRuntime, force: bool) -> Value {
    ensure_price_cache(rt, force).await;
    let active_league = rt.active_league();
    match rt.price_cache.read() {
        Ok(cache) => build_economy_cheatsheet(&cache, &active_league),
        Err(_) => json!({
            "ok": false,
            "error": "Price cache unavailable",
            "league": active_league,
            "mechanics": []
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_currency_ex_sync_handles_core_aliases_and_live_cache() {
        let mut cache = PriceCache::default();
        cache.divine_price = 320.0;
        cache.chaos_divine_price = 16.0;
        cache.by_name.insert(
            "orb of annulment".to_string(),
            PriceItemRecord {
                name: "Orb of Annulment".to_string(),
                text: "Orb of Annulment".to_string(),
                current_price: 27.5,
                category_api_id: "currency".to_string(),
                icon_url: String::new(),
                item_id: Some(42),
                chaos_price: 1.38,
                divine_price: 0.0859,
                sparkline_7d: vec![20.0, 24.0, 27.5],
                change_7d_pct: Some(37.5),
                volume: Some(150),
                source: "poe2scout".to_string(),
            },
        );

        assert_eq!(lookup_currency_ex_sync(&cache, "Exalted Orb"), Some(1.0));
        assert_eq!(lookup_currency_ex_sync(&cache, "exalted"), Some(1.0));
        assert_eq!(lookup_currency_ex_sync(&cache, "Divine Orb"), Some(320.0));
        assert_eq!(lookup_currency_ex_sync(&cache, "divine"), Some(320.0));
        assert_eq!(lookup_currency_ex_sync(&cache, "Chaos Orb"), Some(20.0));
        assert_eq!(lookup_currency_ex_sync(&cache, "chaos"), Some(20.0));
        assert_eq!(lookup_currency_ex_sync(&cache, "Orb of Annulment"), Some(27.5));
        assert_eq!(lookup_currency_ex_sync(&cache, "annul"), Some(27.5));
        assert_eq!(lookup_currency_ex_sync(&cache, "unknown_currency"), None);
    }

    #[test]
    fn sparkline_normalization_and_poe_ninja_merge() {
        let logs = json!({
            "PriceLogs": [
                { "Price": 10.0 },
                { "Price": 11.0 },
                { "Price": 12.0 },
                { "Price": 13.0 },
                { "Price": 14.0 },
                { "Price": 15.0 },
                { "Price": 16.0 },
                { "Price": 18.0 },
                { "Price": 20.0 }
            ]
        });
        let (spark, pct) = parse_price_logs(&logs);
        assert_eq!(spark.len(), 7);
        assert_eq!(spark[0], 10.0);
        assert_eq!(*spark.last().unwrap(), 20.0);
        assert_eq!(pct, Some(100.0));

        // poe.ninja exchange overview (Shape A with items[] + primaryValue)
        let ninja_payload = json!({
            "core": { "primary": "divine" },
            "items": [
                { "id": "soul-core-azcapa", "name": "Soul Core of Azcapa", "image": "/gen/image/azcapa.png" }
            ],
            "lines": [
                {
                    "id": "soul-core-azcapa",
                    "primaryValue": 0.5,
                    "volumePrimaryValue": 85.0,
                    "sparkline": { "data": [0.0, 2.0, 5.5, 4.0, 8.2], "totalChange": 8.2 }
                }
            ]
        });
        let parsed = parse_poe_ninja_exchange_payload(&ninja_payload, "SoulCores", 300.0, 15.0);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].name, "Soul Core of Azcapa");
        assert_eq!(parsed[0].current_price, 150.0);
        assert_eq!(parsed[0].change_7d_pct, Some(8.2));
        assert_eq!(parsed[0].volume, Some(85));
        assert_eq!(parsed[0].source, "poe.ninja");
        assert_eq!(parsed[0].category_api_id, "soul_cores");

        // Enriching existing poe2scout item preserves poe2scout price/source while adding sparkline/volume
        let mut by_name = HashMap::new();
        let mut by_text = HashMap::new();
        let scout = PriceItemRecord {
            name: "Soul Core of Azcapa".to_string(),
            text: "Soul Core of Azcapa".to_string(),
            current_price: 155.0,
            category_api_id: "soul_cores".to_string(),
            icon_url: String::new(),
            item_id: Some(77),
            chaos_price: 10.33,
            divine_price: 0.5167,
            sparkline_7d: Vec::new(),
            change_7d_pct: None,
            volume: None,
            source: "poe2scout".to_string(),
        };
        merge_record(&mut by_name, &mut by_text, scout, false);
        merge_record(&mut by_name, &mut by_text, parsed[0].clone(), true);

        let merged = by_name.get("soul core of azcapa").unwrap();
        assert_eq!(merged.current_price, 155.0);
        assert_eq!(merged.source, "poe2scout");
        assert_eq!(merged.change_7d_pct, Some(8.2));
        assert_eq!(merged.volume, Some(85));
        assert_eq!(merged.sparkline_7d.len(), 5);
    }

    #[test]
    fn pricing_remediation_newest_first_logs_sub_ex_unit_precision_merge_sync_and_chaos_guard() {
        // 1. Newest-first timestamped PriceLogs are reversed to chronological oldest->newest!
        let newest_first = json!({
            "PriceLogs": [
                { "Time": "2026-04-07T00:00:00Z", "Price": 20.0 },
                { "Time": "2026-04-05T00:00:00Z", "Price": 15.0 },
                { "Time": "2026-04-01T00:00:00Z", "Price": 10.0 }
            ]
        });
        let (spark, pct) = parse_price_logs(&newest_first);
        assert_eq!(spark, vec![10.0, 15.0, 20.0]);
        assert_eq!(pct, Some(100.0));

        // 2. Sub-1 Ex splinter preserves 4 decimal places instead of rounding to 0.0!
        assert!((round_unit_ex(0.004) - 0.004).abs() < 1e-6);
        assert!((round_unit_ex(12.345) - 12.35).abs() < 1e-6);

        // 3. merge_record propagates enriched sparkline/volume into BOTH by_name and by_text
        // even when existing.text differs from incoming rec.text!
        let mut by_name = HashMap::new();
        let mut by_text = HashMap::new();
        let scout_rec = PriceItemRecord {
            name: "Headhunter".to_string(),
            text: "Headhunter Heavy Belt".to_string(),
            current_price: 9000.0,
            category_api_id: "unique".to_string(),
            icon_url: String::new(),
            item_id: Some(99),
            chaos_price: 600.0,
            divine_price: 30.0,
            sparkline_7d: Vec::new(),
            change_7d_pct: None,
            volume: None,
            source: "poe2scout".to_string(),
        };
        let ninja_enrich = PriceItemRecord {
            name: "Headhunter".to_string(),
            text: "Headhunter".to_string(),
            current_price: 8900.0,
            category_api_id: "unique".to_string(),
            icon_url: String::new(),
            item_id: None,
            chaos_price: 593.0,
            divine_price: 29.6,
            sparkline_7d: vec![8500.0, 9000.0],
            change_7d_pct: Some(5.9),
            volume: Some(42),
            source: "poe.ninja".to_string(),
        };
        merge_record(&mut by_name, &mut by_text, scout_rec, false);
        merge_record(&mut by_name, &mut by_text, ninja_enrich, true);

        let via_name = by_name.get("headhunter").unwrap();
        let via_text = by_text.get("headhunter heavy belt").unwrap();
        assert_eq!(via_name.volume, Some(42));
        assert_eq!(via_text.volume, Some(42));
        assert_eq!(via_text.sparkline_7d, vec![8500.0, 9000.0]);
        assert_eq!(via_text.change_7d_pct, Some(5.9));

        // 4. lookup_currency_ex_sync guards chaos_divine_price <= 0.5 consistently
        let mut bad_cache = PriceCache::default();
        bad_cache.divine_price = 300.0;
        bad_cache.chaos_divine_price = 0.01; // malformed tiny ratio
        assert_eq!(lookup_currency_ex_sync(&bad_cache, "chaos"), Some(15.0));
    }

    #[test]
    fn v740_delirium_liquid_and_distilled_emotion_lookup_aliases() {
        let mut cache = PriceCache::default();
        cache.divine_price = 300.0;
        let mk = |name: &str, px: f64| PriceItemRecord {
            name: name.to_string(),
            text: name.to_string(),
            current_price: px,
            category_api_id: "delirium".to_string(),
            icon_url: String::new(),
            item_id: None,
            chaos_price: px / 15.0,
            divine_price: px / 300.0,
            sparkline_7d: Vec::new(),
            change_7d_pct: None,
            volume: Some(100),
            source: "poe2scout".to_string(),
        };

        // Case A: Cache stores PoE 2 1.0 canonical Liquid names
        cache.by_name.insert("concentrated liquid isolation".into(), mk("Concentrated Liquid Isolation", 420.0));
        cache.by_name.insert("liquid despair".into(), mk("Liquid Despair", 18.0));
        cache.by_name.insert("diluted liquid greed".into(), mk("Diluted Liquid Greed", 2.5));
        // Case B: Cache stores EA Distilled name
        cache.by_name.insert("distilled fear".into(), mk("Distilled Fear", 65.0));

        assert_eq!(lookup_currency_ex_sync(&cache, "Isolation"), Some(420.0));
        assert_eq!(lookup_currency_ex_sync(&cache, "Distilled Isolation"), Some(420.0));
        assert_eq!(lookup_currency_ex_sync(&cache, "Liquid Isolation"), Some(420.0));
        assert_eq!(lookup_currency_ex_sync(&cache, "Concentrated Liquid Isolation"), Some(420.0));

        assert_eq!(lookup_currency_ex_sync(&cache, "Despair"), Some(18.0));
        assert_eq!(lookup_currency_ex_sync(&cache, "Distilled Despair"), Some(18.0));
        assert_eq!(lookup_currency_ex_sync(&cache, "Liquid Despair"), Some(18.0));

        assert_eq!(lookup_currency_ex_sync(&cache, "Greed"), Some(2.5));
        assert_eq!(lookup_currency_ex_sync(&cache, "Distilled Greed"), Some(2.5));
        assert_eq!(lookup_currency_ex_sync(&cache, "Liquid Greed"), Some(2.5));

        assert_eq!(lookup_currency_ex_sync(&cache, "Fear"), Some(65.0));
        assert_eq!(lookup_currency_ex_sync(&cache, "Liquid Fear"), Some(65.0));
        assert_eq!(lookup_currency_ex_sync(&cache, "Concentrated Liquid Fear"), Some(65.0));

        assert_eq!(canonical_emotion_display_name("Isolation"), "Concentrated Liquid Isolation");
        assert_eq!(canonical_emotion_display_name("Distilled Greed"), "Diluted Liquid Greed");
        assert_eq!(canonical_emotion_display_name("Liquid Despair"), "Liquid Despair");
        assert_eq!(canonical_emotion_display_name("Melancholy"), "Potent Liquid Melancholy");

        // v8.4.0 P4 P2-1/P2-2: sub-1 Ex sparkline precision & securable Trade 2 URL
        let sub_ex_spark = normalize_sparkline_7d(&[0.004, 0.0045, 0.005, -0.0025, 1.256]);
        assert_eq!(sub_ex_spark, vec![0.004, 0.0045, 0.005, -0.0025, 1.26]);

        let t_url = build_trade2_url(
            "Conquerors of Wraeclast",
            "Headhunter",
            "Heavy Belt",
            "Unique",
            "Belts",
        );
        assert!(t_url.contains("securable"), "Trade 2 URL must default to securable: {t_url}");
    }

    #[test]
    fn v860_poe_ninja_101_categories_classification_and_bloodvial_trade_url() {
        // 1. ninja_category_slug mappings for 1.0.1 live poe.ninja categories
        assert_eq!(ninja_category_slug("Ritual"), "omens");
        assert_eq!(ninja_category_slug("Omens"), "omens");
        assert_eq!(ninja_category_slug("Idols"), "idols");
        assert_eq!(ninja_category_slug("Forgemarks"), "forgemarks");
        assert_eq!(ninja_category_slug("Abyss"), "currency");
        assert_eq!(ninja_category_slug("Delirium"), "currency");
        assert_eq!(ninja_category_slug("Breach"), "currency");

        // 2. normalize_economy_category_filter accepts new category slugs cleanly
        assert_eq!(normalize_economy_category_filter("Ritual"), "omens");
        assert_eq!(normalize_economy_category_filter("Idols"), "runes");
        assert_eq!(normalize_economy_category_filter("idol"), "runes");
        assert_eq!(normalize_economy_category_filter("Forgemarks"), "currency");
        assert_eq!(normalize_economy_category_filter("forgemark"), "currency");
        assert_eq!(normalize_economy_category_filter("Abyss"), "currency");

        // 3. classify_exchange_category for 1.0.1 Essences, Idols, Forgemarks/Bloodvials & Omens
        let mk_rec = |name: &str, cat: &str| PriceItemRecord {
            name: name.to_string(),
            text: name.to_string(),
            current_price: 100.0,
            category_api_id: cat.to_string(),
            icon_url: String::new(),
            item_id: None,
            chaos_price: 5.0,
            divine_price: 0.33,
            sparkline_7d: Vec::new(),
            change_7d_pct: None,
            volume: Some(10),
            source: "poe.ninja".to_string(),
        };

        assert_eq!(
            classify_exchange_category(&mk_rec("Essence of the Sanguar", "")),
            Some("essences")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Bloodbound Essence", "")),
            Some("essences")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Bat Idol", "idols")),
            Some("runes")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Bat Idol", "")),
            Some("runes")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Idol of Sirrius", "")),
            Some("runes")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Bloodvial of Eldra", "forgemarks")),
            Some("currency")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Bloodvial of Eldra", "")),
            Some("currency")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Sanguar Oil", "forgemarks")),
            Some("currency")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Sanguar Oil", "")),
            Some("currency")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Omen of Whittling", "ritual")),
            Some("omens")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Omen of Whittling", "omens")),
            Some("omens")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Omen of the Blackblooded", "")),
            Some("omens")
        );

        // 4. build_trade2_url emits bulk `type` query for Bloodvial of Eldra & Forgemarks
        for (item_name, item_class) in [
            ("Bloodvial of Eldra", "Forgemarks"),
            ("Bloodvial of Eldra", "Bloodvial"),
            ("Bloodvial of Eldra", ""),
            ("Sanguar Oil", "Forgemarks"),
        ] {
            let url = build_trade2_url("Conquerors of Wraeclast", item_name, "", "", item_class);
            let q_enc = url.split("?q=").nth(1).expect("missing ?q= payload");
            let q_raw = urlencoding::decode(q_enc).expect("valid urlencoding");
            let parsed: Value = serde_json::from_str(&q_raw).expect("valid trade2 query JSON");
            assert_eq!(parsed["query"]["status"]["option"], "securable");
            assert_eq!(parsed["query"]["type"], item_name);
            assert!(parsed["query"].get("term").is_none());
        }

        // 5. PoE 2 1.0.1 Vaal Temple / Incursion / Lineage Support / UncutGems classification
        assert_eq!(ninja_category_slug("UncutGems"), "uncut_gems");
        assert_eq!(normalize_economy_category_filter("incursion"), "currency");
        assert_eq!(normalize_economy_category_filter("vaal"), "currency");
        assert_eq!(normalize_economy_category_filter("lineagesupportgems"), "lineage_gems");
        assert_eq!(
            classify_exchange_category(&mk_rec("Guatelitzi's Thesis", "incursion")),
            Some("soul_cores")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Citaqualotl's Thesis", "")),
            Some("soul_cores")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Vaal Catalysing Infuser", "incursion")),
            Some("currency")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Core Destabiliser", "")),
            Some("currency")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Crystallised Corruption", "")),
            Some("currency")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Orb of Extraction", "")),
            Some("currency")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Vaal Siphoner", "vaal")),
            Some("currency")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Orb of Sacrifice", "")),
            Some("currency")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Atziri's Communion", "lineagesupportgems")),
            Some("lineage_gems")
        );
    }

    #[test]
    fn v880_ninja_stash_uniques_core_icons_slugs_and_cheatsheet() {
        // 1. Exchange parser reads core.items icons, core.rates, and uncut-gem / possessive slugs
        let ex_payload = json!({
            "core": {
                "primary": "divine",
                "rates": { "exalted": 345.0, "chaos": 20.7 },
                "items": [
                    { "id": "divine", "name": "Divine Orb", "image": "https://assets.poe.ninja/poe2/items/divine.webp" }
                ]
            },
            "items": [
                { "id": "omen-of-whittling", "name": "Omen of Whittling", "image": "/poe2/items/whittling.webp" }
            ],
            "lines": [
                { "id": "omen-of-whittling", "primaryValue": 1.85, "volumePrimaryValue": 120.0 },
                { "id": "uncut-skill-gem-19", "primaryValue": 0.12, "volumePrimaryValue": 40.0 }
            ]
        });
        let parsed = parse_poe_ninja_exchange_full(&ex_payload, "Ritual", 345.0, 16.66);
        assert_eq!(parsed.core_ex_per_div, Some(345.0));
        assert_eq!(parsed.core_chaos_per_div, Some(20.7));
        assert!(parsed.icons.iter().any(|i| i.name == "Divine Orb" && i.icon_url.starts_with("https://assets.poe.ninja/")));
        assert!(parsed.icons.iter().any(|i| i.name == "Omen of Whittling" && i.icon_url == "https://assets.poe.ninja/poe2/items/whittling.webp"));
        assert!(parsed.records.iter().any(|r| r.name == "Uncut Skill Gem (Level 19)"));
        assert_eq!(slug_to_display_name("medveds-crest-of-battle"), "Medved's Crest of Battle");

        // 2. Stash unique parser keeps cheapest variant as headline floor price while capturing both icon variants
        let stash_payload = json!({
            "lines": [
                {
                    "name": "Temporalis",
                    "baseType": "Runemastered Silk Robe",
                    "detailsId": "temporalis-runemastered",
                    "primaryValue": 5146.0,
                    "icon": "https://web.poecdn.com/gen/image/runemastered.png",
                    "listingCount": 5
                },
                {
                    "name": "Temporalis",
                    "baseType": "Silk Robe",
                    "detailsId": "temporalis-silk",
                    "primaryValue": 3340.0,
                    "icon": "https://web.poecdn.com/gen/image/silk.png",
                    "listingCount": 14
                }
            ]
        });
        let (u_recs, u_icons) = parse_poe_ninja_stash_payload(&stash_payload, "UniqueArmours", 345.0, 16.66);
        assert_eq!(u_recs.len(), 1);
        assert!((u_recs[0].divine_price - 3340.0).abs() < 0.01);
        assert_eq!(u_icons.len(), 2);
        assert!(u_icons.iter().all(|i| i.is_unique));

        // 3. Human price & cheatsheet builder
        assert_eq!(format_human_price(345.0 * 1.45, 345.0, 20.0), "1.45 Div");
        assert_eq!(format_human_price(345.0 * 0.25, 345.0, 20.0), "5.0 Chaos");
        assert_eq!(format_human_price(6.4, 345.0, 20.0), "6.4 Ex");
        assert!(format_total_human_price(172.5, 345.0, 20.0).contains("172 Ex") || format_total_human_price(172.5, 345.0, 20.0).contains("173 Ex"));

        let mut cache = PriceCache::default();
        cache.loaded = true;
        cache.divine_price = 345.0;
        cache.chaos_divine_price = 20.0;
        for rec in parsed.records.into_iter().chain(u_recs.into_iter()) {
            cache.by_name.insert(rec.name.to_lowercase(), rec);
        }
        for ic in parsed.icons.into_iter().chain(u_icons.into_iter()) {
            cache.icon_catalog.insert(ic.key.clone(), ic);
        }
        let sheet = build_economy_cheatsheet(&cache, "Conquerors of Wraeclast");
        assert_eq!(sheet["ok"], true);
        let mechs = sheet["mechanics"].as_array().expect("mechanics array");
        assert_eq!(mechs.len(), 12);
        let ritual = mechs.iter().find(|m| m["id"] == "ritual").unwrap();
        assert!(ritual["items"].as_array().unwrap().iter().any(|i| i["name"] == "Omen of Whittling"));
        let uniques = mechs.iter().find(|m| m["id"] == "uniques").unwrap();
        assert!(uniques["items"].as_array().unwrap().iter().any(|i| i["name"] == "Temporalis"));
        assert!(!sheet["exchangeHelper"]["whatOneDivBuys"].as_array().unwrap().is_empty());
    }
}
