//! Safe 1-Key PoE 2 Chat QoL Macros — 100% GGG ToS Compliant.
//!
//! Guardrails enforced in Rust:
//! - Strictly 1 physical keypress or 1 manual UI click = 1 single chat message.
//! - PoE 2 foreground-only dynamic hotkey registration (see `win32_bridge.rs`).
//! - Reserved key blocklist: never hijacks PoE 2 (`F1`, `Ctrl+Alt+C`), Omen
//!   (`F6`/`F7`/`F9`/`F10`/`F11`/`Ctrl+D`), Windows (`Alt+F4`, `Ctrl+C`/`V`/`X`/`A`),
//!   or typing/skill keys (`Esc`, `Tab`, `Enter`, `Space`, unmodified `A-Z`/`0-9`).
//! - Strict command allowlist: PoE 2 slash utility commands OR `@{last_whisper} <msg>` only.
//! - Rejects `\r`, `\n`, `\0`, ASCII control chars `< 0x20`, `;` chaining, and multi-command `/`.
//! - Enforces `<= 180` chars and `>= 600ms` per-macro cooldown.

use once_cell::sync::Lazy;
use regex::{NoExpand, Regex};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

static RE_PLACEHOLDER_CHAR: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)\{char\}").expect("valid char placeholder regex"));
static RE_PLACEHOLDER_LAST_WHISPER: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\{last_whisper\}").expect("valid last_whisper placeholder regex")
});
static RE_PLACEHOLDER_ZONE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)\{zone\}").expect("valid zone placeholder regex"));

pub const MAX_CHAT_MACROS: usize = 8;
pub const MAX_MACRO_LEN: usize = 180;
pub const MACRO_COOLDOWN_MS: u64 = 600;

// ABI-stable Win32 RegisterHotKey modifier flags (platform-independent values)
pub const MOD_ALT: u32 = 0x0001;
pub const MOD_CONTROL: u32 = 0x0002;
pub const MOD_SHIFT: u32 = 0x0004;
pub const MOD_NOREPEAT: u32 = 0x4000;

// ABI-stable Win32 Virtual-Key codes
pub const VK_F1: u32 = 0x70;
pub const VK_F2: u32 = 0x71;
pub const VK_F3: u32 = 0x72;
pub const VK_F4: u32 = 0x73;
pub const VK_F5: u32 = 0x74;
pub const VK_F6: u32 = 0x75;
pub const VK_F7: u32 = 0x76;
pub const VK_F8: u32 = 0x77;
pub const VK_F9: u32 = 0x78;
pub const VK_F10: u32 = 0x79;
pub const VK_F11: u32 = 0x7A;
pub const VK_F12: u32 = 0x7B;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChatMacroSlot {
    pub id: String,
    pub label: String,
    pub hotkey: String,
    pub template: String,
    pub enabled: bool,
    pub builtin: bool,
}

/// Returns the default 8 PoE 2 chat macro slots:
/// `F5 /hideout` enabled by default; `F2`/`F3`/`F4`/`Alt+1`/`Alt+2` ready to toggle ON with 1 click;
/// plus 2 blank custom slots.
pub fn default_chat_macros() -> Vec<ChatMacroSlot> {
    vec![
        ChatMacroSlot {
            id: "hideout".to_string(),
            label: "Hideout".to_string(),
            hotkey: "F5".to_string(),
            template: "/hideout".to_string(),
            enabled: true,
            builtin: true,
        },
        ChatMacroSlot {
            id: "remaining".to_string(),
            label: "Monsters Remaining".to_string(),
            hotkey: "F2".to_string(),
            template: "/remaining".to_string(),
            enabled: false,
            builtin: true,
        },
        ChatMacroSlot {
            id: "deaths".to_string(),
            label: "Death Count".to_string(),
            hotkey: "F3".to_string(),
            template: "/deaths".to_string(),
            enabled: false,
            builtin: true,
        },
        ChatMacroSlot {
            id: "leave_party".to_string(),
            label: "Leave Party".to_string(),
            hotkey: "F4".to_string(),
            template: "/kick {char}".to_string(),
            enabled: false,
            builtin: true,
        },
        ChatMacroSlot {
            id: "reply_1m".to_string(),
            label: "Reply: 1 Min (In Map)".to_string(),
            hotkey: "Alt+1".to_string(),
            template: "@{last_whisper} One sec, finishing map/boss — will invite right away!"
                .to_string(),
            enabled: false,
            builtin: true,
        },
        ChatMacroSlot {
            id: "reply_ty".to_string(),
            label: "Reply: Thanks / GL".to_string(),
            hotkey: "Alt+2".to_string(),
            template: "@{last_whisper} Thanks, GL!".to_string(),
            enabled: false,
            builtin: true,
        },
        ChatMacroSlot {
            id: "custom_1".to_string(),
            label: "Custom Macro 1".to_string(),
            hotkey: String::new(),
            template: String::new(),
            enabled: false,
            builtin: false,
        },
        ChatMacroSlot {
            id: "custom_2".to_string(),
            label: "Custom Macro 2".to_string(),
            hotkey: String::new(),
            template: String::new(),
            enabled: false,
            builtin: false,
        },
    ]
}

