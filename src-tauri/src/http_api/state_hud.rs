use super::active_class_and_weapon;
use super::gear_skills::quick_item_title;
use crate::build_loader::load_active_build;
use crate::chat_macros;
use crate::guide_pack::{GuidePack, BUNDLED_ARC_GUIDE_ID};
use crate::log_parser::{backfill_initial_log, poll_background_log, poll_clipboard, read_log_tail};
use crate::pob_engine::sync_live_to_pob;
use crate::poe_files::{
    backup_config_ini, get_config_health, read_overrides_state, write_overrides_file,
    FilterOverrides,
};
use crate::pricing::ensure_price_cache;
use crate::state::{is_merc_family_class, AppRuntime, SharedRuntime, WhisperEntry};
use crate::waystone;
use crate::win32_bridge;
use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::time::Duration;

fn build_f10_regex_ring(rt: &AppRuntime) -> Vec<(String, String)> {
    let (profile, user_slots) = rt
        .config
        .read()
        .map(|c| (c.waystone_profile.clone(), c.f10_regex_slots.clone()))
        .unwrap_or_default();
    let budget = profile.normalized_budget();
    let snap = rt.build_waystone_snapshot();
    let (cls, wep) = active_class_and_weapon(rt);

    // Slot 0: Live Class-Aware Vendor Regex strictly <= budget
    let vendor_compiled =
        waystone::compile_stash_regex("vendors", &profile, &snap, &cls, wep.as_deref(), budget);
    let vendor_label = if cls.trim().is_empty() {
        format!("Vendor Check ({}c)", budget)
    } else {
        format!("Vendor Check ({})", cls.trim())
    };
    let vendor_text = if !vendor_compiled.part1.is_empty() {
        vendor_compiled.part1
    } else {
        "\"ent sp|ack sp|st sp|um li\"".to_string()
    };

    // Slot 1: Live PoB2 Safe Waystone Regex strictly <= budget
    let waystone_compiled =
        waystone::compile_stash_regex("waystones", &profile, &snap, &cls, wep.as_deref(), budget);
    let waystone_text = if !waystone_compiled.part1.is_empty() {
        waystone_compiled.part1
    } else {
        "!\"less rec|not be l|no dam\"".to_string()
    };

    // Slot 2: Salvage Bench (50-char vs 250-char budget)
    let salvage_text = if budget <= 60 {
        "\"lity:|kets:\"".to_string()
    } else {
        "\"quality:|sockets:\"".to_string()
    };

    let mut ring: Vec<(String, String)> = vec![
        (vendor_label, vendor_text),
        (format!("Safe Waystones ({}c)", budget), waystone_text),
        ("Salvage Bench (Quality/Sockets)".to_string(), salvage_text),
    ];

    // Append user-pinned slots (capped cleanly at 6 total; never inject legacy Crossbow Hunter on non-Merc builds)
    let is_merc = rt.is_arc_merc_profile() || is_merc_family_class(&cls);
    for slot in user_slots.into_iter().take(6) {
        if ring.len() >= 6 {
            break;
        }
        let txt = slot.text.trim();
        if txt.is_empty() {
            continue;
        }
        let nm = slot.name.trim();
        if !is_merc && nm.eq_ignore_ascii_case("Crossbow Hunter") {
            continue;
        }
        if ring.iter().any(|(_, existing)| existing == txt) {
            continue;
        }
        let label = if nm.is_empty() {
            format!("Pinned Regex {}", ring.len() + 1)
        } else {
            nm.to_string()
        };
        ring.push((label, txt.to_string()));
    }

    ring
}

fn resolve_current_vendor_regex(rt: &AppRuntime) -> (String, String) {
    let ring = build_f10_regex_ring(rt);
    ring.into_iter()
        .next()
        .unwrap_or_else(|| ("Vendor Check".to_string(), "\"ent sp|um li\"".to_string()))
}

