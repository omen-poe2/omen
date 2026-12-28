//! HTTP API endpoints for Omen v8.8.0 Stash & Reward Lens (`/api/lens/*`).
//!
//! 100% GGG ToS-compliant: processes only manual user-supplied screenshots sent
//! via `POST /api/lens/scan`. Zero screen capture, zero Windows OCR, zero memory reading.

use crate::stash_lens::{
    build_status_response, scan_image, sync_templates, try_load_cached_index,
    BuildRelevanceContext, LensScanRequest,
};
use crate::state::{AppRuntime, SharedRuntime};
use axum::extract::State;
use axum::Json;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use base64::Engine;
use serde::Deserialize;
use serde_json::{json, Value};

const MAX_IMAGE_BYTES: usize = 24 * 1024 * 1024;
const MAX_BASE64_CHARS: usize = 34 * 1024 * 1024;

pub(super) async fn api_lens_status(State(rt): State<SharedRuntime>) -> Json<Value> {
    let status = build_status_response(&rt);
    Json(serde_json::to_value(status).unwrap_or_else(|_| json!({ "ok": false })))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct LensSyncBody {
    #[serde(default)]
    force: Option<bool>,
}

pub(super) async fn api_lens_sync_templates(
    State(rt): State<SharedRuntime>,
    body: Option<Json<LensSyncBody>>,
) -> Json<Value> {
    let force = body.and_then(|b| b.0.force).unwrap_or(false);
    let res = sync_templates(&rt, force).await;
    let mut status = build_status_response(&rt);
    if let Err(err) = res {
        status.ok = false;
        status.last_error = err;
    }
    Json(serde_json::to_value(status).unwrap_or_else(|_| json!({ "ok": false })))
}

fn decode_screenshot_base64(raw: &str) -> Result<Vec<u8>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Empty screenshot payload".to_string());
    }
    let payload = if let Some(comma) = trimmed.find(',') {
        let head = &trimmed[..comma];
        if head.starts_with("data:") && head.contains("base64") {
            &trimmed[comma + 1..]
        } else {
            trimmed
        }
    } else {
        trimmed
    };

    if payload.len() > MAX_BASE64_CHARS {
        return Err("Screenshot exceeds 24 MB size limit".to_string());
    }

    // Strip embedded whitespace/newlines cleanly before decoding
    let cleaned: String = payload.chars().filter(|c| !c.is_whitespace()).collect();
    if cleaned.is_empty() {
        return Err("Empty base64 image payload".to_string());
    }
    if cleaned.len() > MAX_BASE64_CHARS {
        return Err("Screenshot exceeds 24 MB size limit".to_string());
    }

    let bytes = STANDARD
        .decode(&cleaned)
        .or_else(|_| STANDARD_NO_PAD.decode(cleaned.trim_end_matches('=')))
        .map_err(|e| format!("Invalid base64 image data: {e}"))?;

    if bytes.is_empty() {
        return Err("Decoded image is empty".to_string());
    }
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err("Decoded screenshot exceeds 24 MB limit".to_string());
    }
    Ok(bytes)
}