fn contains_forbidden_control_chars(s: &str) -> bool {
    s.chars()
        .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
}

/// Checks whether any whitespace-delimited token after token 0 starts with `'/'`,
/// catching chained/embedded slash commands while allowing benign mid-word slashes like `"map/boss"`.
fn has_embedded_slash_command(clean: &str) -> bool {
    clean
        .split_whitespace()
        .skip(1)
        .any(|tok| tok.starts_with('/'))
}

/// Parses and validates a hotkey string against the reserved key blocklist and allowed families.
///
/// Allowed hotkeys:
/// - Unmodified: `F2`, `F3`, `F4`, `F5`, `F8`, `F12`
/// - `Alt+<0..9|A..Z|F2..F12>` (excluding `Alt+F4`)
/// - `Ctrl+Alt+<0..9|A..Z|F2..F12>` (excluding `Ctrl+Alt+C`)
/// - `Shift+<F2..F12>`
///
/// Returns `(win32_mods | MOD_NOREPEAT, win32_vk)`.
pub fn parse_and_validate_hotkey(raw: &str) -> Result<(u32, u32), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Hotkey cannot be empty".to_string());
    }
    if contains_forbidden_control_chars(trimmed) {
        return Err("Hotkey contains invalid control characters".to_string());
    }

    let parts: Vec<&str> = trimmed.split('+').map(str::trim).collect();
    if parts.is_empty() || parts.iter().any(|p| p.is_empty()) {
        return Err(format!("Malformed hotkey syntax: '{trimmed}'"));
    }

    let mut has_alt = false;
    let mut has_ctrl = false;
    let mut has_shift = false;

    for &m in &parts[..parts.len() - 1] {
        match m.to_ascii_lowercase().as_str() {
            "alt" => {
                if has_alt {
                    return Err(format!("Duplicate Alt modifier in hotkey '{trimmed}'"));
                }
                has_alt = true;
            }
            "ctrl" | "control" => {
                if has_ctrl {
                    return Err(format!("Duplicate Ctrl modifier in hotkey '{trimmed}'"));
                }
                has_ctrl = true;
            }
            "shift" => {
                if has_shift {
                    return Err(format!("Duplicate Shift modifier in hotkey '{trimmed}'"));
                }
                has_shift = true;
            }
            "win" | "meta" | "super" | "cmd" => {
                return Err(format!(
                    "Reserved modifier '{m}': Windows/Meta hotkeys cannot be bound"
                ));
            }
            other => {
                return Err(format!("Unknown hotkey modifier '{other}' in '{trimmed}'"));
            }
        }
    }

    let key_raw = parts[parts.len() - 1];
    let key_up = key_raw.to_ascii_uppercase();

    // Explicit reserved key blocklist checks (clear diagnostics first)
    if matches!(
        key_up.as_str(),
        "ESC" | "ESCAPE" | "TAB" | "ENTER" | "RETURN" | "SPACE" | "SPACEBAR"
    ) {
        return Err(format!(
            "Reserved hotkey '{trimmed}': {key_up} cannot be bound to a chat macro"
        ));
    }

    if key_up == "F1" {
        return Err(format!(
            "Reserved hotkey '{trimmed}': F1 is reserved by PoE 2"
        ));
    }

    if has_alt && !has_ctrl && !has_shift && key_up == "F4" {
        return Err("Reserved hotkey 'Alt+F4': reserved by Windows".to_string());
    }

    if has_ctrl && !has_alt && !has_shift {
        if matches!(key_up.as_str(), "D" | "C" | "V" | "X" | "A") {
            return Err(format!(
                "Reserved hotkey '{trimmed}': Ctrl+{key_up} cannot be overridden"
            ));
        }
        return Err(format!(
            "Unsupported modifier in '{trimmed}': Ctrl-only shortcuts are blocked (use Alt+<key>, Ctrl+Alt+<key>, or Shift+F2..F12)"
        ));
    }

    if has_ctrl && has_alt && !has_shift && key_up == "C" {
        return Err(
            "Reserved hotkey 'Ctrl+Alt+C': used by PoE 2 advanced item copy".to_string(),
        );
    }

    if !has_alt && !has_ctrl && !has_shift {
        if matches!(key_up.as_str(), "F6" | "F7" | "F9" | "F10" | "F11") {
            return Err(format!(
                "Reserved hotkey '{key_up}': already bound by Omen companion controls"
            ));
        }
        if key_up.len() == 1 {
            let b = key_up.as_bytes()[0];
            if b.is_ascii_alphabetic() || b.is_ascii_digit() {
                return Err(format!(
                    "Reserved hotkey '{key_up}': unmodified letters and digits cannot be bound (use Alt+{key_up} or Ctrl+Alt+{key_up})"
                ));
            }
        }
    }

    // Parse key into VK code and categorize key kind
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum KeyKind {
        Function(u8),
        AlphaNum,
    }

    let (kind, vk): (KeyKind, u32) = if let Some(num_str) = key_up.strip_prefix('F') {
        match num_str.parse::<u8>() {
            Ok(n @ 2..=12) => (KeyKind::Function(n), VK_F1 + (n as u32 - 1)),
            _ => {
                return Err(format!(
                    "Unsupported function key '{key_raw}' in hotkey '{trimmed}' (allowed: F2..F12)"
                ));
            }
        }
    } else if key_up.len() == 1 {
        let b = key_up.as_bytes()[0];
        if b.is_ascii_uppercase() || b.is_ascii_digit() {
            (KeyKind::AlphaNum, b as u32)
        } else {
            return Err(format!("Unsupported key '{key_raw}' in hotkey '{trimmed}'"));
        }
    } else {
        return Err(format!("Unsupported key '{key_raw}' in hotkey '{trimmed}'"));
    };

    // Enforce exact allowed modifier + key combinations
    match (has_ctrl, has_alt, has_shift, kind) {
        // Unmodified: strictly F2, F3, F4, F5, F8, F12
        (false, false, false, KeyKind::Function(n))
            if matches!(n, 2 | 3 | 4 | 5 | 8 | 12) =>
        {
            Ok((MOD_NOREPEAT, vk))
        }
        // Alt + <0..9 | A..Z | F2..F12> (Alt+F4 already rejected above)
        (false, true, false, KeyKind::AlphaNum)
        | (false, true, false, KeyKind::Function(2..=12)) => Ok((MOD_ALT | MOD_NOREPEAT, vk)),
        // Ctrl+Alt + <0..9 | A..Z | F2..F12> (Ctrl+Alt+C already rejected above)
        (true, true, false, KeyKind::AlphaNum)
        | (true, true, false, KeyKind::Function(2..=12)) => {
            Ok((MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, vk))
        }
        // Shift + <F2..F12>
        (false, false, true, KeyKind::Function(2..=12)) => Ok((MOD_SHIFT | MOD_NOREPEAT, vk)),
        _ => Err(format!(
            "Unsupported hotkey combination '{trimmed}' (allowed: F2-F5/F8/F12, Alt+<key>, Ctrl+Alt+<key>, Shift+F2..F12)"
        )),
    }
}