pub fn apply_action_value(rt: &AppRuntime, body: &Value) -> Value {
    let act = body["action"].as_str().unwrap_or("");
    let now_ms = AppRuntime::now_ms();

    match act {
        "cycle_regex" => {
            let ring = build_f10_regex_ring(rt);
            let prev_ms = rt.last_f10_press_ms.swap(now_ms, Ordering::SeqCst);
            let (vendor_pending, level, zone, area_code) = rt
                .live
                .read()
                .map(|l| {
                    (
                        l.character.vendor_check_pending,
                        l.character.level,
                        l.location.zone.clone(),
                        l.location.area_code.clone(),
                    )
                })
                .unwrap_or((false, 1, String::new(), String::new()));

            let elapsed_ms = if prev_ms > 0 {
                now_ms.saturating_sub(prev_ms)
            } else {
                i64::MAX
            };

            let idx = if elapsed_ms > 4000 {
                let acl = area_code.to_ascii_lowercase();
                let zl = zone.to_ascii_lowercase();
                let in_town = crate::log_parser::is_town_zone(&zone) || acl.ends_with("_town");
                let in_hideout_or_hub = zl.contains("hideout")
                    || zl.contains("ziggurat refuge")
                    || acl.starts_with("hideout")
                    || acl.contains("endgame_hub")
                    || acl.contains("refuge");

                let chosen = if vendor_pending || (in_town && level < 65) {
                    0
                } else if in_hideout_or_hub && level >= 65 {
                    1.min(ring.len().saturating_sub(1))
                } else {
                    0
                };
                rt.regex_index.store(chosen, Ordering::SeqCst);
                chosen
            } else {
                let cur = rt.regex_index.load(Ordering::SeqCst);
                let next = (cur + 1) % ring.len().max(1);
                rt.regex_index.store(next, Ordering::SeqCst);
                next
            };

            let (name, text) = ring
                .get(idx)
                .cloned()
                .unwrap_or_else(|| ("Vendor Check".to_string(), "\"ent sp|um li\"".to_string()));
            if idx == 0 {
                if let Ok(mut live) = rt.live.write() {
                    live.character.vendor_check_pending = false;
                }
            }
            win32_bridge::set_clipboard_text(&text);
            if let Ok(mut hud) = rt.hud.write() {
                hud.toast_text = format!(
                    "Copied regex [{}/{}]: {} (Ctrl+F -> Ctrl+V)",
                    idx + 1,
                    ring.len(),
                    name
                );
                hud.toast_color = "#38BDF8".to_string();
                hud.toast_expires_at = now_ms + 4000;
                hud.force_visible_until = now_ms + 4000;
            }
            json!({
                "ok": true,
                "index": idx,
                "total": ring.len(),
                "name": name,
                "text": text
            })
        }
        "copy_vendor_regex" => {
            let (name, text) = resolve_current_vendor_regex(rt);
            if let Ok(mut live) = rt.live.write() {
                live.character.vendor_check_pending = false;
            }
            win32_bridge::set_clipboard_text(&text);
            if let Ok(mut hud) = rt.hud.write() {
                hud.toast_text = format!("Copied: {}", name);
                hud.toast_color = "#38BDF8".to_string();
                hud.toast_expires_at = now_ms + 4000;
                hud.force_visible_until = now_ms + 4000;
            }
            json!({ "ok": true, "name": name, "text": text })
        }
        "mark_zone_done" => {
            if let Ok(mut q) = rt.pending_actions.lock() {
                q.push(json!({ "action": "mark_zone_done", "ts": now_ms }));
            }
            if let Ok(mut hud) = rt.hud.write() {
                hud.toast_text = "MARKED CURRENT ZONE BONUS DONE!".to_string();
                hud.toast_color = "#34D399".to_string();
                hud.toast_expires_at = now_ms + 3000;
                hud.force_visible_until = now_ms + 3500;
            }
            json!({ "ok": true })
        }
        "cycle_hud_mode" => {
            let (next_mode, move_mode) = {
                let mut hud = rt.hud.write().unwrap();
                let nm = match hud.hud_mode.as_str() {
                    "expanded" => "compact",
                    "compact" => "hidden",
                    _ => "expanded",
                };
                hud.hud_mode = nm.to_string();
                if nm == "hidden" {
                    hud.move_mode = false;
                    hud.toast_text.clear();
                    hud.toast_expires_at = 0;
                    hud.force_visible_until = 0;
                } else {
                    hud.toast_text = format!("HUD MODE: {}", nm.to_uppercase());
                    hud.toast_color = "#F5B942".to_string();
                    hud.toast_expires_at = now_ms + 2200;
                    hud.force_visible_until = now_ms + 2600;
                }
                (nm.to_string(), hud.move_mode)
            };
            if let Ok(mut cfg) = rt.config.write() {
                cfg.hud_mode = next_mode.clone();
            }
            if let Ok(mut q) = rt.pending_actions.lock() {
                q.push(json!({ "action": "set_hud_mode", "value": next_mode, "moveMode": move_mode, "ts": now_ms }));
            }
            rt.save_config();
            json!({ "ok": true, "hudMode": next_mode, "moveMode": move_mode })
        }
        "set_hud_mode" => {
            let requested = body
                .get("value")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_ascii_lowercase());
            let (next_mode, move_mode) = {
                let mut hud = rt.hud.write().unwrap();
                let nm = match requested.as_deref() {
                    Some("expanded") => "expanded",
                    Some("compact") => "compact",
                    Some("hidden") | Some("off") => "hidden",
                    _ => {
                        if hud.hud_mode == "hidden" {
                            "expanded"
                        } else {
                            "hidden"
                        }
                    }
                };
                hud.hud_mode = nm.to_string();
                if nm == "hidden" {
                    hud.move_mode = false;
                    hud.toast_text.clear();
                    hud.toast_expires_at = 0;
                    hud.force_visible_until = 0;
                } else {
                    hud.toast_text = format!("HUD OVERLAY: {}", nm.to_uppercase());
                    hud.toast_color = "#F5B942".to_string();
                    hud.toast_expires_at = now_ms + 2000;
                    hud.force_visible_until = now_ms + 2200;
                }
                (nm.to_string(), hud.move_mode)
            };
            if let Ok(mut cfg) = rt.config.write() {
                cfg.hud_mode = next_mode.clone();
            }
            if let Ok(mut q) = rt.pending_actions.lock() {
                q.push(json!({ "action": "set_hud_mode", "value": next_mode, "moveMode": move_mode, "ts": now_ms }));
            }
            rt.save_config();
            json!({ "ok": true, "hudMode": next_mode, "moveMode": move_mode })
        }
        "toggle_scan_mode" => {
            let new_val = {
                let mut hud = rt.hud.write().unwrap();
                let v = body.get("value").and_then(|v| v.as_bool()).unwrap_or(!hud.scan_mode);
                hud.scan_mode = v;
                hud.toast_text = if v {
                    "LOADOUT SCAN ON — Hover & Ctrl+C equipped gear or carved gems! (F6 when done)".to_string()
                } else {
                    "LOADOUT SCAN OFF — Back to Upgrade Compare Mode!".to_string()
                };
                hud.toast_color = if v { "#34D399".to_string() } else { "#38BDF8".to_string() };
                hud.toast_expires_at = now_ms + 4000;
                hud.force_visible_until = now_ms + 4000;
                v
            };
            if new_val {
                rt.reset_clipboard_dedup();
                rt.sweep_ring_toggle.store(false, Ordering::SeqCst);
                rt.sweep_charm_cursor.store(0, Ordering::SeqCst);
                rt.sweep_jewel_cursor.store(0, Ordering::SeqCst);
            } else {
                // Force immediate flush on next debounce tick if any F6 captures are pending recalc
                rt.sweep_last_capture_ms.store(0, Ordering::SeqCst);
            }
            if let Ok(mut q) = rt.pending_actions.lock() {
                q.push(json!({ "action": "set_scan_mode", "value": new_val, "ts": now_ms }));
            }
            json!({ "ok": true, "scanMode": new_val })
        }
        "toggle_move_mode" => {
            let new_val = {
                let mut hud = rt.hud.write().unwrap();
                let v = body.get("value").and_then(|v| v.as_bool()).unwrap_or(!hud.move_mode);
                hud.move_mode = v;
                if v {
                    hud.force_visible_until = now_ms + 300_000;
                }
                v
            };
            if let Ok(mut q) = rt.pending_actions.lock() {
                q.push(json!({ "action": "set_move_mode", "value": new_val, "ts": now_ms }));
            }
            json!({ "ok": true, "moveMode": new_val })
        }
        "set_overlay_pos" => {
            let raw_left = body.get("left").and_then(|v| v.as_f64());
            let raw_top = body.get("top").and_then(|v| v.as_f64());
            let valid = matches!(
                (raw_left, raw_top),
                (Some(l), Some(t)) if l.is_finite() && t.is_finite() && l > -10000.0 && t > -10000.0 && l < 20000.0 && t < 20000.0
            );
            let (left, top) = if valid { (raw_left, raw_top) } else { (None, None) };
            let lock = body.get("lock").and_then(|v| v.as_bool()).unwrap_or(false);
            {
                let mut hud = rt.hud.write().unwrap();
                if valid {
                    hud.overlay_left = left;
                    hud.overlay_top = top;
                }
                if lock {
                    hud.move_mode = false;
                }
                hud.force_visible_until = now_ms + 3000;
            }
            if valid {
                if let Ok(mut cfg) = rt.config.write() {
                    cfg.overlay_left = left;
                    cfg.overlay_top = top;
                }
                rt.save_config();
            }
            if lock {
                if let Ok(mut q) = rt.pending_actions.lock() {
                    q.push(json!({ "action": "set_move_mode", "value": false, "ts": now_ms }));
                }
            }
            json!({ "ok": true, "left": left, "top": top, "moveMode": !lock })
        }
        "set_autohide" => {
            let v = body.get("value").and_then(|v| v.as_bool()).unwrap_or(true);
            if let Ok(mut hud) = rt.hud.write() {
                hud.auto_hide = v;
                hud.toast_text = format!(
                    "AUTO-HIDE: {}",
                    if v { "ON (PoE 2 Only)" } else { "OFF (Always Visible)" }
                );
                hud.toast_color = "#38BDF8".to_string();
                hud.toast_expires_at = now_ms + 3000;
                hud.force_visible_until = now_ms + 3000;
            }
            if let Ok(mut cfg) = rt.config.write() {
                cfg.auto_hide = v;
            }
            rt.save_config();
            json!({ "ok": true, "autoHide": v })
        }
        "open_craft_lab" => {
            let raw_text = body
                .get("rawText")
                .or_else(|| body.get("raw"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let slot_name = body
                .get("slotName")
                .or_else(|| body.get("slot"))
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            if let Ok(mut q) = rt.pending_actions.lock() {
                q.push(json!({
                    "action": "open_craft_lab",
                    "rawText": raw_text,
                    "slotName": slot_name,
                    "ts": now_ms
                }));
            }
            if body.get("focus").and_then(|v| v.as_bool()).unwrap_or(true) {
                let _ = win32_bridge::focus_main_window();
            }
            json!({
                "ok": true,
                "action": "open_craft_lab",
                "slotName": slot_name,
                "ts": now_ms
            })
        }
        _ => json!({ "ok": false, "error": "Unknown action" }),
    }
}

pub(super) async fn api_status(State(rt): State<SharedRuntime>) -> Json<Value> {
    let log_opt = rt.client_log.read().ok().and_then(|g| g.clone());
    let (path_str, size, last_mod) = match log_opt {
        Some(ref p) => {
            let meta = std::fs::metadata(p).ok();
            let sz = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let mtime = meta
                .and_then(|m| m.modified().ok())
                .map(|t| DateTime::<Utc>::from(t).to_rfc3339())
                .unwrap_or_default();
            (p.to_string_lossy().into_owned(), sz, mtime)
        }
        None => (String::new(), 0, String::new()),
    };
    let league = rt.active_league();
    let pob_st = rt.pob_engine.status();
    let (move_mode, hud_mode) = rt
        .hud
        .read()
        .map(|h| (h.move_mode, h.hud_mode.clone()))
        .unwrap_or_else(|_| (false, "hidden".to_string()));
    Json(json!({
        "ok": true,
        "nativeRust": true,
        "version": concat!(env!("CARGO_PKG_VERSION"), "-omen-pob2"),
        "pobReady": pob_st.ready,
        "pobBooting": pob_st.booting,
        "reloadGen": pob_st.reload_gen,
        "usingUserOverride": pob_st.using_user_override,
        "moveMode": move_mode,
        "hudMode": hud_mode,
        "path": path_str,
        "clientLogFound": !path_str.is_empty(),
        "size": size,
        "lastModifiedUtc": last_mod,
        "poe2Dir": rt.paths.poe2_docs_dir.to_string_lossy(),
        "stateFile": rt.paths.state_path.to_string_lossy(),
        "league": league,
        "stateRev": rt.current_state_rev()
    }))
}

pub(super) async fn api_config_get(State(rt): State<SharedRuntime>) -> Json<Value> {
    let cfg = rt.config.read().map(|c| c.clone()).unwrap_or_default();
    let active_profile = rt.resolve_active_profile();
    Json(json!({
        "ok": true,
        "activeProfile": active_profile,
        "configuredProfile": cfg.active_profile,
        "activeGuideId": cfg.active_guide_id,
        "waystoneProfile": cfg.waystone_profile,
        "defaultMapCostEx": cfg.default_map_cost_ex,
        "f10RegexSlots": cfg.f10_regex_slots,
        "leagueOverride": cfg.league_override,
        "pobAutoWatch": cfg.pob_auto_watch,
        "pobAutoWatchExplicit": cfg.pob_auto_watch_explicit,
        "hudMode": cfg.hud_mode,
        "autoHide": cfg.auto_hide,
        "chatMacros": cfg.chat_macros
    }))
}

pub(super) async fn api_state(State(rt): State<SharedRuntime>) -> Json<Value> {
    let rev = rt.current_state_rev();
    let active_profile = rt.resolve_active_profile();
    let live = rt.live.read().unwrap().clone();
    let (active_guide_id, waystone_profile, default_map_cost_ex) = rt
        .config
        .read()
        .map(|c| {
            (
                c.active_guide_id.clone(),
                c.waystone_profile.clone(),
                c.default_map_cost_ex,
            )
        })
        .unwrap_or_default();
    let mut val = serde_json::to_value(live).unwrap_or_else(|_| json!({}));
    if let Some(obj) = val.as_object_mut() {
        obj.insert("stateRev".to_string(), json!(rev));
        obj.insert("activeProfile".to_string(), json!(active_profile));
        obj.insert("activeGuideId".to_string(), json!(active_guide_id));
        obj.insert("waystoneProfile".to_string(), json!(waystone_profile));
        obj.insert("defaultMapCostEx".to_string(), json!(default_map_cost_ex));
    }
    Json(val)
}

pub(super) async fn api_rescan(State(rt): State<SharedRuntime>) -> Json<Value> {
    let _ = poll_background_log(&rt);
    let _ = poll_clipboard(&rt);
    let bld = load_active_build(&rt);
    ensure_price_cache(&rt, false).await;
    rt.save_live_state(true);

    let rev = rt.current_state_rev();
    let active_profile = rt.resolve_active_profile();
    let (active_guide_id, waystone_profile, default_map_cost_ex) = rt
        .config
        .read()
        .map(|c| {
            (
                c.active_guide_id.clone(),
                c.waystone_profile.clone(),
                c.default_map_cost_ex,
            )
        })
        .unwrap_or_default();
    let mut st_val = serde_json::to_value(rt.live.read().unwrap().clone()).unwrap_or_else(|_| json!({}));
    if let Some(obj) = st_val.as_object_mut() {
        obj.insert("stateRev".to_string(), json!(rev));
        obj.insert("activeProfile".to_string(), json!(active_profile));
        obj.insert("activeGuideId".to_string(), json!(active_guide_id));
        obj.insert("waystoneProfile".to_string(), json!(waystone_profile));
        obj.insert("defaultMapCostEx".to_string(), json!(default_map_cost_ex));
    }
    let log_opt = rt.client_log.read().ok().and_then(|g| g.clone());
    let (path_str, size, last_mod) = match log_opt {
        Some(ref p) => {
            let meta = std::fs::metadata(p).ok();
            let sz = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let mtime = meta
                .and_then(|m| m.modified().ok())
                .map(|t| DateTime::<Utc>::from(t).to_rfc3339())
                .unwrap_or_default();
            (p.to_string_lossy().into_owned(), sz, mtime)
        }
        None => (String::new(), 0, String::new()),
    };
    let league = rt.active_league();
    let pob_st = rt.pob_engine.status();
    let move_mode = rt.hud.read().map(|h| h.move_mode).unwrap_or(false);

    Json(json!({
        "ok": true,
        "state": st_val,
        "build": bld,
        "status": {
            "ok": true,
            "nativeRust": true,
            "version": concat!(env!("CARGO_PKG_VERSION"), "-omen-pob2"),
            "pobReady": pob_st.ready,
            "pobBooting": pob_st.booting,
            "reloadGen": pob_st.reload_gen,
            "usingUserOverride": pob_st.using_user_override,
            "moveMode": move_mode,
            "path": path_str,
            "clientLogFound": !path_str.is_empty(),
            "size": size,
            "lastModifiedUtc": last_mod,
            "league": league,
            "stateRev": rev
        }
    }))
}

pub(super) async fn api_build(State(rt): State<SharedRuntime>) -> Json<Value> {
    Json(load_active_build(&rt))
}

fn load_static_guide_tree_bytes(rt: &AppRuntime) -> Vec<u8> {
    if let Some(p) = rt.paths.resolve_resource("poe2_build_tree.json") {
        if let Ok(bytes) = std::fs::read(p) {
            return bytes;
        }
    }
    include_bytes!("../../resources/poe2_build_tree.json").to_vec()
}

fn strip_build_markup(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            '{' | '}' if !in_tag => {}
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn merge_guide_overlay_into_atlas(
    mut atlas: crate::pob_engine::PobTreeAtlas,
    guide_bytes: &[u8],
    active_build: Option<&Value>,
    active_guide: Option<&GuidePack>,
) -> crate::pob_engine::PobTreeAtlas {
    let mut build_by_key: HashMap<String, Value> = HashMap::new();
    let mut build_by_id: HashMap<String, Value> = HashMap::new();

    // Always start with clean neutral build overlay metadata so Freeform / Imported / non-ARC
    // profiles NEVER inherit ARC Overdrive's buildName, counts, bisAnoint, or 148 Gemling passives!
    atlas.build_name.clear();
    atlas.main_count = 0;
    atlas.ws1_count = 0;
    atlas.ws2_count = 0;
    atlas.asc_count = 0;
    atlas.bis_anoint = None;

    let guide_val = serde_json::from_slice::<Value>(guide_bytes).ok();
    if let Some(ref guide) = guide_val {
        if atlas.merc_start_key.is_empty() {
            if let Some(k) = guide.get("mercStartKey").and_then(|v| v.as_str()) {
                atlas.merc_start_key = k.to_string();
            }
        }
        if atlas.gemling_start_key.is_empty() {
            if let Some(k) = guide.get("gemlingStartKey").and_then(|v| v.as_str()) {
                atlas.gemling_start_key = k.to_string();
            }
        }
    }

    let valid_active_build = active_build.filter(|v| v["ok"].as_bool().unwrap_or(false));
    let is_bundled_arc_guide = active_guide
        .map(|p| p.id == BUNDLED_ARC_GUIDE_ID)
        .unwrap_or(false);

    // Priority 1: Non-ARC Community Guide Pack with tree.passives (or pobShareCode fallback) overlays cleanly onto the atlas
    let mut used_overlay = false;
    if let Some(pack) = active_guide {
        if pack.id != BUNDLED_ARC_GUIDE_ID
            && (!pack.tree.passives.is_empty() || !pack.pob_share_code.trim().is_empty())
        {
            // Lookup real ascendancy membership from the PoB2 tree atlas so custom guide node IDs
            // like "asc_life_1" / "asc_altered_flesh" are accurately separated from main tree nodes!
            let mut atlas_is_asc_by_key: HashMap<String, bool> = HashMap::new();
            let mut atlas_is_asc_by_id: HashMap<String, bool> = HashMap::new();
            let mut atlas_start_keys: HashSet<String> = HashSet::new();
            for n in &atlas.nodes {
                if n.kind == "classStart" || n.kind == "ascStart" {
                    atlas_start_keys.insert(n.key.clone());
                }
                let node_is_asc = !n.asc.trim().is_empty();
                atlas_is_asc_by_key.insert(n.key.clone(), node_is_asc);
                if !n.id.is_empty() {
                    atlas_is_asc_by_id.insert(n.id.clone(), node_is_asc);
                }
            }

            atlas.build_name = pack.name.clone();
            if let Some(ref anoint) = pack.tree.bis_anoint {
                if !anoint.name.trim().is_empty() {
                    atlas.bis_anoint = Some(json!({
                        "name": anoint.name,
                        "oils": anoint.oils
                    }));
                }
            }
            let mut main_ord: u32 = 0;
            let mut ws1_ord: u32 = 0;
            let mut ws2_ord: u32 = 0;
            let mut ws3_ord: u32 = 0;
            let mut asc_ord: u32 = 0;

            if !pack.tree.passives.is_empty() {
                for p in &pack.tree.passives {
                    let id = p.id.trim();
                    let is_asc = p
                        .node_id
                        .and_then(|nid| atlas_is_asc_by_key.get(&nid.to_string()).copied())
                        .or_else(|| {
                            if !id.is_empty() {
                                atlas_is_asc_by_id.get(id).copied()
                            } else {
                                None
                            }
                        })
                        .unwrap_or_else(|| {
                            id.starts_with("Ascendancy")
                                || id.starts_with("asc_")
                                || id.starts_with("Asc_")
                        });
                    let ws = p.weapon_set as i64;
                    let ord = if is_asc {
                        asc_ord += 1;
                        asc_ord
                    } else if ws == 1 {
                        ws1_ord += 1;
                        ws1_ord
                    } else if ws == 2 {
                        ws2_ord += 1;
                        ws2_ord
                    } else if ws == 3 {
                        ws3_ord += 1;
                        ws3_ord
                    } else {
                        main_ord += 1;
                        main_ord
                    };
                    let bval = json!({
                        "isAsc": is_asc,
                        "note": strip_build_markup(&p.note),
                        "minLevel": p.min_level,
                        "maxLevel": p.max_level,
                        "weaponSet": ws,
                        "order": ord
                    });
                    if let Some(nid) = p.node_id {
                        build_by_key.insert(nid.to_string(), bval.clone());
                    }
                    if !id.is_empty() {
                        build_by_id.insert(id.to_string(), bval);
                    }
                }
            } else {
                let bundle = crate::pob::extract_target_bundle_from_share_code_sync(
                    pack.pob_share_code.trim(),
                );
                let ws_map = bundle
                    .get("passiveWeaponSets")
                    .and_then(|v| v.as_object());
                if let Some(share_nodes) = bundle.get("nodes").and_then(|v| v.as_array()) {
                    for n_val in share_nodes {
                        let Some(nk) = n_val
                            .as_str()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                        else {
                            continue;
                        };
                        if atlas_start_keys.contains(nk) {
                            continue;
                        }
                        let Some(&is_asc) = atlas_is_asc_by_key.get(nk) else {
                            continue;
                        };
                        let raw_ws = ws_map
                            .and_then(|m| m.get(nk))
                            .and_then(|v| v.as_i64())
                            .unwrap_or(0);
                        let ws = if matches!(raw_ws, 1 | 2 | 3) {
                            raw_ws
                        } else {
                            0
                        };
                        let ord = if is_asc {
                            asc_ord += 1;
                            asc_ord
                        } else if ws == 1 {
                            ws1_ord += 1;
                            ws1_ord
                        } else if ws == 2 {
                            ws2_ord += 1;
                            ws2_ord
                        } else if ws == 3 {
                            ws3_ord += 1;
                            ws3_ord
                        } else {
                            main_ord += 1;
                            main_ord
                        };
                        let bval = json!({
                            "isAsc": is_asc,
                            "note": "",
                            "minLevel": 1,
                            "maxLevel": 100,
                            "weaponSet": ws,
                            "order": ord
                        });
                        build_by_key.insert(nk.to_string(), bval);
                    }
                }
            }

            if main_ord > 0 || asc_ord > 0 || ws1_ord > 0 || ws2_ord > 0 || ws3_ord > 0 {
                atlas.main_count = main_ord;
                atlas.ws1_count = ws1_ord;
                atlas.ws2_count = ws2_ord;
                atlas.asc_count = asc_ord;
                used_overlay = true;
            }
        }
    }

    // Priority 2: Active `.build` passives (only present when ARC profile or explicit custom_build_path is active)
    if !used_overlay {
        if let Some(ab) = valid_active_build {
            if let Some(passives) = ab["passives"].as_array().filter(|a| !a.is_empty()) {
                if let Some(bn) = ab["name"].as_str().filter(|s| !s.is_empty()) {
                    atlas.build_name = bn.to_string();
                } else if let Some(bn) = guide_val
                    .as_ref()
                    .and_then(|g| g.get("buildName").and_then(|v| v.as_str()))
                {
                    atlas.build_name = bn.to_string();
                }
                if is_bundled_arc_guide {
                    if let Some(ref anoint) = active_guide.and_then(|p| p.tree.bis_anoint.as_ref())
                    {
                        if !anoint.name.trim().is_empty() {
                            atlas.bis_anoint = Some(json!({
                                "name": anoint.name,
                                "oils": anoint.oils
                            }));
                        }
                    }
                    if atlas.bis_anoint.is_none() {
                        atlas.bis_anoint =
                            guide_val.as_ref().and_then(|g| g.get("bisAnoint").cloned());
                    }
                } else {
                    atlas.bis_anoint = guide_val.as_ref().and_then(|g| g.get("bisAnoint").cloned());
                }
                let mut main_ord: u32 = 0;
                let mut ws1_ord: u32 = 0;
                let mut ws2_ord: u32 = 0;
                let mut ws3_ord: u32 = 0;
                let mut asc_ord: u32 = 0;
                for p in passives {
                    let id = p["id"].as_str().unwrap_or("").trim();
                    if id.is_empty() {
                        continue;
                    }
                    let is_asc = id.starts_with("Ascendancy");
                    let ws = p["weaponSet"].as_i64().unwrap_or(0);
                    let ord = if is_asc {
                        asc_ord += 1;
                        asc_ord
                    } else if ws == 1 {
                        ws1_ord += 1;
                        ws1_ord
                    } else if ws == 2 {
                        ws2_ord += 1;
                        ws2_ord
                    } else if ws == 3 {
                        ws3_ord += 1;
                        ws3_ord
                    } else {
                        main_ord += 1;
                        main_ord
                    };
                    let bval = json!({
                        "isAsc": is_asc,
                        "note": strip_build_markup(p["text"].as_str().unwrap_or("")),
                        "minLevel": p["minLevel"].as_i64().unwrap_or(1),
                        "maxLevel": p["maxLevel"].as_i64().unwrap_or(100),
                        "weaponSet": ws,
                        "order": ord
                    });
                    build_by_id.insert(id.to_string(), bval);
                }
                atlas.main_count = main_ord;
                atlas.ws1_count = ws1_ord;
                atlas.ws2_count = ws2_ord;
                atlas.asc_count = asc_ord;
                used_overlay = true;
            }
        }
    }

    // Priority 3: Static ARC poe2_build_tree.json overlay ONLY when bundled ARC guide is explicitly active!
    if !used_overlay && is_bundled_arc_guide {
        if let Some(ref guide) = guide_val {
            if let Some(bn) = guide.get("buildName").and_then(|v| v.as_str()) {
                atlas.build_name = bn.to_string();
            }
            atlas.main_count = guide.get("mainCount").and_then(|v| v.as_u64()).unwrap_or(103) as u32;
            atlas.ws1_count = guide.get("ws1Count").and_then(|v| v.as_u64()).unwrap_or(20) as u32;
            atlas.ws2_count = guide.get("ws2Count").and_then(|v| v.as_u64()).unwrap_or(20) as u32;
            atlas.asc_count = guide.get("ascCount").and_then(|v| v.as_u64()).unwrap_or(8) as u32;
            atlas.bis_anoint = guide.get("bisAnoint").cloned();
            if let Some(nodes) = guide.get("nodes").and_then(|v| v.as_array()) {
                for gn in nodes {
                    if let Some(bval) = gn.get("build").filter(|v| !v.is_null()) {
                        if let Some(k) = gn.get("key").and_then(|v| v.as_str()) {
                            build_by_key.insert(k.to_string(), bval.clone());
                        }
                        if let Some(id) =
                            gn.get("id").and_then(|v| v.as_str()).filter(|s| !s.is_empty())
                        {
                            build_by_id.insert(id.to_string(), bval.clone());
                        }
                    }
                }
            }
        }
    }

    for node in &mut atlas.nodes {
        if let Some(bval) = build_by_key
            .get(&node.key)
            .or_else(|| build_by_id.get(&node.id))
        {
            node.build = Some(bval.clone());
        } else {
            node.build = None;
        }
    }
    atlas
}

fn fnv1a_update(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash
}

fn guide_overlay_signature(g: &GuidePack) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    h = fnv1a_update(h, g.id.as_bytes());
    h = fnv1a_update(h, b"|");
    h = fnv1a_update(h, g.name.as_bytes());
    h = fnv1a_update(h, b"|");
    for p in &g.tree.passives {
        h = fnv1a_update(h, p.id.as_bytes());
        h = fnv1a_update(h, b":");
        if let Some(nid) = p.node_id {
            h = fnv1a_update(h, &nid.to_le_bytes());
        }
        h = fnv1a_update(h, &[p.weapon_set]);
        h = fnv1a_update(h, &p.min_level.to_le_bytes());
        h = fnv1a_update(h, &p.max_level.to_le_bytes());
        h = fnv1a_update(h, b";");
    }
    h = fnv1a_update(h, b"|");
    h = fnv1a_update(h, g.pob_share_code.trim().as_bytes());
    format!("{}:{}:{:016x}", g.id, g.tree.passives.len(), h)
}

pub(super) async fn api_tree(State(rt): State<SharedRuntime>) -> Response {
    let st = rt.pob_engine.status();
    let active_guide = rt.active_guide_clone();
    let is_arc_or_custom = rt.is_arc_merc_profile()
        || rt
            .config
            .read()
            .ok()
            .and_then(|c| c.custom_build_path.clone())
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
    if st.ready {
        let active_build = if is_arc_or_custom {
            let b = load_active_build(&rt);
            b["ok"].as_bool().unwrap_or(false).then_some(b)
        } else {
            None
        };
        let guide_sig = active_guide
            .as_ref()
            .map(guide_overlay_signature)
            .unwrap_or_else(|| "none".to_string());
        let build_sig = format!(
            "{}|{}|{}|{}",
            active_build.is_some(),
            active_build
                .as_ref()
                .and_then(|b| b["name"].as_str())
                .unwrap_or(""),
            active_build
                .as_ref()
                .and_then(|b| b["totalPassives"].as_u64())
                .unwrap_or(0),
            guide_sig
        );
        let cache_key = format!(
            "{}|{}|{}|{}",
            st.bundle_path, st.pob_commit, st.reload_gen, build_sig
        );
        if let Ok(guard) = rt.tree_atlas_cache.read() {
            if let Some((ref k, ref bytes)) = *guard {
                if k == &cache_key {
                    return (
                        StatusCode::OK,
                        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
                        bytes.clone(),
                    )
                        .into_response();
                }
            }
        }

        let rt_bg = rt.clone();
        let active_build_bg = active_build.clone();
        let active_guide_bg = active_guide.clone();
        let merged_res = tokio::task::spawn_blocking(move || {
            let atlas = rt_bg.pob_engine.export_tree_atlas(Duration::from_secs(12))?;
            if !atlas.ok || atlas.nodes.is_empty() {
                return Err(atlas
                    .error
                    .unwrap_or_else(|| "Empty tree atlas".to_string()));
            }
            let guide_bytes = load_static_guide_tree_bytes(&rt_bg);
            let merged = merge_guide_overlay_into_atlas(
                atlas,
                &guide_bytes,
                active_build_bg.as_ref(),
                active_guide_bg.as_ref(),
            );
            let mut val = serde_json::to_value(&merged).map_err(|e| e.to_string())?;
            if let Some(ref pack) = active_guide_bg {
                if let Some(obj) = val.as_object_mut() {
                    obj.insert("activeGuideId".to_string(), json!(pack.id));
                    if !pack.tree.passives.is_empty() {
                        obj.insert("guidePassives".to_string(), json!(pack.tree.passives));
                    }
                }
            }
            serde_json::to_vec(&val).map_err(|e| e.to_string())
        })
        .await
        .ok()
        .and_then(|r| r.ok());

        if let Some(bytes) = merged_res {
            let shared_bytes = axum::body::Bytes::from(bytes);
            // Gate #1 Fix #6: Re-verify bundle key after spawn_blocking to avoid TOCTOU across hot-reloads
            let st_after = rt.pob_engine.status();
            let after_key = format!(
                "{}|{}|{}|{}",
                st_after.bundle_path, st_after.pob_commit, st_after.reload_gen, build_sig
            );
            if st_after.ready && after_key == cache_key {
                if let Ok(mut guard) = rt.tree_atlas_cache.write() {
                    *guard = Some((cache_key, shared_bytes.clone()));
                }
            }
            return (
                StatusCode::OK,
                [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
                shared_bytes,
            )
                .into_response();
        }
    }

    // Fast fallback (<5ms) while PoB2 engine finishes initial 3s warm boot — strip ARC build overlay when not on ARC!
    let mut fallback = load_static_guide_tree_bytes(&rt);
    if !is_arc_or_custom
        && active_guide.as_ref().map(|g| g.id.as_str()) != Some(BUNDLED_ARC_GUIDE_ID)
    {
        if let Ok(mut v) = serde_json::from_slice::<Value>(&fallback) {
            if let Some(obj) = v.as_object_mut() {
                obj.insert("buildName".to_string(), json!(""));
                obj.insert("mainCount".to_string(), json!(0));
                obj.insert("ws1Count".to_string(), json!(0));
                obj.insert("ws2Count".to_string(), json!(0));
                obj.insert("ascCount".to_string(), json!(0));
                obj.remove("bisAnoint");
                if let Some(nodes) = obj.get_mut("nodes").and_then(|n| n.as_array_mut()) {
                    for n in nodes {
                        if let Some(no) = n.as_object_mut() {
                            no.remove("build");
                        }
                    }
                }
            }
            if let Ok(cleaned) = serde_json::to_vec(&v) {
                fallback = cleaned;
            }
        }
    }
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        fallback,
    )
        .into_response()
}

#[derive(Deserialize)]
pub(super) struct TailQuery {
    offset: Option<u64>,
}

pub(super) async fn api_tail(State(rt): State<SharedRuntime>, Query(q): Query<TailQuery>) -> Json<Value> {
    let log_opt = rt.client_log.read().ok().and_then(|g| g.clone());
    if let Some(p) = log_opt {
        if let Ok((txt, next)) = read_log_tail(&p, q.offset.unwrap_or(0)) {
            return Json(json!({ "text": txt, "nextOffset": next }));
        }
    }
    Json(json!({ "text": "", "nextOffset": q.offset.unwrap_or(0) }))
}

pub(super) async fn api_clipboard(State(rt): State<SharedRuntime>) -> Json<Value> {
    if poll_clipboard(&rt) {
        rt.save_live_state(false);
    }
    let batch: Vec<String> = {
        let mut q = rt.browser_clip_queue.lock().unwrap();
        let out = q.clone();
        q.clear();
        out
    };
    if let Some(latest) = batch.last().cloned() {
        Json(json!({ "changed": true, "text": latest, "items": batch }))
    } else {
        Json(json!({ "changed": false, "items": [] }))
    }
}

pub(super) async fn api_config_health(State(rt): State<SharedRuntime>) -> Json<Value> {
    Json(get_config_health(&rt.paths))
}

pub(super) async fn api_backup_config(State(rt): State<SharedRuntime>) -> Json<Value> {
    Json(backup_config_ini(&rt.paths))
}

pub(super) async fn api_get_overrides(State(rt): State<SharedRuntime>) -> Json<Value> {
    Json(read_overrides_state(&rt.paths))
}

pub(super) async fn api_post_overrides(
    State(rt): State<SharedRuntime>,
    Json(cfg): Json<FilterOverrides>,
) -> Json<Value> {
    if let Some(ref arch) = cfg.coop_archetype {
        let norm = crate::poe_files::normalize_coop_archetype(Some(arch)).to_string();
        if let Ok(mut c) = rt.config.write() {
            c.coop_archetype = Some(norm);
        }
        rt.save_config();
    }
    if let Err(err) = write_overrides_file(&rt.paths, &cfg) {
        return Json(json!({
            "ok": false,
            "error": format!(
                "Failed to write loot filter overrides to {}: {}",
                rt.paths.overrides_path.display(),
                err
            )
        }));
    }
    let mut state = read_overrides_state(&rt.paths);
    if let Some(obj) = state.as_object_mut() {
        obj.insert("ok".to_string(), json!(true));
    }
    Json(state)
}

pub(super) async fn api_post_action(State(rt): State<SharedRuntime>, Json(body): Json<Value>) -> Json<Value> {
    let res = apply_action_value(&rt, &body);
    if body["action"].as_str() == Some("toggle_scan_mode")
        && res["scanMode"].as_bool() == Some(false)
        && rt.pob_engine.status().ready
        && rt.sweep_recalc_pending.swap(false, Ordering::SeqCst)
    {
        let rt_bg = rt.clone();
        let _ = tokio::task::spawn_blocking(move || sync_live_to_pob(&rt_bg, false)).await;
    }
    Json(res)
}

pub(super) async fn api_get_actions(State(rt): State<SharedRuntime>) -> Json<Value> {
    let out = {
        let mut q = rt.pending_actions.lock().unwrap();
        let v = q.clone();
        q.clear();
        v
    };
    Json(json!({ "actions": out }))
}

pub(super) fn build_hud_sweep_payload(
    rt: &AppRuntime,
    scan_mode: bool,
    sheet_opt: Option<&crate::pob_engine::PobCharacterSheet>,
) -> Value {
    let live_snap = rt.live.read().ok().map(|l| l.clone());
    let has_offhand_equipped = live_snap
        .as_ref()
        .map(|l| {
            l.equipped_gear.keys().any(|k| {
                let kl = k.trim().to_ascii_lowercase();
                matches!(
                    kl.as_str(),
                    "weapon2" | "weapon 2" | "offhand" | "shield" | "quiver" | "focus" | "buckler"
                )
            })
        })
        .unwrap_or(false)
        || sheet_opt
            .map(|s| s.equipped_slots.contains_key("Weapon 2"))
            .unwrap_or(false);
    let weapon_2_locked = sheet_opt.map(|s| s.weapon_2_locked).unwrap_or(false);
    let show_weapon_2 = !weapon_2_locked || has_offhand_equipped;

    let mut sweep_defs: Vec<(&str, &str, &[&str])> = Vec::with_capacity(11);
    sweep_defs.push(("Weapon 1", "Wep", &["weapon", "weapon 1", "weapon1", "mainhand"]));
    if show_weapon_2 {
        sweep_defs.push((
            "Weapon 2",
            "Off",
            &["weapon2", "weapon 2", "offhand", "shield", "quiver", "focus", "buckler"],
        ));
    }
    sweep_defs.extend_from_slice(&[
        ("Helmet", "Helm", &["helm", "helmet"]),
        ("Body Armour", "Body", &["bodyarmour", "body armour", "body", "chest"]),
        ("Gloves", "Glov", &["gloves", "glov"]),
        ("Boots", "Boot", &["boots", "boot"]),
        ("Amulet", "Amu", &["amulet", "amu"]),
        ("Ring 1", "R1", &["ring1", "ring 1", "r1"]),
        ("Ring 2", "R2", &["ring2", "ring 2", "r2"]),
        ("Belt", "Belt", &["belt"]),
        ("Jewel 1", "Jwl", &["jewel1", "jewel 1", "jewel", "jewels", "jwl"]),
    ]);

    let mut slots_out = Vec::with_capacity(sweep_defs.len());
    for &(canon_key, label, aliases) in &sweep_defs {
        let mut found_name: Option<String> = None;
        if let Some(ref live) = live_snap {
            for (k, v) in &live.equipped_gear {
                let kl = k.trim().to_ascii_lowercase();
                let is_jewel_match = canon_key == "Jewel 1" && kl.starts_with("jewel");
                if is_jewel_match || aliases.iter().any(|a| *a == kl) {
                    let nm = v
                        .get("name")
                        .and_then(|x| x.as_str())
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                        .or_else(|| {
                            v.get("raw")
                                .and_then(|x| x.as_str())
                                .map(quick_item_title)
                                .filter(|s| !s.is_empty())
                        })
                        .unwrap_or_else(|| canon_key.to_string());
                    found_name = Some(nm);
                    break;
                }
            }
            if found_name.is_none()
                && canon_key == "Weapon 1"
                && is_merc_family_class(&live.character.class)
            {
                if let Some(ref xb) = live.equipped_xbow {
                    let nm = xb
                        .get("name")
                        .and_then(|x| x.as_str())
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                        .or_else(|| {
                            xb.get("raw")
                                .and_then(|x| x.as_str())
                                .map(quick_item_title)
                                .filter(|s| !s.is_empty())
                        })
                        .unwrap_or_else(|| "Crossbow".to_string());
                    found_name = Some(nm);
                }
            }
        }
        if found_name.is_none() {
            if let Some(sheet) = sheet_opt {
                if canon_key == "Jewel 1" {
                    if let Some((_, sl)) = sheet
                        .equipped_slots
                        .iter()
                        .find(|(k, _)| k.to_ascii_lowercase().starts_with("jewel"))
                    {
                        found_name = Some(if !sl.name.is_empty() {
                            sl.name.clone()
                        } else {
                            sl.base_name.clone()
                        });
                    }
                } else if let Some(sl) = sheet.equipped_slots.get(canon_key) {
                    found_name = Some(if !sl.name.is_empty() {
                        sl.name.clone()
                    } else {
                        sl.base_name.clone()
                    });
                }
            }
        }
        slots_out.push(json!({
            "key": canon_key,
            "label": label,
            "filled": found_name.is_some(),
            "name": found_name.unwrap_or_default(),
        }));
    }

    let last_gi = rt.last_scanned_skill_group.read().ok().and_then(|g| *g);
    let max_sups = rt.last_scanned_skill_sockets.load(Ordering::Relaxed);
    let active_skill_group: Value = if let Some(ref live) = live_snap {
        if let Some(ref csk) = live.custom_skills.as_ref().filter(|v| !v.is_empty()) {
            let idx = last_gi.filter(|&i| i < csk.len()).unwrap_or(0);
            let grp = &csk[idx];
            let nm = if !grp.label.is_empty() {
                grp.label.clone()
            } else {
                grp.gems.first().map(|g| g.name.clone()).unwrap_or_default()
            };
            let lv = grp.gems.first().map(|g| g.level).unwrap_or(0);
            let sup_cnt = grp.gems.len().saturating_sub(1);
            json!({
                "name": nm,
                "level": lv,
                "supportCount": sup_cnt,
                "maxSupports": max_sups,
            })
        } else if let Some(sheet) = sheet_opt.filter(|s| !s.skills.is_empty()) {
            let idx = last_gi.filter(|&i| i < sheet.skills.len()).unwrap_or(0);
            let grp = &sheet.skills[idx];
            let nm = if !grp.label.is_empty() {
                grp.label.clone()
            } else {
                grp.gems.first().map(|g| g.name.clone()).unwrap_or_default()
            };
            let lv = grp.gems.first().map(|g| g.level).unwrap_or(0);
            let sup_cnt = grp.gems.len().saturating_sub(1);
            json!({
                "name": nm,
                "level": lv,
                "supportCount": sup_cnt,
                "maxSupports": max_sups,
            })
        } else {
            Value::Null
        }
    } else {
        Value::Null
    };

    let last_event = rt
        .sweep_last_event
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .unwrap_or(Value::Null);

    json!({
        "active": scan_mode,
        "slots": slots_out,
        "activeSkillGroup": active_skill_group,
        "lastEvent": last_event,
    })
}

pub(super) async fn api_get_hud(State(rt): State<SharedRuntime>) -> Json<Value> {
    let h = rt.hud.read().unwrap().clone();
    let scan_mode = h.scan_mode;
    let mut val = serde_json::to_value(h).unwrap_or_else(|_| json!({}));
    let sheet_opt = rt
        .pob_engine
        .cached_sheet()
        .or_else(|| rt.live.read().ok().and_then(|l| l.pob_calc.clone()));

    if let Some(ref sheet) = sheet_opt {
        let m = &sheet.metrics;
        let dps_str = if m.combined_dps >= 1000.0 {
            format!("{:.1}k", m.combined_dps / 1000.0)
        } else {
            format!("{:.0}", m.combined_dps)
        };
        let ehp_str = if m.total_ehp >= 1000.0 {
            format!("{:.1}k", m.total_ehp / 1000.0)
        } else {
            format!("{:.0}", m.total_ehp)
        };
        let summary = format!(
            "{} {} DPS · {} eHP · F{}/C{}/L{}",
            sheet.clear_skill_name, dps_str, ehp_str, m.fire_res, m.cold_res, m.light_res
        );
        let mana_net = if m.mana_cost_per_sec > 0.0 && m.mana_sustain_net == 0.0 {
            m.mana_regen + m.mana_leech_rate - m.mana_cost_per_sec
        } else {
            m.mana_sustain_net
        };
        let spirit_free = m.spirit_unreserved_strict.min(m.spirit_unreserved);
        if let Some(obj) = val.as_object_mut() {
            obj.insert("pobSummary".to_string(), json!(summary));
            obj.insert(
                "pob".to_string(),
                json!({
                    "clearSkillName": sheet.clear_skill_name,
                    "clearDps": m.combined_dps,
                    "combinedDps": m.combined_dps,
                    "bossDps": sheet.boss_dps.or(sheet.boss_dps_merged),
                    "bossDpsMerged": sheet.boss_dps_merged,
                    "totalEhp": m.total_ehp,
                    "fireRes": m.fire_res,
                    "coldRes": m.cold_res,
                    "lightRes": m.light_res,
                    "chaosRes": m.chaos_res,
                    "fireResMax": m.fire_res_max,
                    "coldResMax": m.cold_res_max,
                    "lightResMax": m.light_res_max,
                    "manaCostPerSec": m.mana_cost_per_sec,
                    "manaRegen": m.mana_regen,
                    "manaLeechRate": m.mana_leech_rate,
                    "manaNetPerSec": mana_net,
                    "spirit": m.spirit,
                    "spiritFree": spirit_free,
                    "spiritUnreservedStrict": m.spirit_unreserved_strict,
                }),
            );
        }
    }

    let sweep_val = build_hud_sweep_payload(&rt, scan_mode, sheet_opt.as_ref());
    if let Some(obj) = val.as_object_mut() {
        obj.insert("sweep".to_string(), sweep_val);
        obj.insert("stateRev".to_string(), json!(rt.current_state_rev()));
    }
    Json(val)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BonusToggleItem {
    pub id: String,
    pub checked: bool,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PostBonusesBody {
    #[serde(default)]
    pub toggle: Option<BonusToggleItem>,
    #[serde(default)]
    pub add: Vec<String>,
    #[serde(default)]
    pub reset: bool,
}

pub(super) async fn api_post_bonuses(
    State(rt): State<SharedRuntime>,
    Json(body): Json<PostBonusesBody>,
) -> Json<Value> {
    let (rev, checked_bonuses, auto_checked_bonuses) = {
        let mut live = match rt.live.write() {
            Ok(g) => g,
            Err(_) => {
                return Json(json!({ "ok": false, "error": "Live state lock poisoned" }));
            }
        };
        if body.reset {
            live.checked_bonuses.clear();
            live.auto_checked_bonuses.clear();
        }
        if let Some(tog) = body.toggle {
            let id = tog.id.trim();
            if !id.is_empty() {
                if tog.checked {
                    if !live.checked_bonuses.iter().any(|b| b == id) {
                        live.checked_bonuses.push(id.to_string());
                    }
                } else {
                    live.checked_bonuses.retain(|b| b != id);
                    live.auto_checked_bonuses.retain(|b| b != id);
                }
            }
        }
        for raw_id in body.add {
            let id = raw_id.trim();
            if !id.is_empty() && !live.checked_bonuses.iter().any(|b| b == id) {
                live.checked_bonuses.push(id.to_string());
            }
        }
        let rev = rt.bump_state_rev();
        (
            rev,
            live.checked_bonuses.clone(),
            live.auto_checked_bonuses.clone(),
        )
    };

    rt.save_live_state(true);
    Json(json!({
        "ok": true,
        "stateRev": rev,
        "checkedBonuses": checked_bonuses,
        "autoCheckedBonuses": auto_checked_bonuses
    }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct PostPobImportNodesBody {
    #[serde(default)]
    nodes: Option<Vec<Value>>,
    #[serde(default)]
    attribute_overrides: Option<HashMap<String, String>>,
    #[serde(default)]
    passive_weapon_sets: Option<HashMap<String, u32>>,
    #[serde(default)]
    variant_overrides: Option<HashMap<String, Value>>,
    #[serde(default)]
    pub asc_allocated_count: Option<i32>,
}

pub(super) async fn api_post_pob_import_nodes(
    State(rt): State<SharedRuntime>,
    Json(body): Json<PostPobImportNodesBody>,
) -> Json<Value> {
    let edited_nodes_opt: Option<Vec<String>> = body.nodes.map(|raw_nodes| {
        let mut seen = std::collections::HashSet::new();
        raw_nodes
            .into_iter()
            .filter_map(|v| {
                v.as_str()
                    .map(|s| s.trim().to_string())
                    .or_else(|| v.as_u64().map(|n| n.to_string()))
            })
            .filter(|s| !s.is_empty() && seen.insert(s.clone()))
            .collect()
    });
    let resolved_names_opt = edited_nodes_opt.as_ref().map(|edited_nodes| {
        let name_map = rt.get_node_names();
        let mut resolved_names = serde_json::Map::new();
        for nk in edited_nodes {
            if let Some(nm) = name_map.get(nk) {
                resolved_names.insert(nk.clone(), Value::String(nm.clone()));
            }
        }
        resolved_names
    });

    let (rev, node_count, asc_allocated_count) = {
        let mut live = match rt.live.write() {
            Ok(g) => g,
            Err(_) => {
                return Json(json!({ "ok": false, "error": "Live state lock poisoned" }));
            }
        };

        if let Some(asc_cnt) = body.asc_allocated_count {
            live.character.asc_allocated_count = asc_cnt.max(0);
        }

        if let Some(edited_nodes) = edited_nodes_opt {
            let count = edited_nodes.len();
            live.character.allocated_node_ids = edited_nodes.clone();
            live.character.allocated_count = Some(count as i32);

            let keep_set: std::collections::HashSet<&str> =
                edited_nodes.iter().map(|s| s.as_str()).collect();
            if let Some(ref ov_map) = body.attribute_overrides {
                let mut clean_char_ov = HashMap::new();
                for (k, v) in ov_map {
                    let kt = k.trim();
                    let vt = v.trim();
                    if !kt.is_empty() && !vt.is_empty() && keep_set.contains(kt) {
                        clean_char_ov.insert(kt.to_string(), vt.to_string());
                    }
                }
                live.character.attribute_overrides = clean_char_ov;
            } else {
                live.character
                    .attribute_overrides
                    .retain(|k, _| keep_set.contains(k.as_str()));
            }
            if let Some(imp_obj) = live.pob_import.as_mut().and_then(|v| v.as_object_mut()) {
                imp_obj.insert("ok".to_string(), json!(true));
                if let Some(ref ws_map) = body.passive_weapon_sets {
                    let mut clean_ws = serde_json::Map::new();
                    for (k, &ws_n) in ws_map {
                        let kt = k.trim();
                        if !kt.is_empty()
                            && (ws_n == 1 || ws_n == 2 || ws_n == 3)
                            && keep_set.contains(kt)
                        {
                            clean_ws.insert(kt.to_string(), json!(ws_n));
                        }
                    }
                    imp_obj.insert("passiveWeaponSets".to_string(), Value::Object(clean_ws));
                } else if let Some(ws_obj) = imp_obj
                    .get_mut("passiveWeaponSets")
                    .and_then(|v| v.as_object_mut())
                {
                    ws_obj.retain(|k, _| keep_set.contains(k.as_str()));
                }
                if let Some(ref ov_map) = body.attribute_overrides {
                    let mut clean_ov = serde_json::Map::new();
                    for (k, v) in ov_map {
                        let kt = k.trim();
                        let vt = v.trim();
                        if !kt.is_empty() && !vt.is_empty() && keep_set.contains(kt) {
                            clean_ov.insert(kt.to_string(), Value::String(vt.to_string()));
                        }
                    }
                    imp_obj.insert("attributeOverrides".to_string(), Value::Object(clean_ov));
                } else if let Some(ov_obj) = imp_obj
                    .get_mut("attributeOverrides")
                    .and_then(|v| v.as_object_mut())
                {
                    ov_obj.retain(|k, _| keep_set.contains(k.as_str()));
                }
                if let Some(ref var_map) = body.variant_overrides {
                    let mut clean_var = serde_json::Map::new();
                    for (k, v) in var_map {
                        let kt = k.trim();
                        let eff_id = v
                            .as_u64()
                            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()));
                        if !kt.is_empty()
                            && keep_set.contains(kt)
                            && eff_id.map(|n| n > 0).unwrap_or(false)
                        {
                            clean_var.insert(kt.to_string(), json!(eff_id.unwrap()));
                        }
                    }
                    imp_obj.insert("variantOverrides".to_string(), Value::Object(clean_var));
                } else if let Some(var_obj) = imp_obj
                    .get_mut("variantOverrides")
                    .and_then(|v| v.as_object_mut())
                {
                    var_obj.retain(|k, _| keep_set.contains(k.as_str()));
                }
                imp_obj.insert("nodeCount".to_string(), json!(count));
                imp_obj.insert("nodes".to_string(), json!(edited_nodes));
                if let Some(resolved_names) = resolved_names_opt {
                    imp_obj.insert("nodeNames".to_string(), Value::Object(resolved_names));
                }
            }
        } else {
            let keep_set: std::collections::HashSet<String> =
                live.character.allocated_node_ids.iter().cloned().collect();
            if let Some(ref ov_map) = body.attribute_overrides {
                let mut clean_char_ov = HashMap::new();
                for (k, v) in ov_map {
                    let kt = k.trim();
                    let vt = v.trim();
                    if !kt.is_empty()
                        && !vt.is_empty()
                        && (keep_set.is_empty() || keep_set.contains(kt))
                    {
                        clean_char_ov.insert(kt.to_string(), vt.to_string());
                    }
                }
                live.character.attribute_overrides = clean_char_ov.clone();
                if let Some(imp_obj) = live.pob_import.as_mut().and_then(|v| v.as_object_mut()) {
                    let clean_ov: serde_json::Map<String, Value> = clean_char_ov
                        .into_iter()
                        .map(|(k, v)| (k, Value::String(v)))
                        .collect();
                    imp_obj.insert("attributeOverrides".to_string(), Value::Object(clean_ov));
                }
            }
            if let Some(ref ws_map) = body.passive_weapon_sets {
                if let Some(imp_obj) = live.pob_import.as_mut().and_then(|v| v.as_object_mut()) {
                    let mut clean_ws = serde_json::Map::new();
                    for (k, &ws_n) in ws_map {
                        let kt = k.trim();
                        if !kt.is_empty()
                            && (ws_n == 1 || ws_n == 2 || ws_n == 3)
                            && (keep_set.is_empty() || keep_set.contains(kt))
                        {
                            clean_ws.insert(kt.to_string(), json!(ws_n));
                        }
                    }
                    imp_obj.insert("passiveWeaponSets".to_string(), Value::Object(clean_ws));
                }
            }
            if let Some(ref var_map) = body.variant_overrides {
                if let Some(imp_obj) = live.pob_import.as_mut().and_then(|v| v.as_object_mut()) {
                    let mut clean_var = serde_json::Map::new();
                    for (k, v) in var_map {
                        let kt = k.trim();
                        let eff_id = v
                            .as_u64()
                            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()));
                        if !kt.is_empty()
                            && (keep_set.is_empty() || keep_set.contains(kt))
                            && eff_id.map(|n| n > 0).unwrap_or(false)
                        {
                            clean_var.insert(kt.to_string(), json!(eff_id.unwrap()));
                        }
                    }
                    imp_obj.insert("variantOverrides".to_string(), Value::Object(clean_var));
                }
            }
        }

        let nc = live.character.allocated_node_ids.len();
        let asc = live.character.asc_allocated_count;
        let rev = rt.bump_state_rev();
        (rev, nc, asc)
    };

    rt.save_live_state(true);
    Json(json!({
        "ok": true,
        "stateRev": rev,
        "nodeCount": node_count,
        "ascAllocatedCount": asc_allocated_count
    }))
}

pub(super) async fn api_post_hud(State(rt): State<SharedRuntime>, Json(body): Json<Value>) -> Json<Value> {
    rt.last_browser_hud_ms
        .store(AppRuntime::now_ms(), Ordering::Relaxed);
    let has_real_pob_calc = rt
        .live
        .read()
        .ok()
        .map(|l| l.pob_calc.is_some())
        .unwrap_or(false);
    let base_state_rev = body.get("baseStateRev").and_then(|v| v.as_u64());
    let initial_cur_rev = rt.current_state_rev();
    let mut allow_state_write = match base_state_rev {
        Some(br) => br >= initial_cur_rev,
        None => initial_cur_rev == 0,
    };

    if let Ok(mut hud) = rt.hud.write() {
        if let Some(s) = body["zone"].as_str() { hud.zone = s.to_string(); }
        if allow_state_write {
            if let Some(n) = body["level"].as_i64() { hud.level = n as i32; }
        }
        if let Some(s) = body["xpTag"].as_str() { hud.xp_tag = s.to_string(); }
        if let Some(s) = body["alertTitle"].as_str() { hud.alert_title = s.to_string(); }
        if let Some(s) = body["alertBody"].as_str() { hud.alert_body = s.to_string(); }
        if let Some(s) = body["itemHeadline"].as_str() { hud.item_headline = s.to_string(); }
        if let Some(s) = body["itemDetail"].as_str() { hud.item_detail = s.to_string(); }
        if let Some(s) = body["itemPrice"].as_str() { hud.item_price = s.to_string(); }
        if let Some(s) = body["itemColor"].as_str() { hud.item_color = s.to_string(); }
        if let Some(n) = body["itemExpiresAt"].as_i64() { hud.item_expires_at = n; }
        if let Some(s) = body["zoneTimer"].as_str() { hud.zone_timer = s.to_string(); }
        if !has_real_pob_calc {
            if let Some(s) = body["weaknessNote"].as_str() { hud.weakness_note = s.to_string(); }
        }
        if let Some(s) = body["passiveHint"].as_str() { hud.passive_hint = s.to_string(); }
        if let Some(n) = body["stepPct"].as_f64() { hud.step_pct = n; }
        if let Some(s) = body["stepLabel"].as_str() { hud.step_label = s.to_string(); }
    }

    if let Ok(mut live) = rt.live.write() {
        let cur_rev = rt.current_state_rev();
        allow_state_write = match base_state_rev {
            Some(br) => br >= cur_rev,
            None => cur_rev == 0,
        };
        if allow_state_write {
            if let Some(s) = body["charName"].as_str() {
                if !s.is_empty() { live.character.name = s.to_string(); }
            }
            if let Some(n) = body["level"].as_i64() {
                if n > 0 { live.character.level = n as i32; }
            }
            if let Some(n) = body["allocatedCount"].as_i64() {
                live.character.allocated_count = Some(n as i32);
            }
            if let Some(n) = body["ascAllocatedCount"].as_i64() {
                live.character.asc_allocated_count = n as i32;
            }
            // Note (v8.5.0): allocatedNodeIds, pobImportNodes, checkedBonuses, equippedGear, and
            // equippedXbow are mutated exclusively via their dedicated atomic endpoints
            // (/api/pob-import/nodes, /api/bonuses, /api/gear/equip) so HUD syncs never clobber them.
        }
        // Note: live.location.zone is owned by Rust log_parser (prevents browser syncHud race skipping recentZones/instance updates)
        if let Some(s) = body["zone"].as_str() {
            if live.location.zone.is_empty() && !s.is_empty() && !s.starts_with("Ready (Lvl ") && !s.starts_with("Lvl ") {
                live.location.zone = s.to_string();
            }
        }
        let location_uninitialized = live.location.area_level.unwrap_or(0) == 0;
        if allow_state_write && location_uninitialized {
            if let Some(n) = body["areaLevel"].as_i64() {
                live.location.area_level = Some(n as i32);
            }
            if let Some(n) = body["zoneDeaths"].as_i64() {
                live.location.zone_deaths = n as i32;
            }
        }
        if let Some(s) = body["zoneTimer"].as_str() {
            if !s.is_empty() { live.location.zone_timer = s.to_string(); }
        }
        if let Some(s) = body["alertTitle"].as_str() { live.hud.alert_title = s.to_string(); }
        if let Some(s) = body["alertBody"].as_str() { live.hud.alert_body = s.to_string(); }
        if let Some(s) = body["itemHeadline"].as_str() { live.hud.item_headline = s.to_string(); }
        if let Some(s) = body["itemDetail"].as_str() { live.hud.item_detail = s.to_string(); }
        if let Some(s) = body["itemPrice"].as_str() { live.hud.item_price = s.to_string(); }
        if allow_state_write {
            if let Some(v) = body.get("gearSummary") {
                if !v.is_null() { live.gear_summary = Some(v.clone()); }
            }
        }
        if let Some(v) = body.get("lastEvaluatedItem") {
            if !v.is_null() {
                let existing_mirrored = live
                    .last_evaluated_item
                    .as_ref()
                    .and_then(|cur| cur.get("mirroredFromCtrlD").and_then(|b| b.as_bool()))
                    .unwrap_or(false);
                let stale_rev = base_state_rev
                    .map(|br| br < cur_rev)
                    .unwrap_or(cur_rev > 0);
                if !(existing_mirrored && stale_rev) {
                    live.last_evaluated_item = Some(v.clone());
                }
            }
        }
    }

    rt.save_live_state(false);
    Json(json!({
        "ok": true,
        "staleRejected": !allow_state_write,
        "stateRev": rt.current_state_rev()
    }))
}

pub(super) async fn api_open_url(Json(body): Json<Value>) -> Json<Value> {
    let url = body.get("url").and_then(|v| v.as_str()).unwrap_or("");
    let ok = win32_bridge::open_external_url(url);
    Json(json!({ "ok": ok }))
}

pub(super) async fn api_pick_client_log(State(rt): State<SharedRuntime>) -> Json<Value> {
    let picked = tokio::task::spawn_blocking(|| {
        win32_bridge::pick_file_dialog(
            "Select your Path of Exile 2 logs\\Client.txt",
            "Client.txt (Client.txt)",
            "Client.txt;*.txt",
        )
    })
    .await
    .ok()
    .flatten();

    if let Some(path) = picked {
        let path_str = path.to_string_lossy().into_owned();
        if let Ok(mut cl) = rt.client_log.write() {
            *cl = Some(path.clone());
        }
        if let Ok(mut cfg) = rt.config.write() {
            cfg.client_log = Some(path_str.clone());
        }
        if let Ok(mut live) = rt.live.write() {
            live.client_log = path_str.clone();
        }
        rt.save_config();
        let rt_bf = rt.clone();
        let _ = tokio::task::spawn_blocking(move || backfill_initial_log(&rt_bf)).await;
        return Json(json!({ "ok": true, "path": path_str }));
    }
    Json(json!({ "ok": false, "cancelled": true }))
}

pub(super) async fn api_open_docs_folder(State(rt): State<SharedRuntime>) -> Json<Value> {
    let _ = std::fs::create_dir_all(&rt.paths.poe2_docs_dir);
    let ok = win32_bridge::open_folder_in_explorer(&rt.paths.poe2_docs_dir);
    Json(json!({ "ok": ok, "path": rt.paths.poe2_docs_dir.to_string_lossy() }))
}

pub(super) async fn api_popup_item(State(rt): State<SharedRuntime>) -> Json<Value> {
    let popup = rt.popup_item_raw.read().ok().and_then(|g| g.clone());
    let eq_xbow = rt.live.read().ok().and_then(|l| l.equipped_xbow.clone());
    let league = rt
        .price_cache
        .read()
        .ok()
        .filter(|c| c.loaded && !c.league.trim().is_empty())
        .map(|c| c.league.clone())
        .unwrap_or_else(|| rt.active_league());
    let pob_ready = rt.pob_engine.status().ready;
    match popup {
        Some((seq, raw)) => Json(json!({
            "ok": true,
            "seq": seq,
            "raw": raw,
            "equippedXbow": eq_xbow,
            "league": league,
            "pobReady": pob_ready
        })),
        None => Json(json!({ "ok": false, "seq": 0, "raw": "", "league": league, "pobReady": pob_ready })),
    }
}

pub(super) async fn api_get_whisper_bar(State(rt): State<SharedRuntime>) -> Json<Value> {
    let mut whispers: Vec<Value> = rt
        .whisper_queue
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();

    if whispers.is_empty() {
        if let Some((seq, entry)) = rt.active_whisper.read().ok().and_then(|g| g.clone()) {
            whispers.push(json!({
                "seq": seq,
                "ts": entry.ts,
                "from": entry.from,
                "message": entry.message,
                "isTrade": entry.is_trade,
            }));
        }
    }

    if let Some(latest) = whispers.last().cloned() {
        let seq = latest.get("seq").and_then(|v| v.as_u64()).unwrap_or(0);
        Json(json!({
            "ok": true,
            "seq": seq,
            "whisper": latest,
            "whispers": whispers
        }))
    } else {
        Json(json!({
            "ok": false,
            "seq": 0,
            "whisper": Value::Null,
            "whispers": []
        }))
    }
}

pub(super) async fn api_dismiss_whisper_bar(
    State(rt): State<SharedRuntime>,
    raw_body: axum::body::Bytes,
) -> Json<Value> {
    let parsed: Option<Value> = if raw_body.iter().all(|b| b.is_ascii_whitespace()) {
        None
    } else {
        serde_json::from_slice::<Value>(&raw_body).ok()
    };

    let clear_all = parsed
        .as_ref()
        .and_then(|v| v.get("clearAll").and_then(|b| b.as_bool()))
        .unwrap_or(false);
    let target_seq = parsed
        .as_ref()
        .and_then(|v| v.get("seq").and_then(|s| s.as_u64()));

    let remaining_list: Vec<Value> = if clear_all || target_seq.is_none() {
        if let Ok(mut wq) = rt.whisper_queue.lock() {
            wq.clear();
        }
        if let Ok(mut aw) = rt.active_whisper.write() {
            *aw = None;
        }
        Vec::new()
    } else {
        let t_seq = target_seq.unwrap();
        let remaining = if let Ok(mut wq) = rt.whisper_queue.lock() {
            wq.retain(|v| v.get("seq").and_then(|s| s.as_u64()) != Some(t_seq));
            wq.clone()
        } else {
            Vec::new()
        };
        if let Ok(mut aw) = rt.active_whisper.write() {
            if let Some(last) = remaining.last() {
                let l_seq = last.get("seq").and_then(|s| s.as_u64()).unwrap_or(0);
                let l_entry = WhisperEntry {
                    ts: last.get("ts").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    from: last.get("from").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    message: last.get("message").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    is_trade: last.get("isTrade").and_then(|v| v.as_bool()).unwrap_or(false),
                };
                *aw = Some((l_seq, l_entry));
            } else {
                *aw = None;
            }
        }
        remaining
    };

    Json(json!({
        "ok": true,
        "remaining": remaining_list.len(),
        "whispers": remaining_list
    }))
}

pub(super) async fn api_send_chat(
    State(rt): State<SharedRuntime>,
    Json(body): Json<Value>,
) -> Json<Value> {
    let cmd = body
        .get("command")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    if let Err(err) = chat_macros::validate_concrete_chat_command(&cmd) {
        return Json(json!({ "ok": false, "error": err }));
    }

    {
        let mut tracker = match rt.macro_cooldowns.lock() {
            Ok(g) => g,
            Err(_) => {
                return Json(json!({
                    "ok": false,
                    "error": "Macro cooldown lock poisoned"
                }));
            }
        };
        if let Err(rem_ms) = tracker.check_and_record("__send_chat__") {
            return Json(json!({
                "ok": false,
                "error": format!("Chat command on cooldown ({}ms remaining)", rem_ms),
                "cooldownRemainingMs": rem_ms
            }));
        }
    }

    let cmd_send = cmd.clone();
    let sent = tokio::task::spawn_blocking(move || win32_bridge::send_poe2_chat_command(&cmd_send))
        .await
        .unwrap_or(false);

    if sent {
        Json(json!({ "ok": true, "sent": cmd }))
    } else {
        Json(json!({
            "ok": false,
            "error": "Focus Path of Exile 2 (not minimized) before running chat command"
        }))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CopyTextBody {
    #[serde(default)]
    text: String,
}

pub(super) fn sanitize_copy_text(raw: &str) -> Result<String, &'static str> {
    if raw.chars().count() > 256 {
        return Err("Text exceeds 256 character limit");
    }
    let clean: String = raw
        .chars()
        .filter(|&c| !c.is_control() && !matches!(c, '\u{2028}' | '\u{2029}'))
        .collect::<String>()
        .trim()
        .to_string();
    if clean.is_empty() {
        return Err("Empty text");
    }
    Ok(clean)
}

pub(super) async fn api_copy_text(Json(body): Json<CopyTextBody>) -> (StatusCode, Json<Value>) {
    let clean = match sanitize_copy_text(&body.text) {
        Ok(c) => c,
        Err(msg) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "error": msg })),
            );
        }
    };

    let to_copy = clean.clone();
    let copied_ok = tokio::task::spawn_blocking(move || {
        for attempt in 0..3 {
            if win32_bridge::set_clipboard_text(&to_copy) {
                return true;
            }
            if attempt < 2 {
                std::thread::sleep(Duration::from_millis(12));
            }
        }
        false
    })
    .await
    .unwrap_or(false);

    if !copied_ok {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": "Clipboard write failed" })),
        );
    }

    (
        StatusCode::OK,
        Json(json!({ "ok": true, "copied": clean })),
    )
}

