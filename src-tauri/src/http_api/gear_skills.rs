use crate::guide_pack::{GuideRegistry, BUNDLED_ARC_GUIDE_ID};
use crate::pob_engine::{
    format_pob_weakness_note, get_pob_update_status, rollback_pob_runtime, run_pob_runtime_update,
    sync_live_to_pob, PobGemInput, PobImportedSkillGroup, PobSkillGroupInput,
};
use crate::state::{AppRuntime, LiveState, SharedRuntime};
use axum::extract::{Query, State};
use axum::Json;
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::time::Duration;

/// Converts PoB2's read-back `PobImportedSkillGroup` list into editable `PobSkillGroupInput` items.
pub(super) fn imported_skills_to_inputs(list: &[PobImportedSkillGroup]) -> Vec<PobSkillGroupInput> {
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

pub(super) fn sanitize_skill_groups(groups: Vec<PobSkillGroupInput>) -> Vec<PobSkillGroupInput> {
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
pub(super) struct ParsedGemClipboard {
    pub(super) name: String,
    pub(super) level: u32,
    pub(super) quality: u32,
    pub(super) is_support: bool,
    pub(super) is_spirit: bool,
    pub(super) socket_count: u32,
}

/// Parses a PoE 2 `Ctrl+C` Skill/Support/Spirit Gem clipboard block (`Rarity: Gem`),
/// stripping `"You cannot use this item. Its stats will be ignored"` FIRST,
/// strictly ignoring `Requirements:\nLevel: XX`, and rejecting Uncut Gems (CRITICAL-1 + v6.0 fix!).
pub(super) fn parse_poe2_gem_clipboard(raw: &str) -> Result<ParsedGemClipboard, String> {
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
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum TagParseState {
        Idle,
        AfterName,
        ExpectTags,
        Done,
    }
    let mut expect_name = false;
    let mut tag_state = TagParseState::Idle;
    let mut in_requirements = false;

    for line in &lines {
        let lo = line.to_ascii_lowercase();
        if line.starts_with("----") {
            in_requirements = false;
            tag_state = match tag_state {
                TagParseState::AfterName => TagParseState::ExpectTags,
                TagParseState::ExpectTags => TagParseState::Done,
                other => other,
            };
            continue;
        }
        if lo == "requirements:" {
            in_requirements = true;
            tag_state = TagParseState::Done;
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
            tag_state = TagParseState::AfterName;
            continue;
        }
        if matches!(tag_state, TagParseState::AfterName | TagParseState::ExpectTags) {
            tag_state = TagParseState::Done;
            if !line.contains(':') {
                // PoE 2 1.0 Persistent/Spirit/Buff/Mark/Curse gems copy with `Item Class: Skill Gems`
                // and a tag line after the first `--------` separator under the gem name — mark them
                // as buff/spirit so they never steal the `clear` role!
                let tags: Vec<&str> = lo.split(',').map(|t| t.trim()).collect();
                if tags.iter().any(|t| *t == "support") {
                    is_support = true;
                }
                let has_persistent_or_herald = tags.iter().any(|t| {
                    *t == "persistent"
                        || *t == "herald"
                        || *t == "aura"
                        || *t == "mark"
                        || *t == "curse"
                });
                let is_pure_buff = tags.iter().any(|t| *t == "buff")
                    && !tags.iter().any(|t| {
                        matches!(
                            *t,
                            "ammunition" | "projectile" | "strike" | "slam" | "spell" | "channelling"
                        )
                    });
                if has_persistent_or_herald || is_pure_buff {
                    is_spirit = true;
                }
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

        // Track the true post-sanitization group index so dropping an earlier default-attack or
        // empty group never shifts `last_scanned_skill_group` onto the wrong skill!
        let dropped_before = groups
            .iter()
            .take(updated_group.min(20))
            .filter(|g| {
                let mut valid_gems = g
                    .gems
                    .iter()
                    .take(10)
                    .map(|gm| gm.name.trim())
                    .filter(|nm| !nm.is_empty());
                match (valid_gems.next(), valid_gems.next()) {
                    (None, _) => true,
                    (Some(only), None) => crate::pob::is_trivial_default_attack_name(only),
                    _ => false,
                }
            })
            .count();
        let expected_lead_name = groups
            .get(updated_group)
            .and_then(|g| g.gems.iter().find(|gm| !gm.name.trim().is_empty()))
            .map(|gm| gm.name.trim().to_string())
            .unwrap_or_default();
        let expected_label = groups
            .get(updated_group)
            .map(|g| g.label.trim().to_string())
            .unwrap_or_default();

        let sanitized = sanitize_skill_groups(groups);
        let shifted_gi = updated_group.saturating_sub(dropped_before);
        let group_matches_expected = |g: &PobSkillGroupInput| -> bool {
            if !expected_lead_name.is_empty()
                && g.gems
                    .first()
                    .map(|gm| gm.name.eq_ignore_ascii_case(&expected_lead_name))
                    .unwrap_or(false)
            {
                return true;
            }
            if !expected_label.is_empty() && g.label.eq_ignore_ascii_case(&expected_label) {
                return true;
            }
            g.gems
                .iter()
                .any(|gm| gm.name.eq_ignore_ascii_case(&parsed.name))
        };
        let final_gi = if sanitized
            .get(shifted_gi)
            .map(group_matches_expected)
            .unwrap_or(false)
        {
            shifted_gi
        } else if !expected_lead_name.is_empty() {
            sanitized
                .iter()
                .position(|g| {
                    g.gems
                        .first()
                        .map(|gm| gm.name.eq_ignore_ascii_case(&expected_lead_name))
                        .unwrap_or(false)
                })
                .or_else(|| sanitized.iter().position(group_matches_expected))
                .unwrap_or_else(|| shifted_gi.min(sanitized.len().saturating_sub(1)))
        } else {
            sanitized
                .iter()
                .position(group_matches_expected)
                .unwrap_or_else(|| shifted_gi.min(sanitized.len().saturating_sub(1)))
        };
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
            *lg = if group_gem_count > 0 {
                Some(updated_group)
            } else {
                None
            };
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

pub(super) async fn api_calc_gems_get(State(rt): State<SharedRuntime>) -> Json<Value> {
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

/// Enriches editable `PobSkillGroupInput` JSON with PoB2's authoritative read-back gem metadata
/// (`color`, `isSupport`, `spiritCost`, `reqStr`, `reqDex`, `reqInt`) without polluting persisted `live.custom_skills`.
fn skills_with_sheet_metadata(
    inputs: &[PobSkillGroupInput],
    sheet_skills: &[PobImportedSkillGroup],
) -> Value {
    let mut groups_val = serde_json::to_value(inputs).unwrap_or_else(|_| json!([]));
    if let Some(groups_arr) = groups_val.as_array_mut() {
        let mut used_sheet_groups = vec![false; sheet_skills.len()];
        for (gi, g_val) in groups_arr.iter_mut().enumerate() {
            let lead_name = inputs
                .get(gi)
                .and_then(|g| g.gems.first())
                .map(|gm| gm.name.trim())
                .unwrap_or("");
            let g_label = inputs.get(gi).map(|g| g.label.trim()).unwrap_or("");

            let matched_sgi = if !lead_name.is_empty() {
                if sheet_skills
                    .get(gi)
                    .filter(|_| !used_sheet_groups[gi])
                    .and_then(|sg| sg.gems.first())
                    .map(|gm| gm.name.trim().eq_ignore_ascii_case(lead_name))
                    .unwrap_or(false)
                {
                    Some(gi)
                } else {
                    sheet_skills
                        .iter()
                        .enumerate()
                        .find(|(idx, sg)| {
                            !used_sheet_groups[*idx]
                                && sg
                                    .gems
                                    .first()
                                    .map(|gm| gm.name.trim().eq_ignore_ascii_case(lead_name))
                                    .unwrap_or(false)
                        })
                        .map(|(idx, _)| idx)
                }
            } else {
                None
            }
            .or_else(|| {
                if !g_label.is_empty() {
                    sheet_skills
                        .iter()
                        .enumerate()
                        .find(|(idx, sg)| {
                            !used_sheet_groups[*idx]
                                && sg.label.trim().eq_ignore_ascii_case(g_label)
                        })
                        .map(|(idx, _)| idx)
                } else {
                    None
                }
            })
            .or_else(|| {
                sheet_skills.get(gi).and_then(|sg| {
                    if used_sheet_groups[gi] {
                        return None;
                    }
                    let sg_lead = sg.gems.first().map(|gm| gm.name.trim()).unwrap_or("");
                    let sg_is_default_attack = sg.gems.len() == 1
                        && crate::pob::is_trivial_default_attack_name(sg_lead);
                    if sg_is_default_attack && !lead_name.is_empty() && !sg_lead.eq_ignore_ascii_case(lead_name) {
                        return None;
                    }
                    if lead_name.is_empty()
                        || sg_lead.eq_ignore_ascii_case(lead_name)
                        || inputs.len() == sheet_skills.len()
                    {
                        Some(gi)
                    } else {
                        None
                    }
                })
            });

            let Some(sgi) = matched_sgi else {
                continue;
            };
            used_sheet_groups[sgi] = true;
            let sheet_g = &sheet_skills[sgi];

            if let Some(gems_arr) = g_val.get_mut("gems").and_then(|v| v.as_array_mut()) {
                let mut used_sheet_gems = vec![false; sheet_g.gems.len()];
                for (mi, gem_val) in gems_arr.iter_mut().enumerate() {
                    let Some(obj) = gem_val.as_object_mut() else {
                        continue;
                    };
                    let nm = obj
                        .get("name")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .unwrap_or("");
                    let matched_mi = if !nm.is_empty() {
                        if sheet_g
                            .gems
                            .get(mi)
                            .filter(|_| !used_sheet_gems[mi])
                            .map(|sg| sg.name.trim().eq_ignore_ascii_case(nm))
                            .unwrap_or(false)
                        {
                            Some(mi)
                        } else {
                            let fam = gem_base_family(nm);
                            sheet_g
                                .gems
                                .iter()
                                .enumerate()
                                .find(|(idx, sg)| {
                                    !used_sheet_gems[*idx]
                                        && sg.name.trim().eq_ignore_ascii_case(nm)
                                })
                                .or_else(|| {
                                    if fam.is_empty() {
                                        None
                                    } else {
                                        sheet_g.gems.iter().enumerate().find(|(idx, sg)| {
                                            !used_sheet_gems[*idx]
                                                && gem_base_family(&sg.name) == fam
                                        })
                                    }
                                })
                                .map(|(idx, _)| idx)
                        }
                    } else {
                        None
                    }
                    .or_else(|| {
                        if mi < sheet_g.gems.len() && !used_sheet_gems[mi] {
                            Some(mi)
                        } else {
                            None
                        }
                    });

                    if let Some(sg_idx) = matched_mi {
                        used_sheet_gems[sg_idx] = true;
                        let sg = &sheet_g.gems[sg_idx];
                        if let Some(ref c) = sg.color {
                            obj.insert("color".to_string(), json!(c));
                        }
                        obj.insert("isSupport".to_string(), json!(sg.is_support));
                        obj.insert("spiritCost".to_string(), json!(sg.spirit_cost));
                        obj.insert("reqStr".to_string(), json!(sg.req_str));
                        obj.insert("reqDex".to_string(), json!(sg.req_dex));
                        obj.insert("reqInt".to_string(), json!(sg.req_int));
                    }
                }
            }
        }
    }
    groups_val
}

pub(super) async fn api_calc_skills_get(State(rt): State<SharedRuntime>) -> Json<Value> {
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
        let enriched = skills_with_sheet_metadata(&inputs, &sheet.skills);
        return Json(json!({
            "ok": true,
            "ready": st.ready,
            "freshScan": false,
            "lastScannedGroup": last_group,
            "customActive": custom_active,
            "skills": enriched,
            "rawSheetSkills": sheet.skills
        }));
    }

    let (fallback, cached_sheet_skills) = rt
        .live
        .read()
        .ok()
        .map(|l| {
            let s_skills = l
                .pob_calc
                .as_ref()
                .map(|s| s.skills.clone())
                .unwrap_or_default();
            let fb = l
                .custom_skills
                .clone()
                .unwrap_or_else(|| imported_skills_to_inputs(&s_skills));
            (fb, s_skills)
        })
        .unwrap_or_default();
    let enriched_fb = skills_with_sheet_metadata(&fallback, &cached_sheet_skills);

    Json(json!({
        "ok": true,
        "ready": st.ready,
        "freshScan": false,
        "lastScannedGroup": last_group,
        "customActive": custom_active,
        "skills": enriched_fb,
        "rawSheetSkills": cached_sheet_skills
    }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct CalcSkillsPostBody {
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

pub(super) async fn api_calc_skills_post(
    State(rt): State<SharedRuntime>,
    Json(body): Json<CalcSkillsPostBody>,
) -> Json<Value> {
    let mut parsed_gem_info: Option<Value> = None;
    let rev: u64;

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
        rev = rt.bump_state_rev();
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
        rev = rt.bump_state_rev();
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
        rev = out.state_rev;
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
        rev = rt.bump_state_rev();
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
            "stateRev": rev,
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
            let enriched = skills_with_sheet_metadata(&inputs, &sheet.skills);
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
                "stateRev": rev,
                "skills": enriched,
                "rawSheetSkills": sheet.skills,
                "parsedGem": parsed_gem_info,
                "sheet": sheet,
                "weaknessNote": weakness
            }))
        }
        Err(err) => Json(json!({ "ok": false, "error": err })),
    }
}

pub(super) async fn api_calc_export_pob(State(rt): State<SharedRuntime>) -> Json<Value> {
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

pub(super) async fn api_pob_update_status(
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

pub(super) async fn api_pob_update(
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

pub(super) async fn api_pob_rollback(State(rt): State<SharedRuntime>) -> Json<Value> {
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

pub(super) struct ItemHeaderMeta {
    pub(super) item_class: String,
    pub(super) rarity: String,
    pub(super) name: String,
    pub(super) base: String,
    pub(super) item_level: u32,
}

pub(super) fn parse_item_header_meta(cleaned: &str) -> ItemHeaderMeta {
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
        "crossbows" | "bows" | "staves" | "quarterstaves" | "quarterstaff" | "warstaves"
        | "wands" | "sceptres" | "one hand swords" | "two hand swords" | "one hand maces"
        | "two hand maces" | "one hand axes" | "two hand axes" | "daggers" | "claws" | "spears"
        | "flails" | "talismans" | "traps" => Some("Weapon"),
        "shield" | "shields" | "crest shield" | "crest shields" | "tower shield"
        | "tower shields" | "targe" | "targes" | "buckler" | "bucklers" | "foci" | "focus"
        | "quivers" => Some("Weapon2"),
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
        "weapon2" | "weapon 2" | "offhand" | "shield" | "shields" | "crest shield"
        | "crest shields" | "tower shield" | "tower shields" | "targe" | "targes" | "buckler"
        | "bucklers" | "focus" | "foci" | "quiver" | "quivers" => "Weapon2",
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

fn purge_pob_import_equipped_gear_raw(pob_import: &mut Option<Value>, canonical_slot: &str) {
    let Some(raw_map) = pob_import
        .as_mut()
        .and_then(|v| v.as_object_mut())
        .and_then(|obj| obj.get_mut("equippedGearRaw"))
        .and_then(|v| v.as_object_mut())
    else {
        return;
    };
    let canon_lo = canonical_slot.trim().to_ascii_lowercase();
    let aliases = slot_aliases_for_canonical(canonical_slot);
    let keys_to_remove: Vec<String> = raw_map
        .keys()
        .filter(|k| {
            let kl = k.trim().to_ascii_lowercase();
            if kl == canon_lo || aliases.iter().any(|a| a == &kl) {
                return true;
            }
            canonical_equip_slot_key(k)
                .map(|ck| ck.eq_ignore_ascii_case(canonical_slot))
                .unwrap_or(false)
        })
        .cloned()
        .collect();
    for k in keys_to_remove {
        raw_map.remove(&k);
    }
}

fn sheet_w1_is_non_bow_2h(sheet: &crate::pob_engine::PobCharacterSheet) -> bool {
    let Some(w1) = sheet.equipped_slots.get("Weapon 1") else {
        return false;
    };
    let ty = w1.item_type.trim().to_ascii_lowercase();
    let sub = w1.sub_type.trim().to_ascii_lowercase();
    matches!(
        ty.as_str(),
        "staff"
            | "staves"
            | "quarterstaff"
            | "quarterstaves"
            | "warstaff"
            | "warstaves"
            | "talisman"
            | "talismans"
            | "crossbow"
            | "crossbows"
            | "two hand mace"
            | "two hand maces"
            | "two hand axe"
            | "two hand axes"
            | "two hand sword"
            | "two hand swords"
            | "trap"
            | "traps"
    ) || sub == "warstaff"
}

fn character_has_keystone(rt: &AppRuntime, live: &LiveState, keystone_name: &str) -> bool {
    let want_lo = keystone_name.trim().to_ascii_lowercase();
    let want_slug: String = want_lo
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let name_map = rt.get_node_names();
    let imp_node_names = live
        .pob_import
        .as_ref()
        .and_then(|v| v.get("nodeNames"))
        .and_then(|v| v.as_object());

    let matches_id = |raw_id: &str| -> bool {
        let id = raw_id.trim();
        if id.is_empty() {
            return false;
        }
        if let Some(nm) = name_map.get(id) {
            if nm.eq_ignore_ascii_case(&want_lo) {
                return true;
            }
        }
        if let Some(nm) = imp_node_names
            .and_then(|m| m.get(id))
            .and_then(|v| v.as_str())
        {
            if nm.eq_ignore_ascii_case(&want_lo) {
                return true;
            }
        }
        let id_slug: String = id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_lowercase())
            .collect();
        !want_slug.is_empty() && id_slug == want_slug
    };

    if let Some(arr) = live
        .pob_import
        .as_ref()
        .and_then(|v| v.get("nodes"))
        .and_then(|v| v.as_array())
        .filter(|a| !a.is_empty())
    {
        for n in arr {
            if let Some(s) = n.as_str() {
                if matches_id(s) {
                    return true;
                }
            } else if let Some(u) = n.as_u64() {
                if matches_id(&u.to_string()) {
                    return true;
                }
            }
        }
        return false;
    }

    live.character
        .allocated_node_ids
        .iter()
        .any(|id| matches_id(id))
}

struct AppliedGearSlot {
    slot: String,
    prev_raw: String,
    item_name: String,
    cleared: bool,
}

fn apply_gear_equip_locked(
    rt: &AppRuntime,
    live: &mut LiveState,
    raw_opt: Option<&str>,
    slot_opt: Option<&str>,
    undo: bool,
    is_sweep: bool,
) -> Result<AppliedGearSlot, String> {
    let cleaned_opt: Option<String> = raw_opt
        .map(strip_unusable_warning)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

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
            // When equipping a 2H weapon into Weapon 1, preserve valid PoE 2 offhand pairings ONLY
            // when Bow + Quiver OR the character explicitly has the unlocking keystone allocated
            // (Giant's Blood, Instruments of Power for Spell Staff only, Lord of the Wilds, Arcane Archery).
            // Never trust a previous 1H weapon's `weapon_2_locked == false` to retain an illegal offhand!
            let (is_2h, is_bow, is_staff, is_talisman, is_2h_martial) =
                classify_2h_weapon_item_class(&ic_lo);
            let base_lo = meta.base.to_ascii_lowercase();
            let is_spell_staff = is_staff
                && !base_lo.contains("quarterstaff")
                && !base_lo.contains("warstaff");
            if is_2h {
                let sheet_ref = rt.pob_engine.cached_sheet();
                let sheet_opt = sheet_ref.as_ref().or(live.pob_calc.as_ref());
                let sheet_2h_unlocked = sheet_opt
                    .map(|s| !s.weapon_2_locked && sheet_w1_is_non_bow_2h(s))
                    .unwrap_or(false);
                let has_giants_blood =
                    character_has_keystone(rt, live, "Giant's Blood") || sheet_2h_unlocked;
                let has_instruments_of_power =
                    character_has_keystone(rt, live, "Instruments of Power") || sheet_2h_unlocked;
                let has_lord_of_the_wilds =
                    character_has_keystone(rt, live, "Lord of the Wilds") || sheet_2h_unlocked;
                let has_arcane_archery =
                    character_has_keystone(rt, live, "Arcane Archery") || sheet_2h_unlocked;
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
                        off_is_quiver || (has_arcane_archery && off_is_wand)
                    } else if is_spell_staff {
                        has_instruments_of_power && off_is_focus
                    } else if is_talisman {
                        has_lord_of_the_wilds && off_is_sceptre
                    } else if is_2h_martial {
                        has_giants_blood
                            && !off_is_quiver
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
                    purge_pob_import_equipped_gear_raw(&mut live.pob_import, "Weapon2");
                }
            }
        }
        live.equipped_gear.insert(target_slot.clone(), entry);
        (meta.name, false)
    } else {
        // Undo to previously empty slot (or explicit clear) — purge imported raw gear too so
        // deleted items never ghost-resurrect on the next `sync_live_to_pob`!
        if target_slot == "Weapon" {
            live.equipped_xbow = None;
        }
        purge_pob_import_equipped_gear_raw(&mut live.pob_import, &target_slot);
        let _ = undo;
        (String::new(), true)
    };

    Ok(AppliedGearSlot {
        slot: target_slot,
        prev_raw,
        item_name,
        cleared,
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
    let mut live = rt
        .live
        .write()
        .map_err(|_| "Live state lock poisoned".to_string())?;

    let applied = apply_gear_equip_locked(rt, &mut live, raw_opt, slot_opt, undo, is_sweep)?;
    let state_rev = rt.bump_state_rev();
    drop(live);
    Ok(EquipGearOutcome {
        slot: applied.slot,
        prev_raw: applied.prev_raw,
        state_rev,
        item_name: applied.item_name,
        cleared: applied.cleared,
    })
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct GearEquipBatchItem {
    #[serde(default)]
    pub slot: Option<String>,
    #[serde(default)]
    pub raw: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct GearEquipBody {
    #[serde(default)]
    raw: Option<String>,
    #[serde(default)]
    slot: Option<String>,
    #[serde(default)]
    undo: bool,
    #[serde(default, alias = "clear_all")]
    pub clear_all: bool,
    #[serde(default)]
    pub batch: Vec<GearEquipBatchItem>,
}

pub(super) async fn api_gear_equip(
    State(rt): State<SharedRuntime>,
    Json(body): Json<GearEquipBody>,
) -> Json<Value> {
    if !body.batch.is_empty() {
        let (state_rev, applied_count, equipped_gear_snap) = {
            let mut live = match rt.live.write() {
                Ok(g) => g,
                Err(_) => return Json(json!({ "ok": false, "error": "Live state lock poisoned" })),
            };
            let prev_gear = live.equipped_gear.clone();
            let prev_xbow = live.equipped_xbow.clone();
            let prev_pob_import = live.pob_import.clone();
            if body.clear_all {
                live.equipped_gear.clear();
                live.equipped_xbow = None;
            }
            let mut applied_count: usize = 0;
            for item in &body.batch {
                match apply_gear_equip_locked(
                    &rt,
                    &mut live,
                    item.raw.as_deref(),
                    item.slot.as_deref(),
                    false,
                    false,
                ) {
                    Ok(_) => applied_count += 1,
                    Err(e) => {
                        live.equipped_gear = prev_gear;
                        live.equipped_xbow = prev_xbow;
                        live.pob_import = prev_pob_import;
                        return Json(json!({ "ok": false, "error": e }));
                    }
                }
            }
            let state_rev = rt.bump_state_rev();
            (state_rev, applied_count, live.equipped_gear.clone())
        };

        rt.save_live_state(true);

        if rt.pob_engine.status().ready {
            let rt_bg = rt.clone();
            let _ = tokio::task::spawn_blocking(move || sync_live_to_pob(&rt_bg, false)).await;
        }

        return Json(json!({
            "ok": true,
            "stateRev": state_rev,
            "count": applied_count,
            "equippedGear": equipped_gear_snap
        }));
    }

    if body.clear_all {
        let state_rev = {
            let mut live = match rt.live.write() {
                Ok(g) => g,
                Err(_) => return Json(json!({ "ok": false, "error": "Live state lock poisoned" })),
            };
            live.equipped_gear.clear();
            live.equipped_xbow = None;
            // Preserve live.pob_import.equippedGearRaw so PoB2 imported gear stays intact!
            rt.bump_state_rev()
        };

        rt.save_live_state(true);

        if rt.pob_engine.status().ready {
            let rt_bg = rt.clone();
            let _ = tokio::task::spawn_blocking(move || sync_live_to_pob(&rt_bg, false)).await;
        }

        return Json(json!({
            "ok": true,
            "stateRev": state_rev,
            "cleared": true
        }));
    }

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
pub(super) struct GemAdviceQuery {
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    tier: Option<u32>,
    #[serde(default)]
    level: Option<u32>,
    #[serde(default)]
    profile: Option<String>,
}

pub(super) async fn api_gem_advice(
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v860_singular_shield_and_quarterstaff_slot_aliases() {
        assert_eq!(canonical_equip_slot_key("Crest Shield").as_deref(), Some("Weapon2"));
        assert_eq!(canonical_equip_slot_key("Crest Shields").as_deref(), Some("Weapon2"));
        assert_eq!(canonical_equip_slot_key("Tower Shield").as_deref(), Some("Weapon2"));
        assert_eq!(canonical_equip_slot_key("Tower Shields").as_deref(), Some("Weapon2"));
        assert_eq!(canonical_equip_slot_key("Targe").as_deref(), Some("Weapon2"));
        assert_eq!(canonical_equip_slot_key("Targes").as_deref(), Some("Weapon2"));
        assert_eq!(canonical_equip_slot_key("Quarterstaff").as_deref(), Some("Weapon"));
        assert_eq!(canonical_equip_slot_key("Quarterstaves").as_deref(), Some("Weapon"));

        assert_eq!(
            detect_equippable_slot_class("Item Class: Tower Shield\nRarity: Rare\nIron Bulwark\nBraced Tower Shield"),
            Some("Weapon2")
        );
        assert_eq!(
            detect_equippable_slot_class("Item Class: Crest Shield\nRarity: Rare\nAegis Ward\nSigil Crest Shield"),
            Some("Weapon2")
        );
        assert_eq!(
            detect_equippable_slot_class("Item Class: Targe\nRarity: Rare\nDusk Guard\nPelted Targe"),
            Some("Weapon2")
        );
        assert_eq!(
            detect_equippable_slot_class("Item Class: Quarterstaff\nRarity: Rare\nStorm Spire\nGothic Quarterstaff"),
            Some("Weapon")
        );
    }
}