/// Validates a macro command template against strict GGG ToS allowlist and injection rules.
pub fn validate_macro_template(template: &str) -> Result<(), String> {
    if contains_forbidden_control_chars(template) {
        return Err(
            "Macro template contains forbidden newline or ASCII control characters".to_string(),
        );
    }

    let clean = template.trim();
    if clean.is_empty() {
        return Err("Macro command template cannot be empty".to_string());
    }
    if clean.len() > MAX_MACRO_LEN * 4 || clean.chars().count() > MAX_MACRO_LEN {
        return Err(format!(
            "Macro command exceeds maximum length of {MAX_MACRO_LEN} characters"
        ));
    }
    if clean.contains(';') {
        return Err("Command chaining (';') is forbidden in chat macros".to_string());
    }
    if has_embedded_slash_command(clean) {
        return Err("Multiple slash commands are forbidden in chat macros".to_string());
    }

    // Path 1: Direct whisper reply to most recent whisper sender: `@{last_whisper} <message>`
    if clean.starts_with('@') {
        let lo = clean.to_ascii_lowercase();
        let prefix = "@{last_whisper} ";
        if !lo.starts_with(prefix) {
            return Err(
                "Whisper macros must start with '@{last_whisper} <message>'".to_string(),
            );
        }
        let body = clean[prefix.len()..].trim();
        if body.is_empty() {
            return Err("Whisper reply macro must include a non-empty message".to_string());
        }
        return Ok(());
    }

    // Path 2: Exact PoE 2 slash utility commands
    if clean.starts_with('/') {
        let (cmd_raw, rest_opt) = match clean.split_once(char::is_whitespace) {
            Some((c, r)) => (c, Some(r.trim())),
            None => (clean, None),
        };
        let cmd_lo = cmd_raw.to_ascii_lowercase();

        // Zero-arg utility commands (exact match only)
        if matches!(
            cmd_lo.as_str(),
            "/remaining" | "/deaths" | "/played" | "/passives" | "/kills" | "/oos"
        ) {
            if let Some(rest) = rest_opt {
                if !rest.is_empty() {
                    return Err(format!(
                        "Utility command '{cmd_lo}' does not accept extra arguments"
                    ));
                }
            }
            return Ok(());
        }

        // `/hideout` accepts zero args or a single target player name (never multi-word or `{zone}`)
        if cmd_lo == "/hideout" {
            if let Some(arg) = rest_opt.filter(|s| !s.is_empty()) {
                if arg.contains('/') || arg.split_whitespace().count() > 1 {
                    return Err(
                        "Command '/hideout' accepts at most a single target player name"
                            .to_string(),
                    );
                }
                if arg.to_ascii_lowercase().contains("{zone}") {
                    return Err(
                        "Placeholder '{zone}' is not allowed as a '/hideout' target".to_string(),
                    );
                }
            }
            return Ok(());
        }

        // Optional-message utility commands (`/afk`, `/dnd`)
        if matches!(cmd_lo.as_str(), "/afk" | "/dnd") {
            return Ok(());
        }

        // Target-required utility commands (`/kick `, `/invite `, `/tradewith `)
        if matches!(cmd_lo.as_str(), "/kick" | "/invite" | "/tradewith") {
            let arg = rest_opt.unwrap_or("");
            if arg.is_empty() {
                return Err(format!(
                    "Command '{cmd_lo}' requires a target argument (e.g. '{{char}}' or '{{last_whisper}}')"
                ));
            }
            if arg.contains('/') || arg.split_whitespace().count() > 1 {
                return Err(format!(
                    "Command '{cmd_lo}' expects a single target player name or placeholder"
                ));
            }
            if arg.to_ascii_lowercase().contains("{zone}") {
                return Err(format!(
                    "Placeholder '{{zone}}' is not allowed as a '{cmd_lo}' target"
                ));
            }
            return Ok(());
        }

        return Err(format!(
            "Command '{cmd_raw}' is not in the PoE 2 chat macro allowlist"
        ));
    }

    Err(
        "Macro must start with an allowlisted PoE 2 '/' utility command or '@{last_whisper} <message>'"
            .to_string(),
    )
}

