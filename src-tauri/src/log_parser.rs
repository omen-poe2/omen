use crate::state::{
    ActSplit, AppRuntime, BossEncounter, ClipboardEntry, CoopPartner, LiveEvent, RunRecord,
    WhisperEntry,
};
use crate::win32_bridge;
use chrono::{Local, Utc};
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::hash_map::DefaultHasher;
use std::fs::OpenOptions;
use std::hash::{Hash, Hasher};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::atomic::Ordering;

#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt;

const TOWN_PATTERNS: &[&str] = &[
    "clearfell encampment",
    "ardura caravan",
    "ziggurat encampment",
    "kingsmarch",
    "the hideaway",
    "hideout",
    "ziggurat refuge",
];

const VENDOR_SPEAKERS: &[&str] = &[
    "renly", "una", "finn", "zarka", "shambrin", "servi", "oswald", "rog", "tujen", "ange",
    "dannig", "alva",
];

struct BossDef {
    key: &'static str,
    name: &'static str,
    element: &'static str,
    tip: &'static str,
}

const BOSS_CATALOG: &[BossDef] = &[
    BossDef { key: "beira of the rotten pack", name: "Beira of the Rotten Pack", element: "Cold", tip: "Dodge ice pools; drops +10% permanent Cold Res." },
    BossDef { key: "the rust king", name: "The Rust King", element: "Phys / Bleed", tip: "Strafe spinning blades; drops Runed Spikes." },
    BossDef { key: "lachlann of endless lament", name: "Lachlann of Endless Lament", element: "Cold / Phys", tip: "Sapphire Ring + Thawing Charm; watch slam sweeps." },
    BossDef { key: "draven", name: "Draven, the Eternal Praetor", element: "Phys / Fire", tip: "Strafe lunge arcs; unlocks Reforging Bench." },
    BossDef { key: "the crowbell", name: "The Crowbell", element: "Phys", tip: "Dodge bell slams; drops +2 Weapon Set Passive Points." },
    BossDef { key: "the king in the mists", name: "The King in the Mists", element: "Chaos / Phys", tip: "Keep moving in purple wisp phase; drops +30 Spirit Skull!" },
    BossDef { key: "the executioner", name: "The Executioner", element: "Fire / Phys", tip: "Roll through vertical guillotine slam; Ruby Ring helps." },
    BossDef { key: "count geonor", name: "Count Geonor", element: "Heavy Cold", tip: "Equip Sapphire Ring + Thawing Charm! Stay inside the fog circle." },
    BossDef { key: "rathbreaker", name: "Rathbreaker", element: "Phys", tip: "Stay off the cliff spear edge; burst adds quickly." },
    BossDef { key: "balbala", name: "Balbala, the Traitor", element: "Poison / Chaos", tip: "Follow the coin shimmer to stop poison gas; drops 1st Ascendancy Barya." },
    BossDef { key: "kabala", name: "Kabala, Constrictor Queen", element: "Chaos / Poison", tip: "Burst bone walls quickly; drops +2 Skill Book." },
    BossDef { key: "zalmarath", name: "Zalmarath, the Colossus", element: "Fire / Phys", tip: "Stay close to hand sweep safe spots; roll behind dagger beam." },
    BossDef { key: "tor gul", name: "Tor Gul, the Defiler", element: "Fire / Phys", tip: "Avoid burning vomit lanes; grab Spires +10% Light Res nearby." },
    BossDef { key: "jamanra", name: "Jamanra, the Abomination", element: "Heavy Lightning", tip: "Equip Topaz Ring! Stand behind Asala's shield during sandstorm." },
    BossDef { key: "rootdredge", name: "Rootdredge", element: "Phys / Poison", tip: "Don't miss the Hanging Tree (free 4-link Lesser Jeweller's)." },
    BossDef { key: "mighty silverfist", name: "Mighty Silverfist", element: "Heavy Phys", tip: "Roll sideways on pillar slam — it one-shots if facetanked! Drops +2 Pts." },
    BossDef { key: "xyclucian", name: "Xyclucian, the Chimera", element: "Tri-Elemental", tip: "Destroy pillars it perches on; drops 2nd Ascendancy Ultimatum." },
    BossDef { key: "blackjaw", name: "Blackjaw, the Remnant", element: "Heavy Fire", tip: "Ruby Ring; roll behind triple flame cleave. Drops +10% Fire Res." },
    BossDef { key: "ignagduk", name: "Ignagduk, the Bog Witch", element: "Heavy Fire", tip: "Dodge fire spears; consume Gemrot Skull for +30 Spirit (60 total)!" },
    BossDef { key: "viper napuatzi", name: "Viper Napuatzi", element: "Heavy Chaos", tip: "Amethyst Ring/Charm; sprint/roll through spear wall gaps." },
    BossDef { key: "doryani", name: "Doryani, Royal Thaumaturge", element: "Fire / Light / Phys", tip: "Shock with Galvanic Rounds, then melt mech phase with Shockburst Shards." },
    BossDef { key: "diamora", name: "Diamora, Song of Death", element: "Cold / Phys", tip: "Break gaze line-of-sight; unlocks free Shoreline Hideout." },
    BossDef { key: "blind beast", name: "The Blind Beast", element: "Phys / Light", tip: "Stay behind flanks; drops +10% Light Res + Greater Rune." },
    BossDef { key: "yama", name: "Yama the White", element: "Cold / Phys", tip: "Dodge clone dashes; drops +2 Weapon Set Points." },
    BossDef { key: "omniphobia", name: "Omniphobia", element: "Phys / Chaos", tip: "Keep moving on leap slams; turn in to Tujen for +2 Points." },
    BossDef { key: "oriana", name: "Oriana", element: "Ele / Phys", tip: "WAIT ~30s after kill for the +2 Skill Book drop — don't portal early!" },
    BossDef { key: "the beast", name: "The Beast", element: "All Elements", tip: "75% Ele Res + Galvanic/Shockburst burst — drops final +2 Skill Book!" },
];

