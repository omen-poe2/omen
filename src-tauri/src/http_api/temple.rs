use crate::pricing::ensure_price_cache;
use crate::state::SharedRuntime;
use crate::temple::{
    build_temple_economy_snapshot, load_temple_state, lookup_temple_unique, save_temple_state,
};
use axum::extract::{Query, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize, Default)]
pub(super) struct TempleEconomyQuery {
    #[serde(default)]
    force: Option<String>,
}

/// `GET /api/temple/economy` — live PoE 2 `1.0.1` Vaal Temple economy, room valuations,
/// solver weights, Soul Cores, Lineage Supports, Ancient Theses, Biomes, Limbs, Atlas Notables & Client.txt status.
pub(super) async fn api_temple_economy(
    State(rt): State<SharedRuntime>,
    Query(q): Query<TempleEconomyQuery>,
) -> Json<Value> {
    let force = q
        .force
        .as_deref()
        .map(|s| s == "1" || s.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    ensure_price_cache(&rt, force).await;

    let active_league = rt.active_league();
    let cache = match rt.price_cache.read() {
        Ok(g) => g.clone(),
        Err(_) => {
            return Json(json!({
                "ok": false,
                "error": "Price cache unavailable"
            }));
        }
    };
    let live = match rt.live.read() {
        Ok(g) => g.clone(),
        Err(_) => crate::state::LiveState::default(),
    };

    let snap = build_temple_economy_snapshot(&cache, &live, &active_league);
    Json(serde_json::to_value(snap).unwrap_or_else(|e| {
        json!({
            "ok": false,
            "error": format!("Failed to serialize temple economy snapshot: {}", e)
        })
    }))
}

/// `GET /api/temple/state` — loads persisted Temple Solver grid/planner state from `%APPDATA%\Omen\omen_temple_state.json`.
pub(super) async fn api_temple_state_get(State(rt): State<SharedRuntime>) -> Json<Value> {
    match load_temple_state(&rt.paths) {
        Some(env) => Json(json!({
            "ok": true,
            "exists": true,
            "savedAtUtc": env.saved_at_utc,
            "state": env.state,
        })),
        None => Json(json!({
            "ok": true,
            "exists": false,
            "savedAtUtc": Value::Null,
            "state": Value::Null,
        })),
    }
}

/// `POST /api/temple/state` — validates JSON object (`<= 512 KB`) and persists atomically.
/// Accepts either `{ "state": { ... } }` or a bare JSON object `{ ... }`.
pub(super) async fn api_temple_state_post(
    State(rt): State<SharedRuntime>,
    Json(body): Json<Value>,
) -> Json<Value> {
    let payload = match body {
        Value::Object(mut map) => {
            let is_wrapped = map.get("state").map(|v| v.is_object()).unwrap_or(false)
                && map
                    .keys()
                    .all(|k| k == "state" || k == "savedAtUtc" || k == "ok");
            if is_wrapped {
                map.remove("state").unwrap_or(Value::Null)
            } else {
                Value::Object(map)
            }
        }
        other => other,
    };

    match save_temple_state(&rt.paths, payload) {
        Ok(env) => Json(json!({
            "ok": true,
            "savedAtUtc": env.saved_at_utc,
        })),
        Err(err) => Json(json!({
            "ok": false,
            "error": err,
        })),
    }
}

#[derive(Deserialize, Default)]
pub(super) struct TempleUniqueLookupQuery {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    q: Option<String>,
}

/// `GET /api/temple/lookup-unique?name=...` — top 8 ranked unique matches for Ancient Reliquary Vault cards.
pub(super) async fn api_temple_lookup_unique(
    State(rt): State<SharedRuntime>,
    Query(params): Query<TempleUniqueLookupQuery>,
) -> Json<Value> {
    ensure_price_cache(&rt, false).await;

    let query = params
        .name
        .or(params.q)
        .unwrap_or_default()
        .trim()
        .to_string();
    let active_league = rt.active_league();
    let matches = match rt.price_cache.read() {
        Ok(cache) => lookup_temple_unique(&cache, &query, &active_league),
        Err(_) => Vec::new(),
    };

    Json(json!({
        "ok": true,
        "query": query,
        "matches": matches,
    }))
}