/// Validates a concrete (already expanded) PoE 2 chat command for `/api/send-chat` and post-expansion checks.
///
/// Permits strictly:
/// - Zero-arg utility commands: `/remaining`, `/deaths`, `/played`, `/passives`, `/kills`, `/oos`
/// - `/hideout` (zero args or single target player name)
/// - `/afk [message]`, `/dnd [message]`
/// - `/kick <single_token>`, `/invite <single_token>`, `/tradewith <single_token>`
/// - `@<single_token> <non-empty message>`
///
/// Enforces `<= 180` chars, zero `;`, zero control/newline/Unicode separator chars, and zero multi-command chaining.
pub fn validate_concrete_chat_command(cmd: &str) -> Result<(), String> {
    if contains_forbidden_control_chars(cmd) {
        return Err("Chat command contains forbidden newline or control characters".to_string());
    }

    let clean = cmd.trim();
    if clean.is_empty() {
        return Err("Chat command cannot be empty".to_string());
    }
    if clean.len() > MAX_MACRO_LEN * 4 || clean.chars().count() > MAX_MACRO_LEN {
        return Err(format!(
            "Chat command exceeds maximum length of {MAX_MACRO_LEN} characters"
        ));
    }
    if clean.contains(';') {
        return Err("Command chaining (';') is forbidden in chat commands".to_string());
    }
    if has_embedded_slash_command(clean) {
        return Err("Multiple slash commands are forbidden in chat commands".to_string());
    }

    if let Some(after_at) = clean.strip_prefix('@') {
        let Some((target, body)) = after_at.split_once(' ') else {
            return Err("Whisper command must be formatted as '@<player> <message>'".to_string());
        };
        if target.is_empty()
            || target.contains('/')
            || target.contains('@')
            || target.chars().any(char::is_whitespace)
        {
            return Err(
                "Whisper command requires a single valid player target after '@'".to_string(),
            );
        }
        if body.trim().is_empty() {
            return Err("Whisper command must include a non-empty message".to_string());
        }
        return Ok(());
    }

    if clean.starts_with('/') {
        let (cmd_raw, rest_opt) = match clean.split_once(char::is_whitespace) {
            Some((c, r)) => (c, Some(r.trim())),
            None => (clean, None),
        };
        let cmd_lo = cmd_raw.to_ascii_lowercase();

        if matches!(
            cmd_lo.as_str(),
            "/remaining" | "/deaths" | "/played" | "/passives" | "/kills" | "/oos"
        ) {
            if let Some(rest) = rest_opt {
                if !rest.is_empty() {
                    return Err(format!(
                        "Utility command '{cmd_lo}' does not accept extra arguments"
                    ));
                }
            }
            return Ok(());
        }

        if cmd_lo == "/hideout" {
            if let Some(arg) = rest_opt.filter(|s| !s.is_empty()) {
                if arg.contains('/') || arg.split_whitespace().count() > 1 {
                    return Err(
                        "Command '/hideout' accepts at most a single target player name"
                            .to_string(),
                    );
                }
            }
            return Ok(());
        }

        if matches!(cmd_lo.as_str(), "/afk" | "/dnd") {
            return Ok(());
        }

        if matches!(cmd_lo.as_str(), "/kick" | "/invite" | "/tradewith") {
            let arg = rest_opt.unwrap_or("");
            if arg.is_empty() {
                return Err(format!("Command '{cmd_lo}' requires a single target player name"));
            }
            if arg.contains('/') || arg.split_whitespace().count() > 1 {
                return Err(format!(
                    "Command '{cmd_lo}' expects a single target player name"
                ));
            }
            return Ok(());
        }

        return Err(format!(
            "Command '{cmd_raw}' is not in the PoE 2 chat allowlist"
        ));
    }

    Err("Chat command must start with an allowlisted '/' command or '@<player> <message>'"
        .to_string())
}

