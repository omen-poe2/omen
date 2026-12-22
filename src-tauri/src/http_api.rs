use crate::build_loader::load_active_build;
use crate::chat_macros;
use crate::guide_pack::{
    GuidePack, GuideRegistry, StarterGuideExportInput, BUNDLED_ARC_GUIDE_ID,
};
use crate::log_parser::{backfill_initial_log, poll_background_log, poll_clipboard, read_log_tail};
use crate::pob::decode_pob2_code;
use crate::pob_engine::trade2::{
    build_default_price_check_selection, build_rare_price_check_query_with_options,
    Trade2PriceCheckOptions,
};
use crate::pob_engine::{
    build_character_input_from_live, build_equipment_filter_defaults, build_pseudo_mods_for_item,
    build_rare_price_check_query, build_shopper_trade2_query, build_weighted_upgrade_query,
    compute_slot_priority_advisor, enrich_unique_recommendations, fetch_live_trade2_listings,
    fetch_upgrade_candidates_for_query, format_pob_weakness_note, get_pob_update_status,
    item_type_to_trade_category, match_item_mods_to_trade2, parse_shopper_prompt,
    rollback_pob_runtime, run_pob_runtime_update, slot_name_to_default_trade_category,
    sync_live_to_pob, PobAnointRankRequest, PobAnointRankResult, PobBatchCompareRequest,
    PobBatchCompareResult, PobBatchItemInput, PobCombatConfig, PobCraftAnalysisRequest,
    PobCraftPreviewRequest, PobGemInput, PobImportedSkillGroup, PobItemCompareRequest,
    PobNodePowerRequest, PobParsedItemInfo, PobRuneAdvisorRequest, PobRuneAdvisorResult,
    PobSkillGroupInput, PobSlotDelta, PobSlotWeightsRequest, PobUniqueAdvisorRequest,
    ShopperWantedMod, Trade2EquipmentFilterDefault, Trade2EquipmentFilters, Trade2MatchedMod,
    Trade2QueryOptions, Trade2SelectedMod, Trade2StatCatalog, Trade2UpgradeCandidate,
};
use crate::poe_files::{
    backup_config_ini, get_config_health, read_overrides_state, write_overrides_file,
    FilterOverrides,
};
use crate::pricing::{
    build_trade2_url, canonical_emotion_display_name, ensure_price_cache,
    get_economy_rates_with_force, lookup_currency_ex_sync, lookup_item_price,
    lookup_item_price_with_stack,
};
use crate::state::{
    dynamic_vendor_regex_for_class, is_merc_family_class, AppRuntime, F10RegexSlot,
    PriceHistoryEntry, SharedRuntime, WhisperEntry,
};
use crate::waystone::{self, DangerTier, WaystoneProfileConfig};
use crate::win32_bridge;
use axum::extract::{Path, Query, State};
use axum::http::{header, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::time::Duration;
use tower_http::cors::{AllowHeaders, AllowMethods, AllowOrigin, CorsLayer};

fn is_allowed_local_cors_origin(origin: &str) -> bool {
    let o = origin.trim();
    if o.eq_ignore_ascii_case("tauri://localhost")
        || o.eq_ignore_ascii_case("https://tauri.localhost")
        || o.eq_ignore_ascii_case("http://tauri.localhost")
        || o.eq_ignore_ascii_case("http://127.0.0.1")
        || o.eq_ignore_ascii_case("http://localhost")
    {
        return true;
    }
    let lower = o.to_ascii_lowercase();
    if let Some(port_str) = lower
        .strip_prefix("http://127.0.0.1:")
        .or_else(|| lower.strip_prefix("http://localhost:"))
    {
        return !port_str.is_empty()
            && port_str.bytes().all(|b| b.is_ascii_digit())
            && port_str.parse::<u16>().map(|p| p > 0).unwrap_or(false);
    }
    false
}

fn build_local_cors_layer() -> CorsLayer {
    CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(|origin, _req_parts| {
            origin
                .to_str()
                .map(is_allowed_local_cors_origin)
                .unwrap_or(false)
        }))
        .allow_methods(AllowMethods::list([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::DELETE,
            Method::OPTIONS,
        ]))
        .allow_headers(AllowHeaders::list([
            header::CONTENT_TYPE,
            header::ACCEPT,
            header::AUTHORIZATION,
            header::ORIGIN,
            header::HeaderName::from_static("x-requested-with"),
        ]))
}

pub fn build_router(rt: SharedRuntime) -> Router {
    Router::new()
        .route("/api/status", get(api_status))
        .route("/api/config", get(api_config_get))
        .route("/api/state", get(api_state))
        .route("/api/rescan", post(api_rescan))
        .route("/api/build", get(api_build))
        .route("/api/tree", get(api_tree))
        .route("/api/pob-import", post(api_pob_import))
        .route("/api/pob-target", post(api_pob_target))
        .route("/api/gear/equip", post(api_gear_equip))
        .route("/api/gem-advice", get(api_gem_advice))
        .route("/api/sync/status", get(api_sync_status))
        .route("/api/profile", post(api_post_profile))
        .route("/api/clipboard-pob/dismiss", post(api_clipboard_pob_dismiss))
        .route("/api/import/character-json", post(api_import_character_json))
        .route("/api/oauth/status", get(api_oauth_status))
        .route("/api/oauth/config", post(api_oauth_config))
        .route("/api/oauth/login", post(api_oauth_login))
        .route("/api/oauth/logout", post(api_oauth_logout))
        .route("/api/oauth/characters", get(api_oauth_characters))
        .route("/api/oauth/import", post(api_oauth_import))
        .route(
            "/api/pob/watcher",
            get(api_pob_watcher_get).post(api_pob_watcher_post),
        )
        .route("/api/pob/import-file", post(api_pob_import_file))
        .route("/api/calc/status", get(api_calc_status))
        .route("/api/calc/character", get(api_calc_character))
        .route("/api/calc/sync", post(api_calc_sync))
        .route("/api/calc/config", post(api_calc_config))
        .route("/api/calc/compare", post(api_calc_compare))
        .route("/api/calc/craft-analysis", post(api_calc_craft_analysis))
        .route("/api/calc/craft-preview", post(api_calc_craft_preview))
        .route("/api/calc/trade-url", post(api_calc_trade_url))
        .route("/api/trade2/price-check-query", post(api_calc_trade_url))
        .route("/api/calc/trade-listings", post(api_calc_trade_listings))
        .route("/api/trade2/live-price-check", post(api_calc_trade_listings))
        .route("/api/calc/market-upgrades", post(api_calc_market_upgrades))
        .route("/api/calc/slot-weights", get(api_calc_slot_weights))
        .route("/api/calc/advisor/slots", get(api_calc_advisor_slots))
        .route("/api/calc/advisor/uniques", get(api_calc_advisor_uniques))
        .route("/api/calc/advisor/runes", get(api_calc_advisor_runes))
        .route("/api/calc/advisor/anoints", get(api_calc_advisor_anoints))
        .route(
            "/api/calc/tree/node-power",
            get(api_calc_tree_node_power_get).post(api_calc_tree_node_power_post),
        )
        .route(
            "/api/calc/skills",
            get(api_calc_skills_get).post(api_calc_skills_post),
        )
        .route("/api/calc/gems", get(api_calc_gems_get))
        .route("/api/calc/export-pob", post(api_calc_export_pob))
        .route("/api/pob/update-status", get(api_pob_update_status))
        .route("/api/pob/update", post(api_pob_update))
        .route("/api/pob/rollback", post(api_pob_rollback))
        .route(
            "/api/waystone/profile",
            get(api_waystone_profile_get).post(api_waystone_profile_post),
        )
        .route("/api/waystone/evaluate", post(api_waystone_evaluate))
        .route("/api/waystone/regex", post(api_waystone_regex))
        .route("/api/waystone/f10-pin", post(api_waystone_f10_pin))
        .route("/api/league", get(api_league).post(api_league_post))
        .route("/api/leagues", get(api_leagues_get))
        .route("/api/price", get(api_price))
        .route("/api/economy/rates", get(api_economy_rates))
        .route("/api/roi/session", get(api_roi_session))
        .route("/api/roi/log-drop", post(api_roi_log_drop))
        .route("/api/roi/drop/:id", delete(api_roi_delete_drop))
        .route("/api/roi/map-cost", post(api_roi_map_cost))
        .route("/api/roi/dump-stage", post(api_roi_dump_stage))
        .route("/api/roi/reset-session", post(api_roi_reset_session))
        .route("/api/guides", get(api_guides_list))
        .route("/api/guides/active", get(api_guides_active))
        .route("/api/guides/import", post(api_guides_import))
        .route("/api/guides/select", post(api_guides_select))
        .route("/api/guides/export", post(api_guides_export))
        .route("/api/guides/:id", delete(api_guides_delete))
        .route("/api/macros", get(api_macros_get).post(api_macros_post))
        .route("/api/macros/trigger", post(api_macros_trigger))
        .route("/api/tail", get(api_tail))
        .route("/api/clipboard", get(api_clipboard))
        .route("/api/config-health", get(api_config_health))
        .route("/api/backup-config", post(api_backup_config))
        .route("/api/overrides", get(api_get_overrides).post(api_post_overrides))
        .route("/api/action", post(api_post_action))
        .route("/api/actions", get(api_get_actions))
        .route("/api/hud", get(api_get_hud).post(api_post_hud))
        .route("/api/open-url", post(api_open_url))
        .route("/api/pick-client-log", post(api_pick_client_log))
        .route("/api/open-docs-folder", post(api_open_docs_folder))
        .route("/api/popup-item", get(api_popup_item))
        .route("/api/whisper-bar", get(api_get_whisper_bar).post(api_dismiss_whisper_bar))
        .route("/api/send-chat", post(api_send_chat))
        .route("/api/copy-text", post(api_copy_text))
        .route("/api/price-history", get(api_price_history))
        .route("/api/art/proxy", get(api_art_proxy))
        .layer(build_local_cors_layer())
        .with_state(rt)
}

fn active_class_and_weapon(rt: &AppRuntime) -> (String, Option<String>) {
    let sheet_opt = rt.pob_engine.cached_sheet();
    rt.live
        .read()
        .ok()
        .map(|l| {
            let sheet = sheet_opt.as_ref().or(l.pob_calc.as_ref());
            // Never treat PoB2's boot placeholder ("Mercenary") as the user's real class
            // when both live.character.class is empty and live.pob_import is None!
            let cls = if !l.character.class.trim().is_empty() {
                l.character.class.clone()
            } else if let Some(imp) = l.pob_import.as_ref() {
                let asc = imp
                    .get("ascendClassName")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim();
                let base = imp
                    .get("className")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim();
                if !asc.is_empty() {
                    asc.to_string()
                } else if !base.is_empty() {
                    base.to_string()
                } else {
                    sheet.map(|s| s.class_name.clone()).unwrap_or_default()
                }
            } else {
                String::new()
            };
            let wep = sheet
                .and_then(|s| s.equipped_slots.get("Weapon 1"))
                .map(|sl| {
                    if sl.item_type.eq_ignore_ascii_case("Staff") {
                        let live_wep_is_qstaff = l
                            .equipped_gear
                            .get("Weapon")
                            .or_else(|| l.equipped_gear.get("Weapon 1"))
                            .and_then(|v| v.get("itemClass").and_then(|c| c.as_str()))
                            .map(|c| {
                                let lo = c.to_ascii_lowercase();
                                lo.contains("quarterstaff")
                                    || lo.contains("quarterstav")
                                    || lo.contains("warstaff")
                                    || lo.contains("warstav")
                            })
                            .unwrap_or(false);
                        if sl.sub_type.eq_ignore_ascii_case("Warstaff") || live_wep_is_qstaff {
                            return "Quarterstaff".to_string();
                        }
                    }
                    sl.item_type.clone()
                })
                .or_else(|| {
                    l.equipped_gear
                        .get("Weapon")
                        .and_then(|v| v.get("itemClass").and_then(|c| c.as_str()))
                        .map(String::from)
                });
            (cls, wep)
        })
        .unwrap_or_default()
}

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

async fn api_status(State(rt): State<SharedRuntime>) -> Json<Value> {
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

async fn api_config_get(State(rt): State<SharedRuntime>) -> Json<Value> {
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

async fn api_state(State(rt): State<SharedRuntime>) -> Json<Value> {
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

async fn api_rescan(State(rt): State<SharedRuntime>) -> Json<Value> {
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

async fn api_build(State(rt): State<SharedRuntime>) -> Json<Value> {
    Json(load_active_build(&rt))
}

fn load_static_guide_tree_bytes(rt: &AppRuntime) -> Vec<u8> {
    if let Some(p) = rt.paths.resolve_resource("poe2_build_tree.json") {
        if let Ok(bytes) = std::fs::read(p) {
            return bytes;
        }
    }
    include_bytes!("../resources/poe2_build_tree.json").to_vec()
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

fn merge_guide_overlay_into_atlas(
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
            for n in &atlas.nodes {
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
                let share_nodes =
                    crate::pob::extract_nodes_from_share_code_sync(pack.pob_share_code.trim());
                for nk in &share_nodes {
                    let is_asc = atlas_is_asc_by_key.get(nk).copied().unwrap_or(false);
                    let ord = if is_asc {
                        asc_ord += 1;
                        asc_ord
                    } else {
                        main_ord += 1;
                        main_ord
                    };
                    let bval = json!({
                        "isAsc": is_asc,
                        "note": "",
                        "minLevel": 1,
                        "maxLevel": 100,
                        "weaponSet": 0,
                        "order": ord
                    });
                    build_by_key.insert(nk.clone(), bval);
                }
            }

            if main_ord > 0 || asc_ord > 0 || ws1_ord > 0 || ws2_ord > 0 {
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
            atlas.main_count = guide.get("mainCount").and_then(|v| v.as_u64()).unwrap_or(101) as u32;
            atlas.ws1_count = guide.get("ws1Count").and_then(|v| v.as_u64()).unwrap_or(19) as u32;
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

async fn api_tree(State(rt): State<SharedRuntime>) -> Response {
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
            .map(|g| format!("{}:{}", g.id, g.tree.passives.len()))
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
        live.character.allocated_node_ids = reg_node_ids.clone();
        live.character.allocated_count = Some(reg_node_ids.len() as i32);
        live.character.asc_allocated_count = asc_node_ids.len() as i32;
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
        "allocatedCount": reg_node_ids.len(),
        "ascAllocatedCount": asc_node_ids.len(),
        "stateRev": rev,
        "sheet": val.get("sheet").cloned().unwrap_or(Value::Null),
        "pobImport": pob_import_doc,
        "importMs": val.get("importMs").cloned().unwrap_or_else(|| json!(0))
    })
}

async fn api_pob_import(State(rt): State<SharedRuntime>, Json(body): Json<Value>) -> Json<Value> {
    if body.get("clear").and_then(|v| v.as_bool()).unwrap_or(false) {
        if let Ok(mut live) = rt.live.write() {
            live.pob_import = None;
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
        .unwrap_or("");
    Json(apply_pob_import_code(&rt, code, None).await)
}

async fn api_pob_target(State(rt): State<SharedRuntime>, Json(body): Json<Value>) -> Json<Value> {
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

    let select_spec_index = body.get("selectSpecIndex").and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
    }).map(|n| n as u32);
    let select_skill_set_id = body
        .get("selectSkillSetId")
        .and_then(|v| {
            v.as_str()
                .map(|s| s.trim().to_string())
                .or_else(|| v.as_u64().map(|n| n.to_string()))
        })
        .filter(|s| !s.is_empty());
    let select_item_set_id = body
        .get("selectItemSetId")
        .and_then(|v| {
            v.as_str()
                .map(|s| s.trim().to_string())
                .or_else(|| v.as_u64().map(|n| n.to_string()))
        })
        .filter(|s| !s.is_empty());

    // Stage selection update against existing Target Build (Specs / SkillSets / ItemSets)
    if code.is_empty()
        && (select_spec_index.is_some()
            || select_skill_set_id.is_some()
            || select_item_set_id.is_some())
    {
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

        if let Some(obj) = target.as_object_mut() {
            if let Some(req_idx) = select_spec_index {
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
                        if let Some(sock_map) =
                            sp.get("jewelSocketItems").and_then(|v| v.as_object())
                        {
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
                }
            }

            if let Some(ref req_sid) = select_skill_set_id {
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
                                == Some(req_sid.as_str())
                        })
                    })
                    .cloned();
                if let Some(ss) = matched_ss {
                    obj.insert(
                        "activeSkillSetId".to_string(),
                        Value::String(req_sid.clone()),
                    );
                    obj.insert(
                        "skills".to_string(),
                        ss.get("skills").cloned().unwrap_or_else(|| json!([])),
                    );
                }
            }

            if let Some(ref req_iid) = select_item_set_id {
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
                                == Some(req_iid.as_str())
                        })
                    })
                    .cloned();
                if let Some(is) = matched_is {
                    obj.insert(
                        "activeItemSetId".to_string(),
                        Value::String(req_iid.clone()),
                    );
                    obj.insert(
                        "targetItems".to_string(),
                        is.get("items").cloned().unwrap_or_else(|| json!([])),
                    );
                    obj.insert(
                        "targetAnoint".to_string(),
                        is.get("anoint").cloned().unwrap_or(Value::Null),
                    );
                }
            }
        }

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

static POE2_LEAGUES_CACHE: once_cell::sync::Lazy<
    std::sync::Mutex<Option<(std::time::Instant, Vec<String>)>>,
> = once_cell::sync::Lazy::new(|| std::sync::Mutex::new(None));

fn build_fallback_poe2_leagues(auto_league: &str) -> Vec<String> {
    let base = auto_league.trim();
    let base_lo = base.to_ascii_lowercase();
    let challenge = if base.is_empty()
        || base_lo == "standard"
        || base_lo == "hardcore"
        || base_lo.starts_with("hc ")
        || base_lo.starts_with("hardcore ")
        || base_lo.starts_with("ssf ")
    {
        "Conquerors of Wraeclast"
    } else {
        base
    };
    vec![
        challenge.to_string(),
        format!("Hardcore {}", challenge),
        format!("SSF {}", challenge),
        format!("HC SSF {}", challenge),
        "Standard".to_string(),
        "Hardcore".to_string(),
    ]
}

async fn fetch_all_poe2_leagues_cached(
    client: &reqwest::Client,
    auto_league: &str,
) -> Vec<String> {
    if let Ok(guard) = POE2_LEAGUES_CACHE.lock() {
        if let Some((ts, ref list)) = *guard {
            if ts.elapsed() < Duration::from_secs(900) && !list.is_empty() {
                return list.clone();
            }
        }
    }

    let mut fetched: Vec<String> = Vec::new();
    if let Ok(resp) = client
        .get("https://www.pathofexile.com/api/trade2/data/leagues")
        .header(
            "User-Agent",
            concat!("Omen-PoE2-Companion/", env!("CARGO_PKG_VERSION")),
        )
        .header("Accept", "application/json")
        .timeout(Duration::from_secs(3))
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(val) = resp.json::<Value>().await {
                if let Some(arr) = val.get("result").and_then(|v| v.as_array()) {
                    let mut seen = HashSet::new();
                    for entry in arr {
                        let realm = entry.get("realm").and_then(|v| v.as_str()).unwrap_or("poe2");
                        if !realm.eq_ignore_ascii_case("poe2") {
                            continue;
                        }
                        let id = entry.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
                        if !id.is_empty() && seen.insert(id.to_ascii_lowercase()) {
                            fetched.push(id.to_string());
                        }
                    }
                }
            }
        }
    }

    if !fetched.is_empty() {
        if let Ok(mut guard) = POE2_LEAGUES_CACHE.lock() {
            *guard = Some((std::time::Instant::now(), fetched.clone()));
        }
        return fetched;
    }

    build_fallback_poe2_leagues(auto_league)
}

async fn api_league(State(rt): State<SharedRuntime>) -> Json<Value> {
    ensure_price_cache(&rt, false).await;
    let active_league = rt.active_league();
    let league_override = rt.configured_league_override();
    let c = rt.price_cache.read().unwrap();
    Json(json!({
        "ok": c.loaded,
        "league": active_league,
        "leagueOverride": league_override,
        "divinePrice": c.divine_price,
        "chaosDivinePrice": c.chaos_divine_price,
        "itemCount": c.item_count,
        "error": c.error
    }))
}

async fn api_leagues_get(State(rt): State<SharedRuntime>) -> Json<Value> {
    let active_league = rt.active_league();
    let league_override = rt.configured_league_override();
    let auto_league = rt.auto_detected_league();
    let mut leagues = fetch_all_poe2_leagues_cached(&rt.http_client, &auto_league).await;
    if !active_league.is_empty()
        && !leagues
            .iter()
            .any(|l| l.eq_ignore_ascii_case(&active_league))
    {
        leagues.insert(0, active_league.clone());
    }
    Json(json!({
        "ok": true,
        "activeLeague": active_league,
        "leagueOverride": league_override,
        "leagues": leagues
    }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct LeaguePostBody {
    #[serde(default)]
    league: Option<String>,
}

async fn api_league_post(
    State(rt): State<SharedRuntime>,
    Json(body): Json<LeaguePostBody>,
) -> Json<Value> {
    let raw = body.league.unwrap_or_default();
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(80)
        .collect();
    let new_override = if cleaned.is_empty() || cleaned.eq_ignore_ascii_case("auto") {
        None
    } else {
        Some(cleaned)
    };

    if let Ok(mut cfg) = rt.config.write() {
        cfg.league_override = new_override.clone();
    }
    rt.save_config();

    let effective_league = rt.active_league();
    if let Ok(mut pc) = rt.price_cache.write() {
        pc.loaded = false;
        pc.loaded_at = None;
        pc.league = effective_league.clone();
        pc.by_name.clear();
        pc.by_text.clear();
        pc.history_lru.clear();
        pc.item_count = 0;
        pc.error.clear();
    }
    if let Ok(mut lv) = rt.live.write() {
        lv.league = effective_league.clone();
    }
    rt.bump_state_rev();
    rt.save_live_state(true);

    Json(json!({
        "ok": true,
        "league": effective_league,
        "leagueOverride": new_override
    }))
}

#[derive(Deserialize)]
struct PriceQuery {
    name: Option<String>,
    #[serde(rename = "type")]
    base_type: Option<String>,
    rarity: Option<String>,
    #[serde(rename = "itemClass")]
    item_class: Option<String>,
    #[serde(default)]
    stack: Option<u32>,
}

async fn api_price(State(rt): State<SharedRuntime>, Query(q): Query<PriceQuery>) -> Json<Value> {
    let res = lookup_item_price_with_stack(
        &rt,
        q.name.as_deref().unwrap_or(""),
        q.base_type.as_deref().unwrap_or(""),
        q.rarity.as_deref().unwrap_or(""),
        q.item_class.as_deref().unwrap_or(""),
        q.stack.unwrap_or(1).max(1),
    )
    .await;
    Json(res)
}

#[derive(Deserialize, Default)]
struct EconomyRatesQuery {
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    force: Option<String>,
}

async fn api_economy_rates(
    State(rt): State<SharedRuntime>,
    Query(q): Query<EconomyRatesQuery>,
) -> Json<Value> {
    let cat = q.category.as_deref().unwrap_or("all");
    let force = q
        .force
        .as_deref()
        .map(|s| s == "1" || s.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    Json(get_economy_rates_with_force(&rt, cat, force).await)
}

#[derive(Deserialize)]
struct TailQuery {
    offset: Option<u64>,
}

async fn api_tail(State(rt): State<SharedRuntime>, Query(q): Query<TailQuery>) -> Json<Value> {
    let log_opt = rt.client_log.read().ok().and_then(|g| g.clone());
    if let Some(p) = log_opt {
        if let Ok((txt, next)) = read_log_tail(&p, q.offset.unwrap_or(0)) {
            return Json(json!({ "text": txt, "nextOffset": next }));
        }
    }
    Json(json!({ "text": "", "nextOffset": q.offset.unwrap_or(0) }))
}

async fn api_clipboard(State(rt): State<SharedRuntime>) -> Json<Value> {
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

async fn api_config_health(State(rt): State<SharedRuntime>) -> Json<Value> {
    Json(get_config_health(&rt.paths))
}

async fn api_backup_config(State(rt): State<SharedRuntime>) -> Json<Value> {
    Json(backup_config_ini(&rt.paths))
}

async fn api_get_overrides(State(rt): State<SharedRuntime>) -> Json<Value> {
    Json(read_overrides_state(&rt.paths))
}

async fn api_post_overrides(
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

async fn api_post_action(State(rt): State<SharedRuntime>, Json(body): Json<Value>) -> Json<Value> {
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

async fn api_get_actions(State(rt): State<SharedRuntime>) -> Json<Value> {
    let out = {
        let mut q = rt.pending_actions.lock().unwrap();
        let v = q.clone();
        q.clear();
        v
    };
    Json(json!({ "actions": out }))
}

fn build_hud_sweep_payload(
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

async fn api_get_hud(State(rt): State<SharedRuntime>) -> Json<Value> {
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

async fn api_post_hud(State(rt): State<SharedRuntime>, Json(body): Json<Value>) -> Json<Value> {
    rt.last_browser_hud_ms
        .store(AppRuntime::now_ms(), Ordering::Relaxed);
    let has_real_pob_calc = rt
        .live
        .read()
        .ok()
        .map(|l| l.pob_calc.is_some())
        .unwrap_or(false);

    if let Ok(mut hud) = rt.hud.write() {
        if let Some(s) = body["zone"].as_str() { hud.zone = s.to_string(); }
        if let Some(n) = body["level"].as_i64() { hud.level = n as i32; }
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
        let allow_gear_overwrite = match body.get("baseStateRev").and_then(|v| v.as_u64()) {
            Some(br) => br >= cur_rev,
            None => cur_rev == 0,
        };
        if allow_gear_overwrite {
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
            if let Some(arr) = body["allocatedNodeIds"].as_array() {
                live.character.allocated_node_ids = arr
                    .iter()
                    .filter_map(|v| v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from))
                    .collect();
            }
            // v7.0.7: Persist manual click edits made on an imported PoB2 tree so removed nodes stay
            // removed in PoB2 and survive restarts!
            if let Some(pob_arr) = body.get("pobImportNodes").and_then(|v| v.as_array()) {
                let edited_nodes: Vec<String> = pob_arr
                    .iter()
                    .filter_map(|v| v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from))
                    .collect();
                if let Some(imp_obj) = live.pob_import.as_mut().and_then(|v| v.as_object_mut()) {
                    let keep_set: std::collections::HashSet<&str> =
                        edited_nodes.iter().map(|s| s.as_str()).collect();
                    if let Some(ws_obj) = imp_obj
                        .get_mut("passiveWeaponSets")
                        .and_then(|v| v.as_object_mut())
                    {
                        ws_obj.retain(|k, _| keep_set.contains(k.as_str()));
                    }
                    if let Some(ov_obj) = imp_obj
                        .get_mut("attributeOverrides")
                        .and_then(|v| v.as_object_mut())
                    {
                        ov_obj.retain(|k, _| keep_set.contains(k.as_str()));
                    }
                    imp_obj.insert("nodeCount".to_string(), json!(edited_nodes.len()));
                    imp_obj.insert("nodes".to_string(), json!(edited_nodes));
                }
            }
        }
        // Note: live.location.zone is owned by Rust log_parser (prevents browser syncHud race skipping recentZones/instance updates)
        if let Some(s) = body["zone"].as_str() {
            if live.location.zone.is_empty() && !s.is_empty() && !s.starts_with("Ready (Lvl ") && !s.starts_with("Lvl ") {
                live.location.zone = s.to_string();
            }
        }
        if let Some(n) = body["areaLevel"].as_i64() {
            live.location.area_level = Some(n as i32);
        }
        if let Some(s) = body["zoneTimer"].as_str() {
            if !s.is_empty() { live.location.zone_timer = s.to_string(); }
        }
        if let Some(n) = body["zoneDeaths"].as_i64() {
            live.location.zone_deaths = n as i32;
        }
        if let Some(s) = body["alertTitle"].as_str() { live.hud.alert_title = s.to_string(); }
        if let Some(s) = body["alertBody"].as_str() { live.hud.alert_body = s.to_string(); }
        if let Some(s) = body["itemHeadline"].as_str() { live.hud.item_headline = s.to_string(); }
        if let Some(s) = body["itemDetail"].as_str() { live.hud.item_detail = s.to_string(); }
        if let Some(s) = body["itemPrice"].as_str() { live.hud.item_price = s.to_string(); }
        if let Some(arr) = body["checkedBonuses"].as_array() {
            live.checked_bonuses = arr.iter().filter_map(|v| v.as_str().map(String::from)).collect();
        }
        if allow_gear_overwrite {
            if let Some(v) = body.get("equippedXbow") {
                live.equipped_xbow = if v.is_null() { None } else { Some(v.clone()) };
            }
            if let Some(obj) = body.get("equippedGear").and_then(|v| v.as_object()) {
                let mut eg = HashMap::new();
                for (k, v) in obj {
                    eg.insert(k.clone(), v.clone());
                }
                live.equipped_gear = eg;
            }
        }
        if let Some(v) = body.get("gearSummary") {
            if !v.is_null() { live.gear_summary = Some(v.clone()); }
        }
        if let Some(v) = body.get("lastEvaluatedItem") {
            if !v.is_null() { live.last_evaluated_item = Some(v.clone()); }
        }
    }

    rt.save_live_state(false);
    Json(json!({ "ok": true }))
}

async fn api_open_url(Json(body): Json<Value>) -> Json<Value> {
    let url = body.get("url").and_then(|v| v.as_str()).unwrap_or("");
    let ok = win32_bridge::open_external_url(url);
    Json(json!({ "ok": ok }))
}

async fn api_pick_client_log(State(rt): State<SharedRuntime>) -> Json<Value> {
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

async fn api_open_docs_folder(State(rt): State<SharedRuntime>) -> Json<Value> {
    let _ = std::fs::create_dir_all(&rt.paths.poe2_docs_dir);
    let ok = win32_bridge::open_folder_in_explorer(&rt.paths.poe2_docs_dir);
    Json(json!({ "ok": ok, "path": rt.paths.poe2_docs_dir.to_string_lossy() }))
}

async fn api_popup_item(State(rt): State<SharedRuntime>) -> Json<Value> {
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

async fn api_get_whisper_bar(State(rt): State<SharedRuntime>) -> Json<Value> {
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

async fn api_dismiss_whisper_bar(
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

async fn api_send_chat(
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
struct CopyTextBody {
    #[serde(default)]
    text: String,
}

fn sanitize_copy_text(raw: &str) -> Result<String, &'static str> {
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

async fn api_copy_text(Json(body): Json<CopyTextBody>) -> (StatusCode, Json<Value>) {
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

async fn api_price_history(State(rt): State<SharedRuntime>) -> Json<Value> {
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
fn validate_art_proxy_url(raw: &str) -> Result<(String, &'static str, &'static str), &'static str> {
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

fn art_cache_filename(validated_url: &str, ext: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(validated_url.as_bytes());
    let mut hex = String::with_capacity(32);
    for b in &digest[..16] {
        hex.push_str(&format!("{:02x}", b));
    }
    format!("{hex}.{ext}")
}

#[derive(Deserialize)]
struct ArtProxyQuery {
    #[serde(default)]
    url: String,
}

async fn api_art_proxy(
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

// =========================================================================
// EMBEDDED PATH OF BUILDING 2 CALCULATION & TRADE 2 ENDPOINTS (/api/calc/*)
// =========================================================================

fn current_league(rt: &AppRuntime) -> String {
    rt.active_league()
}

async fn api_calc_status(State(rt): State<SharedRuntime>) -> Json<Value> {
    let st = rt.pob_engine.status();
    let has_sheet = rt.pob_engine.cached_sheet().is_some()
        || rt
            .live
            .read()
            .ok()
            .map(|l| l.pob_calc.is_some())
            .unwrap_or(false);
    let trade_stat_count = tokio::task::spawn_blocking(|| Trade2StatCatalog::global().total_entries)
        .await
        .unwrap_or(0);

    Json(json!({
        "ok": true,
        "ready": st.ready,
        "booting": st.booting,
        "error": st.error,
        "bootMs": st.boot_ms,
        "pobCommit": st.pob_commit,
        "treeVersion": st.tree_version,
        "stateHash": st.state_hash,
        "totalCalcs": st.total_calcs,
        "compareCacheEntries": st.compare_cache_entries,
        "lastCalcMs": st.last_calc_ms,
        "reloadGen": st.reload_gen,
        "usingUserOverride": st.using_user_override,
        "tradeStatCount": trade_stat_count,
        "hasSheet": has_sheet
    }))
}

async fn api_calc_character(State(rt): State<SharedRuntime>) -> Json<Value> {
    let st = rt.pob_engine.status();
    if !st.ready {
        let fallback_sheet = rt.live.read().ok().and_then(|l| l.pob_calc.clone());
        let weakness = fallback_sheet
            .as_ref()
            .map(format_pob_weakness_note)
            .unwrap_or_default();
        return Json(json!({
            "ok": fallback_sheet.is_some(),
            "ready": false,
            "booting": st.booting,
            "error": st.error,
            "sheet": fallback_sheet,
            "weaknessNote": weakness,
            "engineStatus": st
        }));
    }

    let rt_bg = rt.clone();
    let sheet_res = tokio::task::spawn_blocking(move || {
        if let Some(cached) = rt_bg.pob_engine.cached_sheet() {
            Ok(cached)
        } else {
            sync_live_to_pob(&rt_bg, false)
        }
    })
    .await
    .map_err(|e| format!("spawn_blocking join error: {e}"))
    .and_then(|r| r);

    match sheet_res {
        Ok(sheet) => {
            let weakness = format_pob_weakness_note(&sheet);
            let st_now = rt.pob_engine.status();
            Json(json!({
                "ok": true,
                "ready": true,
                "booting": false,
                "sheet": sheet,
                "weaknessNote": weakness,
                "config": sheet.config,
                "engineStatus": st_now
            }))
        }
        Err(err) => Json(json!({
            "ok": false,
            "ready": st.ready,
            "booting": st.booting,
            "error": err,
            "engineStatus": st
        })),
    }
}

async fn api_calc_sync(State(rt): State<SharedRuntime>) -> Json<Value> {
    let st = rt.pob_engine.status();
    if !st.ready {
        return Json(json!({
            "ok": false,
            "ready": false,
            "booting": st.booting,
            "error": st.error.unwrap_or_else(|| "PoB2 engine is still booting".to_string())
        }));
    }
    let rt_bg = rt.clone();
    let res = tokio::task::spawn_blocking(move || sync_live_to_pob(&rt_bg, true))
        .await
        .map_err(|e| format!("spawn_blocking join error: {e}"))
        .and_then(|r| r);

    match res {
        Ok(sheet) => {
            let weakness = format_pob_weakness_note(&sheet);
            Json(json!({
                "ok": true,
                "ready": true,
                "sheet": sheet,
                "weaknessNote": weakness
            }))
        }
        Err(err) => Json(json!({ "ok": false, "ready": true, "error": err })),
    }
}

async fn api_calc_config(State(rt): State<SharedRuntime>, Json(body): Json<Value>) -> Json<Value> {
    let reset = body.get("reset").and_then(|v| v.as_bool()).unwrap_or(false);

    if reset {
        if let Ok(mut cfg) = rt.pob_config.write() {
            *cfg = None;
        }
        if let Ok(mut live) = rt.live.write() {
            live.pob_config = None;
        }
    } else {
        // Start from current user override, or seed cleanly from live computed config WITHOUT
        // freezing derived quest custom_mods or current-zone enemy_level into permanent overrides (M2!)
        let mut next_cfg: PobCombatConfig = match rt.pob_config.read().ok().and_then(|g| g.clone()) {
            Some(existing) => existing,
            None => {
                let mut base = rt
                    .live
                    .read()
                    .ok()
                    .and_then(|l| {
                        l.pob_calc
                            .as_ref()
                            .map(|s| s.config.clone())
                            .or_else(|| Some(build_character_input_from_live(&l, None, None).config))
                    })
                    .unwrap_or_default();
                base.custom_mods.clear();
                base.imported_config_inputs.clear();
                base.enemy_level = None;
                base
            }
        };

        if let Some(auto_rp) = body.get("autoResistancePenalty").and_then(|v| v.as_bool()) {
            next_cfg.auto_resistance_penalty = auto_rp;
        }
        if let Some(rp) = body.get("resistancePenalty").and_then(|v| v.as_i64()) {
            next_cfg.resistance_penalty = rp.clamp(-60, 0) as i32;
            if body.get("autoResistancePenalty").is_none() {
                next_cfg.auto_resistance_penalty = false;
            }
        }
        if let Some(boss) = body.get("enemyIsBoss").and_then(|v| v.as_str()) {
            let valid = match boss {
                "None" | "Boss" | "Pinnacle" | "Uber" => boss,
                _ => "None",
            };
            next_cfg.enemy_is_boss = valid.to_string();
        }
        if let Some(v) = body.get("enemyLevel") {
            if v.is_null() {
                next_cfg.enemy_level = None;
            } else if let Some(n) = v.as_u64() {
                next_cfg.enemy_level = if n > 0 { Some(n.clamp(1, 100) as u32) } else { None };
            }
        }
        if let Some(dist) = body.get("enemyDistance").and_then(|v| v.as_u64()) {
            next_cfg.enemy_distance = dist.clamp(0, 200) as u32;
        }
        if let Some(b) = body.get("fullMana").and_then(|v| v.as_bool()) {
            next_cfg.full_mana = b;
        }
        if let Some(b) = body.get("onslaught").and_then(|v| v.as_bool()) {
            next_cfg.onslaught = b;
        }
        if let Some(b) = body.get("leeching").and_then(|v| v.as_bool()) {
            next_cfg.leeching = b;
        }
        if let Some(b) = body.get("enemyShocked").and_then(|v| v.as_bool()) {
            next_cfg.enemy_shocked = b;
        }
        if let Some(b) = body.get("enemyBlinded").and_then(|v| v.as_bool()) {
            next_cfg.enemy_blinded = b;
        }
        if let Some(b) = body.get("moving").and_then(|v| v.as_bool()) {
            next_cfg.moving = b;
        }
        // Extended PoE 2 combat mechanics (v5.1)
        if let Some(b) = body.get("useFrenzyCharges").and_then(|v| v.as_bool()) {
            next_cfg.use_frenzy_charges = b;
        }
        if let Some(v) = body.get("frenzyCharges") {
            if v.is_null() {
                next_cfg.frenzy_charges = None;
            } else if let Some(n) = v.as_u64() {
                next_cfg.frenzy_charges = if n > 0 { Some(n.clamp(1, 15) as u32) } else { None };
            }
        }
        if let Some(b) = body.get("usePowerCharges").and_then(|v| v.as_bool()) {
            next_cfg.use_power_charges = b;
        }
        if let Some(v) = body.get("powerCharges") {
            if v.is_null() {
                next_cfg.power_charges = None;
            } else if let Some(n) = v.as_u64() {
                next_cfg.power_charges = if n > 0 { Some(n.clamp(1, 15) as u32) } else { None };
            }
        }
        if let Some(b) = body.get("useEnduranceCharges").and_then(|v| v.as_bool()) {
            next_cfg.use_endurance_charges = b;
        }
        if let Some(v) = body.get("enduranceCharges") {
            if v.is_null() {
                next_cfg.endurance_charges = None;
            } else if let Some(n) = v.as_u64() {
                next_cfg.endurance_charges = if n > 0 { Some(n.clamp(1, 15) as u32) } else { None };
            }
        }
        if let Some(v) = body.get("rage") {
            if v.is_null() {
                next_cfg.rage = None;
            } else if let Some(n) = v.as_u64() {
                next_cfg.rage = if n > 0 { Some(n.clamp(1, 100) as u32) } else { None };
            }
        }
        if let Some(v) = body.get("shockEffect") {
            if v.is_null() {
                next_cfg.shock_effect = None;
            } else if let Some(n) = v.as_u64() {
                next_cfg.shock_effect = if n > 0 { Some(n.clamp(1, 100) as u32) } else { None };
            }
        }
        if let Some(b) = body.get("enemyFireExposure").and_then(|v| v.as_bool()) {
            next_cfg.enemy_fire_exposure = b;
        }
        if let Some(b) = body.get("enemyColdExposure").and_then(|v| v.as_bool()) {
            next_cfg.enemy_cold_exposure = b;
        }
        if let Some(b) = body.get("enemyLightningExposure").and_then(|v| v.as_bool()) {
            next_cfg.enemy_lightning_exposure = b;
        }
        if let Some(b) = body.get("enemyArmourBroken").and_then(|v| v.as_bool()) {
            next_cfg.enemy_armour_broken = b;
        }
        if let Some(v) = body.get("tailwindStacks") {
            if v.is_null() {
                next_cfg.tailwind_stacks = None;
            } else if let Some(n) = v.as_u64() {
                next_cfg.tailwind_stacks = if n > 0 { Some(n.clamp(1, 10) as u32) } else { None };
            }
        }
        if let Some(b) = body.get("arcaneSurge").and_then(|v| v.as_bool()) {
            next_cfg.arcane_surge = b;
        }
        if let Some(cm_val) = body.get("customMods") {
            if let Some(arr) = cm_val.as_array() {
                next_cfg.custom_mods = arr
                    .iter()
                    .filter_map(|v| v.as_str().map(|s| s.trim().chars().take(200).collect::<String>()))
                    .filter(|s| !s.is_empty())
                    .take(64)
                    .collect();
            } else if let Some(s) = cm_val.as_str() {
                next_cfg.custom_mods = s
                    .lines()
                    .map(|l| l.trim().chars().take(200).collect::<String>())
                    .filter(|l| !l.is_empty())
                    .take(64)
                    .collect();
            }
        }

        if let Ok(mut cfg) = rt.pob_config.write() {
            *cfg = Some(next_cfg.clone());
        }
        if let Ok(mut live) = rt.live.write() {
            live.pob_config = Some(next_cfg);
        }
    }

    if !rt.pob_engine.status().ready {
        rt.save_live_state(true);
        let cfg = rt.pob_config.read().ok().and_then(|g| g.clone());
        return Json(json!({ "ok": true, "ready": false, "config": cfg, "reset": reset }));
    }

    let rt_bg = rt.clone();
    let res = tokio::task::spawn_blocking(move || {
        let sheet = sync_live_to_pob(&rt_bg, true)?;
        rt_bg.save_live_state(true);
        Ok::<_, String>(sheet)
    })
    .await
    .map_err(|e| format!("spawn_blocking join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok(sheet) => {
            let weakness = format_pob_weakness_note(&sheet);
            Json(json!({
                "ok": true,
                "ready": true,
                "reset": reset,
                "sheet": sheet,
                "config": sheet.config,
                "weaknessNote": weakness
            }))
        }
        Err(err) => Json(json!({ "ok": false, "error": err })),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CalcCompareBody {
    #[serde(alias = "raw")]
    raw_text: String,
    #[serde(default)]
    slot_name: Option<String>,
    #[serde(default)]
    simulate_fair_sockets: Option<bool>,
    #[serde(default)]
    mirror_to_inspector: bool,
}

async fn api_calc_compare(
    State(rt): State<SharedRuntime>,
    Json(body): Json<CalcCompareBody>,
) -> Json<Value> {
    let cleaned_raw = strip_unusable_warning(&body.raw_text);
    if cleaned_raw.trim().is_empty() {
        return Json(json!({ "ok": false, "error": "Empty item text" }));
    }
    let st = rt.pob_engine.status();
    if !st.ready {
        return Json(json!({
            "ok": false,
            "ready": false,
            "booting": st.booting,
            "error": st.error.unwrap_or_else(|| "PoB2 engine is still booting".to_string())
        }));
    }

    let league = current_league(&rt);
    let rt_bg = rt.clone();
    let league_bg = league.clone();
    let raw_for_price = cleaned_raw.clone();
    let mirror_to_inspector = body.mirror_to_inspector;
    let req = PobItemCompareRequest {
        raw_text: cleaned_raw,
        slot_name: body.slot_name,
        simulate_fair_sockets: body.simulate_fair_sockets.unwrap_or(true),
    };

    let calc_res = tokio::task::spawn_blocking(move || {
        // State-hash memoized (<1ms no-op when unchanged) so cleared imports or gear swaps never serve stale sheets (LOW-3)
        let _ = sync_live_to_pob(&rt_bg, false);
        let cmp = rt_bg
            .pob_engine
            .compare_item(req, Duration::from_secs(12))?;
        let (matched_mods, pseudo_mods, eq_defaults, default_trade_url, default_filter_count) =
            if let Some(ref parsed) = cmp.parsed_item {
                let matched = match_item_mods_to_trade2(parsed);
                let pseudos = build_pseudo_mods_for_item(parsed);
                let eq_defs = build_equipment_filter_defaults(parsed);
                let (selected, eq_filters_opt) =
                    build_default_price_check_selection(&matched, &pseudos, &eq_defs);
                let q = build_rare_price_check_query(
                    parsed,
                    &selected,
                    eq_filters_opt.as_ref(),
                    &league_bg,
                    false,
                );
                (matched, pseudos, eq_defs, q.url, q.filter_count)
            } else {
                (Vec::new(), Vec::new(), Vec::new(), String::new(), 0)
            };
        Ok::<_, String>((
            cmp,
            matched_mods,
            pseudo_mods,
            eq_defaults,
            default_trade_url,
            default_filter_count,
        ))
    })
    .await
    .map_err(|e| format!("spawn_blocking join error: {e}"))
    .and_then(|r| r);

    match calc_res {
        Ok((cmp, matched_mods, pseudo_mods, eq_defaults, default_trade_url, default_filter_count)) => {
            // Gate #5 C3: Always price non-equippable bulk items (Currency, Runes, Soul Cores, Omens,
            // Distilled Emotions, Tablets, Fragments) even when PoB2 returns parsed_item: None!
            let price = if let Some(ref p) = cmp.parsed_item {
                let lookup_name = if !p.title.is_empty() { &p.title } else { &p.name };
                lookup_item_price(&rt, lookup_name, &p.base_name, &p.rarity, &p.item_type).await
            } else {
                let mut item_class = "";
                let mut rarity = "";
                let mut header_lines: Vec<&str> = Vec::new();
                for ln in raw_for_price.lines() {
                    let t = ln.trim();
                    if t.starts_with("--------") {
                        break;
                    }
                    if let Some(rest) = t.strip_prefix("Item Class:") {
                        item_class = rest.trim();
                    } else if let Some(rest) = t.strip_prefix("Rarity:") {
                        rarity = rest.trim();
                    } else if !t.is_empty() {
                        header_lines.push(t);
                    }
                }
                let name = header_lines.first().copied().unwrap_or("");
                let base = header_lines.get(1).copied().unwrap_or(name);
                if !name.is_empty() {
                    lookup_item_price(&rt, name, base, rarity, item_class).await
                } else {
                    json!({ "found": false, "label": "Check Trade 2", "league": league })
                }
            };
            let resolved_trade_url = if default_trade_url.is_empty() {
                price["tradeUrl"].as_str().unwrap_or("").to_string()
            } else {
                default_trade_url
            };

            // Phase 0: Mirror Ctrl+D item cleanly into Tab 4 Inspector without mutating equipped_gear!
            if mirror_to_inspector {
                let best_slot = cmp.best_slot.clone().unwrap_or_default();
                let best_verdict = cmp
                    .best
                    .as_ref()
                    .map(|b| b.verdict.clone())
                    .unwrap_or_default();
                let best_dps_pct = cmp
                    .best
                    .as_ref()
                    .map(|b| b.clear_dps_pct)
                    .unwrap_or(0.0);
                let best_ehp_pct = cmp.best.as_ref().map(|b| b.ehp_pct).unwrap_or(0.0);

                let mirrored = if let Some(ref p) = cmp.parsed_item {
                    let display_name = if !p.title.is_empty()
                        && !p.base_name.is_empty()
                        && p.title != p.base_name
                    {
                        format!("{} {}", p.title, p.base_name)
                    } else if !p.name.is_empty() {
                        p.name.clone()
                    } else {
                        p.base_name.clone()
                    };
                    let headline = if !best_verdict.is_empty() {
                        format!(
                            "{} ({:+.1}% DPS / {:+.1}% eHP)",
                            best_verdict, best_dps_pct, best_ehp_pct
                        )
                    } else {
                        display_name.clone()
                    };
                    let detail = if !best_slot.is_empty() {
                        format!("Ctrl+D Inspector · {}", best_slot)
                    } else {
                        "Ctrl+D Inspector".to_string()
                    };
                    json!({
                        "displayName": display_name,
                        "name": if !p.title.is_empty() { &p.title } else { &p.name },
                        "base": p.base_name,
                        "itemClass": p.item_type,
                        "rarity": p.rarity,
                        "slot": best_slot,
                        "ilvl": p.item_level,
                        "totalDps": p.weapon.as_ref().map(|w| w.total_dps).unwrap_or(0.0),
                        "physDps": p.weapon.as_ref().map(|w| w.phys_dps).unwrap_or(0.0),
                        "eleDps": p.weapon.as_ref().map(|w| w.ele_dps).unwrap_or(0.0),
                        "aps": p.weapon.as_ref().map(|w| w.attack_rate).unwrap_or(0.0),
                        "headline": headline,
                        "detail": detail,
                        "raw": raw_for_price,
                        "verdict": best_verdict,
                        "clearDpsPct": best_dps_pct,
                        "ehpPct": best_ehp_pct,
                        "mirroredFromCtrlD": true,
                        "mirroredAt": Utc::now().to_rfc3339()
                    })
                } else {
                    let meta = parse_item_header_meta(&raw_for_price);
                    json!({
                        "displayName": meta.name,
                        "name": meta.name,
                        "base": meta.base,
                        "itemClass": meta.item_class,
                        "rarity": meta.rarity,
                        "slot": best_slot,
                        "ilvl": meta.item_level,
                        "headline": meta.name,
                        "detail": "Ctrl+D Inspector",
                        "raw": raw_for_price,
                        "mirroredFromCtrlD": true,
                        "mirroredAt": Utc::now().to_rfc3339()
                    })
                };

                if let Ok(mut live) = rt.live.write() {
                    live.last_evaluated_item = Some(mirrored);
                }
                rt.bump_state_rev();
                rt.save_live_state(false);
            }

            // Auto-record session price-check history entry (newest first, max 40)
            {
                let (h_name, h_base, h_rarity) = if let Some(ref p) = cmp.parsed_item {
                    let nm = if !p.title.is_empty() {
                        p.title.clone()
                    } else {
                        p.name.clone()
                    };
                    (nm, p.base_name.clone(), p.rarity.clone())
                } else {
                    let meta = parse_item_header_meta(&raw_for_price);
                    (meta.name, meta.base, meta.rarity)
                };
                if !h_name.trim().is_empty() || !h_base.trim().is_empty() {
                    let p_found = price.get("found").and_then(|v| v.as_bool()).unwrap_or(false);
                    let p_ex = if p_found {
                        price
                            .get("exalted")
                            .or_else(|| price.get("priceExalted"))
                            .and_then(|v| v.as_f64())
                            .filter(|v| v.is_finite() && *v > 0.0)
                    } else {
                        None
                    };
                    let p_disp = if p_found {
                        price
                            .get("label")
                            .and_then(|v| v.as_str())
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(String::from)
                    } else {
                        None
                    };
                    let p_icon = price
                        .get("iconUrl")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| s.starts_with("https://"))
                        .map(String::from);
                    rt.record_price_history(PriceHistoryEntry {
                        id: String::new(),
                        ts_ms: AppRuntime::now_ms(),
                        name: h_name,
                        base_name: h_base,
                        rarity: h_rarity,
                        slot_name: cmp.best_slot.clone().unwrap_or_default(),
                        icon_url: p_icon,
                        verdict: cmp
                            .best
                            .as_ref()
                            .map(|b| b.verdict.clone())
                            .unwrap_or_default(),
                        clear_dps_pct: cmp
                            .best
                            .as_ref()
                            .map(|b| b.clear_dps_pct)
                            .unwrap_or(0.0),
                        ehp_pct: cmp.best.as_ref().map(|b| b.ehp_pct).unwrap_or(0.0),
                        fast_ex: p_ex,
                        fair_ex: p_ex,
                        high_ex: p_ex,
                        fair_display: p_disp,
                        confidence: p_ex.map(|_| "high".to_string()),
                        fair_tag: None,
                        trade_url: resolved_trade_url.clone(),
                        listing_count: 0,
                    });
                }
            }

            let ok = cmp.error.is_none();
            Json(json!({
                "ok": ok,
                "ready": true,
                "compare": cmp,
                "matchedMods": matched_mods,
                "pseudoMods": pseudo_mods,
                "equipmentDefaults": eq_defaults,
                "defaultTradeUrl": resolved_trade_url,
                "defaultFilterCount": default_filter_count,
                "price": price,
                "league": league
            }))
        }
        Err(err) => Json(json!({ "ok": false, "ready": true, "error": err })),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CalcCraftAnalysisBody {
    #[serde(alias = "raw")]
    raw_text: String,
    #[serde(default)]
    slot_name: Option<String>,
    #[serde(default)]
    mode: Option<String>,
}

async fn api_calc_craft_analysis(
    State(rt): State<SharedRuntime>,
    Json(body): Json<CalcCraftAnalysisBody>,
) -> Json<Value> {
    let cleaned_raw = strip_unusable_warning(&body.raw_text);
    if cleaned_raw.trim().is_empty() {
        return Json(json!({ "ok": false, "error": "Empty item text" }));
    }
    let st = rt.pob_engine.status();
    if !st.ready {
        return Json(json!({
            "ok": false,
            "ready": false,
            "booting": st.booting,
            "error": st.error.unwrap_or_else(|| "PoB2 engine is still booting".to_string())
        }));
    }

    let mode = match body
        .mode
        .as_deref()
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("full") => "full".to_string(),
        _ => "quick".to_string(),
    };

    let req = PobCraftAnalysisRequest {
        raw_text: cleaned_raw,
        slot_name: body.slot_name,
        mode,
    };

    let rt_bg = rt.clone();
    let calc_res = tokio::task::spawn_blocking(move || {
        let _ = sync_live_to_pob(&rt_bg, false);
        rt_bg.pob_engine.analyze_craft(req, Duration::from_secs(10))
    })
    .await
    .map_err(|e| format!("spawn_blocking join error: {e}"))
    .and_then(|r| r);

    let mut result = match calc_res {
        Ok(r) => r,
        Err(err) => return Json(json!({ "ok": false, "ready": true, "error": err })),
    };

    // Non-blocking if price cache is already warm within 15m TTL
    ensure_price_cache(&rt, false).await;

    if let Ok(cache) = rt.price_cache.read() {
        let div_rate = if cache.divine_price.is_finite() && cache.divine_price > 0.0 {
            cache.divine_price
        } else {
            300.0
        };

        for action in &mut result.actions {
            if action.currency_items.is_empty() {
                continue;
            }
            let mut total_ex = 0.0f64;
            let mut all_found = true;
            let mut breakdown: Vec<String> = Vec::with_capacity(action.currency_items.len());

            for item_name in &action.currency_items {
                let px_opt = lookup_currency_ex_sync(&cache, item_name).or_else(|| {
                    if item_name.eq_ignore_ascii_case("exalted orb") {
                        Some(1.0)
                    } else if item_name.eq_ignore_ascii_case("divine orb") {
                        Some(div_rate)
                    } else {
                        None
                    }
                });
                match px_opt {
                    Some(px) if px.is_finite() && px >= 0.0 => {
                        total_ex += px;
                        breakdown.push(format!("{}: {:.1} Ex", item_name, px));
                    }
                    _ => {
                        all_found = false;
                        breakdown.push(format!("{}: ? Ex", item_name));
                    }
                }
            }

            action.price_breakdown = Some(json!(breakdown));
            if all_found && total_ex.is_finite() && total_ex >= 0.0 {
                let cost_ex = (total_ex * 100.0).round() / 100.0;
                let cost_div = ((cost_ex / div_rate) * 1000.0).round() / 1000.0;
                action.cost_ex = Some(cost_ex);
                action.cost_div = Some(cost_div);
                if cost_ex > 0.0 && action.ev_score.is_finite() {
                    let ratio = action.ev_score / cost_ex;
                    if ratio.is_finite() {
                        action.ev_per_exalt = Some((ratio * 1000.0).round() / 1000.0);
                    }
                }
            }
        }

        // Also enrich full-mode essence/bloodvial/emotion detail lists with live Exalt costs
        for list in [
            &mut result.essences,
            &mut result.bloodvials,
            &mut result.emotions,
        ] {
            for entry in list.iter_mut() {
                if let Some(nm) = entry.get("name").and_then(|v| v.as_str()).map(String::from) {
                    if let Some(px) = lookup_currency_ex_sync(&cache, &nm) {
                        if px.is_finite() && px >= 0.0 {
                            let cost_ex = (px * 100.0).round() / 100.0;
                            if let Some(obj) = entry.as_object_mut() {
                                obj.insert("costEx".to_string(), json!(cost_ex));
                                if let Some(ev) = obj
                                    .get("evScore")
                                    .or_else(|| obj.get("deltaScore"))
                                    .and_then(|v| v.as_f64())
                                {
                                    if cost_ex > 0.0 && ev.is_finite() {
                                        let ratio = ev / cost_ex;
                                        if ratio.is_finite() {
                                            obj.insert(
                                                "evPerExalt".to_string(),
                                                json!((ratio * 1000.0).round() / 1000.0),
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let ok_flag = result.ok && result.error.is_none();
    let mut val = serde_json::to_value(&result).unwrap_or_else(|_| json!({}));
    if let Some(obj) = val.as_object_mut() {
        obj.insert("ok".to_string(), json!(ok_flag));
        obj.insert("ready".to_string(), json!(true));
    }
    Json(val)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CalcCraftPreviewBody {
    #[serde(alias = "raw")]
    raw_text: String,
    #[serde(default)]
    slot_name: Option<String>,
    #[serde(default)]
    mod_id: String,
    #[serde(default)]
    mod_text: String,
}

async fn api_calc_craft_preview(
    State(rt): State<SharedRuntime>,
    Json(body): Json<CalcCraftPreviewBody>,
) -> Json<Value> {
    let cleaned_raw = strip_unusable_warning(&body.raw_text);
    if cleaned_raw.trim().is_empty() {
        return Json(json!({ "ok": false, "error": "Empty item text" }));
    }
    if body.mod_id.trim().is_empty() && body.mod_text.trim().is_empty() {
        return Json(json!({ "ok": false, "error": "Missing modId or modText" }));
    }
    let st = rt.pob_engine.status();
    if !st.ready {
        return Json(json!({
            "ok": false,
            "ready": false,
            "booting": st.booting,
            "error": st.error.unwrap_or_else(|| "PoB2 engine is still booting".to_string())
        }));
    }

    let req = PobCraftPreviewRequest {
        raw_text: cleaned_raw,
        slot_name: body.slot_name,
        mod_id: body.mod_id,
        mod_text: body.mod_text,
    };

    let rt_bg = rt.clone();
    let res = tokio::task::spawn_blocking(move || {
        let _ = sync_live_to_pob(&rt_bg, false);
        rt_bg
            .pob_engine
            .preview_craft_mod(req, Duration::from_secs(10))
    })
    .await
    .map_err(|e| format!("spawn_blocking join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok(preview) => Json(serde_json::to_value(preview).unwrap_or_else(|_| json!({ "ok": false }))),
        Err(err) => Json(json!({ "ok": false, "ready": true, "error": err })),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CalcTradeUrlBody {
    #[serde(default, alias = "item")]
    parsed_item: Option<PobParsedItemInfo>,
    #[serde(default)]
    raw_text: Option<String>,
    #[serde(default)]
    selected_mods: Vec<Trade2SelectedMod>,
    #[serde(default)]
    equipment_filters: Option<Trade2EquipmentFilters>,
    #[serde(default)]
    include_base_type: bool,
    #[serde(default)]
    league: Option<String>,
    #[serde(default)]
    status_mode: Option<String>,
    #[serde(default)]
    corrupted: Option<bool>,
    #[serde(default)]
    sanctified: Option<bool>,
    #[serde(default)]
    ilvl_min: Option<u32>,
    #[serde(default)]
    quality_min: Option<u32>,
    #[serde(default)]
    any_explicit: Option<bool>,
}

impl CalcTradeUrlBody {
    fn price_check_options(&self) -> Trade2PriceCheckOptions {
        Trade2PriceCheckOptions {
            status_mode: self.status_mode.clone(),
            corrupted: self.corrupted,
            sanctified: self.sanctified,
            ilvl_min: self.ilvl_min,
            quality_min: self.quality_min,
            any_explicit: self.any_explicit,
        }
    }
}

async fn resolve_trade_url_inputs(
    rt: &SharedRuntime,
    body: &CalcTradeUrlBody,
) -> Result<
    (
        PobParsedItemInfo,
        Vec<Trade2SelectedMod>,
        Option<Trade2EquipmentFilters>,
        Vec<Trade2MatchedMod>,
        Vec<Trade2MatchedMod>,
        Vec<Trade2EquipmentFilterDefault>,
    ),
    String,
> {
    let parsed = if let Some(ref p) = body.parsed_item {
        p.clone()
    } else if let Some(ref raw) = body.raw_text {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("rawText is empty".to_string());
        }
        let pob = rt.pob_engine.clone();
        let raw_owned = trimmed.to_string();
        let cmp = tokio::task::spawn_blocking(move || {
            pob.compare_item(
                PobItemCompareRequest {
                    raw_text: raw_owned,
                    slot_name: None,
                    simulate_fair_sockets: false,
                },
                Duration::from_secs(10),
            )
        })
        .await
        .map_err(|e| format!("parse join error: {e}"))?
        .map_err(|e| format!("item parse error: {e}"))?;
        cmp.parsed_item
            .ok_or_else(|| cmp.error.unwrap_or_else(|| "Failed to parse rawText item".to_string()))?
    } else {
        return Err("Either parsedItem or rawText is required".to_string());
    };

    let mut matched = match_item_mods_to_trade2(&parsed);
    let pseudos = build_pseudo_mods_for_item(&parsed);
    let eq_defaults = build_equipment_filter_defaults(&parsed);
    // Align individual ele res defaultChecked with pseudo_total_elemental_resistance rule
    if pseudos
        .iter()
        .any(|p| p.default_checked && p.stat_id == "pseudo.pseudo_total_elemental_resistance")
    {
        for m in &mut matched {
            let lo = m.trade_text.to_ascii_lowercase();
            if lo.contains("fire resistance")
                || lo.contains("cold resistance")
                || lo.contains("lightning resistance")
                || lo.contains("all elemental resistances")
            {
                m.default_checked = false;
            }
        }
    }

    let (selected_mods, eq_filters) = if !body.selected_mods.is_empty() || body.equipment_filters.is_some() || body.parsed_item.is_some() {
        (body.selected_mods.clone(), body.equipment_filters.clone())
    } else {
        build_default_price_check_selection(&matched, &pseudos, &eq_defaults)
    };

    Ok((parsed, selected_mods, eq_filters, matched, pseudos, eq_defaults))
}

async fn api_calc_trade_url(
    State(rt): State<SharedRuntime>,
    Json(body): Json<CalcTradeUrlBody>,
) -> Json<Value> {
    let league = body
        .league
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| current_league(&rt));
    let mut opts = body.price_check_options();
    let (parsed_item, selected_mods, eq_filters, matched_mods, pseudo_mods, eq_defaults) =
        match resolve_trade_url_inputs(&rt, &body).await {
            Ok(v) => v,
            Err(e) => return Json(json!({ "ok": false, "error": e })),
        };
    // Default uncorrupted rawText price-check queries to corrupted=false unless caller explicitly set corrupted
    if body.parsed_item.is_none() && opts.corrupted.is_none() && !parsed_item.corrupted {
        opts.corrupted = Some(false);
    }
    let include_base_type = body.include_base_type;

    let res = tokio::task::spawn_blocking(move || {
        build_rare_price_check_query_with_options(
            &parsed_item,
            &selected_mods,
            eq_filters.as_ref(),
            &league,
            include_base_type,
            &opts,
        )
    })
    .await;

    match res {
        Ok(q) => Json(json!({
            "ok": true,
            "url": q.url,
            "queryJson": q.query_json,
            "filterCount": q.filter_count,
            "complexityUsed": q.complexity_used,
            "tradeApiCategory": q.trade_api_category,
            "matchedMods": matched_mods,
            "pseudoMods": pseudo_mods,
            "equipmentDefaults": eq_defaults
        })),
        Err(e) => Json(json!({ "ok": false, "error": format!("trade url error: {e}") })),
    }
}

async fn api_calc_trade_listings(
    State(rt): State<SharedRuntime>,
    Json(body): Json<CalcTradeUrlBody>,
) -> Json<Value> {
    // MEDIUM-4 fix: warm price cache BEFORE resolving league & building Trade 2 query URL!
    ensure_price_cache(&rt, false).await;
    let league = body
        .league
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| current_league(&rt));
    let league_q = league.clone();
    let opts = body.price_check_options();
    let (parsed_item, selected_mods, eq_filters, _, _, _) =
        match resolve_trade_url_inputs(&rt, &body).await {
            Ok(v) => v,
            Err(e) => return Json(json!({ "ok": false, "error": e })),
        };
    let hist_name = if !parsed_item.title.is_empty() {
        parsed_item.title.clone()
    } else {
        parsed_item.name.clone()
    };
    let hist_base = parsed_item.base_name.clone();
    let hist_rarity = parsed_item.rarity.clone();
    let include_base_type = body.include_base_type;

    let query_res = tokio::task::spawn_blocking(move || {
        build_rare_price_check_query_with_options(
            &parsed_item,
            &selected_mods,
            eq_filters.as_ref(),
            &league_q,
            include_base_type,
            &opts,
        )
    })
    .await;

    let q = match query_res {
        Ok(q) => q,
        Err(e) => {
            return Json(json!({ "ok": false, "error": format!("trade query build error: {e}") }))
        }
    };

    let price_snapshot = rt.price_cache.read().map(|c| c.clone()).unwrap_or_default();
    let res = fetch_live_trade2_listings(
        &rt.http_client,
        &league,
        &q.query_json,
        &q.url,
        &price_snapshot,
    )
    .await;

    if res.ok && (!hist_name.trim().is_empty() || !hist_base.trim().is_empty()) {
        let first_icon = res.listings.iter().find_map(|l| l.icon_url.clone());
        rt.record_price_history(PriceHistoryEntry {
            id: String::new(),
            ts_ms: AppRuntime::now_ms(),
            name: hist_name,
            base_name: hist_base,
            rarity: hist_rarity,
            slot_name: String::new(),
            icon_url: first_icon,
            verdict: String::new(),
            clear_dps_pct: 0.0,
            ehp_pct: 0.0,
            fast_ex: res.fast_ex,
            fair_ex: res.fair_ex,
            high_ex: res.high_ex,
            fair_display: res.fair_display.clone().or_else(|| res.median_price_display.clone()),
            confidence: res.confidence.clone(),
            fair_tag: res.fair_tag.clone(),
            trade_url: res.trade_url.clone(),
            listing_count: res.listings.len(),
        });
    }

    Json(serde_json::to_value(res).unwrap_or_else(|_| json!({ "ok": false, "error": "serialization error" })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SlotWeightsQuery {
    slot: String,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    max_price: Option<u32>,
    #[serde(default)]
    item_category: Option<String>,
}

async fn api_calc_slot_weights(
    State(rt): State<SharedRuntime>,
    Query(q): Query<SlotWeightsQuery>,
) -> Json<Value> {
    if q.slot.trim().is_empty() {
        return Json(json!({ "ok": false, "error": "Missing slot parameter" }));
    }
    let st = rt.pob_engine.status();
    if !st.ready {
        return Json(json!({
            "ok": false,
            "ready": false,
            "booting": st.booting,
            "error": st.error.unwrap_or_else(|| "PoB2 engine is still booting".to_string())
        }));
    }

    let league = current_league(&rt);
    let mode = q.mode.unwrap_or_else(|| "balanced".to_string());
    let rt_bg = rt.clone();

    let res = tokio::task::spawn_blocking(move || {
        let sheet = match rt_bg.pob_engine.cached_sheet() {
            Some(s) => s,
            None => sync_live_to_pob(&rt_bg, false)?,
        };
        let weights = rt_bg.pob_engine.compute_slot_weights(
            PobSlotWeightsRequest {
                slot_name: q.slot,
                mode,
                item_category: q.item_category,
                max_mods: Some(36),
            },
            Duration::from_secs(20),
        )?;
        let trade_query = build_weighted_upgrade_query(
            &weights,
            &league,
            &Trade2QueryOptions {
                max_level: Some(sheet.level),
                max_price: q.max_price,
                max_price_currency: None,
                status: Some("securable".to_string()),
                min_weight: None,
                non_unique_only: true,
                ..Default::default()
            },
        );
        Ok::<_, String>((weights, trade_query))
    })
    .await
    .map_err(|e| format!("spawn_blocking join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok((weights, trade_query)) => Json(json!({
            "ok": weights.error.is_none(),
            "ready": true,
            "weights": weights,
            "tradeQuery": trade_query
        })),
        Err(err) => Json(json!({ "ok": false, "ready": true, "error": err })),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdvisorSlotsQuery {
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    max_price: Option<u32>,
}

async fn api_calc_advisor_slots(
    State(rt): State<SharedRuntime>,
    Query(q): Query<AdvisorSlotsQuery>,
) -> Json<Value> {
    let st = rt.pob_engine.status();
    if !st.ready {
        return Json(json!({
            "ok": false,
            "ready": false,
            "booting": st.booting,
            "error": st.error.unwrap_or_else(|| "PoB2 engine is still booting".to_string())
        }));
    }

    let league = current_league(&rt);
    let mode = q.mode.unwrap_or_else(|| "balanced".to_string());
    let rt_bg = rt.clone();

    let res = tokio::task::spawn_blocking(move || {
        let sheet = match rt_bg.pob_engine.cached_sheet() {
            Some(s) => s,
            None => sync_live_to_pob(&rt_bg, false)?,
        };
        compute_slot_priority_advisor(&rt_bg.pob_engine, &sheet, &league, &mode, q.max_price)
    })
    .await
    .map_err(|e| format!("spawn_blocking join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok(advisor) => Json(json!({ "ok": true, "ready": true, "advisor": advisor })),
        Err(err) => Json(json!({ "ok": false, "ready": true, "error": err })),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MarketUpgradesBody {
    #[serde(default)]
    prompt: Option<String>,
    #[serde(default)]
    slot: Option<String>,
    #[serde(default)]
    item_category: Option<String>,
    #[serde(default)]
    base_type: Option<String>,
    #[serde(default)]
    unique_name: Option<String>,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    max_price: Option<f64>,
    #[serde(default)]
    max_price_currency: Option<String>,
    #[serde(default, alias = "maxBudgetEx")]
    max_price_ex: Option<f64>,
    #[serde(default)]
    max_req_level: Option<u32>,
    #[serde(default)]
    min_gain_pct: Option<f64>,
    #[serde(default)]
    require_fit: Option<bool>,
    #[serde(default)]
    fair_sockets: Option<bool>,
    #[serde(default)]
    non_unique_only: Option<bool>,
    #[serde(default)]
    instant_buyout_only: Option<bool>,
    #[serde(default)]
    exclude_corrupted: Option<bool>,
    #[serde(default)]
    party_mode: Option<bool>,
    #[serde(default)]
    sort_by: Option<String>,
    #[serde(default)]
    max_candidates: Option<usize>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct MarketUpgradeRankedItem {
    id: String,
    item_name: String,
    base_type: String,
    rarity: String,
    slot_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    icon_url: Option<String>,
    price: f64,
    currency: String,
    price_display: String,
    exalted_equiv: Option<f64>,
    age_label: String,
    seller: String,
    account_name: String,
    instant_buyout: bool,
    whisper: String,
    item_raw: String,
    shopper_verdict: String,
    matched_wanted_count: usize,
    total_wanted_count: usize,
    matched_wanted_labels: Vec<String>,
    corrupted: bool,
    ilvl: u32,
    req_level: u32,
    levels_away: u32,
    sockets: u32,
    mode_gain_pct: f64,
    gain_per_exalt: Option<f64>,
    verdict: String,
    clear_dps_pct: f64,
    clear_dps_delta: f64,
    boss_dps_pct: Option<f64>,
    ehp_pct: f64,
    ehp_delta: f64,
    worst_max_hit_pct: f64,
    worst_max_hit_delta: i64,
    life_delta: i64,
    es_delta: i64,
    spirit_delta: i64,
    fire_res_delta: i64,
    cold_res_delta: i64,
    light_res_delta: i64,
    chaos_res_delta: i64,
    fit_ok: bool,
    warnings: Vec<String>,
    fair_sockets_added: Vec<String>,
    key_mods: Vec<String>,
}

struct MarketUpgradeFilterOpts<'a> {
    char_level: u32,
    max_req_level: Option<u32>,
    max_price_ex: Option<f64>,
    min_gain_pct: f64,
    require_fit: bool,
    sort_by: &'a str,
    wanted_mods: &'a [ShopperWantedMod],
}

fn extract_raw_item_mod_lines(item_raw: &str) -> Vec<String> {
    let sections: Vec<&str> = item_raw.split("--------").collect();
    let mut mods = Vec::new();
    for sec in sections.iter().skip(1) {
        let lines: Vec<&str> = sec
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .collect();
        if lines.is_empty() {
            continue;
        }
        let first_lo = lines[0].to_ascii_lowercase();
        if first_lo.starts_with("requires")
            || first_lo.starts_with("item level")
            || first_lo.starts_with("sockets")
            || first_lo.starts_with("quality")
            || first_lo.starts_with("physical damage")
            || first_lo.starts_with("elemental damage")
            || first_lo.starts_with("chaos damage:")
            || first_lo.starts_with("fire damage:")
            || first_lo.starts_with("cold damage:")
            || first_lo.starts_with("lightning damage:")
            || first_lo.starts_with("critical hit")
            || first_lo.starts_with("attacks per second")
            || first_lo.starts_with("reload time")
            || first_lo.starts_with("armour:")
            || first_lo.starts_with("evasion")
            || first_lo.starts_with("energy shield:")
            || first_lo.starts_with("runic ward:")
            || first_lo.starts_with("block chance:")
            || first_lo.starts_with("chance to block:")
            || first_lo.starts_with("charm slots:")
            || first_lo.starts_with("talisman tier:")
            || first_lo.starts_with("spirit:")
            || first_lo.starts_with("bonded:")
            || first_lo.starts_with("desecrated prefix")
            || first_lo.starts_with("desecrated suffix")
            || first_lo == "corrupted"
            || first_lo == "twice corrupted"
            || first_lo == "sanctified"
            || first_lo == "mirrored"
            || first_lo == "unidentified"
        {
            continue;
        }
        for l in lines {
            let l_lo = l.to_ascii_lowercase();
            if l_lo == "corrupted"
                || l_lo == "twice corrupted"
                || l_lo == "sanctified"
                || l_lo == "mirrored"
                || l_lo.starts_with("desecrated prefix")
                || l_lo.starts_with("desecrated suffix")
                || l_lo.starts_with("talisman tier:")
                || l_lo.starts_with("bonded:")
                || l.starts_with("Note:")
                || l.starts_with("Place into")
            {
                continue;
            }
            mods.push(l.to_string());
        }
    }
    mods
}

fn match_wanted_mods_on_lines(
    mod_lines: &[String],
    wanted_mods: &[ShopperWantedMod],
    trade_api_category: &str,
) -> (usize, Vec<String>) {
    if wanted_mods.is_empty() {
        return (0, Vec::new());
    }
    let catalog = Trade2StatCatalog::global();
    let cat_opt = (!trade_api_category.is_empty()).then_some(trade_api_category);
    let mut matched_ids: HashSet<String> = HashSet::new();
    let mut matched_labels: Vec<String> = Vec::new();

    for line in mod_lines {
        let mut clean = line.trim();
        loop {
            let next = clean
                .trim_end_matches("(implicit)")
                .trim_end_matches("(fractured)")
                .trim_end_matches("(crafted)")
                .trim_end_matches("(desecrated)")
                .trim_end_matches("(rune)")
                .trim_end_matches("(enchant)")
                .trim_end_matches("(mutated)")
                .trim_end_matches("(augmented)")
                .trim();
            if next.len() == clean.len() {
                break;
            }
            clean = next;
        }
        let clean_lo = clean.to_ascii_lowercase();
        for wm in wanted_mods {
            if matched_ids.contains(&wm.stat_id) {
                continue;
            }
            let direct_hit = if wm.stat_id == "pseudo.pseudo_total_elemental_resistance" {
                clean_lo.contains("to fire resistance")
                    || clean_lo.contains("to cold resistance")
                    || clean_lo.contains("to lightning resistance")
                    || clean_lo.contains("to all elemental resistances")
            } else {
                catalog
                    .find_stat(clean, "explicit", false, None, cat_opt)
                    .map(|(e, _)| e.id == wm.stat_id)
                    .unwrap_or(false)
                    || catalog
                        .find_stat(clean, "explicit", true, None, cat_opt)
                        .map(|(e, _)| e.id == wm.stat_id)
                        .unwrap_or(false)
                    || catalog
                        .find_stat(clean, "implicit", false, None, cat_opt)
                        .map(|(e, _)| {
                            e.id.split('.').nth(1) == wm.stat_id.split('.').nth(1)
                        })
                        .unwrap_or(false)
            };
            if direct_hit {
                matched_ids.insert(wm.stat_id.clone());
                matched_labels.push(wm.label.clone());
            }
        }
    }
    (matched_ids.len(), matched_labels)
}

fn build_self_shopper_verdict(
    cand: &Trade2UpgradeCandidate,
    mode_gain_pct: f64,
    clear_dps_pct: f64,
    ehp_pct: f64,
    life_delta: i64,
    es_delta: i64,
    spirit_delta: i64,
    fire_res_delta: i64,
    cold_res_delta: i64,
    light_res_delta: i64,
    chaos_res_delta: i64,
    levels_away: u32,
    matched_labels: &[String],
    total_wanted: usize,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    let trade_tag = if cand.instant_buyout {
        format!("Instant Buy {}", cand.display)
    } else {
        format!("Whisper {}", cand.display)
    };
    parts.push(trade_tag);

    if total_wanted > 0 && !matched_labels.is_empty() {
        parts.push(format!(
            "Hits {}/{}: {}",
            matched_labels.len(),
            total_wanted,
            matched_labels.iter().take(3).cloned().collect::<Vec<_>>().join(", ")
        ));
    }

    let mut perf: Vec<String> = Vec::new();
    if clear_dps_pct.abs() >= 0.5 {
        perf.push(format!("{:+.1}% DPS", clear_dps_pct));
    }
    if ehp_pct.abs() >= 0.5 {
        perf.push(format!("{:+.1}% eHP", ehp_pct));
    }
    if !perf.is_empty() {
        parts.push(perf.join(" / "));
    } else if mode_gain_pct.abs() >= 0.2 {
        parts.push(format!("{:+.1}% score", mode_gain_pct));
    }

    let mut gains: Vec<String> = Vec::new();
    if cold_res_delta >= 8 { gains.push(format!("+{}% Cold", cold_res_delta)); }
    if fire_res_delta >= 8 { gains.push(format!("+{}% Fire", fire_res_delta)); }
    if light_res_delta >= 8 { gains.push(format!("+{}% Light", light_res_delta)); }
    if chaos_res_delta >= 5 { gains.push(format!("+{}% Chaos", chaos_res_delta)); }
    if spirit_delta >= 5 { gains.push(format!("+{} Spirit", spirit_delta)); }
    if life_delta >= 20 { gains.push(format!("+{} Life", life_delta)); }
    if es_delta >= 25 { gains.push(format!("+{} ES", es_delta)); }
    if !gains.is_empty() {
        parts.push(gains.into_iter().take(3).collect::<Vec<_>>().join(", "));
    }

    if levels_away == 0 {
        parts.push("Equip Now".to_string());
    } else {
        parts.push(format!("Needs +{} lvl", levels_away));
    }
    parts.join(" · ")
}

fn rank_party_shopper_candidates(
    candidates: &[Trade2UpgradeCandidate],
    slot_name: &str,
    trade_api_category: &str,
    char_level: u32,
    max_req_level: Option<u32>,
    max_price_ex: Option<f64>,
    wanted_mods: &[ShopperWantedMod],
) -> (Vec<MarketUpgradeRankedItem>, usize) {
    let mut ranked = Vec::new();
    let mut filtered_out = 0usize;

    for cand in candidates {
        if let Some(max_lvl) = max_req_level {
            if cand.req_level > max_lvl {
                filtered_out += 1;
                continue;
            }
        }
        if let Some(budget_ex) = max_price_ex {
            match cand.exalted_equiv {
                Some(ex) if ex <= budget_ex * 1.02 => {}
                _ => {
                    filtered_out += 1;
                    continue;
                }
            }
        }

        let mod_lines = extract_raw_item_mod_lines(&cand.item_raw);
        let (matched_cnt, matched_labels) =
            match_wanted_mods_on_lines(&mod_lines, wanted_mods, trade_api_category);
        let match_pct = if wanted_mods.is_empty() {
            100.0
        } else {
            ((matched_cnt as f64 / wanted_mods.len() as f64) * 100.0).round()
        };

        let trade_tag = if cand.instant_buyout {
            format!("Instant Buy {}", cand.display)
        } else {
            format!("Whisper {}", cand.display)
        };
        let mut verdict_parts = vec![trade_tag];
        if !wanted_mods.is_empty() {
            if !matched_labels.is_empty() {
                verdict_parts.push(format!(
                    "Matches {}/{}: {}",
                    matched_cnt,
                    wanted_mods.len(),
                    matched_labels.iter().take(3).cloned().collect::<Vec<_>>().join(", ")
                ));
            } else {
                verdict_parts.push("Matches Trade 2 filter".to_string());
            }
        }
        if cand.req_level > 0 {
            verdict_parts.push(format!("Req Lv {}", cand.req_level));
        }
        if cand.corrupted {
            verdict_parts.push("Corrupted".to_string());
        }
        let shopper_verdict = verdict_parts.join(" · ");

        ranked.push(MarketUpgradeRankedItem {
            id: cand.id.clone(),
            item_name: cand.item_name.clone(),
            base_type: cand.base_type.clone(),
            rarity: cand.rarity.clone(),
            slot_name: slot_name.to_string(),
            icon_url: cand.icon_url.clone(),
            price: cand.price,
            currency: cand.currency.clone(),
            price_display: cand.display.clone(),
            exalted_equiv: cand.exalted_equiv,
            age_label: cand.age_label.clone(),
            seller: cand.seller.clone(),
            account_name: cand.account_name.clone(),
            instant_buyout: cand.instant_buyout,
            whisper: cand.whisper.clone(),
            item_raw: cand.item_raw.clone(),
            shopper_verdict,
            matched_wanted_count: matched_cnt,
            total_wanted_count: wanted_mods.len(),
            matched_wanted_labels: matched_labels,
            corrupted: cand.corrupted,
            ilvl: cand.ilvl,
            req_level: cand.req_level,
            levels_away: cand.req_level.saturating_sub(char_level),
            sockets: cand.sockets,
            mode_gain_pct: match_pct,
            gain_per_exalt: None,
            verdict: "CUSTOM".to_string(),
            clear_dps_pct: 0.0,
            clear_dps_delta: 0.0,
            boss_dps_pct: None,
            ehp_pct: 0.0,
            ehp_delta: 0.0,
            worst_max_hit_pct: 0.0,
            worst_max_hit_delta: 0,
            life_delta: 0,
            es_delta: 0,
            spirit_delta: 0,
            fire_res_delta: 0,
            cold_res_delta: 0,
            light_res_delta: 0,
            chaos_res_delta: 0,
            fit_ok: true,
            warnings: Vec::new(),
            fair_sockets_added: Vec::new(),
            key_mods: mod_lines.into_iter().take(6).collect(),
        });
    }

    ranked.sort_by(|a, b| {
        b.matched_wanted_count
            .cmp(&a.matched_wanted_count)
            .then_with(|| {
                let pa = a.exalted_equiv.unwrap_or(f64::MAX);
                let pb = b.exalted_equiv.unwrap_or(f64::MAX);
                pa.partial_cmp(&pb).unwrap_or(std::cmp::Ordering::Equal)
            })
    });

    (ranked, filtered_out)
}

fn normalize_market_slot(raw: Option<&str>) -> Result<String, String> {
    let s = raw.unwrap_or("Weapon 1").trim();
    if s.is_empty() {
        return Ok("Weapon 1".to_string());
    }
    let lo = s.to_ascii_lowercase();
    let normalized = match lo.as_str() {
        "weapon 1" | "weapon1" | "weapon" | "mainhand" | "crossbow" | "bow" | "staff" | "wand"
        | "quarterstaff" | "warstaff" | "spear" | "mace" | "sword" | "axe" | "flail" | "dagger"
        | "claw" | "talisman" | "trap" => "Weapon 1",
        "weapon 2" | "weapon2" | "offhand" | "shield" | "quiver" | "focus" | "sceptre"
        | "buckler" => "Weapon 2",
        "weapon 1 swap" | "weapon1swap" | "weapon swap" | "weapon swap 1" | "swap 1"
        | "mainhand swap" => "Weapon 1 Swap",
        "weapon 2 swap" | "weapon2swap" | "weapon swap 2" | "swap 2" | "offhand swap" => {
            "Weapon 2 Swap"
        }
        "helmet" | "helm" | "head" => "Helmet",
        "body armour" | "bodyarmour" | "body" | "chest" | "armour" => "Body Armour",
        "gloves" | "hands" => "Gloves",
        "boots" | "feet" => "Boots",
        "amulet" | "neck" => "Amulet",
        "ring 1" | "ring1" | "ring" => "Ring 1",
        "ring 2" | "ring2" => "Ring 2",
        "ring 3" | "ring3" => "Ring 3",
        "belt" | "waist" => "Belt",
        "flask" | "flasks" | "flask 1" | "flask1" | "life flask" => "Flask 1",
        "flask 2" | "flask2" | "mana flask" => "Flask 2",
        "charm" | "charms" | "charm 1" | "charm1" => "Charm 1",
        "charm 2" | "charm2" => "Charm 2",
        "charm 3" | "charm3" => "Charm 3",
        "jewel" | "jewels" => "Jewel",
        _ => {
            if let Some(rest) = lo.strip_prefix("jewel") {
                let id = rest.trim();
                if !id.is_empty()
                    && id
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                {
                    return Ok(format!("Jewel {}", id));
                }
            }
            return Err(format!("Unsupported market scan slot: '{s}'"));
        }
    };
    Ok(normalized.to_string())
}

/// Checks whether a candidate fits the character's attributes, Spirit, resist cap, main skill,
/// offhand setup, and (when `!allow_upcoming_level`) character level requirement using structured
/// PoB2 `PobSlotDelta` blocker flags plus fallback warning string checks.
fn is_market_fit_ok(delta: &PobSlotDelta, allow_upcoming_level: bool) -> bool {
    if delta.has_attr_blocker
        || delta.has_spirit_blocker
        || delta.breaks_resist_cap
        || delta.unequips_offhand
        || delta.disables_main_skill
    {
        return false;
    }
    if !allow_upcoming_level && delta.has_level_blocker {
        return false;
    }
    if delta.verdict.eq_ignore_ascii_case("BLOCKED")
        && !(allow_upcoming_level && delta.has_level_blocker)
    {
        return false;
    }
    for w in &delta.warnings {
        let lo = w.to_ascii_lowercase();
        if lo.starts_with("short -")
            || lo.contains("spirit shortfall")
            || lo.contains("drops spirit")
            || lo.contains("unequips")
            || lo.contains("disables")
            || lo.contains("breaks resist")
            || (lo.contains("breaks ") && lo.contains("resistance"))
            || lo.contains("limited to 1")
            || lo.contains("cannot survive")
            || lo.contains("cannot equip")
            || (!allow_upcoming_level && lo.contains("requires level"))
        {
            return false;
        }
    }
    true
}

/// Filters and ranks PoB2-simulated Trade 2 candidates strictly by real PoB2 gain, level cap,
/// budget, and Stat/Spirit fit (ZERO `ilvl` scoring or sorting bias).
fn rank_market_upgrade_candidates(
    candidates: &[Trade2UpgradeCandidate],
    batch: &PobBatchCompareResult,
    opts: &MarketUpgradeFilterOpts<'_>,
) -> (Vec<MarketUpgradeRankedItem>, usize) {
    let mut cand_map: HashMap<&str, &Trade2UpgradeCandidate> = HashMap::with_capacity(candidates.len());
    for c in candidates {
        cand_map.insert(c.id.as_str(), c);
    }

    let mut ranked = Vec::new();
    let mut filtered_out = 0usize;

    for ev in &batch.results {
        let Some(cand) = cand_map.get(ev.id.as_str()) else {
            continue;
        };
        if !ev.ok {
            filtered_out += 1;
            continue;
        }
        let Some(ref delta) = ev.delta else {
            filtered_out += 1;
            continue;
        };

        let effective_req_lvl = ev
            .parsed_item
            .as_ref()
            .map(|p| p.requirements.level.max(cand.req_level))
            .unwrap_or(cand.req_level);

        if let Some(max_lvl) = opts.max_req_level {
            if effective_req_lvl > max_lvl {
                filtered_out += 1;
                continue;
            }
        }

        // Gate #3 C2: When user specifies a budget, reject BOTH over-budget AND unpriced/unknown-currency listings!
        if let Some(budget_ex) = opts.max_price_ex {
            match cand.exalted_equiv {
                Some(ex) if ex <= budget_ex * 1.02 => {}
                _ => {
                    filtered_out += 1;
                    continue;
                }
            }
        }

        let allow_upcoming_level = opts
            .max_req_level
            .map(|m| m > opts.char_level)
            .unwrap_or(false);
        let fit_ok = is_market_fit_ok(delta, allow_upcoming_level);
        if opts.require_fit && !fit_ok {
            filtered_out += 1;
            continue;
        }

        if !ev.mode_gain_pct.is_finite()
            || ev.mode_gain_pct < opts.min_gain_pct
            || (opts.min_gain_pct >= 0.0 && ev.mode_gain_pct <= 0.0)
        {
            filtered_out += 1;
            continue;
        }

        let gain_per_exalt = cand.exalted_equiv.filter(|&ex| ex > 0.0).map(|ex| {
            let v = ev.mode_gain_pct / ex.max(0.5);
            (v * 100.0).round() / 100.0
        });

        let mut fair_sockets_added = ev
            .fair_compare
            .as_ref()
            .map(|fc| fc.added_runes.clone())
            .unwrap_or_default();
        if let Some(q_add) = ev.fair_compare.as_ref().map(|fc| fc.added_quality).filter(|&q| q > 0) {
            fair_sockets_added.insert(0, format!("+{q_add}% Quality"));
        }

        let key_mods: Vec<String> = ev
            .parsed_item
            .as_ref()
            .map(|p| {
                p.mod_lines
                    .iter()
                    .filter(|m| m.category != "enchant" || m.line.starts_with("Allocates "))
                    .map(|m| m.line.clone())
                    .take(6)
                    .collect()
            })
            .unwrap_or_default();

        let trade_cat_for_item = ev
            .parsed_item
            .as_ref()
            .map(|p| item_type_to_trade_category(&p.item_type, &p.sub_type))
            .unwrap_or("");
        let (matched_wanted_count, matched_wanted_labels) =
            match_wanted_mods_on_lines(&key_mods, opts.wanted_mods, trade_cat_for_item);
        let levels_away = effective_req_lvl.saturating_sub(opts.char_level);
        let shopper_verdict = build_self_shopper_verdict(
            cand,
            ev.mode_gain_pct,
            delta.clear_dps_pct,
            delta.ehp_pct,
            delta.life_delta,
            delta.es_delta,
            delta.spirit_delta,
            delta.fire_res_delta,
            delta.cold_res_delta,
            delta.light_res_delta,
            delta.chaos_res_delta,
            levels_away,
            &matched_wanted_labels,
            opts.wanted_mods.len(),
        );

        ranked.push(MarketUpgradeRankedItem {
            id: cand.id.clone(),
            item_name: cand.item_name.clone(),
            base_type: cand.base_type.clone(),
            rarity: cand.rarity.clone(),
            slot_name: ev.slot_name.clone(),
            icon_url: cand.icon_url.clone(),
            price: cand.price,
            currency: cand.currency.clone(),
            price_display: cand.display.clone(),
            exalted_equiv: cand.exalted_equiv,
            age_label: cand.age_label.clone(),
            seller: cand.seller.clone(),
            account_name: cand.account_name.clone(),
            instant_buyout: cand.instant_buyout,
            whisper: cand.whisper.clone(),
            item_raw: cand.item_raw.clone(),
            shopper_verdict,
            matched_wanted_count,
            total_wanted_count: opts.wanted_mods.len(),
            matched_wanted_labels,
            corrupted: cand.corrupted,
            ilvl: cand.ilvl,
            req_level: effective_req_lvl,
            levels_away,
            sockets: cand.sockets,
            mode_gain_pct: ev.mode_gain_pct,
            gain_per_exalt,
            verdict: delta.verdict.clone(),
            clear_dps_pct: delta.clear_dps_pct,
            clear_dps_delta: delta.clear_dps_delta,
            boss_dps_pct: delta.boss_dps_pct,
            ehp_pct: delta.ehp_pct,
            ehp_delta: delta.ehp_delta,
            worst_max_hit_pct: delta.worst_max_hit_pct,
            worst_max_hit_delta: delta.worst_max_hit_delta,
            life_delta: delta.life_delta,
            es_delta: delta.es_delta,
            spirit_delta: delta.spirit_delta,
            fire_res_delta: delta.fire_res_delta,
            cold_res_delta: delta.cold_res_delta,
            light_res_delta: delta.light_res_delta,
            chaos_res_delta: delta.chaos_res_delta,
            fit_ok,
            warnings: delta.warnings.clone(),
            fair_sockets_added,
            key_mods,
        });
    }

    if opts.sort_by.eq_ignore_ascii_case("value") {
        ranked.sort_by(|a, b| {
            let va = a.gain_per_exalt.unwrap_or(-1.0);
            let vb = b.gain_per_exalt.unwrap_or(-1.0);
            vb.partial_cmp(&va)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    b.mode_gain_pct
                        .partial_cmp(&a.mode_gain_pct)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        });
    } else {
        ranked.sort_by(|a, b| {
            b.mode_gain_pct
                .partial_cmp(&a.mode_gain_pct)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    let pa = a.exalted_equiv.unwrap_or(f64::MAX);
                    let pb = b.exalted_equiv.unwrap_or(f64::MAX);
                    pa.partial_cmp(&pb).unwrap_or(std::cmp::Ordering::Equal)
                })
        });
    }

    (ranked, filtered_out)
}

/// Strictly user-triggered, 100% GGG ToS-safe On-Demand Smart Item Shopper (v7.1.0).
/// Supports plain-English natural-language shopping prompts, Instant Buyout Only (`securable`)
/// by default, PoE 2 `1.0` slot-disambiguated stat filters, Smart Auto-Relaxation,
/// Party / Ally / Custom Item Shop mode, and live embedded PoB2 LuaJIT batch simulation!
async fn api_calc_market_upgrades(
    State(rt): State<SharedRuntime>,
    Json(body): Json<MarketUpgradesBody>,
) -> Json<Value> {
    let st = rt.pob_engine.status();
    if !st.ready {
        return Json(json!({
            "ok": false,
            "ready": false,
            "booting": st.booting,
            "error": st.error.unwrap_or_else(|| "PoB2 engine is still booting".to_string())
        }));
    }

    let fallback_slot = match normalize_market_slot(body.slot.as_deref()) {
        Ok(s) => s,
        Err(e) => return Json(json!({ "ok": false, "ready": true, "error": e })),
    };

    ensure_price_cache(&rt, false).await;
    let league = current_league(&rt);
    let price_snapshot = rt.price_cache.read().map(|c| c.clone()).unwrap_or_default();
    let div_ex = if price_snapshot.divine_price > 1.0 {
        price_snapshot.divine_price
    } else {
        300.0
    };
    let chaos_per_div = if price_snapshot.chaos_divine_price > 0.5 {
        price_snapshot.chaos_divine_price
    } else {
        20.0
    };

    // Step 1a: Sync live character sheet (state-hash memoized <1ms no-op) to get level + equipped weapon categories
    let rt_sync = rt.clone();
    let sheet = match tokio::task::spawn_blocking(move || sync_live_to_pob(&rt_sync, false))
        .await
        .map_err(|e| format!("spawn_blocking join error: {e}"))
        .and_then(|r| r)
    {
        Ok(s) => s,
        Err(err) => return Json(json!({ "ok": false, "ready": true, "error": err })),
    };
    let char_level = sheet.level;

    let eq_wep1_cat = sheet
        .equipped_slots
        .get("Weapon 1")
        .map(|it| item_type_to_trade_category(&it.item_type, ""))
        .filter(|s| !s.is_empty());
    let eq_wep2_cat = sheet
        .equipped_slots
        .get("Weapon 2")
        .map(|it| item_type_to_trade_category(&it.item_type, ""))
        .filter(|s| !s.is_empty());

    // Step 1b: Parse natural-language prompt (if provided) and merge cleanly with explicit UI controls
    let prompt_str = body.prompt.as_deref().unwrap_or("").trim().to_string();
    let parsed_intent = if !prompt_str.is_empty() {
        Some(parse_shopper_prompt(
            &prompt_str,
            &fallback_slot,
            char_level,
            div_ex,
            chaos_per_div,
            eq_wep1_cat,
            eq_wep2_cat,
        ))
    } else {
        None
    };

    let slot = parsed_intent
        .as_ref()
        .filter(|p| p.slot_explicit)
        .map(|p| p.slot.clone())
        .unwrap_or(fallback_slot);

    let mode = parsed_intent
        .as_ref()
        .and_then(|p| p.mode.clone())
        .unwrap_or_else(|| {
            match body
                .mode
                .as_deref()
                .unwrap_or("balanced")
                .trim()
                .to_ascii_lowercase()
                .as_str()
            {
                "dps" | "max_dps" => "dps".to_string(),
                "survival" | "ehp" => "survival".to_string(),
                _ => "balanced".to_string(),
            }
        });

    let wanted_mods: Vec<ShopperWantedMod> = parsed_intent
        .as_ref()
        .map(|p| p.wanted_mods.clone())
        .unwrap_or_default();

    let instant_buyout_only = match parsed_intent.as_ref() {
        Some(p) if !p.instant_buyout_only => false,
        _ => body.instant_buyout_only.unwrap_or(true),
    };
    let status_opt = if instant_buyout_only {
        "securable".to_string()
    } else {
        "available".to_string()
    };

    let unique_name = parsed_intent
        .as_ref()
        .and_then(|p| p.unique_name.clone())
        .or_else(|| {
            body.unique_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
        });
    let min_spirit = parsed_intent.as_ref().and_then(|p| p.min_spirit);

    let exclude_corrupted = body.exclude_corrupted.unwrap_or(false)
        || parsed_intent
            .as_ref()
            .map(|p| p.exclude_corrupted)
            .unwrap_or(false);
    let non_unique_only = if unique_name.is_some() {
        false
    } else {
        match parsed_intent.as_ref() {
            Some(p) if !p.non_unique_only => false,
            _ => body.non_unique_only.unwrap_or(true),
        }
    };
    let party_mode = body.party_mode.unwrap_or(false)
        || parsed_intent.as_ref().map(|p| p.party_mode).unwrap_or(false);
    let party_reason = parsed_intent
        .as_ref()
        .and_then(|p| p.party_reason.clone())
        .or_else(|| {
            if party_mode {
                Some("Custom / Ally Shop (ranked by requested 1.0 mods & buyout value)".to_string())
            } else {
                None
            }
        });

    let base_type = parsed_intent
        .as_ref()
        .and_then(|p| p.base_type.clone())
        .or_else(|| {
            body.base_type
                .as_deref()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
        });

    let item_cat_opt = parsed_intent
        .as_ref()
        .and_then(|p| p.item_category.clone())
        .or_else(|| {
            body.item_category
                .as_deref()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
        });

    let max_req_level = match parsed_intent.as_ref() {
        Some(p) if p.level_explicit => p.max_req_level,
        _ => body.max_req_level.filter(|&l| l > 0 && l <= 100),
    };

    let sort_price_asc = parsed_intent
        .as_ref()
        .map(|p| p.sort_price_asc)
        .unwrap_or(false)
        || body
            .sort_by
            .as_deref()
            .map(|s| s.eq_ignore_ascii_case("value"))
            .unwrap_or(false);
    let sort_by = parsed_intent
        .as_ref()
        .and_then(|p| p.sort_by.clone())
        .unwrap_or_else(|| {
            body.sort_by
                .as_deref()
                .unwrap_or("gain")
                .trim()
                .to_ascii_lowercase()
        });

    // When the user explicitly requested specific mods or a specific Unique (e.g. "unique:\"Ingenuity\""),
    // never silently hide valid matches just because raw DPS dipped slightly!
    let raw_min_gain = body
        .min_gain_pct
        .filter(|v| v.is_finite())
        .unwrap_or(1.0)
        .clamp(-100.0, 500.0);
    let min_gain_pct = if unique_name.is_some() {
        raw_min_gain.min(-100.0)
    } else if !wanted_mods.is_empty() || min_spirit.is_some() {
        raw_min_gain.min(-15.0)
    } else {
        raw_min_gain
    };

    let require_fit = if unique_name.is_some() {
        false
    } else {
        body.require_fit.unwrap_or(true)
    };
    let fair_sockets = body.fair_sockets.unwrap_or(false);
    let max_candidates = body.max_candidates.unwrap_or(10).clamp(1, 10);

    // Budget precedence: prompt explicit budget > body.max_price_ex > body.max_price
    // Allow endgame budgets up to 1,000,000 Ex (5-500+ Divines without silent capping!)
    let (trade_max_price, trade_price_cur, budget_ex) =
        if let Some(pex) = parsed_intent.as_ref().and_then(|p| p.max_price_ex) {
            let ex_clamped = pex.clamp(1.0, 1_000_000.0);
            (Some(ex_clamped.ceil() as u32), None, Some(ex_clamped))
        } else if let Some(ex) = body.max_price_ex.filter(|v| v.is_finite() && *v > 0.0) {
            let ex_clamped = ex.clamp(1.0, 1_000_000.0);
            (Some(ex_clamped.ceil() as u32), None, Some(ex_clamped))
        } else if let Some(mp) = body.max_price.filter(|v| v.is_finite() && *v > 0.0) {
            let cur_lo = body
                .max_price_currency
                .as_deref()
                .unwrap_or("exalted")
                .trim()
                .to_ascii_lowercase();
            let ex_val = if cur_lo == "divine" || cur_lo == "div" {
                mp.clamp(0.05, 5_000.0) * div_ex
            } else if cur_lo == "chaos" || cur_lo == "c" {
                mp.clamp(0.5, 500_000.0) * (div_ex / chaos_per_div)
            } else {
                mp.clamp(1.0, 1_000_000.0)
            };
            let ex_clamped = ex_val.clamp(1.0, 1_000_000.0);
            (Some(ex_clamped.ceil() as u32), None, Some(ex_clamped))
        } else {
            (None, None, None)
        };

    // Build effective Filter Pills summarizing the exact live query sent to GGG Trade 2
    let mut active_filter_pills: Vec<String> = Vec::new();
    active_filter_pills.push(if instant_buyout_only {
        "Instant Buyout Only".to_string()
    } else {
        "Instant + Whisper".to_string()
    });
    if party_mode {
        active_filter_pills.push("Ally / Custom Shop".to_string());
    }
    if let Some(ref uname) = unique_name {
        active_filter_pills.push(format!("Unique: {}", uname));
    } else if let Some(ref bt) = base_type {
        active_filter_pills.push(bt.clone());
    } else if let Some(ref ic) = item_cat_opt {
        active_filter_pills.push(ic.clone());
    } else {
        active_filter_pills.push(slot.clone());
    }
    if let Some(lvl) = max_req_level {
        active_filter_pills.push(format!("<= Lv {lvl}"));
    } else {
        active_filter_pills.push("Any Level".to_string());
    }
    if let Some(bex) = budget_ex {
        active_filter_pills.push(format!("<= {:.0} Ex", bex));
    }
    if exclude_corrupted {
        active_filter_pills.push("Uncorrupted".to_string());
    }
    if unique_name.is_none() && !non_unique_only {
        active_filter_pills.push("+Uniques".to_string());
    }
    if let Some(sp) = min_spirit {
        active_filter_pills.push(format!("Spirit >= {:.0}", sp));
    }
    for wm in &wanted_mods {
        if let Some(v) = wm.min {
            active_filter_pills.push(format!("{} >= {:.0}", wm.label, v));
        } else if let Some(v) = wm.max {
            active_filter_pills.push(format!("{} <= {:.0}", wm.label, v));
        } else {
            active_filter_pills.push(wm.label.clone());
        }
    }

    let tight_scope = budget_ex.map(|b| b <= 50.0).unwrap_or(false)
        || max_req_level.map(|l| l <= 65).unwrap_or(false);
    let min_weight_opt = if tight_scope { Some(0.1) } else { None };
    let query_opts = Trade2QueryOptions {
        max_price: trade_max_price,
        max_price_currency: trade_price_cur,
        max_level: max_req_level,
        min_weight: min_weight_opt,
        status: Some(status_opt),
        non_unique_only,
        exclude_corrupted,
        base_type: base_type.clone(),
        unique_name: unique_name.clone(),
        min_spirit,
        sort_price_asc,
    };

    let is_utility_or_jewel_slot = {
        let sl_lo = slot.to_ascii_lowercase();
        sl_lo == "jewel"
            || sl_lo.starts_with("jewel ")
            || sl_lo.starts_with("flask")
            || sl_lo.starts_with("charm")
    };

    // PARTY / ALLY / CUSTOM SHOP MODE (plus Jewel / Flask / Charm direct shop):
    // bypass own-character PoB2 slot weights & slot lock!
    if party_mode || is_utility_or_jewel_slot {
        let trade_cat = parsed_intent
            .as_ref()
            .and_then(|p| p.trade_api_category.clone())
            .or_else(|| {
                item_cat_opt
                    .as_deref()
                    .map(|c| item_type_to_trade_category(c, ""))
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
            })
            .or_else(|| {
                let d = slot_name_to_default_trade_category(&slot);
                (!d.is_empty()).then_some(d.to_string())
            })
            .unwrap_or_default();

        if unique_name.is_none() && trade_cat.is_empty() && base_type.is_none() {
            return Json(json!({
                "ok": false,
                "ready": true,
                "error": format!("Specify an item type (e.g. Rattling Sceptre, Wand, Chest, Boots) for Ally / Custom Shop")
            }));
        }

        let query = build_shopper_trade2_query(&trade_cat, &wanted_mods, None, &league, &query_opts);
        let fetched = fetch_upgrade_candidates_for_query(
            &rt.http_client,
            &league,
            &query.query_json,
            &query.url,
            &price_snapshot,
            max_candidates,
        )
        .await;

        if !fetched.ok {
            return Json(json!({
                "ok": false,
                "ready": true,
                "slot": slot,
                "mode": mode,
                "partyMode": party_mode,
                "directShop": is_utility_or_jewel_slot,
                "partyReason": party_reason,
                "instantBuyoutOnly": instant_buyout_only,
                "filterPills": active_filter_pills,
                "parsedIntent": parsed_intent,
                "relaxedNote": fetched.relaxed_note,
                "league": fetched.league,
                "charLevel": char_level,
                "maxReqLevel": max_req_level,
                "maxPriceEx": budget_ex,
                "searchId": fetched.search_id,
                "tradeUrl": fetched.trade_url,
                "totalMatches": fetched.total,
                "fetchedCount": 0,
                "evaluatedCount": 0,
                "filteredOutCount": 0,
                "cached": fetched.cached,
                "rateLimited": fetched.rate_limited,
                "retryAfterSec": fetched.retry_after_sec,
                "results": [],
                "error": fetched.error
            }));
        }

        let (ranked, filtered_out) = rank_party_shopper_candidates(
            &fetched.candidates,
            &slot,
            &trade_cat,
            char_level,
            max_req_level,
            budget_ex,
            &wanted_mods,
        );

        return Json(json!({
            "ok": true,
            "ready": true,
            "slot": slot,
            "mode": mode,
            "partyMode": party_mode,
            "directShop": is_utility_or_jewel_slot,
            "partyReason": party_reason,
            "instantBuyoutOnly": instant_buyout_only,
            "filterPills": active_filter_pills,
            "parsedIntent": parsed_intent,
            "relaxedNote": fetched.relaxed_note,
            "league": fetched.league,
            "charLevel": char_level,
            "maxReqLevel": max_req_level,
            "maxPriceEx": budget_ex,
            "minGainPct": 0.0,
            "requireFit": false,
            "fairSockets": false,
            "searchId": fetched.search_id,
            "tradeUrl": fetched.trade_url,
            "totalMatches": fetched.total,
            "fetchedCount": fetched.candidates.len(),
            "evaluatedCount": fetched.candidates.len(),
            "filteredOutCount": filtered_out,
            "cached": fetched.cached,
            "rateLimited": false,
            "retryAfterSec": Value::Null,
            "calcMs": 0,
            "results": ranked
        }));
    }

    // SELF UPGRADE MODE: If explicit Unique target (e.g. unique:"Ingenuity"), build direct Trade 2
    // Unique query without rare-only PoB2 slot weights; otherwise compute PoB2 marginal stat weights!
    let query = if unique_name.is_some() {
        let trade_cat = parsed_intent
            .as_ref()
            .and_then(|p| p.trade_api_category.clone())
            .or_else(|| {
                let d = slot_name_to_default_trade_category(&slot);
                (!d.is_empty()).then_some(d.to_string())
            })
            .unwrap_or_default();
        build_shopper_trade2_query(&trade_cat, &wanted_mods, None, &league, &query_opts)
    } else {
        let rt_w = rt.clone();
        let slot_w = slot.clone();
        let mode_w = mode.clone();
        let league_w = league.clone();
        let wanted_w = wanted_mods.clone();
        let query_opts_w = query_opts.clone();
        let weight_res = tokio::task::spawn_blocking(move || {
            let weights = rt_w.pob_engine.compute_slot_weights(
                PobSlotWeightsRequest {
                    slot_name: slot_w,
                    mode: mode_w,
                    item_category: item_cat_opt,
                    max_mods: Some(44),
                },
                Duration::from_secs(20),
            )?;
            if let Some(ref w_err) = weights.error {
                return Err(w_err.clone());
            }
            let mut query = build_shopper_trade2_query(
                &weights.trade_api_category,
                &wanted_w,
                Some(&weights),
                &league_w,
                &query_opts_w,
            );
            if wanted_w.is_empty() && query_opts_w.min_spirit.is_none() {
                let browser_weighted = build_weighted_upgrade_query(&weights, &league_w, &query_opts_w);
                if !browser_weighted.url.is_empty() {
                    query.url = browser_weighted.url;
                }
            }
            Ok::<_, String>((weights, query))
        })
        .await
        .map_err(|e| format!("spawn_blocking join error: {e}"))
        .and_then(|r| r);

        let (weights, query) = match weight_res {
            Ok(v) => v,
            Err(err) => return Json(json!({ "ok": false, "ready": true, "error": err })),
        };

        if weights.trade_api_category.is_empty() {
            return Json(json!({
                "ok": false,
                "ready": true,
                "error": format!("No Trade 2 equipment category mapped for slot '{slot}'")
            }));
        }
        query
    };

    // Step 2: Public rate-limited Trade 2 search + single batched fetch (<= 10 listings)
    let fetched = fetch_upgrade_candidates_for_query(
        &rt.http_client,
        &league,
        &query.query_json,
        &query.url,
        &price_snapshot,
        max_candidates,
    )
    .await;

    if !fetched.ok {
        return Json(json!({
            "ok": false,
            "ready": true,
            "slot": slot,
            "mode": mode,
            "partyMode": false,
            "directShop": false,
            "instantBuyoutOnly": instant_buyout_only,
            "filterPills": active_filter_pills,
            "parsedIntent": parsed_intent,
            "relaxedNote": fetched.relaxed_note,
            "league": fetched.league,
            "charLevel": char_level,
            "maxReqLevel": max_req_level,
            "maxPriceEx": budget_ex,
            "minGainPct": min_gain_pct,
            "requireFit": require_fit,
            "fairSockets": fair_sockets,
            "searchId": fetched.search_id,
            "tradeUrl": fetched.trade_url,
            "totalMatches": fetched.total,
            "fetchedCount": 0,
            "evaluatedCount": 0,
            "filteredOutCount": 0,
            "cached": fetched.cached,
            "rateLimited": fetched.rate_limited,
            "retryAfterSec": fetched.retry_after_sec,
            "results": [],
            "error": fetched.error
        }));
    }

    if fetched.candidates.is_empty() {
        return Json(json!({
            "ok": true,
            "ready": true,
            "slot": slot,
            "mode": mode,
            "partyMode": false,
            "directShop": false,
            "instantBuyoutOnly": instant_buyout_only,
            "filterPills": active_filter_pills,
            "parsedIntent": parsed_intent,
            "relaxedNote": fetched.relaxed_note,
            "league": fetched.league,
            "charLevel": char_level,
            "maxReqLevel": max_req_level,
            "maxPriceEx": budget_ex,
            "minGainPct": min_gain_pct,
            "requireFit": require_fit,
            "fairSockets": fair_sockets,
            "searchId": fetched.search_id,
            "tradeUrl": fetched.trade_url,
            "totalMatches": fetched.total,
            "fetchedCount": 0,
            "evaluatedCount": 0,
            "filteredOutCount": 0,
            "cached": fetched.cached,
            "rateLimited": false,
            "retryAfterSec": Value::Null,
            "calcMs": 0,
            "results": []
        }));
    }

    // Step 3: Batch-simulate all reconstructed Trade 2 candidates inside embedded PoB2 LuaJIT!
    let batch_items: Vec<PobBatchItemInput> = fetched
        .candidates
        .iter()
        .map(|c| PobBatchItemInput {
            id: c.id.clone(),
            raw_text: c.item_raw.clone(),
        })
        .collect();
    let rt_sim = rt.clone();
    let slot_sim = slot.clone();
    let mode_sim = mode.clone();
    let sim_timeout = if fair_sockets {
        Duration::from_secs(30)
    } else {
        Duration::from_secs(15)
    };
    let batch_res = tokio::task::spawn_blocking(move || {
        rt_sim.pob_engine.compare_items_batch(
            PobBatchCompareRequest {
                slot_name: Some(slot_sim),
                mode: mode_sim,
                simulate_fair_sockets: fair_sockets,
                items: batch_items,
            },
            sim_timeout,
        )
    })
    .await
    .map_err(|e| format!("spawn_blocking join error: {e}"))
    .and_then(|r| r);

    let batch = match batch_res {
        Ok(b) => b,
        Err(err) => {
            return Json(json!({
                "ok": false,
                "ready": true,
                "slot": slot,
                "mode": mode,
                "partyMode": false,
                "directShop": false,
                "instantBuyoutOnly": instant_buyout_only,
                "filterPills": active_filter_pills,
                "parsedIntent": parsed_intent,
                "relaxedNote": fetched.relaxed_note,
                "league": fetched.league,
                "tradeUrl": fetched.trade_url,
                "totalMatches": fetched.total,
                "error": err
            }));
        }
    };

    // Step 4: Filter & rank strictly by real PoB2 gain, level cap, budget, and Stat/Spirit fit
    let (ranked, filtered_out) = rank_market_upgrade_candidates(
        &fetched.candidates,
        &batch,
        &MarketUpgradeFilterOpts {
            char_level,
            max_req_level,
            max_price_ex: budget_ex,
            min_gain_pct,
            require_fit,
            sort_by: &sort_by,
            wanted_mods: &wanted_mods,
        },
    );

    Json(json!({
        "ok": true,
        "ready": true,
        "slot": slot,
        "mode": mode,
        "partyMode": false,
        "instantBuyoutOnly": instant_buyout_only,
        "filterPills": active_filter_pills,
        "parsedIntent": parsed_intent,
        "relaxedNote": fetched.relaxed_note,
        "league": fetched.league,
        "charLevel": char_level,
        "maxReqLevel": max_req_level,
        "maxPriceEx": budget_ex,
        "minGainPct": min_gain_pct,
        "requireFit": require_fit,
        "fairSockets": fair_sockets,
        "searchId": fetched.search_id,
        "tradeUrl": fetched.trade_url,
        "totalMatches": fetched.total,
        "fetchedCount": fetched.candidates.len(),
        "evaluatedCount": batch.evaluated_count,
        "filteredOutCount": filtered_out,
        "cached": fetched.cached,
        "rateLimited": false,
        "retryAfterSec": Value::Null,
        "calcMs": batch.calc_ms,
        "results": ranked
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdvisorUniquesQuery {
    #[serde(default)]
    slot: Option<String>,
    #[serde(default)]
    max_level: Option<u32>,
    #[serde(default)]
    limit: Option<u32>,
}

async fn api_calc_advisor_uniques(
    State(rt): State<SharedRuntime>,
    Query(q): Query<AdvisorUniquesQuery>,
) -> Json<Value> {
    let st = rt.pob_engine.status();
    if !st.ready {
        return Json(json!({
            "ok": false,
            "ready": false,
            "booting": st.booting,
            "error": st.error.unwrap_or_else(|| "PoB2 engine is still booting".to_string())
        }));
    }

    // Ensure poe2scout Exalted/Divine prices are warm (non-blocking async)
    ensure_price_cache(&rt, false).await;
    let league = current_league(&rt);
    let price_snapshot = rt.price_cache.read().map(|c| c.clone()).unwrap_or_default();
    let rt_bg = rt.clone();

    let res = tokio::task::spawn_blocking(move || {
        let sheet = match rt_bg.pob_engine.cached_sheet() {
            Some(s) => s,
            None => sync_live_to_pob(&rt_bg, false)?,
        };
        let sim = rt_bg.pob_engine.simulate_uniques(
            PobUniqueAdvisorRequest {
                slot_name: q.slot.filter(|s| !s.trim().is_empty()),
                max_level: Some(q.max_level.unwrap_or(sheet.level)),
                limit: Some(q.limit.unwrap_or(18).clamp(1, 50)),
            },
            Duration::from_secs(25),
        )?;
        Ok::<_, String>(enrich_unique_recommendations(sim, &price_snapshot, &league))
    })
    .await
    .map_err(|e| format!("spawn_blocking join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok(advisor) => Json(json!({ "ok": true, "ready": true, "advisor": advisor })),
        Err(err) => Json(json!({ "ok": false, "ready": true, "error": err })),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdvisorRunesQuery {
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    slot: Option<String>,
    #[serde(default)]
    limit: Option<u32>,
}

fn enrich_rune_recommendations(
    advisor: &mut PobRuneAdvisorResult,
    price_cache: &crate::state::PriceCache,
    league: &str,
) {
    let div_rate = if price_cache.divine_price.is_finite() && price_cache.divine_price > 0.5 {
        price_cache.divine_price
    } else {
        300.0
    };
    for rec in &mut advisor.recommendations {
        if let Some(ex) = lookup_currency_ex_sync(price_cache, &rec.rune_name)
            .filter(|v| v.is_finite() && *v > 0.0)
        {
            let ex_r = if ex < 1.0 {
                (ex * 10000.0).round() / 10000.0
            } else {
                (ex * 100.0).round() / 100.0
            };
            let div_r = (ex / div_rate * 1000.0).round() / 1000.0;
            rec.cost_ex = Some(ex_r);
            rec.cost_div = Some(div_r);
            let gain = if rec.composite_score > 0.0 {
                rec.composite_score
            } else {
                rec.clear_dps_pct
            };
            if gain > 0.0 {
                rec.gain_per_exalt = Some(((gain / ex.max(0.5)) * 100.0).round() / 100.0);
            }
        }
        let item_cls = if rec.augment_type.trim().is_empty() {
            "Socketable"
        } else {
            rec.augment_type.as_str()
        };
        rec.trade_url = Some(build_trade2_url(
            league,
            &rec.rune_name,
            "",
            "Currency",
            item_cls,
        ));
    }
}

fn emotion_tier_rank(name: &str) -> u8 {
    let lo = name.trim().to_ascii_lowercase();
    if lo.contains("isolation") {
        13
    } else if lo.contains("suffering") {
        12
    } else if lo.contains("fear") {
        11
    } else if lo.contains("contempt") {
        10
    } else if lo.contains("ferocity") {
        9
    } else if lo.contains("melancholy") {
        8
    } else if lo.contains("despair") {
        7
    } else if lo.contains("disgust") {
        6
    } else if lo.contains("envy") {
        5
    } else if lo.contains("paranoia") {
        4
    } else if lo.contains("greed") {
        3
    } else if lo.contains("guilt") {
        2
    } else if lo.contains("ire") {
        1
    } else {
        0
    }
}

fn enrich_anoint_recommendations(
    advisor: &mut PobAnointRankResult,
    price_cache: &crate::state::PriceCache,
    league: &str,
) {
    let div_rate = if price_cache.divine_price.is_finite() && price_cache.divine_price > 0.5 {
        price_cache.divine_price
    } else {
        300.0
    };
    for rec in &mut advisor.recommendations {
        let mut sum_ex = 0.0_f64;
        let mut found_count = 0usize;
        let mut priciest_em: Option<(f64, &str)> = None;
        let mut highest_tier_em: Option<(u8, &str)> = None;

        for em in &rec.recipe {
            let tier = emotion_tier_rank(em);
            if highest_tier_em.map(|(t, _)| tier > t).unwrap_or(true) {
                highest_tier_em = Some((tier, em.as_str()));
            }
            if let Some(px) =
                lookup_currency_ex_sync(price_cache, em).filter(|v| v.is_finite() && *v > 0.0)
            {
                sum_ex += px;
                found_count += 1;
                if priciest_em.map(|(p, _)| px > p).unwrap_or(true) {
                    priciest_em = Some((px, em.as_str()));
                }
            }
        }

        if !rec.recipe.is_empty() && found_count == rec.recipe.len() && sum_ex > 0.0 {
            let ex_r = if sum_ex < 1.0 {
                (sum_ex * 10000.0).round() / 10000.0
            } else {
                (sum_ex * 100.0).round() / 100.0
            };
            let div_r = (sum_ex / div_rate * 1000.0).round() / 1000.0;
            rec.cost_ex = Some(ex_r);
            rec.cost_div = Some(div_r);
            let gain = if rec.composite_score > 0.0 {
                rec.composite_score
            } else {
                rec.clear_dps_pct
            };
            if gain > 0.0 {
                rec.gain_per_exalt = Some(((gain / sum_ex.max(0.5)) * 100.0).round() / 100.0);
            }
        }

        if let Some(target_em) = priciest_em
            .map(|(_, s)| s)
            .or_else(|| highest_tier_em.map(|(_, s)| s))
        {
            let canonical = canonical_emotion_display_name(target_em);
            rec.trade_url = Some(build_trade2_url(
                league,
                &canonical,
                "",
                "Currency",
                "Delirium",
            ));
        }
    }
}

async fn api_calc_advisor_runes(
    State(rt): State<SharedRuntime>,
    Query(q): Query<AdvisorRunesQuery>,
) -> Json<Value> {
    let st = rt.pob_engine.status();
    if !st.ready {
        return Json(json!({
            "ok": false,
            "ready": false,
            "booting": st.booting,
            "error": st.error.unwrap_or_else(|| "PoB2 engine is still booting".to_string())
        }));
    }

    ensure_price_cache(&rt, false).await;
    let league = current_league(&rt);
    let price_snapshot = rt.price_cache.read().map(|c| c.clone()).unwrap_or_default();

    let rt_bg = rt.clone();
    let req = PobRuneAdvisorRequest {
        mode: q.mode.unwrap_or_else(|| "balanced".to_string()),
        slot_name: q.slot.filter(|s| !s.trim().is_empty()),
        limit: Some(q.limit.unwrap_or(20).clamp(1, 40)),
    };

    let res = tokio::task::spawn_blocking(move || {
        let _ = sync_live_to_pob(&rt_bg, false);
        let mut advisor = rt_bg.pob_engine.recommend_runes(req, Duration::from_secs(25))?;
        enrich_rune_recommendations(&mut advisor, &price_snapshot, &league);
        Ok::<_, String>(advisor)
    })
    .await
    .map_err(|e| format!("spawn_blocking join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok(advisor) => Json(json!({
            "ok": advisor.error.is_none(),
            "ready": true,
            "advisor": advisor
        })),
        Err(err) => Json(json!({ "ok": false, "ready": true, "error": err })),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdvisorAnointsQuery {
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    limit: Option<u32>,
}

async fn api_calc_advisor_anoints(
    State(rt): State<SharedRuntime>,
    Query(q): Query<AdvisorAnointsQuery>,
) -> Json<Value> {
    let st = rt.pob_engine.status();
    if !st.ready {
        return Json(json!({
            "ok": false,
            "ready": false,
            "booting": st.booting,
            "error": st.error.unwrap_or_else(|| "PoB2 engine is still booting".to_string())
        }));
    }

    ensure_price_cache(&rt, false).await;
    let league = current_league(&rt);
    let price_snapshot = rt.price_cache.read().map(|c| c.clone()).unwrap_or_default();

    let rt_bg = rt.clone();
    let req = PobAnointRankRequest {
        mode: q.mode.unwrap_or_else(|| "balanced".to_string()),
        limit: Some(q.limit.unwrap_or(20).clamp(1, 50)),
    };

    let res = tokio::task::spawn_blocking(move || {
        let _ = sync_live_to_pob(&rt_bg, false);
        let mut advisor = rt_bg.pob_engine.rank_anoints(req, Duration::from_secs(30))?;
        enrich_anoint_recommendations(&mut advisor, &price_snapshot, &league);
        Ok::<_, String>(advisor)
    })
    .await
    .map_err(|e| format!("spawn_blocking join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok(advisor) => Json(json!({
            "ok": advisor.error.is_none(),
            "ready": true,
            "advisor": advisor
        })),
        Err(err) => Json(json!({ "ok": false, "ready": true, "error": err })),
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct NodePowerQuery {
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    limit: Option<u32>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct NodePowerBody {
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    limit: Option<u32>,
    #[serde(default)]
    node_ids: Vec<u32>,
    #[serde(default)]
    string_ids: Vec<String>,
}

async fn run_node_power(rt: SharedRuntime, req: PobNodePowerRequest) -> Json<Value> {
    let st = rt.pob_engine.status();
    if !st.ready {
        return Json(json!({
            "ok": false,
            "ready": false,
            "booting": st.booting,
            "error": st.error.unwrap_or_else(|| "PoB2 engine is still booting".to_string())
        }));
    }

    let rt_bg = rt.clone();
    let res = tokio::task::spawn_blocking(move || {
        let _ = sync_live_to_pob(&rt_bg, false);
        rt_bg
            .pob_engine
            .compute_node_power(req, Duration::from_secs(20))
    })
    .await
    .map_err(|e| format!("spawn_blocking join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok(power) => Json(json!({
            "ok": power.error.is_none(),
            "ready": true,
            "power": power
        })),
        Err(err) => Json(json!({ "ok": false, "ready": true, "error": err })),
    }
}

async fn api_calc_tree_node_power_get(
    State(rt): State<SharedRuntime>,
    Query(q): Query<NodePowerQuery>,
) -> Json<Value> {
    run_node_power(
        rt,
        PobNodePowerRequest {
            mode: q.mode.unwrap_or_else(|| "balanced".to_string()),
            limit: Some(q.limit.unwrap_or(120).clamp(1, 300)),
            node_ids: Vec::new(),
            string_ids: Vec::new(),
        },
    )
    .await
}

async fn api_calc_tree_node_power_post(
    State(rt): State<SharedRuntime>,
    Json(body): Json<NodePowerBody>,
) -> Json<Value> {
    let mut node_ids = body.node_ids;
    node_ids.truncate(200);
    let mut string_ids = body.string_ids;
    string_ids.truncate(200);
    run_node_power(
        rt,
        PobNodePowerRequest {
            mode: body.mode.unwrap_or_else(|| "balanced".to_string()),
            limit: Some(body.limit.unwrap_or(120).clamp(1, 300)),
            node_ids,
            string_ids,
        },
    )
    .await
}

/// Converts PoB2's read-back `PobImportedSkillGroup` list into editable `PobSkillGroupInput` items.
fn imported_skills_to_inputs(list: &[PobImportedSkillGroup]) -> Vec<PobSkillGroupInput> {
    list.iter()
        .map(|g| {
            let role = if g.is_main {
                "clear".to_string()
            } else if g.is_boss {
                "boss".to_string()
            } else {
                "buff".to_string()
            };
            PobSkillGroupInput {
                label: g.label.clone(),
                role,
                enabled: g.enabled,
                include_in_full_dps: g.include_in_full_dps,
                weapon_set: g.weapon_set.min(2),
                gems: g
                    .gems
                    .iter()
                    .map(|gm| PobGemInput {
                        name: gm.name.clone(),
                        game_id: None,
                        level: gm.level.clamp(0, 40),
                        quality: gm.quality.clamp(0, 30),
                        enabled: gm.enabled,
                        count: gm.count.clamp(1, 30),
                        skill_minion: gm
                            .skill_minion
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(|s| s.chars().take(200).collect()),
                        skill_minion_skill: gm.skill_minion_skill.filter(|&n| n > 0),
                    })
                    .collect(),
            }
        })
        .collect()
}

fn sanitize_skill_groups(groups: Vec<PobSkillGroupInput>) -> Vec<PobSkillGroupInput> {
    let mut out: Vec<PobSkillGroupInput> = groups
        .into_iter()
        .take(20)
        .filter_map(|mut g| {
            g.label = g.label.trim().chars().take(64).collect();
            let r_lo = g.role.trim().to_ascii_lowercase();
            g.role = match r_lo.as_str() {
                "clear" | "main" => "clear".to_string(),
                "boss" => "boss".to_string(),
                "buff" => "buff".to_string(),
                _ => String::new(),
            };
            g.weapon_set = g.weapon_set.min(2);
            g.gems = g
                .gems
                .into_iter()
                .take(10)
                .filter_map(|mut gm| {
                    gm.name = gm.name.trim().chars().take(80).collect();
                    if gm.name.is_empty() {
                        return None;
                    }
                    gm.level = gm.level.clamp(0, 40);
                    gm.quality = gm.quality.clamp(0, 30);
                    gm.count = gm.count.clamp(1, 30);
                    gm.skill_minion = gm
                        .skill_minion
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(|s| s.chars().take(200).collect());
                    gm.skill_minion_skill = gm.skill_minion_skill.filter(|&n| n > 0);
                    Some(gm)
                })
                .collect();
            if g.gems.is_empty() {
                None
            } else if g.gems.len() == 1
                && crate::pob::is_trivial_default_attack_name(&g.gems[0].name)
            {
                // v5.2.1 / v7.2.0: never persist PoB2's weapon-granted default attacks as editable user skill groups
                None
            } else {
                Some(g)
            }
        })
        .collect();

    if out.is_empty() {
        return out;
    }

    // MEDIUM-3 fix: deduplicate "clear" (first enabled wins) & "boss" (first wins), and ensure
    // at least one enabled group holds role="clear" so PoB2 never promotes a Spirit buff or 0-DPS disabled group!
    let mut clear_idx: Option<usize> = None;
    let mut boss_idx: Option<usize> = None;
    for (i, g) in out.iter_mut().enumerate() {
        if g.role == "clear" {
            if g.enabled && clear_idx.is_none() {
                clear_idx = Some(i);
            } else {
                g.role.clear();
            }
        } else if g.role == "boss" {
            if boss_idx.is_none() {
                boss_idx = Some(i);
            } else {
                g.role.clear();
            }
        }
    }
    if clear_idx.is_none() {
        let promote = out
            .iter()
            .position(|g| g.enabled && g.role != "buff")
            .or_else(|| out.iter().position(|g| g.enabled))
            .unwrap_or(0);
        out[promote].enabled = true;
        out[promote].role = "clear".to_string();
    }
    out
}

/// Strips trailing PoE 2 support gem tier numerals (`I`..`V`) so upgraded tiers
/// (e.g. `Rapid Attacks II`) replace lower tiers (`Rapid Attacks I`) in-place instead of duplicating!
pub fn gem_base_family(name: &str) -> String {
    let lo = name.trim().to_ascii_lowercase();
    for suffix in [" iii", " ii", " iv", " v", " i"] {
        if let Some(base) = lo.strip_suffix(suffix) {
            return base.trim().to_string();
        }
    }
    lo
}

#[derive(Debug, Clone)]
struct ParsedGemClipboard {
    name: String,
    level: u32,
    quality: u32,
    is_support: bool,
    is_spirit: bool,
    socket_count: u32,
}

/// Parses a PoE 2 `Ctrl+C` Skill/Support/Spirit Gem clipboard block (`Rarity: Gem`),
/// stripping `"You cannot use this item. Its stats will be ignored"` FIRST,
/// strictly ignoring `Requirements:\nLevel: XX`, and rejecting Uncut Gems (CRITICAL-1 + v6.0 fix!).
fn parse_poe2_gem_clipboard(raw: &str) -> Result<ParsedGemClipboard, String> {
    let cleaned = strip_unusable_warning(raw);
    let lines: Vec<&str> = cleaned
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() {
        return Err("Empty clipboard text".to_string());
    }
    let mut is_gem = false;
    let mut is_support = false;
    let mut is_spirit = false;
    let mut name = String::new();
    let mut level: u32 = 0;
    let mut quality: u32 = 0;
    let mut socket_count: u32 = 0;
    let mut expect_name = false;
    let mut expect_tags = false;
    let mut in_requirements = false;

    for line in &lines {
        let lo = line.to_ascii_lowercase();
        if line.starts_with("----") {
            in_requirements = false;
            expect_tags = false;
            continue;
        }
        if lo == "requirements:" {
            in_requirements = true;
            continue;
        }
        if lo.starts_with("item class:") {
            if lo.contains("uncut") {
                return Err("Uncut gems have no carved skill yet — engrave it first before scanning".to_string());
            }
            if lo.contains("gem") {
                is_gem = true;
            }
            if lo.contains("support") {
                is_support = true;
            }
            if lo.contains("spirit") {
                is_spirit = true;
            }
            continue;
        }
        if lo == "rarity: gem" {
            is_gem = true;
            expect_name = true;
            continue;
        }
        if expect_name {
            name = (*line).to_string();
            expect_name = false;
            expect_tags = true;
            continue;
        }
        if expect_tags {
            expect_tags = false;
            // v5.2.8: PoE 2 1.0 Persistent/Spirit/Buff gems (Wind Dancer, Herald of Thunder,
            // Combat Frenzy, Emergency Reload) copy with `Item Class: Skill Gems` and a tag line
            // directly under the name — mark them as buff/spirit so they never steal `clear` role!
            let tags: Vec<&str> = lo.split(',').map(|t| t.trim()).collect();
            if tags.iter().any(|t| *t == "support") {
                is_support = true;
            }
            let has_persistent_or_herald = tags
                .iter()
                .any(|t| *t == "persistent" || *t == "herald" || *t == "aura" || *t == "mark" || *t == "curse");
            let is_pure_buff = tags.iter().any(|t| *t == "buff")
                && !tags.iter().any(|t| matches!(*t, "ammunition" | "projectile" | "strike" | "slam" | "spell" | "channelling"));
            if has_persistent_or_herald || is_pure_buff {
                is_spirit = true;
            }
        }
        if in_requirements {
            continue;
        }
        // v5.2.1: PoE 2 engraved Spirit/Persistent gems use `Item Class: Skill Gems` + `Reservation: XX Spirit`
        if lo.starts_with("reservation:") && lo.contains("spirit") {
            is_spirit = true;
            continue;
        }
        if socket_count == 0 {
            if let Some(rest) = line.strip_prefix("Sockets:") {
                let cnt = rest
                    .split(|c: char| c.is_whitespace() || c == '-')
                    .filter(|tok| {
                        tok.len() == 1
                            && matches!(
                                tok.as_bytes()[0].to_ascii_uppercase(),
                                b'G' | b'R' | b'B' | b'W' | b'A' | b'D'
                            )
                    })
                    .count();
                socket_count = (cnt as u32).min(5);
                continue;
            }
        }
        if level == 0 {
            if let Some(rest) = line.strip_prefix("Level:") {
                let digits: String = rest
                    .trim()
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect();
                if let Ok(lv) = digits.parse::<u32>() {
                    level = lv.clamp(1, 40);
                }
                continue;
            }
        }
        if quality == 0 {
            if let Some(rest) = line.strip_prefix("Quality:") {
                let digits: String = rest
                    .trim()
                    .trim_start_matches('+')
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect();
                if let Ok(q) = digits.parse::<u32>() {
                    quality = q.clamp(0, 30);
                }
                continue;
            }
        }
    }

    if name.to_ascii_lowercase().starts_with("uncut ") {
        return Err("Uncut gems have no carved skill yet — engrave it first before scanning".to_string());
    }
    if !is_gem || name.is_empty() {
        return Err("Clipboard text is not a PoE 2 Skill or Support Gem (copy a gem with Ctrl+C)".to_string());
    }
    Ok(ParsedGemClipboard {
        name,
        level,
        quality,
        is_support,
        is_spirit,
        socket_count,
    })
}

pub struct IngestGemOutcome {
    pub name: String,
    pub level: u32,
    pub quality: u32,
    pub is_support: bool,
    pub is_spirit: bool,
    pub socket_count: u32,
    pub group_index: usize,
    pub target_group_name: String,
    pub group_gem_count: usize,
    pub state_rev: u64,
}

fn find_group_index_by_name(
    groups: &[PobSkillGroupInput],
    target_name: &str,
    hint_idx: Option<usize>,
) -> Option<usize> {
    let want = target_name.trim();
    if want.is_empty() {
        return None;
    }
    let matches_group = |g: &PobSkillGroupInput| -> bool {
        g.label.eq_ignore_ascii_case(want)
            || g.gems
                .first()
                .map(|gm| gm.name.eq_ignore_ascii_case(want))
                .unwrap_or(false)
    };
    if let Some(hi) = hint_idx {
        if let Some(g) = groups.get(hi) {
            if matches_group(g) {
                return Some(hi);
            }
        }
    }
    groups.iter().position(matches_group)
}

/// Shared synchronous PoE 2 gem intake used by BOTH `POST /api/calc/skills` AND F6 Guided Sweep (`log_parser.rs`).
pub fn ingest_gem_sync(
    rt: &AppRuntime,
    raw_gem: &str,
    target_group: Option<&str>,
    group_index: Option<usize>,
    replace_supports: bool,
) -> Result<IngestGemOutcome, String> {
    let parsed = parse_poe2_gem_clipboard(raw_gem)?;

    let is_fresh_scan = rt.fresh_skill_scan.load(Ordering::Relaxed);
    let prev_scanned_group = rt.last_scanned_skill_group.read().ok().and_then(|g| *g);

    // Snapshot cached sheet BEFORE taking rt.live write lock (atomic read-modify-write, MEDIUM-3!)
    let cached_fallback = if is_fresh_scan {
        None
    } else {
        rt.pob_engine
            .cached_sheet()
            .map(|s| imported_skills_to_inputs(&s.skills))
    };

    let (updated_group, target_group_name, group_gem_count) = (|| -> Result<(usize, String, usize), String> {
        let mut live = rt
            .live
            .write()
            .map_err(|_| "Live state lock poisoned".to_string())?;
        let mut groups: Vec<PobSkillGroupInput> = if is_fresh_scan {
            Vec::new()
        } else {
            live.custom_skills
                .clone()
                .filter(|v| !v.is_empty())
                .or(cached_fallback)
                .or_else(|| {
                    live.pob_calc
                        .as_ref()
                        .map(|s| imported_skills_to_inputs(&s.skills))
                })
                .unwrap_or_default()
        };

        let target_lo = parsed.name.to_ascii_lowercase();
        let target_fam = gem_base_family(&parsed.name);
        let resolved_by_name = target_group
            .and_then(|tg| find_group_index_by_name(&groups, tg, group_index));
        let updated_group: usize;

        if parsed.is_support {
            if groups.is_empty() {
                return Err(
                    "Scan a Skill Gem first (Ctrl+C), then Ctrl+C its linked Support Gems!"
                        .to_string(),
                );
            }
            let gi = resolved_by_name
                .or(group_index)
                .or(prev_scanned_group)
                .filter(|&i| i < groups.len())
                .unwrap_or(0);
            let grp = &mut groups[gi];
            if replace_supports && grp.gems.len() > 1 {
                grp.gems.truncate(1);
            }
            // Match exact name OR same support tier family (e.g. Rapid Attacks I -> Rapid Attacks II replaces in-place!)
            if let Some(gm) = grp.gems.iter_mut().skip(1).find(|g| {
                g.name.eq_ignore_ascii_case(&target_lo)
                    || (!target_fam.is_empty() && gem_base_family(&g.name) == target_fam)
            }) {
                gm.name = parsed.name.clone();
                gm.game_id = None;
                if parsed.level > 0 {
                    gm.level = parsed.level;
                }
                gm.quality = parsed.quality;
                gm.enabled = true;
            } else {
                if grp.gems.len() >= 10 {
                    return Err(format!(
                        "Skill group #{} already has the maximum of 10 gems",
                        gi + 1
                    ));
                }
                grp.gems.push(PobGemInput {
                    name: parsed.name.clone(),
                    game_id: None,
                    level: parsed.level,
                    quality: parsed.quality,
                    enabled: true,
                    count: 1,
                    skill_minion: None,
                    skill_minion_skill: None,
                });
            }
            updated_group = gi;
        } else if let Some(gi) = resolved_by_name.or(group_index) {
            let Some(grp) = groups.get_mut(gi) else {
                return Err(format!("Target skill group #{gi} does not exist"));
            };
            if let Some(gm) = grp
                .gems
                .iter_mut()
                .find(|g| g.name.eq_ignore_ascii_case(&target_lo))
            {
                if parsed.level > 0 {
                    gm.level = parsed.level;
                }
                gm.quality = parsed.quality;
                gm.enabled = true;
                gm.game_id = None;
            } else {
                if grp.gems.len() >= 10 {
                    return Err(format!("Skill group #{gi} already has the maximum of 10 gems"));
                }
                grp.gems.push(PobGemInput {
                    name: parsed.name.clone(),
                    game_id: None,
                    level: parsed.level,
                    quality: parsed.quality,
                    enabled: true,
                    count: 1,
                    skill_minion: None,
                    skill_minion_skill: None,
                });
            }
            if replace_supports && grp.gems.len() > 1 {
                grp.gems.truncate(1);
            }
            updated_group = gi;
        } else if let Some((gi, gm)) = groups.iter_mut().enumerate().find_map(|(i, grp)| {
            grp.gems
                .iter_mut()
                .find(|g| g.name.eq_ignore_ascii_case(&target_lo))
                .map(|g| (i, g))
        }) {
            if parsed.level > 0 {
                gm.level = parsed.level;
            }
            gm.quality = parsed.quality;
            gm.enabled = true;
            gm.game_id = None;
            groups[gi].enabled = true;
            if replace_supports && groups[gi].gems.len() > 1 {
                groups[gi].gems.truncate(1);
            }
            updated_group = gi;
        } else {
            // Unmatched Active Skill or Spirit Gem creates its own clean socket group (zero phantom supports!)
            if groups.len() >= 20 {
                return Err("Maximum of 20 skill groups reached".to_string());
            }
            let has_clear = groups.iter().any(|g| g.enabled && g.role == "clear");
            let has_boss = groups.iter().any(|g| g.role == "boss");
            let role = if parsed.is_spirit {
                "buff"
            } else if !has_clear {
                "clear"
            } else if !has_boss && target_lo.contains("shockburst") {
                "boss"
            } else {
                ""
            };
            groups.push(PobSkillGroupInput {
                label: parsed.name.clone(),
                role: role.to_string(),
                enabled: true,
                include_in_full_dps: false,
                weapon_set: 0,
                gems: vec![PobGemInput {
                    name: parsed.name.clone(),
                    game_id: None,
                    level: parsed.level,
                    quality: parsed.quality,
                    enabled: true,
                    count: 1,
                    skill_minion: None,
                    skill_minion_skill: None,
                }],
            });
            updated_group = groups.len() - 1;
        }

        let sanitized = sanitize_skill_groups(groups);
        let final_gi = updated_group.min(sanitized.len().saturating_sub(1));
        let target_group_name = sanitized
            .get(final_gi)
            .map(|g| {
                if !g.label.is_empty() {
                    g.label.clone()
                } else {
                    g.gems.first().map(|gm| gm.name.clone()).unwrap_or_default()
                }
            })
            .unwrap_or_default();
        let group_gem_count = sanitized.get(final_gi).map(|g| g.gems.len()).unwrap_or(0);
        live.custom_skills = Some(sanitized);
        Ok((final_gi, target_group_name, group_gem_count))
    })()?;

    rt.fresh_skill_scan.store(false, Ordering::Relaxed);
    if !parsed.is_support {
        if let Ok(mut lg) = rt.last_scanned_skill_group.write() {
            *lg = Some(updated_group);
        }
        rt.last_scanned_skill_sockets
            .store(parsed.socket_count, Ordering::Relaxed);
    }
    if let Ok(mut hud) = rt.hud.write() {
        let now_ms = Utc::now().timestamp_millis();
        hud.toast_text = if parsed.is_support {
            format!(
                "Linked {} -> {} ({} gems)",
                parsed.name, target_group_name, group_gem_count
            )
        } else if parsed.socket_count > 0 {
            format!(
                "Scanned {} Lv{} ({} sockets) — Ctrl+C its supports!",
                parsed.name, parsed.level, parsed.socket_count
            )
        } else {
            format!("Scanned {} Lv{}!", parsed.name, parsed.level)
        };
        hud.toast_color = "#62ab7a".to_string();
        hud.toast_expires_at = now_ms + 3600;
        hud.force_visible_until = hud.force_visible_until.max(now_ms + 3600);
    }
    let state_rev = rt.bump_state_rev();

    Ok(IngestGemOutcome {
        name: parsed.name,
        level: parsed.level,
        quality: parsed.quality,
        is_support: parsed.is_support,
        is_spirit: parsed.is_spirit,
        socket_count: parsed.socket_count,
        group_index: updated_group,
        target_group_name,
        group_gem_count,
        state_rev,
    })
}

async fn api_calc_gems_get(State(rt): State<SharedRuntime>) -> Json<Value> {
    let st = rt.pob_engine.status();
    if !st.ready {
        return Json(json!({
            "ok": false,
            "ready": false,
            "booting": st.booting,
            "gems": []
        }));
    }
    let eng = rt.pob_engine.clone();
    let res = tokio::task::spawn_blocking(move || eng.list_gems(Duration::from_secs(10)))
        .await
        .map_err(|e| format!("spawn_blocking join error: {e}"))
        .and_then(|r| r);
    match res {
        Ok(cat) => Json(serde_json::to_value(cat).unwrap_or_else(|_| json!({ "ok": false, "gems": [] }))),
        Err(err) => Json(json!({ "ok": false, "error": err, "gems": [] })),
    }
}

async fn api_calc_skills_get(State(rt): State<SharedRuntime>) -> Json<Value> {
    let st = rt.pob_engine.status();
    let fresh_scan = rt.fresh_skill_scan.load(Ordering::Relaxed);
    let last_group = rt.last_scanned_skill_group.read().ok().and_then(|g| *g);
    let custom_active = rt
        .live
        .read()
        .ok()
        .and_then(|l| l.custom_skills.as_ref().map(|s| !s.is_empty()))
        .unwrap_or(false);

    if fresh_scan {
        return Json(json!({
            "ok": true,
            "ready": st.ready,
            "freshScan": true,
            "lastScannedGroup": last_group,
            "customActive": false,
            "skills": []
        }));
    }

    if let Some(sheet) = rt.pob_engine.cached_sheet() {
        let inputs = imported_skills_to_inputs(&sheet.skills);
        return Json(json!({
            "ok": true,
            "ready": st.ready,
            "freshScan": false,
            "lastScannedGroup": last_group,
            "customActive": custom_active,
            "skills": inputs,
            "rawSheetSkills": sheet.skills
        }));
    }

    let fallback = rt
        .live
        .read()
        .ok()
        .and_then(|l| {
            l.custom_skills.clone().or_else(|| {
                l.pob_calc
                    .as_ref()
                    .map(|s| imported_skills_to_inputs(&s.skills))
            })
        })
        .unwrap_or_default();

    Json(json!({
        "ok": true,
        "ready": st.ready,
        "freshScan": false,
        "lastScannedGroup": last_group,
        "customActive": custom_active,
        "skills": fallback
    }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct CalcSkillsPostBody {
    #[serde(default)]
    reset: bool,
    #[serde(default)]
    clear_for_scan: bool,
    #[serde(default)]
    skills: Option<Vec<PobSkillGroupInput>>,
    #[serde(default)]
    parse_gem_raw: Option<String>,
    #[serde(default)]
    target_group: Option<String>,
    #[serde(default)]
    group_index: Option<usize>,
    #[serde(default)]
    replace_supports: bool,
}

async fn api_calc_skills_post(
    State(rt): State<SharedRuntime>,
    Json(body): Json<CalcSkillsPostBody>,
) -> Json<Value> {
    let mut parsed_gem_info: Option<Value> = None;

    if body.clear_for_scan {
        rt.fresh_skill_scan.store(true, Ordering::Relaxed);
        if let Ok(mut lg) = rt.last_scanned_skill_group.write() {
            *lg = None;
        }
        rt.last_scanned_skill_sockets.store(0, Ordering::Relaxed);
        if let Ok(mut live) = rt.live.write() {
            live.custom_skills = None;
        }
        if let Ok(mut hud) = rt.hud.write() {
            let now_ms = Utc::now().timestamp_millis();
            hud.toast_text = "Skills cleared — open G in PoE 2, Ctrl+C Skill Gem then its Supports!".to_string();
            hud.toast_color = "#62ab7a".to_string();
            hud.toast_expires_at = now_ms + 4500;
            hud.force_visible_until = hud.force_visible_until.max(now_ms + 4500);
        }
        let rev = rt.bump_state_rev();
        rt.save_live_state(true);
        return Json(json!({
            "ok": true,
            "ready": rt.pob_engine.status().ready,
            "freshScan": true,
            "lastScannedGroup": null,
            "customActive": false,
            "stateRev": rev,
            "skills": []
        }));
    } else if body.reset {
        rt.fresh_skill_scan.store(false, Ordering::Relaxed);
        if let Ok(mut lg) = rt.last_scanned_skill_group.write() {
            *lg = None;
        }
        rt.last_scanned_skill_sockets.store(0, Ordering::Relaxed);
        if let Ok(mut live) = rt.live.write() {
            live.custom_skills = None;
        }
        rt.bump_state_rev();
    } else if let Some(ref raw_gem) = body.parse_gem_raw {
        let out = match ingest_gem_sync(
            &rt,
            raw_gem,
            body.target_group.as_deref(),
            body.group_index,
            body.replace_supports,
        ) {
            Ok(o) => o,
            Err(e) => return Json(json!({ "ok": false, "error": e })),
        };
        parsed_gem_info = Some(json!({
            "name": out.name,
            "level": out.level,
            "quality": out.quality,
            "isSupport": out.is_support,
            "isSpirit": out.is_spirit,
            "socketCount": out.socket_count,
            "groupIndex": out.group_index,
            "targetGroupName": out.target_group_name,
            "groupGemCount": out.group_gem_count,
            "stateRev": out.state_rev
        }));
    } else if let Some(skills_in) = body.skills {
        let sanitized = sanitize_skill_groups(skills_in);
        if sanitized.is_empty() {
            return Json(json!({ "ok": false, "error": "At least one skill group with a gem is required" }));
        }
        rt.fresh_skill_scan.store(false, Ordering::Relaxed);
        if let Ok(mut live) = rt.live.write() {
            live.custom_skills = Some(sanitized);
        }
        rt.bump_state_rev();
    } else {
        return Json(json!({ "ok": false, "error": "Expected skills, parseGemRaw, clearForScan=true, or reset=true" }));
    }

    if !rt.pob_engine.status().ready {
        rt.save_live_state(true);
        let cur = rt.live.read().ok().and_then(|l| l.custom_skills.clone());
        return Json(json!({
            "ok": true,
            "ready": false,
            "reset": body.reset,
            "customActive": cur.is_some(),
            "skills": cur.unwrap_or_default(),
            "parsedGem": parsed_gem_info
        }));
    }

    let rt_bg = rt.clone();
    let res = tokio::task::spawn_blocking(move || {
        let sheet = sync_live_to_pob(&rt_bg, true)?;
        rt_bg.save_live_state(true);
        Ok::<_, String>(sheet)
    })
    .await
    .map_err(|e| format!("spawn_blocking join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok(sheet) => {
            let weakness = format_pob_weakness_note(&sheet);
            let inputs = imported_skills_to_inputs(&sheet.skills);
            let custom_active = rt
                .live
                .read()
                .ok()
                .and_then(|l| l.custom_skills.as_ref().map(|s| !s.is_empty()))
                .unwrap_or(false);
            let last_group = rt.last_scanned_skill_group.read().ok().and_then(|g| *g);
            Json(json!({
                "ok": true,
                "ready": true,
                "reset": body.reset,
                "freshScan": false,
                "lastScannedGroup": last_group,
                "customActive": custom_active,
                "skills": inputs,
                "parsedGem": parsed_gem_info,
                "sheet": sheet,
                "weaknessNote": weakness
            }))
        }
        Err(err) => Json(json!({ "ok": false, "error": err })),
    }
}

async fn api_calc_export_pob(State(rt): State<SharedRuntime>) -> Json<Value> {
    let st = rt.pob_engine.status();
    if !st.ready {
        return Json(json!({
            "ok": false,
            "ready": false,
            "booting": st.booting,
            "error": st.error.unwrap_or_else(|| "PoB2 engine is still booting".to_string())
        }));
    }
    let rt_bg = rt.clone();
    let res = tokio::task::spawn_blocking(move || {
        let _ = sync_live_to_pob(&rt_bg, false);
        rt_bg.pob_engine.export_build(true, Duration::from_secs(12))
    })
    .await
    .map_err(|e| format!("spawn_blocking join error: {e}"))
    .and_then(|r| r);

    match res {
        Ok(exp) => Json(json!({
            "ok": exp.error.is_none(),
            "xml": exp.xml,
            "shareCode": exp.share_code,
            "error": exp.error
        })),
        Err(err) => Json(json!({ "ok": false, "error": err })),
    }
}

async fn api_pob_update_status(
    State(rt): State<SharedRuntime>,
    Query(q): Query<HashMap<String, String>>,
) -> Json<Value> {
    let check_remote = q
        .get("checkRemote")
        .map(|s| s == "1" || s.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let status = get_pob_update_status(&rt, check_remote).await;
    Json(serde_json::to_value(status).unwrap_or_else(|_| json!({ "ok": false })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PobUpdateBody {
    #[serde(default)]
    mode: Option<String>,
}

async fn api_pob_update(
    State(rt): State<SharedRuntime>,
    raw_body: axum::body::Bytes,
) -> Json<Value> {
    let mode = if raw_body.iter().all(|b| b.is_ascii_whitespace()) {
        "full".to_string()
    } else {
        match serde_json::from_slice::<PobUpdateBody>(&raw_body) {
            Ok(b) => b.mode.unwrap_or_else(|| "full".to_string()),
            Err(e) => {
                return Json(json!({
                    "ok": false,
                    "error": format!("Invalid JSON body: {e}")
                }));
            }
        }
    };
    let res = run_pob_runtime_update(&rt, &mode).await;
    Json(serde_json::to_value(res).unwrap_or_else(|_| json!({ "ok": false })))
}

async fn api_pob_rollback(State(rt): State<SharedRuntime>) -> Json<Value> {
    match rollback_pob_runtime(&rt).await {
        Ok(st) => Json(serde_json::to_value(st).unwrap_or_else(|_| json!({ "ok": true }))),
        Err(err) => Json(json!({ "ok": false, "error": err })),
    }
}

// =========================================================================
// v6.0 AUTHORITATIVE GEAR EQUIP, GEM ADVICE, SYNC HUB, OAUTH & WATCHER APIs
// =========================================================================

/// Strips PoE 2's `"You cannot use this item. Its stats will be ignored"` warning line
/// (and any immediately redundant separator) BEFORE parsing item names, slots, or gems.
pub fn strip_unusable_warning(raw: &str) -> String {
    let lines: Vec<&str> = raw.lines().collect();
    let mut out: Vec<&str> = Vec::with_capacity(lines.len());
    let mut i = 0;
    while i < lines.len() {
        let trimmed = lines[i].trim();
        let lo = trimmed.to_ascii_lowercase();
        if lo.starts_with("you cannot use this item") {
            let prev_is_sep_or_empty = out
                .last()
                .map(|l| l.trim().starts_with("----"))
                .unwrap_or(true);
            if let Some(next) = lines.get(i + 1) {
                if next.trim().starts_with("----") && prev_is_sep_or_empty {
                    i += 2;
                    continue;
                }
            }
            i += 1;
            continue;
        }
        out.push(lines[i]);
        i += 1;
    }
    out.join("\n")
}

struct ItemHeaderMeta {
    item_class: String,
    rarity: String,
    name: String,
    base: String,
    item_level: u32,
}

fn parse_item_header_meta(cleaned: &str) -> ItemHeaderMeta {
    let mut item_class = String::new();
    let mut rarity = String::new();
    let mut header_lines: Vec<String> = Vec::new();
    let mut item_level: u32 = 0;
    let mut in_header = true;

    for raw_ln in cleaned.lines() {
        let t = raw_ln.trim();
        if t.is_empty() {
            continue;
        }
        if t.starts_with("----") {
            in_header = false;
            continue;
        }
        if in_header {
            if let Some(rest) = t.strip_prefix("Item Class:") {
                item_class = rest.trim().to_string();
            } else if let Some(rest) = t.strip_prefix("Rarity:") {
                rarity = rest.trim().to_string();
            } else {
                header_lines.push(t.to_string());
            }
        } else if item_level == 0 {
            if let Some(rest) = t.strip_prefix("Item Level:") {
                let digits: String = rest
                    .trim()
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect();
                if let Ok(il) = digits.parse::<u32>() {
                    item_level = il;
                }
            }
        }
    }

    let name = header_lines
        .first()
        .cloned()
        .unwrap_or_else(|| item_class.clone());
    let base = header_lines
        .get(1)
        .cloned()
        .unwrap_or_else(|| name.clone());

    ItemHeaderMeta {
        item_class,
        rarity,
        name,
        base,
        item_level,
    }
}

pub fn quick_item_title(raw: &str) -> String {
    let cleaned = strip_unusable_warning(raw);
    let meta = parse_item_header_meta(&cleaned);
    if !meta.name.is_empty() {
        meta.name
    } else if !meta.item_class.is_empty() {
        meta.item_class
    } else {
        "Item".to_string()
    }
}

/// Detects the base equippable category from a cleaned PoE 2 `Item Class:` header.
/// Returns `None` for non-equippable items (Currency, Gems, Waystones, Runes, Tablets, Omens, etc.).
pub fn detect_equippable_slot_class(raw: &str) -> Option<&'static str> {
    let cleaned = strip_unusable_warning(raw);
    let meta = parse_item_header_meta(&cleaned);
    let ic = meta.item_class.trim().to_ascii_lowercase();
    if ic.is_empty()
        || ic.contains("gem")
        || ic.contains("currency")
        || ic.contains("waystone")
        || ic.contains("tablet")
        || ic.contains("omen")
        || ic.contains("fragment")
        || ic.contains("socketable")
        || ic.contains("augment")
        || ic.contains("rune")
        || ic.contains("soul core")
        || ic.contains("quest")
        || ic.contains("relic")
        || ic.contains("logbook")
        || ic.contains("inscribed")
        || ic.contains("barya")
    {
        return None;
    }

    match ic.as_str() {
        "crossbows" | "bows" | "staves" | "quarterstaves" | "warstaves" | "wands" | "sceptres"
        | "one hand swords" | "two hand swords" | "one hand maces" | "two hand maces"
        | "one hand axes" | "two hand axes" | "daggers" | "claws" | "spears" | "flails"
        | "talismans" | "traps" => Some("Weapon"),
        "shields" | "crest shields" | "tower shields" | "targes" | "bucklers" | "foci"
        | "focus" | "quivers" => Some("Weapon2"),
        "helmets" => Some("Helm"),
        "body armours" => Some("BodyArmour"),
        "gloves" => Some("Gloves"),
        "boots" => Some("Boots"),
        "amulets" => Some("Amulet"),
        "rings" => Some("Rings"),
        "belts" => Some("Belt"),
        "life flasks" => Some("Flask1"),
        "mana flasks" => Some("Flask2"),
        "flasks" | "utility flasks" => {
            if cleaned.to_ascii_lowercase().contains("mana flask") {
                Some("Flask2")
            } else {
                Some("Flask1")
            }
        }
        "charms" => Some("Charms"),
        "jewels" => Some("Jewels"),
        "transcendent limbs" | "transcendent limb" | "transcendent arms" | "transcendent arm"
        | "transcendent legs" | "transcendent leg" => {
            let name_lo = meta.name.to_ascii_lowercase();
            let base_lo = meta.base.to_ascii_lowercase();
            if ic.contains("leg") || name_lo.contains("leg") || base_lo.contains("leg") {
                Some("Legs")
            } else {
                Some("Arms")
            }
        }
        "prospero's coins" | "prospero's coin" | "assassin coins" | "assassin coin" => Some("Coins"),
        _ => None,
    }
}

/// Maps any UI, PoB2, or Item Class slot name into canonical `live.equipped_gear` storage keys
/// (`Weapon`, `Weapon2`, `Helm`, `BodyArmour`, `Gloves`, `Boots`, `Amulet`, `Ring1..3`, `Belt`,
/// `Flask1..2`, `Charm1..6`, `Arm1..2`, `Leg1..2`, `Prospero's Coin 1..2`, `Jewel1..N`).
pub fn canonical_equip_slot_key(slot_or_class: &str) -> Option<String> {
    let trimmed = slot_or_class.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lo = trimmed.to_ascii_lowercase();
    let mapped = match lo.as_str() {
        "weapon" | "weapon 1" | "weapon1" | "mainhand" | "crossbow" | "crossbows" | "bows"
        | "bow" | "staves" | "staff" | "quarterstaves" | "quarterstaff" | "warstaves"
        | "warstaff" | "wands" | "wand" | "sceptres" | "sceptre" | "one hand swords"
        | "two hand swords" | "one hand maces" | "two hand maces" | "one hand axes"
        | "two hand axes" | "daggers" | "claws" | "spears" | "flails" | "talismans"
        | "talisman" | "traps" | "trap" => "Weapon",
        "weapon2" | "weapon 2" | "offhand" | "shield" | "shields" | "crest shields"
        | "tower shields" | "targes" | "buckler" | "bucklers" | "focus" | "foci" | "quiver"
        | "quivers" => "Weapon2",
        "helm" | "helmet" | "helmets" | "head" => "Helm",
        "bodyarmour" | "body armour" | "body armours" | "body" | "chest" => "BodyArmour",
        "gloves" | "hands" => "Gloves",
        "boots" | "feet" => "Boots",
        "amulet" | "amulets" | "neck" => "Amulet",
        "ring1" | "ring 1" | "ring" | "rings" => "Ring1",
        "ring2" | "ring 2" => "Ring2",
        "ring3" | "ring 3" => "Ring3",
        "belt" | "belts" | "waist" => "Belt",
        "flask1" | "flask 1" | "flask" | "life flasks" => "Flask1",
        "flask2" | "flask 2" | "mana flasks" => "Flask2",
        "charm1" | "charm 1" | "charm" | "charms" => "Charm1",
        "charm2" | "charm 2" => "Charm2",
        "charm3" | "charm 3" => "Charm3",
        "charm4" | "charm 4" => "Charm4",
        "charm5" | "charm 5" => "Charm5",
        "charm6" | "charm 6" => "Charm6",
        "arm1" | "arm 1" | "arm" | "transcendent arm" | "transcendent arms" => "Arm1",
        "arm2" | "arm 2" => "Arm2",
        "leg1" | "leg 1" | "leg" | "transcendent leg" | "transcendent legs" => "Leg1",
        "leg2" | "leg 2" => "Leg2",
        "prospero's coin" | "prospero's coin 1" | "prosperos coin 1" | "prosperoscoin1"
        | "coin1" | "coin 1" => "Prospero's Coin 1",
        "prospero's coin 2" | "prosperos coin 2" | "prosperoscoin2" | "coin2" | "coin 2" => {
            "Prospero's Coin 2"
        }
        "jewel" | "jewels" => "Jewel1",
        _ => {
            if let Some(rest) = lo.strip_prefix("jewel") {
                let num_str = rest.trim();
                if let Ok(n) = num_str.parse::<u32>() {
                    if (1..=20).contains(&n) {
                        return Some(format!("Jewel{n}"));
                    }
                    return Some(format!("Jewel {n}"));
                }
                return Some(trimmed.to_string());
            }
            if lo.starts_with("weapon 1 swap") || lo.starts_with("weapon 2 swap") {
                return Some(trimmed.to_string());
            }
            return None;
        }
    };
    Some(mapped.to_string())
}

fn slot_aliases_for_canonical(canon: &str) -> Vec<String> {
    let static_aliases: &[&str] = match canon {
        "Weapon" => &["weapon", "weapon 1", "weapon1", "mainhand"],
        "Weapon2" => &["weapon2", "weapon 2", "offhand"],
        "Helm" => &["helm", "helmet"],
        "BodyArmour" => &["bodyarmour", "body armour", "body", "chest"],
        "Gloves" => &["gloves"],
        "Boots" => &["boots"],
        "Amulet" => &["amulet"],
        "Ring1" => &["ring1", "ring 1"],
        "Ring2" => &["ring2", "ring 2"],
        "Ring3" => &["ring3", "ring 3"],
        "Belt" => &["belt"],
        "Flask1" => &["flask1", "flask 1"],
        "Flask2" => &["flask2", "flask 2"],
        "Charm1" => &["charm1", "charm 1", "charm", "charms"],
        "Charm2" => &["charm2", "charm 2"],
        "Charm3" => &["charm3", "charm 3"],
        "Charm4" => &["charm4", "charm 4"],
        "Charm5" => &["charm5", "charm 5"],
        "Charm6" => &["charm6", "charm 6"],
        "Arm1" => &["arm1", "arm 1", "arm", "transcendent arm"],
        "Arm2" => &["arm2", "arm 2"],
        "Leg1" => &["leg1", "leg 1", "leg", "transcendent leg"],
        "Leg2" => &["leg2", "leg 2"],
        "Prospero's Coin 1" => &[
            "prospero's coin 1",
            "prospero's coin",
            "prosperos coin 1",
            "prosperoscoin1",
            "coin1",
            "coin 1",
        ],
        "Prospero's Coin 2" => &[
            "prospero's coin 2",
            "prosperos coin 2",
            "prosperoscoin2",
            "coin2",
            "coin 2",
        ],
        "Jewel1" => &["jewel1", "jewel 1", "jewel", "jewels"],
        _ => &[],
    };
    if !static_aliases.is_empty() {
        return static_aliases.iter().map(|s| (*s).to_string()).collect();
    }
    if let Some(rest) = canon.strip_prefix("Jewel") {
        if let Ok(n) = rest.parse::<u32>() {
            return vec![format!("jewel{n}"), format!("jewel {n}")];
        }
    }
    Vec::new()
}

fn has_gear_slot(gear: &HashMap<String, Value>, canon: &str) -> bool {
    let aliases = slot_aliases_for_canonical(canon);
    gear.keys().any(|k| {
        let kl = k.trim().to_ascii_lowercase();
        kl == canon.to_ascii_lowercase() || aliases.iter().any(|a| a == &kl)
    })
}

fn classify_2h_weapon_item_class(item_class_lo: &str) -> (bool, bool, bool, bool, bool) {
    // Returns `(is_2h, is_bow, is_staff, is_talisman, is_2h_martial)`
    match item_class_lo.trim() {
        "bows" | "bow" => (true, true, false, false, false),
        "staves" | "staff" => (true, false, true, false, false),
        "talismans" | "talisman" => (true, false, false, true, false),
        "two hand maces" | "two hand mace" | "two hand swords" | "two hand sword"
        | "two hand axes" | "two hand axe" => (true, false, false, false, true),
        "crossbows" | "crossbow" | "quarterstaves" | "quarterstaff"
        | "warstaves" | "warstaff" | "traps" | "trap"
        | "fishing rods" | "fishing rod" => (true, false, false, false, false),
        _ => (false, false, false, false, false),
    }
}

fn equipped_offhand_info(gear: &HashMap<String, Value>) -> Option<(String, String, String)> {
    let aliases = slot_aliases_for_canonical("Weapon2");
    gear.iter().find_map(|(k, v)| {
        let kl = k.trim().to_ascii_lowercase();
        if kl != "weapon2" && !aliases.iter().any(|a| a == &kl) {
            return None;
        }
        let ic = v
            .get("itemClass")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let base = v
            .get("base")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let raw = v
            .get("raw")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        Some((ic, base, raw))
    })
}

pub struct EquipGearOutcome {
    pub slot: String,
    pub prev_raw: String,
    pub state_rev: u64,
    pub item_name: String,
    pub cleared: bool,
}

/// Authoritative synchronous gear equip/undo helper used by BOTH `POST /api/gear/equip` AND F6 Sweep!
pub fn equip_gear_sync(
    rt: &AppRuntime,
    raw_opt: Option<&str>,
    slot_opt: Option<&str>,
    undo: bool,
    is_sweep: bool,
) -> Result<EquipGearOutcome, String> {
    let cleaned_opt: Option<String> = raw_opt
        .map(strip_unusable_warning)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut live = rt
        .live
        .write()
        .map_err(|_| "Live state lock poisoned".to_string())?;

    // Resolve target canonical slot key
    let target_slot: String = if let Some(explicit) = slot_opt.filter(|s| !s.trim().is_empty()) {
        canonical_equip_slot_key(explicit)
            .ok_or_else(|| format!("Unsupported gear slot: '{explicit}'"))?
    } else if let Some(ref cleaned) = cleaned_opt {
        let cls = detect_equippable_slot_class(cleaned).ok_or_else(|| {
            "Item is not equippable gear (copy an equippable weapon, armour, jewellery, flask, charm, or jewel)".to_string()
        })?;
        match cls {
            "Rings" => {
                if !has_gear_slot(&live.equipped_gear, "Ring1") {
                    rt.sweep_ring_toggle.store(true, Ordering::SeqCst);
                    "Ring1".to_string()
                } else if !has_gear_slot(&live.equipped_gear, "Ring2") {
                    rt.sweep_ring_toggle.store(false, Ordering::SeqCst);
                    "Ring2".to_string()
                } else if is_sweep {
                    let use_r2 = rt.sweep_ring_toggle.fetch_xor(true, Ordering::SeqCst);
                    if use_r2 {
                        "Ring2".to_string()
                    } else {
                        "Ring1".to_string()
                    }
                } else {
                    "Ring1".to_string()
                }
            }
            "Charms" => {
                // Support Charm 1..6 dynamically based on active unlocked Charm slots (default 3)
                let charm_cap = live
                    .pob_calc
                    .as_ref()
                    .map(|s| {
                        s.active_slots
                            .iter()
                            .filter(|sl| sl.starts_with("Charm "))
                            .count()
                            .clamp(3, 6)
                    })
                    .unwrap_or(3);
                let mut chosen: Option<String> = None;
                for n in 1..=charm_cap {
                    let cand = format!("Charm{n}");
                    if !has_gear_slot(&live.equipped_gear, &cand) {
                        chosen = Some(cand);
                        break;
                    }
                }
                chosen.unwrap_or_else(|| {
                    if is_sweep {
                        let idx = rt.sweep_charm_cursor.fetch_add(1, Ordering::Relaxed) % charm_cap;
                        format!("Charm{}", idx + 1)
                    } else {
                        "Charm1".to_string()
                    }
                })
            }
            "Arms" => {
                if !has_gear_slot(&live.equipped_gear, "Arm1") {
                    "Arm1".to_string()
                } else if !has_gear_slot(&live.equipped_gear, "Arm2") {
                    "Arm2".to_string()
                } else {
                    "Arm1".to_string()
                }
            }
            "Legs" => {
                if !has_gear_slot(&live.equipped_gear, "Leg1") {
                    "Leg1".to_string()
                } else if !has_gear_slot(&live.equipped_gear, "Leg2") {
                    "Leg2".to_string()
                } else {
                    "Leg1".to_string()
                }
            }
            "Coins" => {
                if !has_gear_slot(&live.equipped_gear, "Prospero's Coin 1") {
                    "Prospero's Coin 1".to_string()
                } else if !has_gear_slot(&live.equipped_gear, "Prospero's Coin 2") {
                    "Prospero's Coin 2".to_string()
                } else {
                    "Prospero's Coin 1".to_string()
                }
            }
            "Jewels" => {
                let mut chosen: Option<String> = None;
                for n in 1..=4 {
                    let cand = format!("Jewel{n}");
                    if !has_gear_slot(&live.equipped_gear, &cand) {
                        chosen = Some(cand);
                        break;
                    }
                }
                chosen.unwrap_or_else(|| {
                    if is_sweep {
                        let idx = rt.sweep_jewel_cursor.fetch_add(1, Ordering::Relaxed) % 4;
                        format!("Jewel{}", idx + 1)
                    } else {
                        "Jewel1".to_string()
                    }
                })
            }
            other => other.to_string(),
        }
    } else {
        return Err("Missing both `raw` item text and `slot` name".to_string());
    };

    // Capture `prev_raw` & purge duplicate alias keys so live_sync never reads stale keys!
    let aliases = slot_aliases_for_canonical(&target_slot);
    let matching_keys: Vec<String> = live
        .equipped_gear
        .keys()
        .filter(|k| {
            let kl = k.trim().to_ascii_lowercase();
            kl == target_slot.to_ascii_lowercase() || aliases.iter().any(|a| a == &kl)
        })
        .cloned()
        .collect();

    let mut prev_raw = String::new();
    for mk in matching_keys {
        if let Some(old_val) = live.equipped_gear.remove(&mk) {
            if prev_raw.is_empty() {
                if let Some(r) = old_val.get("raw").and_then(|v| v.as_str()) {
                    prev_raw = r.to_string();
                }
            }
        }
    }
    if prev_raw.is_empty() && target_slot == "Weapon" {
        if let Some(r) = live
            .equipped_xbow
            .as_ref()
            .and_then(|v| v.get("raw").and_then(|x| x.as_str()))
        {
            prev_raw = r.to_string();
        }
    }

    let (item_name, cleared) = if let Some(cleaned) = cleaned_opt {
        let meta = parse_item_header_meta(&cleaned);
        let entry = json!({
            "slot": target_slot,
            "raw": cleaned,
            "name": meta.name,
            "base": meta.base,
            "rarity": meta.rarity,
            "itemClass": meta.item_class,
            "itemLevel": meta.item_level,
            "equippedAt": Utc::now().to_rfc3339(),
        });
        if target_slot == "Weapon" {
            let ic_lo = meta.item_class.to_ascii_lowercase();
            if ic_lo.contains("crossbow") {
                live.equipped_xbow = Some(entry.clone());
            } else {
                live.equipped_xbow = None;
            }
            // P2-3 + Pass-3: When equipping a 2H weapon into Weapon 1, preserve valid PoE 2 offhand pairings:
            // Bow + Quiver always, plus keystone-unlocked offhands when `!weapon_2_locked`
            // (Staves + Focus, Talismans + Sceptre, Bows + Wand, 2H Martial + Shield/Buckler/Focus/Sceptre/1H/2H).
            let (is_2h, is_bow, is_staff, is_talisman, is_2h_martial) =
                classify_2h_weapon_item_class(&ic_lo);
            if is_2h {
                let sheet_ref = rt.pob_engine.cached_sheet();
                let sheet_opt = sheet_ref.as_ref().or(live.pob_calc.as_ref());
                let weapon_2_unlocked = sheet_opt.map(|s| !s.weapon_2_locked).unwrap_or(false);
                let keep_offhand = if let Some((off_ic, off_base, off_raw)) =
                    equipped_offhand_info(&live.equipped_gear)
                {
                    let off_is_quiver = off_ic.contains("quiver")
                        || off_base.contains("quiver")
                        || off_raw.contains("item class: quivers");
                    let off_is_focus = off_ic.contains("foci")
                        || off_ic.contains("focus")
                        || off_raw.contains("item class: foci");
                    let off_is_sceptre = off_ic.contains("sceptre")
                        || off_raw.contains("item class: sceptres");
                    let off_is_wand =
                        off_ic.contains("wand") || off_raw.contains("item class: wands");
                    let off_is_shield_or_buckler = off_ic.contains("shield")
                        || off_ic.contains("buckler")
                        || off_ic.contains("targe")
                        || off_raw.contains("item class: crest shields")
                        || off_raw.contains("item class: tower shields")
                        || off_raw.contains("item class: targes")
                        || off_raw.contains("item class: bucklers")
                        || off_raw.contains("item class: shields");
                    let off_is_1h_weapon = off_ic.starts_with("one hand ")
                        || off_ic.contains("dagger")
                        || off_ic.contains("claw")
                        || off_ic.contains("flail")
                        || off_is_wand
                        || off_raw.contains("item class: one hand ")
                        || off_raw.contains("item class: daggers")
                        || off_raw.contains("item class: claws")
                        || off_raw.contains("item class: flails");
                    let off_is_2h_martial = off_ic.starts_with("two hand ")
                        || off_raw.contains("item class: two hand ");

                    if is_bow {
                        off_is_quiver || (weapon_2_unlocked && off_is_wand)
                    } else if weapon_2_unlocked {
                        if is_staff {
                            off_is_focus
                        } else if is_talisman {
                            off_is_sceptre
                        } else if is_2h_martial {
                            !off_is_quiver
                                && (off_is_shield_or_buckler
                                    || off_is_focus
                                    || off_is_sceptre
                                    || off_is_1h_weapon
                                    || off_is_2h_martial)
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                } else {
                    false
                };
                if !keep_offhand {
                    let w2_aliases = slot_aliases_for_canonical("Weapon2");
                    let w2_keys: Vec<String> = live
                        .equipped_gear
                        .keys()
                        .filter(|k| {
                            let kl = k.trim().to_ascii_lowercase();
                            kl == "weapon2" || w2_aliases.iter().any(|a| a == &kl)
                        })
                        .cloned()
                        .collect();
                    for k in w2_keys {
                        live.equipped_gear.remove(&k);
                    }
                }
            }
        }
        live.equipped_gear.insert(target_slot.clone(), entry);
        (meta.name, false)
    } else {
        // Undo to previously empty slot (or explicit clear)
        if target_slot == "Weapon" {
            live.equipped_xbow = None;
        }
        let _ = undo;
        (String::new(), true)
    };

    let state_rev = rt.bump_state_rev();
    drop(live);
    Ok(EquipGearOutcome {
        slot: target_slot,
        prev_raw,
        state_rev,
        item_name,
        cleared,
    })
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct GearEquipBody {
    #[serde(default)]
    raw: Option<String>,
    #[serde(default)]
    slot: Option<String>,
    #[serde(default)]
    undo: bool,
}

async fn api_gear_equip(
    State(rt): State<SharedRuntime>,
    Json(body): Json<GearEquipBody>,
) -> Json<Value> {
    let outcome = match equip_gear_sync(
        &rt,
        body.raw.as_deref(),
        body.slot.as_deref(),
        body.undo,
        false,
    ) {
        Ok(o) => o,
        Err(e) => return Json(json!({ "ok": false, "error": e })),
    };

    rt.save_live_state(true);

    if rt.pob_engine.status().ready {
        let rt_bg = rt.clone();
        let _ = tokio::task::spawn_blocking(move || sync_live_to_pob(&rt_bg, false)).await;
    }

    Json(json!({
        "ok": true,
        "slot": outcome.slot,
        "prevRaw": outcome.prev_raw,
        "stateRev": outcome.state_rev,
        "itemName": outcome.item_name,
        "cleared": outcome.cleared
    }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct GemAdviceQuery {
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    tier: Option<u32>,
    #[serde(default)]
    level: Option<u32>,
    #[serde(default)]
    profile: Option<String>,
}

async fn api_gem_advice(
    State(rt): State<SharedRuntime>,
    Query(q): Query<GemAdviceQuery>,
) -> Json<Value> {
    let profile = q
        .profile
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("auto"))
        .map(String::from)
        .unwrap_or_else(|| rt.resolve_active_profile());

    let live_lvl = rt
        .live
        .read()
        .ok()
        .map(|l| l.character.level.max(1) as u32)
        .unwrap_or(1);
    let level = q.level.filter(|&l| l > 0).unwrap_or(live_lvl);
    let tier = q.tier.unwrap_or(0);
    let kind = match q
        .kind
        .as_deref()
        .unwrap_or("skill")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "spirit" => "spirit",
        "support" => "support",
        _ => "skill",
    };

    let sheet_opt = rt
        .pob_engine
        .cached_sheet()
        .or_else(|| rt.live.read().ok().and_then(|l| l.pob_calc.clone()));

    let (spirit_total, spirit_free) = sheet_opt
        .as_ref()
        .map(|s| {
            let m = &s.metrics;
            (Some(m.spirit), Some(m.spirit_unreserved_strict.min(m.spirit_unreserved)))
        })
        .unwrap_or((None, None));

    let is_freeform = profile.eq_ignore_ascii_case("freeform");
    let is_imported = profile.eq_ignore_ascii_case("imported");
    let is_arc = profile.eq_ignore_ascii_case("arc_v2_merc");

    let active_guide_opt = if is_freeform {
        None
    } else if is_imported {
        rt.active_guide_clone()
            .filter(|g| g.id != BUNDLED_ARC_GUIDE_ID)
    } else if let Some(g) = rt.active_guide_clone() {
        Some(g)
    } else if is_arc {
        let gdir = crate::paths::guides_dir(&rt.paths);
        GuideRegistry::load_by_id(BUNDLED_ARC_GUIDE_ID, &gdir)
    } else {
        None
    };

    let build_universal_advice = || -> (String, String, String, String, String) {
        let active_names: Vec<String> = sheet_opt
            .as_ref()
            .map(|s| {
                s.skills
                    .iter()
                    .filter(|g| g.enabled)
                    .filter_map(|g| {
                        let nm = if !g.label.is_empty() {
                            g.label.clone()
                        } else {
                            g.gems.first().map(|gm| gm.name.clone()).unwrap_or_default()
                        };
                        (!nm.is_empty()).then_some(nm)
                    })
                    .take(3)
                    .collect()
            })
            .unwrap_or_default();
        let sk_prefix = if active_names.is_empty() {
            String::new()
        } else {
            format!("Active PoB2 Skills: {} — ", active_names.join(" · "))
        };
        let sk = format!(
            "{}upgrade your primary clearing/bossing Skill Gem level first (+1 gem level is a major base scaling jump in PoE 2 1.0); verify attribute & Mana cost scaling before cutting higher tiers.",
            sk_prefix
        );
        let sp = "Check unreserved Spirit before cutting or enabling a new persistent buff — remember support multipliers (e.g. 1.10x-1.20x) and flat supports (Clarity/Vitality/Cannibalism) also reserve Spirit!".to_string();
        let sup = "Watch Support Gem Cost Multipliers (110%-140% Mana/Spirit) and skill-tag compatibility — slot Efficiency I/II (-30%/-40% Cost) if sustained Mana burn exceeds Regen + Leech.".to_string();
        let bt = "Cap Elemental Resistances for your Act/Map penalty, apply your primary Exposure/Mark/Curse before boss burst windows, and check sustained Mana net/s in PoB2 Calc.".to_string();
        let base_warn = if kind == "spirit" {
            "Spirit Cap Check: Verify unreserved Spirit headroom before enabling another persistent aura or Spirit-taxing support.".to_string()
        } else {
            String::new()
        };
        (sk, sp, sup, bt, base_warn)
    };

    let mut guide_id_used: Option<String> = None;
    let mut guide_name_used: Option<String> = None;

    let (skill, spirit, support, boss_tip, mut warning) = if let Some(guide) = active_guide_opt {
        let lvl_i32 = level as i32;
        let (fb_sk, fb_sp, fb_sup, fb_bt, fb_warn) = build_universal_advice();
        let g_sk = guide.gem_advice_for("skill", lvl_i32);
        let g_sp = guide.gem_advice_for("spirit", lvl_i32);
        let g_sup = guide.gem_advice_for("support", lvl_i32);
        let g_bt = guide.gem_advice_for("bossTip", lvl_i32);
        let g_req = guide.gem_advice_for(kind, lvl_i32);

        guide_id_used = Some(guide.id.clone());
        guide_name_used = Some(guide.name.clone());

        let sk = g_sk
            .map(|r| r.text.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(fb_sk);
        let sp = g_sp
            .map(|r| r.text.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(fb_sp);
        let sup = g_sup
            .map(|r| r.text.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(fb_sup);
        let bt = g_bt
            .map(|r| r.text.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(fb_bt);
        let warn = g_req
            .map(|r| r.warning.clone())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                if kind == "spirit" {
                    g_sp.map(|r| r.warning.clone())
                        .filter(|s| !s.trim().is_empty())
                } else {
                    None
                }
            })
            .unwrap_or(fb_warn);

        (sk, sp, sup, bt, warn)
    } else {
        build_universal_advice()
    };

    // Live strict Spirit headroom warning overrides static tip whenever Spirit is overcapped or at 0 headroom!
    if let Some(sf) = spirit_free {
        let stot = spirit_total.unwrap_or(0);
        if sf < 0 {
            warning = format!(
                "SPIRIT OVERCAP ({}/{} Spirit free) — disable a persistent buff or Spirit-taxing support (flat Spirit or Spirit multiplier supports), or add +Spirit on gear!",
                sf, stot
            );
        } else if stot > 0 && (sf == 0 || (kind == "spirit" && sf < 30)) {
            warning = format!(
                "0-Headroom Spirit Warning ({}/{} Spirit free) — do NOT enable another persistent aura or Spirit multiplier supports until you gain +Spirit!",
                sf, stot
            );
        }
    }

    let advice = match kind {
        "spirit" => spirit.clone(),
        "support" => support.clone(),
        _ => skill.clone(),
    };

    Json(json!({
        "ok": true,
        "profile": profile,
        "guideId": guide_id_used,
        "guideName": guide_name_used,
        "level": level,
        "tier": tier,
        "kind": kind,
        "spiritFree": spirit_free,
        "spiritTotal": spirit_total,
        "advice": advice,
        "warning": warning,
        "skill": skill,
        "spirit": spirit,
        "support": support,
        "bossTip": boss_tip
    }))
}

async fn api_sync_status(State(rt): State<SharedRuntime>) -> Json<Value> {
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
struct ProfilePostBody {
    #[serde(default)]
    active_profile: Option<String>,
}

async fn api_post_profile(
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

async fn api_clipboard_pob_dismiss(State(rt): State<SharedRuntime>) -> Json<Value> {
    if let Ok(mut cand) = rt.clipboard_pob_candidate.lock() {
        *cand = None;
    }
    Json(json!({ "ok": true, "dismissed": true }))
}

async fn api_import_character_json(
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

async fn api_oauth_status(State(rt): State<SharedRuntime>) -> Json<Value> {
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
struct OAuthConfigBody {
    #[serde(default)]
    client_id: Option<String>,
    #[serde(default)]
    redirect_port: Option<u16>,
}

async fn api_oauth_config(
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

async fn api_oauth_login(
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

async fn api_oauth_logout(State(rt): State<SharedRuntime>) -> Json<Value> {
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

async fn api_oauth_characters(State(rt): State<SharedRuntime>) -> Json<Value> {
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
struct OAuthImportBody {
    #[serde(default, alias = "name")]
    character_name: String,
}

async fn api_oauth_import(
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

async fn api_pob_watcher_get(State(rt): State<SharedRuntime>) -> Json<Value> {
    Json(build_pob_watcher_response(&rt).await)
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct PobWatcherPostBody {
    #[serde(default)]
    enabled: Option<bool>,
    #[serde(default)]
    custom_path: Option<String>,
}

async fn api_pob_watcher_post(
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
struct PobImportFileBody {
    #[serde(default)]
    path: String,
}

async fn api_pob_import_file(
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

/// One-shot official GGG Trade 2 active PoE 2 challenge league fetcher.
/// Returns the active softcore challenge league ID (e.g. `"Conquerors of Wraeclast"`) or `None` on failure.
pub async fn fetch_active_poe2_league(client: &reqwest::Client) -> Option<String> {
    let resp = client
        .get("https://www.pathofexile.com/api/trade2/data/leagues")
        .header("User-Agent", concat!("Omen-PoE2-Companion/", env!("CARGO_PKG_VERSION")))
        .header("Accept", "application/json")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    let arr = val.get("result").and_then(|v| v.as_array())?;
    for entry in arr {
        let realm = entry.get("realm").and_then(|v| v.as_str()).unwrap_or("poe2");
        if !realm.eq_ignore_ascii_case("poe2") {
            continue;
        }
        let id = entry.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
        if id.is_empty() {
            continue;
        }
        let lo = id.to_ascii_lowercase();
        if lo == "standard"
            || lo == "hardcore"
            || lo.starts_with("hc ")
            || lo.contains("hardcore")
            || lo.contains("ssf")
            || lo.contains("solo self-found")
        {
            continue;
        }
        return Some(id.to_string());
    }
    None
}

// =========================================================================
// OMEN v7.0 — AUTO-POB2 WAYSTONE DANGER & 50/250 STASH REGEX (/api/waystone/*)
// =========================================================================

fn want_catalog_json() -> Value {
    let items: Vec<Value> = waystone::WANT_MOD_CATALOG
        .iter()
        .map(|w| {
            json!({
                "id": w.id,
                "label": w.label,
                "token50": w.token_50,
                "token250": w.token_250
            })
        })
        .collect();
    Value::Array(items)
}

async fn api_waystone_profile_get(State(rt): State<SharedRuntime>) -> Json<Value> {
    let snap = rt.build_waystone_snapshot();
    let (profile, f10_slots) = rt
        .config
        .read()
        .map(|c| (c.waystone_profile.clone(), c.f10_regex_slots.clone()))
        .unwrap_or_default();
    let (class_name, weapon_type) = active_class_and_weapon(&rt);
    let summary = waystone::build_profile_summary(
        &snap,
        &profile,
        &class_name,
        weapon_type.as_deref(),
    );

    Json(json!({
        "ok": true,
        "profile": summary,
        "f10RegexSlots": f10_slots,
        "config": profile,
        "wantCatalog": want_catalog_json()
    }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct WaystoneProfilePostBody {
    #[serde(default)]
    preset: Option<String>,
    #[serde(default)]
    overrides: Option<HashMap<String, String>>,
    #[serde(default)]
    want_mods: Option<Vec<String>>,
    #[serde(default)]
    regex_budget: Option<u16>,
    #[serde(default)]
    f10_regex_slots: Option<Vec<F10RegexSlot>>,
    #[serde(default)]
    remove_index: Option<usize>,
    #[serde(default)]
    clear_all: Option<bool>,
}

async fn api_waystone_profile_post(
    State(rt): State<SharedRuntime>,
    Json(body): Json<WaystoneProfilePostBody>,
) -> Json<Value> {
    let (updated_profile, updated_slots) = {
        let mut cfg = rt.config.write().unwrap();

        if let Some(preset) = body.preset {
            let trimmed = preset.trim();
            if !trimmed.is_empty() {
                cfg.waystone_profile.preset = trimmed.to_string();
            }
        }

        if let Some(overrides) = body.overrides {
            let mut clean_map = HashMap::new();
            for (k, v) in overrides {
                let key = k.trim().to_string();
                if key.is_empty() {
                    continue;
                }
                if let Some(tier) = DangerTier::parse_override(&v) {
                    let norm_val = match tier {
                        DangerTier::Brick => "brick",
                        DangerTier::Dangerous => "warn",
                        DangerTier::Caution => "caution",
                        DangerTier::Safe => "safe",
                    };
                    clean_map.insert(key, norm_val.to_string());
                }
            }
            cfg.waystone_profile.overrides = clean_map;
        }

        if let Some(want_mods) = body.want_mods {
            let mut seen = std::collections::HashSet::new();
            let mut clean_wants = Vec::new();
            for w in want_mods {
                let trimmed = w.trim().to_string();
                if !trimmed.is_empty() && seen.insert(trimmed.to_ascii_lowercase()) {
                    clean_wants.push(trimmed);
                    if clean_wants.len() >= 24 {
                        break;
                    }
                }
            }
            cfg.waystone_profile.want_mods = clean_wants;
        }

        if let Some(budget) = body.regex_budget {
            cfg.waystone_profile.regex_budget = if budget == 0 {
                50
            } else if budget >= 250 {
                250
            } else {
                budget.max(20)
            };
        }

        if let Some(slots) = body.f10_regex_slots {
            let mut clean_slots = Vec::new();
            for s in slots.into_iter().take(6) {
                let txt = s.text.trim().to_string();
                if txt.is_empty() {
                    continue;
                }
                clean_slots.push(F10RegexSlot {
                    name: s.name.trim().chars().take(48).collect(),
                    mode: s.mode.trim().chars().take(24).collect(),
                    text: txt.chars().take(250).collect(),
                });
            }
            cfg.f10_regex_slots = clean_slots;
        }
        if body.clear_all == Some(true) {
            cfg.f10_regex_slots.clear();
        } else if let Some(idx) = body.remove_index {
            if idx < cfg.f10_regex_slots.len() {
                cfg.f10_regex_slots.remove(idx);
            }
        }

        (cfg.waystone_profile.clone(), cfg.f10_regex_slots.clone())
    };

    rt.save_config();
    rt.bump_state_rev();

    let snap = rt.build_waystone_snapshot();
    let (class_name, weapon_type) = active_class_and_weapon(&rt);
    let summary = waystone::build_profile_summary(
        &snap,
        &updated_profile,
        &class_name,
        weapon_type.as_deref(),
    );

    Json(json!({
        "ok": true,
        "profile": summary,
        "f10RegexSlots": updated_slots,
        "config": updated_profile,
        "wantCatalog": want_catalog_json()
    }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct WaystoneF10PinBody {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    remove_index: Option<usize>,
    #[serde(default)]
    clear_all: Option<bool>,
    #[serde(default)]
    f10_regex_slots: Option<Vec<F10RegexSlot>>,
}

async fn api_waystone_f10_pin(
    State(rt): State<SharedRuntime>,
    Json(body): Json<WaystoneF10PinBody>,
) -> Json<Value> {
    let res: Result<Vec<F10RegexSlot>, (String, Vec<F10RegexSlot>)> = (|| {
        let mut cfg = rt.config.write().unwrap();

        if body.clear_all == Some(true) {
            cfg.f10_regex_slots.clear();
            return Ok(cfg.f10_regex_slots.clone());
        }

        if let Some(idx) = body.remove_index {
            if idx >= cfg.f10_regex_slots.len() {
                return Err((
                    format!("F10 regex slot index {} out of range", idx),
                    cfg.f10_regex_slots.clone(),
                ));
            }
            cfg.f10_regex_slots.remove(idx);
            return Ok(cfg.f10_regex_slots.clone());
        }

        if let Some(slots) = body.f10_regex_slots {
            let mut clean_slots = Vec::new();
            for s in slots.into_iter().take(6) {
                let txt = s.text.trim().to_string();
                if txt.is_empty() {
                    continue;
                }
                clean_slots.push(F10RegexSlot {
                    name: s.name.trim().chars().take(48).collect(),
                    mode: s.mode.trim().chars().take(24).collect(),
                    text: txt.chars().take(250).collect(),
                });
            }
            cfg.f10_regex_slots = clean_slots;
            return Ok(cfg.f10_regex_slots.clone());
        }

        if let Some(txt) = body.text.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let clean_txt: String = txt.chars().take(250).collect();
            let clean_name: String = body
                .name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Pinned Regex")
                .chars()
                .take(48)
                .collect();
            let clean_mode: String = body
                .mode
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("waystones")
                .chars()
                .take(24)
                .collect();

            cfg.f10_regex_slots.retain(|s| s.text != clean_txt);
            if cfg.f10_regex_slots.len() >= 6 {
                cfg.f10_regex_slots.remove(0);
            }
            cfg.f10_regex_slots.push(F10RegexSlot {
                name: clean_name,
                mode: clean_mode,
                text: clean_txt,
            });
            return Ok(cfg.f10_regex_slots.clone());
        }

        Err((
            "Provide text, f10RegexSlots, removeIndex, or clearAll=true".to_string(),
            cfg.f10_regex_slots.clone(),
        ))
    })();

    match res {
        Ok(updated_slots) => {
            rt.save_config();
            rt.bump_state_rev();
            Json(json!({
                "ok": true,
                "f10RegexSlots": updated_slots
            }))
        }
        Err((err, slots)) => Json(json!({
            "ok": false,
            "error": err,
            "f10RegexSlots": slots
        })),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WaystoneEvaluateBody {
    #[serde(alias = "raw")]
    raw_text: String,
    #[serde(default)]
    log_inspect: Option<bool>,
}

async fn api_waystone_evaluate(
    State(rt): State<SharedRuntime>,
    Json(body): Json<WaystoneEvaluateBody>,
) -> Json<Value> {
    let cleaned_raw = strip_unusable_warning(&body.raw_text);
    if cleaned_raw.trim().is_empty() {
        return Json(json!({ "ok": false, "error": "Empty item text" }));
    }

    let snap = rt.build_waystone_snapshot();
    let (profile, default_map_cost_ex) = rt
        .config
        .read()
        .map(|c| (c.waystone_profile.clone(), c.default_map_cost_ex))
        .unwrap_or_else(|_| (WaystoneProfileConfig::default(), 2.0));

    let eval = waystone::evaluate_waystone_or_tablet(&cleaned_raw, &snap, &profile);

    if eval.item_kind == "waystone"
        && !eval.verdict.eq_ignore_ascii_case("BRICK")
        && body.log_inspect.unwrap_or(true)
    {
        let tier = if eval.tier > 0 { eval.tier } else { 1 };
        let cost_ex = rt
            .price_cache
            .read()
            .ok()
            .and_then(|cache| {
                lookup_currency_ex_sync(&cache, &eval.base_type)
                    .or_else(|| {
                        lookup_currency_ex_sync(&cache, &format!("Waystone (Tier {})", tier))
                    })
                    .or_else(|| lookup_currency_ex_sync(&cache, &eval.name))
            })
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or_else(|| {
                if default_map_cost_ex.is_finite() && default_map_cost_ex >= 0.0 {
                    default_map_cost_ex
                } else {
                    0.0
                }
            });

        let ws_name = if !eval.name.trim().is_empty() {
            eval.name.clone()
        } else {
            format!("Waystone (Tier {})", tier)
        };
        let mods_summary = format!(
            "T{} · {} · +{}% Drop · +{}% Pack · {}B/{}W",
            tier,
            eval.verdict,
            eval.waystone_drop_pct,
            eval.pack_size_pct,
            eval.brick_mods.len(),
            eval.warn_mods.len()
        );

        if let Ok(mut ledger) = rt.session_ledger.write() {
            ledger.record_waystone_inspect(
                ws_name,
                tier,
                cost_ex,
                mods_summary,
                AppRuntime::now_ms(),
            );
        }
        rt.save_session_ledger();
    }

    let mut val = serde_json::to_value(&eval).unwrap_or_else(|_| json!({}));
    if let Some(obj) = val.as_object_mut() {
        obj.insert("ok".to_string(), json!(true));
    }
    Json(val)
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct WaystoneRegexBody {
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    budget: Option<u16>,
    #[serde(default)]
    preset: Option<String>,
    #[serde(default)]
    overrides: Option<HashMap<String, String>>,
    #[serde(default)]
    want_mods: Option<Vec<String>>,
}

async fn api_waystone_regex(
    State(rt): State<SharedRuntime>,
    Json(body): Json<WaystoneRegexBody>,
) -> Json<Value> {
    let mut ephemeral = rt
        .config
        .read()
        .map(|c| c.waystone_profile.clone())
        .unwrap_or_default();

    if let Some(preset) = body.preset {
        let trimmed = preset.trim();
        if !trimmed.is_empty() {
            ephemeral.preset = trimmed.to_string();
        }
    }
    if let Some(overrides) = body.overrides {
        let mut clean = HashMap::new();
        for (k, v) in overrides {
            let key = k.trim().to_string();
            if !key.is_empty() && DangerTier::parse_override(&v).is_some() {
                clean.insert(key, v);
            }
        }
        ephemeral.overrides = clean;
    }
    if let Some(want_mods) = body.want_mods {
        ephemeral.want_mods = want_mods
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .take(24)
            .collect();
    }
    let budget = body
        .budget
        .filter(|&b| b > 0)
        .unwrap_or_else(|| ephemeral.normalized_budget());
    ephemeral.regex_budget = budget;

    let snap = rt.build_waystone_snapshot();
    let (class_name, weapon_type) = active_class_and_weapon(&rt);
    let mode = body.mode.as_deref().unwrap_or("waystones");
    let compiled = waystone::compile_stash_regex(
        mode,
        &ephemeral,
        &snap,
        &class_name,
        weapon_type.as_deref(),
        budget,
    );

    let mut val = serde_json::to_value(&compiled).unwrap_or_else(|_| json!({}));
    if let Some(obj) = val.as_object_mut() {
        obj.insert("ok".to_string(), json!(true));
        obj.insert("regex".to_string(), json!(compiled));
    }
    Json(val)
}

// =========================================================================
// OMEN v7.0 — ZERO-SCRAPE MAP-RUN PROFIT & ROI TRACKER (/api/roi/*)
// =========================================================================

fn infer_drop_category(item_name: &str, explicit_cat: Option<&str>) -> String {
    if let Some(c) = explicit_cat.map(str::trim).filter(|s| !s.is_empty()) {
        return c.to_ascii_lowercase();
    }
    let lo = item_name.trim().to_ascii_lowercase();
    if lo.contains("soul core") {
        "soul_core".to_string()
    } else if lo.contains("rune") || lo.contains("idol") {
        "rune".to_string()
    } else if lo.contains("omen") {
        "omen".to_string()
    } else if lo.contains("essence") {
        "essence".to_string()
    } else if lo.contains("distilled") || lo.contains("liquid") {
        "emotion".to_string()
    } else if lo.contains("fragment")
        || lo.contains("splinter")
        || lo.contains("simulacrum")
        || lo.contains("breachstone")
        || lo.contains("logbook")
        || lo.contains("tablet")
        || lo.contains("waystone")
    {
        "fragment".to_string()
    } else if lo.contains("orb") || lo.contains("mirror") || lo.contains("shard") {
        "currency".to_string()
    } else {
        "other".to_string()
    }
}

fn current_divine_price_sync(rt: &AppRuntime) -> f64 {
    rt.price_cache
        .read()
        .ok()
        .map(|c| c.divine_price)
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(300.0)
}

fn resolve_drop_unit_ex(
    rt: &AppRuntime,
    item_name: &str,
    qty: u32,
    unit_ex_opt: Option<f64>,
    total_ex_opt: Option<f64>,
) -> f64 {
    // When qty > 1 and caller supplied a positive total_ex (e.g. 300 splinters = 1.20 Ex),
    // derive exact unrounded unit_ex = total_ex / qty so fractional-Exalt stacks never drift.
    if qty > 1 {
        if let Some(t) = total_ex_opt {
            if t.is_finite() && t > 0.0 {
                let derived = t / (qty as f64);
                if derived.is_finite() && derived > 0.0 {
                    return derived;
                }
            }
        }
    }
    if let Some(u) = unit_ex_opt {
        if u.is_finite() && u > 0.0 {
            return u;
        }
    }
    if let Some(t) = total_ex_opt {
        if t.is_finite() && t > 0.0 {
            let derived = t / (qty.max(1) as f64);
            if derived.is_finite() && derived >= 0.0 {
                return derived;
            }
        }
    }
    if let Ok(cache) = rt.price_cache.read() {
        if let Some(px) = lookup_currency_ex_sync(&cache, item_name) {
            if px.is_finite() && px >= 0.0 {
                return px;
            }
        }
        if item_name.eq_ignore_ascii_case("exalted orb") {
            return 1.0;
        }
        if item_name.eq_ignore_ascii_case("divine orb") {
            return if cache.divine_price.is_finite() && cache.divine_price > 0.0 {
                cache.divine_price
            } else {
                300.0
            };
        }
    }
    0.0
}

async fn api_roi_session(State(rt): State<SharedRuntime>) -> Json<Value> {
    let divine_price = current_divine_price_sync(&rt);
    let default_map_cost_ex = rt
        .config
        .read()
        .map(|c| c.default_map_cost_ex)
        .unwrap_or(2.0);
    let summary = rt
        .session_ledger
        .read()
        .map(|l| l.compute_summary(divine_price, AppRuntime::now_ms()))
        .unwrap_or_else(|_| {
            crate::roi_tracker::SessionLedger::default()
                .compute_summary(divine_price, AppRuntime::now_ms())
        });

    let mut val = serde_json::to_value(&summary).unwrap_or_else(|_| json!({}));
    if let Some(obj) = val.as_object_mut() {
        obj.insert("ok".to_string(), json!(true));
        obj.insert("defaultMapCostEx".to_string(), json!(default_map_cost_ex));
    }
    Json(val)
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RoiLogDropBody {
    #[serde(default)]
    item_name: String,
    #[serde(default)]
    qty: Option<u32>,
    #[serde(default)]
    unit_ex: Option<f64>,
    #[serde(default)]
    total_ex: Option<f64>,
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    source: Option<String>,
}

async fn api_roi_log_drop(
    State(rt): State<SharedRuntime>,
    Json(body): Json<RoiLogDropBody>,
) -> Json<Value> {
    let item_name = body.item_name.trim().to_string();
    if item_name.is_empty() {
        return Json(json!({ "ok": false, "error": "Missing itemName" }));
    }
    let qty = body.qty.unwrap_or(1).max(1);
    let unit_ex = resolve_drop_unit_ex(&rt, &item_name, qty, body.unit_ex, body.total_ex);
    let category = infer_drop_category(&item_name, body.category.as_deref());
    let source = body
        .source
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("manual")
        .to_string();

    let divine_price = current_divine_price_sync(&rt);
    let now_ms = AppRuntime::now_ms();
    let (drop_rec, summary) = {
        let mut ledger = rt.session_ledger.write().unwrap();
        let rec = ledger.log_drop(item_name, qty, unit_ex, category, source, now_ms);
        let sum = ledger.compute_summary(divine_price, now_ms);
        (rec, sum)
    };
    rt.save_session_ledger();

    Json(json!({
        "ok": true,
        "drop": drop_rec,
        "summary": summary
    }))
}

async fn api_roi_delete_drop(
    State(rt): State<SharedRuntime>,
    Path(id): Path<u64>,
) -> Json<Value> {
    let divine_price = current_divine_price_sync(&rt);
    let now_ms = AppRuntime::now_ms();
    let (removed, summary) = {
        let mut ledger = rt.session_ledger.write().unwrap();
        let rem = ledger.delete_drop(id);
        let sum = ledger.compute_summary(divine_price, now_ms);
        (rem, sum)
    };
    if removed {
        rt.save_session_ledger();
    }

    Json(json!({
        "ok": true,
        "removed": removed,
        "summary": summary
    }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RoiMapCostBody {
    #[serde(default)]
    run_id: Option<u64>,
    #[serde(default)]
    cost_ex: f64,
    #[serde(default)]
    set_default: bool,
}

async fn api_roi_map_cost(
    State(rt): State<SharedRuntime>,
    Json(body): Json<RoiMapCostBody>,
) -> Json<Value> {
    if !body.cost_ex.is_finite() || body.cost_ex < 0.0 {
        return Json(json!({ "ok": false, "error": "costEx must be a finite number >= 0" }));
    }
    let clean_cost = (body.cost_ex * 100.0).round() / 100.0;

    if body.set_default {
        if let Ok(mut cfg) = rt.config.write() {
            cfg.default_map_cost_ex = clean_cost;
        }
        rt.save_config();
    }

    let divine_price = current_divine_price_sync(&rt);
    let now_ms = AppRuntime::now_ms();
    let (updated, summary) = {
        let mut ledger = rt.session_ledger.write().unwrap();
        let upd = ledger.set_run_cost(body.run_id, clean_cost);
        let sum = ledger.compute_summary(divine_price, now_ms);
        (upd, sum)
    };
    if updated {
        rt.save_session_ledger();
    }

    let default_map_cost_ex = rt
        .config
        .read()
        .map(|c| c.default_map_cost_ex)
        .unwrap_or(clean_cost);

    Json(json!({
        "ok": true,
        "updated": updated,
        "defaultMapCostEx": default_map_cost_ex,
        "summary": summary
    }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RoiDumpStageBody {
    #[serde(default)]
    action: String,
    #[serde(default)]
    key: Option<String>,
    #[serde(default)]
    item_name: Option<String>,
    #[serde(default)]
    qty: Option<u32>,
    #[serde(default)]
    unit_ex: Option<f64>,
    #[serde(default)]
    category: Option<String>,
}

async fn api_roi_dump_stage(
    State(rt): State<SharedRuntime>,
    Json(body): Json<RoiDumpStageBody>,
) -> Json<Value> {
    let action = body.action.trim().to_ascii_lowercase();
    let divine_price = current_divine_price_sync(&rt);
    let now_ms = AppRuntime::now_ms();

    match action.as_str() {
        "add" => {
            let item_name = body
                .item_name
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .to_string();
            if item_name.is_empty() {
                return Json(json!({ "ok": false, "error": "Missing itemName for dump-stage add" }));
            }
            let qty = body.qty.unwrap_or(1).max(1);
            let unit_ex = resolve_drop_unit_ex(&rt, &item_name, qty, body.unit_ex, None);
            let category = infer_drop_category(&item_name, body.category.as_deref());
            let key = body
                .key
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .unwrap_or_else(|| format!("{}|{}|{}", item_name.to_ascii_lowercase(), qty, now_ms));

            let (added, summary) = {
                let mut ledger = rt.session_ledger.write().unwrap();
                let a = ledger.stage_dump_item(key, item_name, qty, unit_ex, category, now_ms);
                let sum = ledger.compute_summary(divine_price, now_ms);
                (a, sum)
            };
            if added {
                rt.save_session_ledger();
            }
            Json(json!({
                "ok": true,
                "action": "add",
                "added": added,
                "summary": summary
            }))
        }
        "commit" => {
            let (committed, summary) = {
                let mut ledger = rt.session_ledger.write().unwrap();
                let c = ledger.commit_dump_stage(now_ms);
                let sum = ledger.compute_summary(divine_price, now_ms);
                (c, sum)
            };
            rt.save_session_ledger();
            Json(json!({
                "ok": true,
                "action": "commit",
                "committedCount": committed.len(),
                "committed": committed,
                "summary": summary
            }))
        }
        "clear" => {
            let summary = {
                let mut ledger = rt.session_ledger.write().unwrap();
                ledger.clear_dump_stage();
                ledger.compute_summary(divine_price, now_ms)
            };
            rt.save_session_ledger();
            Json(json!({
                "ok": true,
                "action": "clear",
                "summary": summary
            }))
        }
        _ => Json(json!({
            "ok": false,
            "error": "Unsupported dump-stage action (expected 'add', 'commit', or 'clear')"
        })),
    }
}

async fn api_roi_reset_session(State(rt): State<SharedRuntime>) -> Json<Value> {
    let divine_price = current_divine_price_sync(&rt);
    let summary = {
        let mut ledger = rt.session_ledger.write().unwrap();
        ledger.reset_session();
        ledger.compute_summary(divine_price, AppRuntime::now_ms())
    };
    rt.save_session_ledger();

    Json(json!({
        "ok": true,
        "summary": summary
    }))
}

// =========================================================================
// OMEN v7.0 — PORTABLE COMMUNITY GUIDE PACKS (/api/guides/*)
// =========================================================================

async fn api_guides_list(State(rt): State<SharedRuntime>) -> Json<Value> {
    let guides_dir = crate::paths::guides_dir(&rt.paths);
    let guides = GuideRegistry::load_all(&guides_dir);
    let active_guide_id = rt.config.read().ok().and_then(|c| c.active_guide_id.clone());
    Json(json!({
        "ok": true,
        "activeGuideId": active_guide_id,
        "guides": guides
    }))
}

fn guide_target_skills_and_bundle(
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

async fn api_guides_active(State(rt): State<SharedRuntime>) -> Json<Value> {
    let active_guide_id = rt.config.read().ok().and_then(|c| c.active_guide_id.clone());
    let guide = rt.active_guide_clone();
    let (target_skills, target_bundle) = guide_target_skills_and_bundle(guide.as_ref());
    Json(json!({
        "ok": true,
        "activeGuideId": active_guide_id,
        "guide": guide,
        "targetSkills": target_skills,
        "targetBundle": target_bundle
    }))
}

async fn api_guides_import(
    State(rt): State<SharedRuntime>,
    Json(body): Json<Value>,
) -> Json<Value> {
    let (raw_bytes, select) = if let Some(raw_str) = body.get("json").and_then(|v| v.as_str()) {
        (
            raw_str.as_bytes().to_vec(),
            body.get("select").and_then(|v| v.as_bool()).unwrap_or(false),
        )
    } else if let Some(g_obj) = body.get("guide").filter(|v| v.is_object()) {
        (
            serde_json::to_vec(g_obj).unwrap_or_default(),
            body.get("select").and_then(|v| v.as_bool()).unwrap_or(false),
        )
    } else if body.is_object() {
        (serde_json::to_vec(&body).unwrap_or_default(), false)
    } else {
        return Json(json!({ "ok": false, "error": "Expected guide JSON payload" }));
    };

    let guides_dir = crate::paths::guides_dir(&rt.paths);
    let guide = match GuideRegistry::import_guide_json(&raw_bytes, &guides_dir) {
        Ok(g) => g,
        Err(err) => return Json(json!({ "ok": false, "error": err })),
    };

    if select {
        let new_profile = if guide.id == BUNDLED_ARC_GUIDE_ID {
            "arc_v2_merc".to_string()
        } else {
            format!("guide:{}", guide.id)
        };
        if let Ok(mut cfg) = rt.config.write() {
            cfg.active_guide_id = Some(guide.id.clone());
            cfg.active_profile = Some(new_profile.clone());
        }
        rt.save_config();
        rt.reload_active_guide();
        if let Ok(mut tc) = rt.tree_atlas_cache.write() {
            *tc = None;
        }
        let rev = rt.bump_state_rev();
        if rt.pob_engine.status().ready {
            let rt_bg = rt.clone();
            let _ = tokio::task::spawn_blocking(move || sync_live_to_pob(&rt_bg, true)).await;
        }
        let (target_skills, target_bundle) = guide_target_skills_and_bundle(Some(&guide));
        return Json(json!({
            "ok": true,
            "selected": true,
            "activeGuideId": guide.id,
            "activeProfile": new_profile,
            "guide": guide,
            "targetSkills": target_skills,
            "targetBundle": target_bundle,
            "stateRev": rev
        }));
    }

    Json(json!({
        "ok": true,
        "selected": false,
        "guide": guide
    }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct GuideSelectBody {
    #[serde(default)]
    id: Option<String>,
}

async fn api_guides_select(
    State(rt): State<SharedRuntime>,
    Json(body): Json<GuideSelectBody>,
) -> Json<Value> {
    let cleaned_id = body
        .id
        .as_deref()
        .map(str::trim)
        .filter(|s| {
            !s.is_empty()
                && !s.eq_ignore_ascii_case("none")
                && !s.eq_ignore_ascii_case("freeform")
        })
        .map(String::from);

    if let Some(ref gid) = cleaned_id {
        let guides_dir = crate::paths::guides_dir(&rt.paths);
        if GuideRegistry::load_by_id(gid, &guides_dir).is_none() {
            return Json(json!({
                "ok": false,
                "error": format!("Guide pack '{}' not found", gid)
            }));
        }
    }

    let new_profile = match cleaned_id.as_deref() {
        Some(id) if id == BUNDLED_ARC_GUIDE_ID => "arc_v2_merc".to_string(),
        Some(other) => format!("guide:{}", other),
        None => "freeform".to_string(),
    };

    if let Ok(mut cfg) = rt.config.write() {
        cfg.active_guide_id = cleaned_id.clone();
        cfg.active_profile = Some(new_profile.clone());
    }
    rt.save_config();
    rt.reload_active_guide();
    if let Ok(mut tc) = rt.tree_atlas_cache.write() {
        *tc = None;
    }
    let rev = rt.bump_state_rev();

    if rt.pob_engine.status().ready {
        let rt_bg = rt.clone();
        let _ = tokio::task::spawn_blocking(move || sync_live_to_pob(&rt_bg, true)).await;
    }

    let guide = rt.active_guide_clone();
    let (target_skills, target_bundle) = guide_target_skills_and_bundle(guide.as_ref());
    Json(json!({
        "ok": true,
        "activeGuideId": cleaned_id,
        "activeProfile": new_profile,
        "guide": guide,
        "targetSkills": target_skills,
        "targetBundle": target_bundle,
        "stateRev": rev
    }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct GuideExportBody {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    source_url: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    tags: Option<Vec<String>>,
}

async fn api_guides_export(
    State(rt): State<SharedRuntime>,
    raw_body: axum::body::Bytes,
) -> Json<Value> {
    let body: GuideExportBody = if raw_body.iter().all(|b| b.is_ascii_whitespace()) {
        GuideExportBody::default()
    } else {
        serde_json::from_slice(&raw_body).unwrap_or_default()
    };

    let sheet_opt = rt
        .pob_engine
        .cached_sheet()
        .or_else(|| rt.live.read().ok().and_then(|l| l.pob_calc.clone()));

    let (base_class, ascendancy, level, active_skills, passive_ids, passive_node_ids, mut tags, mut notes, imported_code) = {
        let live = rt.live.read().unwrap();
        let cls = sheet_opt
            .as_ref()
            .map(|s| s.class_name.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| live.character.class.clone());
        let asc = sheet_opt
            .as_ref()
            .map(|s| s.ascendancy_name.clone())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                live.pob_import.as_ref().and_then(|v| {
                    v.get("ascendClassName")
                        .and_then(|a| a.as_str())
                        .filter(|s| !s.trim().is_empty())
                        .or_else(|| {
                            v.get("ascendancyName")
                                .and_then(|a| a.as_str())
                                .filter(|s| !s.trim().is_empty())
                        })
                        .map(String::from)
                })
            })
            .unwrap_or_default();
        let lvl = live.character.level.max(1);

        let mut skills: Vec<String> = Vec::new();
        if let Some(ref sh) = sheet_opt {
            for grp in &sh.skills {
                if !grp.enabled {
                    continue;
                }
                let nm = if !grp.label.trim().is_empty() {
                    grp.label.trim().to_string()
                } else {
                    grp.gems
                        .first()
                        .map(|g| g.name.trim().to_string())
                        .unwrap_or_default()
                };
                if !nm.is_empty() && !skills.iter().any(|s| s.eq_ignore_ascii_case(&nm)) {
                    skills.push(nm);
                }
            }
        } else if let Some(ref csk) = live.custom_skills {
            for grp in csk {
                if !grp.enabled {
                    continue;
                }
                if let Some(gm) = grp.gems.first() {
                    let nm = gm.name.trim().to_string();
                    if !nm.is_empty() && !skills.iter().any(|s| s.eq_ignore_ascii_case(&nm)) {
                        skills.push(nm);
                    }
                }
            }
        }

        let mut p_str_ids: Vec<String> = Vec::new();
        let mut p_num_ids: Vec<u32> = Vec::new();
        let mut seen_num = std::collections::HashSet::new();
        let mut seen_str = std::collections::HashSet::new();

        for raw_id in &live.character.allocated_node_ids {
            let trimmed = raw_id.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(nid) = trimmed.parse::<u32>() {
                if seen_num.insert(nid) {
                    p_num_ids.push(nid);
                }
            } else if seen_str.insert(trimmed.to_string()) {
                p_str_ids.push(trimmed.to_string());
            }
        }

        if let Some(ref imp) = live.pob_import {
            if let Some(nodes_arr) = imp.get("nodes").and_then(|v| v.as_array()) {
                for nv in nodes_arr {
                    if let Some(n) = nv.as_u64().and_then(|x| u32::try_from(x).ok()) {
                        if seen_num.insert(n) {
                            p_num_ids.push(n);
                        }
                    } else if let Some(s) = nv.as_str() {
                        if let Ok(n) = s.trim().parse::<u32>() {
                            if seen_num.insert(n) {
                                p_num_ids.push(n);
                            }
                        }
                    }
                }
            }
        }

        let mut inferred_tags = Vec::new();
        if let Some(wep) = sheet_opt
            .as_ref()
            .and_then(|s| s.equipped_slots.get("Weapon 1"))
            .map(|sl| sl.item_type.trim().to_string())
            .filter(|s| !s.is_empty())
        {
            inferred_tags.push(wep);
        }
        if !asc.trim().is_empty() {
            inferred_tags.push(asc.clone());
        } else if !cls.trim().is_empty() {
            inferred_tags.push(cls.clone());
        }

        let gear_slots: Vec<String> = live.equipped_gear.keys().cloned().collect();
        let default_notes = if !gear_slots.is_empty() {
            format!(
                "Exported from live Lv {} {} ({} equipped gear slots).",
                lvl,
                if asc.is_empty() { &cls } else { &asc },
                gear_slots.len()
            )
        } else {
            String::new()
        };

        let imp_code = live
            .pob_import
            .as_ref()
            .and_then(|v| v.get("code").and_then(|c| c.as_str()))
            .unwrap_or("")
            .to_string();

        (
            cls,
            asc,
            lvl,
            skills,
            p_str_ids,
            p_num_ids,
            inferred_tags,
            default_notes,
            imp_code,
        )
    };

    if let Some(user_tags) = body.tags {
        let clean: Vec<String> = user_tags
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .take(10)
            .collect();
        if !clean.is_empty() {
            tags = clean;
        }
    }
    if let Some(user_notes) = body.notes.filter(|s| !s.trim().is_empty()) {
        notes = user_notes;
    }

    let pob_share_code = if rt.pob_engine.status().ready {
        let eng = rt.pob_engine.clone();
        tokio::task::spawn_blocking(move || eng.export_build(true, Duration::from_secs(4)))
            .await
            .ok()
            .and_then(|r| r.ok())
            .and_then(|exp| exp.share_code)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(imported_code)
    } else {
        imported_code
    };

    let input = StarterGuideExportInput {
        id: body.id.unwrap_or_default(),
        name: body.name.unwrap_or_default(),
        author: body.author.unwrap_or_default(),
        base_class,
        ascendancy,
        level,
        tags,
        source_url: body.source_url.unwrap_or_default(),
        pob_share_code,
        description: body.description.unwrap_or_default(),
        active_skills,
        passive_ids,
        passive_node_ids,
        notes,
    };

    match GuideRegistry::export_starter_guide(input) {
        Ok(guide) => {
            let filename = format!("{}.guide.json", guide.id);
            Json(json!({
                "ok": true,
                "filename": filename,
                "guide": guide
            }))
        }
        Err(err) => Json(json!({ "ok": false, "error": err })),
    }
}

async fn api_guides_delete(
    State(rt): State<SharedRuntime>,
    Path(id): Path<String>,
) -> Json<Value> {
    let guides_dir = crate::paths::guides_dir(&rt.paths);
    if let Err(err) = GuideRegistry::delete_user_guide(&id, &guides_dir) {
        return Json(json!({ "ok": false, "error": err }));
    }

    let mut was_active = false;
    if let Ok(mut cfg) = rt.config.write() {
        if cfg.active_guide_id.as_deref() == Some(id.as_str()) {
            cfg.active_guide_id = None;
            if cfg.active_profile.as_deref() == Some(format!("guide:{}", id).as_str()) {
                cfg.active_profile = Some("freeform".to_string());
            }
            was_active = true;
        }
    }
    if was_active {
        rt.save_config();
        rt.reload_active_guide();
        if let Ok(mut tc) = rt.tree_atlas_cache.write() {
            *tc = None;
        }
        rt.bump_state_rev();
    }

    Json(json!({
        "ok": true,
        "deletedId": id,
        "wasActive": was_active
    }))
}

// =========================================================================
// OMEN v7.0 — SAFE 1-KEY CHAT QOL MACROS (/api/macros/*)
// =========================================================================

async fn api_macros_get(State(rt): State<SharedRuntime>) -> Json<Value> {
    let macros = rt
        .config
        .read()
        .map(|c| c.chat_macros.clone())
        .unwrap_or_else(|_| chat_macros::default_chat_macros());
    Json(json!({
        "ok": true,
        "macros": macros,
        "maxMacros": chat_macros::MAX_CHAT_MACROS,
        "cooldownMs": chat_macros::MACRO_COOLDOWN_MS
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MacrosPostBody {
    macros: Vec<chat_macros::ChatMacroSlot>,
}

async fn api_macros_post(
    State(rt): State<SharedRuntime>,
    Json(body): Json<MacrosPostBody>,
) -> Json<Value> {
    let bindings = match chat_macros::validate_macro_list(&body.macros) {
        Ok(b) => b,
        Err(err) => return Json(json!({ "ok": false, "error": err })),
    };

    if let Ok(mut cfg) = rt.config.write() {
        cfg.chat_macros = body.macros.clone();
    }
    rt.save_config();
    rt.sync_macro_registry_from_config();

    Json(json!({
        "ok": true,
        "macros": body.macros,
        "activeBindings": bindings.len()
    }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct MacroTriggerBody {
    #[serde(default)]
    slot_index: Option<usize>,
    #[serde(default)]
    id: Option<String>,
}

async fn api_macros_trigger(
    State(rt): State<SharedRuntime>,
    Json(body): Json<MacroTriggerBody>,
) -> Json<Value> {
    let idx = if let Some(i) = body.slot_index {
        i
    } else if let Some(ref target_id) = body.id {
        let needle = target_id.trim();
        let found = rt.config.read().ok().and_then(|c| {
            c.chat_macros
                .iter()
                .position(|m| m.id.eq_ignore_ascii_case(needle))
        });
        match found {
            Some(i) => i,
            None => {
                return Json(json!({
                    "ok": false,
                    "error": format!("Chat macro '{}' not found", needle)
                }));
            }
        }
    } else {
        return Json(json!({ "ok": false, "error": "Missing slotIndex or id" }));
    };

    let rt_bg = rt.clone();
    let res = tokio::task::spawn_blocking(move || rt_bg.trigger_chat_macro(idx))
        .await
        .map_err(|e| format!("spawn_blocking error: {e}"))
        .and_then(|r| r);

    match res {
        Ok(sent) => Json(json!({ "ok": true, "slotIndex": idx, "sent": sent })),
        Err(err) => Json(json!({ "ok": false, "slotIndex": idx, "error": err })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pob_engine::PoBEngineHandle;
    use crate::state::{AppConfig, AppPaths, HudState, LiveState, LogParserContext, PriceCache};
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU16, AtomicU32, AtomicU64, AtomicUsize};
    use std::sync::{Arc, Mutex, RwLock};
    use tower::ServiceExt;

    async fn call_json(router: &Router, method: Method, uri: &str, body: Option<Value>) -> Value {
        let mut req_b = Request::builder().method(method).uri(uri);
        let req_body = if let Some(v) = body {
            req_b = req_b.header("content-type", "application/json");
            Body::from(v.to_string())
        } else {
            Body::empty()
        };
        let resp = router
            .clone()
            .oneshot(req_b.body(req_body).unwrap())
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "non-200 on {uri}");
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).expect("valid json response")
    }

    #[tokio::test]
    async fn pass5_http_calc_endpoints_end_to_end() {
        let tmp = std::env::temp_dir().join(format!(
            "arc-overdrive-http-test-{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&tmp);

        let mut live = LiveState::default();
        live.character.name = "Cnvert".into();
        live.character.class = "Mercenary".into();
        live.character.level = 39;
        live.character.allocated_count = Some(47);
        live.character.asc_allocated_count = 4;
        live.location.area_code = "G3_1".into();
        live.achievements_seen = vec!["FRAct1Complete".into(), "FRAct2Complete".into()];
        live.checked_bonuses = vec!["a1_beira".into(), "a1_freythorn".into(), "a3_ignagduk".into()];
        live.equipped_gear.insert(
            "Weapon".into(),
            json!({
                "raw": "Item Class: Crossbows\nRarity: Rare\nStorm Bolt\nDyad Crossbow\n--------\nPhysical Damage: 46-95\nAttacks per Second: 1.85\n--------\nItem Level: 36\n--------\n85% increased Physical Damage\n15% increased Attack Speed\n+2 to Level of all Projectile Skills\n"
            }),
        );

        let engine = PoBEngineHandle::spawn(None);
        engine
            .wait_until_ready(Duration::from_secs(20))
            .expect("PoB2 engine boot");

        let mut init_cfg = AppConfig::default();
        init_cfg.active_guide_id = Some(BUNDLED_ARC_GUIDE_ID.to_string());
        let rt: SharedRuntime = Arc::new(AppRuntime {
            paths: AppPaths {
                app_data_dir: tmp.clone(),
                config_path: tmp.join("config.json"),
                state_path: tmp.join("state.json"),
                poe2_docs_dir: tmp.clone(),
                build_planner_dir: tmp.clone(),
                ini_path: tmp.join("poe2_production_Config.ini"),
                overrides_path: tmp.join("overrides.filter"),
                resource_dir: tmp.clone(),
            },
            config: RwLock::new(init_cfg),
            client_log: RwLock::new(None),
            live: RwLock::new(live),
            hud: RwLock::new(HudState::default()),
            price_cache: RwLock::new(PriceCache::default()),
            parser_ctx: Mutex::new(LogParserContext::default()),
            last_written_sig: Mutex::new(String::new()),
            pending_actions: Mutex::new(Vec::new()),
            browser_clip_queue: Mutex::new(Vec::new()),
            popup_item_raw: RwLock::new(None),
            active_whisper: RwLock::new(None),
            whisper_seq: AtomicU64::new(0),
            ctrl_d_in_flight: AtomicBool::new(false),
            last_ctrl_d_clip_seq: AtomicU32::new(0),
            last_browser_hud_ms: AtomicI64::new(0),
            regex_index: AtomicUsize::new(0),
            api_port: AtomicU16::new(8765),
            http_client: reqwest::Client::new(),
            node_names: once_cell::sync::OnceCell::new(),
            pob_engine: engine.clone(),
            pob_config: RwLock::new(None),
            tree_atlas_cache: RwLock::new(None),
            last_scanned_skill_group: RwLock::new(None),
            fresh_skill_scan: AtomicBool::new(false),
            state_rev: AtomicU64::new(0),
            sweep_seq: AtomicU64::new(0),
            sweep_last_event: Mutex::new(None),
            sweep_recalc_pending: AtomicBool::new(false),
            sweep_last_capture_ms: AtomicU64::new(0),
            clipboard_pob_candidate: Mutex::new(None),
            whisper_queue: Mutex::new(Vec::new()),
            active_league_cache: RwLock::new(None),
            oauth_pending_login: Mutex::new(None),
            pob_watcher: Mutex::new(crate::pob_watcher::PobWatcherState::new_custom_only()),
            clip_hash_reset_pending: AtomicBool::new(false),
            sweep_ring_toggle: AtomicBool::new(false),
            last_scanned_skill_sockets: AtomicU32::new(0),
            session_ledger: RwLock::new(crate::roi_tracker::SessionLedger::default()),
            active_guide: RwLock::new(None),
            macro_registry: crate::win32_bridge::new_dynamic_macro_registry(),
            macro_cooldowns: Mutex::new(crate::chat_macros::MacroCooldownTracker::new()),
            last_f10_press_ms: AtomicI64::new(0),
            sweep_charm_cursor: AtomicUsize::new(0),
            sweep_jewel_cursor: AtomicUsize::new(0),
        });
        rt.reload_active_guide();
        rt.sync_macro_registry_from_config();

        let router = build_router(rt.clone());

        // 1. /api/calc/status
        let st = call_json(&router, Method::GET, "/api/calc/status", None).await;
        assert_eq!(st["ok"], true);
        assert_eq!(st["ready"], true);
        assert!(st["tradeStatCount"].as_u64().unwrap_or(0) >= 9000);

        // 2. /api/calc/character
        let ch = call_json(&router, Method::GET, "/api/calc/character", None).await;
        assert_eq!(ch["ok"], true);
        assert!(ch["sheet"]["metrics"]["combinedDps"].as_f64().unwrap_or(0.0) > 100.0);
        assert_eq!(ch["sheet"]["config"]["autoResistancePenalty"], true);
        assert_eq!(ch["sheet"]["config"]["resistancePenalty"], -20);

        // 3. /api/calc/config (toggle Onslaught + explicit -60% penalty, verify M2 no frozen quest mods/enemyLevel, then reset)
        let cfg = call_json(
            &router,
            Method::POST,
            "/api/calc/config",
            Some(json!({ "onslaught": true, "resistancePenalty": -60 })),
        )
        .await;
        assert_eq!(cfg["ok"], true);
        assert_eq!(cfg["sheet"]["config"]["onslaught"], true);
        assert_eq!(cfg["sheet"]["config"]["autoResistancePenalty"], false);
        assert_eq!(cfg["sheet"]["config"]["resistancePenalty"], -60);
        {
            let stored = rt.pob_config.read().unwrap().clone().expect("pob_config stored");
            assert!(stored.custom_mods.is_empty(), "M2: derived quest mods must NOT be frozen into pob_config");
            assert!(stored.enemy_level.is_none(), "M2: derived enemy_level must NOT be frozen into pob_config");
        }

        let cfg_reset = call_json(
            &router,
            Method::POST,
            "/api/calc/config",
            Some(json!({ "reset": true })),
        )
        .await;
        assert_eq!(cfg_reset["ok"], true);
        assert_eq!(cfg_reset["sheet"]["config"]["autoResistancePenalty"], true);
        assert_eq!(cfg_reset["sheet"]["config"]["resistancePenalty"], -20);

        // 4. /api/calc/compare + /api/calc/trade-url
        let sample_gloves = "Item Class: Gloves\nRarity: Rare\nIdle Hands\nBolstered Mitts\n--------\nArmour: 48\nEvasion Rating: 52\n--------\nItem Level: 35\n--------\n+55 to maximum Life\n12% increased Attack Speed\n+28% to Cold Resistance\nAdds 6 to 11 Physical Damage to Attacks\n";
        let cmp = call_json(
            &router,
            Method::POST,
            "/api/calc/compare",
            Some(json!({ "rawText": sample_gloves })),
        )
        .await;
        assert_eq!(cmp["ok"], true);
        assert_eq!(cmp["compare"]["bestSlot"], "Gloves");
        assert!(cmp["compare"]["best"]["clearDpsPct"].as_f64().unwrap_or(0.0) > 0.0);
        assert!(cmp["matchedMods"].as_array().unwrap().len() >= 3);
        assert!(cmp["defaultTradeUrl"].as_str().unwrap_or("").starts_with("https://www.pathofexile.com/trade2/search/poe2/"));

        let turl = call_json(
            &router,
            Method::POST,
            "/api/calc/trade-url",
            Some(json!({
                "parsedItem": cmp["compare"]["parsedItem"],
                "selectedMods": [
                    { "statId": cmp["matchedMods"][0]["statId"], "min": cmp["matchedMods"][0]["minRelaxed"] }
                ],
                "equipmentFilters": { "ev": { "min": 45 } },
                "includeBaseType": false
            })),
        )
        .await;
        assert_eq!(turl["ok"], true);
        assert_eq!(turl["filterCount"], 2);
        assert_eq!(
            turl["queryJson"]["query"]["filters"]["equipment_filters"]["filters"]["ev"]["min"],
            json!(45.0)
        );
        assert!(cmp["equipmentDefaults"].as_array().unwrap().iter().any(|d| d["key"] == "ar"));

        // 4b. Pass 2 endpoints: extended combat config, rune advisor, anoint ranker, node power, live skills + Ctrl+C gem!
        let ext_cfg = call_json(
            &router,
            Method::POST,
            "/api/calc/config",
            Some(json!({
                "rage": 30,
                "enemyArmourBroken": true,
                "tailwindStacks": 10,
                "useFrenzyCharges": true,
                "frenzyCharges": 3,
                "enemyLightningExposure": true
            })),
        )
        .await;
        assert_eq!(ext_cfg["ok"], true);
        assert_eq!(ext_cfg["sheet"]["config"]["rage"], 30);
        assert_eq!(ext_cfg["sheet"]["config"]["enemyArmourBroken"], true);
        assert_eq!(ext_cfg["sheet"]["config"]["tailwindStacks"], 10);
        assert_eq!(ext_cfg["sheet"]["config"]["useFrenzyCharges"], true);
        assert_eq!(ext_cfg["sheet"]["config"]["enemyLightningExposure"], true);
        let _ = call_json(&router, Method::POST, "/api/calc/config", Some(json!({ "reset": true }))).await;

        let rune_adv = call_json(&router, Method::GET, "/api/calc/advisor/runes?mode=balanced&limit=8", None).await;
        assert_eq!(rune_adv["ok"], true);
        assert!(rune_adv["advisor"]["evaluatedCount"].as_u64().unwrap_or(0) > 0);

        let anoint_adv = call_json(&router, Method::GET, "/api/calc/advisor/anoints?mode=balanced&limit=8", None).await;
        assert_eq!(anoint_adv["ok"], true);
        assert!(anoint_adv["advisor"]["evaluatedCount"].as_u64().unwrap_or(0) >= 300);

        let np_res = call_json(&router, Method::GET, "/api/calc/tree/node-power?mode=balanced&limit=30", None).await;
        assert_eq!(np_res["ok"], true);
        assert!(!np_res["power"]["nodes"].as_array().unwrap().is_empty());

        let sk_get = call_json(&router, Method::GET, "/api/calc/skills", None).await;
        assert_eq!(sk_get["ok"], true);
        assert_eq!(sk_get["customActive"], false);
        assert!(!sk_get["skills"].as_array().unwrap().is_empty());

        // Ctrl+C Gem scanner with REAL PoE 2 Requirements:\nLevel: 58 block (CRITICAL-1 regression!)
        let gem_raw = "Item Class: Skill Gems\nRarity: Gem\nRapid Shot\n--------\nAttack, Projectile, Fire, Crossbow\nLevel: 14 (Max)\nQuality: +14% (augmented)\n--------\nRequirements:\nLevel: 58\nStr: 65\nDex: 65\n--------\nCorrupted\n";
        let sk_gem = call_json(
            &router,
            Method::POST,
            "/api/calc/skills",
            Some(json!({ "parseGemRaw": gem_raw })),
        )
        .await;
        assert_eq!(sk_gem["ok"], true);
        assert_eq!(sk_gem["customActive"], true);
        assert_eq!(sk_gem["parsedGem"]["name"], "Rapid Shot");
        assert_eq!(sk_gem["parsedGem"]["level"], 14, "CRITICAL-1: Requirements Level: 58 MUST NOT overwrite gem Level: 14!");
        assert_eq!(sk_gem["parsedGem"]["quality"], 14);

        // Unleveled Support Gem with Requirements:\nLevel: 26 must parse level=0, is_support=true!
        let sup_parsed = parse_poe2_gem_clipboard(
            "Item Class: Support Gems\nRarity: Gem\nMartial Tempo\n--------\nSupport, Attack\n--------\nRequirements:\nLevel: 26\nDex: 32\n",
        )
        .expect("support gem parse");
        assert_eq!(sup_parsed.name, "Martial Tempo");
        assert_eq!(sup_parsed.level, 0, "CRITICAL-1: Support gem without Level: property must NOT adopt Requirements Level!");
        assert!(sup_parsed.is_support);

        // Uncut Skill Gem must be rejected cleanly!
        assert!(parse_poe2_gem_clipboard(
            "Item Class: Uncut Skill Gems\nRarity: Currency\nUncut Skill Gem\n--------\nLevel: 14\n"
        ).is_err());

        // CRITICAL-2 regression: End-to-end Ctrl+Alt+C Prismatic Ring with rolled implicit +(7-10)% & explicit rolls!
        let ctrl_alt_c_ring = "Item Class: Rings\nRarity: Rare\nPrismatic Band\nPrismatic Ring\n--------\nItem Level: 75\n--------\n{ Implicit Modifier — Elemental, Resistance }\n+10(7-10)% to all Elemental Resistances (implicit)\n--------\n{ Prefix Modifier \"Vigorous\" (Tier: 2) — Life }\n+68(60-69) to maximum Life\n{ Suffix Modifier \"of the Magma\" (Tier: 2) — Elemental, Fire, Resistance }\n+35(31-35)% to Fire Resistance\n{ Suffix Modifier \"of the Gorilla\" (Tier: 3) — Attribute }\n+24(21-25) to Strength\n";
        let cmp_alt = call_json(
            &router,
            Method::POST,
            "/api/calc/compare",
            Some(json!({ "rawText": ctrl_alt_c_ring })),
        )
        .await;
        assert_eq!(cmp_alt["ok"], true);
        let alt_pseudos = cmp_alt["pseudoMods"].as_array().expect("pseudoMods array");
        let p_ele = alt_pseudos
            .iter()
            .find(|m| m["statId"] == "pseudo.pseudo_total_elemental_resistance")
            .expect("CRITICAL-2: Ctrl+Alt+C implicit +10(7-10)% all ele res MUST feed pseudo_total_elemental_resistance!");
        assert_eq!(
            p_ele["value"].as_f64(),
            Some(65.0),
            "CRITICAL-2: 10*3 + 35 = 65% total ele res (not 35% dropped or 7*3+35=56% tier-min!), got {:?}",
            p_ele
        );
        let p_life = alt_pseudos
            .iter()
            .find(|m| m["statId"] == "pseudo.pseudo_total_life")
            .expect("CRITICAL-2: Ctrl+Alt+C Life + Str MUST feed pseudo_total_life!");
        assert_eq!(p_life["value"].as_f64(), Some(116.0), "68 + 24*2 = 116 total life");

        let sk_reset = call_json(&router, Method::POST, "/api/calc/skills", Some(json!({ "reset": true }))).await;
        assert_eq!(sk_reset["ok"], true);
        assert_eq!(sk_reset["customActive"], false);

        // 5. /api/calc/slot-weights
        let sw = call_json(&router, Method::GET, "/api/calc/slot-weights?slot=Gloves&mode=balanced", None).await;
        assert_eq!(sw["ok"], true);
        assert!(!sw["weights"]["weights"].as_array().unwrap().is_empty());
        assert!(sw["tradeQuery"]["url"].as_str().unwrap_or("").contains("trade2/search/poe2/"));

        // 6. /api/calc/advisor/slots
        let adv = call_json(&router, Method::GET, "/api/calc/advisor/slots?mode=balanced&maxPrice=15", None).await;
        assert_eq!(adv["ok"], true);
        assert!(!adv["advisor"]["slots"].as_array().unwrap().is_empty());

        // 7. /api/calc/export-pob
        let exp = call_json(&router, Method::POST, "/api/calc/export-pob", None).await;
        assert_eq!(exp["ok"], true);
        assert!(exp["shareCode"].as_str().unwrap_or("").len() > 20);

        // 8. /api/hud protects real PoB2 weaknessNote from legacy browser overwrite, enforces baseStateRev race guard & C2 clears equippedXbow on null!
        let cur_rev_8 = rt.current_state_rev();
        assert!(cur_rev_8 > 0, "stateRev should already be > 0 after skill mutations");
        let st_rev_check = call_json(&router, Method::GET, "/api/state", None).await;
        assert_eq!(st_rev_check["stateRev"].as_u64(), Some(cur_rev_8), "P0-2: GET /api/state must inject stateRev");

        // Missing or stale baseStateRev when stateRev > 0 MUST reject equippedGear/equippedXbow overwrite!
        let _ = call_json(
            &router,
            Method::POST,
            "/api/hud",
            Some(json!({
                "equippedXbow": { "raw": "Item Class: Crossbows\nRarity: Rare\nStale NoRev\nDyad Crossbow\n" },
                "equippedGear": {}
            })),
        )
        .await;
        assert!(rt.live.read().unwrap().equipped_xbow.is_none(), "P0-2: missing baseStateRev with stateRev > 0 must NOT overwrite equippedXbow");
        assert!(rt.live.read().unwrap().equipped_gear.contains_key("Weapon"), "P0-2: missing baseStateRev with stateRev > 0 must NOT overwrite equippedGear");

        let _ = call_json(
            &router,
            Method::POST,
            "/api/hud",
            Some(json!({
                "baseStateRev": cur_rev_8.saturating_sub(1),
                "equippedXbow": { "raw": "Item Class: Crossbows\nRarity: Rare\nStale OldRev\nDyad Crossbow\n" },
                "equippedGear": {}
            })),
        )
        .await;
        assert!(rt.live.read().unwrap().equipped_xbow.is_none(), "P0-2: stale baseStateRev must NOT overwrite equippedXbow");

        let _ = call_json(
            &router,
            Method::POST,
            "/api/hud",
            Some(json!({
                "baseStateRev": cur_rev_8,
                "weaknessNote": "Fake ilvl outdated warning",
                "equippedXbow": { "raw": "Item Class: Crossbows\nRarity: Rare\nGhost\nDyad Crossbow\n" }
            })),
        )
        .await;
        assert!(rt.live.read().unwrap().equipped_xbow.is_some());
        let _ = call_json(
            &router,
            Method::POST,
            "/api/hud",
            Some(json!({
                "baseStateRev": rt.current_state_rev(),
                "equippedXbow": null,
                "equippedGear": {}
            })),
        )
        .await;
        assert!(rt.live.read().unwrap().equipped_xbow.is_none(), "C2: equippedXbow: null must clear live.equipped_xbow");
        let cleared_sync = call_json(&router, Method::POST, "/api/calc/sync", None).await;
        assert_eq!(cleared_sync["ok"], true);
        assert!(cleared_sync["sheet"]["equippedSlots"]["Weapon 1"].is_null(), "C2: ghost weapon must not linger in PoB2");

        let hud = call_json(&router, Method::GET, "/api/hud", None).await;
        assert!(!hud["weaknessNote"].as_str().unwrap_or("").contains("Fake ilvl"));
        assert!(hud["pobSummary"].as_str().unwrap_or("").contains("DPS"));

        // 9. v5.2 Pass 1: /api/tree exports full multi-class PoE 2 1.0 atlas merged with ARC Overdrive guide!
        let tree_v = call_json(&router, Method::GET, "/api/tree", None).await;
        assert_eq!(tree_v["ok"], true);
        assert_eq!(tree_v["fullAtlas"], true);
        assert_eq!(tree_v["treeVersion"], "1_0");
        assert_eq!(tree_v["mercStartKey"], "50986");
        assert_eq!(tree_v["gemlingStartKey"], "55536");
        assert!(tree_v["bisAnoint"].is_object());
        let t_nodes = tree_v["nodes"].as_array().expect("nodes array");
        let t_edges = tree_v["edges"].as_array().expect("edges array");
        let t_classes = tree_v["classes"].as_array().expect("classes array");
        let t_groups = tree_v["groups"].as_array().expect("groups array");
        assert!(t_nodes.len() >= 3000, "Full PoE 2 1.0 atlas must have >= 3000 nodes, got {}", t_nodes.len());
        assert!(t_edges.len() >= 3500, "Full PoE 2 1.0 atlas must have >= 3500 edges, got {}", t_edges.len());
        assert!(t_classes.len() >= 6, "Must export all PoE 2 classes, got {}", t_classes.len());
        assert!(
            t_groups.iter().all(|g| g["radii"].as_array().map(|a| !a.is_empty()).unwrap_or(false)),
            "Gate #1 Fix #5: empty-orbit groups must be omitted"
        );
        assert!(
            t_edges.iter().any(|e| e.get("cx").is_some() && e.get("cy").is_some()),
            "Full atlas must preserve curved orbital arc centers (cx/cy)"
        );
        let merged_build_count = t_nodes.iter().filter(|n| n.get("build").is_some()).count();
        assert_eq!(merged_build_count, 148, "All 148 ARC Overdrive v2.0 build nodes must merge cleanly");
        assert_eq!(tree_v["mainCount"], 101);
        assert_eq!(tree_v["ws1Count"], 19);
        assert_eq!(tree_v["ws2Count"], 20);
        assert_eq!(tree_v["ascCount"], 8);
        assert_eq!(tree_v["bisAnoint"]["name"], "Crushing Verdict");
        let asc_set: std::collections::HashSet<&str> = t_nodes
            .iter()
            .filter_map(|n| n["asc"].as_str())
            .filter(|s| !s.is_empty())
            .collect();
        assert!(asc_set.len() >= 12, "Full atlas must include >= 12 PoE 2 ascendancies, got {}", asc_set.len());
        // Gate #1 Fix #3: Verify Abyssal Lich `replaces` and Gemling `internalId` metadata!
        let all_ascs: Vec<&Value> = t_classes
            .iter()
            .filter_map(|c| c["ascendancies"].as_array())
            .flatten()
            .collect();
        assert!(
            all_ascs.iter().any(|a| a["name"] == "Abyssal Lich" && a["replaces"] == "Lich"),
            "Abyssal Lich must export replaces='Lich'"
        );
        assert!(
            all_ascs.iter().any(|a| a["name"] == "Gemling Legionnaire" && a["internalId"] == "Mercenary3"),
            "Gemling Legionnaire must export internalId='Mercenary3'"
        );

        // 10. v5.2 Pass 2: /api/pob/update-status + hot-reload bundle smoke test!
        let upd_st = call_json(&router, Method::GET, "/api/pob/update-status", None).await;
        assert_eq!(upd_st["ok"], true);
        assert_eq!(upd_st["reloadGen"], 0);
        assert!(upd_st["tradeStatCount"].as_u64().unwrap_or(0) >= 9000);
        assert_eq!(upd_st["bundledAvailable"], true);

        // Trigger a live hot-reload against the active bundle and verify reloadGen increments & caches rebuild cleanly
        let _ = call_json(
            &router,
            Method::POST,
            "/api/hud",
            Some(json!({
                "baseStateRev": rt.current_state_rev(),
                "equippedXbow": {
                    "raw": "Item Class: Crossbows\nRarity: Rare\nReload Test Bow\nDyad Crossbow\n--------\nPhysical Damage: 35-65\nAttacks per Second: 1.85\n--------\n85% increased Physical Damage\nAdds 10 to 20 Lightning Damage\n"
                }
            })),
        )
        .await;
        let eng_clone = engine.clone();
        let reloaded = tokio::task::spawn_blocking(move || {
            eng_clone.reload_bundle(None, Duration::from_secs(20))
        })
        .await
        .unwrap()
        .expect("hot reload_bundle must succeed");
        assert_eq!(reloaded.reload_gen, 1, "reloadGen must increment after hot-reload");
        if let Ok(mut tc) = rt.tree_atlas_cache.write() {
            *tc = None;
        }
        let st_after = call_json(&router, Method::GET, "/api/calc/status", None).await;
        assert_eq!(st_after["reloadGen"], 1);
        let ch_after = call_json(&router, Method::GET, "/api/calc/character", None).await;
        assert_eq!(ch_after["ok"], true);
        assert!(ch_after["sheet"]["metrics"]["combinedDps"].as_f64().unwrap_or(0.0) > 100.0);
        let tree_after = call_json(&router, Method::GET, "/api/tree", None).await;
        assert_eq!(tree_after["fullAtlas"], true);

        // 11. v5.2 Pass 3: Offline end-to-end Market Upgrade Scanner (Trade 2 JSON -> PoB2 Batch Sim -> Scope Filtering)!
        use crate::pob_engine::reconstruct_poe2_item_text_from_trade_json;
        let glove_in_scope = json!({
            "identified": true,
            "rarity": "Rare",
            "name": "Tempest Grip",
            "typeLine": "Bolstered Mitts",
            "ilvl": 40,
            "sockets": [{ "group": 0, "type": "rune" }],
            "properties": [
                { "name": "Armour", "values": [["58", 0]] },
                { "name": "Evasion Rating", "values": [["64", 0]] }
            ],
            "requirements": [{ "name": "Level", "values": [["41", 0]] }],
            "explicitMods": [
                "+65 to maximum Life",
                "16% increased Attack Speed",
                "Adds 8 to 15 [Lightning|Lightning Damage] to Attacks",
                "+32% to [Cold|Cold Resistance]"
            ]
        });
        let glove_over_level = json!({
            "identified": true,
            "rarity": "Rare",
            "name": "Endgame Mitts",
            "typeLine": "Bolstered Mitts",
            "ilvl": 78,
            "requirements": [{ "name": "Level", "values": [["62", 0]] }],
            "explicitMods": ["+95 to maximum Life", "20% increased Attack Speed"]
        });
        let glove_over_budget = json!({
            "identified": true,
            "rarity": "Rare",
            "name": "Expensive Mitts",
            "typeLine": "Bolstered Mitts",
            "ilvl": 44,
            "requirements": [{ "name": "Level", "values": [["38", 0]] }],
            "explicitMods": ["+70 to maximum Life", "15% increased Attack Speed"]
        });

        let cands = vec![
            Trade2UpgradeCandidate {
                id: "c_ok".into(),
                item_raw: reconstruct_poe2_item_text_from_trade_json(&glove_in_scope).unwrap(),
                item_name: "Tempest Grip Bolstered Mitts".into(),
                base_type: "Bolstered Mitts".into(),
                rarity: "Rare".into(),
                price: 8.0,
                currency: "exalted".into(),
                display: "8 ex".into(),
                exalted_equiv: Some(8.0),
                indexed_at: String::new(),
                age_label: "5m ago".into(),
                seller: "TraderA".into(),
                account_name: "TraderA#1111".into(),
                instant_buyout: true,
                listing_method: "buyout".into(),
                whisper: String::new(),
                buyout_fee: Some(1200),
                corrupted: false,
                ilvl: 40,
                req_level: 41,
                sockets: 1,
                icon_url: None,
            },
            Trade2UpgradeCandidate {
                id: "c_hi_lvl".into(),
                item_raw: reconstruct_poe2_item_text_from_trade_json(&glove_over_level).unwrap(),
                item_name: "Endgame Mitts Bolstered Mitts".into(),
                base_type: "Bolstered Mitts".into(),
                rarity: "Rare".into(),
                price: 5.0,
                currency: "exalted".into(),
                display: "5 ex".into(),
                exalted_equiv: Some(5.0),
                indexed_at: String::new(),
                age_label: "2m ago".into(),
                seller: "TraderB".into(),
                account_name: "TraderB#2222".into(),
                instant_buyout: true,
                listing_method: "buyout".into(),
                whisper: String::new(),
                buyout_fee: Some(1000),
                corrupted: false,
                ilvl: 78,
                req_level: 62,
                sockets: 0,
                icon_url: None,
            },
            Trade2UpgradeCandidate {
                id: "c_expensive".into(),
                item_raw: reconstruct_poe2_item_text_from_trade_json(&glove_over_budget).unwrap(),
                item_name: "Expensive Mitts Bolstered Mitts".into(),
                base_type: "Bolstered Mitts".into(),
                rarity: "Rare".into(),
                price: 90.0,
                currency: "exalted".into(),
                display: "90 ex".into(),
                exalted_equiv: Some(90.0),
                indexed_at: String::new(),
                age_label: "1m ago".into(),
                seller: "TraderC".into(),
                account_name: "TraderC#3333".into(),
                instant_buyout: false,
                listing_method: String::new(),
                whisper: "@TraderC Hi, I would like to buy your Expensive Mitts".into(),
                buyout_fee: None,
                corrupted: false,
                ilvl: 44,
                req_level: 38,
                sockets: 0,
                icon_url: None,
            },
            Trade2UpgradeCandidate {
                id: "c_unpriced".into(),
                item_raw: reconstruct_poe2_item_text_from_trade_json(&glove_over_budget).unwrap(),
                item_name: "Unpriced Mitts Bolstered Mitts".into(),
                base_type: "Bolstered Mitts".into(),
                rarity: "Rare".into(),
                price: 0.0,
                currency: String::new(),
                display: "Unpriced".into(),
                exalted_equiv: None,
                indexed_at: String::new(),
                age_label: "1m ago".into(),
                seller: "TraderD".into(),
                account_name: "TraderD#4444".into(),
                instant_buyout: false,
                listing_method: String::new(),
                whisper: String::new(),
                buyout_fee: None,
                corrupted: false,
                ilvl: 44,
                req_level: 38,
                sockets: 0,
                icon_url: None,
            },
        ];

        let batch_items: Vec<PobBatchItemInput> = cands
            .iter()
            .map(|c| PobBatchItemInput {
                id: c.id.clone(),
                raw_text: c.item_raw.clone(),
            })
            .collect();
        let eng_b = engine.clone();
        let batch_out = tokio::task::spawn_blocking(move || {
            eng_b.compare_items_batch(
                PobBatchCompareRequest {
                    slot_name: Some("Gloves".into()),
                    mode: "balanced".into(),
                    simulate_fair_sockets: false,
                    items: batch_items,
                },
                Duration::from_secs(15),
            )
        })
        .await
        .unwrap()
        .expect("batch compare must succeed");
        assert_eq!(batch_out.evaluated_count, 4);

        // Scope: Lv 39 char, upcoming Level Cap <= 44 (+5), Budget <= 15 Ex, Min Gain >= 3%, Require Fit = true
        // Gate #3 C2: c_unpriced MUST be filtered out when max_price_ex is set!
        let (ranked, filtered_out) = rank_market_upgrade_candidates(
            &cands,
            &batch_out,
            &MarketUpgradeFilterOpts {
                char_level: 39,
                max_req_level: Some(44),
                max_price_ex: Some(15.0),
                min_gain_pct: 3.0,
                require_fit: true,
                sort_by: "gain",
                wanted_mods: &[],
            },
        );
        assert_eq!(ranked.len(), 1, "Only c_ok is within Level <= 44 and priced <= 15ex");
        assert_eq!(filtered_out, 3);
        assert_eq!(ranked[0].id, "c_ok");
        assert_eq!(ranked[0].levels_away, 2, "Req Lv 41 on Lv 39 char = 2 levels away");
        assert!(ranked[0].fit_ok, "Upcoming Lv 41 item within cap must STILL pass fitOk!");
        assert!(ranked[0].mode_gain_pct >= 3.0);
        assert!(ranked[0].gain_per_exalt.unwrap_or(0.0) > 0.0);

        // Gate #3 M2: Inactive Ring 3 MUST fail cleanly BEFORE hitting Trade 2!
        let ring3_res = call_json(
            &router,
            Method::POST,
            "/api/calc/market-upgrades",
            Some(json!({ "slot": "Ring 3", "mode": "balanced" })),
        )
        .await;
        assert_eq!(ring3_res["ok"], false);
        assert!(
            ring3_res["error"].as_str().unwrap_or("").to_ascii_lowercase().contains("not unlocked")
                || ring3_res["error"].as_str().unwrap_or("").to_ascii_lowercase().contains("inactive"),
            "Inactive Ring 3 must return clear error before live Trade 2 call, got {:?}",
            ring3_res
        );

        // 13. v5.2.1 Regression: Clear & Scan Real Gems + Sequential Support Linking + Zero Crossbow Shot Duplication!
        let clr_res = call_json(
            &router,
            Method::POST,
            "/api/calc/skills",
            Some(json!({ "clearForScan": true })),
        )
        .await;
        assert_eq!(clr_res["ok"], true);
        assert_eq!(clr_res["freshScan"], true);
        assert_eq!(clr_res["skills"].as_array().map(|a| a.len()), Some(0));

        // Copying a support before any skill during fresh scan must explain clearly
        let sup_first = call_json(
            &router,
            Method::POST,
            "/api/calc/skills",
            Some(json!({ "parseGemRaw": "Item Class: Support Gems\nRarity: Gem\nRapid Attacks I\n--------\nAttack" })),
        )
        .await;
        assert_eq!(sup_first["ok"], false);

        // Scan Rapid Shot Lv10 (Sockets: G G G) -> Group 0 with ZERO phantom guide supports & ZERO Crossbow Shot
        let g1 = call_json(
            &router,
            Method::POST,
            "/api/calc/skills",
            Some(json!({ "parseGemRaw": "Item Class: Skill Gems\nRarity: Gem\nRapid Shot\n--------\nLevel: 10\n--------\nSockets: G G G \n" })),
        )
        .await;
        assert_eq!(g1["ok"], true);
        assert_eq!(g1["parsedGem"]["socketCount"], 3);
        let sk1 = g1["skills"].as_array().expect("skills array");
        assert_eq!(sk1.len(), 1, "Fresh scan must have ONLY Rapid Shot (zero phantom guide gems or Crossbow Shot!), got {:?}", sk1);
        assert_eq!(sk1[0]["gems"].as_array().unwrap().len(), 1);

        // Link Rapid Attacks I -> attaches to Group 0 (Rapid Shot)
        let s1 = call_json(
            &router,
            Method::POST,
            "/api/calc/skills",
            Some(json!({ "parseGemRaw": "Item Class: Support Gems\nRarity: Gem\nRapid Attacks I\n--------\nSupport" })),
        )
        .await;
        assert_eq!(s1["ok"], true);
        assert_eq!(s1["parsedGem"]["groupIndex"], 0);
        assert_eq!(s1["skills"][0]["gems"].as_array().unwrap().len(), 2);

        // Scan Shockburst Shards Lv10 -> Group 1 (role = boss)
        let g2 = call_json(
            &router,
            Method::POST,
            "/api/calc/skills",
            Some(json!({ "parseGemRaw": "Item Class: Skill Gems\nRarity: Gem\nShockburst Shards\n--------\nLevel: 10\n--------\nSockets: G G \n" })),
        )
        .await;
        assert_eq!(g2["ok"], true);
        assert_eq!(g2["parsedGem"]["groupIndex"], 1);
        assert_eq!(g2["skills"].as_array().unwrap().len(), 2);

        // Link Rapid Attacks I again -> MUST attach to Group 1 (Shockburst Shards), NOT hijack Group 0!
        let s2 = call_json(
            &router,
            Method::POST,
            "/api/calc/skills",
            Some(json!({ "parseGemRaw": "Item Class: Support Gems\nRarity: Gem\nRapid Attacks I\n--------\nSupport" })),
        )
        .await;
        assert_eq!(s2["ok"], true);
        assert_eq!(s2["parsedGem"]["groupIndex"], 1);
        assert_eq!(s2["skills"][1]["gems"].as_array().unwrap().len(), 2);

        // Scan Herald of Thunder Lv10 (Item Class: Skill Gems + Reservation: 30 Spirit) -> Group 2, isSpirit=true
        let g3 = call_json(
            &router,
            Method::POST,
            "/api/calc/skills",
            Some(json!({ "parseGemRaw": "Item Class: Skill Gems\nRarity: Gem\nHerald of Thunder\n--------\nBuff, Persistent\nLevel: 10\nReservation: 30 Spirit\n--------\nSockets: G G \n" })),
        )
        .await;
        assert_eq!(g3["ok"], true);
        assert_eq!(g3["parsedGem"]["isSpirit"], true);
        assert_eq!(g3["parsedGem"]["groupIndex"], 2);
        let sk3 = g3["skills"].as_array().unwrap();
        assert_eq!(sk3.len(), 3, "Must have exactly 3 real groups (zero Crossbow Shot duplicates!), got {:?}", sk3);
        for grp in sk3 {
            assert!(
                !grp["gems"].as_array().unwrap().iter().any(|gm| gm["name"] == "Crossbow Shot"),
                "Weapon-granted Crossbow Shot must never leak into sheet.skills!"
            );
        }

        // 14. v5.2.2 Regression: /api/calc/gems returns full PoE 2 Skill, Spirit & Support gem catalog
        let gems_res = call_json(&router, Method::GET, "/api/calc/gems", None).await;
        assert_eq!(gems_res["ok"], true);
        let g_arr = gems_res["gems"].as_array().expect("gems array");
        assert!(g_arr.len() >= 300, "Expected >=300 real PoE 2 gems in catalog, got {}", g_arr.len());
        assert!(g_arr.iter().any(|g| g["name"] == "Rapid Shot" && g["isSupport"] == false));
        assert!(g_arr.iter().any(|g| g["name"] == "Rapid Attacks I" && g["isSupport"] == true));
        assert!(g_arr.iter().any(|g| g["name"] == "Herald of Thunder" && g["isSpirit"] == true));

        // =====================================================================
        // 15. v6.0 Wave 2 End-to-End Regression Suite (All 7 Deliverables!)
        // =====================================================================

        // 15a. Authoritative POST /api/gear/equip + warning line stripping + canonical slot map + Undo
        let warn_helm = "Item Class: Helmets\nRarity: Rare\nYou cannot use this item. Its stats will be ignored\nStorm Crown\nHooded Mask\n--------\nItem Level: 45\n--------\n+75 to maximum Life\n+30% to Cold Resistance\n";
        let eq1 = call_json(
            &router,
            Method::POST,
            "/api/gear/equip",
            Some(json!({ "raw": warn_helm })),
        )
        .await;
        assert_eq!(eq1["ok"], true);
        assert_eq!(eq1["slot"], "Helm");
        assert_eq!(eq1["itemName"], "Storm Crown");
        assert_eq!(eq1["prevRaw"], "");
        let rev_after_eq1 = eq1["stateRev"].as_u64().unwrap_or(0);
        assert!(rev_after_eq1 > 0);

        // Replace Helm via explicit "Helmet" alias -> maps cleanly to "Helm" and returns prevRaw!
        let helm2 = "Item Class: Helmets\nRarity: Rare\nIron Visor\nHooded Mask\n--------\n+90 to maximum Life\n";
        let eq2 = call_json(
            &router,
            Method::POST,
            "/api/gear/equip",
            Some(json!({ "raw": helm2, "slot": "Helmet" })),
        )
        .await;
        assert_eq!(eq2["ok"], true);
        assert_eq!(eq2["slot"], "Helm");
        assert_eq!(eq2["itemName"], "Iron Visor");
        assert!(eq2["prevRaw"].as_str().unwrap_or("").contains("Storm Crown"));
        assert!(!eq2["prevRaw"].as_str().unwrap_or("").contains("You cannot use this item"));

        // Undo Helm swap restores Storm Crown!
        let eq_undo = call_json(
            &router,
            Method::POST,
            "/api/gear/equip",
            Some(json!({ "raw": eq2["prevRaw"], "slot": "Helm", "undo": true })),
        )
        .await;
        assert_eq!(eq_undo["ok"], true);
        assert_eq!(eq_undo["itemName"], "Storm Crown");

        // 15b. parse_poe2_gem_clipboard strips "You cannot use this item..." warning cleanly!
        let unusable_gem = "Item Class: Skill Gems\nRarity: Gem\nYou cannot use this item. Its stats will be ignored\nShockburst Shards\n--------\nAttack, Projectile, Lightning\nLevel: 12\nQuality: +20%\n--------\nRequirements:\nLevel: 52\n";
        let parsed_unusable = parse_poe2_gem_clipboard(unusable_gem).expect("strip unusable warning on gem");
        assert_eq!(parsed_unusable.name, "Shockburst Shards");
        assert_eq!(parsed_unusable.level, 12);
        assert_eq!(parsed_unusable.quality, 20);

        // 15c. gem_base_family in-place support upgrade + targetGroup linking!
        assert_eq!(gem_base_family("Rapid Attacks I"), "rapid attacks");
        assert_eq!(gem_base_family("Rapid Attacks II"), "rapid attacks");
        assert_eq!(gem_base_family("Double Barrel III"), "double barrel");
        assert_eq!(gem_base_family("Efficiency IV"), "efficiency");
        assert_eq!(gem_base_family("Vitality"), "vitality");

        // Upgrade Rapid Attacks I -> Rapid Attacks II specifically on "Rapid Shot" via targetGroup!
        let sup_upg = call_json(
            &router,
            Method::POST,
            "/api/calc/skills",
            Some(json!({
                "parseGemRaw": "Item Class: Support Gems\nRarity: Gem\nRapid Attacks II\n--------\nSupport",
                "targetGroup": "Rapid Shot"
            })),
        )
        .await;
        assert_eq!(sup_upg["ok"], true);
        assert_eq!(sup_upg["parsedGem"]["groupIndex"], 0);
        let rs_gems = sup_upg["skills"][0]["gems"].as_array().unwrap();
        assert_eq!(rs_gems.len(), 2, "Rapid Attacks II must replace Rapid Attacks I in-place (not duplicate!)");
        assert!(
            rs_gems.iter().any(|g| g["name"] == "Rapid Attacks II"),
            "Expected Rapid Attacks II in Rapid Shot group, got {:?}",
            rs_gems
        );
        assert!(
            !rs_gems.iter().any(|g| g["name"] == "Rapid Attacks I"),
            "Old Rapid Attacks I must be replaced in-place"
        );

        // 15d. Rust-owned F6 Guided Sweep Engine: toggle ON, gear + dup + gem + PoB candidate + combat auto-pause!
        let scan_on = call_json(
            &router,
            Method::POST,
            "/api/action",
            Some(json!({ "action": "toggle_scan_mode", "value": true })),
        )
        .await;
        assert_eq!(scan_on["ok"], true);
        assert_eq!(scan_on["scanMode"], true);

        let boots_raw = "Item Class: Boots\nRarity: Rare\nWind Striders\nEmbossed Boots\n--------\n30% increased Movement Speed\n+65 to maximum Life\n";
        assert!(crate::log_parser::process_clipboard_text(&rt, boots_raw));
        assert!(rt.sweep_recalc_pending.load(Ordering::SeqCst));
        let hud_sweep = call_json(&router, Method::GET, "/api/hud", None).await;
        assert_eq!(hud_sweep["sweep"]["active"], true);
        assert_eq!(hud_sweep["sweep"]["lastEvent"]["kind"], "gear");
        assert_eq!(hud_sweep["sweep"]["lastEvent"]["slot"], "Boots");
        assert!(hud_sweep["pob"]["clearDps"].as_f64().unwrap_or(0.0) > 0.0);
        assert!(hud_sweep["pob"]["fireRes"].is_i64());
        assert!(hud_sweep["pob"]["spiritFree"].is_i64());

        // Duplicate copy during F6 scan emits kind: "dup" feedback!
        assert!(!crate::log_parser::process_clipboard_text(&rt, boots_raw));
        let hud_dup = call_json(&router, Method::GET, "/api/hud", None).await;
        assert_eq!(hud_dup["sweep"]["lastEvent"]["kind"], "dup");

        // PoB2 URL copied to clipboard stores candidate WITHOUT overwriting live.pob_import!
        assert!(!crate::log_parser::process_clipboard_text(&rt, "https://pobb.in/AbCdEf1234"));
        let sync_st = call_json(&router, Method::GET, "/api/sync/status", None).await;
        assert_eq!(sync_st["ok"], true);
        assert_eq!(sync_st["activeProfile"], "arc_v2_merc");
        assert_eq!(sync_st["clipboardPobCandidate"]["kind"], "url");
        assert_eq!(sync_st["clipboardPobCandidate"]["raw"], "https://pobb.in/AbCdEf1234");
        assert!(rt.live.read().unwrap().pob_import.is_none());

        let dism = call_json(&router, Method::POST, "/api/clipboard-pob/dismiss", None).await;
        assert_eq!(dism["ok"], true);
        assert!(rt.clipboard_pob_candidate.lock().unwrap().is_none());

        // Entering a combat zone via Client.txt auto-pauses F6 Scan Mode!
        let combat_log = "2026/04/10 14:00:00 12345 [INFO Client 1] : You have entered Jungle Ruins.\n";
        assert!(crate::log_parser::update_state_from_log_text(&rt, combat_log, false));
        assert!(!rt.hud.read().unwrap().scan_mode, "F6 Scan Mode must auto-pause in combat zone!");
        assert!(rt.hud.read().unwrap().toast_text.contains("auto-paused"));

        // 15e. Profile-aware v2.0 level-up alerts (ZERO stale v1.0 traps!) + live whisper queue pop-by-seq!
        let lvl_log = "2026/04/10 14:05:00 12345 [INFO Client 1] : Cnvert (Gemling Legionnaire) is now level 41\n\
                       2026/04/10 14:05:05 12345 [INFO Client 1] @From BuyerOne: Hi, I would like to buy your ring\n\
                       2026/04/10 14:05:08 12345 [INFO Client 1] @From BuyerTwo: Hi, I would like to buy your boots\n";
        assert!(crate::log_parser::update_state_from_log_text(&rt, lvl_log, false));
        let ms_body = rt.hud.read().unwrap().milestone_body.clone();
        assert!(ms_body.contains("Emergency Reload") && ms_body.contains("Cooldown Recovery I"));
        assert!(!ms_body.contains("Streamlined Rounds") && !ms_body.contains("Falcon Technique"));

        let wh_get = call_json(&router, Method::GET, "/api/whisper-bar", None).await;
        assert_eq!(wh_get["ok"], true);
        assert_eq!(wh_get["whispers"].as_array().map(|a| a.len()), Some(2));
        let first_seq = wh_get["whispers"][0]["seq"].as_u64().unwrap();
        let wh_pop = call_json(
            &router,
            Method::POST,
            "/api/whisper-bar",
            Some(json!({ "seq": first_seq })),
        )
        .await;
        assert_eq!(wh_pop["ok"], true);
        assert_eq!(wh_pop["remaining"], 1);
        let wh_get2 = call_json(&router, Method::GET, "/api/whisper-bar", None).await;
        assert_eq!(wh_get2["whispers"].as_array().map(|a| a.len()), Some(1));
        assert_eq!(wh_get2["whisper"]["from"], "BuyerTwo");

        // 15f. Single-source GET /api/gem-advice (ARC v2.0 + Freeform universal + POST /api/profile)
        let adv_arc = call_json(&router, Method::GET, "/api/gem-advice?kind=skill&tier=9&level=39", None).await;
        assert_eq!(adv_arc["ok"], true);
        assert_eq!(adv_arc["profile"], "arc_v2_merc");
        assert!(adv_arc["advice"].as_str().unwrap_or("").contains("Shockburst Shards"));
        assert!(adv_arc["advice"].as_str().unwrap_or("").contains("20%Q FIRST"));
        assert!(adv_arc["bossTip"].as_str().unwrap_or("").contains("Rapid Shot"));

        let prof_set = call_json(
            &router,
            Method::POST,
            "/api/profile",
            Some(json!({ "activeProfile": "freeform" })),
        )
        .await;
        assert_eq!(prof_set["ok"], true);
        assert_eq!(prof_set["activeProfile"], "freeform");

        let adv_free = call_json(&router, Method::GET, "/api/gem-advice?kind=support&tier=3&level=39", None).await;
        assert_eq!(adv_free["ok"], true);
        assert_eq!(adv_free["profile"], "freeform");
        assert!(adv_free["advice"].as_str().unwrap_or("").contains("Cost Multipliers"));
        let _ = call_json(&router, Method::POST, "/api/profile", Some(json!({ "activeProfile": null }))).await;

        // 15g. Official GGG OAuth endpoints (ToS guard rejects "pob", accepts valid ID, clean status/logout)
        let oa_st0 = call_json(&router, Method::GET, "/api/oauth/status", None).await;
        assert_eq!(oa_st0["ok"], true);
        assert_eq!(oa_st0["configured"], false);

        let oa_spoof = call_json(
            &router,
            Method::POST,
            "/api/oauth/config",
            Some(json!({ "clientId": "pob" })),
        )
        .await;
        assert_eq!(oa_spoof["ok"], false, "GGG ToS guard must reject spoofed client_id 'pob'!");

        let oa_ok = call_json(
            &router,
            Method::POST,
            "/api/oauth/config",
            Some(json!({ "clientId": "arc_overdrive_test_client" })),
        )
        .await;
        assert_eq!(oa_ok["ok"], true);
        assert_eq!(oa_ok["configured"], true);
        assert_eq!(oa_ok["clientId"], "arc_overdrive_test_client");

        let oa_out = call_json(&router, Method::POST, "/api/oauth/logout", None).await;
        assert_eq!(oa_out["ok"], true);

        // 15h. PoB2 Local Watcher + /api/pob/import-file + /api/import/character-json
        let watch_dir = tmp.join("watch_builds");
        let _ = std::fs::create_dir_all(&watch_dir);
        let sample_char_json = json!({
            "character": {
                "name": "JsonHero",
                "class": "Ranger",
                "league": "Conquerors of Wraeclast",
                "level": 55,
                "equipment": [],
                "passives": { "hashes": [] },
                "skills": []
            }
        });
        let char_json_path = watch_dir.join("poe_api_response.json");
        std::fs::write(&char_json_path, sample_char_json.to_string()).unwrap();

        let w_post = call_json(
            &router,
            Method::POST,
            "/api/pob/watcher",
            Some(json!({ "enabled": true, "customPath": watch_dir.to_string_lossy() })),
        )
        .await;
        assert_eq!(w_post["ok"], true);
        assert_eq!(w_post["enabled"], true);

        let imp_file = call_json(
            &router,
            Method::POST,
            "/api/pob/import-file",
            Some(json!({ "path": char_json_path.to_string_lossy() })),
        )
        .await;
        assert_eq!(imp_file["ok"], true, "import-file poe_api_response.json failed: {:?}", imp_file);
        assert_eq!(imp_file["name"], "JsonHero");
        assert_eq!(imp_file["level"], 55);

        // POST /api/pob-import routes GGG character JSON directly to import_character_json!
        let imp_direct = call_json(
            &router,
            Method::POST,
            "/api/pob-import",
            Some(json!({ "code": sample_char_json.to_string() })),
        )
        .await;
        assert_eq!(imp_direct["ok"], true);
        assert_eq!(imp_direct["engine"], "pob2-character-json");
        assert_eq!(imp_direct["name"], "JsonHero");

        // 15i. Pass 2 Remediation Regression Checks (CORS allowlist, Charm1/Jewel2-4 aliases, popup dynamic league fallback)
        assert!(is_allowed_local_cors_origin("tauri://localhost"));
        assert!(is_allowed_local_cors_origin("https://tauri.localhost"));
        assert!(is_allowed_local_cors_origin("http://tauri.localhost"));
        assert!(is_allowed_local_cors_origin("http://127.0.0.1"));
        assert!(is_allowed_local_cors_origin("http://localhost"));
        assert!(is_allowed_local_cors_origin("http://127.0.0.1:8765"));
        assert!(is_allowed_local_cors_origin("http://localhost:1420"));
        assert!(!is_allowed_local_cors_origin("https://evil.example.com"));
        assert!(!is_allowed_local_cors_origin("http://localhost.evil.com"));
        assert!(!is_allowed_local_cors_origin("http://127.0.0.1:8765@evil.com"));
        assert!(!is_allowed_local_cors_origin("http://localhost:0"));

        // P1-2: Legacy "Charms" key purged when writing "Charm1"; Jewel2-4 aliases purge stale spaced keys!
        {
            let mut lv = rt.live.write().unwrap();
            lv.equipped_gear.insert(
                "Charms".into(),
                json!({ "raw": "Item Class: Charms\nRarity: Magic\nOld Thawing Charm\n" }),
            );
            lv.equipped_gear.insert(
                "Jewel 2".into(),
                json!({ "raw": "Item Class: Jewels\nRarity: Rare\nOld Ruby\nRuby\n" }),
            );
        }
        let charm_out = equip_gear_sync(
            &rt,
            Some("Item Class: Charms\nRarity: Magic\nNew Thawing Charm\n"),
            Some("Charm1"),
            false,
            false,
        )
        .expect("Charm1 equip must succeed");
        assert_eq!(charm_out.slot, "Charm1");
        assert!(charm_out.prev_raw.contains("Old Thawing Charm"));
        {
            let lv = rt.live.read().unwrap();
            assert!(!lv.equipped_gear.contains_key("Charms"), "P1-2: stale Charms key must be purged on Charm1 equip");
            assert!(lv.equipped_gear.contains_key("Charm1"));
        }
        let j2_out = equip_gear_sync(
            &rt,
            Some("Item Class: Jewels\nRarity: Rare\nNew Emerald\nEmerald\n"),
            Some("Jewel 2"),
            false,
            false,
        )
        .expect("Jewel2 equip must succeed");
        assert_eq!(j2_out.slot, "Jewel2");
        assert!(j2_out.prev_raw.contains("Old Ruby"));
        {
            let lv = rt.live.read().unwrap();
            assert!(!lv.equipped_gear.contains_key("Jewel 2"), "P1-2: stale 'Jewel 2' key must be purged");
            assert!(lv.equipped_gear.contains_key("Jewel2"));
        }

        // P2: api_popup_item falls back to rt.active_league() when price_cache.league is empty!
        {
            if let Ok(mut pc) = rt.price_cache.write() {
                pc.league.clear();
                pc.loaded = false;
            }
            if let Ok(mut lg) = rt.active_league_cache.write() {
                *lg = Some("Dynamic Test League".to_string());
            }
        }
        let pop_res = call_json(&router, Method::GET, "/api/popup-item", None).await;
        assert_eq!(pop_res["league"], "Dynamic Test League");

        // =====================================================================
        // 16. Omen v7.0 Wave 2B End-to-End Integration Suite (All 6 Deliverables!)
        // =====================================================================

        // Warm price_cache deterministically so all pricing/craft/ROI tests run 100% offline!
        {
            let mut pc = rt.price_cache.write().unwrap();
            pc.loaded = true;
            pc.loaded_at = Some(Utc::now());
            pc.league = "Conquerors of Wraeclast".to_string();
            pc.divine_price = 300.0;
            pc.chaos_divine_price = 20.0;
            let entries = [
                ("Exalted Orb", "currency", 1.0),
                ("Greater Exalted Orb", "currency", 2.0),
                ("Perfect Exalted Orb", "currency", 6.0),
                ("Chaos Orb", "currency", 15.0),
                ("Divine Orb", "currency", 300.0),
                ("Omen of Homogenising Exaltation", "omen", 10.5),
                ("Omen of Sinistral Exaltation", "omen", 8.0),
                ("Omen of Dextral Exaltation", "omen", 8.0),
                ("Omen of Greater Exaltation", "omen", 5.0),
                ("Omen of Whittling", "omen", 25.0),
                ("Preserved Jawbone", "currency", 12.0),
                ("Waystone (Tier 15)", "waystone", 3.5),
            ];
            for (nm, cat, px) in entries {
                let rec = crate::state::PriceItemRecord {
                    name: nm.to_string(),
                    text: nm.to_string(),
                    current_price: px,
                    category_api_id: cat.to_string(),
                    icon_url: String::new(),
                    item_id: None,
                    chaos_price: (px / 15.0 * 100.0).round() / 100.0,
                    divine_price: (px / 300.0 * 1000.0).round() / 1000.0,
                    sparkline_7d: vec![px * 0.95, px * 0.98, px],
                    change_7d_pct: Some(5.3),
                    volume: Some(1200),
                    source: "poe2scout".to_string(),
                };
                pc.by_name.insert(nm.to_ascii_lowercase(), rec.clone());
                pc.by_text.insert(nm.to_ascii_lowercase(), rec);
            }
            pc.item_count = entries.len();
        }

        // 16a. Feature #1: POST /api/calc/craft-analysis (live currency pricing enrichment!) + /api/calc/craft-preview
        let craft_xbow = "Item Class: Crossbows\nRarity: Rare\nStorm Bolt\nIntricate Crossbow\n--------\nPhysical Damage: 85-160\nAttacks per Second: 1.65\n--------\nItem Level: 82\n--------\n{ Prefix Modifier \"Cruel\" (Tier: 2) — Damage, Physical }\n135(135-154)% increased Physical Damage\n{ Suffix Modifier \"of Celebration\" (Tier: 2) — Attack, Speed }\n22(20-22)% increased Attack Speed\n{ Suffix Modifier \"of the Fox\" (Tier: 3) — Attribute }\n+22(21-25) to Dexterity\n";
        let craft_res = call_json(
            &router,
            Method::POST,
            "/api/calc/craft-analysis",
            Some(json!({ "rawText": craft_xbow, "mode": "quick" })),
        )
        .await;
        assert_eq!(craft_res["ok"], true, "craft-analysis failed: {:?}", craft_res);
        assert_eq!(craft_res["craftable"], true);
        let actions = craft_res["actions"].as_array().expect("actions array");
        assert!(!actions.is_empty(), "craft-analysis must return craft actions");
        let exalt_act = actions
            .iter()
            .find(|a| {
                a["currencyItems"]
                    .as_array()
                    .map(|arr| arr.iter().any(|c| c == "Exalted Orb"))
                    .unwrap_or(false)
            })
            .expect("Exalted Orb craft action must exist");
        assert!(exalt_act["costEx"].as_f64().unwrap_or(0.0) >= 1.0, "costEx must be enriched: {:?}", exalt_act);
        assert!(exalt_act["costDiv"].as_f64().unwrap_or(0.0) > 0.0);
        assert!(exalt_act["priceBreakdown"].as_array().map(|a| !a.is_empty()).unwrap_or(false));

        let groups = craft_res["groups"].as_array().expect("groups array");
        assert!(!groups.is_empty());
        let first_mod_id = groups[0]["topModId"].as_str().unwrap_or("").to_string();
        let first_mod_text = groups[0]["topText"].as_str().unwrap_or("").to_string();
        let prev_res = call_json(
            &router,
            Method::POST,
            "/api/calc/craft-preview",
            Some(json!({
                "rawText": craft_xbow,
                "modId": first_mod_id,
                "modText": first_mod_text
            })),
        )
        .await;
        assert_eq!(prev_res["ok"], true, "craft-preview failed: {:?}", prev_res);

        // 16b. Feature #2: Waystone Profile, Interactive Regex, Evaluate + 90s ROI correlation
        let ws_prof = call_json(&router, Method::GET, "/api/waystone/profile", None).await;
        assert_eq!(ws_prof["ok"], true);
        assert_eq!(ws_prof["profile"]["mods"].as_array().map(|a| a.len()), Some(17));
        assert!(ws_prof["profile"]["waystoneRegex"]["charCount"].as_u64().unwrap_or(99) <= 50);
        assert_eq!(ws_prof["profile"]["waystoneRegex"]["valid"], true);

        let ws_upd = call_json(
            &router,
            Method::POST,
            "/api/waystone/profile",
            Some(json!({
                "preset": "strict_hc",
                "overrides": { "temp_chains": "brick" },
                "wantMods": ["pack_size"],
                "regexBudget": 50,
                "f10RegexSlots": [{ "name": "Boss Rush", "mode": "waystones", "text": "\"pack si\"" }]
            })),
        )
        .await;
        assert_eq!(ws_upd["ok"], true);
        assert_eq!(ws_upd["profile"]["preset"], "strict_hc");
        assert_eq!(ws_upd["f10RegexSlots"].as_array().map(|a| a.len()), Some(1));

        let ws_rx = call_json(
            &router,
            Method::POST,
            "/api/waystone/regex",
            Some(json!({ "mode": "waystones", "budget": 250 })),
        )
        .await;
        assert_eq!(ws_rx["ok"], true);
        assert_eq!(ws_rx["budget"], 250);
        assert_eq!(ws_rx["valid"], true);
        // Must NOT overwrite saved 50-char budget
        assert_eq!(rt.config.read().unwrap().waystone_profile.regex_budget, 50);

        let brick_ws = "Item Class: Waystones\nRarity: Rare\nDoom Spire\nWaystone (Tier 15)\n--------\nWaystone Tier: 15\nWaystone Drop Chance: +180%\nMonster Pack Size: +24%\n--------\nPlayers are Cursed with Temporal Chains\n";
        let ws_eval = call_json(
            &router,
            Method::POST,
            "/api/waystone/evaluate",
            Some(json!({ "rawText": brick_ws })),
        )
        .await;
        assert_eq!(ws_eval["ok"], true);
        assert_eq!(ws_eval["itemKind"], "waystone");
        assert_eq!(ws_eval["verdict"], "BRICK");
        assert_eq!(ws_eval["tier"], 15);
        assert!(
            rt.session_ledger.read().unwrap().pending_waystone.is_none(),
            "BRICK Waystones must NOT pollute pending_waystone ROI correlation!"
        );

        let safe_ws = "Item Class: Waystones\nRarity: Rare\nCalm Spire\nWaystone (Tier 15)\n--------\nWaystone Tier: 15\nWaystone Drop Chance: +180%\nMonster Pack Size: +24%\n--------\n24% increased Monster Pack Size\n";
        let safe_eval = call_json(
            &router,
            Method::POST,
            "/api/waystone/evaluate",
            Some(json!({ "rawText": safe_ws })),
        )
        .await;
        assert_eq!(safe_eval["ok"], true);
        assert_eq!(safe_eval["itemKind"], "waystone");
        assert_eq!(safe_eval["verdict"], "SAFE");
        assert_eq!(safe_eval["tier"], 15);
        assert!(
            rt.session_ledger.read().unwrap().pending_waystone.as_ref().map(|p| p.tier) == Some(15),
            "Inspecting a SAFE T15 Waystone must record pending_waystone for 90s ROI auto-correlation!"
        );

        let tablet_raw = "Item Class: Tablet\nRarity: Magic\nBreach Precursor Tablet\n--------\nUses Remaining: 10\n--------\n10% increased Quantity of Items found in your Maps\n";
        let tab_eval = call_json(
            &router,
            Method::POST,
            "/api/waystone/evaluate",
            Some(json!({ "rawText": tablet_raw })),
        )
        .await;
        assert_eq!(tab_eval["ok"], true);
        assert_eq!(tab_eval["itemKind"], "tablet");
        assert_eq!(tab_eval["isTablet"], true);

        // 16c. Phase 0 Context-Smart F10 (cycle_regex)
        {
            let mut lv = rt.live.write().unwrap();
            lv.character.level = 22;
            lv.character.vendor_check_pending = false;
            lv.location.zone = "Clearfell Encampment".to_string();
            lv.location.area_code = "G1_town".to_string();
        }
        rt.last_f10_press_ms.store(0, Ordering::SeqCst);
        let f10_1 = call_json(&router, Method::POST, "/api/action", Some(json!({ "action": "cycle_regex" }))).await;
        assert_eq!(f10_1["ok"], true);
        assert_eq!(f10_1["index"], 0, "Town < Lv65 first F10 must select Slot 0 (Vendor Regex)");
        assert!(f10_1["text"].as_str().unwrap().chars().count() <= 50);

        // Double-tap within 4s advances to Slot 1 (Safe Waystones), triple-tap to Slot 2 (Salvage)
        let f10_2 = call_json(&router, Method::POST, "/api/action", Some(json!({ "action": "cycle_regex" }))).await;
        assert_eq!(f10_2["index"], 1);
        let f10_3 = call_json(&router, Method::POST, "/api/action", Some(json!({ "action": "cycle_regex" }))).await;
        assert_eq!(f10_3["index"], 2);
        assert_eq!(f10_3["text"], "\"lity:|kets:\"");

        // Idle > 4s in Endgame Hideout (Lv 82, !vendor_pending) -> Slot 1 (Safe Waystones)
        {
            let mut lv = rt.live.write().unwrap();
            lv.character.level = 82;
            lv.character.vendor_check_pending = false;
            lv.location.zone = "Shoreline Hideout".to_string();
            lv.location.area_code = "HideoutShoreline".to_string();
        }
        rt.last_f10_press_ms.store(AppRuntime::now_ms() - 10_000, Ordering::SeqCst);
        let f10_end = call_json(&router, Method::POST, "/api/action", Some(json!({ "action": "cycle_regex" }))).await;
        assert_eq!(f10_end["index"], 1, "Hideout >= Lv65 idle F10 must select Slot 1 (Waystone Regex)");

        // With vendor_check_pending = true and idle > 4s -> resets to Slot 0 and clears flag!
        rt.live.write().unwrap().character.vendor_check_pending = true;
        rt.last_f10_press_ms.store(AppRuntime::now_ms() - 10_000, Ordering::SeqCst);
        let f10_vp = call_json(&router, Method::POST, "/api/action", Some(json!({ "action": "cycle_regex" }))).await;
        assert_eq!(f10_vp["index"], 0);
        assert!(!rt.live.read().unwrap().character.vendor_check_pending);

        // 16d. Feature #3: Economy Stack Pricing & Map ROI Ledger
        let px_stack = call_json(
            &router,
            Method::GET,
            "/api/price?name=Exalted%20Orb&rarity=Currency&itemClass=Stackable%20Currency&stack=14",
            None,
        )
        .await;
        assert_eq!(px_stack["found"], true);
        assert_eq!(px_stack["stackQty"], 14);
        assert_eq!(px_stack["stackEx"], 14.0);

        let econ_rates = call_json(&router, Method::GET, "/api/economy/rates?category=currency", None).await;
        assert_eq!(econ_rates["ok"], true);

        let drop_res = call_json(
            &router,
            Method::POST,
            "/api/roi/log-drop",
            Some(json!({ "itemName": "Divine Orb", "qty": 1, "source": "ctrl_d" })),
        )
        .await;
        assert_eq!(drop_res["ok"], true);
        assert_eq!(drop_res["drop"]["totalEx"], 300.0);
        let drop_id = drop_res["drop"]["id"].as_u64().unwrap();

        let stage_add = call_json(
            &router,
            Method::POST,
            "/api/roi/dump-stage",
            Some(json!({ "action": "add", "key": "chaos_10", "itemName": "Chaos Orb", "qty": 10 })),
        )
        .await;
        assert_eq!(stage_add["ok"], true);
        assert_eq!(stage_add["added"], true);

        let stage_commit = call_json(
            &router,
            Method::POST,
            "/api/roi/dump-stage",
            Some(json!({ "action": "commit" })),
        )
        .await;
        assert_eq!(stage_commit["ok"], true);
        assert_eq!(stage_commit["committedCount"], 1);
        assert_eq!(stage_commit["summary"]["totalLootEx"], 450.0);

        let cost_res = call_json(
            &router,
            Method::POST,
            "/api/roi/map-cost",
            Some(json!({ "costEx": 4.5, "setDefault": true })),
        )
        .await;
        assert_eq!(cost_res["ok"], true);
        assert_eq!(cost_res["defaultMapCostEx"], 4.5);

        let del_drop = call_json(&router, Method::DELETE, &format!("/api/roi/drop/{}", drop_id), None).await;
        assert_eq!(del_drop["ok"], true);
        assert_eq!(del_drop["removed"], true);
        assert_eq!(del_drop["summary"]["totalLootEx"], 150.0);

        let roi_sess = call_json(&router, Method::GET, "/api/roi/session", None).await;
        assert_eq!(roi_sess["ok"], true);
        assert_eq!(roi_sess["defaultMapCostEx"], 4.5);

        let roi_rst = call_json(&router, Method::POST, "/api/roi/reset-session", None).await;
        assert_eq!(roi_rst["ok"], true);
        assert_eq!(roi_rst["summary"]["totalLootEx"], 0.0);

        // 16e. Feature #4: Portable Community Guide Packs & Safe Chat Macros
        let g_list = call_json(&router, Method::GET, "/api/guides", None).await;
        assert_eq!(g_list["ok"], true);
        assert!(g_list["guides"].as_array().unwrap().iter().any(|g| g["id"] == BUNDLED_ARC_GUIDE_ID));

        let g_exp = call_json(
            &router,
            Method::POST,
            "/api/guides/export",
            Some(json!({ "name": "Exported Test Build", "author": "QA" })),
        )
        .await;
        assert_eq!(g_exp["ok"], true);
        assert_eq!(g_exp["guide"]["schemaVersion"], 1);
        assert!(g_exp["filename"].as_str().unwrap_or("").ends_with(".guide.json"));

        let custom_guide_json = json!({
            "schemaVersion": 1,
            "id": "ice_monk_test_pack",
            "name": "Ice Strike Monk Test",
            "author": "CommunityQA",
            "class": { "baseClass": "Monk", "ascendancy": "Invoker", "tags": ["Cold", "Quarterstaff"] },
            "tree": {
                "passives": [
                    { "id": "node_50986", "nodeId": 50986, "weaponSet": 0, "minLevel": 1, "maxLevel": 100, "note": "Monk Start Node" }
                ]
            },
            "gemAdvice": {
                "skill": [{ "maxLevel": 100, "text": "Cut Ice Strike + Tempest Bell first!" }]
            }
        });
        let g_imp = call_json(
            &router,
            Method::POST,
            "/api/guides/import",
            Some(json!({ "json": custom_guide_json.to_string(), "select": true })),
        )
        .await;
        assert_eq!(g_imp["ok"], true, "guide import failed: {:?}", g_imp);
        assert_eq!(g_imp["activeGuideId"], "ice_monk_test_pack");

        let g_act = call_json(&router, Method::GET, "/api/guides/active", None).await;
        assert_eq!(g_act["ok"], true);
        assert_eq!(g_act["guide"]["id"], "ice_monk_test_pack");

        // Active community guide powers Uncut Gem advice AND tree overlay!
        let g_gem = call_json(&router, Method::GET, "/api/gem-advice?kind=skill&level=50", None).await;
        assert_eq!(g_gem["ok"], true);
        assert_eq!(g_gem["guideId"], "ice_monk_test_pack");
        assert!(g_gem["advice"].as_str().unwrap_or("").contains("Ice Strike"));

        let g_tree = call_json(&router, Method::GET, "/api/tree", None).await;
        assert_eq!(g_tree["activeGuideId"], "ice_monk_test_pack");
        assert_eq!(g_tree["guidePassives"].as_array().map(|a| a.len()), Some(1));

        // Selecting null switches cleanly to freeform
        let g_sel_none = call_json(&router, Method::POST, "/api/guides/select", Some(json!({ "id": null }))).await;
        assert_eq!(g_sel_none["ok"], true);
        assert_eq!(g_sel_none["activeProfile"], "freeform");
        assert!(g_sel_none["activeGuideId"].is_null());

        // Deleting bundled guide fails; deleting custom guide succeeds!
        let g_del_bundled = call_json(&router, Method::DELETE, &format!("/api/guides/{}", BUNDLED_ARC_GUIDE_ID), None).await;
        assert_eq!(g_del_bundled["ok"], false);
        let g_del_user = call_json(&router, Method::DELETE, "/api/guides/ice_monk_test_pack", None).await;
        assert_eq!(g_del_user["ok"], true);

        // Chat Macros GET + POST validation guardrails
        let m_get = call_json(&router, Method::GET, "/api/macros", None).await;
        assert_eq!(m_get["ok"], true);
        assert_eq!(m_get["macros"].as_array().map(|a| a.len()), Some(8));

        let m_bad = call_json(
            &router,
            Method::POST,
            "/api/macros",
            Some(json!({
                "macros": [{
                    "id": "bad",
                    "label": "Bad",
                    "hotkey": "F1",
                    "template": "/remaining",
                    "enabled": true,
                    "builtin": false
                }]
            })),
        )
        .await;
        assert_eq!(m_bad["ok"], false, "Reserved F1 hotkey MUST be rejected");

        let m_bad_cmd = call_json(
            &router,
            Method::POST,
            "/api/macros",
            Some(json!({
                "macros": [{
                    "id": "bad_cmd",
                    "label": "Chain",
                    "hotkey": "F2",
                    "template": "/remaining; /deaths",
                    "enabled": true,
                    "builtin": false
                }]
            })),
        )
        .await;
        assert_eq!(m_bad_cmd["ok"], false, "Chained ';' command MUST be rejected");

        let mut valid_macros = chat_macros::default_chat_macros();
        valid_macros[1].enabled = true; // Enable F2 /remaining
        let m_ok = call_json(
            &router,
            Method::POST,
            "/api/macros",
            Some(json!({ "macros": valid_macros })),
        )
        .await;
        assert_eq!(m_ok["ok"], true);
        assert_eq!(m_ok["activeBindings"], 2);

        // 16f. Phase 0: mirrorToInspector, Charm/Jewel LRU rotation, pob_auto_watch_explicit, /api/config & /api/state
        let gear_len_before = rt.live.read().unwrap().equipped_gear.len();
        let cmp_mirror = call_json(
            &router,
            Method::POST,
            "/api/calc/compare",
            Some(json!({ "rawText": sample_gloves, "mirrorToInspector": true })),
        )
        .await;
        assert_eq!(cmp_mirror["ok"], true);
        {
            let lv = rt.live.read().unwrap();
            assert_eq!(lv.equipped_gear.len(), gear_len_before, "mirrorToInspector must NOT mutate equipped_gear");
            let eval_item = lv.last_evaluated_item.as_ref().expect("last_evaluated_item populated");
            assert_eq!(eval_item["mirroredFromCtrlD"], true);
            assert!(eval_item["raw"].as_str().unwrap_or("").contains("Idle Hands"));
        }

        // Charm & Jewel F6 sweep LRU rotation when all slots are occupied!
        for n in 1..=3 {
            let _ = equip_gear_sync(
                &rt,
                Some(&format!("Item Class: Charms\nRarity: Magic\nSeed Charm {}\n", n)),
                Some(&format!("Charm{}", n)),
                false,
                true,
            )
            .unwrap();
        }
        rt.sweep_charm_cursor.store(0, Ordering::SeqCst);
        let c_rot1 = equip_gear_sync(&rt, Some("Item Class: Charms\nRarity: Magic\nRot Charm A\n"), None, false, true).unwrap();
        let c_rot2 = equip_gear_sync(&rt, Some("Item Class: Charms\nRarity: Magic\nRot Charm B\n"), None, false, true).unwrap();
        let c_rot3 = equip_gear_sync(&rt, Some("Item Class: Charms\nRarity: Magic\nRot Charm C\n"), None, false, true).unwrap();
        let c_rot4 = equip_gear_sync(&rt, Some("Item Class: Charms\nRarity: Magic\nRot Charm D\n"), None, false, true).unwrap();
        assert_eq!((c_rot1.slot.as_str(), c_rot2.slot.as_str(), c_rot3.slot.as_str(), c_rot4.slot.as_str()), ("Charm1", "Charm2", "Charm3", "Charm1"));

        for n in 1..=4 {
            let _ = equip_gear_sync(
                &rt,
                Some(&format!("Item Class: Jewels\nRarity: Rare\nSeed Jewel {}\nRuby\n", n)),
                Some(&format!("Jewel{}", n)),
                false,
                true,
            )
            .unwrap();
        }
        rt.sweep_jewel_cursor.store(0, Ordering::SeqCst);
        let j_rot1 = equip_gear_sync(&rt, Some("Item Class: Jewels\nRarity: Rare\nRot J1\nRuby\n"), None, false, true).unwrap();
        let j_rot2 = equip_gear_sync(&rt, Some("Item Class: Jewels\nRarity: Rare\nRot J2\nRuby\n"), None, false, true).unwrap();
        let j_rot3 = equip_gear_sync(&rt, Some("Item Class: Jewels\nRarity: Rare\nRot J3\nRuby\n"), None, false, true).unwrap();
        let j_rot4 = equip_gear_sync(&rt, Some("Item Class: Jewels\nRarity: Rare\nRot J4\nRuby\n"), None, false, true).unwrap();
        let j_rot5 = equip_gear_sync(&rt, Some("Item Class: Jewels\nRarity: Rare\nRot J5\nRuby\n"), None, false, true).unwrap();
        assert_eq!(
            (j_rot1.slot.as_str(), j_rot2.slot.as_str(), j_rot3.slot.as_str(), j_rot4.slot.as_str(), j_rot5.slot.as_str()),
            ("Jewel1", "Jewel2", "Jewel3", "Jewel4", "Jewel1")
        );

        // pob_auto_watch_explicit flag persisted when user toggles watcher
        let w_off = call_json(&router, Method::POST, "/api/pob/watcher", Some(json!({ "enabled": false }))).await;
        assert_eq!(w_off["ok"], true);
        assert_eq!(w_off["enabled"], false);
        assert_eq!(w_off["explicit"], true);
        assert!(rt.config.read().unwrap().pob_auto_watch_explicit);

        // /api/config & /api/state include activeGuideId, waystoneProfile, defaultMapCostEx
        let cfg_get = call_json(&router, Method::GET, "/api/config", None).await;
        assert_eq!(cfg_get["ok"], true);
        assert!(cfg_get.get("activeGuideId").is_some());
        assert!(cfg_get["waystoneProfile"].is_object());
        assert_eq!(cfg_get["defaultMapCostEx"], 4.5);

        let st_v7 = call_json(&router, Method::GET, "/api/state", None).await;
        assert_eq!(st_v7["activeProfile"], "freeform");
        assert!(st_v7.get("activeGuideId").is_some());
        assert!(st_v7["waystoneProfile"].is_object());
        assert_eq!(st_v7["defaultMapCostEx"], 4.5);

        engine.shutdown();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn v720_multiclass_dehardcoding_and_1_0_api_regressions() {
        let tmp = std::env::temp_dir().join(format!(
            "omen-v720-api-test-{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&tmp);
        let engine = crate::pob_engine::PoBEngineHandle::spawn(Some(tmp.join("no-bundle")));
        let rt: SharedRuntime = std::sync::Arc::new(AppRuntime {
            paths: crate::state::AppPaths {
                app_data_dir: tmp.clone(),
                resource_dir: tmp.clone(),
                poe2_docs_dir: tmp.clone(),
                build_planner_dir: tmp.clone(),
                ini_path: tmp.join("ini"),
                overrides_path: tmp.join("overrides.filter"),
                config_path: tmp.join("config.json"),
                state_path: tmp.join("state.json"),
            },
            client_log: std::sync::RwLock::new(None),
            config: std::sync::RwLock::new(crate::state::AppConfig::default()),
            live: std::sync::RwLock::new(crate::state::LiveState::default()),
            hud: std::sync::RwLock::new(crate::state::HudState::default()),
            price_cache: std::sync::RwLock::new(crate::state::PriceCache::default()),
            pending_actions: std::sync::Mutex::new(Vec::new()),
            browser_clip_queue: std::sync::Mutex::new(Vec::new()),
            parser_ctx: std::sync::Mutex::new(crate::state::LogParserContext::default()),
            last_written_sig: std::sync::Mutex::new(String::new()),
            regex_index: std::sync::atomic::AtomicUsize::new(0),
            api_port: std::sync::atomic::AtomicU16::new(8765),
            last_browser_hud_ms: std::sync::atomic::AtomicI64::new(0),
            popup_item_raw: std::sync::RwLock::new(None),
            active_whisper: std::sync::RwLock::new(None),
            whisper_seq: std::sync::atomic::AtomicU64::new(0),
            ctrl_d_in_flight: std::sync::atomic::AtomicBool::new(false),
            last_ctrl_d_clip_seq: std::sync::atomic::AtomicU32::new(0),
            node_names: once_cell::sync::OnceCell::new(),
            http_client: reqwest::Client::new(),
            pob_engine: engine.clone(),
            pob_config: std::sync::RwLock::new(None),
            tree_atlas_cache: std::sync::RwLock::new(None),
            last_scanned_skill_group: std::sync::RwLock::new(None),
            fresh_skill_scan: std::sync::atomic::AtomicBool::new(false),
            state_rev: std::sync::atomic::AtomicU64::new(0),
            sweep_seq: std::sync::atomic::AtomicU64::new(0),
            sweep_last_event: std::sync::Mutex::new(None),
            sweep_recalc_pending: std::sync::atomic::AtomicBool::new(false),
            sweep_last_capture_ms: std::sync::atomic::AtomicU64::new(0),
            clipboard_pob_candidate: std::sync::Mutex::new(None),
            whisper_queue: std::sync::Mutex::new(Vec::new()),
            active_league_cache: std::sync::RwLock::new(None),
            oauth_pending_login: std::sync::Mutex::new(None),
            pob_watcher: std::sync::Mutex::new(
                crate::pob_watcher::PobWatcherState::new_custom_only(),
            ),
            clip_hash_reset_pending: std::sync::atomic::AtomicBool::new(false),
            sweep_ring_toggle: std::sync::atomic::AtomicBool::new(false),
            last_scanned_skill_sockets: std::sync::atomic::AtomicU32::new(0),
            session_ledger: std::sync::RwLock::new(crate::roi_tracker::SessionLedger::default()),
            active_guide: std::sync::RwLock::new(None),
            macro_registry: crate::win32_bridge::new_dynamic_macro_registry(),
            macro_cooldowns: std::sync::Mutex::new(chat_macros::MacroCooldownTracker::new()),
            last_f10_press_ms: std::sync::atomic::AtomicI64::new(0),
            sweep_charm_cursor: std::sync::atomic::AtomicUsize::new(0),
            sweep_jewel_cursor: std::sync::atomic::AtomicUsize::new(0),
        });
        let router = build_router(rt.clone());

        // 1. Fresh freeform install: load_active_build returns ok:false and /api/tree strips ARC overlay!
        let bld = call_json(&router, Method::GET, "/api/build", None).await;
        assert_eq!(bld["ok"], false);
        let tree_free = call_json(&router, Method::GET, "/api/tree", None).await;
        assert_eq!(tree_free["buildName"], "");
        assert_eq!(tree_free["mainCount"], 0);
        assert!(tree_free.get("bisAnoint").is_none() || tree_free["bisAnoint"].is_null());
        if let Some(nodes) = tree_free["nodes"].as_array() {
            assert!(
                nodes.iter().all(|n| n.get("build").is_none()),
                "Freeform /api/tree must NEVER stamp ARC build nodes!"
            );
        }

        // 2. merge_guide_overlay_into_atlas with active_guide=None & active_build=None clears all ARC metadata
        let synth_atlas = crate::pob_engine::PobTreeAtlas {
            ok: true,
            full_atlas: true,
            tree_version: "1_0".into(),
            min_x: 0.0,
            max_x: 100.0,
            min_y: 0.0,
            max_y: 100.0,
            build_name: "Stale".into(),
            main_count: 101,
            ws1_count: 19,
            ws2_count: 20,
            asc_count: 8,
            bis_anoint: Some(json!({ "name": "Crushing Verdict" })),
            merc_start_key: String::new(),
            gemling_start_key: String::new(),
            classes: vec![],
            nodes: vec![crate::pob_engine::PobTreeNode {
                key: "50986".into(),
                id: "mercenary_start".into(),
                name: "Mercenary".into(),
                kind: "start".into(),
                asc: String::new(),
                classes_start: vec!["Mercenary".into()],
                x: 0.0,
                y: 0.0,
                stats: vec![],
                recipe: vec![],
                glyph: String::new(),
                group: String::new(),
                switch_options: None,
                build: Some(json!({ "order": 1 })),
            }],
            edges: vec![],
            groups: vec![],
            export_ms: 0,
            error: None,
        };
        let static_arc = include_bytes!("../resources/poe2_build_tree.json");
        let clean_atlas = merge_guide_overlay_into_atlas(synth_atlas, static_arc, None, None);
        assert!(clean_atlas.build_name.is_empty());
        assert_eq!(clean_atlas.main_count, 0);
        assert_eq!(clean_atlas.ws1_count, 0);
        assert_eq!(clean_atlas.ws2_count, 0);
        assert_eq!(clean_atlas.asc_count, 0);
        assert!(clean_atlas.bis_anoint.is_none());
        assert!(clean_atlas.nodes[0].build.is_none());

        // 3. active_class_and_weapon does NOT treat PoB2's boot placeholder "Mercenary" as user class
        {
            let mut lv = rt.live.write().unwrap();
            lv.character.class.clear();
            lv.pob_import = None;
            lv.pob_calc = Some(crate::pob_engine::PobCharacterSheet {
                class_name: "Mercenary".into(),
                ascendancy_name: String::new(),
                level: 1,
                tree_version: "1_0".into(),
                allocated_passives: 0,
                allocated_ascendancy: 0,
                clear_skill_name: String::new(),
                boss_skill_name: None,
                boss_dps: None,
                boss_dps_single_frag: None,
                boss_pulse_dps: None,
                boss_proj_count: None,
                boss_dps_merged: None,
                metrics: Default::default(),
                equipped_slots: Default::default(),
                active_slots: Vec::new(),
                weapon_2_locked: false,
                skills: Vec::new(),
                config: Default::default(),
                sync_ms: 0,
            });
        }
        let (acls, _) = active_class_and_weapon(&rt);
        assert!(acls.is_empty(), "Must not leak PoB2 boot placeholder Mercenary, got {acls}");

        // 4. api_gem_advice: 0/0 Spirit does NOT fire 0-Headroom warning!
        let gem0 = call_json(&router, Method::GET, "/api/gem-advice?kind=skill&level=5", None).await;
        assert_eq!(gem0["ok"], true);
        assert!(
            !gem0["warning"].as_str().unwrap_or("").contains("0-Headroom"),
            "0/0 Spirit must NOT trigger bogus 0-Headroom warning, got {:?}",
            gem0["warning"]
        );

        // 5. F6 Guided Sweep HUD dynamically includes Weapon 2 when !weapon_2_locked & gates equipped_xbow to Mercenary
        {
            let mut lv = rt.live.write().unwrap();
            lv.character.class = "Witch".into();
            lv.equipped_xbow = Some(json!({ "name": "Stale Xbow", "raw": "Item Class: Crossbows\nRarity: Rare\nStale Xbow\n" }));
        }
        let sheet_unlocked = rt.live.read().unwrap().pob_calc.clone();
        let sweep = build_hud_sweep_payload(&rt, true, sheet_unlocked.as_ref());
        let sweep_slots = sweep["slots"].as_array().unwrap();
        assert!(sweep_slots.iter().any(|s| s["key"] == "Weapon 2"), "Unlocked offhand must show Weapon 2 in F6 Sweep");
        let w1_slot = sweep_slots.iter().find(|s| s["key"] == "Weapon 1").unwrap();
        assert_eq!(w1_slot["filled"], false, "Non-Mercenary must NOT fall back to stale equipped_xbow");

        // 6. equip_gear_sync: 2H weapon clears incompatible Weapon2, Bow keeps Quiver, 1.0 slots work cleanly!
        let focus = "Item Class: Foci\nRarity: Rare\nArcane Orb\nTwig Focus\n--------\nEnergy Shield: 30\n";
        let quiver = "Item Class: Quivers\nRarity: Rare\nKeen Quiver\nBroadhead Quiver\n--------\nAdds 4 to 8 Physical Damage to Attacks\n";
        let bow = "Item Class: Bows\nRarity: Rare\nWind Arc\nDualstring Bow\n--------\nPhysical Damage: 30-60\n";
        let trap = "Item Class: Traps\nRarity: Rare\nIron Snare\nBasket Trap\n--------\nPhysical Damage: 20-40\n";
        let _ = equip_gear_sync(&rt, Some(focus), None, false, false).unwrap();
        assert!(rt.live.read().unwrap().equipped_gear.contains_key("Weapon2"));
        // Equipping 2H Trap clears Focus in Weapon2!
        let trap_out = equip_gear_sync(&rt, Some(trap), None, false, false).unwrap();
        assert_eq!(trap_out.slot, "Weapon");
        assert!(!rt.live.read().unwrap().equipped_gear.contains_key("Weapon2"), "2H Trap must clear incompatible Focus");
        // Equipping Quiver then Bow KEEPS Quiver!
        let _ = equip_gear_sync(&rt, Some(quiver), None, false, false).unwrap();
        let _ = equip_gear_sync(&rt, Some(bow), None, false, false).unwrap();
        assert!(rt.live.read().unwrap().equipped_gear.contains_key("Weapon2"), "Bow must KEEP Quiver in Weapon2");
        // Equipping Focus then Bow CLEARS Focus!
        let _ = equip_gear_sync(&rt, Some(focus), None, false, false).unwrap();
        let _ = equip_gear_sync(&rt, Some(bow), None, false, false).unwrap();
        assert!(!rt.live.read().unwrap().equipped_gear.contains_key("Weapon2"), "Bow must CLEAR Focus in Weapon2");
        // Transcendent Arm, Transcendent Leg, Prospero's Coin, Charm 4..6, Jewel 5!
        let arm_out = equip_gear_sync(&rt, Some("Item Class: Transcendent Limbs\nRarity: Magic\nCombat Arm\n"), None, false, false).unwrap();
        assert_eq!(arm_out.slot, "Arm1");
        let leg_out = equip_gear_sync(&rt, Some("Item Class: Transcendent Limbs\nRarity: Magic\nSprinters Leg\n"), None, false, false).unwrap();
        assert_eq!(leg_out.slot, "Leg1");
        let coin_out = equip_gear_sync(&rt, Some("Item Class: Prospero's Coins\nRarity: Normal\nProspero's Coin\n"), None, false, false).unwrap();
        assert_eq!(coin_out.slot, "Prospero's Coin 1");
        let c6_out = equip_gear_sync(&rt, Some("Item Class: Charms\nRarity: Magic\nThawing Charm\n"), Some("Charm 6"), false, false).unwrap();
        assert_eq!(c6_out.slot, "Charm6");
        let j5_out = equip_gear_sync(&rt, Some("Item Class: Jewels\nRarity: Rare\nRuby\n"), Some("Jewel 5"), false, false).unwrap();
        assert_eq!(j5_out.slot, "Jewel5");

        // 7. is_market_fit_ok enforces all 7 structured blocker flags cleanly!
        let base_ok = PobSlotDelta { verdict: "UPGRADE".into(), ..Default::default() };
        assert!(is_market_fit_ok(&base_ok, false));
        let mut d = base_ok.clone(); d.has_level_blocker = true;
        assert!(!is_market_fit_ok(&d, false));
        assert!(is_market_fit_ok(&d, true));
        let mut d = base_ok.clone(); d.has_attr_blocker = true;
        assert!(!is_market_fit_ok(&d, true));
        let mut d = base_ok.clone(); d.has_spirit_blocker = true;
        assert!(!is_market_fit_ok(&d, true));
        let mut d = base_ok.clone(); d.breaks_resist_cap = true;
        assert!(!is_market_fit_ok(&d, true));
        let mut d = base_ok.clone(); d.unequips_offhand = true;
        assert!(!is_market_fit_ok(&d, true));
        let mut d = base_ok.clone(); d.disables_main_skill = true;
        assert!(!is_market_fit_ok(&d, true));
        let mut d = base_ok.clone(); d.verdict = "BLOCKED".into();
        assert!(!is_market_fit_ok(&d, false));

        // 8. extract_raw_item_mod_lines skips 1.0 metadata & match_wanted_mods strips (rune)/(mutated)/(augmented)
        let raw_10 = "Item Class: Shields\nRarity: Rare\nAegis\nTower Shield\n--------\nRunic Ward: 120\nChance to Block: 28%\n--------\nCharm Slots: 2\n--------\nChaos Damage: 10-20\n--------\nTalisman Tier: 3\n--------\n+75 to maximum Life (mutated)\n+30% to Cold Resistance (rune) (augmented)\nDesecrated Prefix\nSanctified\nTwice Corrupted\nBonded: Yes\n";
        let extracted = extract_raw_item_mod_lines(raw_10);
        assert_eq!(extracted.len(), 2, "Expected only the 2 real mod lines, got {:?}", extracted);
        let (cnt, _) = match_wanted_mods_on_lines(
            &extracted,
            &[
                ShopperWantedMod { stat_id: "explicit.stat_3299347043".into(), label: "Life".into(), min: None, max: None, raw_term: "life".into() },
                ShopperWantedMod { stat_id: "explicit.stat_4220027924".into(), label: "Cold Res".into(), min: None, max: None, raw_term: "cold res".into() },
            ],
            "armour.shield",
        );
        assert_eq!(cnt, 2, "Both (mutated) and (rune) (augmented) mod lines must match cleanly");

        // 9. sanitize_skill_groups strips PoE 2 1.0 default attacks
        let sanitized = sanitize_skill_groups(vec![
            PobSkillGroupInput {
                label: String::new(), role: String::new(), enabled: true, include_in_full_dps: false, weapon_set: 0,
                gems: vec![PobGemInput { name: "Sword Slash".into(), ..Default::default() }],
            },
            PobSkillGroupInput {
                label: String::new(), role: String::new(), enabled: true, include_in_full_dps: false, weapon_set: 0,
                gems: vec![PobGemInput { name: "Dagger Stab".into(), ..Default::default() }],
            },
            PobSkillGroupInput {
                label: String::new(), role: String::new(), enabled: true, include_in_full_dps: false, weapon_set: 0,
                gems: vec![PobGemInput { name: "Spear Throw".into(), ..Default::default() }],
            },
            PobSkillGroupInput {
                label: String::new(), role: String::new(), enabled: true, include_in_full_dps: false, weapon_set: 0,
                gems: vec![PobGemInput { name: "Ice Strike".into(), ..Default::default() }],
            },
        ]);
        assert_eq!(sanitized.len(), 1);
        assert_eq!(sanitized[0].gems[0].name, "Ice Strike");

        // 10. Pass-3 regressions: Warstaff->Quarterstaff, keystone-unlocked offhands, is_market_fit_ok fallback blockers, api_gem_advice imported guide!
        {
            let mut lv = rt.live.write().unwrap();
            if let Some(ref mut sh) = lv.pob_calc {
                sh.weapon_2_locked = false;
                sh.equipped_slots.insert(
                    "Weapon 1".into(),
                    crate::pob_engine::PobEquippedSlotSummary {
                        name: "Storm Pillar".into(),
                        base_name: "Gothic Quarterstaff".into(),
                        rarity: "RARE".into(),
                        item_level: 70,
                        item_type: "Staff".into(),
                        sub_type: "Warstaff".into(),
                        sockets: 0,
                        runes: Vec::new(),
                    },
                );
            }
        }
        let (_, wep_warstaff) = active_class_and_weapon(&rt);
        assert_eq!(wep_warstaff.as_deref(), Some("Quarterstaff"));
        {
            let mut lv = rt.live.write().unwrap();
            if let Some(ref mut sh) = lv.pob_calc {
                if let Some(sl) = sh.equipped_slots.get_mut("Weapon 1") {
                    sl.sub_type.clear();
                }
            }
            lv.equipped_gear.insert(
                "Weapon".into(),
                json!({ "itemClass": "Quarterstaves", "name": "Storm Pillar" }),
            );
        }
        let (_, wep_ic_qstaff) = active_class_and_weapon(&rt);
        assert_eq!(wep_ic_qstaff.as_deref(), Some("Quarterstaff"));

        // Keystone-unlocked 2H pairings preserved when !weapon_2_locked
        let staff = "Item Class: Staves\nRarity: Rare\nRunic Rod\nAshen Staff\n--------\n";
        let talisman = "Item Class: Talismans\nRarity: Rare\nPrimal Claw\nBear Talisman\n--------\n";
        let sceptre = "Item Class: Sceptres\nRarity: Rare\nBone Sceptre\nRattling Sceptre\n--------\n";
        let wand = "Item Class: Wands\nRarity: Rare\nSpark Wand\nAttuned Wand\n--------\n";
        let mace2h = "Item Class: Two Hand Maces\nRarity: Rare\nTitan Maul\nFelled Greatclub\n--------\n";
        let shield = "Item Class: Tower Shields\nRarity: Rare\nIron Bulwark\nSplintered Tower Shield\n--------\n";
        let _ = equip_gear_sync(&rt, Some(focus), None, false, false).unwrap();
        let _ = equip_gear_sync(&rt, Some(staff), None, false, false).unwrap();
        assert!(rt.live.read().unwrap().equipped_gear.contains_key("Weapon2"), "Staves + Focus must be preserved when !weapon_2_locked");
        let _ = equip_gear_sync(&rt, Some(sceptre), Some("Weapon2"), false, false).unwrap();
        let _ = equip_gear_sync(&rt, Some(talisman), None, false, false).unwrap();
        assert!(rt.live.read().unwrap().equipped_gear.contains_key("Weapon2"), "Talismans + Sceptre must be preserved when !weapon_2_locked");
        let _ = equip_gear_sync(&rt, Some(wand), Some("Weapon2"), false, false).unwrap();
        let _ = equip_gear_sync(&rt, Some(bow), None, false, false).unwrap();
        assert!(rt.live.read().unwrap().equipped_gear.contains_key("Weapon2"), "Bows + Wand must be preserved when !weapon_2_locked");
        let _ = equip_gear_sync(&rt, Some(shield), Some("Weapon2"), false, false).unwrap();
        let _ = equip_gear_sync(&rt, Some(mace2h), None, false, false).unwrap();
        assert!(rt.live.read().unwrap().equipped_gear.contains_key("Weapon2"), "2H Martial + Shield must be preserved when !weapon_2_locked");

        // is_market_fit_ok blocks Limit-1, Unreserved-Life-0, Cannot equip, and Breaks X Resistance even with allow_upcoming_level=true
        for warn_msg in [
            "Limited to 1 — already equipped in Ring 1",
            "Cannot survive: Unreserved Life drops to 0",
            "Cannot equip: short -15 Int for this item",
            "Breaks Fire Resistance cap (75% -> 45%)",
        ] {
            let mut bad = PobSlotDelta {
                verdict: "BLOCKED".into(),
                has_level_blocker: true,
                warnings: vec![warn_msg.to_string()],
                ..Default::default()
            };
            assert!(
                !is_market_fit_ok(&bad, true),
                "allow_upcoming_level must NEVER pass warning: {warn_msg}"
            );
            bad.verdict = "UPGRADE".into();
            assert!(
                !is_market_fit_ok(&bad, true),
                "warning fallback must block even non-BLOCKED verdict: {warn_msg}"
            );
        }

        // api_gem_advice retains custom non-ARC guide for "imported" but clears for "freeform" (and clears bundled ARC on "imported")
        let custom_guide = json!({
            "schemaVersion": 1,
            "id": "custom_pass3_witch",
            "name": "Custom Witch Guide",
            "author": "QA",
            "class": { "baseClass": "Witch", "ascendancy": "Infernalist", "tags": ["Minions"] },
            "gemAdvice": {
                "skill": [{ "maxLevel": 100, "text": "Custom Witch skill tip" }],
                "spirit": [{ "maxLevel": 100, "text": "Custom Witch spirit tip" }],
                "support": [{ "maxLevel": 100, "text": "Custom Witch support tip" }],
                "bossTip": [{ "maxLevel": 100, "text": "Custom Witch boss tip" }]
            }
        });
        let imp_g = call_json(
            &router,
            Method::POST,
            "/api/guides/import",
            Some(json!({ "json": custom_guide.to_string(), "select": true })),
        )
        .await;
        assert_eq!(imp_g["ok"], true);
        let ga_imp = call_json(&router, Method::GET, "/api/gem-advice?kind=skill&level=25&profile=imported", None).await;
        assert_eq!(ga_imp["guideId"], "custom_pass3_witch");
        assert!(ga_imp["skill"].as_str().unwrap_or("").contains("Custom Witch skill tip"));
        let ga_free = call_json(&router, Method::GET, "/api/gem-advice?kind=skill&level=25&profile=freeform", None).await;
        assert!(ga_free["guideId"].is_null());
        // Bundled ARC guide must NOT leak onto an imported character!
        {
            let gdir = crate::paths::guides_dir(&rt.paths);
            if let Some(arc_pack) = crate::guide_pack::GuideRegistry::load_by_id(BUNDLED_ARC_GUIDE_ID, &gdir) {
                if let Ok(mut ag) = rt.active_guide.write() {
                    *ag = Some(arc_pack);
                }
            }
        }
        let ga_imp_arc = call_json(&router, Method::GET, "/api/gem-advice?kind=skill&level=25&profile=imported", None).await;
        assert!(ga_imp_arc["guideId"].is_null(), "Bundled ARC guide must NOT leak onto profile=imported");

        engine.shutdown();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn remediation_b_send_chat_craft_handoff_roi_fraction_and_guide_export_ascendancy() {
        let tmp = std::env::temp_dir().join(format!(
            "omen-remediation-b-test-{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&tmp);
        let engine = crate::pob_engine::PoBEngineHandle::spawn(Some(tmp.join("no-bundle")));
        let rt: SharedRuntime = std::sync::Arc::new(AppRuntime {
            paths: crate::state::AppPaths {
                app_data_dir: tmp.clone(),
                resource_dir: tmp.clone(),
                poe2_docs_dir: tmp.clone(),
                build_planner_dir: tmp.clone(),
                ini_path: tmp.join("ini"),
                overrides_path: tmp.join("overrides.filter"),
                config_path: tmp.join("config.json"),
                state_path: tmp.join("state.json"),
            },
            client_log: std::sync::RwLock::new(None),
            config: std::sync::RwLock::new(crate::state::AppConfig::default()),
            live: std::sync::RwLock::new(crate::state::LiveState::default()),
            hud: std::sync::RwLock::new(crate::state::HudState::default()),
            price_cache: std::sync::RwLock::new(crate::state::PriceCache::default()),
            pending_actions: std::sync::Mutex::new(Vec::new()),
            browser_clip_queue: std::sync::Mutex::new(Vec::new()),
            parser_ctx: std::sync::Mutex::new(crate::state::LogParserContext::default()),
            last_written_sig: std::sync::Mutex::new(String::new()),
            regex_index: std::sync::atomic::AtomicUsize::new(0),
            api_port: std::sync::atomic::AtomicU16::new(8765),
            last_browser_hud_ms: std::sync::atomic::AtomicI64::new(0),
            popup_item_raw: std::sync::RwLock::new(None),
            active_whisper: std::sync::RwLock::new(None),
            whisper_seq: std::sync::atomic::AtomicU64::new(0),
            ctrl_d_in_flight: std::sync::atomic::AtomicBool::new(false),
            last_ctrl_d_clip_seq: std::sync::atomic::AtomicU32::new(0),
            node_names: once_cell::sync::OnceCell::new(),
            http_client: reqwest::Client::new(),
            pob_engine: engine.clone(),
            pob_config: std::sync::RwLock::new(None),
            tree_atlas_cache: std::sync::RwLock::new(None),
            last_scanned_skill_group: std::sync::RwLock::new(None),
            fresh_skill_scan: std::sync::atomic::AtomicBool::new(false),
            state_rev: std::sync::atomic::AtomicU64::new(0),
            sweep_seq: std::sync::atomic::AtomicU64::new(0),
            sweep_last_event: std::sync::Mutex::new(None),
            sweep_recalc_pending: std::sync::atomic::AtomicBool::new(false),
            sweep_last_capture_ms: std::sync::atomic::AtomicU64::new(0),
            clipboard_pob_candidate: std::sync::Mutex::new(None),
            whisper_queue: std::sync::Mutex::new(Vec::new()),
            active_league_cache: std::sync::RwLock::new(None),
            oauth_pending_login: std::sync::Mutex::new(None),
            pob_watcher: std::sync::Mutex::new(
                crate::pob_watcher::PobWatcherState::new_custom_only(),
            ),
            clip_hash_reset_pending: std::sync::atomic::AtomicBool::new(false),
            sweep_ring_toggle: std::sync::atomic::AtomicBool::new(false),
            last_scanned_skill_sockets: std::sync::atomic::AtomicU32::new(0),
            session_ledger: std::sync::RwLock::new(crate::roi_tracker::SessionLedger::default()),
            active_guide: std::sync::RwLock::new(None),
            macro_registry: crate::win32_bridge::new_dynamic_macro_registry(),
            macro_cooldowns: std::sync::Mutex::new(chat_macros::MacroCooldownTracker::new()),
            last_f10_press_ms: std::sync::atomic::AtomicI64::new(0),
            sweep_charm_cursor: std::sync::atomic::AtomicUsize::new(0),
            sweep_jewel_cursor: std::sync::atomic::AtomicUsize::new(0),
        });
        let router = build_router(rt.clone());

        // 1. GET /api/state exposes activeProfile (clean universal freeform on fresh install)
        let st = call_json(&router, Method::GET, "/api/state", None).await;
        assert_eq!(st["activeProfile"], "freeform");

        // 2. POST /api/action open_craft_lab queues into GET /api/actions
        let act_res = call_json(
            &router,
            Method::POST,
            "/api/action",
            Some(json!({
                "action": "open_craft_lab",
                "rawText": "Item Class: Crossbows\nRarity: Rare\nTest Bow\n",
                "slotName": "Weapon 1",
                "focus": false
            })),
        )
        .await;
        assert_eq!(act_res["ok"], true);
        let acts = call_json(&router, Method::GET, "/api/actions", None).await;
        let arr = acts["actions"].as_array().expect("actions array");
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0]["action"], "open_craft_lab");
        assert_eq!(arr[0]["slotName"], "Weapon 1");
        assert!(arr[0]["rawText"].as_str().unwrap_or("").contains("Test Bow"));

        // 3. POST /api/send-chat validates commands and enforces >= 600ms cooldown
        let bad_global = call_json(
            &router,
            Method::POST,
            "/api/send-chat",
            Some(json!({ "command": "/global 1 buy gold" })),
        )
        .await;
        assert_eq!(bad_global["ok"], false);
        assert!(bad_global["error"].as_str().unwrap_or("").contains("allowlist"));

        let bad_chain = call_json(
            &router,
            Method::POST,
            "/api/send-chat",
            Some(json!({ "command": "@Buyer hi; /kick me" })),
        )
        .await;
        assert_eq!(bad_chain["ok"], false);

        // First valid command passes validation and records __send_chat__ cooldown
        let first_ok_cmd = call_json(
            &router,
            Method::POST,
            "/api/send-chat",
            Some(json!({ "command": "/invite BuyerOne" })),
        )
        .await;
        assert!(
            first_ok_cmd.get("cooldownRemainingMs").is_none(),
            "First valid command must not be throttled: {:?}",
            first_ok_cmd
        );

        // Immediate second valid command MUST hit >= 600ms cooldown
        let throttled = call_json(
            &router,
            Method::POST,
            "/api/send-chat",
            Some(json!({ "command": "@BuyerOne Thanks, GL!" })),
        )
        .await;
        assert_eq!(throttled["ok"], false);
        assert!(throttled["cooldownRemainingMs"].as_u64().unwrap_or(0) > 0);

        // 4. resolve_drop_unit_ex derives exact unrounded 1.20 / 300 = 0.004 Ex when qty > 1 & totalEx supplied
        let derived_unit = resolve_drop_unit_ex(&rt, "Breach Splinter", 300, Some(0.01), Some(1.20));
        assert!(
            (derived_unit - 0.004).abs() < 1e-9,
            "Expected exact 0.004 unit_ex for 300x = 1.20 Ex, got {}",
            derived_unit
        );

        // 5. POST /api/guides/export reads ascendClassName from live.pob_import when pob_calc is None
        {
            let mut lv = rt.live.write().unwrap();
            lv.character.class = "Witch".to_string();
            lv.pob_calc = None;
            lv.pob_import = Some(json!({
                "className": "Witch",
                "ascendClassName": "Infernalist"
            }));
        }
        let exp = call_json(
            &router,
            Method::POST,
            "/api/guides/export",
            Some(json!({ "name": "Demon Form Starter", "author": "QA" })),
        )
        .await;
        assert_eq!(exp["ok"], true);
        assert_eq!(exp["guide"]["class"]["ascendancy"], "Infernalist");

        // 6. POST /api/roi/map-cost skips saving ledger when updated == false (no active/matching run)
        let ledger_file = crate::paths::ledger_path(&rt.paths);
        assert!(!ledger_file.exists());
        let no_upd = call_json(
            &router,
            Method::POST,
            "/api/roi/map-cost",
            Some(json!({ "runId": 99999, "costEx": 3.0, "setDefault": false })),
        )
        .await;
        assert_eq!(no_upd["ok"], true);
        assert_eq!(no_upd["updated"], false);
        assert!(!ledger_file.exists(), "Unchanged map-cost must NOT write session ledger to disk");

        // 7. POST /api/pob-target decodes target PoB2 XML read-only WITHOUT touching live.pob_import!
        let target_xml = r#"<PathOfBuilding2><Build level="72" className="Witch" ascendClassName="Infernalist"/><Tree activeSpec="1"><Spec title="Minion Endgame" nodes="101,102,103,104"/></Tree></PathOfBuilding2>"#;
        let t_res = call_json(
            &router,
            Method::POST,
            "/api/pob-target",
            Some(json!({ "code": target_xml })),
        )
        .await;
        assert_eq!(t_res["ok"], true, "POST /api/pob-target failed: {t_res}");
        assert_eq!(t_res["className"], "Witch");
        assert_eq!(t_res["nodeCount"], 4);
        {
            let lv = rt.live.read().unwrap();
            assert!(lv.target_pob_import.is_some());
            assert_eq!(
                lv.pob_import.as_ref().and_then(|v| v["className"].as_str()),
                Some("Witch"),
                "Existing live.pob_import must stay intact"
            );
        }
        let t_clr = call_json(
            &router,
            Method::POST,
            "/api/pob-target",
            Some(json!({ "clear": true })),
        )
        .await;
        assert_eq!(t_clr["ok"], true);
        assert_eq!(t_clr["cleared"], true);
        assert!(rt.live.read().unwrap().target_pob_import.is_none());

        // 8. v7.0.4: Custom community guide pack (Witch/Infernalist with "asc_*" node IDs) accurately separates
        // main vs ascendancy passives in merge_guide_overlay_into_atlas AND survives POST /api/profile("imported")!
        let inf_guide_json = json!({
            "schemaVersion": 1,
            "id": "infernalist_v704_test",
            "name": "Infernalist Spectre Test",
            "author": "QA",
            "class": { "baseClass": "Witch", "ascendancy": "Infernalist", "tags": ["Minions"] },
            "tree": {
                "bisAnoint": { "name": "Warlord Leader", "oils": ["Fear", "Fear", "Paranoia"] },
                "passives": [
                    { "id": "witch_n4739", "nodeId": 4739, "weaponSet": 0, "minLevel": 1, "maxLevel": 100, "note": "Main 1" },
                    { "id": "witch_n51184", "nodeId": 51184, "weaponSet": 0, "minLevel": 3, "maxLevel": 100, "note": "Raw Destruction" },
                    { "id": "asc_life_1", "nodeId": 7793, "weaponSet": 0, "minLevel": 22, "maxLevel": 100, "note": "Small Life" },
                    { "id": "asc_altered_flesh", "nodeId": 18348, "weaponSet": 0, "minLevel": 22, "maxLevel": 100, "note": "Altered Flesh" }
                ]
            }
        });
        let inf_imp = call_json(
            &router,
            Method::POST,
            "/api/guides/import",
            Some(json!({ "json": inf_guide_json.to_string(), "select": true })),
        )
        .await;
        assert_eq!(inf_imp["ok"], true, "Infernalist guide import failed: {inf_imp}");
        assert_eq!(inf_imp["activeGuideId"], "infernalist_v704_test");

        // Importing a character profile MUST NOT wipe the active custom guide pack!
        let prof_imp = call_json(
            &router,
            Method::POST,
            "/api/profile",
            Some(json!({ "activeProfile": "imported" })),
        )
        .await;
        assert_eq!(prof_imp["ok"], true);
        assert_eq!(
            prof_imp["activeGuideId"], "infernalist_v704_test",
            "Importing a character must preserve active custom guide pack"
        );

        // Verify merge_guide_overlay_into_atlas separates main_count=2 and asc_count=2 with isAsc=true on asc nodes
        let synth_atlas = crate::pob_engine::PobTreeAtlas {
            ok: true,
            full_atlas: true,
            tree_version: "0_4".into(),
            min_x: 0.0,
            max_x: 100.0,
            min_y: 0.0,
            max_y: 100.0,
            build_name: String::new(),
            main_count: 0,
            ws1_count: 0,
            ws2_count: 0,
            asc_count: 0,
            bis_anoint: None,
            merc_start_key: String::new(),
            gemling_start_key: String::new(),
            classes: vec![],
            nodes: vec![
                crate::pob_engine::PobTreeNode {
                    key: "4739".into(), id: "witch_4739".into(), name: "Minion Dmg".into(),
                    kind: "small".into(), asc: String::new(), classes_start: vec![],
                    x: 0.0, y: 0.0, stats: vec![], recipe: vec![],
                    glyph: String::new(), group: String::new(), switch_options: None, build: None,
                },
                crate::pob_engine::PobTreeNode {
                    key: "51184".into(), id: "witch_51184".into(), name: "Raw Destruction".into(),
                    kind: "notable".into(), asc: String::new(), classes_start: vec![],
                    x: 10.0, y: 0.0, stats: vec![], recipe: vec![],
                    glyph: String::new(), group: String::new(), switch_options: None, build: None,
                },
                crate::pob_engine::PobTreeNode {
                    key: "7793".into(), id: "inf_7793".into(), name: "Maximum Life".into(),
                    kind: "small".into(), asc: "Infernalist".into(), classes_start: vec![],
                    x: 0.0, y: 10.0, stats: vec![], recipe: vec![],
                    glyph: String::new(), group: String::new(), switch_options: None, build: None,
                },
                crate::pob_engine::PobTreeNode {
                    key: "18348".into(), id: "inf_18348".into(), name: "Altered Flesh".into(),
                    kind: "notable".into(), asc: "Infernalist".into(), classes_start: vec![],
                    x: 10.0, y: 10.0, stats: vec![], recipe: vec![],
                    glyph: String::new(), group: String::new(), switch_options: None, build: None,
                },
            ],
            edges: vec![],
            groups: vec![],
            export_ms: 0,
            error: None,
        };
        let pack = rt.active_guide_clone().expect("active custom guide loaded");
        let merged = merge_guide_overlay_into_atlas(synth_atlas, b"{}", None, Some(&pack));
        assert_eq!(merged.main_count, 2, "Expected 2 main passives");
        assert_eq!(merged.asc_count, 2, "Expected 2 ascendancy passives");
        let n_main = merged.nodes.iter().find(|n| n.key == "51184").unwrap();
        assert_eq!(n_main.build.as_ref().unwrap()["isAsc"], false);
        assert_eq!(n_main.build.as_ref().unwrap()["order"], 2);
        let n_asc = merged.nodes.iter().find(|n| n.key == "18348").unwrap();
        assert_eq!(n_asc.build.as_ref().unwrap()["isAsc"], true);
        assert_eq!(n_asc.build.as_ref().unwrap()["order"], 2);
        assert_eq!(merged.bis_anoint.as_ref().unwrap()["name"], "Warlord Leader");

        engine.shutdown();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn v740_market_slots_advisor_pricing_f10_unpin_and_league_override() {
        // 1. normalize_market_slot accepts Jewel, Flask, Charm & Weapon Swap cleanly
        assert_eq!(normalize_market_slot(Some("jewel")).unwrap(), "Jewel");
        assert_eq!(normalize_market_slot(Some("Jewels")).unwrap(), "Jewel");
        assert_eq!(normalize_market_slot(Some("Jewel 26725")).unwrap(), "Jewel 26725");
        assert_eq!(normalize_market_slot(Some("flask")).unwrap(), "Flask 1");
        assert_eq!(normalize_market_slot(Some("Flask 2")).unwrap(), "Flask 2");
        assert_eq!(normalize_market_slot(Some("charm")).unwrap(), "Charm 1");
        assert_eq!(normalize_market_slot(Some("Charm 3")).unwrap(), "Charm 3");
        assert_eq!(normalize_market_slot(Some("weapon swap")).unwrap(), "Weapon 1 Swap");
        assert_eq!(normalize_market_slot(Some("Weapon 2 Swap")).unwrap(), "Weapon 2 Swap");

        // 2. Live PriceCache enrichment on Runes & Anoints (with Distilled / Liquid / bare Emotions!)
        let mut pc = crate::state::PriceCache::default();
        pc.loaded = true;
        pc.divine_price = 300.0;
        let mk = |name: &str, px: f64| crate::state::PriceItemRecord {
            name: name.to_string(),
            text: name.to_string(),
            current_price: px,
            category_api_id: "currency".to_string(),
            icon_url: String::new(),
            item_id: None,
            chaos_price: px / 15.0,
            divine_price: px / 300.0,
            sparkline_7d: Vec::new(),
            change_7d_pct: None,
            volume: Some(50),
            source: "poe2scout".to_string(),
        };
        pc.by_name.insert("greater iron rune".into(), mk("Greater Iron Rune", 12.0));
        pc.by_name.insert("concentrated liquid isolation".into(), mk("Concentrated Liquid Isolation", 300.0));
        pc.by_name.insert("liquid despair".into(), mk("Liquid Despair", 20.0));
        pc.by_name.insert("distilled fear".into(), mk("Distilled Fear", 80.0));

        let mut rune_adv = PobRuneAdvisorResult {
            error: None,
            mode: "dps".into(),
            evaluated_count: 1,
            recommendations: vec![crate::pob_engine::PobRuneRecommendation {
                slot_name: "Weapon 1".into(),
                equipped_name: "Crossbow".into(),
                rune_name: "Greater Iron Rune".into(),
                augment_type: "Rune".into(),
                level_req: 50,
                mod_summary: "25% increased Physical Damage".into(),
                is_empty_socket: true,
                needs_artificer_orb: false,
                replaces_rune: None,
                clear_dps_pct: 6.0,
                boss_dps_pct: None,
                ehp_pct: 0.0,
                worst_max_hit_delta: 0,
                composite_score: 6.0,
                mana_warning: None,
                cost_ex: None,
                cost_div: None,
                gain_per_exalt: None,
                trade_url: None,
            }],
            calc_ms: 5,
            cached: false,
        };
        enrich_rune_recommendations(&mut rune_adv, &pc, "Conquerors of Wraeclast");
        let rr = &rune_adv.recommendations[0];
        assert_eq!(rr.cost_ex, Some(12.0));
        assert_eq!(rr.cost_div, Some(0.04));
        assert_eq!(rr.gain_per_exalt, Some(0.5));
        assert!(rr.trade_url.as_deref().unwrap_or("").contains("trade2/search/poe2/Conquerors"));

        let mut anoint_adv = PobAnointRankResult {
            error: None,
            mode: "dps".into(),
            evaluated_count: 1,
            recommendations: vec![crate::pob_engine::PobAnointRecommendation {
                node_id: 55,
                name: "Test Notable".into(),
                stats: vec!["+15% Damage".into()],
                recipe: vec![
                    "Distilled Fear".into(),
                    "Despair".into(),
                    "Liquid Isolation".into(),
                ],
                clear_dps_pct: 10.0,
                boss_dps_pct: None,
                ehp_pct: 0.0,
                worst_max_hit_delta: 0,
                composite_score: 10.0,
                mana_warning: None,
                cost_ex: None,
                cost_div: None,
                gain_per_exalt: None,
                trade_url: None,
            }],
            calc_ms: 5,
            cached: false,
        };
        enrich_anoint_recommendations(&mut anoint_adv, &pc, "Conquerors of Wraeclast");
        let ar = &anoint_adv.recommendations[0];
        assert_eq!(ar.cost_ex, Some(400.0)); // 80 + 20 + 300
        assert_eq!(ar.cost_div, Some(1.333));
        assert_eq!(ar.gain_per_exalt, Some(0.03)); // 10.0 / 400.0 = 0.025 -> rounded 0.03
        assert!(ar.trade_url.as_deref().unwrap_or("").contains("Concentrated"));

        // 3. HTTP endpoints: POST /api/waystone/f10-pin (pin, removeIndex, clearAll) + POST /api/league override
        let tmp = std::env::temp_dir().join(format!(
            "omen-v740-http-test-{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&tmp).expect("mkdir");
        let engine = crate::pob_engine::PoBEngineHandle::spawn(Some(tmp.join("no-bundle")));
        let rt = std::sync::Arc::new(crate::state::AppRuntime {
            paths: crate::state::AppPaths {
                app_data_dir: tmp.clone(),
                resource_dir: tmp.clone(),
                poe2_docs_dir: tmp.clone(),
                build_planner_dir: tmp.clone(),
                ini_path: tmp.join("ini.ini"),
                overrides_path: tmp.join("ov.filter"),
                config_path: tmp.join("config.json"),
                state_path: tmp.join("state.json"),
            },
            client_log: std::sync::RwLock::new(None),
            config: std::sync::RwLock::new(crate::state::AppConfig::default()),
            live: std::sync::RwLock::new(crate::state::LiveState::default()),
            hud: std::sync::RwLock::new(crate::state::HudState::default()),
            price_cache: std::sync::RwLock::new(pc),
            pending_actions: std::sync::Mutex::new(Vec::new()),
            browser_clip_queue: std::sync::Mutex::new(Vec::new()),
            parser_ctx: std::sync::Mutex::new(crate::state::LogParserContext::default()),
            last_written_sig: std::sync::Mutex::new(String::new()),
            regex_index: std::sync::atomic::AtomicUsize::new(0),
            api_port: std::sync::atomic::AtomicU16::new(8765),
            last_browser_hud_ms: std::sync::atomic::AtomicI64::new(0),
            popup_item_raw: std::sync::RwLock::new(None),
            active_whisper: std::sync::RwLock::new(None),
            whisper_seq: std::sync::atomic::AtomicU64::new(0),
            ctrl_d_in_flight: std::sync::atomic::AtomicBool::new(false),
            last_ctrl_d_clip_seq: std::sync::atomic::AtomicU32::new(0),
            node_names: once_cell::sync::OnceCell::new(),
            http_client: reqwest::Client::new(),
            pob_engine: engine.clone(),
            pob_config: std::sync::RwLock::new(None),
            tree_atlas_cache: std::sync::RwLock::new(None),
            last_scanned_skill_group: std::sync::RwLock::new(None),
            fresh_skill_scan: std::sync::atomic::AtomicBool::new(false),
            state_rev: std::sync::atomic::AtomicU64::new(0),
            sweep_seq: std::sync::atomic::AtomicU64::new(0),
            sweep_last_event: std::sync::Mutex::new(None),
            sweep_recalc_pending: std::sync::atomic::AtomicBool::new(false),
            sweep_last_capture_ms: std::sync::atomic::AtomicU64::new(0),
            clipboard_pob_candidate: std::sync::Mutex::new(None),
            whisper_queue: std::sync::Mutex::new(Vec::new()),
            active_league_cache: std::sync::RwLock::new(Some("Conquerors of Wraeclast".into())),
            oauth_pending_login: std::sync::Mutex::new(None),
            pob_watcher: std::sync::Mutex::new(
                crate::pob_watcher::PobWatcherState::new_custom_only(),
            ),
            clip_hash_reset_pending: std::sync::atomic::AtomicBool::new(false),
            sweep_ring_toggle: std::sync::atomic::AtomicBool::new(false),
            last_scanned_skill_sockets: std::sync::atomic::AtomicU32::new(0),
            session_ledger: std::sync::RwLock::new(crate::roi_tracker::SessionLedger::default()),
            active_guide: std::sync::RwLock::new(None),
            macro_registry: crate::win32_bridge::new_dynamic_macro_registry(),
            macro_cooldowns: std::sync::Mutex::new(chat_macros::MacroCooldownTracker::new()),
            last_f10_press_ms: std::sync::atomic::AtomicI64::new(0),
            sweep_charm_cursor: std::sync::atomic::AtomicUsize::new(0),
            sweep_jewel_cursor: std::sync::atomic::AtomicUsize::new(0),
        });
        let router = build_router(rt.clone());

        // Pin two F10 slots, unpin index 0, then clearAll
        let pin1 = call_json(
            &router,
            Method::POST,
            "/api/waystone/f10-pin",
            Some(json!({ "name": "Map Safe", "mode": "waystones", "text": "\"!temp\"" })),
        )
        .await;
        assert_eq!(pin1["ok"], true);
        assert_eq!(pin1["f10RegexSlots"].as_array().map(|a| a.len()), Some(1));

        let pin2 = call_json(
            &router,
            Method::POST,
            "/api/waystone/f10-pin",
            Some(json!({ "name": "Vendor", "mode": "vendor", "text": "\"move\"" })),
        )
        .await;
        assert_eq!(pin2["f10RegexSlots"].as_array().map(|a| a.len()), Some(2));

        let unpin = call_json(
            &router,
            Method::POST,
            "/api/waystone/f10-pin",
            Some(json!({ "removeIndex": 0 })),
        )
        .await;
        assert_eq!(unpin["ok"], true);
        assert_eq!(unpin["f10RegexSlots"].as_array().map(|a| a.len()), Some(1));
        assert_eq!(unpin["f10RegexSlots"][0]["name"], "Vendor");

        let cleared = call_json(
            &router,
            Method::POST,
            "/api/waystone/f10-pin",
            Some(json!({ "clearAll": true })),
        )
        .await;
        assert_eq!(cleared["ok"], true);
        assert_eq!(cleared["f10RegexSlots"].as_array().map(|a| a.len()), Some(0));

        // POST /api/league sets override, persists config, invalidates price_cache, updates live.league
        let set_lg = call_json(
            &router,
            Method::POST,
            "/api/league",
            Some(json!({ "league": "Standard" })),
        )
        .await;
        assert_eq!(set_lg["ok"], true);
        assert_eq!(set_lg["league"], "Standard");
        assert_eq!(set_lg["leagueOverride"], "Standard");
        assert_eq!(rt.active_league(), "Standard");
        assert_eq!(rt.live.read().unwrap().league, "Standard");
        assert!(!rt.price_cache.read().unwrap().loaded);
        let cfg_disk: crate::state::AppConfig =
            serde_json::from_str(&std::fs::read_to_string(&rt.paths.config_path).unwrap())
                .unwrap();
        assert_eq!(cfg_disk.league_override.as_deref(), Some("Standard"));

        // POST /api/league with "auto" clears override and restores auto-detected league
        let auto_lg = call_json(
            &router,
            Method::POST,
            "/api/league",
            Some(json!({ "league": "auto" })),
        )
        .await;
        assert_eq!(auto_lg["ok"], true);
        assert_eq!(auto_lg["league"], "Conquerors of Wraeclast");
        assert!(auto_lg["leagueOverride"].is_null());

        // Check /api/status uses CARGO_PKG_VERSION
        let status = call_json(&router, Method::GET, "/api/status", None).await;
        assert_eq!(
            status["version"],
            concat!(env!("CARGO_PKG_VERSION"), "-omen-pob2")
        );

        // Verify fallback PoE 2 league list includes SC/HC/SSF/HC SSF + Standard/Hardcore
        let fb_leagues = build_fallback_poe2_leagues("Conquerors of Wraeclast");
        assert_eq!(
            fb_leagues,
            vec![
                "Conquerors of Wraeclast",
                "Hardcore Conquerors of Wraeclast",
                "SSF Conquerors of Wraeclast",
                "HC SSF Conquerors of Wraeclast",
                "Standard",
                "Hardcore",
            ]
        );

        // Verify POST /api/overrides propagates write IO errors instead of silently ignoring
        std::fs::create_dir_all(&rt.paths.overrides_path).expect("create dir at overrides_path to trigger write error");
        let ov_err = call_json(
            &router,
            Method::POST,
            "/api/overrides",
            Some(json!({ "tieredAndCrafting": true, "humanRhoaV2": false })),
        )
        .await;
        assert_eq!(ov_err["ok"], false, "IO error on overrides write must return ok:false");
        assert!(ov_err["error"].as_str().map(|s| !s.is_empty()).unwrap_or(false));

        engine.shutdown();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn v800_copy_text_price_history_and_art_proxy_ssrf_guard() {
        let tmp = std::env::temp_dir().join(format!(
            "omen-v800-http-test-{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&tmp).expect("mkdir");
        let engine = crate::pob_engine::PoBEngineHandle::spawn(Some(tmp.join("no-bundle")));
        let rt: SharedRuntime = std::sync::Arc::new(crate::state::AppRuntime {
            paths: crate::state::AppPaths {
                app_data_dir: tmp.clone(),
                resource_dir: tmp.clone(),
                poe2_docs_dir: tmp.clone(),
                build_planner_dir: tmp.clone(),
                ini_path: tmp.join("ini.ini"),
                overrides_path: tmp.join("ov.filter"),
                config_path: tmp.join("config.json"),
                state_path: tmp.join("state.json"),
            },
            client_log: std::sync::RwLock::new(None),
            config: std::sync::RwLock::new(crate::state::AppConfig::default()),
            live: std::sync::RwLock::new(crate::state::LiveState::default()),
            hud: std::sync::RwLock::new(crate::state::HudState::default()),
            price_cache: std::sync::RwLock::new(crate::state::PriceCache::default()),
            pending_actions: std::sync::Mutex::new(Vec::new()),
            browser_clip_queue: std::sync::Mutex::new(Vec::new()),
            parser_ctx: std::sync::Mutex::new(crate::state::LogParserContext::default()),
            last_written_sig: std::sync::Mutex::new(String::new()),
            regex_index: std::sync::atomic::AtomicUsize::new(0),
            api_port: std::sync::atomic::AtomicU16::new(8765),
            last_browser_hud_ms: std::sync::atomic::AtomicI64::new(0),
            popup_item_raw: std::sync::RwLock::new(None),
            active_whisper: std::sync::RwLock::new(None),
            whisper_seq: std::sync::atomic::AtomicU64::new(0),
            ctrl_d_in_flight: std::sync::atomic::AtomicBool::new(false),
            last_ctrl_d_clip_seq: std::sync::atomic::AtomicU32::new(0),
            node_names: once_cell::sync::OnceCell::new(),
            http_client: reqwest::Client::new(),
            pob_engine: engine.clone(),
            pob_config: std::sync::RwLock::new(None),
            tree_atlas_cache: std::sync::RwLock::new(None),
            last_scanned_skill_group: std::sync::RwLock::new(None),
            fresh_skill_scan: std::sync::atomic::AtomicBool::new(false),
            state_rev: std::sync::atomic::AtomicU64::new(0),
            sweep_seq: std::sync::atomic::AtomicU64::new(0),
            sweep_last_event: std::sync::Mutex::new(None),
            sweep_recalc_pending: std::sync::atomic::AtomicBool::new(false),
            sweep_last_capture_ms: std::sync::atomic::AtomicU64::new(0),
            clipboard_pob_candidate: std::sync::Mutex::new(None),
            whisper_queue: std::sync::Mutex::new(Vec::new()),
            active_league_cache: std::sync::RwLock::new(Some("Conquerors of Wraeclast".into())),
            oauth_pending_login: std::sync::Mutex::new(None),
            pob_watcher: std::sync::Mutex::new(
                crate::pob_watcher::PobWatcherState::new_custom_only(),
            ),
            clip_hash_reset_pending: std::sync::atomic::AtomicBool::new(false),
            sweep_ring_toggle: std::sync::atomic::AtomicBool::new(false),
            last_scanned_skill_sockets: std::sync::atomic::AtomicU32::new(0),
            session_ledger: std::sync::RwLock::new(crate::roi_tracker::SessionLedger::default()),
            active_guide: std::sync::RwLock::new(None),
            macro_registry: crate::win32_bridge::new_dynamic_macro_registry(),
            macro_cooldowns: std::sync::Mutex::new(chat_macros::MacroCooldownTracker::new()),
            last_f10_press_ms: std::sync::atomic::AtomicI64::new(0),
            sweep_charm_cursor: std::sync::atomic::AtomicUsize::new(0),
            sweep_jewel_cursor: std::sync::atomic::AtomicUsize::new(0),
        });
        let router = build_router(rt.clone());

        use axum::body::Body;
        use axum::http::Request;
        use http_body_util::BodyExt;
        use tower::ServiceExt;

        // 1. POST /api/copy-text: strips \r/\n/control chars, rejects empty and > 256 chars with 400,
        //    and returns either 200 { ok: true, copied } (interactive desktop) or 500 { ok: false } (headless WinStation).
        assert_eq!(
            sanitize_copy_text("  ~b/o 15 exalted\r\n\x07 "),
            Ok("~b/o 15 exalted".to_string())
        );
        let ok_req = Request::builder()
            .method(Method::POST)
            .uri("/api/copy-text")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "text": "  ~b/o 15 exalted\r\n\x07 " }).to_string()))
            .unwrap();
        let ok_resp = router.clone().oneshot(ok_req).await.unwrap();
        let ok_status = ok_resp.status();
        let ok_body: Value = serde_json::from_slice(
            &ok_resp.into_body().collect().await.unwrap().to_bytes(),
        )
        .unwrap();
        if ok_status == StatusCode::OK {
            assert_eq!(ok_body["ok"], true);
            assert_eq!(ok_body["copied"], "~b/o 15 exalted");
        } else {
            assert_eq!(ok_status, StatusCode::INTERNAL_SERVER_ERROR);
            assert_eq!(ok_body["ok"], false);
            assert_eq!(ok_body["error"], "Clipboard write failed");
        }

        let empty_req = Request::builder()
            .method(Method::POST)
            .uri("/api/copy-text")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "text": "  \r\n  " }).to_string()))
            .unwrap();
        let empty_resp = router.clone().oneshot(empty_req).await.unwrap();
        assert_eq!(empty_resp.status(), StatusCode::BAD_REQUEST);

        let long_req = Request::builder()
            .method(Method::POST)
            .uri("/api/copy-text")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "text": "a".repeat(257) }).to_string()))
            .unwrap();
        let long_resp = router.clone().oneshot(long_req).await.unwrap();
        assert_eq!(long_resp.status(), StatusCode::BAD_REQUEST);

        // 2. GET /api/price-history: newest-first, merges compare + price check, caps at 40 entries
        rt.record_price_history(PriceHistoryEntry {
            id: "cmp-1".into(),
            ts_ms: 1000,
            name: "Doom Siege".into(),
            base_name: "Bombard Crossbow".into(),
            rarity: "RARE".into(),
            slot_name: "Weapon 1".into(),
            verdict: "UPGRADE".into(),
            clear_dps_pct: 14.2,
            ehp_pct: 2.1,
            trade_url: "https://www.pathofexile.com/trade2/search/poe2/test".into(),
            ..Default::default()
        });
        rt.record_price_history(PriceHistoryEntry {
            id: "pc-1".into(),
            ts_ms: 2000,
            name: "Doom Siege".into(),
            base_name: "Bombard Crossbow".into(),
            rarity: "RARE".into(),
            fast_ex: Some(12.0),
            fair_ex: Some(15.0),
            high_ex: Some(20.0),
            fair_display: Some("15 ex".into()),
            confidence: Some("high".into()),
            fair_tag: Some("~b/o 15 exalted".into()),
            listing_count: 8,
            ..Default::default()
        });
        let ph1 = call_json(&router, Method::GET, "/api/price-history", None).await;
        assert_eq!(ph1["ok"], true);
        let items = ph1["items"].as_array().unwrap();
        assert_eq!(items.len(), 1, "Same item compare + price check must merge cleanly");
        assert_eq!(items[0]["verdict"], "UPGRADE");
        assert_eq!(items[0]["fairEx"], 15.0);
        assert_eq!(items[0]["fairTag"], "~b/o 15 exalted");
        assert_eq!(items[0]["listingCount"], 8);

        for i in 0..45 {
            rt.record_price_history(PriceHistoryEntry {
                id: format!("item-{i}"),
                ts_ms: 3000 + i as i64,
                name: format!("Item {i}"),
                base_name: "Sapphire Ring".into(),
                rarity: "RARE".into(),
                ..Default::default()
            });
        }
        let ph_cap = call_json(&router, Method::GET, "/api/price-history", None).await;
        let cap_items = ph_cap["items"].as_array().unwrap();
        assert_eq!(cap_items.len(), 40, "Price history must cap strictly at 40 entries");
        assert_eq!(cap_items[0]["name"], "Item 44", "Price history must be newest-first");

        // 3. GET /api/art/proxy: strict SSRF allowlist rejection (ALL disallowed URLs -> 400!)
        for bad_url in [
            "http://127.0.0.1/x.png",
            "http://localhost:8765/api/state.png",
            "https://evil.com/x.png",
            "https://web.poecdn.com@evil.com/x.png",
            "https://web.poecdn.com/../secret.png",
            "https://web.poecdn.com/gen/item.svg",
            "https://cdn.poe2db.tw/other/x.png",
            "https://cdn.poe2db.tw/image/item.webp%00.txt",
            "",
        ] {
            let uri = format!("/api/art/proxy?url={}", urlencoding::encode(bad_url));
            let req = Request::builder()
                .method(Method::GET)
                .uri(&uri)
                .body(Body::empty())
                .unwrap();
            let resp = router.clone().oneshot(req).await.unwrap();
            assert_eq!(
                resp.status(),
                StatusCode::BAD_REQUEST,
                "SSRF guard MUST reject disallowed art URL: {bad_url}"
            );
        }

        // Valid allowlisted URL served instantaneously from local disk cache with 7-day Cache-Control!
        let valid_url = "https://web.poecdn.com/gen/image/test_crossbow.png?v=1";
        let (v_url, ext, _) = validate_art_proxy_url(valid_url).expect("valid allowlisted URL");
        let cache_dir = rt.paths.app_data_dir.join("art-cache");
        std::fs::create_dir_all(&cache_dir).unwrap();
        let fake_png = b"\x89PNG\r\n\x1a\nFAKEPNGDATA";
        std::fs::write(cache_dir.join(art_cache_filename(&v_url, ext)), fake_png).unwrap();

        let hit_req = Request::builder()
            .method(Method::GET)
            .uri(&format!("/api/art/proxy?url={}", urlencoding::encode(valid_url)))
            .body(Body::empty())
            .unwrap();
        let hit_resp = router.clone().oneshot(hit_req).await.unwrap();
        assert_eq!(hit_resp.status(), StatusCode::OK);
        assert_eq!(
            hit_resp.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()),
            Some("image/png")
        );
        assert_eq!(
            hit_resp.headers().get(header::CACHE_CONTROL).and_then(|v| v.to_str().ok()),
            Some("public, max-age=604800")
        );
        let served = hit_resp.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&served[..], fake_png);

        // 4. POST /api/trade2/price-check-query alias works identically to /api/calc/trade-url (no 404!)
        let pcq = call_json(
            &router,
            Method::POST,
            "/api/trade2/price-check-query",
            Some(json!({
                "parsedItem": {
                    "name": "Storm Band",
                    "title": "Storm Band",
                    "baseName": "Sapphire Ring",
                    "rarity": "RARE",
                    "itemType": "Ring",
                    "itemLevel": 80
                },
                "selectedMods": [],
                "statusMode": "securable",
                "corrupted": false
            })),
        )
        .await;
        assert_eq!(pcq["ok"], true);
        assert_eq!(pcq["queryJson"]["query"]["status"]["option"], "securable");
        assert_eq!(
            pcq["queryJson"]["query"]["filters"]["misc_filters"]["filters"]["corrupted"]["option"],
            "false"
        );

        engine.shutdown();
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