static RE_TS: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(\d{4}/\d{2}/\d{2}\s+\d{2}:\d{2}:\d{2})").unwrap());
static RE_TILE: Lazy<Regex> = Lazy::new(|| Regex::new(r"Tile hash:\s*(\d+)").unwrap());
static RE_DOODAD: Lazy<Regex> = Lazy::new(|| Regex::new(r"Doodad hash:\s*(\d+)").unwrap());
static RE_GEN_AREA: Lazy<Regex> = Lazy::new(|| Regex::new(r#"Generating level (\d+) area "([^"]+)""#).unwrap());
static RE_ENTERED: Lazy<Regex> = Lazy::new(|| Regex::new(r":\s+You have entered ([^.\r\n]+)\.").unwrap());
static RE_LOADING: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[LOADING SCREEN\]\s*\(([^)]+)\)").unwrap());
static RE_SCENE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[SCENE\]\s+Set Source \[([^\]]+)\]").unwrap());
static RE_IGNORE_ZONE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^(login|character|loading|splash|\(null\)|\(unknown\)|act\s*\d+|world\s*map)$").unwrap());
static RE_LEVEL: Lazy<Regex> = Lazy::new(|| Regex::new(r":\s+([^\s:(]+)\s*\(([^)]+)\)\s+is now level (\d+)").unwrap());
static RE_MERC_CLASS: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)Mercenary|Gemling|Witchhunter|Tactician").unwrap());
static RE_ACH: Lazy<Regex> = Lazy::new(|| Regex::new(r"Achi(?:e)?vement stored:\s*([^\r\n]+)").unwrap());
static RE_RECV: Lazy<Regex> = Lazy::new(|| Regex::new(r":\s+(?:You have|([^\s:]+) has)\s+received ([^.\r\n]+)").unwrap());
static RE_RECV_PASSIVES: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(\d+)\s+Passive Skill Points?").unwrap());
static RE_RECV_WS: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(\d+)\s+Weapon Set Passive Skill Points?").unwrap());
static RE_JOIN_LEAVE: Lazy<Regex> = Lazy::new(|| Regex::new(r":\s+([^\s:]+)\s+has (joined|left) the area\.").unwrap());
static RE_SLAIN: Lazy<Regex> = Lazy::new(|| Regex::new(r":\s+([^\s:]+)\s+has been slain\.").unwrap());
static RE_WHISPER: Lazy<Regex> = Lazy::new(|| Regex::new(r"@From\s+(?:<[^>]+>\s*)?([^:]+):\s*(.+)$").unwrap());
static RE_TRADE_WORDS: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)buy your|listed for|stash tab|whisper").unwrap());
static RE_AFK: Lazy<Regex> = Lazy::new(|| Regex::new(r":\s+AFK mode is now (ON|OFF)\.").unwrap());
static RE_DIALOGUE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[INFO Client \d+\]\s+([A-Z][A-Za-z0-9 ',\-]{2,44}):\s+(.+)$").unwrap());

pub fn is_town_zone(zone: &str) -> bool {
    let zl = zone.to_lowercase();
    TOWN_PATTERNS.iter().any(|t| zl == *t || zl.contains(t))
}

fn act_from_area_code(code: &str) -> Option<&'static str> {
    if code.starts_with("G1_") { Some("Act 1") }
    else if code.starts_with("G2_") { Some("Act 2") }
    else if code.starts_with("G3_") { Some("Act 3") }
    else if code.starts_with("G4_") { Some("Act 4") }
    else if code.starts_with("G5_") { Some("Act 5") }
    else if code.starts_with("G6_") { Some("Act 6") }
    else if code.starts_with("Endgame") || code.starts_with("Map") { Some("Endgame") }
    else { None }
}

fn match_bonus_from_zone_reward(zone_hint: &str) -> Option<(&'static str, &'static str)> {
    let zl = zone_hint.to_lowercase();
    if zl.contains("hunting grounds") { Some(("a1_crowbell", "Crowbell (+2 Pts)")) }
    else if zl.contains("ogham farmlands") { Some(("a1_lute", "Una's Lute (+2 Pts)")) }
    else if zl.contains("keth") { Some(("a2_kabala", "Kabala (+2 Pts)")) }
    else if zl.contains("deshar") { Some(("a2_letter", "Final Letter (+2 Pts)")) }
    else if zl.contains("jungle ruins") { Some(("a3_silverfist", "Mighty Silverfist (+2 Pts)")) }
    else if zl.contains("aggorat") { Some(("a3_heart", "Blood Sacrifice (+2 Pts)")) }
    else if zl.contains("halls of the dead") { Some(("a4_tattoos", "Yama the White (+2 Pts)")) }
    else if zl.contains("journey's end") || zl.contains("kedge bay") { Some(("a4_omni", "Omniphobia (+2 Pts)")) }
    else if zl.contains("grand arena") { Some(("a5_thrax", "Thrax (+2 Pts)")) }
    else if zl.contains("den of pleasure") { Some(("a5_armando", "Armando (+2 Pts)")) }
    else if zl.contains("oriana's dream") { Some(("a6_oriana", "Oriana (+2 Pts)")) }
    else if zl.contains("nexus of nightmare") { Some(("a6_beast", "The Beast (+2 Pts)")) }
    else { None }
}

/// Strictly Read-Only shared read (`FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE`)
pub fn read_log_tail(path: &Path, mut offset: u64) -> Result<(String, u64), std::io::Error> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(windows)]
    {
        // FILE_SHARE_READ (1) | FILE_SHARE_WRITE (2) | FILE_SHARE_DELETE (4)
        opts.share_mode(1 | 2 | 4);
    }
    let mut file = opts.open(path)?;
    let len = file.metadata()?.len();
    if offset > len {
        offset = 0;
    }
    let to_read = (len - offset).min(1_048_576) as usize;
    if to_read == 0 {
        return Ok((String::new(), len));
    }
    file.seek(SeekFrom::Start(offset))?;
    let mut buf = vec![0u8; to_read];
    let n = file.read(&mut buf)?;
    buf.truncate(n);
    let txt = String::from_utf8_lossy(&buf).into_owned();
    Ok((txt, offset + n as u64))
}