/// Validates a `ChatMacroSlot`.
///
/// Returns:
/// - `Ok((win32_mods, win32_vk))` when `slot.enabled` and `slot.hotkey` is non-empty.
/// - `Ok((0, 0))` when disabled (still validating any non-empty hotkey/template against ToS rules!)
///   or when enabled without a bound hotkey (manual UI-click macro).
/// - `Err(reason)` if hotkey, template, or ToS allowlist checks fail.
pub fn validate_macro_slot(slot: &ChatMacroSlot) -> Result<(u32, u32), String> {
    if slot.id.trim().is_empty() {
        return Err("Macro slot id cannot be empty".to_string());
    }
    if contains_forbidden_control_chars(&slot.id) || contains_forbidden_control_chars(&slot.label) {
        return Err("Macro id/label contains invalid control characters".to_string());
    }

    let hotkey_trimmed = slot.hotkey.trim();
    let template_trimmed = slot.template.trim();

    if !slot.enabled {
        // Still validate non-empty values so forbidden keys/commands can never be saved in config
        if !hotkey_trimmed.is_empty() {
            let _ = parse_and_validate_hotkey(hotkey_trimmed)?;
        }
        if !template_trimmed.is_empty() {
            validate_macro_template(&slot.template)?;
        }
        return Ok((0, 0));
    }

    // Enabled slot MUST have a valid allowlisted template
    validate_macro_template(&slot.template)?;

    if hotkey_trimmed.is_empty() {
        return Ok((0, 0));
    }

    parse_and_validate_hotkey(hotkey_trimmed)
}

/// Validates an entire slice of up to `MAX_CHAT_MACROS` slots and checks for duplicate hotkeys
/// across enabled slots. Returns `(slot_index, win32_mods, win32_vk)` for each active keybinding.
pub fn validate_macro_list(slots: &[ChatMacroSlot]) -> Result<Vec<(usize, u32, u32)>, String> {
    if slots.len() > MAX_CHAT_MACROS {
        return Err(format!(
            "Too many chat macros ({}; maximum is {MAX_CHAT_MACROS})",
            slots.len()
        ));
    }

    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut seen_keys: HashMap<(u32, u32), String> = HashMap::new();
    let mut bindings: Vec<(usize, u32, u32)> = Vec::new();

    for (idx, slot) in slots.iter().enumerate() {
        let id_key = slot.id.trim().to_ascii_lowercase();
        if !seen_ids.insert(id_key) {
            return Err(format!("Duplicate macro slot id '{}'", slot.id));
        }

        let (mods, vk) = validate_macro_slot(slot)?;
        if slot.enabled && vk != 0 {
            if let Some(prev_label) = seen_keys.insert((mods, vk), slot.label.clone()) {
                return Err(format!(
                    "Duplicate hotkey '{}' shared between '{}' and '{}'",
                    slot.hotkey.trim(),
                    prev_label,
                    slot.label
                ));
            }
            bindings.push((idx, mods, vk));
        }
    }

    Ok(bindings)
}

/// Converts validated enabled macro slots into `win32_bridge::DynamicMacroBinding` entries
/// ready for live `RegisterHotKey` syncing. Invalid slots are safely skipped.
pub fn compile_dynamic_bindings(
    slots: &[ChatMacroSlot],
) -> Vec<crate::win32_bridge::DynamicMacroBinding> {
    let mut seen_keys: HashSet<(u32, u32)> = HashSet::new();
    let mut out = Vec::new();
    for (idx, slot) in slots.iter().take(MAX_CHAT_MACROS).enumerate() {
        if !slot.enabled {
            continue;
        }
        if let Ok((mods, vk)) = validate_macro_slot(slot) {
            if vk != 0 && seen_keys.insert((mods, vk)) {
                out.push(crate::win32_bridge::DynamicMacroBinding {
                    slot_index: idx,
                    mods,
                    vk,
                });
            }
        }
    }
    out
}

fn sanitize_single_token_arg(raw: &str, field_label: &str) -> Result<String, String> {
    let clean = raw.trim().trim_start_matches('@');
    if clean.is_empty() {
        return Err(format!("{field_label} is empty"));
    }
    if contains_forbidden_control_chars(clean)
        || clean.contains(';')
        || clean.contains('/')
        || clean.chars().any(char::is_whitespace)
    {
        return Err(format!("{field_label} contains unsafe characters"));
    }
    Ok(clean.to_string())
}

/// Expands `{char}`, `{last_whisper}`, and `{zone}` placeholders case-insensitively and safely,
/// then re-validates the final expanded command against `validate_concrete_chat_command`.
pub fn resolve_macro_template(
    template: &str,
    char_name: &str,
    last_whisper: &str,
    zone: &str,
) -> Result<String, String> {
    validate_macro_template(template)?;
    let mut expanded = template.trim().to_string();

    if RE_PLACEHOLDER_CHAR.is_match(&expanded) {
        let trimmed = char_name.trim();
        if trimmed.is_empty() {
            return Err("Character name not detected yet (zone once in PoE 2)".to_string());
        }
        let safe_char = sanitize_single_token_arg(trimmed, "Character name")?;
        expanded = RE_PLACEHOLDER_CHAR
            .replace_all(&expanded, NoExpand(&safe_char))
            .into_owned();
    }

    if RE_PLACEHOLDER_LAST_WHISPER.is_match(&expanded) {
        let trimmed = last_whisper.trim().trim_start_matches('@');
        if trimmed.is_empty() {
            return Err("No recent whisper sender to reply to".to_string());
        }
        let safe_whisper = sanitize_single_token_arg(trimmed, "Last whisper sender")?;
        expanded = RE_PLACEHOLDER_LAST_WHISPER
            .replace_all(&expanded, NoExpand(&safe_whisper))
            .into_owned();
    }

    if RE_PLACEHOLDER_ZONE.is_match(&expanded) {
        let safe_zone: String = zone
            .trim()
            .chars()
            .filter(|&c| !c.is_control() && !matches!(c, '\u{2028}' | '\u{2029}' | ';' | '/'))
            .collect();
        let replacement = if safe_zone.trim().is_empty() {
            "current zone"
        } else {
            safe_zone.trim()
        };
        expanded = RE_PLACEHOLDER_ZONE
            .replace_all(&expanded, NoExpand(replacement))
            .into_owned();
    }

    // Re-validate final expanded command against full concrete allowlist + safety rules
    validate_concrete_chat_command(&expanded)?;

    Ok(expanded)
}

