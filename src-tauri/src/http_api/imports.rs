use super::gear_skills::{
    canonical_equip_slot_key, imported_skills_to_inputs, parse_item_header_meta,
    sanitize_skill_groups, strip_unusable_warning,
};
use crate::guide_pack::{GuidePack, GuideRegistry, BUNDLED_ARC_GUIDE_ID};
use crate::pob::decode_pob2_code;
use crate::pob_engine::{format_pob_weakness_note, sync_live_to_pob, PobImportedSkillGroup};
use crate::state::{
    dynamic_vendor_regex_for_class, is_merc_family_class, AppRuntime, SharedRuntime,
};
use crate::waystone::WaystoneProfileConfig;
use crate::win32_bridge;
use axum::extract::{Query, State};
use axum::Json;
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::Ordering;

/// Clears bundled ARC Overdrive guide/profile when switching to or importing a non-Mercenary character.
fn invalidate_arc_guide_on_non_merc_class(rt: &AppRuntime, class_or_asc: &str) {
    let trimmed = class_or_asc.trim();
    if trimmed.is_empty() || is_merc_family_class(trimmed) {
        return;
    }
    let mut cleared = false;
    if let Ok(mut cfg) = rt.config.write() {
        if cfg.active_guide_id.as_deref() == Some(BUNDLED_ARC_GUIDE_ID) {
            cfg.active_guide_id = None;
            cleared = true;
        }
        if cfg
            .active_profile
            .as_deref()
            .map(|p| p.eq_ignore_ascii_case("arc_v2_merc"))
            .unwrap_or(false)
        {
            cfg.active_profile = None;
            cleared = true;
        }
    }
    if cleared {
        rt.save_config();
        rt.reload_active_guide();
        if let Ok(mut tc) = rt.tree_atlas_cache.write() {
            *tc = None;
        }
    }
}

/// Shared PoB2 share-code / URL / XML import pipeline (used by `/api/pob-import`, file picker & local watcher).
pub async fn apply_pob_import_code(
    rt: &SharedRuntime,
    code: &str,
    source_label: Option<&str>,
) -> Value {
    if crate::pob::is_ggg_character_json(code) {
        return apply_character_json_import(rt, code.to_string(), source_label).await;
    }

    let mut decoded = decode_pob2_code(rt, code).await;
    if decoded.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        let imported_sheet = decoded
            .get("pobCalc")
            .and_then(|v| serde_json::from_value::<crate::pob_engine::PobCharacterSheet>(v.clone()).ok());
        let weakness = imported_sheet
            .as_ref()
            .map(format_pob_weakness_note)
            .unwrap_or_default();
        // v7.1.2: Hydrate live.equipped_gear from imported PoB2 gear when present so stale previously-scanned
        // items (e.g. an old Staff) NEVER override a freshly imported Crossbow/Belt/Gloves and zero out DPS!
        let mut new_gear: HashMap<String, Value> = HashMap::new();
        let mut new_xbow: Option<Value> = None;
        if let Some(eq_map) = decoded.get("equippedGearRaw").and_then(|v| v.as_object()) {
            for (raw_slot, raw_val) in eq_map {
                let Some(raw_txt) = raw_val.as_str() else {
                    continue;
                };
                let cleaned = strip_unusable_warning(raw_txt);
                if cleaned.trim().is_empty() {
                    continue;
                }
                let canon_slot = canonical_equip_slot_key(raw_slot).unwrap_or_else(|| raw_slot.clone());
                let meta = parse_item_header_meta(&cleaned);
                let entry = json!({
                    "slot": canon_slot,
                    "raw": cleaned,
                    "name": meta.name,
                    "base": meta.base,
                    "rarity": meta.rarity,
                    "itemClass": meta.item_class,
                    "itemLevel": meta.item_level,
                    "source": source_label.unwrap_or("pob2-import"),
                    "equippedAt": Utc::now().to_rfc3339(),
                });
                if canon_slot == "Weapon" && meta.item_class.to_ascii_lowercase().contains("crossbow") {
                    new_xbow = Some(entry.clone());
                }
                new_gear.insert(canon_slot, entry);
            }
        }

        let mut imported_class_for_guard = String::new();
        if let Ok(mut live) = rt.live.write() {
            // v7.0.7: Atomically replace character passive/class/level state on PoB2 import so stale
            // allocated_node_ids from prior sessions NEVER leak ghost nodes into the freshly imported tree!
            let imp_nodes: Vec<String> = decoded
                .get("nodes")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|n| {
                            n.as_str()
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(String::from)
                                .or_else(|| n.as_u64().map(|x| x.to_string()))
                        })
                        .collect()
                })
                .unwrap_or_default();
            live.character.allocated_node_ids = imp_nodes;
            if let Some(ref sheet) = imported_sheet {
                let next_cls = if !sheet.ascendancy_name.trim().is_empty() {
                    sheet.ascendancy_name.trim().to_string()
                } else if !sheet.class_name.trim().is_empty() {
                    sheet.class_name.trim().to_string()
                } else {
                    live.character.class.clone()
                };
                imported_class_for_guard = next_cls.clone();
                if sheet.level > 0 {
                    live.character.level = sheet.level.clamp(1, 100) as i32;
                }
                live.character.class = next_cls;
                live.character.allocated_count = Some(sheet.allocated_passives as i32);
                live.character.asc_allocated_count = sheet.allocated_ascendancy as i32;
            } else {
                let imp_lvl = decoded.get("level").and_then(|v| v.as_i64()).unwrap_or(0);
                let imp_asc = decoded.get("ascendClassName").and_then(|v| v.as_str()).unwrap_or("").trim();
                let imp_cls = decoded.get("className").and_then(|v| v.as_str()).unwrap_or("").trim();
                let next_cls = if !imp_asc.is_empty() {
                    imp_asc.to_string()
                } else if !imp_cls.is_empty() {
                    imp_cls.to_string()
                } else {
                    live.character.class.clone()
                };
                imported_class_for_guard = next_cls.clone();
                if imp_lvl > 0 {
                    live.character.level = imp_lvl.clamp(1, 100) as i32;
                }
                live.character.class = next_cls;
                live.character.allocated_count = Some(live.character.allocated_node_ids.len() as i32);
            }
            if !new_gear.is_empty() {
                live.equipped_gear = new_gear;
                live.equipped_xbow = new_xbow;
            }
            live.pob_import = Some(decoded.clone());
            // Clear stale manual skill & combat config overrides so the freshly imported PoB2 build takes effect cleanly
            live.custom_skills = None;
            live.pob_config = None;
            if let Some(sheet) = imported_sheet {
                live.pob_calc = Some(sheet);
            }
        }
        if let Ok(mut cfg) = rt.pob_config.write() {
            *cfg = None;
        }
        invalidate_arc_guide_on_non_merc_class(rt, &imported_class_for_guard);
        if let Ok(mut cand) = rt.clipboard_pob_candidate.lock() {
            *cand = None;
        }
        if let Ok(mut hud) = rt.hud.write() {
            if !weakness.is_empty() {
                hud.weakness_note = weakness;
            }
            if let Some(src) = source_label {
                let now_ms = AppRuntime::now_ms();
                let spec = decoded
                    .get("specTitle")
                    .and_then(|v| v.as_str())
                    .unwrap_or("PoB2 Build");
                hud.toast_text = format!("Auto-imported PoB2 ({}): {}", src, spec);
                hud.toast_color = "#34D399".to_string();
                hud.toast_expires_at = now_ms + 4500;
                hud.force_visible_until = hud.force_visible_until.max(now_ms + 4500);
            }
        }
        let rev = rt.bump_state_rev();
        rt.save_live_state(true);
        if let Some(obj) = decoded.as_object_mut() {
            obj.insert("stateRev".to_string(), json!(rev));
        }
    }
    decoded
}

