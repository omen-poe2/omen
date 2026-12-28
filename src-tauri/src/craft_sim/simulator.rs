//! Phase 3 — Multi-Core Native Rust Craft Sequence Simulator (`std::thread::scope`),
//! Debug Single-Trial Stepper, Cost Distribution Histograms, Per-Step Funnel,
//! Shopping List, Built-in PoE 2 `1.0.1.1` Presets & 1-Click Rule 10 Markdown Export.

use super::{
    apply_craft_action, apply_unveil_choice, compute_local_stats, evaluate_goal,
    CraftGoalSpec, CraftItemState, CraftLocalStats, CraftPriceTable, FastRng,
};
use crate::pob_engine::{CraftBaseEntry, CraftStudioModPool};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftSimRoute {
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub goal: CraftGoalSpec,
    /// Target step `id`, OR `"SUCCESS"`, `"RESTART"`, `"STOP"`
    pub next_step_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftSimStep {
    pub id: String,
    #[serde(default)]
    pub label: String,
    /// Any `apply_craft_action` action id, OR `"check_only"` (pure branching gate)
    pub action: String,
    #[serde(default)]
    pub omens: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub param: Option<String>,
    /// `"goal_first"` | `"max_pob_score"` | `"highest_ilvl"`
    #[serde(default = "default_unveil_strat")]
    pub unveil_strategy: String,
    #[serde(default)]
    pub routes: Vec<CraftSimRoute>,
    /// Fallback when no route matched: step `id`, `"LOOP"` (retry same step), `"RESTART"`, `"STOP"`, or `"SUCCESS"`
    #[serde(default = "default_restart")]
    pub fallback_next: String,
    #[serde(default = "default_max_loops")]
    pub max_loops: u32,
    #[serde(default)]
    pub notes: String,
}

fn default_unveil_strat() -> String {
    "goal_first".to_string()
}
fn default_restart() -> String {
    "RESTART".to_string()
}
fn default_max_loops() -> u32 {
    25
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftRecipeSpec {
    #[serde(default)]
    pub name: String,
    pub base_name: String,
    #[serde(default = "default_ilvl")]
    pub item_level: u32,
    #[serde(default)]
    pub base_cost_ex: f64,
    #[serde(default)]
    pub start_item: Option<CraftItemState>,
    #[serde(default)]
    pub steps: Vec<CraftSimStep>,
    #[serde(default = "default_max_steps")]
    pub max_steps_per_trial: u32,
}

fn default_ilvl() -> u32 {
    82
}
fn default_max_steps() -> u32 {
    250
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftSimulateRequest {
    pub recipe: CraftRecipeSpec,
    /// Number of Monte Carlo trials (`100..=50_000`; default `5_000`)
    #[serde(default = "default_trials")]
    pub trials: usize,
    #[serde(default)]
    pub debug_single_trial: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
}

fn default_trials() -> usize {
    5000
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftCostBucket {
    pub from_ex: f64,
    pub to_ex: f64,
    pub count: usize,
    pub pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftStepFunnelRow {
    pub step_id: String,
    pub label: String,
    pub executions: u64,
    pub successes: u64,
    pub restarts: u64,
    pub avg_spent_ex: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftShoppingItem {
    pub name: String,
    pub avg_qty: f64,
    pub p90_qty: f64,
    pub unit_ex: f64,
    pub avg_cost_ex: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftDebugFrame {
    pub step_num: u32,
    pub step_id: String,
    pub action: String,
    pub summary: String,
    pub spent_total_ex: f64,
    pub transition: String,
    pub item: CraftItemState,
    pub raw_text: String,
    pub local_stats: CraftLocalStats,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftSampleOutcome {
    pub cost_ex: f64,
    pub cost_div: f64,
    pub bases_used: u32,
    pub item: CraftItemState,
    pub raw_text: String,
    pub local_stats: CraftLocalStats,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftSimulateResponse {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub trials_run: usize,
    pub successes: usize,
    pub success_rate_pct: f64,
    pub threads_used: usize,
    pub min_cost_ex: f64,
    pub p25_cost_ex: f64,
    pub p50_cost_ex: f64,
    pub mean_cost_ex: f64,
    pub p75_cost_ex: f64,
    pub p90_cost_ex: f64,
    pub p99_cost_ex: f64,
    pub p50_cost_div: f64,
    pub p90_cost_div: f64,
    pub mean_cost_div: f64,
    pub avg_bases_used: f64,
    pub histogram: Vec<CraftCostBucket>,
    pub funnel: Vec<CraftStepFunnelRow>,
    pub shopping_list: Vec<CraftShoppingItem>,
    pub sample_outcomes: Vec<CraftSampleOutcome>,
    #[serde(default)]
    pub debug_trace: Vec<CraftDebugFrame>,
    pub rule10_markdown: String,
    pub elapsed_ms: u64,
}

struct TrialAgg {
    successes: usize,
    costs: Vec<f64>,
    total_cost_all_trials: f64,
    total_bases_all_trials: u64,
    total_currency_all_trials: HashMap<String, u64>,
    step_execs: Vec<u64>,
    step_ok: Vec<u64>,
    step_restarts: Vec<u64>,
    step_cost: Vec<f64>,
    currency_counts: HashMap<String, Vec<u32>>,
    samples: Vec<(f64, u32, CraftItemState)>,
}

fn run_one_trial(
    recipe: &CraftRecipeSpec,
    step_idx_by_id: &HashMap<String, usize>,
    base: Option<&CraftBaseEntry>,
    pool: &CraftStudioModPool,
    prices: &CraftPriceTable,
    rng: &mut FastRng,
    record_debug: bool,
) -> (
    bool,
    f64,
    u32,
    Vec<(usize, f64, bool, bool)>,
    HashMap<String, u32>,
    CraftItemState,
    Vec<CraftDebugFrame>,
) {
    let (pool_max_p, pool_max_s) = if pool.max_prefixes == 0 && pool.max_suffixes == 0 {
        (3, 3)
    } else {
        (pool.max_prefixes, pool.max_suffixes)
    };
    let make_fresh = || {
        if let Some(ref st) = recipe.start_item {
            st.clone()
        } else if let Some(b) = base {
            CraftItemState::from_base(b, recipe.item_level, pool_max_p, pool_max_s)
        } else {
            CraftItemState {
                name: recipe.base_name.clone(),
                base_name: recipe.base_name.clone(),
                item_type: pool.item_type.clone(),
                rarity: "NORMAL".to_string(),
                item_level: recipe.item_level,
                max_prefixes: pool_max_p,
                max_suffixes: pool_max_s,
                ..Default::default()
            }
        }
    };

    let mut item = make_fresh();
    let mut total_ex = recipe.base_cost_ex.max(0.0);
    let mut bases_used = 1u32;
    let mut cur_step_idx = 0usize;
    let mut step_loops: Vec<u32> = vec![0; recipe.steps.len()];
    let mut step_events: Vec<(usize, f64, bool, bool)> = Vec::new();
    let mut cur_used: HashMap<String, u32> = HashMap::new();
    if recipe.base_cost_ex > 0.0 {
        *cur_used.entry(format!("Base: {}", recipe.base_name)).or_insert(0) += 1;
    }
    let mut trace = Vec::new();
    let max_steps = recipe.max_steps_per_trial.clamp(10, 2000);

    for step_num in 1..=max_steps {
        if cur_step_idx >= recipe.steps.len() {
            break;
        }
        let step = &recipe.steps[cur_step_idx];
        let mut step_cost = 0.0;
        let mut action_summary = "Condition check".to_string();

        if !step.action.eq_ignore_ascii_case("check_only") {
            let mut out = apply_craft_action(
                &item,
                &step.action,
                &step.omens,
                step.param.as_deref(),
                false,
                base,
                pool,
                prices,
                rng,
            );
            if out.ok {
                step_cost += out.cost_ex;
                total_ex += out.cost_ex;
                for c in &out.consumed {
                    *cur_used.entry(c.clone()).or_insert(0) += 1;
                }
                action_summary = out.summary.clone();

                // Auto-resolve Desecration unveil according to step.unveil_strategy
                if let Some(ref pend) = out.item.pending_unveil {
                    let pick_opt = |item_s: &CraftItemState, opts: &[super::CraftUnveilOption], rng_s: &mut FastRng| -> (usize, bool) {
                        // First check if any option satisfies any route goal!
                        if step.unveil_strategy != "highest_ilvl" {
                            for (oi, _) in opts.iter().enumerate() {
                                let res = apply_unveil_choice(item_s, Some(oi), false, base, pool, prices, rng_s);
                                if res.ok && step.routes.iter().any(|r| evaluate_goal(&res.item, base, pool, &r.goal)) {
                                    return (oi, true);
                                }
                            }
                        }
                        if step.unveil_strategy == "max_pob_score" {
                            let best_i = opts
                                .iter()
                                .enumerate()
                                .max_by(|(_, a), (_, b)| a.delta_score.partial_cmp(&b.delta_score).unwrap_or(std::cmp::Ordering::Equal))
                                .map(|(i, _)| i)
                                .unwrap_or(0);
                            return (best_i, false);
                        }
                        let best_i = opts.iter().enumerate().max_by_key(|(_, a)| a.level).map(|(i, _)| i).unwrap_or(0);
                        (best_i, false)
                    };

                    let score_opt = |opt: &super::CraftUnveilOption| -> f64 {
                        if step.unveil_strategy == "max_pob_score" {
                            opt.delta_score + (opt.level as f64) * 1e-6
                        } else {
                            (opt.level as f64) + opt.delta_score * 1e-6
                        }
                    };

                    let (mut best_i, hit_goal) = pick_opt(&out.item, &pend.options, rng);
                    if !hit_goal && !pend.rerolled {
                        let init_score = pend
                            .options
                            .get(best_i)
                            .map(&score_opt)
                            .unwrap_or(f64::NEG_INFINITY);
                        let rer = apply_unveil_choice(&out.item, None, true, base, pool, prices, rng);
                        if rer.ok {
                            let rer_pick = rer.item.pending_unveil.as_ref().map(|pend2| {
                                let (rer_i, rer_hit) = pick_opt(&rer.item, &pend2.options, rng);
                                let rer_score = pend2
                                    .options
                                    .get(rer_i)
                                    .map(&score_opt)
                                    .unwrap_or(f64::NEG_INFINITY);
                                (rer_i, rer_hit, rer_score)
                            });
                            if let Some((rer_i, rer_hit, rer_score)) = rer_pick {
                                // When routes are empty (max_pob_score / highest_ilvl), keep the better of initial 3 vs rerolled 3
                                // instead of blindly discarding a strong first-3 option!
                                if !step.routes.is_empty() || rer_hit || rer_score > init_score {
                                    out = rer;
                                    best_i = rer_i;
                                }
                            }
                        }
                    }
                    let unveiled = apply_unveil_choice(&out.item, Some(best_i), false, base, pool, prices, rng);
                    if unveiled.ok {
                        action_summary = format!("{} -> {}", action_summary, unveiled.summary);
                        out = unveiled;
                    }
                }
                item = out.item;
            } else {
                action_summary = out.error.unwrap_or_else(|| "Action not applicable".to_string());
            }
        }

        // Evaluate prioritized routes
        let mut next_target = step.fallback_next.clone();
        let mut matched_route = false;
        for rt in &step.routes {
            if evaluate_goal(&item, base, pool, &rt.goal) {
                next_target = rt.next_step_id.clone();
                matched_route = true;
                break;
            }
        }

        let is_restart = next_target.eq_ignore_ascii_case("RESTART");
        let is_success = next_target.eq_ignore_ascii_case("SUCCESS");
        step_events.push((cur_step_idx, step_cost, is_success || matched_route, is_restart));

        if record_debug {
            trace.push(CraftDebugFrame {
                step_num,
                step_id: step.id.clone(),
                action: step.action.clone(),
                summary: action_summary,
                spent_total_ex: (total_ex * 100.0).round() / 100.0,
                transition: next_target.clone(),
                raw_text: item.to_poe2_item_text(base, false),
                local_stats: compute_local_stats(&item, base),
                item: item.clone(),
            });
        }

        if is_success {
            return (true, total_ex, bases_used, step_events, cur_used, item, trace);
        }
        if next_target.eq_ignore_ascii_case("STOP") {
            return (false, total_ex, bases_used, step_events, cur_used, item, trace);
        }
        if is_restart {
            item = make_fresh();
            bases_used += 1;
            total_ex += recipe.base_cost_ex.max(0.0);
            if recipe.base_cost_ex > 0.0 {
                *cur_used.entry(format!("Base: {}", recipe.base_name)).or_insert(0) += 1;
            }
            cur_step_idx = 0;
            step_loops.fill(0);
            continue;
        }
        if next_target.eq_ignore_ascii_case("LOOP") {
            step_loops[cur_step_idx] += 1;
            if step_loops[cur_step_idx] >= step.max_loops.max(1) {
                // Force restart on loop overflow
                item = make_fresh();
                bases_used += 1;
                total_ex += recipe.base_cost_ex.max(0.0);
                if recipe.base_cost_ex > 0.0 {
                    *cur_used.entry(format!("Base: {}", recipe.base_name)).or_insert(0) += 1;
                }
                if let Some(last_ev) = step_events.last_mut() {
                    last_ev.3 = true;
                }
                cur_step_idx = 0;
                step_loops.fill(0);
            }
            continue;
        }

        if let Some(&next_i) = step_idx_by_id.get(&next_target) {
            if next_i == cur_step_idx {
                step_loops[cur_step_idx] += 1;
                if step_loops[cur_step_idx] >= step.max_loops.max(1) {
                    item = make_fresh();
                    bases_used += 1;
                    total_ex += recipe.base_cost_ex.max(0.0);
                    if recipe.base_cost_ex > 0.0 {
                        *cur_used.entry(format!("Base: {}", recipe.base_name)).or_insert(0) += 1;
                    }
                    if let Some(last_ev) = step_events.last_mut() {
                        last_ev.3 = true;
                    }
                    cur_step_idx = 0;
                    step_loops.fill(0);
                    continue;
                }
            }
            cur_step_idx = next_i;
        } else if cur_step_idx + 1 < recipe.steps.len() {
            cur_step_idx += 1;
        } else {
            return (false, total_ex, bases_used, step_events, cur_used, item, trace);
        }
    }

    (false, total_ex, bases_used, step_events, cur_used, item, trace)
}

/// Runs multi-core Rust Monte Carlo simulation across available CPU threads (`std::thread::scope`).
pub fn run_craft_simulation(
    req: &CraftSimulateRequest,
    base: Option<&CraftBaseEntry>,
    pool: &CraftStudioModPool,
    prices: &CraftPriceTable,
) -> CraftSimulateResponse {
    let t0 = std::time::Instant::now();
    let recipe = &req.recipe;
    if recipe.steps.is_empty() {
        return CraftSimulateResponse {
            ok: false,
            error: Some("Add at least one step to the Simulator flowchart.".to_string()),
            ..Default::default()
        };
    }

    let step_idx_by_id: HashMap<String, usize> = recipe
        .steps
        .iter()
        .enumerate()
        .map(|(i, s)| (s.id.clone(), i))
        .collect();

    if req.debug_single_trial {
        let mut rng = req.seed.map(FastRng::from_seed).unwrap_or_else(FastRng::from_entropy);
        let (ok_hit, cost, bases, _, _, final_item, trace) =
            run_one_trial(recipe, &step_idx_by_id, base, pool, prices, &mut rng, true);
        let rule10 = generate_rule10_markdown(recipe, cost, cost, bases as f64, &[]);
        return CraftSimulateResponse {
            ok: true,
            error: None,
            trials_run: 1,
            successes: if ok_hit { 1 } else { 0 },
            success_rate_pct: if ok_hit { 100.0 } else { 0.0 },
            threads_used: 1,
            min_cost_ex: r2(cost),
            p25_cost_ex: r2(cost),
            p50_cost_ex: r2(cost),
            mean_cost_ex: r2(cost),
            p75_cost_ex: r2(cost),
            p90_cost_ex: r2(cost),
            p99_cost_ex: r2(cost),
            p50_cost_div: prices.to_div(cost),
            p90_cost_div: prices.to_div(cost),
            mean_cost_div: prices.to_div(cost),
            avg_bases_used: bases as f64,
            histogram: Vec::new(),
            funnel: Vec::new(),
            shopping_list: Vec::new(),
            sample_outcomes: vec![CraftSampleOutcome {
                cost_ex: r2(cost),
                cost_div: prices.to_div(cost),
                bases_used: bases,
                raw_text: final_item.to_poe2_item_text(base, false),
                local_stats: compute_local_stats(&final_item, base),
                item: final_item,
            }],
            debug_trace: trace,
            rule10_markdown: rule10,
            elapsed_ms: t0.elapsed().as_millis() as u64,
        };
    }

    let trials = req.trials.clamp(100, 50_000);
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 12);
    let threads_used = if trials < 500 { 1 } else { cores };
    let base_seed = req.seed.unwrap_or(0x07E4_2026);
    let n_steps = recipe.steps.len();

    let aggs: Vec<TrialAgg> = std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(threads_used);
        let chunk = trials / threads_used;
        let rem = trials % threads_used;
        for tid in 0..threads_used {
            let my_n = chunk + if tid < rem { 1 } else { 0 };
            let seed = base_seed.wrapping_add((tid as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let step_map = &step_idx_by_id;
            handles.push(scope.spawn(move || {
                let mut rng = FastRng::from_seed(seed);
                let mut agg = TrialAgg {
                    successes: 0,
                    costs: Vec::with_capacity(my_n),
                    total_cost_all_trials: 0.0,
                    total_bases_all_trials: 0,
                    total_currency_all_trials: HashMap::new(),
                    step_execs: vec![0; n_steps],
                    step_ok: vec![0; n_steps],
                    step_restarts: vec![0; n_steps],
                    step_cost: vec![0.0; n_steps],
                    currency_counts: HashMap::new(),
                    samples: Vec::with_capacity(3),
                };
                for _ in 0..my_n {
                    let (hit, cost, bases, events, used, item, _) =
                        run_one_trial(recipe, step_map, base, pool, prices, &mut rng, false);
                    // Unconditional renewal accounting: track ALL trials (succeeded, stopped, AND truncated)
                    // so survivorship bias never hides failed-branch / stopped spend!
                    agg.total_cost_all_trials += cost;
                    agg.total_bases_all_trials += bases as u64;
                    for (k, &v) in &used {
                        *agg.total_currency_all_trials.entry(k.clone()).or_insert(0) += v as u64;
                    }
                    for (si, sc, ok_step, is_rst) in events {
                        agg.step_execs[si] += 1;
                        agg.step_cost[si] += sc;
                        if ok_step { agg.step_ok[si] += 1; }
                        if is_rst { agg.step_restarts[si] += 1; }
                    }
                    if hit {
                        agg.successes += 1;
                        agg.costs.push(cost);
                        for (k, v) in used {
                            agg.currency_counts.entry(k).or_default().push(v);
                        }
                        if agg.samples.len() < 3 {
                            agg.samples.push((cost, bases, item));
                        }
                    }
                }
                agg
            }));
        }
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });

    let mut all_costs: Vec<f64> = Vec::with_capacity(trials);
    let mut successes = 0usize;
    let mut total_cost_all_trials = 0.0f64;
    let mut total_bases_all_trials = 0u64;
    let mut total_cur_all_trials: HashMap<String, u64> = HashMap::new();
    let mut step_execs = vec![0u64; n_steps];
    let mut step_ok = vec![0u64; n_steps];
    let mut step_restarts = vec![0u64; n_steps];
    let mut step_cost = vec![0.0f64; n_steps];
    let mut cur_all: HashMap<String, Vec<u32>> = HashMap::new();
    let mut raw_samples: Vec<(f64, u32, CraftItemState)> = Vec::new();

    for a in aggs {
        successes += a.successes;
        total_cost_all_trials += a.total_cost_all_trials;
        total_bases_all_trials += a.total_bases_all_trials;
        for (k, v) in a.total_currency_all_trials {
            *total_cur_all_trials.entry(k).or_insert(0) += v;
        }
        all_costs.extend(a.costs);
        for i in 0..n_steps {
            step_execs[i] += a.step_execs[i];
            step_ok[i] += a.step_ok[i];
            step_restarts[i] += a.step_restarts[i];
            step_cost[i] += a.step_cost[i];
        }
        for (k, v) in a.currency_counts {
            cur_all.entry(k).or_default().extend(v);
        }
        raw_samples.extend(a.samples);
    }

    all_costs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n_ok = all_costs.len();
    // Unconditional renewal expected cost / bases per completed craft
    let mean_ex = if successes > 0 {
        total_cost_all_trials / successes as f64
    } else {
        0.0
    };
    let min_ex = all_costs.first().copied().unwrap_or(0.0);
    let p25 = pct_at(&all_costs, 0.25);
    let p50 = pct_at(&all_costs, 0.50);
    let p75 = pct_at(&all_costs, 0.75);
    let p90 = pct_at(&all_costs, 0.90);
    let p99 = pct_at(&all_costs, 0.99);
    let avg_bases = if successes > 0 {
        r2(total_bases_all_trials as f64 / successes as f64)
    } else {
        0.0
    };

    let histogram = build_histogram(&all_costs, 10);
    let funnel: Vec<CraftStepFunnelRow> = recipe
        .steps
        .iter()
        .enumerate()
        .map(|(i, s)| CraftStepFunnelRow {
            step_id: s.id.clone(),
            label: if s.label.is_empty() { s.action.clone() } else { s.label.clone() },
            executions: step_execs[i],
            successes: step_ok[i],
            restarts: step_restarts[i],
            avg_spent_ex: if trials > 0 { r2(step_cost[i] / trials as f64) } else { 0.0 },
        })
        .collect();

    let mut shopping_list: Vec<CraftShoppingItem> = total_cur_all_trials
        .into_iter()
        .map(|(name, total_qty)| {
            let mut counts = cur_all.remove(&name).unwrap_or_default();
            // Pad missing successes with 0 so P90 reflects full success distribution
            while counts.len() < n_ok {
                counts.push(0);
            }
            counts.sort_unstable();
            let avg_q = if successes > 0 {
                total_qty as f64 / successes as f64
            } else {
                0.0
            };
            let p90_i = ((n_ok as f64 * 0.90) as usize).min(counts.len().saturating_sub(1));
            let p90_q = if n_ok > 0 {
                counts.get(p90_i).copied().unwrap_or(0) as f64
            } else {
                0.0
            };
            let unit_ex = if name.starts_with("Base: ") {
                recipe.base_cost_ex
            } else {
                prices.lookup_ex(&name)
            };
            CraftShoppingItem {
                name,
                avg_qty: r2(avg_q),
                p90_qty: r2(p90_q),
                unit_ex: r2(unit_ex),
                avg_cost_ex: r2(avg_q * unit_ex),
            }
        })
        .collect();
    shopping_list.sort_by(|a, b| b.avg_cost_ex.partial_cmp(&a.avg_cost_ex).unwrap_or(std::cmp::Ordering::Equal));

    raw_samples.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut sample_outcomes = Vec::new();
    for idx_pick in [0usize, raw_samples.len() / 2, raw_samples.len().saturating_sub(1)] {
        if let Some((c, b_u, it)) = raw_samples.get(idx_pick) {
            if sample_outcomes.len() < 3 {
                sample_outcomes.push(CraftSampleOutcome {
                    cost_ex: r2(*c),
                    cost_div: prices.to_div(*c),
                    bases_used: *b_u,
                    raw_text: it.to_poe2_item_text(base, false),
                    local_stats: compute_local_stats(it, base),
                    item: it.clone(),
                });
            }
        }
    }

    let rule10 = generate_rule10_markdown(recipe, p50, p90, avg_bases, &shopping_list);

    CraftSimulateResponse {
        ok: true,
        error: None,
        trials_run: trials,
        successes,
        success_rate_pct: r2((successes as f64 / trials as f64) * 100.0),
        threads_used,
        min_cost_ex: r2(min_ex),
        p25_cost_ex: r2(p25),
        p50_cost_ex: r2(p50),
        mean_cost_ex: r2(mean_ex),
        p75_cost_ex: r2(p75),
        p90_cost_ex: r2(p90),
        p99_cost_ex: r2(p99),
        p50_cost_div: prices.to_div(p50),
        p90_cost_div: prices.to_div(p90),
        mean_cost_div: prices.to_div(mean_ex),
        avg_bases_used: avg_bases,
        histogram,
        funnel,
        shopping_list,
        sample_outcomes,
        debug_trace: Vec::new(),
        rule10_markdown: rule10,
        elapsed_ms: t0.elapsed().as_millis() as u64,
    }
}

fn pct_at(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() as f64 - 1.0) * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn build_histogram(sorted: &[f64], bins: usize) -> Vec<CraftCostBucket> {
    if sorted.is_empty() || bins == 0 {
        return Vec::new();
    }
    let lo = sorted[0];
    let max_val = *sorted.last().unwrap();
    if (max_val - lo).abs() < 1e-9 {
        return vec![CraftCostBucket {
            from_ex: r2(lo),
            to_ex: r2(max_val),
            count: sorted.len(),
            pct: 100.0,
        }];
    }
    let p95 = pct_at(sorted, 0.95);
    let hi = if p95 > lo + 1e-9 { p95 } else { max_val };
    let step = (hi - lo) / bins as f64;
    let mut counts = vec![0usize; bins];
    for &v in sorted {
        let b = (((v - lo) / step).floor() as usize).min(bins - 1);
        counts[b] += 1;
    }
    let total = sorted.len() as f64;
    counts
        .into_iter()
        .enumerate()
        .map(|(i, c)| CraftCostBucket {
            from_ex: r2(lo + i as f64 * step),
            to_ex: if i + 1 == bins {
                r2(max_val)
            } else {
                r2(lo + (i + 1) as f64 * step)
            },
            count: c,
            pct: r2((c as f64 / total) * 100.0),
        })
        .collect()
}

pub fn generate_rule10_markdown(
    recipe: &CraftRecipeSpec,
    p50_ex: f64,
    p90_ex: f64,
    avg_bases: f64,
    shop: &[CraftShoppingItem],
) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "### Rule 10 Crafting Steps — {} (iLvl {})\n",
        if recipe.name.is_empty() { &recipe.base_name } else { &recipe.name },
        recipe.item_level
    ));
    out.push_str(&format!(
        "- **Base:** `{}` (iLvl {}, est. {:.1} bases avg)\n",
        recipe.base_name, recipe.item_level, avg_bases
    ));
    out.push_str(&format!(
        "- **Simulated Cost (Omen Craft Studio):** Median **{:.1} Ex** · P90 **{:.1} Ex**\n\n",
        p50_ex, p90_ex
    ));
    for (i, s) in recipe.steps.iter().enumerate() {
        let omen_txt = if s.omens.is_empty() {
            String::new()
        } else {
            format!(" + {}", s.omens.join(" + "))
        };
        let label = if s.label.is_empty() { &s.action } else { &s.label };
        out.push_str(&format!("{}. **{}** (`{}{}`)\n", i + 1, label, s.action, omen_txt));
    }
    if !shop.is_empty() {
        out.push_str("\n**Estimated Materials (Avg / P90):**\n");
        for item in shop.iter().take(8) {
            out.push_str(&format!(
                "- {} × {:.1} avg ({:.0} P90) — ~{:.1} Ex\n",
                item.name, item.avg_qty, item.p90_qty, item.avg_cost_ex
            ));
        }
    }
    out
}

fn r2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}