/// Enforces per-macro cooldown (`>= 600ms` default) to prevent accidental spam/double-fires.
#[derive(Debug, Clone)]
pub struct MacroCooldownTracker {
    cooldown: Duration,
    last_fired: HashMap<String, Instant>,
}

impl Default for MacroCooldownTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl MacroCooldownTracker {
    pub fn new() -> Self {
        Self::with_cooldown_ms(MACRO_COOLDOWN_MS)
    }

    pub fn with_cooldown_ms(cooldown_ms: u64) -> Self {
        Self {
            cooldown: Duration::from_millis(cooldown_ms.max(MACRO_COOLDOWN_MS)),
            last_fired: HashMap::new(),
        }
    }

    /// Returns `true` if `macro_key` is ready to fire at `now`.
    pub fn can_fire_at(&self, macro_key: &str, now: Instant) -> bool {
        match self.last_fired.get(macro_key) {
            Some(&prev) => now.saturating_duration_since(prev) >= self.cooldown,
            None => true,
        }
    }

    pub fn can_fire(&self, macro_key: &str) -> bool {
        self.can_fire_at(macro_key, Instant::now())
    }

    /// Checks cooldown for `macro_key` at `now`.
    /// Returns `Ok(())` and records the fire timestamp if allowed, or `Err(remaining_ms)` if throttled.
    pub fn check_and_record_at(&mut self, macro_key: &str, now: Instant) -> Result<(), u64> {
        if let Some(&prev) = self.last_fired.get(macro_key) {
            let elapsed = now.saturating_duration_since(prev);
            if elapsed < self.cooldown {
                let rem = self.cooldown.saturating_sub(elapsed).as_millis() as u64;
                return Err(rem.max(1));
            }
        }
        self.last_fired.insert(macro_key.to_string(), now);
        Ok(())
    }

    pub fn check_and_record(&mut self, macro_key: &str) -> Result<(), u64> {
        self.check_and_record_at(macro_key, Instant::now())
    }

