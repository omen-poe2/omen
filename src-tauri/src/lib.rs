mod build_loader;
pub mod chat_macros;
pub mod craft_sim;
pub mod guide_pack;
mod http_api;
mod log_parser;
pub mod oauth;
mod paths;
pub mod pob;
pub mod pob_engine;
pub mod pob_watcher;
mod poe_files;
mod pricing;
pub mod roi_tracker;
pub mod starter_catalog;
pub mod stash_lens;
mod state;
pub mod temple;
pub mod waystone;
mod win32_bridge;

use crate::http_api::{apply_action_value, build_router};
use crate::log_parser::{backfill_initial_log, poll_background_log, poll_clipboard};
use crate::paths::{build_app_paths, discover_client_log, load_config, load_persisted_state};
use crate::state::{AppRuntime, HudState, LogParserContext, PriceCache, SharedRuntime};
use crate::win32_bridge::HotkeyAction;
use axum::body::Body;
use axum::http::{Method, Request};
use http_body_util::BodyExt;
use once_cell::sync::OnceCell;
use serde_json::json;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU16, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WindowEvent};
use tower::ServiceExt;

struct ManagedRuntime(SharedRuntime);

#[tauri::command]
fn get_api_port(rt: tauri::State<'_, ManagedRuntime>) -> u16 {
    rt.0.api_port.load(Ordering::Relaxed)
}

#[tauri::command]
async fn check_app_update(app: AppHandle) -> Result<serde_json::Value, String> {
    use tauri_plugin_updater::UpdaterExt;
    let current = env!("CARGO_PKG_VERSION").to_string();
    let updater = match app.updater() {
        Ok(u) => u,
        Err(e) => {
            return Ok(json!({
                "ok": false,
                "available": false,
                "currentVersion": current,
                "error": e.to_string(),
            }));
        }
    };
    match updater.check().await {
        Ok(Some(update)) => Ok(json!({
            "ok": true,
            "available": true,
            "currentVersion": current,
            "version": update.version,
            "body": update.body.unwrap_or_default(),
            "date": update.date.map(|d| d.to_string()).unwrap_or_default(),
        })),
        Ok(None) => Ok(json!({
            "ok": true,
            "available": false,
            "currentVersion": current,
        })),
        Err(e) => Ok(json!({
            "ok": false,
            "available": false,
            "currentVersion": current,
            "error": e.to_string(),
        })),
    }
}

#[tauri::command]
async fn install_app_update(
    app: AppHandle,
    rt: tauri::State<'_, ManagedRuntime>,
) -> Result<serde_json::Value, String> {
    use tauri_plugin_updater::UpdaterExt;
    let rt_arc = rt.0.clone();
    let updater = app.updater().map_err(|e| e.to_string())?;
    let Some(update) = updater.check().await.map_err(|e| e.to_string())? else {
        return Ok(json!({
            "ok": true,
            "installed": false,
            "message": "Omen is already up to date."
        }));
    };
    let next_ver = update.version.clone();
    let _ = app.emit(
        "omen-update-progress",
        json!({
            "phase": "downloading",
            "version": next_ver,
            "downloaded": 0u64,
            "total": serde_json::Value::Null,
            "pct": 0u8,
        }),
    );
    let app_prog = app.clone();
    let ver_prog = next_ver.clone();
    let app_inst = app.clone();
    let ver_inst = next_ver.clone();
    let mut downloaded_bytes: u64 = 0;
    let mut last_emitted_bytes: u64 = 0;
    update
        .download_and_install(
            move |chunk_len, content_len| {
                downloaded_bytes = downloaded_bytes.saturating_add(chunk_len as u64);
                let total_opt = content_len;
                let pct = total_opt
                    .filter(|&t| t > 0)
                    .map(|t| ((downloaded_bytes.saturating_mul(100)) / t).min(100) as u8);
                let finished = total_opt.map(|t| downloaded_bytes >= t).unwrap_or(false);
                if finished || downloaded_bytes.saturating_sub(last_emitted_bytes) >= 48 * 1024 {
                    last_emitted_bytes = downloaded_bytes;
                    let _ = app_prog.emit(
                        "omen-update-progress",
                        json!({
                            "phase": "downloading",
                            "version": ver_prog,
                            "downloaded": downloaded_bytes,
                            "total": total_opt,
                            "pct": pct,
                        }),
                    );
                }
            },
            move || {
                let _ = app_inst.emit(
                    "omen-update-progress",
                    json!({
                        "phase": "installing",
                        "version": ver_inst,
                        "pct": 100u8,
                    }),
                );
            },
        )
        .await
        .map_err(|e| e.to_string())?;
    let _ = app.emit(
        "omen-update-progress",
        json!({
            "phase": "restarting",
            "version": next_ver,
            "pct": 100u8,
        }),
    );
    rt_arc.pob_engine.shutdown();
    rt_arc.save_session_ledger();
    rt_arc.save_live_state(true);
    let app_restart = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(350));
        app_restart.restart();
    });
    Ok(json!({
        "ok": true,
        "installed": true,
        "version": next_ver,
    }))
}