pub(super) async fn api_lens_scan(
    State(rt): State<SharedRuntime>,
    Json(body): Json<LensScanRequest>,
) -> Json<Value> {
    let img_bytes = match decode_screenshot_base64(&body.image_base64) {
        Ok(b) => b,
        Err(err) => {
            return Json(json!({
                "ok": false,
                "error": err
            }));
        }
    };

    // Ensure price cache is warm
    let prices_ready = rt
        .price_cache
        .read()
        .map(|pc| pc.loaded)
        .unwrap_or(false);
    if !prices_ready {
        crate::pricing::ensure_price_cache(&rt, false).await;
    }

    // Ensure template index is ready (fast disk warm first, then async sync)
    let index = if let Some(cached) = try_load_cached_index(&rt) {
        cached
    } else {
        match sync_templates(&rt, false).await {
            Ok(idx) => idx,
            Err(err) => {
                return Json(json!({
                    "ok": false,
                    "error": err
                }));
            }
        }
    };

    let price_snapshot = rt
        .price_cache
        .read()
        .map(|pc| pc.clone())
        .unwrap_or_default();
    let active_league = rt.active_league();
    let build_ctx = BuildRelevanceContext::from_runtime(&rt);
    let mode_opt = body.mode.clone();

    let scan_res = tokio::task::spawn_blocking(move || -> Result<Value, String> {
        let dyn_img = image::load_from_memory(&img_bytes)
            .map_err(|e| format!("Unsupported or corrupt image format (PNG/JPEG/WebP expected): {e}"))?;
        let rgb = dyn_img.to_rgb8();
        let resp = scan_image(
            &rgb,
            mode_opt.as_deref(),
            &index,
            &price_snapshot,
            &active_league,
            &build_ctx,
        );
        serde_json::to_value(resp).map_err(|e| format!("Failed to serialize scan result: {e}"))
    })
    .await;

    match scan_res {
        Ok(Ok(val)) => Json(val),
        Ok(Err(err)) => Json(json!({ "ok": false, "error": err })),
        Err(err) => Json(json!({ "ok": false, "error": format!("Lens worker error: {err}") })),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct LensLogRoiItem {
    name: String,
    #[serde(default)]
    count: u32,
    #[serde(default)]
    total_ex: f64,
    #[serde(default)]
    category: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct LensLogRoiBody {
    #[serde(default)]
    items: Vec<LensLogRoiItem>,
    #[serde(default)]
    panel_label: Option<String>,
}

fn infer_lens_roi_category(name: &str, explicit: Option<&str>) -> String {
    if let Some(c) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
        return c.to_ascii_lowercase();
    }
    let lo = name.trim().to_ascii_lowercase();
    if lo.contains("soul core") {
        "soul_core".to_string()
    } else if lo.contains("rune") || lo.contains("idol") {
        "rune".to_string()
    } else if lo.contains("omen") {
        "omen".to_string()
    } else if lo.contains("essence") {
        "essence".to_string()
    } else if lo.contains("liquid ") || lo.contains("distilled ") {
        "emotion".to_string()
    } else if lo.contains("fragment") || lo.contains("splinter") || lo.contains("tablet") {
        "fragment".to_string()
    } else if lo.contains("orb") || lo.contains("mirror") || lo.contains("prism") {
        "currency".to_string()
    } else {
        "other".to_string()
    }
}

pub(super) async fn api_lens_log_to_roi(
    State(rt): State<SharedRuntime>,
    Json(body): Json<LensLogRoiBody>,
) -> Json<Value> {
    if body.items.is_empty() {
        return Json(json!({
            "ok": false,
            "error": "No items supplied to log",
            "loggedCount": 0,
            "loggedEx": 0.0
        }));
    }

    let source = match body
        .panel_label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(lbl) => {
            let slug: String = lbl
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                .take(24)
                .collect::<String>()
                .to_ascii_lowercase();
            if slug.is_empty() {
                "lens".to_string()
            } else {
                format!("lens_{}", slug)
            }
        }
        None => "lens".to_string(),
    };

    let now_ms = AppRuntime::now_ms();
    let mut logged_count: usize = 0;
    let mut logged_ex: f64 = 0.0;

    if let Ok(mut ledger) = rt.session_ledger.write() {
        for item in body.items {
            let name = item.name.trim();
            if name.is_empty() {
                continue;
            }
            let qty = item.count.max(1);
            let total_ex = if item.total_ex.is_finite() && item.total_ex >= 0.0 {
                item.total_ex
            } else {
                0.0
            };
            let unit_ex = total_ex / qty as f64;
            let category = infer_lens_roi_category(name, item.category.as_deref());
            let rec = ledger.log_drop(name, qty, unit_ex, category, &source, now_ms);
            logged_count += 1;
            logged_ex += rec.total_ex;
        }
    }

    if logged_count > 0 {
        rt.save_session_ledger();
    }

    let logged_ex_rounded = (logged_ex * 100.0).round() / 100.0;
    Json(json!({
        "ok": true,
        "loggedCount": logged_count,
        "loggedEx": logged_ex_rounded
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http_api::build_router;
    use crate::pob_engine::PoBEngineHandle;
    use crate::stash_lens::templates::{
        rgb_to_coarse_vec, rgb_to_full_vec, LensTemplateIndex, StackableTemplate,
    };
    use crate::state::{
        AppConfig, AppPaths, HudState, LiveState, LogParserContext, PriceCache, PriceItemRecord,
    };
    use axum::body::Body;
    use axum::http::{Method, Request, StatusCode};
    use http_body_util::BodyExt;
    use image::{ImageFormat, Rgb, RgbImage};
    use once_cell::sync::OnceCell;
    use std::collections::HashMap;
    use std::io::Cursor;
    use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU16, AtomicU32, AtomicU64, AtomicUsize};
    use std::sync::{Arc, Mutex, RwLock};
    use tower::ServiceExt;

    fn make_lens_test_runtime(tag: &str) -> (SharedRuntime, std::path::PathBuf) {
        let tmp_dir = std::env::temp_dir().join(format!(
            "omen-lens-api-test-{}-{}",
            tag,
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&tmp_dir);

        let mut pc = PriceCache::default();
        pc.loaded = true;
        pc.loaded_at = Some(chrono::Utc::now());
        pc.league = "Conquerors of Wraeclast".to_string();
        pc.divine_price = 300.0;
        pc.chaos_divine_price = 20.0;
        let div_rec = PriceItemRecord {
            name: "Divine Orb".to_string(),
            text: "Divine Orb".to_string(),
            current_price: 300.0,
            category_api_id: "currency".to_string(),
            icon_url: "https://assets.poe.ninja/poe2/image/currency/divine.webp".to_string(),
            item_id: None,
            chaos_price: 20.0,
            divine_price: 1.0,
            sparkline_7d: vec![290.0, 300.0],
            change_7d_pct: Some(3.4),
            volume: Some(1200),
            source: "poe.ninja".to_string(),
        };
        pc.by_name.insert("divine orb".to_string(), div_rec.clone());
        pc.by_text.insert("divine orb".to_string(), div_rec);
        pc.item_count = pc.by_name.len();

        let rt: SharedRuntime = Arc::new(AppRuntime {
            paths: AppPaths {
                app_data_dir: tmp_dir.clone(),
                resource_dir: tmp_dir.clone(),
                poe2_docs_dir: tmp_dir.clone(),
                build_planner_dir: tmp_dir.clone(),
                ini_path: tmp_dir.join("ini"),
                overrides_path: tmp_dir.join("overrides.filter"),
                config_path: tmp_dir.join("config.json"),
                state_path: tmp_dir.join("state.json"),
            },
            client_log: RwLock::new(None),
            config: RwLock::new(AppConfig::default()),
            live: RwLock::new(LiveState::default()),
            hud: RwLock::new(HudState::default()),
            price_cache: RwLock::new(pc),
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
            http_client: reqwest::Client::new(),
            pob_engine: PoBEngineHandle::spawn(Some(tmp_dir.join("nonexistent-bundle"))),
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
            active_league_cache: RwLock::new(Some("Conquerors of Wraeclast".to_string())),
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
            lens_state: Arc::new(crate::stash_lens::LensRuntimeState::new()),
        });
        (rt, tmp_dir)
    }

    async fn send_json(
        router: axum::Router,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut req_b = Request::builder().method(method).uri(uri);
        let req_body = if let Some(v) = body {
            req_b = req_b.header("content-type", "application/json");
            Body::from(v.to_string())
        } else {
            Body::empty()
        };
        let req = req_b.body(req_body).unwrap();
        let resp = router.oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let parsed: Value = serde_json::from_slice(&bytes).unwrap_or_else(|_| json!({}));
        (status, parsed)
    }

    #[tokio::test]
    async fn lens_status_scan_roi_and_cheatsheet_dto_contract() {
        let (rt, tmp_dir) = make_lens_test_runtime("dto");

        // Build a synthetic golden icon + matching template in memory
        let mut icon = RgbImage::from_pixel(70, 68, Rgb([14, 18, 48]));
        for y in 14..54 {
            for x in 15..55 {
                let dist = ((x as i32 - 35).pow(2) + (y as i32 - 34).pow(2)) as f32;
                if dist < 320.0 {
                    icon.put_pixel(x, y, Rgb([235, 195, 75]));
                }
            }
        }
        let tmpl = StackableTemplate {
            name: "Divine Orb".to_string(),
            category: "Currency".to_string(),
            icon_url: "https://assets.poe.ninja/poe2/image/currency/divine.webp".to_string(),
            coarse_vec: rgb_to_coarse_vec(&icon),
            full_vec: rgb_to_full_vec(&icon),
        };
        let idx = LensTemplateIndex {
            league: "Conquerors of Wraeclast".to_string(),
            manifest_hash: "test-hash".to_string(),
            stackables: vec![tmpl],
            uniques_by_fp: HashMap::new(),
            uncut_gems: Vec::new(),
        };
        *rt.lens_state.index.write().unwrap() = Some(Arc::new(idx));

        // 1. GET /api/lens/status
        let (st, status_json) =
            send_json(build_router(rt.clone()), Method::GET, "/api/lens/status", None).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(status_json["ok"], json!(true));
        assert_eq!(status_json["ready"], json!(true));
        assert_eq!(status_json["templateCount"], json!(1));
        assert_eq!(status_json["stackableCount"], json!(1));
        assert_eq!(status_json["uniqueCount"], json!(0));
        assert_eq!(status_json["divinePrice"], json!(300.0));
        assert_eq!(status_json["chaosPerDiv"], json!(20.0));

        // 2. GET /api/economy/cheatsheet
        let (st_cs, cs_json) = send_json(
            build_router(rt.clone()),
            Method::GET,
            "/api/economy/cheatsheet",
            None,
        )
        .await;
        assert_eq!(st_cs, StatusCode::OK);
        assert_eq!(cs_json["ok"], json!(true));

        // 3. POST /api/lens/scan with a cropped stash screenshot containing 1 Divine Orb cell
        let mut shot = RgbImage::from_pixel(880, 1060, Rgb([18, 16, 14]));
        for y in 0..68 {
            for x in 0..70 {
                shot.put_pixel(120 + x, 220 + y, *icon.get_pixel(x, y));
            }
        }
        let mut png_bytes = Vec::new();
        image::DynamicImage::ImageRgb8(shot)
            .write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
            .unwrap();
        let data_url = format!("data:image/png;base64,{}", STANDARD.encode(&png_bytes));

        let (st_scan, scan_json) = send_json(
            build_router(rt.clone()),
            Method::POST,
            "/api/lens/scan",
            Some(json!({ "imageBase64": data_url, "mode": "stash" })),
        )
        .await;
        assert_eq!(st_scan, StatusCode::OK);
        assert_eq!(scan_json["ok"], json!(true));
        assert_eq!(scan_json["matchedCells"], json!(1));
        assert_eq!(scan_json["stashTotalEx"], json!(300.0));
        assert_eq!(scan_json["grandTotalEx"], json!(300.0));
        assert_eq!(scan_json["bestPick"]["name"], json!("Divine Orb"));
        assert_eq!(scan_json["items"][0]["name"], json!("Divine Orb"));
        assert_eq!(scan_json["items"][0]["buildRelevant"], json!(true));
        assert_eq!(scan_json["items"][0]["buildNote"], json!("High-Value Craft / Core"));
        assert_eq!(scan_json["items"][0]["isBestPick"], json!(true));
        assert_eq!(scan_json["items"][0]["tier"], json!("jackpot"));
        assert_eq!(scan_json["aggregated"][0]["name"], json!("Divine Orb"));

        // 4. POST /api/lens/log-to-roi
        let (st_roi, roi_json) = send_json(
            build_router(rt.clone()),
            Method::POST,
            "/api/lens/log-to-roi",
            Some(json!({
                "panelLabel": "stash",
                "items": [{ "name": "Divine Orb", "count": 2, "totalEx": 600.0, "category": "currency" }]
            })),
        )
        .await;
        assert_eq!(st_roi, StatusCode::OK);
        assert_eq!(roi_json["ok"], json!(true));
        assert_eq!(roi_json["loggedCount"], json!(1));
        assert_eq!(roi_json["loggedEx"], json!(600.0));
        assert_eq!(rt.session_ledger.read().unwrap().loose_drops.len(), 1);

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}