fn push_event(events: &mut Vec<LiveEvent>, kind: &str, text: String, ts: &str) {
    let t = if ts.is_empty() {
        Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
    } else {
        ts.to_string()
    };
    events.insert(0, LiveEvent { ts: t, kind: kind.to_string(), text });
    events.truncate(30);
}

fn ensure_act_split(
    splits: &mut std::collections::HashMap<String, ActSplit>,
    act: &str,
    ts: &str,
    char_level: i32,
) {
    if act.is_empty() {
        return;
    }
    let entry = splits.entry(act.to_string()).or_insert_with(|| ActSplit {
        first_seen: ts.to_string(),
        last_seen: ts.to_string(),
        deaths: 0,
        max_level: char_level,
    });
    if !ts.is_empty() {
        entry.last_seen = ts.to_string();
    }
    if char_level > entry.max_level {
        entry.max_level = char_level;
    }
}

fn add_auto_checked_bonus(
    live: &mut crate::state::LiveState,
    hud: &mut crate::state::HudState,
    bonus_id: &str,
    reason: &str,
    ts: &str,
    is_backfill: bool,
) {
    if !live.auto_checked_bonuses.iter().any(|b| b == bonus_id) {
        live.auto_checked_bonuses.push(bonus_id.to_string());
        if !live.checked_bonuses.iter().any(|b| b == bonus_id) {
            live.checked_bonuses.push(bonus_id.to_string());
        }
        push_event(&mut live.recent_events, "bonus", format!("Auto-checked: {}", reason), ts);
        if !is_backfill {
            hud.toast_text = format!("Bonus auto-checked: {}", reason);
            hud.toast_color = "#34D399".to_string();
            hud.toast_expires_at = AppRuntime::now_ms() + 5000;
        }
    }
}

pub fn backfill_initial_log(rt: &AppRuntime) {
    let log_path = match rt.client_log.read().ok().and_then(|g| g.clone()) {
        Some(p) if p.is_file() => p,
        _ => return,
    };
    let len = match std::fs::metadata(&log_path) {
        Ok(m) => m.len(),
        Err(_) => return,
    };
    let mut cur_off = len.saturating_sub(2_097_152);
    while cur_off < len {
        match read_log_tail(&log_path, cur_off) {
            Ok((txt, next)) => {
                if !txt.is_empty() {
                    update_state_from_log_text(rt, &txt, true);
                }
                if next <= cur_off {
                    break;
                }
                cur_off = next;
            }
            Err(_) => break,
        }
    }
    if let Ok(mut ctx) = rt.parser_ctx.lock() {
        ctx.bg_log_offset = cur_off;
    }
    if let (Ok(live), Ok(mut hud)) = (rt.live.read(), rt.hud.write()) {
        if !live.location.zone.is_empty() {
            hud.zone = live.location.zone.clone();
        }
        if live.character.level > 1 {
            hud.level = live.character.level;
        }
    }
    let _ = poll_clipboard(rt);
    rt.save_live_state(true);
}

pub fn poll_background_log(rt: &AppRuntime) -> bool {
    let log_path = match rt.client_log.read().ok().and_then(|g| g.clone()) {
        Some(p) if p.is_file() => p,
        _ => return false,
    };
    let cur_off = rt.parser_ctx.lock().map(|c| c.bg_log_offset).unwrap_or(0);
    if let Ok((txt, next)) = read_log_tail(&log_path, cur_off) {
        if let Ok(mut ctx) = rt.parser_ctx.lock() {
            ctx.bg_log_offset = next;
        }
        if !txt.is_empty() {
            let changed = update_state_from_log_text(rt, &txt, false);
            if changed {
                rt.save_live_state(false);
            }
            return changed;
        }
    }
    false
}