pub(super) async fn api_price_history(State(rt): State<SharedRuntime>) -> Json<Value> {
    Json(json!({
        "ok": true,
        "items": rt.get_price_history()
    }))
}

const ART_PROXY_MAX_BYTES: usize = 2 * 1024 * 1024;

static ART_PROXY_CLIENT: once_cell::sync::Lazy<reqwest::Client> =
    once_cell::sync::Lazy::new(|| {
        let policy = reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 3 {
                return attempt.stop();
            }
            let u = attempt.url().as_str();
            if u.starts_with("https://cdn.poe2db.tw/image/")
                || u.starts_with("https://web.poecdn.com/")
            {
                attempt.follow()
            } else {
                attempt.error("Blocked cross-origin art redirect")
            }
        });
        reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .redirect(policy)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    });

/// Validates an external art URL against the strict PoE 2 CDN allowlist (zero SSRF).
pub(super) fn validate_art_proxy_url(raw: &str) -> Result<(String, &'static str, &'static str), &'static str> {
    let url = raw.trim();
    if url.is_empty() || url.len() > 1024 {
        return Err("Invalid art URL length");
    }
    if url
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '\\' | '@' | '#'))
    {
        return Err("Invalid characters in art URL");
    }
    let lo = url.to_ascii_lowercase();
    if url.contains("..")
        || lo.contains("%2e")
        || lo.contains("%2f")
        || lo.contains("%5c")
        || lo.contains("%00")
    {
        return Err("Path traversal blocked in art URL");
    }
    let rest = if let Some(r) = url.strip_prefix("https://cdn.poe2db.tw/image/") {
        r
    } else if let Some(r) = url.strip_prefix("https://web.poecdn.com/") {
        r
    } else if let Some(r) = url.strip_prefix("https://assets.poe.ninja/") {
        r
    } else {
        return Err("Art URL host/path is not in allowlist");
    };
    let path_only = rest.split('?').next().unwrap_or(rest);
    if path_only.is_empty() || path_only.contains("//") {
        return Err("Invalid art path");
    }
    let path_lo = path_only.to_ascii_lowercase();
    let (ext, mime) = if path_lo.ends_with(".webp") {
        ("webp", "image/webp")
    } else if path_lo.ends_with(".png") {
        ("png", "image/png")
    } else if path_lo.ends_with(".jpg") {
        ("jpg", "image/jpeg")
    } else {
        return Err("Art URL must end with .webp, .png, or .jpg");
    };
    Ok((url.to_string(), ext, mime))
}

