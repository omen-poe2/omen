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
    "all that remains",
    "vaal ruins",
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
    BossDef { key: "doryani", name: "Doryani, Royal Thaumaturge", element: "Fire / Light / Phys", tip: "Dodge rotating laser sweeps & ground slams in mech phase; cap Fire/Lightning Res and keep sustain ready!" },
    BossDef { key: "diamora", name: "Diamora, Song of Death", element: "Cold / Phys", tip: "Break gaze line-of-sight; unlocks free Shoreline Hideout." },
    BossDef { key: "blind beast", name: "The Blind Beast", element: "Phys / Light", tip: "Stay behind flanks; drops +10% Light Res + Greater Rune." },
    BossDef { key: "yama", name: "Yama the White", element: "Cold / Phys", tip: "Dodge clone dashes; drops +2 Weapon Set Points." },
    BossDef { key: "omniphobia", name: "Omniphobia", element: "Phys / Chaos", tip: "Keep moving on leap slams; turn in to Tujen for +2 Points." },
    BossDef { key: "oriana", name: "Oriana", element: "Ele / Phys", tip: "WAIT ~30s after kill for the +2 Skill Book drop — don't portal early!" },
    BossDef { key: "the beast", name: "The Beast", element: "All Elements", tip: "Cap 75% Elemental Res & stay mobile through multi-element slams — drops final +2 Skill Book!" },
    BossDef { key: "atziri, the red queen", name: "Atziri, the Red Queen", element: "Fire / Lightning / Phys", tip: "Dodge Flameblast rings and Storm Call telegraphs; NEVER hit the Mirror Clone in split phase!" },
    BossDef { key: "atziri, the fell serpent", name: "Atziri, the Fell Serpent", element: "Chaos / Fire / Phys", tip: "Cap Chaos & Fire Res; sidestep serpent beam sweeps and corrupted blood pools during phase shifts!" },
    BossDef { key: "xipocado", name: "Xipocado, Royal Architect", element: "Phys / Lightning / Chaos", tip: "Burst construct pylons and dodge Vaal beam slams — killing him unlocks extra Restricted Room placement!" },
    BossDef { key: "atziri", name: "Atziri, the Red Queen", element: "Fire / Lightning / Phys", tip: "Dodge Flameblast rings and Storm Call telegraphs; NEVER hit the Mirror Clone in split phase!" },
];