pub fn update_state_from_log_text(rt: &AppRuntime, text: &str, is_backfill: bool) -> bool {
    if text.is_empty() {
        return false;
    }
    let mut changed = false;
    let mut ctx = match rt.parser_ctx.lock() {
        Ok(g) => g,
        Err(_) => return false,
    };
    let mut live = match rt.live.write() {
        Ok(g) => g,
        Err(_) => return false,
    };
    let mut hud = match rt.hud.write() {
        Ok(g) => g,
        Err(_) => return false,
    };
    let now_ms = AppRuntime::now_ms();
    let browser_hud_stale = now_ms - rt.last_browser_hud_ms.load(Ordering::Relaxed) > 5000;

    for raw in text.lines() {
        if raw.is_empty() {
            continue;
        }
        let log_ts = RE_TS
            .captures(raw)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str())
            .unwrap_or("");

        if let Some(c) = RE_TILE.captures(raw) {
            ctx.pending_tile_hash = c[1].to_string();
            continue;
        }
        if let Some(c) = RE_DOODAD.captures(raw) {
            ctx.pending_doodad_hash = c[1].to_string();
            continue;
        }

        if let Some(c) = RE_GEN_AREA.captures(raw) {
            if let Ok(lvl_num) = c[1].parse::<i32>() {
                let code = c[2].to_string();
                live.location.area_level = Some(lvl_num);
                live.location.area_code = code.clone();
                if !code.ends_with("_town") && !code.starts_with("Hideout") {
                    live.location.last_combat_area_level = Some(lvl_num);
                    live.location.last_combat_area_code = code.clone();
                }
                if let Some(act) = act_from_area_code(&code) {
                    ctx.current_act_key = act.to_string();
                    let cur_lvl = live.character.level;
                    ensure_act_split(&mut live.campaign_splits, act, log_ts, cur_lvl);
                }
                changed = true;
            }
            continue;
        }

        // Zone transition detection
        let mut zone_name: Option<String> = None;
        if let Some(c) = RE_ENTERED.captures(raw) {
            zone_name = Some(c[1].trim().to_string());
        } else if let Some(c) = RE_LOADING.captures(raw) {
            let cand = c[1].trim();
            if !cand.is_empty() && !RE_IGNORE_ZONE.is_match(cand) {
                zone_name = Some(cand.to_string());
            }
        } else if let Some(c) = RE_SCENE.captures(raw) {
            let cand = c[1].trim();
            if !cand.is_empty() && !RE_IGNORE_ZONE.is_match(cand) {
                zone_name = Some(cand.to_string());
            }
        }

        if let Some(zn) = zone_name {
            if zn != live.location.zone {
                let now_utc = Utc::now();
                let entering_town = is_town_zone(&zn);

                if !ctx.active_combat_paused && !ctx.active_combat_zone.is_empty() {
                    let elapsed = (now_utc - ctx.instance_resumed_at).num_seconds().max(0);
                    if !is_backfill {
                        ctx.active_combat_accum_sec += elapsed;
                    }
                    ctx.active_combat_paused = true;
                }

                let mut same_inst = false;
                if !entering_town {
                    let th = ctx.pending_tile_hash.clone();
                    if !th.is_empty()
                        && !ctx.active_combat_tile_hash.is_empty()
                        && th == ctx.active_combat_tile_hash
                        && zn == ctx.active_combat_zone
                    {
                        same_inst = true;
                        ctx.instance_resumed_at = now_utc;
                        ctx.active_combat_paused = false;
                    } else {
                        if !is_backfill
                            && !ctx.active_combat_zone.is_empty()
                            && ctx.active_combat_accum_sec >= 8
                        {
                            let ended_at = if !log_ts.is_empty() {
                                log_ts.to_string()
                            } else {
                                Local::now().format("%H:%M:%S").to_string()
                            };
                            live.recent_runs.insert(
                                0,
                                RunRecord {
                                    zone: ctx.active_combat_zone.clone(),
                                    area_level: ctx.active_combat_area_level,
                                    duration_sec: ctx.active_combat_accum_sec,
                                    deaths: ctx.active_combat_deaths,
                                    ended_at,
                                },
                            );
                            live.recent_runs.truncate(15);
                            live.session_stats.instances_cleared += 1;
                        }
                        ctx.active_combat_tile_hash = th;
                        ctx.active_combat_zone = zn.clone();
                        ctx.active_combat_area_level = live.location.area_level;
                        ctx.active_combat_accum_sec = 0;
                        ctx.active_combat_deaths = 0;
                        ctx.instance_resumed_at = now_utc;
                        ctx.active_combat_paused = false;
                    }
                    ctx.visited_combat_zones.insert(zn.to_lowercase());
                }

                live.instance = crate::state::InstanceState {
                    tile_hash: ctx.active_combat_tile_hash.clone(),
                    doodad_hash: ctx.pending_doodad_hash.clone(),
                    zone: ctx.active_combat_zone.clone(),
                    area_level: ctx.active_combat_area_level,
                    started_at_utc: ctx.instance_resumed_at.to_rfc3339(),
                    accumulated_sec: ctx.active_combat_accum_sec,
                    is_same_instance: same_inst,
                    deaths: ctx.active_combat_deaths,
                };

                live.boss_encounter = None;
                hud.boss_name.clear();
                hud.boss_element.clear();
                hud.boss_tip.clear();
                hud.boss_expires_at = 0;

                for partner in live.coop_partners.values_mut() {
                    partner.in_area = false;
                }

                live.location.zone = zn.clone();
                live.location.zone_entered_at = if !log_ts.is_empty() {
                    log_ts.to_string()
                } else {
                    now_utc.to_rfc3339()
                };
                if !is_backfill {
                    live.location.zone_deaths = 0;
                }
                if !entering_town {
                    live.location.last_combat_zone = zn.clone();
                }
                live.recent_zones.retain(|z| z != &zn);
                live.recent_zones.insert(0, zn.clone());
                live.recent_zones.truncate(12);

                if !is_backfill {
                    let area_tag = live
                        .location
                        .area_level
                        .map(|a| format!(" (Area {})", a))
                        .unwrap_or_default();
                    let inst_note = if same_inst { " [resumed instance]" } else { "" };
                    push_event(
                        &mut live.recent_events,
                        "zone",
                        format!("Entered {}{}{}", zn, area_tag, inst_note),
                        log_ts,
                    );
                }
                if browser_hud_stale {
                    hud.zone = zn;
                }
                changed = true;
            }
            continue;
        }

        // Level-up detection
        if let Some(c) = RE_LEVEL.captures(raw) {
            let who = c[1].to_string();
            let cls = c[2].to_string();
            if let Ok(new_lvl) = c[3].parse::<i32>() {
                let wanted = live.character.name.clone();
                let is_self = (!wanted.is_empty() && who.eq_ignore_ascii_case(&wanted))
                    || (wanted.is_empty() && RE_MERC_CLASS.is_match(&cls));
                if is_self {
                    let prev_lvl = live.character.level;
                    live.character.name = who.clone();
                    live.character.class = cls.clone();
                    live.character.level = new_lvl;
                    live.character.total_passive_points =
                        (new_lvl - 1).max(0) + live.character.quest_passive_points;
                    ensure_act_split(
                        &mut live.campaign_splits,
                        &ctx.current_act_key,
                        log_ts,
                        new_lvl,
                    );
                    if browser_hud_stale {
                        hud.level = new_lvl;
                    }
                    if !is_backfill && new_lvl > prev_lvl {
                        live.character.vendor_check_pending = true;
                        let ms_body = match new_lvl {
                            14 => "Cut Rapid Shot + Galvanic Rounds (Tier 5 Uncut Gem) — see Gems tab!",
                            18 => "Wind Dancer unlocked (30 Spirit) — see Gems tab!",
                            22 => "Ready for Trial of the Sekhemas (1st Ascendancy) + Streamlined Rounds — see Gems tab!",
                            26 => "Combat Frenzy unlocked (30 Spirit) — see Gems tab!",
                            31 => "Cut Shockburst Shards (Tier 9 Uncut Gem, bind E) — boss melter! See Gems tab.",
                            35 => "New supports: Nimble Reload (Shockburst) + Culling Strike + Death Rush ring — see Gems tab!",
                            41 => "Cut Emergency Reload (bind R) + Second Wind — boss burst! See Gems tab.",
                            45 => "Tier II supports unlocked (Rapid Attacks II + Ammo Conservation II) — see Gems tab!",
                            55 => "3rd Trial (Essence of Virtue) + Rapid Attacks II on Shockburst — see Gems tab!",
                            58 => "Cut Charge Regulation (120 Spirit Overdrive) — see Gems tab!",
                            65 => "Endgame Tier III supports + Weapon Lock + Falcon Technique anoint — see Gems tab!",
                            _ => "Town vendors refreshed! Press F10 -> Ctrl+F -> Ctrl+V.",
                        };
                        hud.milestone_title = format!("Level {} Reached (+1 Skill Point)", new_lvl);
                        hud.milestone_body = ms_body.to_string();
                        hud.milestone_expires_at = now_ms + 11_000;
                    }
                    push_event(
                        &mut live.recent_events,
                        "level",
                        format!("{} ({}) reached Level {}", who, cls, new_lvl),
                        log_ts,
                    );
                    changed = true;
                } else {
                    let existing = live.coop_partners.get(&who).cloned();
                    live.coop_partners.insert(
                        who.clone(),
                        CoopPartner {
                            name: who,
                            class: cls,
                            level: new_lvl,
                            in_area: existing.as_ref().map(|p| p.in_area).unwrap_or(false),
                            last_zone: existing
                                .as_ref()
                                .map(|p| p.last_zone.clone())
                                .unwrap_or_default(),
                            last_seen: log_ts.to_string(),
                            deaths: existing.as_ref().map(|p| p.deaths).unwrap_or(0),
                        },
                    );
                    changed = true;
                }
            }
            continue;
        }

        // Achievements
        if let Some(c) = RE_ACH.captures(raw) {
            let ach_id = c[1].trim().to_string();
            if !ach_id.is_empty() && !live.achievements_seen.iter().any(|a| a == &ach_id) {
                live.achievements_seen.push(ach_id.clone());
                let al = ach_id.to_lowercase();
                if al.contains("frgemskull") || (al.contains("freythorn") && al.contains("skull")) {
                    add_auto_checked_bonus(&mut live, &mut hud, "a1_freythorn", "Freythorn (+30 Permanent Spirit)", log_ts, is_backfill);
                } else if al.contains("gemrot") || (al.contains("azak") && al.contains("skull")) || (al.contains("bog") && al.contains("skull")) {
                    add_auto_checked_bonus(&mut live, &mut hud, "a3_ignagduk", "Azak Bog (+30 Permanent Spirit)", log_ts, is_backfill);
                } else if al.contains("gemcrust") || (al.contains("blighted") && al.contains("skull")) {
                    add_auto_checked_bonus(&mut live, &mut hud, "a5_skull", "Blighted Crypt (+40 Permanent Spirit)", log_ts, is_backfill);
                } else if al.contains("beira") {
                    add_auto_checked_bonus(&mut live, &mut hud, "a1_beira", "Beira (+10% Cold Resistance)", log_ts, is_backfill);
                } else if al.contains("candlemass") {
                    add_auto_checked_bonus(&mut live, &mut hud, "a1_candle", "Candlemass (+20 Max Life)", log_ts, is_backfill);
                } else if al.contains("frascend1") {
                    add_auto_checked_bonus(&mut live, &mut hud, "a2_asc1", "1st Ascendancy (Gemling 2/8)", log_ts, is_backfill);
                } else if al.contains("frascend2") {
                    add_auto_checked_bonus(&mut live, &mut hud, "a3_asc2", "2nd Ascendancy (Gemling 4/8)", log_ts, is_backfill);
                }
                changed = true;
            }
            continue;
        }

        // Permanent quest rewards & skill books
        if let Some(c) = RE_RECV.captures(raw) {
            let who = c.get(1).map(|m| m.as_str()).unwrap_or("");
            let stat_txt = c[2].trim();
            let wanted = live.character.name.as_str();
            if who.is_empty() || wanted.is_empty() || who.eq_ignore_ascii_case(wanted) {
                let st_low = stat_txt.to_lowercase();
                if let Some(pc) = RE_RECV_PASSIVES.captures(stat_txt) {
                    if let Ok(pts) = pc[1].parse::<i32>() {
                        live.character.quest_passive_points += pts;
                    }
                    let z_hint = if !live.location.zone.is_empty() && !is_town_zone(&live.location.zone) {
                        live.location.zone.clone()
                    } else {
                        live.location.last_combat_zone.clone()
                    };
                    if let Some((bid, lbl)) = match_bonus_from_zone_reward(&z_hint) {
                        add_auto_checked_bonus(&mut live, &mut hud, bid, lbl, log_ts, is_backfill);
                    } else if ctx.current_act_key == "Act 1" {
                        if !live.auto_checked_bonuses.iter().any(|b| b == "a1_crowbell")
                            && ctx.visited_combat_zones.contains("hunting grounds")
                        {
                            add_auto_checked_bonus(&mut live, &mut hud, "a1_crowbell", "The Crowbell (+2 Weapon Set Points)", log_ts, is_backfill);
                        } else if !live.auto_checked_bonuses.iter().any(|b| b == "a1_lute")
                            && ctx.visited_combat_zones.contains("ogham farmlands")
                        {
                            add_auto_checked_bonus(&mut live, &mut hud, "a1_lute", "Una's Lute (+2 Weapon Set Points)", log_ts, is_backfill);
                        }
                    }
                } else if let Some(wc) = RE_RECV_WS.captures(stat_txt) {
                    if let Ok(pts) = wc[1].parse::<i32>() {
                        live.character.weapon_set_points += pts;
                    }
                } else if st_low.contains("+10%") && st_low.contains("cold resistance") {
                    add_auto_checked_bonus(&mut live, &mut hud, "a1_beira", "Beira (+10% Cold Resistance)", log_ts, is_backfill);
                } else if st_low.contains("+20") && st_low.contains("maximum life") {
                    add_auto_checked_bonus(&mut live, &mut hud, "a1_candle", "Candlemass (+20 Max Life)", log_ts, is_backfill);
                } else if st_low.contains("+30") && st_low.contains("spirit") {
                    let bid = if ctx.current_act_key == "Act 3" { "a3_ignagduk" } else { "a1_freythorn" };
                    add_auto_checked_bonus(&mut live, &mut hud, bid, "+30 Permanent Spirit", log_ts, is_backfill);
                } else if st_low.contains("+40") && st_low.contains("spirit") {
                    add_auto_checked_bonus(&mut live, &mut hud, "a5_skull", "+40 Permanent Spirit", log_ts, is_backfill);
                } else if st_low.contains("+10%") && st_low.contains("fire resistance") {
                    add_auto_checked_bonus(&mut live, &mut hud, "a3_blackjaw", "Blackjaw (+10% Fire Resistance)", log_ts, is_backfill);
                } else if st_low.contains("+10%") && st_low.contains("lightning resistance") {
                    let bid = if ctx.current_act_key == "Act 4" { "a4_kin" } else { "a2_spires" };
                    add_auto_checked_bonus(&mut live, &mut hud, bid, "+10% Lightning Resistance", log_ts, is_backfill);
                } else if st_low.contains("5%") && st_low.contains("maximum mana") {
                    add_auto_checked_bonus(&mut live, &mut hud, "a4_navali", "Navali's Rest (+5% Max Mana)", log_ts, is_backfill);
                } else if st_low.contains("5%") && st_low.contains("maximum life") {
                    add_auto_checked_bonus(&mut live, &mut hud, "a5_vial", "Mysterious Vial (+5% Max Life)", log_ts, is_backfill);
                } else if st_low.contains("charm slot") {
                    add_auto_checked_bonus(&mut live, &mut hud, "a2_relics", "Valley of the Titans (+1 Charm Slot)", log_ts, is_backfill);
                }
                live.character.total_passive_points =
                    (live.character.level - 1).max(0) + live.character.quest_passive_points;
                push_event(&mut live.recent_events, "reward", format!("Received {}", stat_txt), log_ts);
                changed = true;
            }
            continue;
        }

        // Co-op join / leave
        if let Some(c) = RE_JOIN_LEAVE.captures(raw) {
            let who = c[1].to_string();
            let dir = &c[2];
            if live.character.name.is_empty() || !who.eq_ignore_ascii_case(&live.character.name) {
                let in_area = dir == "joined";
                let cur_zone = live.location.zone.clone();
                let entry = live.coop_partners.entry(who.clone()).or_insert_with(|| CoopPartner {
                    name: who.clone(),
                    class: "Party".to_string(),
                    level: 1,
                    in_area,
                    last_zone: cur_zone.clone(),
                    last_seen: log_ts.to_string(),
                    deaths: 0,
                });
                entry.in_area = in_area;
                entry.last_zone = cur_zone.clone();
                entry.last_seen = log_ts.to_string();
                if !is_backfill {
                    push_event(&mut live.recent_events, "coop", format!("{} {} {}", who, dir, cur_zone), log_ts);
                }
                changed = true;
            }
            continue;
        }

        // Deaths
        if let Some(c) = RE_SLAIN.captures(raw) {
            let who = c[1].to_string();
            if !live.character.name.is_empty() && who.eq_ignore_ascii_case(&live.character.name) {
                live.session_stats.total_deaths += 1;
                if !is_backfill {
                    live.location.zone_deaths += 1;
                    ctx.active_combat_deaths += 1;
                    live.instance.deaths = ctx.active_combat_deaths;
                    if let Some(ref mut b) = live.boss_encounter {
                        b.deaths += 1;
                    }
                }
                let act_k = ctx.current_act_key.clone();
                let cur_lvl = live.character.level;
                ensure_act_split(&mut live.campaign_splits, &act_k, log_ts, cur_lvl);
                if let Some(sp) = live.campaign_splits.get_mut(&act_k) {
                    sp.deaths += 1;
                }
                let cur_z = live.location.zone.clone();
                push_event(&mut live.recent_events, "death", format!("{} slain in {}", who, cur_z), log_ts);
                changed = true;
            } else {
                let cur_z = live.location.zone.clone();
                let entry = live.coop_partners.entry(who.clone()).or_insert_with(|| CoopPartner {
                    name: who.clone(),
                    class: "Party".to_string(),
                    level: 1,
                    in_area: true,
                    last_zone: cur_z,
                    last_seen: log_ts.to_string(),
                    deaths: 0,
                });
                entry.deaths += 1;
                entry.last_seen = log_ts.to_string();
                if !is_backfill {
                    push_event(&mut live.recent_events, "coop", format!("{} was slain!", who), log_ts);
                    hud.toast_text = format!("Co-op: {} was slain!", who);
                    hud.toast_color = "#F87171".to_string();
                    hud.toast_expires_at = now_ms + 4000;
                }
                changed = true;
            }
            continue;
        }

        // Trade Whispers, Trade stats, AFK
        if let Some(c) = RE_WHISPER.captures(raw) {
            let from_who = c[1].trim().to_string();
            let w_msg = c[2].trim().to_string();
            let is_trade = RE_TRADE_WORDS.is_match(&w_msg);
            let ts_use = if !log_ts.is_empty() {
                log_ts.to_string()
            } else {
                Local::now().format("%H:%M:%S").to_string()
            };
            let w_entry = WhisperEntry {
                ts: ts_use,
                from: from_who.clone(),
                message: w_msg.clone(),
                is_trade,
            };
            live.recent_whispers.insert(0, w_entry.clone());
            live.recent_whispers.truncate(15);
            if !is_backfill {
                if let Ok(mut aw) = rt.active_whisper.write() {
                    let seq = aw.as_ref().map(|(s, _)| s + 1).unwrap_or(1);
                    *aw = Some((seq, w_entry));
                }
                push_event(&mut live.recent_events, "whisper", format!("From {}: {}", from_who, w_msg), log_ts);
                let short = if w_msg.chars().count() > 85 {
                    format!("{}...", w_msg.chars().take(82).collect::<String>())
                } else {
                    w_msg
                };
                hud.toast_text = format!("Whisper ({}): {}", from_who, short);
                hud.toast_color = "#F5B942".to_string();
                hud.toast_expires_at = now_ms + 7000;
            }
            changed = true;
            continue;
        }
        if raw.contains(": Trade accepted.") {
            live.session_stats.trades_accepted += 1;
            if !is_backfill {
                push_event(&mut live.recent_events, "trade", "Trade accepted".to_string(), log_ts);
            }
            changed = true;
            continue;
        }
        if raw.contains(": Trade cancelled.") {
            live.session_stats.trades_cancelled += 1;
            changed = true;
            continue;
        }
        if let Some(c) = RE_AFK.captures(raw) {
            live.character.is_afk = &c[1] == "ON";
            changed = true;
            continue;
        }

        // Live Boss Dialogue & Vendor Reminders (live lines only!)
        if !is_backfill {
            if let Some(c) = RE_DIALOGUE.captures(raw) {
                let spk = c[1].trim();
                let spk_low = spk.to_lowercase();
                if let Some(boss) = BOSS_CATALOG
                    .iter()
                    .find(|b| spk_low == b.key || spk_low.contains(b.key))
                {
                    let exp_ms = now_ms + 65_000;
                    let is_new = live
                        .boss_encounter
                        .as_ref()
                        .map(|b| b.name != boss.name)
                        .unwrap_or(true);
                    let prev_deaths = if !is_new {
                        live.boss_encounter.as_ref().map(|b| b.deaths).unwrap_or(0)
                    } else {
                        0
                    };
                    let started_at = if !is_new {
                        live.boss_encounter
                            .as_ref()
                            .map(|b| b.started_at.clone())
                            .unwrap_or_else(|| Local::now().format("%H:%M:%S").to_string())
                    } else {
                        Local::now().format("%H:%M:%S").to_string()
                    };
                    live.boss_encounter = Some(BossEncounter {
                        name: boss.name.to_string(),
                        element: boss.element.to_string(),
                        tip: boss.tip.to_string(),
                        started_at,
                        expires_at: exp_ms,
                        deaths: prev_deaths,
                    });
                    hud.boss_name = boss.name.to_string();
                    hud.boss_element = boss.element.to_string();
                    hud.boss_tip = boss.tip.to_string();
                    hud.boss_expires_at = exp_ms;
                    if is_new {
                        push_event(
                            &mut live.recent_events,
                            "boss",
                            format!("Boss engaged: {} ({})", boss.name, boss.element),
                            log_ts,
                        );
                    }
                    changed = true;
                    continue;
                }
                if live.character.vendor_check_pending
                    && VENDOR_SPEAKERS.iter().any(|v| *v == spk_low)
                    && is_town_zone(&live.location.zone)
                {
                    live.character.vendor_check_pending = false;
                    let lvl = live.character.level;
                    hud.toast_text = format!(
                        "Vendors refreshed (Lvl {}) — press F10 for Vendor Regex!",
                        lvl
                    );
                    hud.toast_color = "#38BDF8".to_string();
                    hud.toast_expires_at = now_ms + 6000;
                    push_event(
                        &mut live.recent_events,
                        "vendor",
                        format!("Vendor check reminder at {} (Lvl {})", spk, lvl),
                        log_ts,
                    );
                    changed = true;
                }
            }
        }
    }

    changed
}