pub(super) fn art_cache_filename(validated_url: &str, ext: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(validated_url.as_bytes());
    let mut hex = String::with_capacity(32);
    for b in &digest[..16] {
        hex.push_str(&format!("{:02x}", b));
    }
    format!("{hex}.{ext}")
}

#[derive(Deserialize)]
pub(super) struct ArtProxyQuery {
    #[serde(default)]
    url: String,
}

pub(super) async fn api_art_proxy(
    State(rt): State<SharedRuntime>,
    Query(q): Query<ArtProxyQuery>,
) -> Response {
    let (validated_url, ext, default_mime) = match validate_art_proxy_url(&q.url) {
        Ok(v) => v,
        Err(reason) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "error": reason })),
            )
                .into_response();
        }
    };

    let cache_dir = rt.paths.app_data_dir.join("art-cache");
    let cache_path = cache_dir.join(art_cache_filename(&validated_url, ext));

    // 1. Instant local disk-cache hit (works 100% offline after first fetch!)
    let hit_path = cache_path.clone();
    let cached_bytes = tokio::task::spawn_blocking(move || {
        let meta = std::fs::metadata(&hit_path).ok()?;
        if meta.is_file() && meta.len() > 0 && meta.len() <= ART_PROXY_MAX_BYTES as u64 {
            std::fs::read(&hit_path).ok()
        } else {
            None
        }
    })
    .await
    .ok()
    .flatten();

    if let Some(bytes) = cached_bytes {
        return (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, default_mime),
                (header::CACHE_CONTROL, "public, max-age=604800"),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            ],
            bytes,
        )
            .into_response();
    }

    // 2. Fetch from strictly allowlisted CDN with 8s timeout, Content-Type image/* check, and 2 MiB hard cap
    let mut resp = match ART_PROXY_CLIENT
        .get(&validated_url)
        .header(
            "User-Agent",
            concat!("Omen-PoE2-Companion/", env!("CARGO_PKG_VERSION")),
        )
        .header("Accept", "image/webp,image/png,image/jpeg,image/*")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "ok": false, "error": format!("Art fetch failed: {e}") })),
            )
                .into_response();
        }
    };

    if !resp.status().is_success() {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "ok": false, "error": format!("Art upstream HTTP {}", resp.status().as_u16()) })),
        )
            .into_response();
    }

    let resp_ct = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if !resp_ct.starts_with("image/") || resp_ct == "image/svg+xml" {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "ok": false, "error": "Upstream response was not a raster image" })),
        )
            .into_response();
    }

    if let Some(cl) = resp.content_length() {
        if cl == 0 || cl > ART_PROXY_MAX_BYTES as u64 {
            return (
                StatusCode::PAYLOAD_TOO_LARGE,
                Json(json!({ "ok": false, "error": "Art image exceeds 2 MiB limit" })),
            )
                .into_response();
        }
    }

    let mut body_bytes: Vec<u8> = Vec::new();
    while let Ok(Some(chunk)) = resp.chunk().await {
        if body_bytes.len().saturating_add(chunk.len()) > ART_PROXY_MAX_BYTES {
            return (
                StatusCode::PAYLOAD_TOO_LARGE,
                Json(json!({ "ok": false, "error": "Art image exceeds 2 MiB limit" })),
            )
                .into_response();
        }
        body_bytes.extend_from_slice(&chunk);
    }

    if body_bytes.is_empty() {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "ok": false, "error": "Empty art response" })),
        )
            .into_response();
    }

    let out_bytes = body_bytes.clone();
    let save_dir = cache_dir;
    let save_path = cache_path;
    let tmp_ext = format!("{ext}.tmp.{}", Utc::now().timestamp_nanos_opt().unwrap_or(0));
    let _ = tokio::task::spawn_blocking(move || {
        if std::fs::create_dir_all(&save_dir).is_ok() {
            let tmp_path = save_path.with_extension(&tmp_ext);
            if std::fs::write(&tmp_path, &body_bytes).is_ok() {
                if std::fs::rename(&tmp_path, &save_path).is_err() {
                    let _ = std::fs::write(&save_path, &body_bytes);
                    let _ = std::fs::remove_file(&tmp_path);
                }
            }
        }
    })
    .await;

    let served_mime: &'static str = match resp_ct.as_str() {
        "image/webp" => "image/webp",
        "image/png" => "image/png",
        "image/jpeg" | "image/jpg" => "image/jpeg",
        _ => default_mime,
    };

    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, served_mime),
            (header::CACHE_CONTROL, "public, max-age=604800"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        out_bytes,
    )
        .into_response()
}