    pub fn reset(&mut self) {
        self.last_fired.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_slot(id: &str, hotkey: &str, template: &str, enabled: bool) -> ChatMacroSlot {
        ChatMacroSlot {
            id: id.to_string(),
            label: id.to_string(),
            hotkey: hotkey.to_string(),
            template: template.to_string(),
            enabled,
            builtin: false,
        }
    }

    #[test]
    fn default_macros_are_valid_and_only_hideout_enabled() {
        let defaults = default_chat_macros();
        assert_eq!(defaults.len(), MAX_CHAT_MACROS);

        let bindings = validate_macro_list(&defaults).expect("defaults must validate");
        assert_eq!(bindings.len(), 1, "Only F5 /hideout should be enabled by default");
        assert_eq!(bindings[0], (0, MOD_NOREPEAT, VK_F5));

        for (i, slot) in defaults.iter().enumerate() {
            let res = validate_macro_slot(slot).expect("every default slot must validate");
            if i == 0 {
                assert!(slot.enabled);
                assert_eq!(res, (MOD_NOREPEAT, VK_F5));
            } else {
                assert!(!slot.enabled);
                assert_eq!(res, (0, 0));
            }
        }

        // Enabling all built-in slots must also validate cleanly with zero hotkey collisions
        let mut all_builtin_on = defaults.clone();
        for s in all_builtin_on.iter_mut().filter(|s| s.builtin) {
            s.enabled = true;
        }
        let all_bindings =
            validate_macro_list(&all_builtin_on).expect("all builtin defaults must validate ON");
        assert_eq!(all_bindings.len(), 6);
    }

    #[test]
    fn reserved_key_blocklist_rejects_dangerous_keys() {
        let blocked = [
            "F1",
            "f1",
            "F6",
            "F7",
            "F9",
            "F10",
            "F11",
            "Ctrl+D",
            "ctrl+d",
            "Ctrl+C",
            "Ctrl+V",
            "Ctrl+X",
            "Ctrl+A",
            "Ctrl+Alt+C",
            "Alt+F4",
            "alt+f4",
            "Alt+F1",
            "Shift+F1",
            "Esc",
            "Escape",
            "Tab",
            "Enter",
            "Return",
            "Space",
            "A",
            "q",
            "Z",
            "0",
            "1",
            "5",
            "9",
            "Win+F2",
            "Ctrl+Shift+F2",
            "Alt+Shift+1",
            "Alt+",
            "+F2",
            "Alt+Alt+1",
        ];

        for key in blocked {
            let slot = make_slot("t", key, "/remaining", true);
            assert!(
                validate_macro_slot(&slot).is_err(),
                "Reserved/invalid hotkey '{key}' MUST be rejected"
            );
            // Must also be rejected even when disabled so invalid config cannot be persisted
            let disabled = make_slot("t", key, "/remaining", false);
            assert!(
                validate_macro_slot(&disabled).is_err(),
                "Reserved hotkey '{key}' MUST be rejected even when disabled"
            );
        }
    }

    #[test]
    fn allowed_hotkeys_parse_to_exact_win32_mods_and_vk() {
        let cases: &[(&str, u32, u32)] = &[
            ("F2", MOD_NOREPEAT, VK_F2),
            ("f3", MOD_NOREPEAT, VK_F3),
            ("F4", MOD_NOREPEAT, VK_F4),
            ("F5", MOD_NOREPEAT, VK_F5),
            ("F8", MOD_NOREPEAT, VK_F8),
            ("F12", MOD_NOREPEAT, VK_F12),
            ("Alt+1", MOD_ALT | MOD_NOREPEAT, b'1' as u32),
            ("alt + 9", MOD_ALT | MOD_NOREPEAT, b'9' as u32),
            ("Alt+A", MOD_ALT | MOD_NOREPEAT, b'A' as u32),
            ("Alt+F2", MOD_ALT | MOD_NOREPEAT, VK_F2),
            ("Alt+F12", MOD_ALT | MOD_NOREPEAT, VK_F12),
            (
                "Ctrl+Alt+1",
                MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                b'1' as u32,
            ),
            (
                "ctrl+alt+h",
                MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                b'H' as u32,
            ),
            (
                "Ctrl+Alt+F8",
                MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                VK_F8,
            ),
            ("Shift+F2", MOD_SHIFT | MOD_NOREPEAT, VK_F2),
            ("Shift+F12", MOD_SHIFT | MOD_NOREPEAT, VK_F12),
        ];

        for &(hk, exp_mods, exp_vk) in cases {
            let slot = make_slot("ok", hk, "/remaining", true);
            assert_eq!(
                validate_macro_slot(&slot).unwrap_or_else(|e| panic!("'{hk}' failed: {e}")),
                (exp_mods, exp_vk),
                "Mismatch for hotkey '{hk}'"
            );
        }
    }

    #[test]
    fn strict_command_allowlist_and_injection_rejection() {
        let valid = [
            "/hideout",
            "/hideout ExileBuddy",
            "/remaining",
            "/deaths",
            "/played",
            "/passives",
            "/kills",
            "/oos",
            "/afk",
            "/afk brb grabbing water",
            "/dnd",
            "/dnd In boss fight — will reply after!",
            "/kick {char}",
            "/invite {last_whisper}",
            "/tradewith {last_whisper}",
            "@{last_whisper} One sec, finishing map/boss — will invite right away!",
            "@{last_whisper} Thanks, GL!",
            "@{last_whisper} Sold, sorry!",
        ];
        for tpl in valid {
            assert!(
                validate_macro_template(tpl).is_ok(),
                "Allowlisted template '{tpl}' should be accepted"
            );
        }

        let too_long = format!("@{{last_whisper}} {}", "a".repeat(MAX_MACRO_LEN));
        let invalid = [
            "",
            "   ",
            "hello world",
            "/exit",
            "/global 1 spam",
            "/trade 1 selling",
            "/kick",
            "/kick   ",
            "/invite",
            "/tradewith",
            "/remaining extra_arg",
            "/deaths 123",
            "@{last_whisper}",
            "@{last_whisper}    ",
            "@SomeOtherPlayer hi",
            "/hideout; /deaths",
            "@{last_whisper} ty; /kick me",
            "/hideout /deaths",
            "/afk brb /hideout",
            "@{last_whisper} hi /hideout",
            "/hideout\n/deaths",
            "/hideout\r\n/deaths",
            "/hideout\0",
            "@{last_whisper} tab\tbad",
            "@{last_whisper} bell\x07bad",
            too_long.as_str(),
        ];
        for tpl in invalid {
            assert!(
                validate_macro_template(tpl).is_err(),
                "Disallowed/malicious template '{tpl:?}' MUST be rejected"
            );
        }
    }

    #[test]
    fn resolve_macro_template_expands_safely_and_aborts_on_missing_placeholders() {
        // {char} expansion + empty abort
        assert_eq!(
            resolve_macro_template("/kick {char}", "Cnvert", "", "").unwrap(),
            "/kick Cnvert"
        );
        let err_char = resolve_macro_template("/kick {char}", "   ", "Buyer", "Hideout")
            .expect_err("empty char must abort");
        assert!(err_char.contains("Character name not detected"));

        // {last_whisper} expansion + empty abort
        assert_eq!(
            resolve_macro_template("@{last_whisper} Thanks, GL!", "Cnvert", "@BuyerOne", "Map")
                .unwrap(),
            "@BuyerOne Thanks, GL!"
        );
        let err_wh = resolve_macro_template("@{last_whisper} Thanks, GL!", "Cnvert", "", "Map")
            .expect_err("empty last_whisper must abort");
        assert!(err_wh.contains("No recent whisper sender"));

        // {zone} expansion
        assert_eq!(
            resolve_macro_template("@{last_whisper} In {zone}, 1m!", "Cnvert", "Buyer", "Savinia")
                .unwrap(),
            "@Buyer In Savinia, 1m!"
        );

        // Injection via placeholder values must be blocked or neutralized
        assert!(resolve_macro_template("/kick {char}", "Bad\n/hideout", "", "").is_err());
        assert!(resolve_macro_template("@{last_whisper} hi", "", "Bad;Name", "").is_err());

        // Post-expansion length overflow (> 180 chars) must abort
        let long_msg = format!("@{{last_whisper}} {}", "x".repeat(160));
        assert!(validate_macro_template(&long_msg).is_ok());
        assert!(resolve_macro_template(&long_msg, "", "VeryLongPlayerNameExile", "").is_err());

        // Case-insensitive placeholder expansion ({LAST_WHISPER}, {CHAR}, {ZONE})
        assert_eq!(
            resolve_macro_template("@{LAST_WHISPER} In {ZONE}, 1m!", "Cnvert", "BuyerOne", "Crypt")
                .unwrap(),
            "@BuyerOne In Crypt, 1m!"
        );
        assert_eq!(
            resolve_macro_template("/kick {CHAR}", "Cnvert", "", "").unwrap(),
            "/kick Cnvert"
        );
    }

    #[test]
    fn hardened_control_chars_hideout_zone_and_concrete_chat_validation() {
        // C1 control chars and Unicode line/paragraph separators rejected
        assert!(validate_macro_template("@{last_whisper} bad\u{0085}nel").is_err());
        assert!(validate_macro_template("@{last_whisper} bad\u{2028}ls").is_err());
        assert!(validate_macro_template("@{last_whisper} bad\u{2029}ps").is_err());

        // Multi-word /hideout args and {zone} targets rejected
        assert!(validate_macro_template("/hideout foo bar").is_err());
        assert!(validate_macro_template("/hideout {zone}").is_err());
        assert!(validate_macro_template("/invite {zone}").is_err());
        assert!(validate_macro_template("/kick {ZONE}").is_err());
        assert!(validate_macro_template("/tradewith {Zone}").is_err());

        // Concrete commands allowed for /api/send-chat (whisper.html & utility commands)
        let concrete_ok = [
            "/hideout",
            "/hideout ExileBuddy",
            "/remaining",
            "/deaths",
            "/played",
            "/passives",
            "/kills",
            "/oos",
            "/afk brb",
            "/dnd mapping",
            "/kick Cnvert",
            "/invite BuyerOne",
            "/tradewith BuyerOne",
            "@BuyerOne One sec, finishing map/boss — will invite right away!",
            "@BuyerOne Thanks, GL!",
        ];
        for cmd in concrete_ok {
            assert!(
                validate_concrete_chat_command(cmd).is_ok(),
                "Concrete chat command '{cmd}' should be allowed"
            );
        }

        // Disallowed concrete commands rejected
        let long_concrete = format!("@BuyerOne {}", "a".repeat(MAX_MACRO_LEN));
        let concrete_bad = [
            "",
            "hello world",
            "/global 1 spam",
            "/trade 1 selling",
            "/exit",
            "/hideout foo bar",
            "/remaining extra",
            "/invite",
            "/invite Player One",
            "/tradewith a/b",
            "@BuyerOne",
            "@BuyerOne   ",
            "@ hi",
            "@Buyer;Name hi",
            "@BuyerOne hi; /kick me",
            "@BuyerOne hi /hideout",
            "@BuyerOne line1\nline2",
            "@BuyerOne line1\u{2028}line2",
            long_concrete.as_str(),
        ];
        for cmd in concrete_bad {
            assert!(
                validate_concrete_chat_command(cmd).is_err(),
                "Disallowed concrete chat command '{cmd:?}' MUST be rejected"
            );
        }
    }

    #[test]
    fn duplicate_hotkeys_and_max_slots_are_rejected() {
        let dupes = vec![
            make_slot("a", "F2", "/remaining", true),
            make_slot("b", "f2", "/deaths", true),
        ];
        assert!(validate_macro_list(&dupes).is_err());

        let too_many: Vec<ChatMacroSlot> = (0..=MAX_CHAT_MACROS)
            .map(|i| make_slot(&format!("m{i}"), "", "", false))
            .collect();
        assert!(validate_macro_list(&too_many).is_err());
    }

    #[test]
    fn cooldown_tracker_enforces_600ms_boundary() {
        let mut tracker = MacroCooldownTracker::new();
        let t0 = Instant::now();

        assert!(tracker.can_fire_at("hideout", t0));
        assert_eq!(tracker.check_and_record_at("hideout", t0), Ok(()));

        // 599ms later -> still throttled by 1ms
        let t_599 = t0 + Duration::from_millis(599);
        assert!(!tracker.can_fire_at("hideout", t_599));
        assert_eq!(tracker.check_and_record_at("hideout", t_599), Err(1));

        // Independent macro key is NOT blocked
        assert_eq!(tracker.check_and_record_at("remaining", t_599), Ok(()));

        // Exactly 600ms later -> allowed again
        let t_600 = t0 + Duration::from_millis(600);
        assert!(tracker.can_fire_at("hideout", t_600));
        assert_eq!(tracker.check_and_record_at("hideout", t_600), Ok(()));
    }
}
