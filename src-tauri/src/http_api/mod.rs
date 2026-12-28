mod calc;
mod craft;
mod gear_skills;
mod imports;
mod lens;
mod state_hud;
mod temple;
#[cfg(test)]
mod tests;
mod tools;
mod trade;

#[allow(unused_imports)]
pub use gear_skills::{
    canonical_equip_slot_key, detect_equippable_slot_class, equip_gear_sync, gem_base_family,
    ingest_gem_sync, quick_item_title, strip_unusable_warning, EquipGearOutcome, IngestGemOutcome,
};
pub use imports::{apply_character_json_import, apply_pob_import_code};
pub use state_hud::apply_action_value;
pub use trade::fetch_active_poe2_league;

use crate::state::{AppRuntime, SharedRuntime};
use axum::http::{header, Method};
use axum::routing::{delete, get, post};
use axum::Router;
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
        .route("/api/status", get(state_hud::api_status))
        .route("/api/config", get(state_hud::api_config_get))
        .route("/api/state", get(state_hud::api_state))
        .route("/api/rescan", post(state_hud::api_rescan))
        .route("/api/build", get(state_hud::api_build))
        .route("/api/tree", get(state_hud::api_tree))
        .route("/api/pob-import", post(imports::api_pob_import))
        .route("/api/pob-import/nodes", post(state_hud::api_post_pob_import_nodes))
        .route("/api/bonuses", post(state_hud::api_post_bonuses))
        .route("/api/pob-target", post(imports::api_pob_target))
        .route("/api/starter-builds", get(imports::api_starter_builds))
        .route("/api/starter-builds/apply", post(imports::api_starter_builds_apply))
        .route("/api/gear/equip", post(gear_skills::api_gear_equip))
        .route("/api/gem-advice", get(gear_skills::api_gem_advice))
        .route("/api/sync/status", get(imports::api_sync_status))
        .route("/api/profile", post(imports::api_post_profile))
        .route("/api/clipboard-pob/dismiss", post(imports::api_clipboard_pob_dismiss))
        .route("/api/import/character-json", post(imports::api_import_character_json))
        .route("/api/oauth/status", get(imports::api_oauth_status))
        .route("/api/oauth/config", post(imports::api_oauth_config))
        .route("/api/oauth/login", post(imports::api_oauth_login))
        .route("/api/oauth/logout", post(imports::api_oauth_logout))
        .route("/api/oauth/characters", get(imports::api_oauth_characters))
        .route("/api/oauth/import", post(imports::api_oauth_import))
        .route(
            "/api/pob/watcher",
            get(imports::api_pob_watcher_get).post(imports::api_pob_watcher_post),
        )
        .route("/api/pob/import-file", post(imports::api_pob_import_file))
        .route("/api/calc/status", get(calc::api_calc_status))
        .route("/api/calc/character", get(calc::api_calc_character))
        .route("/api/calc/sync", post(calc::api_calc_sync))
        .route("/api/calc/config", post(calc::api_calc_config))
        .route("/api/calc/compare", post(calc::api_calc_compare))
        .route("/api/calc/compare-cart", post(calc::api_calc_compare_cart))
        .route("/api/calc/craft-analysis", post(calc::api_calc_craft_analysis))
        .route("/api/calc/craft-preview", post(calc::api_calc_craft_preview))
        .route("/api/calc/buy-vs-craft", post(calc::api_calc_buy_vs_craft))
        .route("/api/craft/catalog", get(craft::api_craft_catalog))
        .route("/api/craft/pool", post(craft::api_craft_pool))
        .route("/api/craft/parse", post(craft::api_craft_parse))
        .route("/api/craft/emulate", post(craft::api_craft_emulate))
        .route("/api/craft/unveil", post(craft::api_craft_unveil))
        .route("/api/craft/edit", post(craft::api_craft_edit))
        .route("/api/craft/eval", post(craft::api_craft_eval))
        .route("/api/craft/calculate", post(craft::api_craft_calculate))
        .route("/api/craft/auto-target", post(craft::api_craft_auto_target))
        .route("/api/craft/simulate", post(craft::api_craft_simulate))
        .route("/api/craft/recombine", post(craft::api_craft_recombine))
        .route(
            "/api/craft/stash",
            get(craft::api_craft_stash_get).post(craft::api_craft_stash_save),
        )
        .route("/api/craft/stash/:id", delete(craft::api_craft_stash_delete))
        .route("/api/calc/trade-url", post(trade::api_calc_trade_url))
        .route("/api/trade2/price-check-query", post(trade::api_calc_trade_url))
        .route("/api/calc/trade-listings", post(trade::api_calc_trade_listings))
        .route("/api/trade2/live-price-check", post(trade::api_calc_trade_listings))
        .route("/api/calc/market-upgrades", post(trade::api_calc_market_upgrades))
        .route("/api/calc/build-diagnosis", get(trade::api_calc_build_diagnosis))
        .route("/api/calc/slot-weights", get(trade::api_calc_slot_weights))
        .route("/api/calc/advisor/slots", get(trade::api_calc_advisor_slots))
        .route("/api/calc/advisor/uniques", get(calc::api_calc_advisor_uniques))
        .route("/api/calc/advisor/runes", get(calc::api_calc_advisor_runes))
        .route("/api/calc/advisor/anoints", get(calc::api_calc_advisor_anoints))
        .route(
            "/api/calc/tree/node-power",
            get(calc::api_calc_tree_node_power_get).post(calc::api_calc_tree_node_power_post),
        )
        .route(
            "/api/calc/skills",
            get(gear_skills::api_calc_skills_get).post(gear_skills::api_calc_skills_post),
        )
        .route("/api/calc/gems", get(gear_skills::api_calc_gems_get))
        .route("/api/calc/export-pob", post(gear_skills::api_calc_export_pob))
        .route("/api/pob/update-status", get(gear_skills::api_pob_update_status))
        .route("/api/pob/update", post(gear_skills::api_pob_update))
        .route("/api/pob/rollback", post(gear_skills::api_pob_rollback))
        .route(
            "/api/waystone/profile",
            get(tools::api_waystone_profile_get).post(tools::api_waystone_profile_post),
        )
        .route("/api/waystone/evaluate", post(tools::api_waystone_evaluate))
        .route("/api/waystone/batch", post(tools::api_waystone_batch))
        .route("/api/waystone/regex", post(tools::api_waystone_regex))
        .route("/api/waystone/f10-pin", post(tools::api_waystone_f10_pin))
        .route("/api/league", get(trade::api_league).post(trade::api_league_post))
        .route("/api/leagues", get(trade::api_leagues_get))
        .route("/api/price", get(trade::api_price))
        .route("/api/economy/rates", get(trade::api_economy_rates))
        .route("/api/economy/cheatsheet", get(trade::api_economy_cheatsheet))
        .route("/api/lens/status", get(lens::api_lens_status))
        .route("/api/lens/sync-templates", post(lens::api_lens_sync_templates))
        .route(
            "/api/lens/scan",
            post(lens::api_lens_scan)
                .layer(axum::extract::DefaultBodyLimit::max(32 * 1024 * 1024)),
        )
        .route("/api/lens/log-to-roi", post(lens::api_lens_log_to_roi))
        .route("/api/temple/economy", get(temple::api_temple_economy))
        .route(
            "/api/temple/state",
            get(temple::api_temple_state_get).post(temple::api_temple_state_post),
        )
        .route("/api/temple/lookup-unique", get(temple::api_temple_lookup_unique))
        .route("/api/roi/session", get(tools::api_roi_session))
        .route("/api/roi/log-drop", post(tools::api_roi_log_drop))
        .route("/api/roi/drop/:id", delete(tools::api_roi_delete_drop))
        .route("/api/roi/map-cost", post(tools::api_roi_map_cost))
        .route("/api/roi/dump-stage", post(tools::api_roi_dump_stage))
        .route("/api/roi/reset-session", post(tools::api_roi_reset_session))
        .route("/api/guides", get(tools::api_guides_list))
        .route("/api/guides/active", get(tools::api_guides_active))
        .route("/api/guides/import", post(tools::api_guides_import))
        .route("/api/guides/select", post(tools::api_guides_select))
        .route("/api/guides/export", post(tools::api_guides_export))
        .route("/api/guides/:id", delete(tools::api_guides_delete))
        .route("/api/macros", get(tools::api_macros_get).post(tools::api_macros_post))
        .route("/api/macros/trigger", post(tools::api_macros_trigger))
        .route("/api/tail", get(state_hud::api_tail))
        .route("/api/clipboard", get(state_hud::api_clipboard))
        .route("/api/config-health", get(state_hud::api_config_health))
        .route("/api/backup-config", post(state_hud::api_backup_config))
        .route("/api/overrides", get(state_hud::api_get_overrides).post(state_hud::api_post_overrides))
        .route("/api/action", post(state_hud::api_post_action))
        .route("/api/actions", get(state_hud::api_get_actions))
        .route("/api/hud", get(state_hud::api_get_hud).post(state_hud::api_post_hud))
        .route("/api/open-url", post(state_hud::api_open_url))
        .route("/api/pick-client-log", post(state_hud::api_pick_client_log))
        .route("/api/open-docs-folder", post(state_hud::api_open_docs_folder))
        .route("/api/popup-item", get(state_hud::api_popup_item))
        .route("/api/whisper-bar", get(state_hud::api_get_whisper_bar).post(state_hud::api_dismiss_whisper_bar))
        .route("/api/send-chat", post(state_hud::api_send_chat))
        .route("/api/copy-text", post(state_hud::api_copy_text))
        .route("/api/price-history", get(state_hud::api_price_history))
        .route("/api/art/proxy", get(state_hud::api_art_proxy))
        .layer(build_local_cors_layer())
        .with_state(rt)
}

pub(super) fn active_class_and_weapon(rt: &AppRuntime) -> (String, Option<String>) {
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

pub(super) fn current_league(rt: &AppRuntime) -> String {
    rt.active_league()
}