static RE_TS: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(\d{4}/\d{2}/\d{2}\s+\d{2}:\d{2}:\d{2})").unwrap());
static RE_TILE: Lazy<Regex> = Lazy::new(|| Regex::new(r"Tile hash:\s*(\d+)").unwrap());
static RE_DOODAD: Lazy<Regex> = Lazy::new(|| Regex::new(r"Doodad hash:\s*(\d+)").unwrap());
static RE_GEN_AREA: Lazy<Regex> = Lazy::new(|| Regex::new(r#"Generating level (\d+) area "([^"]+)""#).unwrap());
static RE_ENTERED: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[INFO Client \d+\]\s*:\s+You have entered ([^.\r\n]+)\.").unwrap());
static RE_LOADING: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[LOADING SCREEN\]\s*\(([^)]+)\)").unwrap());
static RE_SCENE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[SCENE\]\s+Set Source \[([^\]]+)\]").unwrap());
static RE_IGNORE_ZONE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^(login|character|loading|splash|\(null\)|\(unknown\)|act\s*\d+|world\s*map)$").unwrap());
static RE_LEVEL: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[INFO Client \d+\]\s*:\s+([^\s:(]+)\s*\(([^)]+)\)\s+is now level (\d+)").unwrap());
static RE_ACH: Lazy<Regex> = Lazy::new(|| Regex::new(r"Achi(?:e)?vement stored:\s*([^\r\n]+)").unwrap());
static RE_RECV: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[INFO Client \d+\]\s*:\s+(?:You have|([^\s:]+) has)\s+received ([^.\r\n]+)").unwrap());
static RE_RECV_PASSIVES: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(\d+)\s+Passive Skill Points?").unwrap());
static RE_RECV_WS: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(\d+)\s+Weapon Set Passive Skill Points?").unwrap());
static RE_JOIN_LEAVE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[INFO Client \d+\]\s*:\s+([^\s:]+)\s+has (joined|left) the area\.").unwrap());
static RE_SLAIN: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[INFO Client \d+\]\s*:\s+([^\s:]+)\s+has been slain\.").unwrap());
static RE_WHISPER: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[INFO Client \d+\]\s+@From\s+(?:<[^>]+>\s*)?([^:]+):\s*(.+)$").unwrap());
static RE_TRADE_WORDS: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)buy your|listed for|stash tab|whisper").unwrap());
static RE_AFK: Lazy<Regex> = Lazy::new(|| Regex::new(r":\s+AFK mode is now (ON|OFF)\.").unwrap());
static RE_DIALOGUE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[INFO Client \d+\]\s+([A-Z][A-Za-z0-9 ',\-]{2,44}):\s+(.+)$").unwrap());

pub fn is_town_zone(zone: &str) -> bool {
    let zl = zone.trim().to_ascii_lowercase();
    TOWN_PATTERNS.iter().any(|&t| {
        if t == "kingsmarch" {
            zl == t
        } else {
            zl == t || zl.contains(t)
        }
    })
}

/// Detects whether a PoE 2 zone transition represents an Endgame Map / Pinnacle instance
/// (`area_level >= 65` non-town/non-hideout/non-campaign hub, or Endgame/Map/Tower/Citadel/Breach/Simulacrum area code).
pub fn is_endgame_map_area(zone: &str, area_code: &str, area_level: Option<i32>) -> bool {
    let z = zone.trim();
    if z.is_empty() || is_town_zone(z) {
        return false;
    }
    let zl = z.to_ascii_lowercase();
    let code_lo = area_code.trim().to_ascii_lowercase();
    if code_lo.ends_with("_town")
        || code_lo.contains("hideout")
        || code_lo.contains("mapleagueportal")
        || code_lo.contains("incursionhub")
        || code_lo.contains("incursiontemple")
        || zl == "the realmgate"
        || zl.contains("realmgate")
        || zl.contains("vaal ruins")
        || zl.contains("atziri's temple")
        || zl.contains("lost temple")
    {
        return false;
    }
    if code_lo.starts_with("map")
        || code_lo.starts_with("endgame")
        || code_lo.starts_with("tower")
        || code_lo.starts_with("citadel")
        || code_lo.starts_with("breach")
        || code_lo.starts_with("simulacrum")
    {
        return true;
    }
    if area_level.unwrap_or(0) >= 65 {
        return !crate::roi_tracker::is_campaign_or_non_map_zone(z, area_code);
    }
    false
}

fn act_from_area_code(code: &str) -> Option<&'static str> {
    if code.starts_with("G1_") { Some("Act 1") }
    else if code.starts_with("G2_") { Some("Act 2") }
    else if code.starts_with("G3_") { Some("Act 3") }
    else if code.starts_with("G4_") { Some("Act 4") }
    else if code.starts_with("G5_") { Some("Act 5") }
    else if code.starts_with("G6_") { Some("Act 6") }
    else if code.starts_with("Endgame")
        || code.starts_with("Map")
        || code.starts_with("Tower")
        || code.starts_with("Citadel")
        || code.starts_with("Breach")
        || code.starts_with("Simulacrum")
        || code.starts_with("Incursion")
    {
        Some("Endgame")
    }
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
    rt: &AppRuntime,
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
        rt.bump_state_rev();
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
    let mut active_guide = rt.active_guide_clone();
    let default_map_cost_ex = rt
        .config
        .read()
        .map(|c| c.default_map_cost_ex)
        .unwrap_or(2.0);
    let mut changed = false;
    let mut ledger_dirty = false;
    let mut clear_arc_guide_for_non_merc = false;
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
                let code_lo = code.to_ascii_lowercase();
                if !code_lo.ends_with("_town")
                    && !code_lo.contains("hideout")
                    && !code_lo.contains("mapleagueportal")
                    && !code_lo.contains("incursionhub")
                {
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
                let was_active_combat = !ctx.active_combat_paused;

                if was_active_combat && !ctx.active_combat_zone.is_empty() {
                    let elapsed = (now_utc - ctx.instance_resumed_at).num_seconds().max(0);
                    if !is_backfill {
                        ctx.active_combat_accum_sec += elapsed;
                    }
                    ctx.active_combat_paused = true;
                    if entering_town && !is_backfill {
                        if let Ok(mut ledger) = rt.session_ledger.write() {
                            if ledger.on_map_ended(
                                &ctx.active_combat_tile_hash,
                                ctx.active_combat_accum_sec,
                                ctx.active_combat_deaths,
                                now_ms,
                            ) {
                                ledger_dirty = true;
                            }
                        }
                    }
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
                        if !ctx.active_combat_area_code.is_empty() {
                            live.location.area_code = ctx.active_combat_area_code.clone();
                        }
                        if ctx.active_combat_area_level.is_some() {
                            live.location.area_level = ctx.active_combat_area_level;
                        }
                        if !is_backfill
                            && is_endgame_map_area(
                                &zn,
                                &ctx.active_combat_area_code,
                                ctx.active_combat_area_level,
                            )
                        {
                            if let Ok(mut ledger) = rt.session_ledger.write() {
                                let _ = ledger.on_map_entered(
                                    &zn,
                                    &ctx.active_combat_area_code,
                                    ctx.active_combat_area_level,
                                    &th,
                                    default_map_cost_ex,
                                    now_ms,
                                );
                                ledger_dirty = true;
                            }
                        }
                    } else {
                        let prev_endgame_meta = if !is_backfill && !ctx.active_combat_zone.is_empty()
                        {
                            let mut meta: Option<(u64, bool, Option<u8>, f64, f64)> = None;
                            if let Ok(mut ledger) = rt.session_ledger.write() {
                                if was_active_combat
                                    && ledger.on_map_ended(
                                        &ctx.active_combat_tile_hash,
                                        ctx.active_combat_accum_sec,
                                        ctx.active_combat_deaths,
                                        now_ms,
                                    )
                                {
                                    ledger_dirty = true;
                                }
                                if let Some(run) = ledger.runs.iter().rev().find(|r| {
                                    (!ctx.active_combat_tile_hash.is_empty()
                                        && r.tile_hash == ctx.active_combat_tile_hash)
                                        || r.zone.eq_ignore_ascii_case(&ctx.active_combat_zone)
                                }) {
                                    meta = Some((
                                        run.id,
                                        run.is_endgame_map,
                                        run.waystone_tier,
                                        run.cost_ex,
                                        run.loot_ex,
                                    ));
                                }
                            }
                            meta
                        } else {
                            None
                        };

                        if !is_backfill
                            && !ctx.active_combat_zone.is_empty()
                            && ctx.active_combat_accum_sec >= 8
                        {
                            let ended_at = if !log_ts.is_empty() {
                                log_ts.to_string()
                            } else {
                                Local::now().format("%H:%M:%S").to_string()
                            };
                            let fallback_endgame = is_endgame_map_area(
                                &ctx.active_combat_zone,
                                &ctx.active_combat_area_code,
                                ctx.active_combat_area_level,
                            );
                            let fallback_tier = ctx.active_combat_area_level.and_then(|al| {
                                if fallback_endgame && al >= 65 {
                                    Some((al - 64).clamp(1, 16) as u8)
                                } else {
                                    None
                                }
                            });
                            let (run_id, is_endgame_map, waystone_tier, cost_ex, loot_ex) =
                                prev_endgame_meta.unwrap_or((
                                    0,
                                    fallback_endgame,
                                    fallback_tier,
                                    0.0,
                                    0.0,
                                ));
                            live.recent_runs.insert(
                                0,
                                RunRecord {
                                    id: run_id,
                                    zone: ctx.active_combat_zone.clone(),
                                    area_level: ctx.active_combat_area_level,
                                    duration_sec: ctx.active_combat_accum_sec,
                                    deaths: ctx.active_combat_deaths,
                                    ended_at,
                                    is_endgame_map,
                                    waystone_tier,
                                    cost_ex,
                                    loot_ex,
                                },
                            );
                            live.recent_runs.truncate(15);
                            live.session_stats.instances_cleared += 1;
                        }
                        ctx.active_combat_tile_hash = th;
                        ctx.active_combat_zone = zn.clone();
                        ctx.active_combat_area_code = live.location.area_code.clone();
                        ctx.active_combat_area_level = live.location.area_level;
                        ctx.active_combat_accum_sec = 0;
                        ctx.active_combat_deaths = 0;
                        ctx.instance_resumed_at = now_utc;
                        ctx.active_combat_paused = false;

                        if !is_backfill
                            && is_endgame_map_area(
                                &zn,
                                &live.location.area_code,
                                live.location.area_level,
                            )
                        {
                            if let Ok(mut ledger) = rt.session_ledger.write() {
                                let _ = ledger.on_map_entered(
                                    &zn,
                                    &live.location.area_code,
                                    live.location.area_level,
                                    &ctx.active_combat_tile_hash,
                                    default_map_cost_ex,
                                    now_ms,
                                );
                                ledger_dirty = true;
                            }
                        }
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
                    if !is_backfill && hud.scan_mode {
                        hud.scan_mode = false;
                        hud.toast_text = "Scan Mode auto-paused in combat zone".to_string();
                        hud.toast_color = "#F5B942".to_string();
                        hud.toast_expires_at = now_ms + 4500;
                        hud.force_visible_until = hud.force_visible_until.max(now_ms + 4500);
                        rt.sweep_last_capture_ms.store(0, Ordering::SeqCst);
                        if let Ok(mut q) = rt.pending_actions.lock() {
                            q.push(serde_json::json!({
                                "action": "set_scan_mode",
                                "value": false,
                                "ts": now_ms
                            }));
                        }
                    }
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

        // Level-up detection (multi-class: auto-detect any PoE 2 class not already seen as a co-op partner!)
        if let Some(c) = RE_LEVEL.captures(raw) {
            let who = c[1].to_string();
            let cls = c[2].to_string();
            if let Ok(new_lvl) = c[3].parse::<i32>() {
                let wanted = live.character.name.clone();
                let is_self = (!wanted.is_empty() && who.eq_ignore_ascii_case(&wanted))
                    || (wanted.is_empty() && !live.coop_partners.contains_key(&who));
                if is_self {
                    let prev_name = live.character.name.clone();
                    let prev_class = live.character.class.clone();
                    let prev_lvl = live.character.level;
                    live.character.name = who.clone();
                    live.character.class = cls.clone();
                    if !cls.trim().is_empty() && !crate::state::is_merc_family_class(&cls) {
                        clear_arc_guide_for_non_merc = true;
                        if active_guide.as_ref().map(|g| g.id.as_str())
                            == Some(crate::guide_pack::BUNDLED_ARC_GUIDE_ID)
                        {
                            active_guide = None;
                        }
                    }
                    live.character.level = new_lvl;
                    if live.character.name != prev_name
                        || live.character.level != prev_lvl
                        || live.character.class != prev_class
                    {
                        rt.bump_state_rev();
                    }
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
                        if let Some(ms) = active_guide
                            .as_ref()
                            .and_then(|g| g.milestone_for_level(new_lvl))
                        {
                            hud.milestone_title = if !ms.title.trim().is_empty() {
                                format!("Level {} — {}", new_lvl, ms.title.trim())
                            } else {
                                format!("Level {} Reached (+1 Skill Point)", new_lvl)
                            };
                            hud.milestone_body = ms.body.clone();
                        } else {
                            let ms_body = match new_lvl {
                                14 => "Tier 5 Uncut Skill Gems unlocked + check Act 1 Freythorn (+30 Spirit Skull) — vendors refreshed (F10)!",
                                22 => "Ready for Trial of the Sekhemas (1st Ascendancy) + Tier 7 Uncut Gems — vendors refreshed (F10)!",
                                31 => "Tier 9 Uncut Skill Gems + Act 3 Azak Bog (+30 Spirit = 60 total) — vendors refreshed (F10)!",
                                38 => "Ready for Trial of Chaos (2nd Ascendancy) + Tier 3 Supports — vendors refreshed (F10)!",
                                45 => "Tier 4 Supports unlocked (watch Mana/Spirit cost multipliers!) — vendors refreshed (F10)!",
                                52 => "Mid-campaign gear spike: check Resistance caps, upgraded bases & vendors (F10)!",
                                55 => "3rd Ascendancy Trial + Act 5 Blighted Crypt (+40 Spirit = 100 total) — vendors refreshed (F10)!",
                                65 => "Endgame Maps & Tier 5 Supports (-60% Ele Res penalty!) — verify capped Res & Max Hit in PoB2 Calc!",
                                _ => "Town vendors refreshed! Press F10 -> Ctrl+F -> Ctrl+V.",
                            };
                            hud.milestone_title =
                                format!("Level {} Reached (+1 Skill Point)", new_lvl);
                            hud.milestone_body = ms_body.to_string();
                        }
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
                    add_auto_checked_bonus(rt, &mut live, &mut hud, "a1_freythorn", "Freythorn (+30 Permanent Spirit)", log_ts, is_backfill);
                } else if al.contains("gemrot") || (al.contains("azak") && al.contains("skull")) || (al.contains("bog") && al.contains("skull")) {
                    add_auto_checked_bonus(rt, &mut live, &mut hud, "a3_ignagduk", "Azak Bog (+30 Permanent Spirit)", log_ts, is_backfill);
                } else if al.contains("gemcrust") || (al.contains("blighted") && al.contains("skull")) {
                    add_auto_checked_bonus(rt, &mut live, &mut hud, "a5_skull", "Blighted Crypt (+40 Permanent Spirit)", log_ts, is_backfill);
                } else if al.contains("beira") {
                    add_auto_checked_bonus(rt, &mut live, &mut hud, "a1_beira", "Beira (+10% Cold Resistance)", log_ts, is_backfill);
                } else if al.contains("candlemass") {
                    add_auto_checked_bonus(rt, &mut live, &mut hud, "a1_candle", "Candlemass (+20 Max Life)", log_ts, is_backfill);
                } else if al.contains("frascend1") {
                    add_auto_checked_bonus(rt, &mut live, &mut hud, "a2_asc1", "1st Ascendancy (2/8)", log_ts, is_backfill);
                } else if al.contains("frascend2") {
                    add_auto_checked_bonus(rt, &mut live, &mut hud, "a3_asc2", "2nd Ascendancy (4/8)", log_ts, is_backfill);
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
                        add_auto_checked_bonus(rt, &mut live, &mut hud, bid, lbl, log_ts, is_backfill);
                    } else if ctx.current_act_key == "Act 1" {
                        if !live.auto_checked_bonuses.iter().any(|b| b == "a1_crowbell")
                            && ctx.visited_combat_zones.contains("hunting grounds")
                        {
                            add_auto_checked_bonus(rt, &mut live, &mut hud, "a1_crowbell", "The Crowbell (+2 Weapon Set Points)", log_ts, is_backfill);
                        } else if !live.auto_checked_bonuses.iter().any(|b| b == "a1_lute")
                            && ctx.visited_combat_zones.contains("ogham farmlands")
                        {
                            add_auto_checked_bonus(rt, &mut live, &mut hud, "a1_lute", "Una's Lute (+2 Weapon Set Points)", log_ts, is_backfill);
                        }
                    }
                } else if let Some(wc) = RE_RECV_WS.captures(stat_txt) {
                    if let Ok(pts) = wc[1].parse::<i32>() {
                        live.character.weapon_set_points += pts;
                    }
                } else if st_low.contains("+10%") && st_low.contains("cold resistance") {
                    add_auto_checked_bonus(rt, &mut live, &mut hud, "a1_beira", "Beira (+10% Cold Resistance)", log_ts, is_backfill);
                } else if st_low.contains("+20") && st_low.contains("maximum life") {
                    add_auto_checked_bonus(rt, &mut live, &mut hud, "a1_candle", "Candlemass (+20 Max Life)", log_ts, is_backfill);
                } else if st_low.contains("+30") && st_low.contains("spirit") {
                    let bid = if ctx.current_act_key == "Act 3" { "a3_ignagduk" } else { "a1_freythorn" };
                    add_auto_checked_bonus(rt, &mut live, &mut hud, bid, "+30 Permanent Spirit", log_ts, is_backfill);
                } else if st_low.contains("+40") && st_low.contains("spirit") {
                    add_auto_checked_bonus(rt, &mut live, &mut hud, "a5_skull", "+40 Permanent Spirit", log_ts, is_backfill);
                } else if st_low.contains("+10%") && st_low.contains("fire resistance") {
                    add_auto_checked_bonus(rt, &mut live, &mut hud, "a3_blackjaw", "Blackjaw (+10% Fire Resistance)", log_ts, is_backfill);
                } else if st_low.contains("+10%") && st_low.contains("lightning resistance") {
                    let bid = if ctx.current_act_key == "Act 4" { "a4_kin" } else { "a2_spires" };
                    add_auto_checked_bonus(rt, &mut live, &mut hud, bid, "+10% Lightning Resistance", log_ts, is_backfill);
                } else if st_low.contains("5%") && st_low.contains("maximum mana") {
                    add_auto_checked_bonus(rt, &mut live, &mut hud, "a4_navali", "Navali's Rest (+5% Max Mana)", log_ts, is_backfill);
                } else if st_low.contains("5%") && st_low.contains("maximum life") {
                    add_auto_checked_bonus(rt, &mut live, &mut hud, "a5_vial", "Mysterious Vial (+5% Max Life)", log_ts, is_backfill);
                } else if st_low.contains("charm slot") {
                    add_auto_checked_bonus(rt, &mut live, &mut hud, "a2_relics", "Valley of the Titans (+1 Charm Slot)", log_ts, is_backfill);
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
                    if let Ok(mut ledger) = rt.session_ledger.write() {
                        if let Some(aid) = ledger.active_run_id {
                            if let Some(run) = ledger.runs.iter_mut().rev().find(|r| r.id == aid) {
                                run.deaths = ctx.active_combat_deaths;
                                ledger_dirty = true;
                            }
                        }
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
                let seq = rt.whisper_seq.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                if let Ok(mut aw) = rt.active_whisper.write() {
                    *aw = Some((seq, w_entry.clone()));
                }
                if let Ok(mut wq) = rt.whisper_queue.lock() {
                    let is_dup = wq.iter().any(|v| {
                        v["from"].as_str() == Some(w_entry.from.as_str())
                            && v["message"].as_str() == Some(w_entry.message.as_str())
                            && v["ts"].as_str() == Some(w_entry.ts.as_str())
                    });
                    if !is_dup {
                        wq.push(serde_json::json!({
                            "seq": seq,
                            "ts": w_entry.ts,
                            "from": w_entry.from,
                            "message": w_entry.message,
                            "isTrade": w_entry.is_trade,
                        }));
                        while wq.len() > 25 {
                            wq.remove(0);
                        }
                    }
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

    drop(hud);
    drop(live);
    drop(ctx);
    if clear_arc_guide_for_non_merc {
        let mut cleared_arc = false;
        if let Ok(mut cfg) = rt.config.write() {
            if cfg.active_guide_id.as_deref() == Some(crate::guide_pack::BUNDLED_ARC_GUIDE_ID) {
                cfg.active_guide_id = None;
                cleared_arc = true;
            }
            if cfg
                .active_profile
                .as_deref()
                .map(|p| p.eq_ignore_ascii_case("arc_v2_merc"))
                .unwrap_or(false)
            {
                cfg.active_profile = None;
                cleared_arc = true;
            }
        }
        if cleared_arc {
            rt.save_config();
            rt.reload_active_guide();
            if let Ok(mut tc) = rt.tree_atlas_cache.write() {
                *tc = None;
            }
        }
    }
    if ledger_dirty {
        rt.save_session_ledger();
    }

    changed
}

fn quick_hash(s: &str) -> String {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    format!("{}_{}", s.len(), h.finish())
}

fn record_sweep_event(rt: &AppRuntime, ev: serde_json::Value) {
    if let Ok(mut le) = rt.sweep_last_event.lock() {
        *le = Some(ev);
    }
}

fn is_gem_clipboard_text(cleaned: &str) -> bool {
    for line in cleaned.lines().take(8) {
        let lo = line.trim().to_ascii_lowercase();
        if lo.starts_with("----") {
            break;
        }
        if lo == "rarity: gem" || (lo.starts_with("item class:") && lo.contains("gem")) {
            return true;
        }
    }
    false
}

/// Processes a single clipboard text snapshot synchronously:
/// 1. Detects PoB2 URLs / share codes for non-intrusive 1-click UI import banner (never overwrites!)
/// 2. Strips PoE 2's unusable-item warning line before parsing
/// 3. When `hud.scan_mode` is ON, runs Rust-owned FIFO F6 Guided Sweep intake (gems + gear + dup/error feedback + 400ms debounced recalc!)
/// 4. When `hud.scan_mode` is OFF, queues PoE 2 items for Compare Mode in the UI
pub fn process_clipboard_text(rt: &AppRuntime, raw_text: &str) -> bool {
    if raw_text.trim().is_empty() {
        return false;
    }

    // 1. Non-intrusive PoB2 build URL / share code detection (NEVER silently overwrite live.pob_import!)
    if let Some(candidate) = crate::pob::detect_pob_clipboard_candidate(raw_text) {
        let resolved_site = crate::pob::normalize_build_site_url(&candidate);
        let (kind, preview, site_name) = if let Some(ref rs) = resolved_site {
            ("url", candidate.clone(), Some(rs.site.clone()))
        } else {
            let prefix: String = candidate.chars().take(40).collect();
            (
                "shareCode",
                format!("{}… ({} chars)", prefix, candidate.len()),
                None,
            )
        };
        if let Ok(mut slot) = rt.clipboard_pob_candidate.lock() {
            *slot = Some(serde_json::json!({
                "detectedAt": Utc::now().to_rfc3339(),
                "preview": preview,
                "raw": candidate,
                "kind": kind,
                "site": site_name,
            }));
        }
        return false;
    }

    // 2. Strip PoE 2's "You cannot use this item. Its stats will be ignored" warning line BEFORE parsing
    let cleaned = crate::http_api::strip_unusable_warning(raw_text);
    if !cleaned.trim_start().starts_with("Item Class:") {
        return false;
    }

    let scan_mode = rt.hud.read().map(|h| h.scan_mode).unwrap_or(false);
    let now_ms = AppRuntime::now_ms();

    // 3. Deduplication check (respecting F6 reset flag & emitting "dup" event during F6 Scan Mode!)
    {
        let mut ctx = match rt.parser_ctx.lock() {
            Ok(g) => g,
            Err(_) => return false,
        };
        if rt.clip_hash_reset_pending.swap(false, Ordering::SeqCst) {
            ctx.last_state_clip_hash.clear();
        }
        let h = quick_hash(&cleaned);
        if h == ctx.last_state_clip_hash {
            drop(ctx);
            if scan_mode {
                let seq = rt.sweep_seq.fetch_add(1, Ordering::SeqCst) + 1;
                let title = crate::http_api::quick_item_title(&cleaned);
                record_sweep_event(
                    rt,
                    serde_json::json!({
                        "seq": seq,
                        "kind": "dup",
                        "label": "Already scanned",
                        "message": format!("Already scanned: {}", title),
                        "itemName": title,
                        "ts": now_ms,
                    }),
                );
            }
            return false;
        }
        ctx.last_state_clip_hash = h;
    }

    let summary: String = cleaned
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .take(4)
        .collect::<Vec<_>>()
        .join(" | ");

    let entry = ClipboardEntry {
        captured_at: Utc::now().to_rfc3339(),
        summary: summary.clone(),
        raw: cleaned.clone(),
    };

    if let Ok(mut live) = rt.live.write() {
        live.last_clipboard_item = Some(entry.clone());
        live.recent_clipboard_items.retain(|e| e.raw != cleaned);
        live.recent_clipboard_items.insert(0, entry);
        live.recent_clipboard_items.truncate(14);
        push_event(
            &mut live.recent_events,
            "clipboard",
            format!("Ctrl+C: {}", summary),
            "",
        );
    }

    if scan_mode {
        let seq = rt.sweep_seq.fetch_add(1, Ordering::SeqCst) + 1;
        if is_gem_clipboard_text(&cleaned) {
            match crate::http_api::ingest_gem_sync(rt, &cleaned, None, None, false) {
                Ok(out) => {
                    let kind = if out.is_support { "support" } else { "skill" };
                    let msg = if out.is_support {
                        format!(
                            "Linked {} -> {} ({} gems)",
                            out.name, out.target_group_name, out.group_gem_count
                        )
                    } else if out.socket_count > 0 {
                        format!(
                            "Scanned {} Lv{} ({} sockets)",
                            out.name, out.level, out.socket_count
                        )
                    } else {
                        format!("Scanned {} Lv{}", out.name, out.level)
                    };
                    record_sweep_event(
                        rt,
                        serde_json::json!({
                            "seq": seq,
                            "kind": kind,
                            "label": out.name,
                            "message": msg,
                            "groupIndex": out.group_index,
                            "targetGroupName": out.target_group_name,
                            "ts": now_ms,
                        }),
                    );
                    rt.sweep_recalc_pending.store(true, Ordering::SeqCst);
                    rt.sweep_last_capture_ms
                        .store(now_ms.max(0) as u64, Ordering::SeqCst);
                }
                Err(err_msg) => {
                    record_sweep_event(
                        rt,
                        serde_json::json!({
                            "seq": seq,
                            "kind": "error",
                            "label": "Gem rejected",
                            "message": err_msg.clone(),
                            "ts": now_ms,
                        }),
                    );
                    if let Ok(mut hud) = rt.hud.write() {
                        hud.toast_text = err_msg;
                        hud.toast_color = "#F87171".to_string();
                        hud.toast_expires_at = now_ms + 3800;
                        hud.force_visible_until = hud.force_visible_until.max(now_ms + 3800);
                    }
                }
            }
        } else if crate::http_api::detect_equippable_slot_class(&cleaned).is_some() {
            match crate::http_api::equip_gear_sync(rt, Some(&cleaned), None, false, true) {
                Ok(out) => {
                    let msg = format!("Equipped {} -> {}", out.item_name, out.slot);
                    record_sweep_event(
                        rt,
                        serde_json::json!({
                            "seq": seq,
                            "kind": "gear",
                            "slot": out.slot,
                            "label": format!("{} -> {}", out.item_name, out.slot),
                            "message": msg,
                            "itemName": out.item_name,
                            "ts": now_ms,
                        }),
                    );
                    if let Ok(mut hud) = rt.hud.write() {
                        hud.toast_text = format!("Scanned {} -> {}", out.item_name, out.slot);
                        hud.toast_color = "#62ab7a".to_string();
                        hud.toast_expires_at = now_ms + 3200;
                        hud.force_visible_until = hud.force_visible_until.max(now_ms + 3200);
                    }
                    rt.sweep_recalc_pending.store(true, Ordering::SeqCst);
                    rt.sweep_last_capture_ms
                        .store(now_ms.max(0) as u64, Ordering::SeqCst);
                }
                Err(err_msg) => {
                    record_sweep_event(
                        rt,
                        serde_json::json!({
                            "seq": seq,
                            "kind": "error",
                            "label": "Equip failed",
                            "message": err_msg,
                            "ts": now_ms,
                        }),
                    );
                }
            }
        } else {
            let title = crate::http_api::quick_item_title(&cleaned);
            record_sweep_event(
                rt,
                serde_json::json!({
                    "seq": seq,
                    "kind": "error",
                    "label": "Not equippable",
                    "message": format!("Skipped non-gear: {}", title),
                    "ts": now_ms,
                }),
            );
        }
    } else if let Ok(mut q) = rt.browser_clip_queue.lock() {
        q.push(cleaned);
        if q.len() > 20 {
            q.remove(0);
        }
    }
    true
}

/// Lock-free Win32 clipboard sequence check — captures PoE 2 items/gems AND PoB2 URLs/share codes.
/// Suppresses clipboard writes triggered by Ctrl+D PricePopup (H4 fix) so F6 Scan Mode never auto-equips ground drops!
pub fn poll_clipboard(rt: &AppRuntime) -> bool {
    if rt.ctrl_d_in_flight.load(std::sync::atomic::Ordering::SeqCst)
        || win32_bridge::is_chat_clipboard_suppressed()
    {
        return false;
    }
    let seq = win32_bridge::clipboard_sequence_number();
    let chat_seq = win32_bridge::chat_clipboard_last_seq();
    if chat_seq != 0 && seq == chat_seq {
        if let Ok(mut ctx) = rt.parser_ctx.lock() {
            ctx.last_clip_seq = seq;
        }
        return false;
    }
    let ctrl_d_seq = rt.last_ctrl_d_clip_seq.load(std::sync::atomic::Ordering::SeqCst);
    if ctrl_d_seq != 0 && seq == ctrl_d_seq {
        if let Ok(mut ctx) = rt.parser_ctx.lock() {
            ctx.last_clip_seq = seq;
        }
        return false;
    }
    {
        let mut ctx = match rt.parser_ctx.lock() {
            Ok(g) => g,
            Err(_) => return false,
        };
        if seq == ctx.last_clip_seq {
            if rt.clip_hash_reset_pending.swap(false, Ordering::SeqCst) {
                ctx.last_state_clip_hash.clear();
            }
            return false;
        }
        ctx.last_clip_seq = seq;
    }
    let Some(txt) = win32_bridge::try_get_clipboard_text() else {
        return false;
    };
    process_clipboard_text(rt, &txt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pob_engine::PoBEngineHandle;
    use crate::state::{AppConfig, AppPaths, HudState, LiveState, LogParserContext, PriceCache};
    use once_cell::sync::OnceCell;
    use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU16, AtomicU32, AtomicU64, AtomicUsize};
    use std::sync::{Mutex, RwLock};

    fn make_test_runtime(tag: &str) -> (AppRuntime, std::path::PathBuf) {
        let tmp_dir = std::env::temp_dir().join(format!(
            "omen-log-parser-{}-{}",
            tag,
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&tmp_dir);
        let rt = AppRuntime {
            paths: AppPaths {
                app_data_dir: tmp_dir.clone(),
                resource_dir: tmp_dir.clone(),
                poe2_docs_dir: tmp_dir.clone(),
                build_planner_dir: tmp_dir.clone(),
                ini_path: tmp_dir.join("ini"),
                overrides_path: tmp_dir.join("overrides.json"),
                config_path: tmp_dir.join("config.json"),
                state_path: tmp_dir.join("state.json"),
            },
            client_log: RwLock::new(None),
            config: RwLock::new(AppConfig::default()),
            live: RwLock::new(LiveState::default()),
            hud: RwLock::new(HudState::default()),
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
            lens_state: std::sync::Arc::new(crate::stash_lens::LensRuntimeState::new()),
        };
        (rt, tmp_dir)
    }

    #[test]
    fn endgame_map_detection_and_roi_client_txt_hooks() {
        assert!(!is_endgame_map_area("Clearfell Encampment", "G1_town", Some(1)));
        assert!(!is_endgame_map_area("Shoreline Hideout", "HideoutShoreline", Some(68)));
        assert!(!is_endgame_map_area("Ziggurat Refuge", "G3_town", Some(65)));
        assert!(!is_endgame_map_area("Ogham Farmlands", "G1_5", Some(12)));
        assert!(is_endgame_map_area("Crypt", "MapCrypt", Some(79)));
        assert!(is_endgame_map_area("Lost Tower", "TowerRuins", Some(70)));
        assert!(is_endgame_map_area("Copper Citadel", "CitadelCopper", Some(80)));
        assert!(is_endgame_map_area("Twisted Domain", "BreachDomain", Some(82)));
        assert!(is_endgame_map_area("Simulacrum", "Simulacrum1", Some(75)));
        assert!(is_endgame_map_area("Savannah", "EndgameSavannah", Some(79)));

        let (rt, tmp) = make_test_runtime("roi");
        // Enter T15 Crypt map (area level 79 -> T15)
        let log_enter = concat!(
            "2026/12/21 14:00:00 100 [INFO Client 1] Generating level 79 area \"MapCrypt\" with seed 123\n",
            "2026/12/21 14:00:00 101 [INFO Client 1] Tile hash: 555111\n",
            "2026/12/21 14:00:01 102 [INFO Client 1] : You have entered Crypt.\n",
        );
        assert!(update_state_from_log_text(&rt, log_enter, false));
        {
            let ledger = rt.session_ledger.read().unwrap();
            assert_eq!(ledger.runs.len(), 1);
            assert!(ledger.runs[0].is_endgame_map);
            assert_eq!(ledger.runs[0].waystone_tier, Some(15));
            assert_eq!(ledger.runs[0].cost_ex, 2.0);
            assert!(ledger.runs[0].active);
        }

        // Portal to Hideout -> pauses/ends run without creating a 2nd run
        let log_hideout = concat!(
            "2026/12/21 14:02:00 200 [INFO Client 1] Generating level 65 area \"HideoutShoreline\" with seed 456\n",
            "2026/12/21 14:02:01 201 [INFO Client 1] : You have entered Shoreline Hideout.\n",
        );
        assert!(update_state_from_log_text(&rt, log_hideout, false));
        assert!(!rt.session_ledger.read().unwrap().runs[0].active);

        // Re-enter SAME Crypt instance (same tile hash) -> resumes run 1 without double-charging!
        assert!(update_state_from_log_text(&rt, log_enter, false));
        {
            let ledger = rt.session_ledger.read().unwrap();
            assert_eq!(ledger.runs.len(), 1);
            assert!(ledger.runs[0].active);
            assert_eq!(ledger.runs[0].cost_ex, 2.0);
        }

        // Simulate >= 8s elapsed and transition to next T16 map
        rt.parser_ctx.lock().unwrap().active_combat_accum_sec = 145;
        let log_next = concat!(
            "2026/12/21 14:05:00 300 [INFO Client 1] Generating level 80 area \"MapSavannah\" with seed 789\n",
            "2026/12/21 14:05:00 301 [INFO Client 1] Tile hash: 999222\n",
            "2026/12/21 14:05:01 302 [INFO Client 1] : You have entered Savannah.\n",
        );
        assert!(update_state_from_log_text(&rt, log_next, false));
        {
            let live = rt.live.read().unwrap();
            assert_eq!(live.recent_runs.len(), 1);
            assert_eq!(live.recent_runs[0].zone, "Crypt");
            assert!(live.recent_runs[0].is_endgame_map);
            assert_eq!(live.recent_runs[0].waystone_tier, Some(15));
            assert_eq!(live.recent_runs[0].cost_ex, 2.0);
            assert!(live.recent_runs[0].id >= 1);
        }
        assert!(crate::paths::ledger_path(&rt.paths).is_file());

        rt.pob_engine.shutdown();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn portal_reentry_without_generating_level_resumes_active_map_run() {
        let (rt, tmp) = make_test_runtime("portal-reentry");

        // 1. Initial entry into T15 Crypt map (emits Generating level + Tile hash + You have entered)
        let log_enter = concat!(
            "2026/12/21 15:00:00 100 [INFO Client 1] Generating level 79 area \"MapCrypt\" with seed 123\n",
            "2026/12/21 15:00:00 101 [INFO Client 1] Tile hash: 777888\n",
            "2026/12/21 15:00:01 102 [INFO Client 1] : You have entered Crypt.\n",
        );
        assert!(update_state_from_log_text(&rt, log_enter, false));
        let run_id = {
            let ledger = rt.session_ledger.read().unwrap();
            assert_eq!(ledger.runs.len(), 1);
            assert!(ledger.runs[0].active);
            assert_eq!(ledger.active_run_id, Some(ledger.runs[0].id));
            assert_eq!(ledger.runs[0].waystone_tier, Some(15));
            assert_eq!(ledger.runs[0].cost_ex, 2.0);
            ledger.runs[0].id
        };

        // 2. Portal to Hideout (overwrites live.location.area_code to HideoutShoreline & pauses run)
        let log_hideout = concat!(
            "2026/12/21 15:01:30 200 [INFO Client 1] Generating level 65 area \"HideoutShoreline\" with seed 456\n",
            "2026/12/21 15:01:31 201 [INFO Client 1] : You have entered Shoreline Hideout.\n",
        );
        assert!(update_state_from_log_text(&rt, log_hideout, false));
        assert_eq!(rt.live.read().unwrap().location.area_code, "HideoutShoreline");
        {
            let ledger = rt.session_ledger.read().unwrap();
            assert!(!ledger.runs[0].active);
            assert_eq!(ledger.active_run_id, None);
        }

        // 3. Re-enter portal into EXISTING Crypt instance WITHOUT a new "Generating level" line
        let log_portal_reentry = concat!(
            "2026/12/21 15:02:00 300 [INFO Client 1] Tile hash: 777888\n",
            "2026/12/21 15:02:01 301 [INFO Client 1] : You have entered Crypt.\n",
        );
        assert!(update_state_from_log_text(&rt, log_portal_reentry, false));
        {
            let ledger = rt.session_ledger.read().unwrap();
            assert_eq!(ledger.runs.len(), 1, "Portal re-entry must NOT create a duplicate run");
            assert!(ledger.runs[0].active, "Portal re-entry MUST resume active map run in SessionLedger");
            assert_eq!(ledger.active_run_id, Some(run_id));
            assert_eq!(ledger.runs[0].cost_ex, 2.0, "Portal re-entry must NOT double-charge map cost");
        }
        {
            let live = rt.live.read().unwrap();
            assert!(live.instance.is_same_instance);
            assert_eq!(live.location.area_code, "MapCrypt");
            assert_eq!(live.location.area_level, Some(79));
        }

        rt.pob_engine.shutdown();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn level_up_milestones_respect_active_guide_vs_class_neutral_freeform() {
        let (rt, tmp) = make_test_runtime("milestones");
        rt.live.write().unwrap().character.level = 13;

        // 1. Freeform mode (active_guide = None) -> strictly class-neutral Lv 14 milestone (NO Rapid Shot / Crossbow!)
        let lvl_line = "2026/12/21 14:10:00 400 [INFO Client 1] : AuraMonk (Monk) is now level 14\n";
        assert!(update_state_from_log_text(&rt, lvl_line, false));
        {
            let body = rt.hud.read().unwrap().milestone_body.clone();
            assert!(body.contains("Tier 5 Uncut"));
            assert!(!body.to_lowercase().contains("rapid shot"));
            assert!(!body.to_lowercase().contains("galvanic rounds"));
            assert!(!body.to_lowercase().contains("crossbow"));
        }

        // 2. With bundled ARC guide explicitly opted in -> uses guide.milestone_for_level(14)
        rt.live.write().unwrap().character.level = 13;
        rt.live.write().unwrap().character.name.clear();
        rt.live.write().unwrap().character.class = "Mercenary".to_string();
        rt.config.write().unwrap().active_guide_id =
            Some(crate::guide_pack::BUNDLED_ARC_GUIDE_ID.to_string());
        rt.reload_active_guide();
        assert!(rt.active_guide_clone().is_some());
        let merc_line = "2026/12/21 14:11:00 401 [INFO Client 1] : RhoaMerc (Mercenary) is now level 14\n";
        assert!(update_state_from_log_text(&rt, merc_line, false));
        {
            let hud = rt.hud.read().unwrap();
            assert!(hud.milestone_body.contains("Galvanic Rounds"));
            assert!(hud.milestone_title.contains("14"));
        }

        // 3. Switching to a non-Mercenary character clears bundled ARC guide automatically!
        rt.live.write().unwrap().character.name.clear();
        rt.live.write().unwrap().character.level = 13;
        let witch_line = "2026/12/21 14:12:00 402 [INFO Client 1] : FlameWitch (Witch) is now level 14\n";
        assert!(update_state_from_log_text(&rt, witch_line, false));
        assert!(rt.config.read().unwrap().active_guide_id.is_none());
        assert!(rt.active_guide_clone().is_none());
        assert!(!rt.hud.read().unwrap().milestone_body.to_lowercase().contains("galvanic rounds"));

        rt.pob_engine.shutdown();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v840_poe2_1_0_zones_anchored_chat_spoof_guard_and_single_map_end() {
        // P4 P1-6: Town & 1.0 endgame hub classification
        assert!(is_town_zone("All That Remains"));
        assert!(is_town_zone("Kingsmarch"));
        assert!(!is_town_zone("Ruins of Kingsmarch"));
        assert!(!is_endgame_map_area("All That Remains", "EndgameHub", Some(68)));
        assert!(!is_endgame_map_area("The Realmgate", "MapLeaguePortal", Some(68)));
        assert!(!is_endgame_map_area("Limestone Hideout", "MapHideoutLimestone", Some(68)));
        assert!(is_endgame_map_area("Ruins of Kingsmarch", "MapKingsmarchRuins", Some(79)));

        // P4 P1-7: Global chat spoofing must NEVER match anchored Client.txt regexes!
        let (rt, tmp) = make_test_runtime("spoof-guard");
        rt.live.write().unwrap().character.name = "HeroName".to_string();
        let spoof_lines = concat!(
            "2026/12/23 12:00:00 100 [INFO Client 1] #Troll: You have entered FakeZone.\n",
            "2026/12/23 12:00:01 101 [INFO Client 1] #Troll: HeroName has been slain.\n",
            "2026/12/23 12:00:02 102 [INFO Client 1] #Troll: HeroName (Monk) is now level 99\n",
            "2026/12/23 12:00:03 103 [INFO Client 1] #Troll: FakeBuddy has joined the area.\n",
            "2026/12/23 12:00:04 104 [INFO Client 1] #Troll: You have received 2 Passive Skill Points.\n",
            "2026/12/23 12:00:05 105 [INFO Client 1] #Troll: @From FakeBuyer: Hi, I would like to buy your ring\n",
        );
        assert!(!update_state_from_log_text(&rt, spoof_lines, false));
        {
            let lv = rt.live.read().unwrap();
            assert!(lv.location.zone.is_empty());
            assert_eq!(lv.session_stats.total_deaths, 0);
            assert_eq!(lv.character.level, 1);
            assert!(lv.recent_whispers.is_empty());
        }

        // P4 P1-9: Map A -> Hideout -> Map B does NOT overwrite Map A's ended_at_ms!
        let log_a = concat!(
            "2026/12/23 12:10:00 100 [INFO Client 1] Generating level 79 area \"MapCrypt\" with seed 1\n",
            "2026/12/23 12:10:00 101 [INFO Client 1] Tile hash: 111222\n",
            "2026/12/23 12:10:01 102 [INFO Client 1] : You have entered Crypt.\n",
        );
        assert!(update_state_from_log_text(&rt, log_a, false));
        let log_ho = concat!(
            "2026/12/23 12:12:00 200 [INFO Client 1] Generating level 65 area \"HideoutShoreline\" with seed 2\n",
            "2026/12/23 12:12:01 201 [INFO Client 1] : You have entered Shoreline Hideout.\n",
        );
        assert!(update_state_from_log_text(&rt, log_ho, false));
        let ended_at_hideout = rt.session_ledger.read().unwrap().runs[0].ended_at_ms;
        assert!(ended_at_hideout.is_some());
        std::thread::sleep(std::time::Duration::from_millis(15));
        let log_b = concat!(
            "2026/12/23 12:15:00 300 [INFO Client 1] Generating level 80 area \"MapSavannah\" with seed 3\n",
            "2026/12/23 12:15:00 301 [INFO Client 1] Tile hash: 333444\n",
            "2026/12/23 12:15:01 302 [INFO Client 1] : You have entered Savannah.\n",
        );
        assert!(update_state_from_log_text(&rt, log_b, false));
        assert_eq!(rt.session_ledger.read().unwrap().runs[0].ended_at_ms, ended_at_hideout);

        rt.pob_engine.shutdown();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v850_log_parser_bumps_state_rev_on_level_and_bonus_detections() {
        let (rt, tmp) = make_test_runtime("state-rev-bumps");
        assert_eq!(rt.current_state_rev(), 0);

        // 1. Character name + level update bumps state_rev
        let lvl_line = "2026/12/23 13:00:00 100 [INFO Client 1] : RevHero (Monk) is now level 24\n";
        assert!(update_state_from_log_text(&rt, lvl_line, false));
        let rev_after_lvl = rt.current_state_rev();
        assert!(rev_after_lvl >= 1, "Level-up must bump state_rev");

        // Replaying identical character/level line does NOT spuriously bump state_rev
        assert!(update_state_from_log_text(&rt, lvl_line, false));
        assert_eq!(rt.current_state_rev(), rev_after_lvl);

        // 2. Auto-checked bonus bumps state_rev
        let bonus_line = "2026/12/23 13:01:00 101 [INFO Client 1] : You have received +10% to Cold Resistance.\n";
        assert!(update_state_from_log_text(&rt, bonus_line, false));
        let rev_after_bonus = rt.current_state_rev();
        assert!(rev_after_bonus > rev_after_lvl, "Auto-checked bonus must bump state_rev");
        {
            let lv = rt.live.read().unwrap();
            assert!(lv.auto_checked_bonuses.iter().any(|b| b == "a1_beira"));
            assert!(lv.checked_bonuses.iter().any(|b| b == "a1_beira"));
        }

        // Duplicate bonus line does NOT bump state_rev again
        assert!(update_state_from_log_text(&rt, bonus_line, false));
        assert_eq!(rt.current_state_rev(), rev_after_bonus);

        rt.pob_engine.shutdown();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn vaal_temple_client_log_hub_run_and_boss_detection() {
        let (rt, tmp) = make_test_runtime("vaal-temple");

        // 1. Entering Vaal Ruins (Level 65 Temple Console Hub) must NOT bill a Waystone map run!
        let log_hub = concat!(
            "2026/12/28 10:00:00 100 [INFO Client 1] Generating level 65 area \"IncursionHubEndgame\" with seed 11\n",
            "2026/12/28 10:00:01 101 [INFO Client 1] : You have entered Vaal Ruins.\n",
        );
        assert!(update_state_from_log_text(&rt, log_hub, false));
        assert!(rt.session_ledger.read().unwrap().runs.is_empty());

        // 2. Entering Atziri's Temple (costs 6 Energised Crystals, 0 Waystone cost) must NOT bill a paid Waystone map!
        let log_temple = concat!(
            "2026/12/28 10:01:00 200 [INFO Client 1] Generating level 80 area \"IncursionTemple\" with seed 22\n",
            "2026/12/28 10:01:00 201 [INFO Client 1] Tile hash: 888999\n",
            "2026/12/28 10:01:01 202 [INFO Client 1] : You have entered Atziri's Temple.\n",
        );
        assert!(update_state_from_log_text(&rt, log_temple, false));
        assert!(rt.session_ledger.read().unwrap().runs.is_empty());

        // 3. Boss encounters for Xipocado, Atziri the Red Queen, and Atziri the Fell Serpent
        let boss_xip = "2026/12/28 10:02:00 300 [INFO Client 1] Xipocado, Royal Architect: Your design is flawed!\n";
        assert!(update_state_from_log_text(&rt, boss_xip, false));
        assert_eq!(
            rt.live.read().unwrap().boss_encounter.as_ref().map(|b| b.name.as_str()),
            Some("Xipocado, Royal Architect")
        );

        let boss_serpent = "2026/12/28 10:03:00 301 [INFO Client 1] Atziri, the Fell Serpent: Witness true ascension!\n";
        assert!(update_state_from_log_text(&rt, boss_serpent, false));
        assert_eq!(
            rt.live.read().unwrap().boss_encounter.as_ref().map(|b| b.name.as_str()),
            Some("Atziri, the Fell Serpent")
        );

        let boss_queen = "2026/12/28 10:04:00 302 [INFO Client 1] Atziri, the Red Queen: Kneel before the Vaal!\n";
        assert!(update_state_from_log_text(&rt, boss_queen, false));
        assert_eq!(
            rt.live.read().unwrap().boss_encounter.as_ref().map(|b| b.name.as_str()),
            Some("Atziri, the Red Queen")
        );

        // 4. Returning to Vaal Ruins marks recently_finished_temple = true
        assert!(update_state_from_log_text(&rt, log_hub, false));
        let st = crate::temple::detect_client_temple_status(&rt.live.read().unwrap());
        assert!(st.in_hub);
        assert!(!st.in_temple);
        assert!(st.recently_finished_temple);

        rt.pob_engine.shutdown();
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