/// Zero-CORS, zero-PNA in-memory dispatch straight into our local Axum router!
#[tauri::command]
async fn local_api(
    rt: tauri::State<'_, ManagedRuntime>,
    method: String,
    path: String,
    body: Option<String>,
) -> Result<String, String> {
    let m = Method::from_bytes(method.as_bytes()).unwrap_or(Method::GET);
    let mut builder = Request::builder().method(m).uri(&path);
    let req_body = if let Some(b) = body {
        builder = builder.header("content-type", "application/json");
        Body::from(b)
    } else {
        Body::empty()
    };
    let req = builder.body(req_body).map_err(|e| e.to_string())?;
    let router = build_router(rt.0.clone());
    let Ok(resp) = router.oneshot(req).await;
    let bytes = resp
        .into_body()
        .collect()
        .await
        .map_err(|e| e.to_string())?
        .to_bytes();
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

const OVERLAY_LOGICAL_W: f64 = 352.0;
const POPUP_LOGICAL_W: f64 = 388.0;

fn scale_px(logical: f64, scale: f64) -> i32 {
    (logical * scale.max(0.5)).ceil() as i32
}

#[tauri::command]
fn set_overlay_height(app: AppHandle, rt: tauri::State<'_, ManagedRuntime>, height: u32) {
    if let Some(ov) = app.get_webview_window("overlay") {
        let scale = ov.scale_factor().unwrap_or(1.0).max(0.5);
        let (wl, wt, wr, wb) = win32_bridge::get_primary_work_area();
        let max_logical_h = (((wb - wt) as f64 / scale).floor() as u32)
            .saturating_sub(24)
            .clamp(120, 420);
        let clamped = height.clamp(68, max_logical_h);
        let _ = ov.set_size(LogicalSize::new(OVERLAY_LOGICAL_W, clamped as f64));
        let (move_mode, saved_top) = rt
            .0
            .hud
            .read()
            .map(|h| (h.move_mode, h.overlay_top))
            .unwrap_or((false, None));
        if !move_mode {
            if let Ok(pos) = ov.outer_position() {
                if pos.x >= wl - 32 && pos.x < wr && pos.y >= wt - 32 && pos.y < wb {
                    let h_phys = scale_px(clamped as f64, scale);
                    let max_y = (wb - h_phys - 8).max(wt + 4);
                    let base_y = saved_top
                        .filter(|y| y.is_finite())
                        .map(|y| y.round() as i32)
                        .unwrap_or(pos.y);
                    let ny = base_y.min(max_y).max(wt + 4);
                    if ny != pos.y {
                        let _ = ov.set_position(PhysicalPosition::new(pos.x, ny));
                    }
                }
            }
        }
    }
}

#[tauri::command]
fn set_popup_height(app: AppHandle, height: u32) {
    if let Some(pop) = app.get_webview_window("popup") {
        let scale = pop.scale_factor().unwrap_or(1.0).max(0.5);
        let (wl, wt, wr, wb) = win32_bridge::get_primary_work_area();
        let max_logical_h = (((wb - wt) as f64 / scale).floor() as u32)
            .saturating_sub(24)
            .clamp(240, 680);
        let clamped = height.clamp(140, max_logical_h);
        let _ = pop.set_size(LogicalSize::new(POPUP_LOGICAL_W, clamped as f64));
        if let Ok(pos) = pop.outer_position() {
            let w_phys = scale_px(POPUP_LOGICAL_W, scale);
            let h_phys = scale_px(clamped as f64, scale);
            let max_x = (wr - w_phys - 8).max(wl + 4);
            let max_y = (wb - h_phys - 8).max(wt + 4);
            let nx = pos.x.min(max_x).max(wl + 4);
            let ny = pos.y.min(max_y).max(wt + 4);
            if nx != pos.x || ny != pos.y {
                let _ = pop.set_position(PhysicalPosition::new(nx, ny));
            }
        }
    }
}

#[tauri::command]
fn hide_popup(app: AppHandle) {
    if let Some(pop) = app.get_webview_window("popup") {
        let _ = pop.hide();
    }
}

#[tauri::command]
fn hide_whisper(app: AppHandle) {
    if let Some(win) = app.get_webview_window("whisper") {
        let _ = win.hide();
    }
}

#[tauri::command]
fn lock_overlay_here(app: AppHandle, rt: tauri::State<'_, ManagedRuntime>) {
    lock_and_save_overlay(&app, &rt.0);
}

#[tauri::command]
fn toggle_move_hud(app: AppHandle, rt: tauri::State<'_, ManagedRuntime>) -> bool {
    let currently_moving = rt.0.hud.read().map(|h| h.move_mode).unwrap_or(false);
    if currently_moving {
        lock_and_save_overlay(&app, &rt.0);
        false
    } else {
        let _ = apply_action_value(
            &rt.0,
            &json!({ "action": "toggle_move_mode", "value": true }),
        );
        true
    }
}

fn is_valid_overlay_coord(x: f64, y: f64) -> bool {
    x.is_finite() && y.is_finite() && x > -10000.0 && y > -10000.0 && x < 20000.0 && y < 20000.0
}

fn lock_and_save_overlay(app: &AppHandle, rt: &AppRuntime) {
    if let Some(ov) = app.get_webview_window("overlay") {
        let scale = ov.scale_factor().unwrap_or(1.0).max(0.5);
        let (wl, wt, wr, wb) = win32_bridge::get_primary_work_area();
        let w_phys = scale_px(OVERLAY_LOGICAL_W, scale);
        let fallback = (
            (wl + ((wr - wl) - w_phys) / 2) as f64,
            (wb - scale_px(210.0, scale)).max(wt + 14) as f64,
        );
        let (left, top) = ov
            .outer_position()
            .map(|p| (p.x as f64, p.y as f64))
            .ok()
            .filter(|(x, y)| is_valid_overlay_coord(*x, *y))
            .unwrap_or(fallback);
        let _ = ov.set_ignore_cursor_events(true);
        #[cfg(windows)]
        if let Ok(hwnd) = ov.hwnd() {
            win32_bridge::apply_overlay_exstyle(hwnd.0 as isize, true);
        }
        let _ = apply_action_value(
            rt,
            &json!({ "action": "set_overlay_pos", "left": left, "top": top, "lock": true }),
        );
    }
}

fn snap_overlay_preset(app: &AppHandle, rt: &AppRuntime, preset: &str) {
    let (wl, wt, wr, wb) = win32_bridge::get_primary_work_area();
    let ww = wr - wl;
    let ov_opt = app.get_webview_window("overlay");
    let scale = ov_opt
        .as_ref()
        .and_then(|ov| ov.scale_factor().ok())
        .unwrap_or(1.0)
        .max(0.5);
    let w_phys = scale_px(OVERLAY_LOGICAL_W, scale);
    let pad_x = scale_px(18.0, scale);
    let pad_top = scale_px(14.0, scale);
    let (x, y) = match preset {
        "top_center" => (wl + (ww - w_phys) / 2, wt + pad_top),
        "top_left" => (wl + pad_x, wt + scale_px(120.0, scale)),
        "bottom_left" => (wl + pad_x, (wb - scale_px(360.0, scale)).max(wt + pad_top)),
        _ => (wl + (ww - w_phys) / 2, (wb - scale_px(210.0, scale)).max(wt + pad_top)), // bottom_center default
    };
    if let Some(ov) = ov_opt {
        let _ = ov.set_position(PhysicalPosition::new(x, y));
        let _ = ov.set_ignore_cursor_events(true);
        #[cfg(windows)]
        if let Ok(hwnd) = ov.hwnd() {
            win32_bridge::apply_overlay_exstyle(hwnd.0 as isize, true);
        }
    }
    let _ = apply_action_value(
        rt,
        &json!({ "action": "set_overlay_pos", "left": x as f64, "top": y as f64, "lock": true }),
    );
}

fn show_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

pub fn run() {
    if !win32_bridge::acquire_single_instance_mutex() {
        return;
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let res_dir = app
                .path()
                .resource_dir()
                .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default());
            let app_paths = build_app_paths(res_dir);
            let mut config = load_config(&app_paths);
            let discovered_log = discover_client_log(&config, &app_paths.poe2_docs_dir);
            if let Some(ref p) = discovered_log {
                config.client_log = Some(p.to_string_lossy().into_owned());
            }

            let mut live_state = load_persisted_state(&app_paths);
            if let Some(ref p) = discovered_log {
                live_state.client_log = p.to_string_lossy().into_owned();
            }

            let mut hud_state = HudState::default();
            if let (Some(l), Some(t)) = (config.overlay_left, config.overlay_top) {
                if is_valid_overlay_coord(l, t) {
                    hud_state.overlay_left = Some(l);
                    hud_state.overlay_top = Some(t);
                }
            }
            hud_state.hud_mode = config.hud_mode.clone();
            hud_state.auto_hide = config.auto_hide;

            let http_client = reqwest::Client::builder()
                .timeout(Duration::from_secs(7))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new());

            let initial_pob_cfg = live_state.pob_config.clone();
            let pob_engine = crate::pob_engine::PoBEngineHandle::spawn(None);
            let initial_ledger =
                crate::roi_tracker::SessionLedger::load(&crate::paths::ledger_path(&app_paths));

            let runtime: SharedRuntime = Arc::new(AppRuntime {
                paths: app_paths,
                client_log: RwLock::new(discovered_log),
                config: RwLock::new(config),
                live: RwLock::new(live_state),
                hud: RwLock::new(hud_state),
                price_cache: RwLock::new(PriceCache::default()),
                pending_actions: Mutex::new(Vec::new()),
                browser_clip_queue: Mutex::new(Vec::new()),
                parser_ctx: Mutex::new(LogParserContext::default()),
                last_written_sig: Mutex::new(String::new()),
                regex_index: AtomicUsize::new(0),
                api_port: AtomicU16::new(8765),
                last_browser_hud_ms: AtomicI64::new(0),
                popup_item_raw: RwLock::new(None),
                active_whisper: RwLock::new(None),
                whisper_seq: AtomicU64::new(0),
                ctrl_d_in_flight: AtomicBool::new(false),
                last_ctrl_d_clip_seq: AtomicU32::new(0),
                node_names: OnceCell::new(),
                http_client,
                pob_engine,
                pob_config: RwLock::new(initial_pob_cfg),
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
                pob_watcher: Mutex::new(crate::pob_watcher::PobWatcherState::new()),
                clip_hash_reset_pending: AtomicBool::new(false),
                sweep_ring_toggle: AtomicBool::new(false),
                last_scanned_skill_sockets: AtomicU32::new(0),
                session_ledger: RwLock::new(initial_ledger),
                active_guide: RwLock::new(None),
                macro_registry: win32_bridge::new_dynamic_macro_registry(),
                macro_cooldowns: Mutex::new(crate::chat_macros::MacroCooldownTracker::new()),
                last_f10_press_ms: AtomicI64::new(0),
                sweep_charm_cursor: AtomicUsize::new(0),
                sweep_jewel_cursor: AtomicUsize::new(0),
                lens_state: Arc::new(crate::stash_lens::LensRuntimeState::new()),
            });
            runtime.reload_active_guide();
            runtime.sync_macro_registry_from_config();
            runtime.save_config();

            // Bind embedded Axum HTTP server synchronously on 127.0.0.1:8765 (or OS free port if busy!)
            let std_listener = std::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 8765)))
                .or_else(|_| std::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0))))
                .expect("Failed to bind local loopback API port");
            std_listener.set_nonblocking(true)?;
            let bound_port = std_listener.local_addr()?.port();
            runtime.api_port.store(bound_port, Ordering::Relaxed);

            app.manage(ManagedRuntime(runtime.clone()));

            // Spawn Axum server + initial backfill + background Client.txt & Clipboard watchers
            let rt_srv = runtime.clone();
            tauri::async_runtime::spawn(async move {
                let listener = tokio::net::TcpListener::from_std(std_listener)
                    .expect("tokio TcpListener");
                let router = build_router(rt_srv);
                let _ = axum::serve(listener, router).await;
            });

            // v6.0 Background Tokio Sync Service:
            // 1. One-shot official GGG Trade 2 active league discovery (cached with safe fallback)
            // 2. Seed local OneDrive-aware PoB2 XML / poe_api_response.json watcher once on startup
            // 3. 100ms ticker: 400ms debounced F6 sweep PoB2 recalc (flushes immediately when F6 turns OFF)
            // 4. Every 2s: poll local PoB2 watcher when `config.pob_auto_watch` is enabled
            let rt_league = runtime.clone();
            tauri::async_runtime::spawn(async move {
                let league = crate::http_api::fetch_active_poe2_league(&rt_league.http_client)
                    .await
                    .unwrap_or_else(|| "Conquerors of Wraeclast".to_string());
                if let Ok(mut g) = rt_league.active_league_cache.write() {
                    *g = Some(league);
                }
                let effective_league = rt_league.active_league();
                if let Ok(mut pc) = rt_league.price_cache.write() {
                    if !pc.loaded {
                        pc.league = effective_league.clone();
                    }
                }
                if let Ok(mut lv) = rt_league.live.write() {
                    lv.league = effective_league;
                }
            });

            let rt_bg = runtime.clone();
            tauri::async_runtime::spawn(async move {
                let (initial_custom, should_probe_auto_watch) = rt_bg
                    .config
                    .read()
                    .map(|c| {
                        (
                            c.custom_pob_watch_path.clone(),
                            !c.pob_auto_watch && !c.pob_auto_watch_explicit,
                        )
                    })
                    .unwrap_or((None, false));
                let rt_seed = rt_bg.clone();
                let found_local_pob_xmls = tokio::task::spawn_blocking(move || {
                    let custom_ref = initial_custom.as_deref().map(std::path::Path::new);
                    if let Ok(mut w) = rt_seed.pob_watcher.lock() {
                        w.seed_existing(custom_ref);
                    }
                    if should_probe_auto_watch {
                        let rep = crate::pob_watcher::PobWatcherState::discover_pob_paths_with_custom(
                            custom_ref,
                        );
                        rep["xmlBuildCount"].as_u64().unwrap_or(0) > 0
                    } else {
                        false
                    }
                })
                .await
                .unwrap_or(false);

                // Phase 0 Leak #4: Auto-enable PoB2 Auto-Watch once when local PoB2 XMLs are detected,
                // unless the user explicitly toggled it previously.
                if found_local_pob_xmls {
                    if let Ok(mut cfg) = rt_bg.config.write() {
                        if !cfg.pob_auto_watch && !cfg.pob_auto_watch_explicit {
                            cfg.pob_auto_watch = true;
                            cfg.pob_auto_watch_explicit = true;
                        }
                    }
                    rt_bg.save_config();
                }

                let mut interval = tokio::time::interval(Duration::from_millis(100));
                let mut tick: u64 = 0;
                loop {
                    interval.tick().await;
                    tick = tick.wrapping_add(1);

                    // Flush debounced F6 sweep PoB2 recalc after 400ms quiet (or immediately when scan turns OFF!)
                    if rt_bg.sweep_recalc_pending.load(Ordering::SeqCst) {
                        let last_ms = rt_bg.sweep_last_capture_ms.load(Ordering::SeqCst);
                        let now_ms = AppRuntime::now_ms().max(0) as u64;
                        let scan_active = rt_bg.hud.read().map(|h| h.scan_mode).unwrap_or(false);
                        let elapsed = now_ms.saturating_sub(last_ms);
                        if (!scan_active || elapsed >= 400) && rt_bg.pob_engine.status().ready {
                            if rt_bg.sweep_recalc_pending.swap(false, Ordering::SeqCst) {
                                let rt_sync = rt_bg.clone();
                                let _ = tokio::task::spawn_blocking(move || {
                                    let _ = crate::pob_engine::sync_live_to_pob(&rt_sync, false);
                                })
                                .await;
                            }
                        }
                    }

                    // Every 2 seconds: poll local PoB2 XML & poe_api_response.json watcher if enabled
                    if tick % 20 == 0 {
                        let (watch_on, custom_path) = rt_bg
                            .config
                            .read()
                            .map(|c| (c.pob_auto_watch, c.custom_pob_watch_path.clone()))
                            .unwrap_or((false, None));
                        if watch_on && rt_bg.pob_engine.status().ready {
                            let rt_poll = rt_bg.clone();
                            let ev_opt = tokio::task::spawn_blocking(move || {
                                rt_poll.pob_watcher.lock().ok().and_then(|mut w| {
                                    w.poll_changed_file(
                                        custom_path.as_deref().map(std::path::Path::new),
                                    )
                                })
                            })
                            .await
                            .ok()
                            .flatten();

                            if let Some(ev) = ev_opt {
                                let res = match ev.kind {
                                    crate::pob_watcher::WatchedBuildKind::PobXml => {
                                        crate::http_api::apply_pob_import_code(
                                            &rt_bg,
                                            &ev.content,
                                            Some(&ev.file_name),
                                        )
                                        .await
                                    }
                                    crate::pob_watcher::WatchedBuildKind::PoeApiCharacterJson => {
                                        crate::http_api::apply_character_json_import(
                                            &rt_bg,
                                            ev.content,
                                            Some(&ev.file_name),
                                        )
                                        .await
                                    }
                                };
                                let import_ok = res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
                                if !import_ok {
                                    if let Ok(mut w) = rt_bg.pob_watcher.lock() {
                                        w.unmark_path(&ev.path);
                                    }
                                }
                            }
                        }
                    }
                }
            });

            // Background Client.txt backfill + polling thread (read-only FILE_SHARE_READ|WRITE)
            let rt_log = runtime.clone();
            std::thread::spawn(move || {
                backfill_initial_log(&rt_log);
                let mut tick: u64 = 0;
                loop {
                    std::thread::sleep(Duration::from_millis(150));
                    tick += 1;
                    if !win32_bridge::is_chat_clipboard_suppressed() && poll_clipboard(&rt_log) {
                        rt_log.save_live_state(false);
                    }
                    if tick % 4 == 0 {
                        let _ = poll_background_log(&rt_log);
                    }
                }
            });

            // Background PoB2 live character sync thread (state-hash memoized -> <1ms no-op when unchanged)
            let rt_pob = runtime.clone();
            let _ = std::thread::Builder::new()
                .name("omen-pob2-sync".to_string())
                .spawn(move || {
                    // Wait briefly for initial log backfill + PoB2 warm boot
                    for _ in 0..100 {
                        if rt_pob.pob_engine.status().ready {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(150));
                    }
                    loop {
                        if rt_pob.pob_engine.status().ready {
                            let _ = crate::pob_engine::sync_live_to_pob(&rt_pob, false);
                        }
                        std::thread::sleep(Duration::from_millis(1200));
                    }
                });

            // Position & configure transparent click-through HUD overlay (DPI-aware physical coords)
            if let Some(ov) = app.get_webview_window("overlay") {
                let scale = ov.scale_factor().unwrap_or(1.0).max(0.5);
                let (wl, wt, wr, wb) = win32_bridge::get_primary_work_area();
                let w_phys = scale_px(OVERLAY_LOGICAL_W, scale);
                let (init_x, init_y) = {
                    let h = runtime.hud.read().unwrap();
                    match (h.overlay_left, h.overlay_top) {
                        (Some(l), Some(t)) => (l.round() as i32, t.round() as i32),
                        _ => (
                            wl + ((wr - wl) - w_phys) / 2,
                            (wb - scale_px(210.0, scale)).max(wt + 14),
                        ),
                    }
                };
                let _ = ov.set_position(PhysicalPosition::new(init_x, init_y));
                let _ = ov.set_ignore_cursor_events(true);
                #[cfg(windows)]
                if let Ok(hwnd) = ov.hwnd() {
                    win32_bridge::apply_overlay_exstyle(hwnd.0 as isize, true);
                }
            }

            // Configure whisper & popup floating toolwindows cleanly (DPI-aware)
            let (wl_init, wt_init, wr_init, _wb_init) = win32_bridge::get_primary_work_area();
            if let Some(wh) = app.get_webview_window("whisper") {
                let scale = wh.scale_factor().unwrap_or(1.0).max(0.5);
                let wh_w = scale_px(348.0, scale);
                let wh_x = (wr_init - wh_w - scale_px(18.0, scale)).max(wl_init + 8);
                let wh_y = wt_init + scale_px(235.0, scale);
                let _ = wh.set_position(PhysicalPosition::new(wh_x, wh_y));
                #[cfg(windows)]
                if let Ok(hwnd) = wh.hwnd() {
                    win32_bridge::apply_floating_toolwindow(hwnd.0 as isize);
                }
            }
            if let Some(pop) = app.get_webview_window("popup") {
                #[cfg(windows)]
                if let Ok(hwnd) = pop.hwnd() {
                    win32_bridge::apply_floating_toolwindow(hwnd.0 as isize);
                }
            }
            let _ = wl_init;

            // Global Hotkeys (F5/Dynamic Chat Macros, F6 Scan, F7 Done, F9 HUD Mode, F10 Regex, F11 Move, Ctrl+D Cursor Popup)
            let app_hk = app.handle().clone();
            let rt_hk = runtime.clone();
            let popup_seq = Arc::new(AtomicUsize::new(1));
            let popup_seq_hk = popup_seq.clone();
            win32_bridge::spawn_global_hotkeys_with_macros(
                runtime.macro_registry.clone(),
                move |hk| match hk {
                    HotkeyAction::Hideout => {
                        let rt_h = rt_hk.clone();
                        std::thread::spawn(move || {
                            let _ = rt_h.trigger_chat_macro_from_hotkey(0);
                        });
                    }
                    HotkeyAction::ChatMacro(idx) => {
                        let rt_m = rt_hk.clone();
                        std::thread::spawn(move || {
                            let _ = rt_m.trigger_chat_macro_from_hotkey(idx);
                        });
                    }
                HotkeyAction::PricePopup => {
                    let app_p = app_hk.clone();
                    let rt_p = rt_hk.clone();
                    let pseq = popup_seq_hk.clone();
                    std::thread::spawn(move || {
                        let (cx, cy) = win32_bridge::get_cursor_pos();
                        let before_seq = win32_bridge::clipboard_sequence_number();
                        rt_p.ctrl_d_in_flight.store(true, Ordering::SeqCst);
                        win32_bridge::send_ctrl_alt_c();
                        // Wait up to 280ms for PoE 2 to place item text on clipboard
                        let mut copied: Option<String> = None;
                        let mut updated_seq = before_seq;
                        for _ in 0..14 {
                            std::thread::sleep(Duration::from_millis(20));
                            let cur_seq = win32_bridge::clipboard_sequence_number();
                            if cur_seq != before_seq {
                                updated_seq = cur_seq;
                                if let Some(t) = win32_bridge::try_get_clipboard_text() {
                                    let cleaned = crate::http_api::strip_unusable_warning(&t);
                                    if cleaned.trim_start().starts_with("Item Class:") {
                                        copied = Some(cleaned);
                                        break;
                                    }
                                }
                            }
                        }
                        if updated_seq != before_seq {
                            rt_p.last_ctrl_d_clip_seq.store(updated_seq, Ordering::SeqCst);
                        }
                        rt_p.ctrl_d_in_flight.store(false, Ordering::SeqCst);
                        if copied.is_none() {
                            if let Some(t) = win32_bridge::try_get_clipboard_text() {
                                let cleaned = crate::http_api::strip_unusable_warning(&t);
                                if cleaned.trim_start().starts_with("Item Class:") {
                                    copied = Some(cleaned);
                                }
                            }
                        }
                        if let Some(raw) = copied {
                            let next_s = pseq.fetch_add(1, Ordering::Relaxed) as u64;
                            if let Ok(mut slot) = rt_p.popup_item_raw.write() {
                                *slot = Some((next_s, raw));
                            }
                            if let Some(pop) = app_p.get_webview_window("popup") {
                                let scale = pop.scale_factor().unwrap_or(1.0).max(0.5);
                                let (wl, wt, wr, wb) = win32_bridge::get_primary_work_area();
                                let pop_w = scale_px(POPUP_LOGICAL_W, scale);
                                let pop_h = scale_px(420.0, scale);
                                let px = (cx + scale_px(18.0, scale))
                                    .min((wr - pop_w - 8).max(wl + 8))
                                    .max(wl + 8);
                                let py = (cy - scale_px(40.0, scale))
                                    .min((wb - pop_h - 8).max(wt + 8))
                                    .max(wt + 8);
                                let _ = pop.set_position(PhysicalPosition::new(px, py));
                                let _ = pop.show();
                                let _ = pop.set_focus();
                            }
                        }
                    });
                }
                HotkeyAction::ToggleScanMode => {
                    let _ = apply_action_value(&rt_hk, &json!({ "action": "toggle_scan_mode" }));
                }
                HotkeyAction::MarkZoneDone => {
                    let _ = apply_action_value(&rt_hk, &json!({ "action": "mark_zone_done" }));
                }
                HotkeyAction::CycleHudMode => {
                    let _ = apply_action_value(&rt_hk, &json!({ "action": "cycle_hud_mode" }));
                }
                HotkeyAction::CycleRegex => {
                    let _ = apply_action_value(&rt_hk, &json!({ "action": "cycle_regex" }));
                }
                HotkeyAction::ToggleMoveMode => {
                    let currently_moving = rt_hk.hud.read().map(|h| h.move_mode).unwrap_or(false);
                    if currently_moving {
                        lock_and_save_overlay(&app_hk, &rt_hk);
                    } else {
                        let _ = apply_action_value(
                            &rt_hk,
                            &json!({ "action": "toggle_move_mode", "value": true }),
                        );
                    }
                }
            });

            // Overlay visibility, click-through sync, and foreground PoE 2 auto-hide loop
            let app_ov = app.handle().clone();
            let rt_ov = runtime.clone();
            std::thread::spawn(move || {
                let mut last_unlocked = false;
                let mut last_visible = false;
                let mut last_pos_key = String::new();

                loop {
                    std::thread::sleep(Duration::from_millis(320));
                    let ov = match app_ov.get_webview_window("overlay") {
                        Some(w) => w,
                        None => continue,
                    };
                    let hud = match rt_ov.hud.read() {
                        Ok(g) => g.clone(),
                        Err(_) => continue,
                    };
                    let now_ms = AppRuntime::now_ms();

                    // Sync F11 Move Mode / Click-through state
                    if hud.move_mode != last_unlocked {
                        last_unlocked = hud.move_mode;
                        let click_through = !hud.move_mode;
                        let _ = ov.set_ignore_cursor_events(click_through);
                        #[cfg(windows)]
                        if let Ok(hwnd) = ov.hwnd() {
                            win32_bridge::apply_overlay_exstyle(hwnd.0 as isize, click_through);
                        }
                    }

                    // Sync saved / snapped position when locked
                    if !hud.move_mode {
                        if let (Some(l), Some(t)) = (hud.overlay_left, hud.overlay_top) {
                            let pk = format!("{},{}", l.round() as i32, t.round() as i32);
                            if pk != last_pos_key {
                                let _ = ov.set_position(PhysicalPosition::new(
                                    l.round() as i32,
                                    t.round() as i32,
                                ));
                                last_pos_key = pk;
                            }
                        }
                    }

                    let active_title = win32_bridge::get_foreground_window_title();
                    let poe2_focused = win32_bridge::is_poe2_focused()
                        || active_title == "Omen — PoB2 Item Check"
                        || active_title == "Omen Trade Whisper"
                        || active_title == "ARC Overdrive — PoB2 Item Check"
                        || active_title == "ARC Overdrive Trade Whisper";
                    let has_toast = !hud.toast_text.is_empty() && hud.toast_expires_at > now_ms;
                    let in_force = hud.force_visible_until > now_ms;

                    let should_show = if hud.hud_mode == "hidden" {
                        false
                    } else if hud.move_mode {
                        true
                    } else if hud.auto_hide && !poe2_focused && !has_toast && !in_force {
                        false
                    } else {
                        true
                    };

                    if should_show != last_visible {
                        last_visible = should_show;
                        if should_show {
                            let _ = ov.show();
                        } else {
                            let _ = ov.hide();
                        }
                    }

                    // Sync 1-Click Trade Whisper Bar visibility
                    if let Some(wh) = app_ov.get_webview_window("whisper") {
                        let has_wh = rt_ov
                            .whisper_queue
                            .lock()
                            .map(|g| !g.is_empty())
                            .unwrap_or(false)
                            || rt_ov.active_whisper.read().map(|g| g.is_some()).unwrap_or(false);
                        let wh_vis = wh.is_visible().unwrap_or(false);
                        if has_wh && poe2_focused && !wh_vis {
                            let _ = wh.show();
                        } else if (!has_wh || !poe2_focused) && wh_vis {
                            let _ = wh.hide();
                        }
                    }
                }
            });

            // Native Windows System Tray Icon & Context Menu
            let mi_open = MenuItem::with_id(app, "open", "Open Omen Window", true, None::<&str>)?;
            let mi_scan = MenuItem::with_id(app, "scan", "Toggle Loadout Scan Mode (F6)", true, None::<&str>)?;
            let mi_done = MenuItem::with_id(app, "mark_done", "Mark Current Zone Done (F7)", true, None::<&str>)?;
            let mi_move = MenuItem::with_id(app, "move", "Move / Drag Overlay Anywhere (F11)", true, None::<&str>)?;
            let mi_mode = MenuItem::with_id(app, "mode", "Cycle Overlay Mode (F9)", true, None::<&str>)?;
            let mi_autohide = MenuItem::with_id(app, "autohide", "Toggle Auto-Hide (PoE 2 Only)", true, None::<&str>)?;
            let mi_regex = MenuItem::with_id(app, "regex", "Cycle & Copy Vendor Regex (F10)", true, None::<&str>)?;

            let snap_bc = MenuItem::with_id(app, "snap_bc", "Bottom-Center (Recommended)", true, None::<&str>)?;
            let snap_tc = MenuItem::with_id(app, "snap_tc", "Top-Center", true, None::<&str>)?;
            let snap_tl = MenuItem::with_id(app, "snap_tl", "Top-Left (Below Buffs)", true, None::<&str>)?;
            let snap_bl = MenuItem::with_id(app, "snap_bl", "Bottom-Left (Above Life Orb)", true, None::<&str>)?;
            let snap_menu = Submenu::with_items(
                app,
                "Snap Overlay Position",
                true,
                &[&snap_bc, &snap_tc, &snap_tl, &snap_bl],
            )?;

            let mi_pick = MenuItem::with_id(app, "pick_log", "Select PoE 2 Client.txt...", true, None::<&str>)?;
            let mi_docs = MenuItem::with_id(app, "open_docs", "Open PoE 2 Documents Folder", true, None::<&str>)?;
            let mi_quit = MenuItem::with_id(app, "quit", "Exit Omen", true, None::<&str>)?;

            let sep1 = PredefinedMenuItem::separator(app)?;
            let sep2 = PredefinedMenuItem::separator(app)?;
            let tray_menu = Menu::with_items(
                app,
                &[
                    &mi_open,
                    &sep1,
                    &mi_scan,
                    &mi_done,
                    &mi_move,
                    &snap_menu,
                    &mi_mode,
                    &mi_autohide,
                    &mi_regex,
                    &sep2,
                    &mi_pick,
                    &mi_docs,
                    &mi_quit,
                ],
            )?;

            let tray_icon_img = tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))?;
            let rt_tray = runtime.clone();
            TrayIconBuilder::with_id("omen-tray")
                .icon(tray_icon_img)
                .tooltip("Omen — Path of Exile 2 Companion (Ctrl+D · F5–F11)")
                .menu(&tray_menu)
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                })
                .on_menu_event(move |app_h, ev| match ev.id.as_ref() {
                    "open" => show_main_window(app_h),
                    "scan" => {
                        let _ = apply_action_value(&rt_tray, &json!({ "action": "toggle_scan_mode" }));
                    }
                    "mark_done" => {
                        let _ = apply_action_value(&rt_tray, &json!({ "action": "mark_zone_done" }));
                    }
                    "move" => {
                        let moving = rt_tray.hud.read().map(|h| h.move_mode).unwrap_or(false);
                        if moving {
                            lock_and_save_overlay(app_h, &rt_tray);
                        } else {
                            let _ = apply_action_value(
                                &rt_tray,
                                &json!({ "action": "toggle_move_mode", "value": true }),
                            );
                        }
                    }
                    "mode" => {
                        let _ = apply_action_value(&rt_tray, &json!({ "action": "cycle_hud_mode" }));
                    }
                    "autohide" => {
                        let cur = rt_tray.hud.read().map(|h| h.auto_hide).unwrap_or(true);
                        let _ = apply_action_value(
                            &rt_tray,
                            &json!({ "action": "set_autohide", "value": !cur }),
                        );
                    }
                    "regex" => {
                        let _ = apply_action_value(&rt_tray, &json!({ "action": "cycle_regex" }));
                    }
                    "snap_bc" => snap_overlay_preset(app_h, &rt_tray, "bottom_center"),
                    "snap_tc" => snap_overlay_preset(app_h, &rt_tray, "top_center"),
                    "snap_tl" => snap_overlay_preset(app_h, &rt_tray, "top_left"),
                    "snap_bl" => snap_overlay_preset(app_h, &rt_tray, "bottom_left"),
                    "pick_log" => {
                        let rt_p = rt_tray.clone();
                        std::thread::spawn(move || {
                            if let Some(p) = win32_bridge::pick_file_dialog(
                                "Select your Path of Exile 2 logs\\Client.txt",
                                "Client.txt (Client.txt)",
                                "Client.txt;*.txt",
                            ) {
                                let ps = p.to_string_lossy().into_owned();
                                if let Ok(mut cl) = rt_p.client_log.write() { *cl = Some(p); }
                                if let Ok(mut cfg) = rt_p.config.write() { cfg.client_log = Some(ps.clone()); }
                                if let Ok(mut lv) = rt_p.live.write() { lv.client_log = ps; }
                                rt_p.save_config();
                                backfill_initial_log(&rt_p);
                            }
                        });
                    }
                    "open_docs" => {
                        let _ = std::fs::create_dir_all(&rt_tray.paths.poe2_docs_dir);
                        win32_bridge::open_folder_in_explorer(&rt_tray.paths.poe2_docs_dir);
                    }
                    "quit" => {
                        rt_tray.pob_engine.shutdown();
                        rt_tray.save_session_ledger();
                        rt_tray.save_live_state(true);
                        app_h.exit(0);
                    }
                    _ => {}
                })
                .build(app)?;

            // Guarantee main window displays cleanly even if launched from a hidden parent shell
            show_main_window(app.handle());

            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the main Omen window exits cleanly (hides all auxiliary windows & stops background process)
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { .. } = event {
                    let app_h = window.app_handle();
                    for lbl in ["overlay", "popup", "whisper"] {
                        if let Some(w) = app_h.get_webview_window(lbl) {
                            let _ = w.hide();
                        }
                    }
                    if let Some(state) = app_h.try_state::<ManagedRuntime>() {
                        state.0.pob_engine.shutdown();
                        state.0.save_session_ledger();
                        state.0.save_live_state(true);
                    }
                    app_h.exit(0);
                }
            } else if window.label() == "popup" {
                match event {
                    WindowEvent::Focused(false) => {
                        let _ = window.hide();
                    }
                    WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                    _ => {}
                }
            } else if window.label() == "overlay" || window.label() == "whisper" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_api_port,
            check_app_update,
            install_app_update,
            local_api,
            set_overlay_height,
            set_popup_height,
            hide_popup,
            hide_whisper,
            lock_overlay_here,
            toggle_move_hud
        ])
        .build(tauri::generate_context!())
        .expect("error while building Omen")
        .run(|app_handle, event| {
            if let tauri::RunEvent::Exit = event {
                if let Some(state) = app_handle.try_state::<ManagedRuntime>() {
                    state.0.pob_engine.shutdown();
                    state.0.save_session_ledger();
                    state.0.save_live_state(true);
                }
            }
        });
}