fn quick_hash(s: &str) -> String {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    format!("{}_{}", s.len(), h.finish())
}

/// Lock-free Win32 clipboard sequence check — ONLY captures text starting with "Item Class:"
pub fn poll_clipboard(rt: &AppRuntime) -> bool {
    let seq = win32_bridge::clipboard_sequence_number();
    {
        let ctx = match rt.parser_ctx.lock() {
            Ok(g) => g,
            Err(_) => return false,
        };
        if seq == ctx.last_clip_seq {
            return false;
        }
    }
    let txt = win32_bridge::try_get_clipboard_text();
    let item_txt = {
        let mut ctx = match rt.parser_ctx.lock() {
            Ok(g) => g,
            Err(_) => return false,
        };
        ctx.last_clip_seq = seq;
        match txt {
            Some(t) if t.starts_with("Item Class:") => {
                let h = quick_hash(&t);
                if h == ctx.last_state_clip_hash {
                    return false;
                }
                ctx.last_state_clip_hash = h;
                t
            }
            _ => return false,
        }
    };

    let summary: String = item_txt
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .take(4)
        .collect::<Vec<_>>()
        .join(" | ");

    let entry = ClipboardEntry {
        captured_at: Utc::now().to_rfc3339(),
        summary: summary.clone(),
        raw: item_txt.clone(),
    };

    if let Ok(mut live) = rt.live.write() {
        live.last_clipboard_item = Some(entry.clone());
        live.recent_clipboard_items.retain(|e| e.raw != item_txt);
        live.recent_clipboard_items.insert(0, entry);
        live.recent_clipboard_items.truncate(14);
        push_event(&mut live.recent_events, "clipboard", format!("Ctrl+C: {}", summary), "");
    }
    if let Ok(mut q) = rt.browser_clip_queue.lock() {
        q.push(item_txt);
        if q.len() > 20 {
            q.remove(0);
        }
    }
    true
}
