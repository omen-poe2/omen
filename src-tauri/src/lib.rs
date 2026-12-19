mod build_loader;
mod http_api;
mod log_parser;
mod paths;
mod pob;
mod poe_files;
mod pricing;
mod state;
mod win32_bridge;

use crate::http_api::{apply_action_value, build_router};
use crate::log_parser::{backfill_initial_log, poll_background_log, poll_clipboard};
use crate::paths::{build_app_paths, discover_client_log, load_config, load_persisted_state};
use crate::state::{AppRuntime, HudState, LogParserContext, PriceCache, SharedRuntime};
use crate::win32_bridge::HotkeyAction;
use once_cell::sync::OnceCell;
use serde_json::json;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicI64, AtomicU16, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WindowEvent};

struct ManagedRuntime(SharedRuntime);

#[tauri::command]
fn get_api_port(rt: tauri::State<'_, ManagedRuntime>) -> u16 {
    rt.0.api_port.load(Ordering::Relaxed)
}

#[tauri::command]
fn set_overlay_height(app: AppHandle, height: u32) {
    if let Some(ov) = app.get_webview_window("overlay") {
        let clamped = height.clamp(68, 560);
        let _ = ov.set_size(PhysicalSize::new(396u32, clamped));
    }
}

#[tauri::command]
fn lock_overlay_here(app: AppHandle, rt: tauri::State<'_, ManagedRuntime>) {
    lock_and_save_overlay(&app, &rt.0);
}

fn lock_and_save_overlay(app: &AppHandle, rt: &AppRuntime) {
    if let Some(ov) = app.get_webview_window("overlay") {
        let (left, top) = ov
            .outer_position()
            .map(|p| (p.x as f64, p.y as f64))
            .unwrap_or((760.0, 860.0));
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
    let (x, y) = match preset {
        "top_center" => (wl + (ww - 396) / 2, wt + 14),
        "top_left" => (wl + 18, wt + 120),
        "bottom_left" => (wl + 18, wb - 360),
        _ => (wl + (ww - 396) / 2, wb - 175), // bottom_center default
    };
    if let Some(ov) = app.get_webview_window("overlay") {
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
            hud_state.overlay_left = config.overlay_left;
            hud_state.overlay_top = config.overlay_top;
            hud_state.hud_mode = config.hud_mode.clone();
            hud_state.auto_hide = config.auto_hide;

            let http_client = reqwest::Client::builder()
                .timeout(Duration::from_secs(7))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new());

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
                regex_index: AtomicUsize::new(0),
                api_port: AtomicU16::new(8765),
                last_browser_hud_ms: AtomicI64::new(0),
                node_names: OnceCell::new(),
                http_client,
            });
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

            // Background Client.txt backfill + polling thread (read-only FILE_SHARE_READ|WRITE)
            let rt_log = runtime.clone();
            std::thread::spawn(move || {
                backfill_initial_log(&rt_log);
                let mut tick: u64 = 0;
                loop {
                    std::thread::sleep(Duration::from_millis(150));
                    tick += 1;
                    if poll_clipboard(&rt_log) {
                        rt_log.save_live_state(false);
                    }
                    if tick % 9 == 0 {
                        let _ = poll_background_log(&rt_log);
                    }
                }
            });

            // Position & configure transparent click-through HUD overlay
            if let Some(ov) = app.get_webview_window("overlay") {
                let (wl, _wt, wr, wb) = win32_bridge::get_primary_work_area();
                let (init_x, init_y) = {
                    let h = runtime.hud.read().unwrap();
                    match (h.overlay_left, h.overlay_top) {
                        (Some(l), Some(t)) => (l.round() as i32, t.round() as i32),
                        _ => (wl + ((wr - wl) - 396) / 2, wb - 175),
                    }
                };
                let _ = ov.set_position(PhysicalPosition::new(init_x, init_y));
                let _ = ov.set_ignore_cursor_events(true);
                #[cfg(windows)]
                if let Ok(hwnd) = ov.hwnd() {
                    win32_bridge::apply_overlay_exstyle(hwnd.0 as isize, true);
                }
            }

            // Global Hotkeys (F6 Scan, F7 Done, F9 HUD Mode, F10 Regex, F11 Move Overlay)
            let app_hk = app.handle().clone();
            let rt_hk = runtime.clone();
            win32_bridge::spawn_global_hotkeys(move |hk| match hk {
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
                    let poe2_focused = active_title.contains("Path of Exile 2");
                    let has_toast = !hud.toast_text.is_empty() && hud.toast_expires_at > now_ms;
                    let in_force = hud.force_visible_until > now_ms;

                    let should_show = if hud.move_mode {
                        true
                    } else if hud.hud_mode == "hidden" && !has_toast {
                        false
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
                }
            });

            // Native Windows System Tray Icon & Context Menu
            let mi_open = MenuItem::with_id(app, "open", "Open ARC Overdrive Window", true, None::<&str>)?;
            let mi_scan = MenuItem::with_id(app, "scan", "Toggle Loadout Scan Mode (F6)", true, None::<&str>)?;
            let mi_move = MenuItem::with_id(app, "move", "Move / Drag Overlay Anywhere (F11)", true, None::<&str>)?;
            let mi_mode = MenuItem::with_id(app, "mode", "Cycle Overlay Mode (F9)", true, None::<&str>)?;
            let mi_autohide = MenuItem::with_id(app, "autohide", "Toggle Auto-Hide (PoE 2 Only)", true, None::<&str>)?;
            let mi_regex = MenuItem::with_id(app, "regex", "Copy Vendor Regex (F10 Cycles All)", true, None::<&str>)?;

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
            let mi_quit = MenuItem::with_id(app, "quit", "Exit ARC Overdrive", true, None::<&str>)?;

            let sep1 = PredefinedMenuItem::separator(app)?;
            let sep2 = PredefinedMenuItem::separator(app)?;
            let tray_menu = Menu::with_items(
                app,
                &[
                    &mi_open,
                    &sep1,
                    &mi_scan,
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
            TrayIconBuilder::with_id("arc-tray")
                .icon(tray_icon_img)
                .tooltip("ARC Overdrive — PoE 2 Companion (F6–F11)")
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
                        let _ = apply_action_value(&rt_tray, &json!({ "action": "copy_vendor_regex" }));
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
                        rt_tray.save_live_state(true);
                        app_h.exit(0);
                    }
                    _ => {}
                })
                .build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the main companion hides to System Tray so overlay + hotkeys stay alive
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_api_port,
            set_overlay_height,
            lock_overlay_here
        ])
        .run(tauri::generate_context!())
        .expect("error while running ARC Overdrive");
}