/// Shared GGG Official Character API JSON importer (`{"character": {...}}`) hydrating live gear,
/// skills, passive tree, character class/level, and PoB2 character sheet atomically.
pub async fn apply_character_json_import(
    rt: &SharedRuntime,
    json_str: String,
    source_label: Option<&str>,
) -> Value {
    let st = rt.pob_engine.status();
    if !st.ready {
        return json!({
            "ok": false,
            "ready": false,
            "booting": st.booting,
            "error": st.error.unwrap_or_else(|| "PoB2 engine is still booting".to_string())
        });
    }

    let engine = rt.pob_engine.clone();
    let imp_res = tokio::task::spawn_blocking(move || engine.import_character_json(json_str))
        .await
        .map_err(|e| format!("spawn_blocking join error: {e}"))
        .and_then(|r| r);

    let val = match imp_res {
        Ok(v) => v,
        Err(e) => return json!({ "ok": false, "error": e }),
    };

    if !val.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        return val;
    }

    let char_name = val
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let class_name = val
        .get("className")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let asc_name = val
        .get("ascendancyName")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let level = val.get("level").and_then(|v| v.as_i64()).unwrap_or(1).clamp(1, 100) as i32;

    let reg_node_ids: Vec<String> = val
        .get("allocatedNodeIds")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|n| n.as_u64().map(|x| x.to_string()).or_else(|| n.as_str().map(String::from)))
                .collect()
        })
        .unwrap_or_default();
    let asc_node_ids: Vec<String> = val
        .get("allocatedAscIds")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|n| n.as_u64().map(|x| x.to_string()).or_else(|| n.as_str().map(String::from)))
                .collect()
        })
        .unwrap_or_default();

    let mut all_nodes = reg_node_ids.clone();
    all_nodes.extend(asc_node_ids.iter().cloned());

    let name_map = rt.get_node_names();
    let mut resolved_names = serde_json::Map::new();
    for ns in &all_nodes {
        if let Some(nm) = name_map.get(ns) {
            resolved_names.insert(ns.clone(), Value::String(nm.clone()));
        }
    }

    let imported_sheet = val
        .get("sheet")
        .and_then(|v| serde_json::from_value::<crate::pob_engine::PobCharacterSheet>(v.clone()).ok());
    let weakness = imported_sheet
        .as_ref()
        .map(format_pob_weakness_note)
        .unwrap_or_default();

    let imported_skills: Vec<PobImportedSkillGroup> = val
        .get("skills")
        .and_then(|v| serde_json::from_value::<Vec<PobImportedSkillGroup>>(v.clone()).ok())
        .unwrap_or_default();
    let custom_skill_inputs = sanitize_skill_groups(imported_skills_to_inputs(&imported_skills));
    let skill_count = custom_skill_inputs.len();

    let mut new_gear: HashMap<String, Value> = HashMap::new();
    let mut new_xbow: Option<Value> = None;
    let eq_icons = val.get("equippedGearIcons").and_then(|v| v.as_object());
    if let Some(eq_map) = val.get("equippedGear").and_then(|v| v.as_object()) {
        for (raw_slot, raw_val) in eq_map {
            let Some(raw_txt) = raw_val.as_str() else {
                continue;
            };
            let cleaned = strip_unusable_warning(raw_txt);
            if cleaned.trim().is_empty() {
                continue;
            }
            let canon_slot = canonical_equip_slot_key(raw_slot).unwrap_or_else(|| raw_slot.clone());
            let meta = parse_item_header_meta(&cleaned);
            let icon_url = eq_icons
                .and_then(|m| m.get(raw_slot).or_else(|| m.get(&canon_slot)))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| s.starts_with("https://"))
                .map(String::from);
            let mut entry = json!({
                "slot": canon_slot,
                "raw": cleaned,
                "name": meta.name,
                "base": meta.base,
                "rarity": meta.rarity,
                "itemClass": meta.item_class,
                "itemLevel": meta.item_level,
                "source": "ggg-character-json",
                "equippedAt": Utc::now().to_rfc3339(),
            });
            if let (Some(url), Some(obj)) = (icon_url, entry.as_object_mut()) {
                obj.insert("iconUrl".to_string(), Value::String(url));
            }
            if canon_slot == "Weapon" && meta.item_class.to_ascii_lowercase().contains("crossbow") {
                new_xbow = Some(entry.clone());
            }
            new_gear.insert(canon_slot, entry);
        }
    }
    let gear_count = new_gear.len();

    let spec_title = if asc_name.is_empty() {
        class_name.clone()
    } else {
        format!("{} ({})", asc_name, class_name)
    };

    let pob_import_doc = json!({
        "ok": true,
        "engine": "pob2-character-json",
        "source": source_label.unwrap_or("character-json"),
        "importedAt": Utc::now().to_rfc3339(),
        "name": char_name,
        "level": level,
        "className": class_name,
        "ascendClassName": asc_name,
        "specTitle": spec_title,
        "nodeCount": all_nodes.len(),
        "nodes": all_nodes,
        "nodeNames": Value::Object(resolved_names),
        "attributeOverrides": val.get("attributeOverrides").cloned().unwrap_or_else(|| json!({})),
        "passiveWeaponSets": val.get("passiveWeaponSets").cloned().unwrap_or_else(|| json!({})),
        "questRewardNodes": val.get("questRewardNodeIds").cloned().unwrap_or_else(|| json!([])),
        "variantOverrides": val.get("variantOverrides").cloned().unwrap_or_else(|| json!({})),
        "itemCount": gear_count,
        "equippedGearRaw": val.get("equippedGear").cloned().unwrap_or_else(|| json!({})),
        "equippedGearIcons": val
            .get("equippedGearIcons")
            .filter(|v| v.is_object())
            .cloned()
            .unwrap_or_else(|| json!({})),
        "skills": val.get("skills").cloned().unwrap_or_else(|| json!([])),
        "pobCalc": val.get("sheet").cloned().unwrap_or(Value::Null),
        "importMs": val.get("importMs").cloned().unwrap_or_else(|| json!(0)),
    });

    let (authoritative_alloc_count, authoritative_asc_count) = match imported_sheet.as_ref() {
        Some(sheet) => (
            sheet.allocated_passives as i32,
            sheet.allocated_ascendancy as i32,
        ),
        None => (reg_node_ids.len() as i32, asc_node_ids.len() as i32),
    };

    if let Ok(mut live) = rt.live.write() {
        if !char_name.is_empty() {
            live.character.name = char_name.clone();
        }
        live.character.class = if !asc_name.is_empty() {
            asc_name.clone()
        } else {
            class_name.clone()
        };
        live.character.level = level;
        live.character.allocated_node_ids = all_nodes;
        live.character.allocated_count = Some(authoritative_alloc_count);
        live.character.asc_allocated_count = authoritative_asc_count;
        live.equipped_gear = new_gear;
        live.equipped_xbow = new_xbow;
        live.custom_skills = if custom_skill_inputs.is_empty() {
            None
        } else {
            Some(custom_skill_inputs)
        };
        live.pob_import = Some(pob_import_doc.clone());
        live.pob_config = None;
        if let Some(sheet) = imported_sheet {
            live.pob_calc = Some(sheet);
        }
    }
    if let Ok(mut cfg) = rt.pob_config.write() {
        *cfg = None;
    }
    invalidate_arc_guide_on_non_merc_class(
        rt,
        if !asc_name.is_empty() {
            &asc_name
        } else {
            &class_name
        },
    );
    rt.fresh_skill_scan.store(false, Ordering::Relaxed);
    if let Ok(mut cand) = rt.clipboard_pob_candidate.lock() {
        *cand = None;
    }
    if let Ok(mut hud) = rt.hud.write() {
        hud.level = level;
        if !weakness.is_empty() {
            hud.weakness_note = weakness;
        }
        let now_ms = AppRuntime::now_ms();
        let src_tag = source_label.map(|s| format!(" ({s})")).unwrap_or_default();
        hud.toast_text = format!(
            "Imported {}{} — Lv {} {} ({} gear, {} skills)",
            if char_name.is_empty() { "Character" } else { &char_name },
            src_tag,
            level,
            if asc_name.is_empty() { &class_name } else { &asc_name },
            gear_count,
            skill_count
        );
        hud.toast_color = "#34D399".to_string();
        hud.toast_expires_at = now_ms + 5000;
        hud.force_visible_until = hud.force_visible_until.max(now_ms + 5000);
    }

    let rev = rt.bump_state_rev();
    rt.save_live_state(true);

    json!({
        "ok": true,
        "engine": "pob2-character-json",
        "name": char_name,
        "className": class_name,
        "ascendancyName": asc_name,
        "level": level,
        "gearCount": gear_count,
        "skillCount": skill_count,
        "allocatedCount": authoritative_alloc_count,
        "ascAllocatedCount": authoritative_asc_count,
        "stateRev": rev,
        "sheet": val.get("sheet").cloned().unwrap_or(Value::Null),
        "pobImport": pob_import_doc,
        "importMs": val.get("importMs").cloned().unwrap_or_else(|| json!(0))
    })
}

