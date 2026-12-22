use crate::state::AppRuntime;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;

pub fn load_active_build(rt: &AppRuntime) -> Value {
    let custom_path: Option<String> = rt
        .config
        .read()
        .ok()
        .and_then(|cfg| cfg.custom_build_path.clone())
        .filter(|s| !s.trim().is_empty());

    let is_arc = rt.is_arc_merc_profile();
    if !is_arc && custom_path.is_none() {
        return json!({
            "ok": false,
            "active": false,
            "error": "No .build plan active (select a Community Guide Pack or ARC Overdrive profile)"
        });
    }

    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(ref custom) = custom_path {
        candidates.push(PathBuf::from(custom));
    }
    if is_arc {
        candidates.push(
            rt.paths
                .build_planner_dir
                .join("ARC_Overdrive_Unified_AutoLevel.build"),
        );
        if let Some(bundled) = rt
            .paths
            .resolve_resource("ARC_Overdrive_Unified_AutoLevel.build")
        {
            candidates.push(bundled);
        }
    }

    let (target_label, raw_txt) = match candidates.into_iter().find(|p| p.is_file()) {
        Some(p) => match std::fs::read_to_string(&p) {
            Ok(t) => (p.to_string_lossy().into_owned(), t),
            Err(e) => return json!({ "ok": false, "error": e.to_string() }),
        },
        None => {
            if is_arc {
                (
                    "embedded://ARC_Overdrive_Unified_AutoLevel.build".to_string(),
                    include_str!("../resources/ARC_Overdrive_Unified_AutoLevel.build").to_string(),
                )
            } else {
                return json!({
                    "ok": false,
                    "error": "Configured custom build file not found"
                });
            }
        }
    };

    let raw: Value = match serde_json::from_str(&raw_txt) {
        Ok(v) => v,
        Err(e) => return json!({ "ok": false, "error": e.to_string() }),
    };

    let mut ordered_passives: Vec<Value> = Vec::new();
    let mut core_passives: Vec<Value> = Vec::new();
    let mut brackets: HashMap<(i64, i64, i64), i64> = HashMap::new();

    if let Some(passives) = raw["passives"].as_array() {
        for (i, p) in passives.iter().enumerate() {
            let min_l = p["level_interval"][0].as_i64().unwrap_or(1);
            let max_l = p["level_interval"][1].as_i64().unwrap_or(100);
            let ws = p["weapon_set"].as_i64().unwrap_or(0);
            *brackets.entry((min_l, max_l, ws)).or_insert(0) += 1;

            let p_txt = p["additional_text"].as_str().unwrap_or("");
            let id_str = match &p["id"] {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                _ => String::new(),
            };
            let obj = json!({
                "index": i + 1,
                "id": id_str,
                "weaponSet": ws,
                "minLevel": min_l,
                "maxLevel": max_l,
                "text": p_txt
            });
            let upper = p_txt.to_uppercase();
            if ["CORE", "ASCEND", "KEYSTONE", "SPEED", "RELOAD", "CRIT", "SPIRIT", "WEAPON SET"]
                .iter()
                .any(|k| upper.contains(k))
            {
                core_passives.push(obj.clone());
            }
            ordered_passives.push(obj);
        }
    }

    let mut bracket_vec: Vec<(i64, i64, i64, i64)> = brackets
        .into_iter()
        .map(|((mn, mx, ws), cnt)| (mn, mx, ws, cnt))
        .collect();
    bracket_vec.sort_by_key(|&(mn, _, ws, _)| (mn, ws));
    let passive_brackets: Vec<Value> = bracket_vec
        .into_iter()
        .map(|(mn, mx, ws, cnt)| {
            json!({ "min": mn, "max": mx, "weaponSet": ws, "count": cnt })
        })
        .collect();

    let mut skills: Vec<Value> = Vec::new();
    if let Some(sk_arr) = raw["skills"].as_array() {
        for sk in sk_arr {
            let mut sups: Vec<Value> = Vec::new();
            if let Some(sp_arr) = sk["support_skills"].as_array() {
                for sp in sp_arr {
                    sups.push(json!({
                        "id": sp["id"].as_str().unwrap_or(""),
                        "minLevel": sp["level_interval"][0].as_i64().unwrap_or(1),
                        "maxLevel": sp["level_interval"][1].as_i64().unwrap_or(100),
                        "text": sp["additional_text"].as_str().unwrap_or("")
                    }));
                }
            }
            skills.push(json!({
                "id": sk["id"].as_str().unwrap_or(""),
                "minLevel": sk["level_interval"][0].as_i64().unwrap_or(1),
                "maxLevel": sk["level_interval"][1].as_i64().unwrap_or(100),
                "text": sk["additional_text"].as_str().unwrap_or(""),
                "supports": sups
            }));
        }
    }

    let mut slots: Vec<Value> = Vec::new();
    if let Some(sl_arr) = raw["inventory_slots"].as_array() {
        for sl in sl_arr {
            slots.push(json!({
                "slot": sl["inventory_id"].as_str().unwrap_or(""),
                "minLevel": sl["level_interval"][0].as_i64().unwrap_or(1),
                "maxLevel": sl["level_interval"][1].as_i64().unwrap_or(100),
                "text": sl["additional_text"].as_str().unwrap_or("")
            }));
        }
    }

    json!({
        "ok": true,
        "path": target_label,
        "name": raw["name"].as_str().unwrap_or("Build Plan"),
        "author": raw["author"].as_str().unwrap_or(""),
        "ascendancy": raw["ascendancy"].as_str().unwrap_or(""),
        "description": raw["description"].as_str().unwrap_or(""),
        "totalPassives": ordered_passives.len(),
        "passiveBrackets": passive_brackets,
        "passives": ordered_passives,
        "corePassives": core_passives,
        "skills": skills,
        "slots": slots
    })
}
