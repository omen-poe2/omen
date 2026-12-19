use crate::state::{AppRuntime, PriceItemRecord};
use chrono::Utc;
use serde_json::{json, Value};
use std::collections::HashMap;

pub async fn ensure_price_cache(rt: &AppRuntime, force: bool) {
    {
        if let Ok(cache) = rt.price_cache.read() {
            if !force && cache.loaded {
                if let Some(loaded_at) = cache.loaded_at {
                    if (Utc::now() - loaded_at).num_minutes() < 15 {
                        return;
                    }
                }
            }
        }
    }

    let mut league = rt
        .price_cache
        .read()
        .map(|c| c.league.clone())
        .unwrap_or_else(|_| "Conquerors of Wraeclast".to_string());
    let mut divine_price = rt.price_cache.read().map(|c| c.divine_price).unwrap_or(306.0);
    let mut chaos_divine = rt
        .price_cache
        .read()
        .map(|c| c.chaos_divine_price)
        .unwrap_or(20.0);

    // 1. Active PoE 2 realm league
    if let Ok(resp) = rt
        .http_client
        .get("https://api.poe2scout.com/Realms")
        .header("User-Agent", "ARC-Overdrive-Companion/3.0")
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
        .header("User-Agent", "ARC-Overdrive-Companion/3.0")
        .send()
        .await
    {
        if let Ok(leagues) = resp.json::<Vec<Value>>().await {
            if let Some(cur) = leagues.iter().find(|l| l["Value"].as_str() == Some(&league)) {
                if let Some(dp) = cur["DivinePrice"].as_f64() {
                    divine_price = (dp * 10.0).round() / 10.0;
                }
                if let Some(cdp) = cur["ChaosDivinePrice"].as_f64() {
                    chaos_divine = (cdp * 10.0).round() / 10.0;
                }
            }
        }
    }

    // 3. League items price table
    let lg_esc = urlencoding::encode(&league);
    let items_url = format!("https://api.poe2scout.com/poe2/Leagues/{}/Items", lg_esc);
    match rt
        .http_client
        .get(&items_url)
        .header("User-Agent", "ARC-Overdrive-Companion/3.0")
        .send()
        .await
    {
        Ok(resp) => match resp.json::<Vec<Value>>().await {
            Ok(items) => {
                let mut by_name = HashMap::new();
                let mut by_text = HashMap::new();
                for it in &items {
                    let price = match it["CurrentPrice"].as_f64() {
                        Some(p) => p,
                        None => continue,
                    };
                    let rec = PriceItemRecord {
                        name: it["Name"].as_str().unwrap_or("").to_string(),
                        text: it["Text"].as_str().unwrap_or("").to_string(),
                        current_price: price,
                        category_api_id: it["CategoryApiId"].as_str().unwrap_or("").to_string(),
                        icon_url: it["IconUrl"].as_str().unwrap_or("").to_string(),
                    };
                    let nk = rec.name.trim().to_lowercase();
                    if !nk.is_empty() && !by_name.contains_key(&nk) {
                        by_name.insert(nk, rec.clone());
                    }
                    let tk = rec.text.trim().to_lowercase();
                    if !tk.is_empty() && !by_text.contains_key(&tk) {
                        by_text.insert(tk, rec);
                    }
                }
                if let Ok(mut cache) = rt.price_cache.write() {
                    cache.league = league;
                    cache.divine_price = divine_price;
                    cache.chaos_divine_price = chaos_divine;
                    cache.by_name = by_name;
                    cache.by_text = by_text;
                    cache.item_count = items.len();
                    cache.loaded = true;
                    cache.loaded_at = Some(Utc::now());
                    cache.error.clear();
                }
            }
            Err(e) => {
                if let Ok(mut cache) = rt.price_cache.write() {
                    cache.error = e.to_string();
                    cache.loaded_at = Some(Utc::now() - chrono::Duration::minutes(12));
                }
            }
        },
        Err(e) => {
            if let Ok(mut cache) = rt.price_cache.write() {
                cache.error = e.to_string();
                cache.loaded_at = Some(Utc::now() - chrono::Duration::minutes(12));
            }
        }
    }
}

pub fn build_trade2_url(league: &str, name: &str, base_type: &str, rarity: &str, item_class: &str) -> String {
    let lg_esc = urlencoding::encode(league);
    let mut query = serde_json::Map::new();
    query.insert("status".to_string(), json!({ "option": "online" }));

    let rar_low = rarity.to_lowercase();
    let cls_low = item_class.to_lowercase();
    let is_bulk = rar_low == "currency"
        || ["currency", "rune", "omen", "soul core", "tablet", "waystone", "fragment"]
            .iter()
            .any(|k| cls_low.contains(k));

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
    format!("https://www.pathofexile.com/trade2/search/poe2/{}?q={}", lg_esc, q_enc)
}

pub async fn lookup_item_price(
    rt: &AppRuntime,
    name: &str,
    base_type: &str,
    rarity: &str,
    item_class: &str,
) -> Value {
    ensure_price_cache(rt, false).await;
    let cache = match rt.price_cache.read() {
        Ok(g) => g,
        Err(_) => return json!({ "found": false, "label": "Error" }),
    };

    let trade_url = build_trade2_url(&cache.league, name, base_type, rarity, item_class);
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

    let found = if cache.loaded {
        if !combo.is_empty() && cache.by_text.contains_key(&combo) {
            cache.by_text.get(&combo)
        } else if !n_key.is_empty() && cache.by_name.contains_key(&n_key) {
            cache.by_name.get(&n_key)
        } else if !n_key.is_empty() && cache.by_text.contains_key(&n_key) {
            cache.by_text.get(&n_key)
        } else if !b_key.is_empty() && !is_generic_rarity && cache.by_text.contains_key(&b_key) {
            cache.by_text.get(&b_key)
        } else {
            None
        }
    } else {
        None
    };

    if let Some(rec) = found {
        let ex = (rec.current_price * 100.0).round() / 100.0;
        let div_rate = if cache.divine_price > 0.0 { cache.divine_price } else { 300.0 };
        let div = ((ex / div_rate) * 100.0).round() / 100.0;
        let label = if div >= 1.0 {
            format!("{} Div (~{} Ex)", div, ex)
        } else {
            format!("{} Ex", ex)
        };
        let matched_name = if !rec.text.is_empty() { &rec.text } else { &rec.name };
        return json!({
            "found": true,
            "league": cache.league,
            "divinePrice": cache.divine_price,
            "exalted": ex,
            "divine": div,
            "label": label,
            "matchedName": matched_name,
            "category": rec.category_api_id,
            "iconUrl": rec.icon_url,
            "tradeUrl": trade_url
        });
    }

    json!({
        "found": false,
        "league": cache.league,
        "divinePrice": cache.divine_price,
        "label": if rarity.eq_ignore_ascii_case("rare") { "Rare (Check Trade)" } else { "Unlisted" },
        "tradeUrl": trade_url,
        "error": cache.error
    })
}