fn parse_opt_u32_val(v: Option<&Value>) -> Option<u32> {
    v.and_then(|val| {
        val.as_u64()
            .or_else(|| val.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
    })
    .and_then(|n| u32::try_from(n).ok())
}

fn parse_opt_id_val(v: Option<&Value>) -> Option<String> {
    v.and_then(|val| {
        val.as_str()
            .map(|s| s.trim().to_string())
            .or_else(|| val.as_u64().map(|n| n.to_string()))
    })
    .filter(|s| !s.is_empty())
}

fn parse_stage_selectors_from_value(body: &Value) -> (Option<u32>, Option<String>, Option<String>) {
    (
        parse_opt_u32_val(body.get("selectSpecIndex")),
        parse_opt_id_val(body.get("selectSkillSetId")),
        parse_opt_id_val(body.get("selectItemSetId")),
    )
}

/// Applies Spec / SkillSet / ItemSet stage switches onto a Target Build JSON document in-place.
/// Returns `true` if at least one matching stage was applied.
pub(super) fn apply_target_stage_selection(
    rt: &AppRuntime,
    target: &mut Value,
    spec_idx: Option<u32>,
    skill_set_id: Option<&str>,
    item_set_id: Option<&str>,
) -> bool {
    let Some(obj) = target.as_object_mut() else {
        return false;
    };
    let mut changed = false;

    if let Some(req_idx) = spec_idx {
        let matched_spec = obj
            .get("specs")
            .and_then(|v| v.as_array())
            .and_then(|arr| {
                arr.iter()
                    .find(|sp| sp.get("index").and_then(|v| v.as_u64()) == Some(req_idx as u64))
                    .or_else(|| {
                        req_idx
                            .checked_sub(1)
                            .and_then(|pos| arr.get(pos as usize))
                    })
            })
            .cloned();

        if let Some(sp) = matched_spec {
            let chosen_idx = sp
                .get("index")
                .and_then(|v| v.as_u64())
                .map(|n| n as u32)
                .unwrap_or(req_idx);
            let stage_nodes: Vec<String> = sp
                .get("nodes")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|n| {
                            n.as_str()
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(String::from)
                                .or_else(|| n.as_u64().map(|x| x.to_string()))
                        })
                        .collect()
                })
                .filter(|v: &Vec<String>| !v.is_empty())
                .unwrap_or_else(|| {
                    sp.get("passiveNodeIds")
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|n| n.as_u64().map(|x| x.to_string()))
                                .collect()
                        })
                        .unwrap_or_default()
                });

            let name_map = rt.get_node_names();
            let mut resolved_names = serde_json::Map::new();
            for nk in &stage_nodes {
                if let Some(nm) = name_map.get(nk) {
                    resolved_names.insert(nk.clone(), Value::String(nm.clone()));
                }
            }

            obj.insert("activeSpecIndex".to_string(), json!(chosen_idx));
            if let Some(title) = sp
                .get("title")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                obj.insert("specTitle".to_string(), Value::String(title.to_string()));
            }
            if let Some(tv) = sp
                .get("treeVersion")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                obj.insert("treeVersion".to_string(), Value::String(tv.to_string()));
            }
            obj.insert("nodeCount".to_string(), json!(stage_nodes.len()));
            obj.insert("nodes".to_string(), json!(stage_nodes));
            obj.insert("nodeNames".to_string(), Value::Object(resolved_names));
            obj.insert(
                "passiveWeaponSets".to_string(),
                sp.get("passiveWeaponSets")
                    .cloned()
                    .unwrap_or_else(|| json!({})),
            );
            obj.insert(
                "attributeOverrides".to_string(),
                sp.get("attributeOverrides")
                    .cloned()
                    .unwrap_or_else(|| json!({})),
            );

            if let Some(jewel_catalog) = obj
                .get("allJewelsByItemId")
                .and_then(|v| v.as_object())
                .cloned()
            {
                let mut next_jewels = serde_json::Map::new();
                if let Some(sock_map) = sp.get("jewelSocketItems").and_then(|v| v.as_object()) {
                    for (node_id, item_id_val) in sock_map {
                        let iid_key = item_id_val
                            .as_u64()
                            .map(|n| n.to_string())
                            .or_else(|| item_id_val.as_str().map(String::from));
                        if let Some(ref k) = iid_key {
                            if let Some(mut j_obj) = jewel_catalog.get(k).cloned() {
                                if let Some(jo) = j_obj.as_object_mut() {
                                    jo.insert(
                                        "slotName".to_string(),
                                        Value::String(format!("Jewel {node_id}")),
                                    );
                                }
                                next_jewels.insert(node_id.clone(), j_obj);
                            }
                        }
                    }
                }
                obj.insert("targetJewels".to_string(), Value::Object(next_jewels));
            }
            changed = true;
        }
    }

    if let Some(req_sid) = skill_set_id.map(str::trim).filter(|s| !s.is_empty()) {
        let matched_ss = obj
            .get("skillSets")
            .and_then(|v| v.as_array())
            .and_then(|arr| {
                arr.iter().find(|ss| {
                    ss.get("id")
                        .and_then(|v| {
                            v.as_str()
                                .map(String::from)
                                .or_else(|| v.as_u64().map(|n| n.to_string()))
                        })
                        .as_deref()
                        == Some(req_sid)
                })
            })
            .cloned();
        if let Some(ss) = matched_ss {
            obj.insert(
                "activeSkillSetId".to_string(),
                Value::String(req_sid.to_string()),
            );
            obj.insert(
                "skills".to_string(),
                ss.get("skills").cloned().unwrap_or_else(|| json!([])),
            );
            changed = true;
        }
    }

    if let Some(req_iid) = item_set_id.map(str::trim).filter(|s| !s.is_empty()) {
        let matched_is = obj
            .get("itemSets")
            .and_then(|v| v.as_array())
            .and_then(|arr| {
                arr.iter().find(|is| {
                    is.get("id")
                        .and_then(|v| {
                            v.as_str()
                                .map(String::from)
                                .or_else(|| v.as_u64().map(|n| n.to_string()))
                        })
                        .as_deref()
                        == Some(req_iid)
                })
            })
            .cloned();
        if let Some(is) = matched_is {
            obj.insert(
                "activeItemSetId".to_string(),
                Value::String(req_iid.to_string()),
            );
            obj.insert(
                "targetItems".to_string(),
                is.get("items").cloned().unwrap_or_else(|| json!([])),
            );
            obj.insert(
                "targetAnoint".to_string(),
                is.get("anoint").cloned().unwrap_or(Value::Null),
            );
            changed = true;
        }
    }

    changed
}

