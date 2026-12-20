use crate::build_loader::load_active_build;
use crate::log_parser::{backfill_initial_log, poll_background_log, poll_clipboard, read_log_tail};
use crate::pob::decode_pob2_code;
use crate::poe_files::{
    backup_config_ini, get_config_health, read_overrides_state, write_overrides_file,
    FilterOverrides,
};
use crate::pricing::{ensure_price_cache, lookup_item_price};
use crate::state::{AppRuntime, SharedRuntime, REGEX_PRESETS};
use crate::win32_bridge;
use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use tower_http::cors::CorsLayer;

pub fn build_router(rt: SharedRuntime) -> Router {
    Router::new()
        .route("/api/status", get(api_status))
        .route("/api/state", get(api_state))
        .route("/api/rescan", post(api_rescan))
        .route("/api/build", get(api_build))
        .route("/api/tree", get(api_tree))
        .route("/api/pob-import", post(api_pob_import))
        .route("/api/league", get(api_league))
        .route("/api/price", get(api_price))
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
        .layer(CorsLayer::permissive())
        .with_state(rt)
}

pub fn apply_action_value(rt: &AppRuntime, body: &Value) -> Value {
    let act = body["action"].as_str().unwrap_or("");
    let now_ms = AppRuntime::now_ms();

    match act {
        "cycle_regex" => {
            let idx = rt.regex_index.fetch_add(1, Ordering::Relaxed) % REGEX_PRESETS.len();
            let preset = &REGEX_PRESETS[idx];
            if let Ok(mut live) = rt.live.write() {
                live.character.vendor_check_pending = false;
            }
            win32_bridge::set_clipboard_text(preset.text);
            if let Ok(mut hud) = rt.hud.write() {
                hud.toast_text = format!("Copied regex: {} (Ctrl+F -> Ctrl+V)", preset.name);
                hud.toast_color = "#38BDF8".to_string();
                hud.toast_expires_at = now_ms + 4000;
                hud.force_visible_until = now_ms + 4000;
            }
            json!({ "ok": true, "name": preset.name, "text": preset.text })
        }
        "copy_vendor_regex" => {
            let preset = &REGEX_PRESETS[0];
            if let Ok(mut live) = rt.live.write() {
                live.character.vendor_check_pending = false;
            }
            win32_bridge::set_clipboard_text(preset.text);
            if let Ok(mut hud) = rt.hud.write() {
                hud.toast_text = format!("Copied: {}", preset.name);
                hud.toast_color = "#38BDF8".to_string();
                hud.toast_expires_at = now_ms + 4000;
                hud.force_visible_until = now_ms + 4000;
            }
            json!({ "ok": true, "name": preset.name, "text": preset.text })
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
            let next_mode = {
                let mut hud = rt.hud.write().unwrap();
                let nm = match hud.hud_mode.as_str() {
                    "expanded" => "compact",
                    "compact" => "hidden",
                    _ => "expanded",
                };
                hud.hud_mode = nm.to_string();
                hud.toast_text = format!("HUD MODE: {}", nm.to_uppercase());
                hud.toast_color = "#F5B942".to_string();
                hud.toast_expires_at = now_ms + 2200;
                hud.force_visible_until = now_ms + 2600;
                nm.to_string()
            };
            if let Ok(mut cfg) = rt.config.write() {
                cfg.hud_mode = next_mode.clone();
            }
            rt.save_config();
            json!({ "ok": true, "hudMode": next_mode })
        }
        "toggle_scan_mode" => {
            let new_val = {
                let mut hud = rt.hud.write().unwrap();
                let v = body.get("value").and_then(|v| v.as_bool()).unwrap_or(!hud.scan_mode);
                hud.scan_mode = v;
                hud.toast_text = if v {
                    "LOADOUT SCAN ON — Hover & Ctrl+C all equipped gear! (F6 when done)".to_string()
                } else {
                    "LOADOUT SCAN OFF — Back to Upgrade Compare Mode!".to_string()
                };
                hud.toast_color = if v { "#34D399".to_string() } else { "#38BDF8".to_string() };
                hud.toast_expires_at = now_ms + 4000;
                hud.force_visible_until = now_ms + 4000;
                v
            };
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
    let league = rt
        .price_cache
        .read()
        .map(|c| c.league.clone())
        .unwrap_or_else(|_| "Conquerors of Wraeclast".to_string());
    Json(json!({
        "ok": true,
        "nativeRust": true,
        "version": "3.0-rust",
        "path": path_str,
        "clientLogFound": !path_str.is_empty(),
        "size": size,
        "lastModifiedUtc": last_mod,
        "poe2Dir": rt.paths.poe2_docs_dir.to_string_lossy(),
        "stateFile": rt.paths.state_path.to_string_lossy(),
        "league": league
    }))
}

async fn api_state(State(rt): State<SharedRuntime>) -> Json<Value> {
    let live = rt.live.read().unwrap().clone();
    Json(serde_json::to_value(live).unwrap_or_else(|_| json!({})))
}

async fn api_rescan(State(rt): State<SharedRuntime>) -> Json<Value> {
    let _ = poll_background_log(&rt);
    let _ = poll_clipboard(&rt);
    let bld = load_active_build(&rt);
    ensure_price_cache(&rt, false).await;
    rt.save_live_state(true);

    let st_val = serde_json::to_value(rt.live.read().unwrap().clone()).unwrap_or_else(|_| json!({}));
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
    let league = rt.price_cache.read().map(|c| c.league.clone()).unwrap_or_default();

    Json(json!({
        "ok": true,
        "state": st_val,
        "build": bld,
        "status": {
            "ok": true,
            "nativeRust": true,
            "version": "3.0-rust",
            "path": path_str,
            "clientLogFound": !path_str.is_empty(),
            "size": size,
            "lastModifiedUtc": last_mod,
            "league": league
        }
    }))
}

async fn api_build(State(rt): State<SharedRuntime>) -> Json<Value> {
    Json(load_active_build(&rt))
}

async fn api_tree(State(rt): State<SharedRuntime>) -> Response {
    if let Some(p) = rt.paths.resolve_resource("poe2_build_tree.json") {
        if let Ok(bytes) = std::fs::read(p) {
            return (
                StatusCode::OK,
                [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
                bytes,
            )
                .into_response();
        }
    }
    let embedded: &'static [u8] = include_bytes!("../resources/poe2_build_tree.json");
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        embedded,
    )
        .into_response()
}

async fn api_pob_import(State(rt): State<SharedRuntime>, Json(body): Json<Value>) -> Json<Value> {
    if body.get("clear").and_then(|v| v.as_bool()).unwrap_or(false) {
        if let Ok(mut live) = rt.live.write() {
            live.pob_import = None;
        }
        rt.save_live_state(true);
        return Json(json!({ "ok": true, "cleared": true }));
    }
    let code = body.get("code").and_then(|v| v.as_str()).unwrap_or("");
    let decoded = decode_pob2_code(&rt, code).await;
    if decoded.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        if let Ok(mut live) = rt.live.write() {
            live.pob_import = Some(decoded.clone());
        }
        rt.save_live_state(true);
    }
    Json(decoded)
}

async fn api_league(State(rt): State<SharedRuntime>) -> Json<Value> {
    ensure_price_cache(&rt, false).await;
    let c = rt.price_cache.read().unwrap();
    Json(json!({
        "ok": c.loaded,
        "league": c.league,
        "divinePrice": c.divine_price,
        "chaosDivinePrice": c.chaos_divine_price,
        "itemCount": c.item_count,
        "error": c.error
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
}

async fn api_price(State(rt): State<SharedRuntime>, Query(q): Query<PriceQuery>) -> Json<Value> {
    let res = lookup_item_price(
        &rt,
        q.name.as_deref().unwrap_or(""),
        q.base_type.as_deref().unwrap_or(""),
        q.rarity.as_deref().unwrap_or(""),
        q.item_class.as_deref().unwrap_or(""),
    )
    .await;
    Json(res)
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
    let _ = write_overrides_file(&rt.paths, &cfg);
    Json(read_overrides_state(&rt.paths))
}

async fn api_post_action(State(rt): State<SharedRuntime>, Json(body): Json<Value>) -> Json<Value> {
    Json(apply_action_value(&rt, &body))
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

async fn api_get_hud(State(rt): State<SharedRuntime>) -> Json<Value> {
    let h = rt.hud.read().unwrap().clone();
    Json(serde_json::to_value(h).unwrap_or_else(|_| json!({})))
}

async fn api_post_hud(State(rt): State<SharedRuntime>, Json(body): Json<Value>) -> Json<Value> {
    rt.last_browser_hud_ms
        .store(AppRuntime::now_ms(), Ordering::Relaxed);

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
        if let Some(s) = body["weaknessNote"].as_str() { hud.weakness_note = s.to_string(); }
        if let Some(s) = body["passiveHint"].as_str() { hud.passive_hint = s.to_string(); }
        if let Some(n) = body["stepPct"].as_f64() { hud.step_pct = n; }
        if let Some(s) = body["stepLabel"].as_str() { hud.step_label = s.to_string(); }
    }

    if let Ok(mut live) = rt.live.write() {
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
        if let Some(v) = body.get("equippedXbow") {
            if !v.is_null() { live.equipped_xbow = Some(v.clone()); }
        }
        if let Some(obj) = body.get("equippedGear").and_then(|v| v.as_object()) {
            let mut eg = HashMap::new();
            for (k, v) in obj {
                eg.insert(k.clone(), v.clone());
            }
            live.equipped_gear = eg;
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
        backfill_initial_log(&rt);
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
    let league = rt.price_cache.read().map(|c| c.league.clone()).unwrap_or_else(|_| "Conquerors of Wraeclast".to_string());
    match popup {
        Some((seq, raw)) => Json(json!({
            "ok": true,
            "seq": seq,
            "raw": raw,
            "equippedXbow": eq_xbow,
            "league": league
        })),
        None => Json(json!({ "ok": false, "seq": 0, "raw": "", "league": league })),
    }
}

async fn api_get_whisper_bar(State(rt): State<SharedRuntime>) -> Json<Value> {
    let w = rt.active_whisper.read().ok().and_then(|g| g.clone());
    match w {
        Some((seq, entry)) => Json(json!({
            "ok": true,
            "seq": seq,
            "whisper": entry
        })),
        None => Json(json!({ "ok": false, "seq": 0, "whisper": Value::Null })),
    }
}

async fn api_dismiss_whisper_bar(State(rt): State<SharedRuntime>) -> Json<Value> {
    if let Ok(mut w) = rt.active_whisper.write() {
        *w = None;
    }
    Json(json!({ "ok": true }))
}

async fn api_send_chat(Json(body): Json<Value>) -> Json<Value> {
    let cmd = body.get("command").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let ok = tokio::task::spawn_blocking(move || win32_bridge::send_poe2_chat_command(&cmd))
        .await
        .unwrap_or(false);
    Json(json!({ "ok": ok }))
}