fn is_imported_gear_source(v: &Value) -> bool {
    let Some(src) = v.get("source").and_then(|s| s.as_str()) else {
        return false;
    };
    let lo = src.trim().to_ascii_lowercase();
    lo == "pob2-import"
        || lo == "starter"
        || lo == "ggg-oauth"
        || lo == "ggg-character-json"
        || lo.starts_with("starter:")
        || lo.starts_with("pob2-")
        || lo.starts_with("ggg-")
        || lo.starts_with("ggg ")
        || lo.ends_with(".xml")
}

pub(super) async fn api_pob_import(State(rt): State<SharedRuntime>, Json(body): Json<Value>) -> Json<Value> {
    if body.get("clear").and_then(|v| v.as_bool()).unwrap_or(false) {
        if let Ok(mut live) = rt.live.write() {
            live.pob_import = None;
            live.custom_skills = None;
            live.pob_config = None;
            live.equipped_gear.retain(|_, v| !is_imported_gear_source(v));
            if live
                .equipped_xbow
                .as_ref()
                .map(is_imported_gear_source)
                .unwrap_or(false)
            {
                live.equipped_xbow = None;
            }
            live.character.allocated_node_ids.clear();
            live.character.allocated_count = None;
            live.character.asc_allocated_count = 0;
        }
        if let Ok(mut cfg) = rt.pob_config.write() {
            *cfg = None;
        }
        let rev = rt.bump_state_rev();
        rt.save_live_state(true);
        if rt.pob_engine.status().ready {
            let rt_bg = rt.clone();
            let _ = tokio::task::spawn_blocking(move || sync_live_to_pob(&rt_bg, true)).await;
        }
        return Json(json!({ "ok": true, "cleared": true, "stateRev": rev }));
    }

    let code = body
        .get("code")
        .or_else(|| body.get("raw"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    let (select_spec_index, select_skill_set_id, select_item_set_id) =
        parse_stage_selectors_from_value(&body);
    let has_stage_selection = select_spec_index.is_some()
        || select_skill_set_id.is_some()
        || select_item_set_id.is_some();

    // Stage switching on My Character: rewrite stored sourceCode active sets and re-import cleanly.
    if code.is_empty() && has_stage_selection {
        let source_code_opt = rt.live.read().ok().and_then(|l| {
            l.pob_import
                .as_ref()
                .and_then(|p| p.get("sourceCode"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
        });
        let Some(source_code) = source_code_opt else {
            return Json(json!({
                "ok": false,
                "error": "No imported PoB2 character with switchable source code is currently loaded. Re-import your PoB2 code to enable stage switching."
            }));
        };
        let rewritten = match crate::pob::rewrite_pob_code_active_sets(
            &source_code,
            select_spec_index,
            select_skill_set_id.as_deref(),
            select_item_set_id.as_deref(),
        ) {
            Ok(rw) => rw,
            Err(err) => return Json(json!({ "ok": false, "error": err })),
        };
        return Json(apply_pob_import_code(&rt, &rewritten, None).await);
    }

    if !code.is_empty()
        && has_stage_selection
        && !crate::pob::is_ggg_character_json(code)
        && crate::pob::normalize_build_site_url(code).is_none()
    {
        if let Ok(rewritten) = crate::pob::rewrite_pob_code_active_sets(
            code,
            select_spec_index,
            select_skill_set_id.as_deref(),
            select_item_set_id.as_deref(),
        ) {
            return Json(apply_pob_import_code(&rt, &rewritten, None).await);
        }
    }

    Json(apply_pob_import_code(&rt, code, None).await)
}

pub(super) async fn api_pob_target(State(rt): State<SharedRuntime>, Json(body): Json<Value>) -> Json<Value> {
    if body.get("clear").and_then(|v| v.as_bool()).unwrap_or(false) {
        if let Ok(mut live) = rt.live.write() {
            live.target_pob_import = None;
        }
        let rev = rt.bump_state_rev();
        rt.save_live_state(true);
        return Json(json!({ "ok": true, "cleared": true, "stateRev": rev }));
    }

    let code = body
        .get("code")
        .or_else(|| body.get("raw"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    let (select_spec_index, select_skill_set_id, select_item_set_id) =
        parse_stage_selectors_from_value(&body);
    let has_stage_selection = select_spec_index.is_some()
        || select_skill_set_id.is_some()
        || select_item_set_id.is_some();

    // Stage selection update against existing Target Build (Specs / SkillSets / ItemSets)
    if code.is_empty() && has_stage_selection {
        let existing_opt = rt
            .live
            .read()
            .ok()
            .and_then(|l| l.target_pob_import.clone());
        let Some(mut target) = existing_opt else {
            return Json(json!({
                "ok": false,
                "error": "No Target Build is currently loaded."
            }));
        };

        apply_target_stage_selection(
            &rt,
            &mut target,
            select_spec_index,
            select_skill_set_id.as_deref(),
            select_item_set_id.as_deref(),
        );

        if let Ok(mut live) = rt.live.write() {
            live.target_pob_import = Some(target.clone());
        }
        let rev = rt.bump_state_rev();
        rt.save_live_state(true);
        if let Some(obj) = target.as_object_mut() {
            obj.insert("stateRev".to_string(), json!(rev));
        }
        return Json(target);
    }

    let mut decoded = crate::pob::decode_pob2_target_readonly(&rt, code).await;
    if decoded.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        if has_stage_selection {
            apply_target_stage_selection(
                &rt,
                &mut decoded,
                select_spec_index,
                select_skill_set_id.as_deref(),
                select_item_set_id.as_deref(),
            );
        }
        if let Ok(mut live) = rt.live.write() {
            live.target_pob_import = Some(decoded.clone());
        }
        let rev = rt.bump_state_rev();
        rt.save_live_state(true);
        if let Some(obj) = decoded.as_object_mut() {
            obj.insert("stateRev".to_string(), json!(rev));
        }
    }
    Json(decoded)
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct StarterBuildsQuery {
    #[serde(default)]
    class: Option<String>,
    #[serde(default)]
    archetype: Option<String>,
    #[serde(default)]
    q: Option<String>,
    #[serde(default)]
    include_payload: Option<String>,
}

pub(super) async fn api_starter_builds(Query(q): Query<StarterBuildsQuery>) -> Json<Value> {
    let include_payload = q
        .include_payload
        .as_deref()
        .map(|s| {
            let t = s.trim();
            t == "1" || t.eq_ignore_ascii_case("true") || t.eq_ignore_ascii_case("yes")
        })
        .unwrap_or(false);
    Json(crate::starter_catalog::list_starter_builds(
        q.class.as_deref(),
        q.archetype.as_deref(),
        q.q.as_deref(),
        include_payload,
    ))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct ApplyStarterBuildBody {
    #[serde(default, alias = "starterId")]
    id: String,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    select_spec_index: Option<Value>,
    #[serde(default)]
    select_skill_set_id: Option<Value>,
    #[serde(default)]
    select_item_set_id: Option<Value>,
    #[serde(default)]
    activate_guide: Option<bool>,
}

fn starter_guide_target_skills_and_bundle(
    guide: Option<&GuidePack>,
) -> (Vec<PobImportedSkillGroup>, Value) {
    let Some(g) = guide else {
        return (Vec::new(), Value::Null);
    };
    if g.pob_share_code.trim().is_empty() {
        return (Vec::new(), Value::Null);
    }
    let bundle = crate::pob::extract_target_bundle_from_share_code_sync(&g.pob_share_code);
    if bundle.is_null() {
        return (Vec::new(), Value::Null);
    }
    let skills = bundle
        .get("skills")
        .and_then(|v| serde_json::from_value::<Vec<PobImportedSkillGroup>>(v.clone()).ok())
        .unwrap_or_default();
    (skills, bundle)
}

fn activate_guide_pack_if_exists(rt: &AppRuntime, guide_id: &str) -> Option<String> {
    let gid = guide_id.trim();
    if gid.is_empty() {
        return None;
    }
    let guides_dir = crate::paths::guides_dir(&rt.paths);
    GuideRegistry::load_by_id(gid, &guides_dir)?;

    let new_profile = if gid == BUNDLED_ARC_GUIDE_ID {
        "arc_v2_merc".to_string()
    } else {
        format!("guide:{gid}")
    };
    if let Ok(mut cfg) = rt.config.write() {
        cfg.active_guide_id = Some(gid.to_string());
        cfg.active_profile = Some(new_profile);
    }
    rt.save_config();
    rt.reload_active_guide();
    if let Ok(mut tc) = rt.tree_atlas_cache.write() {
        *tc = None;
    }
    Some(gid.to_string())
}

pub(super) async fn api_starter_builds_apply(
    State(rt): State<SharedRuntime>,
    Json(body): Json<ApplyStarterBuildBody>,
) -> Json<Value> {
    let requested_id = body.id.trim();
    if requested_id.is_empty() {
        return Json(json!({ "ok": false, "error": "Missing starter build id" }));
    }
    let Some(entry) = crate::starter_catalog::get_starter_build(requested_id) else {
        return Json(json!({
            "ok": false,
            "error": format!("Starter build '{}' not found", requested_id)
        }));
    };

    let mode = match body
        .mode
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "" | "target" => "target",
        "character" | "mycharacter" | "live" => "character",
        other => {
            return Json(json!({
                "ok": false,
                "starterId": entry.id,
                "error": format!("Unsupported mode '{}' (expected 'target' or 'character')", other)
            }));
        }
    };

    let select_spec_index = parse_opt_u32_val(body.select_spec_index.as_ref());
    let select_skill_set_id = parse_opt_id_val(body.select_skill_set_id.as_ref());
    let select_item_set_id = parse_opt_id_val(body.select_item_set_id.as_ref());
    let has_stage_selection = select_spec_index.is_some()
        || select_skill_set_id.is_some()
        || select_item_set_id.is_some();
    let activate_guide = body.activate_guide.unwrap_or(false);

    if mode == "character" {
        let payload = if has_stage_selection {
            match crate::pob::rewrite_pob_code_active_sets(
                &entry.payload,
                select_spec_index,
                select_skill_set_id.as_deref(),
                select_item_set_id.as_deref(),
            ) {
                Ok(rw) => rw,
                Err(err) => {
                    return Json(json!({
                        "ok": false,
                        "mode": "character",
                        "starterId": entry.id,
                        "error": err,
                    }));
                }
            }
        } else {
            entry.payload.clone()
        };

        let source_label = format!("starter:{}", entry.id);
        let mut imported = apply_pob_import_code(&rt, &payload, Some(&source_label)).await;
        if !imported
            .get("ok")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
        {
            return Json(json!({
                "ok": false,
                "mode": "character",
                "starterId": entry.id,
                "error": imported
                    .get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Failed to apply starter build to My Character"),
            }));
        }

        let activated_guide_id = if activate_guide {
            entry
                .guide_pack_id
                .as_deref()
                .and_then(|gid| activate_guide_pack_if_exists(&rt, gid))
        } else {
            None
        };

        let rev = if activated_guide_id.is_some() {
            let next_rev = rt.bump_state_rev();
            if let Some(obj) = imported.as_object_mut() {
                obj.insert("stateRev".to_string(), json!(next_rev));
            }
            next_rev
        } else {
            imported
                .get("stateRev")
                .and_then(|v| v.as_u64())
                .unwrap_or_else(|| rt.current_state_rev())
        };

        return Json(json!({
            "ok": true,
            "mode": "character",
            "starterId": entry.id,
            "starterName": entry.name,
            "activatedGuideId": activated_guide_id,
            "stateRev": rev,
            "character": imported,
        }));
    }

    // Default mode == "target": read-only decode -> optional stage selection -> live.target_pob_import
    let mut target = crate::pob::decode_pob2_target_readonly(&rt, &entry.payload).await;
    if !target.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        return Json(json!({
            "ok": false,
            "mode": "target",
            "starterId": entry.id,
            "error": target
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("Failed to decode starter build payload"),
        }));
    }

    if has_stage_selection {
        apply_target_stage_selection(
            &rt,
            &mut target,
            select_spec_index,
            select_skill_set_id.as_deref(),
            select_item_set_id.as_deref(),
        );
    }
    if let Some(obj) = target.as_object_mut() {
        obj.insert("starterId".to_string(), Value::String(entry.id.clone()));
        obj.insert("starterName".to_string(), Value::String(entry.name.clone()));
    }

    if let Ok(mut live) = rt.live.write() {
        live.target_pob_import = Some(target.clone());
    }
    let activated_guide_id = if activate_guide {
        entry
            .guide_pack_id
            .as_deref()
            .and_then(|gid| activate_guide_pack_if_exists(&rt, gid))
    } else {
        None
    };

    let rev = rt.bump_state_rev();
    rt.save_live_state(true);
    if let Some(obj) = target.as_object_mut() {
        obj.insert("stateRev".to_string(), json!(rev));
    }

    let mut resp = json!({
        "ok": true,
        "mode": "target",
        "starterId": entry.id,
        "starterName": entry.name,
        "activatedGuideId": activated_guide_id,
        "stateRev": rev,
        "target": target,
    });
    if activated_guide_id.is_some() {
        let guide = rt.active_guide_clone();
        let (target_skills, target_bundle) =
            starter_guide_target_skills_and_bundle(guide.as_ref());
        if let Some(obj) = resp.as_object_mut() {
            obj.insert("guide".to_string(), json!(guide));
            obj.insert("targetSkills".to_string(), json!(target_skills));
            obj.insert("targetBundle".to_string(), target_bundle);
        }
    }

    Json(resp)
}

pub(super) async fn api_sync_status(State(rt): State<SharedRuntime>) -> Json<Value> {
    let log_opt = rt.client_log.read().ok().and_then(|g| g.clone());
    let (log_found, log_path, log_size) = match log_opt {
        Some(ref p) => {
            let sz = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
            (p.is_file(), p.to_string_lossy().into_owned(), sz)
        }
        None => (false, String::new(), 0),
    };

    let pob_st = rt.pob_engine.status();
    let sheet_opt = rt
        .pob_engine
        .cached_sheet()
        .or_else(|| rt.live.read().ok().and_then(|l| l.pob_calc.clone()));

    let (
        gear_count,
        skill_count,
        allocated_count,
        total_passive_points,
        char_name,
        char_class,
        char_level,
    ) = rt
        .live
        .read()
        .map(|l| {
            let gc = if !l.equipped_gear.is_empty() {
                l.equipped_gear.len()
            } else {
                sheet_opt
                    .as_ref()
                    .map(|s| s.equipped_slots.len())
                    .unwrap_or(0)
            };
            let sc = l
                .custom_skills
                .as_ref()
                .map(|v| v.len())
                .unwrap_or_else(|| sheet_opt.as_ref().map(|s| s.skills.len()).unwrap_or(0));
            let ac = l
                .character
                .allocated_count
                .unwrap_or_else(|| sheet_opt.as_ref().map(|s| s.allocated_passives as i32).unwrap_or(0));
            (
                gc,
                sc,
                ac,
                l.character.total_passive_points,
                l.character.name.clone(),
                l.character.class.clone(),
                l.character.level,
            )
        })
        .unwrap_or_default();

    let active_profile = rt.resolve_active_profile();
    let active_league = rt.active_league();
    let state_rev = rt.current_state_rev();

    let (
        oauth_cfg,
        watch_enabled,
        watch_custom,
        configured_profile,
        active_guide_id,
        waystone_profile,
        default_map_cost_ex,
    ) = rt
        .config
        .read()
        .map(|c| {
            (
                c.oauth.clone(),
                c.pob_auto_watch,
                c.custom_pob_watch_path.clone(),
                c.active_profile.clone(),
                c.active_guide_id.clone(),
                c.waystone_profile.clone(),
                c.default_map_cost_ex,
            )
        })
        .unwrap_or_else(|_| {
            (
                crate::oauth::OAuthConfig::default(),
                false,
                None,
                None,
                None,
                WaystoneProfileConfig::default(),
                2.0,
            )
        });

    let tok_path = rt.oauth_token_path();
    let mut oauth_st = crate::oauth::oauth_status(&oauth_cfg, &tok_path);
    let pending_url = rt.oauth_pending_login.lock().ok().and_then(|g| g.clone());
    if let Some(obj) = oauth_st.as_object_mut() {
        obj.insert("loginPending".to_string(), json!(pending_url.is_some()));
        if let Some(u) = pending_url {
            obj.insert("pendingAuthorizeUrl".to_string(), json!(u));
        }
    }

    let watch_custom_bg = watch_custom.clone();
    let discovery = tokio::task::spawn_blocking(move || {
        crate::pob_watcher::PobWatcherState::discover_pob_paths_with_custom(
            watch_custom_bg.as_deref().map(std::path::Path::new),
        )
    })
    .await
    .unwrap_or_else(|_| json!({ "ok": false }));

    let clipboard_candidate = rt
        .clipboard_pob_candidate
        .lock()
        .ok()
        .and_then(|g| g.clone());

    let wep_type = sheet_opt
        .as_ref()
        .and_then(|s| s.equipped_slots.get("Weapon 1"))
        .map(|sl| sl.item_type.clone());
    let dynamic_vendor_regex = dynamic_vendor_regex_for_class(&char_class, wep_type.as_deref());

    Json(json!({
        "ok": true,
        "clientLog": {
            "found": log_found,
            "path": log_path,
            "size": log_size,
        },
        "pobEngine": {
            "ready": pob_st.ready,
            "booting": pob_st.booting,
            "treeVersion": pob_st.tree_version,
            "pobCommit": pob_st.pob_commit,
            "reloadGen": pob_st.reload_gen,
            "error": pob_st.error,
        },
        "gearCount": gear_count,
        "skillCount": skill_count,
        "allocatedCount": allocated_count,
        "totalPassivePoints": total_passive_points,
        "characterName": char_name,
        "characterClass": char_class,
        "characterLevel": char_level,
        "activeProfile": active_profile,
        "configuredProfile": configured_profile,
        "activeGuideId": active_guide_id,
        "waystoneProfile": waystone_profile,
        "defaultMapCostEx": default_map_cost_ex,
        "activeLeague": active_league,
        "stateRev": state_rev,
        "oauth": oauth_st,
        "pobWatcher": {
            "enabled": watch_enabled,
            "customPath": watch_custom,
            "buildDirs": discovery.get("buildDirs").cloned().unwrap_or_else(|| json!([])),
            "apiResponseFiles": discovery.get("apiResponseFiles").cloned().unwrap_or_else(|| json!([])),
            "xmlBuildCount": discovery.get("xmlBuildCount").cloned().unwrap_or_else(|| json!(0)),
            "latestXmlBuild": discovery.get("latestXmlBuild").cloned().unwrap_or(Value::Null),
            "latestValidApiJson": discovery.get("latestValidApiJson").cloned().unwrap_or(Value::Null),
            "oneDriveDetected": discovery.get("oneDriveDetected").cloned().unwrap_or_else(|| json!(false)),
        },
        "clipboardPobCandidate": clipboard_candidate,
        "dynamicVendorRegex": dynamic_vendor_regex
    }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct ProfilePostBody {
    #[serde(default)]
    active_profile: Option<String>,
}

pub(super) async fn api_post_profile(
    State(rt): State<SharedRuntime>,
    Json(body): Json<ProfilePostBody>,
) -> Json<Value> {
    let cleaned = body
        .active_profile
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("auto"))
        .map(|s| match s.to_ascii_lowercase().as_str() {
            "arc_v2_merc" | "arc" | "merc" => "arc_v2_merc".to_string(),
            "imported" => "imported".to_string(),
            "freeform" | "universal" => "freeform".to_string(),
            _ => s.chars().take(48).collect::<String>(),
        });

    if let Ok(mut cfg) = rt.config.write() {
        cfg.active_profile = cleaned.clone();
        match cleaned.as_deref() {
            Some("arc_v2_merc") => {
                cfg.active_guide_id = Some(BUNDLED_ARC_GUIDE_ID.to_string());
            }
            Some("freeform") | None => {
                cfg.active_guide_id = None;
            }
            Some("imported") => {
                // Preserve any custom community Guide Pack (e.g. a custom Infernalist guide) when
                // importing a character so Guide Pack + Imported Character diff works seamlessly!
                if cfg.active_guide_id.as_deref() == Some(BUNDLED_ARC_GUIDE_ID) {
                    cfg.active_guide_id = None;
                }
            }
            Some(s) if s.starts_with("guide:") => {
                let gid = s["guide:".len()..].trim();
                cfg.active_guide_id = if gid.is_empty() {
                    None
                } else {
                    Some(gid.to_string())
                };
            }
            _ => {}
        }
    }
    rt.save_config();
    rt.reload_active_guide();
    if let Ok(mut tc) = rt.tree_atlas_cache.write() {
        *tc = None;
    }
    let rev = rt.bump_state_rev();
    let resolved = rt.resolve_active_profile();
    let active_guide_id = rt.config.read().ok().and_then(|c| c.active_guide_id.clone());

    Json(json!({
        "ok": true,
        "activeProfile": resolved,
        "configuredProfile": cleaned,
        "activeGuideId": active_guide_id,
        "stateRev": rev
    }))
}

pub(super) async fn api_clipboard_pob_dismiss(State(rt): State<SharedRuntime>) -> Json<Value> {
    if let Ok(mut cand) = rt.clipboard_pob_candidate.lock() {
        *cand = None;
    }
    Json(json!({ "ok": true, "dismissed": true }))
}

pub(super) async fn api_import_character_json(
    State(rt): State<SharedRuntime>,
    Json(body): Json<Value>,
) -> Json<Value> {
    let json_str = if let Some(s) = body
        .get("json")
        .or_else(|| body.get("raw"))
        .and_then(|v| v.as_str())
    {
        s.to_string()
    } else if body.get("character").is_some() {
        body.to_string()
    } else {
        return Json(json!({
            "ok": false,
            "error": "Expected `{ \"json\": \"...\" }` or a GGG Character API `{ \"character\": {...} }` JSON object."
        }));
    };
    Json(apply_character_json_import(&rt, json_str, Some("manual-json")).await)
}

pub(super) async fn api_oauth_status(State(rt): State<SharedRuntime>) -> Json<Value> {
    let oauth_cfg = rt
        .config
        .read()
        .map(|c| c.oauth.clone())
        .unwrap_or_default();
    let tok_path = rt.oauth_token_path();
    let mut st = crate::oauth::oauth_status(&oauth_cfg, &tok_path);
    let pending_url = rt.oauth_pending_login.lock().ok().and_then(|g| g.clone());
    if let Some(obj) = st.as_object_mut() {
        obj.insert("loginPending".to_string(), json!(pending_url.is_some()));
        if let Some(u) = pending_url {
            obj.insert("pendingAuthorizeUrl".to_string(), json!(u));
        }
    }
    Json(st)
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct OAuthConfigBody {
    #[serde(default)]
    client_id: Option<String>,
    #[serde(default)]
    redirect_port: Option<u16>,
}

pub(super) async fn api_oauth_config(
    State(rt): State<SharedRuntime>,
    Json(body): Json<OAuthConfigBody>,
) -> Json<Value> {
    let next_cid = match body.client_id {
        Some(ref raw) if !raw.trim().is_empty() => match crate::oauth::validate_client_id(raw) {
            Ok(valid) => Some(valid),
            Err(err) => {
                return Json(json!({
                    "ok": false,
                    "error": err,
                    "registrationGuide": crate::oauth::REGISTRATION_GUIDE_PATH
                }));
            }
        },
        _ => None,
    };

    let oauth_cfg = {
        let mut cfg = rt.config.write().unwrap();
        cfg.oauth.client_id = next_cid;
        if let Some(port) = body.redirect_port.filter(|&p| p >= 1024) {
            cfg.oauth.redirect_port = port;
        }
        cfg.oauth.clone()
    };
    rt.save_config();
    rt.bump_state_rev();
    let tok_path = rt.oauth_token_path();
    Json(crate::oauth::oauth_status(&oauth_cfg, &tok_path))
}

pub(super) async fn api_oauth_login(
    State(rt): State<SharedRuntime>,
    raw_body: axum::body::Bytes,
) -> Json<Value> {
    let parsed: Option<Value> = if raw_body.iter().all(|b| b.is_ascii_whitespace()) {
        None
    } else {
        serde_json::from_slice(&raw_body).ok()
    };
    let open_browser = parsed
        .as_ref()
        .and_then(|v| v.get("openBrowser").and_then(|b| b.as_bool()))
        .unwrap_or(true);

    let oauth_cfg = rt
        .config
        .read()
        .map(|c| c.oauth.clone())
        .unwrap_or_default();
    let Some(client_id) = crate::oauth::resolve_client_id(&oauth_cfg) else {
        return Json(json!({
            "ok": false,
            "configured": false,
            "registrationGuide": crate::oauth::REGISTRATION_GUIDE_PATH,
            "error": format!(
                "GGG OAuth Client ID is not configured. See {} to register Omen with oauth@grindinggear.com.",
                crate::oauth::REGISTRATION_GUIDE_PATH
            )
        }));
    };

    let mut ports: Vec<u16> = Vec::new();
    if oauth_cfg.redirect_port >= 1024 {
        ports.push(oauth_cfg.redirect_port);
    }
    for &p in crate::oauth::FALLBACK_REDIRECT_PORTS {
        if !ports.contains(&p) {
            ports.push(p);
        }
    }

    let tok_path = rt.oauth_token_path();
    match crate::oauth::start_pkce_login_with_ports(client_id, tok_path, &ports).await {
        Ok((auth_url, handle)) => {
            if let Ok(mut pending) = rt.oauth_pending_login.lock() {
                *pending = Some(auth_url.clone());
            }
            let opened_browser = if open_browser {
                win32_bridge::open_external_url(&auth_url)
            } else {
                false
            };
            let rt_bg = rt.clone();
            tokio::spawn(async move {
                let res = handle.await;
                if let Ok(mut pending) = rt_bg.oauth_pending_login.lock() {
                    *pending = None;
                }
                let now_ms = AppRuntime::now_ms();
                match res {
                    Ok(Ok(tok)) => {
                        rt_bg.bump_state_rev();
                        if let Ok(mut hud) = rt_bg.hud.write() {
                            let who = tok.username.as_deref().unwrap_or("GGG Account");
                            hud.toast_text = format!("Connected Path of Exile OAuth ({who})!");
                            hud.toast_color = "#34D399".to_string();
                            hud.toast_expires_at = now_ms + 5000;
                            hud.force_visible_until = hud.force_visible_until.max(now_ms + 5000);
                        }
                    }
                    Ok(Err(err)) => {
                        if let Ok(mut hud) = rt_bg.hud.write() {
                            hud.toast_text = format!("OAuth login cancelled/failed: {err}");
                            hud.toast_color = "#F87171".to_string();
                            hud.toast_expires_at = now_ms + 5000;
                        }
                    }
                    Err(_) => {}
                }
            });
            Json(json!({
                "ok": true,
                "authorizeUrl": auth_url,
                "loginPending": true,
                "openedBrowser": opened_browser
            }))
        }
        Err(err) => Json(json!({ "ok": false, "error": err })),
    }
}

pub(super) async fn api_oauth_logout(State(rt): State<SharedRuntime>) -> Json<Value> {
    let tok_path = rt.oauth_token_path();
    crate::oauth::logout_token(&tok_path);
    if let Ok(mut pending) = rt.oauth_pending_login.lock() {
        *pending = None;
    }
    rt.bump_state_rev();
    let oauth_cfg = rt
        .config
        .read()
        .map(|c| c.oauth.clone())
        .unwrap_or_default();
    Json(json!({
        "ok": true,
        "loggedOut": true,
        "status": crate::oauth::oauth_status(&oauth_cfg, &tok_path)
    }))
}

async fn resolve_valid_oauth_creds(rt: &AppRuntime) -> Result<(String, String), String> {
    let oauth_cfg = rt
        .config
        .read()
        .map(|c| c.oauth.clone())
        .unwrap_or_default();
    let client_id = crate::oauth::resolve_client_id(&oauth_cfg).ok_or_else(|| {
        format!(
            "GGG OAuth Client ID is not configured. See {}.",
            crate::oauth::REGISTRATION_GUIDE_PATH
        )
    })?;
    let tok_path = rt.oauth_token_path();
    let mut token = crate::oauth::load_stored_token(&tok_path)
        .ok_or_else(|| "Not signed in to GGG OAuth — click Connect Account first.".to_string())?;
    if token.is_expired() {
        if let Some(ref refresh_tok) = token.refresh_token {
            token = crate::oauth::refresh_oauth_token(&client_id, refresh_tok, &tok_path).await?;
        } else {
            return Err("GGG OAuth session expired — please reconnect your account.".to_string());
        }
    }
    Ok((client_id, token.access_token))
}

pub(super) async fn api_oauth_characters(State(rt): State<SharedRuntime>) -> Json<Value> {
    let (client_id, access_token) = match resolve_valid_oauth_creds(&rt).await {
        Ok(c) => c,
        Err(err) => return Json(json!({ "ok": false, "error": err })),
    };
    match crate::oauth::fetch_poe2_characters(&client_id, &access_token).await {
        Ok(val) => {
            let chars = val
                .get("characters")
                .cloned()
                .unwrap_or_else(|| val.clone());
            Json(json!({ "ok": true, "characters": chars }))
        }
        Err(err) => Json(json!({ "ok": false, "error": err })),
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct OAuthImportBody {
    #[serde(default, alias = "name")]
    character_name: String,
}

pub(super) async fn api_oauth_import(
    State(rt): State<SharedRuntime>,
    Json(body): Json<OAuthImportBody>,
) -> Json<Value> {
    let name = body.character_name.trim().to_string();
    if name.is_empty() {
        return Json(json!({ "ok": false, "error": "Missing characterName" }));
    }
    let (client_id, access_token) = match resolve_valid_oauth_creds(&rt).await {
        Ok(c) => c,
        Err(err) => return Json(json!({ "ok": false, "error": err })),
    };
    let raw_json = match crate::oauth::fetch_poe2_character(&client_id, &access_token, &name).await {
        Ok(j) => j,
        Err(err) => return Json(json!({ "ok": false, "error": err })),
    };
    Json(
        apply_character_json_import(&rt, raw_json, Some(&format!("GGG OAuth ({name})"))).await,
    )
}

async fn build_pob_watcher_response(rt: &SharedRuntime) -> Value {
    let (enabled, explicit, custom_path) = rt
        .config
        .read()
        .map(|c| {
            (
                c.pob_auto_watch,
                c.pob_auto_watch_explicit,
                c.custom_pob_watch_path.clone(),
            )
        })
        .unwrap_or((false, false, None));
    let cp_clone = custom_path.clone();
    let (discovery, builds_val) = tokio::task::spawn_blocking(move || {
        let p = cp_clone.as_deref().map(std::path::Path::new);
        (
            crate::pob_watcher::PobWatcherState::discover_pob_paths_with_custom(p),
            crate::pob_watcher::PobWatcherState::list_local_builds(p),
        )
    })
    .await
    .unwrap_or_else(|_| (json!({ "ok": false }), json!({ "builds": [] })));

    json!({
        "ok": true,
        "enabled": enabled,
        "explicit": explicit,
        "customPath": custom_path,
        "builds": builds_val.get("builds").cloned().unwrap_or_else(|| json!([])),
        "buildDirs": discovery.get("buildDirs").cloned().unwrap_or_else(|| json!([])),
        "probedBuildDirs": discovery.get("probedBuildDirs").cloned().unwrap_or_else(|| json!([])),
        "apiResponseFiles": discovery.get("apiResponseFiles").cloned().unwrap_or_else(|| json!([])),
        "xmlBuildCount": discovery.get("xmlBuildCount").cloned().unwrap_or_else(|| json!(0)),
        "latestXmlBuild": discovery.get("latestXmlBuild").cloned().unwrap_or(Value::Null),
        "latestValidApiJson": discovery.get("latestValidApiJson").cloned().unwrap_or(Value::Null),
        "oneDriveDetected": discovery.get("oneDriveDetected").cloned().unwrap_or_else(|| json!(false)),
    })
}

pub(super) async fn api_pob_watcher_get(State(rt): State<SharedRuntime>) -> Json<Value> {
    Json(build_pob_watcher_response(&rt).await)
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct PobWatcherPostBody {
    #[serde(default)]
    enabled: Option<bool>,
    #[serde(default)]
    custom_path: Option<String>,
}

pub(super) async fn api_pob_watcher_post(
    State(rt): State<SharedRuntime>,
    Json(body): Json<PobWatcherPostBody>,
) -> Json<Value> {
    let custom_after = {
        let mut cfg = rt.config.write().unwrap();
        if let Some(en) = body.enabled {
            cfg.pob_auto_watch = en;
            cfg.pob_auto_watch_explicit = true;
        }
        if let Some(cp) = body.custom_path {
            let trimmed = cp.trim().to_string();
            cfg.custom_pob_watch_path = if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            };
        }
        cfg.custom_pob_watch_path.clone()
    };
    rt.save_config();

    let rt_seed = rt.clone();
    let _ = tokio::task::spawn_blocking(move || {
        if let Ok(mut w) = rt_seed.pob_watcher.lock() {
            w.reset();
            w.seed_existing(custom_after.as_deref().map(std::path::Path::new));
        }
    })
    .await;

    rt.bump_state_rev();
    Json(build_pob_watcher_response(&rt).await)
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct PobImportFileBody {
    #[serde(default)]
    path: String,
}

pub(super) async fn api_pob_import_file(
    State(rt): State<SharedRuntime>,
    Json(body): Json<PobImportFileBody>,
) -> Json<Value> {
    let raw_path = body.path.trim().to_string();
    if raw_path.is_empty() {
        return Json(json!({ "ok": false, "error": "Missing local build file path" }));
    }

    let p = std::path::PathBuf::from(&raw_path);
    let ext_lo = p
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if ext_lo != "xml" && ext_lo != "json" {
        return Json(json!({
            "ok": false,
            "error": "Only PoB2 `.xml` build files and `poe_api_response.json` character JSON files are supported."
        }));
    }

    let p_bg = p.clone();
    let read_res = tokio::task::spawn_blocking(move || {
        let meta = std::fs::metadata(&p_bg).map_err(|e| format!("Could not access file: {e}"))?;
        if !meta.is_file() {
            return Err("Selected path is not a file".to_string());
        }
        if meta.len() > 16 * 1024 * 1024 {
            return Err("Build file exceeds 16 MiB safety limit".to_string());
        }
        std::fs::read_to_string(&p_bg).map_err(|e| format!("Failed to read build file: {e}"))
    })
    .await
    .map_err(|e| format!("spawn_blocking error: {e}"))
    .and_then(|r| r);

    let content = match read_res {
        Ok(c) => c,
        Err(err) => return Json(json!({ "ok": false, "error": err })),
    };

    let file_name = p
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("local-build")
        .to_string();

    if ext_lo == "json" || crate::pob::is_ggg_character_json(&content) {
        Json(apply_character_json_import(&rt, content, Some(&file_name)).await)
    } else {
        Json(apply_pob_import_code(&rt, &content, Some(&file_name)).await)
    }
}
