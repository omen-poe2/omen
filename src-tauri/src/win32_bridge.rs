use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};

static CHAT_CLIP_IN_FLIGHT_COUNT: AtomicUsize = AtomicUsize::new(0);
static CHAT_CLIP_SUPPRESS_UNTIL_MS: AtomicU64 = AtomicU64::new(0);
static CHAT_CLIP_LAST_SEQ: AtomicU32 = AtomicU32::new(0);

fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Returns `true` while `send_poe2_chat_command` is swapping/restoring the clipboard
/// (plus a brief post-restore settling window) so background `poll_clipboard` never
/// contends for `OpenClipboard` or re-triggers PoB2 clipboard import banners.
pub fn is_chat_clipboard_suppressed() -> bool {
    if CHAT_CLIP_IN_FLIGHT_COUNT.load(Ordering::SeqCst) > 0 {
        return true;
    }
    let until = CHAT_CLIP_SUPPRESS_UNTIL_MS.load(Ordering::SeqCst);
    until != 0 && now_unix_ms() < until
}

/// Returns the Win32 clipboard sequence number captured right after `send_poe2_chat_command`
/// restored the user's previous clipboard contents.
pub fn chat_clipboard_last_seq() -> u32 {
    CHAT_CLIP_LAST_SEQ.load(Ordering::SeqCst)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    Hideout,
    ToggleScanMode,
    MarkZoneDone,
    CycleHudMode,
    CycleRegex,
    ToggleMoveMode,
    PricePopup,
    ChatMacro(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DynamicMacroBinding {
    pub slot_index: usize,
    pub mods: u32,
    pub vk: u32,
}

/// Shared live-reloadable PoE 2 foreground-only macro hotkey table: `(generation, bindings)`.
pub type DynamicMacroRegistry = Arc<(AtomicU64, RwLock<Vec<DynamicMacroBinding>>)>;

pub fn new_dynamic_macro_registry() -> DynamicMacroRegistry {
    Arc::new((AtomicU64::new(0), RwLock::new(Vec::new())))
}

/// Replaces active dynamic macro bindings and bumps the generation counter so the Win32
/// 220ms `WM_TIMER` loop re-registers hotkeys live without restarting.
pub fn update_dynamic_macros(
    registry: &DynamicMacroRegistry,
    bindings: Vec<DynamicMacroBinding>,
) -> u64 {
    if let Ok(mut guard) = registry.1.write() {
        *guard = bindings;
    }
    registry.0.fetch_add(1, Ordering::SeqCst) + 1
}

#[cfg(windows)]
mod imp {
    use super::{
        new_dynamic_macro_registry, now_unix_ms, DynamicMacroBinding, DynamicMacroRegistry,
        HotkeyAction, CHAT_CLIP_IN_FLIGHT_COUNT, CHAT_CLIP_LAST_SEQ, CHAT_CLIP_SUPPRESS_UNTIL_MS,
    };
    use std::collections::HashSet;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use std::ptr::{null, null_mut};
    use std::sync::atomic::Ordering;
    use windows_sys::Win32::Foundation::{
        GetLastError, GlobalFree, ERROR_ALREADY_EXISTS, HWND, POINT, RECT,
    };
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
        IsClipboardFormatAvailable, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, SendInput, UnregisterHotKey, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
        KEYEVENTF_KEYUP, MOD_CONTROL, MOD_NOREPEAT, VK_CONTROL, VK_F10, VK_F11, VK_F6, VK_F7,
        VK_F9, VK_MENU, VK_RETURN,
    };
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetCursorPos, GetForegroundWindow, GetMessageW, GetWindowLongW,
        GetWindowTextW, IsIconic, KillTimer, SetForegroundWindow, SetTimer, SetWindowLongW,
        SetWindowPos, ShowWindow, SystemParametersInfoW, GWL_EXSTYLE, MSG, SPI_GETWORKAREA,
        SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_SHOWNORMAL,
        WM_HOTKEY, WM_TIMER, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    };

    const CF_UNICODETEXT: u32 = 13;
    const VK_C: u16 = 0x43;
    const VK_D: u16 = 0x44;
    const VK_V: u16 = 0x56;

    fn to_wide_null(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn acquire_single_instance_mutex() -> bool {
        unsafe {
            let name = to_wide_null("Global\\ARC_Overdrive_Native_Rust_v4");
            let handle = CreateMutexW(null(), 1, name.as_ptr());
            if handle.is_null() {
                return true;
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                for candidate in [
                    "Omen — Path of Exile 2 Companion",
                    "Omen — PoE 2 Companion",
                    "ARC Overdrive — PoE 2 Companion",
                ] {
                    let title = to_wide_null(candidate);
                    let existing = FindWindowW(null(), title.as_ptr());
                    if !existing.is_null() {
                        ShowWindow(existing, 5);
                        ShowWindow(existing, 9);
                        SetForegroundWindow(existing);
                        break;
                    }
                }
                return false;
            }
            true
        }
    }

    pub fn focus_main_window() -> bool {
        #[cfg(test)]
        {
            return false;
        }
        #[cfg(not(test))]
        unsafe {
            for candidate in [
                "Omen — Path of Exile 2 Companion",
                "Omen — PoE 2 Companion",
                "ARC Overdrive — PoE 2 Companion",
            ] {
                let title = to_wide_null(candidate);
                let existing = FindWindowW(null(), title.as_ptr());
                if !existing.is_null() {
                    ShowWindow(existing, 5);
                    ShowWindow(existing, 9);
                    SetForegroundWindow(existing);
                    return true;
                }
            }
            false
        }
    }

    pub fn clipboard_sequence_number() -> u32 {
        unsafe { GetClipboardSequenceNumber() }
    }

    pub fn try_get_clipboard_text() -> Option<String> {
        unsafe {
            if IsClipboardFormatAvailable(CF_UNICODETEXT) == 0 {
                return None;
            }
            if OpenClipboard(null_mut()) == 0 {
                return None;
            }
            let result = (|| {
                let h = GetClipboardData(CF_UNICODETEXT);
                if h.is_null() {
                    return None;
                }
                let ptr = GlobalLock(h) as *const u16;
                if ptr.is_null() {
                    return None;
                }
                let mut len = 0usize;
                while len < 262_144 && *ptr.add(len) != 0 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(ptr, len);
                let txt = String::from_utf16_lossy(slice);
                GlobalUnlock(h);
                Some(txt)
            })();
            CloseClipboard();
            result
        }
    }

    pub fn set_clipboard_text(text: &str) -> bool {
        let wide = to_wide_null(text);
        let byte_len = wide.len() * std::mem::size_of::<u16>();
        unsafe {
            let mut opened = false;
            for attempt in 0..3 {
                if OpenClipboard(null_mut()) != 0 {
                    opened = true;
                    break;
                }
                if attempt < 2 {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            }
            if !opened {
                return false;
            }
            EmptyClipboard();
            let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
            if hmem.is_null() {
                CloseClipboard();
                return false;
            }
            let ptr = GlobalLock(hmem) as *mut u16;
            if ptr.is_null() {
                GlobalFree(hmem);
                CloseClipboard();
                return false;
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
            GlobalUnlock(hmem);
            let ok = !SetClipboardData(CF_UNICODETEXT, hmem).is_null();
            if !ok {
                GlobalFree(hmem);
            }
            CloseClipboard();
            ok
        }
    }

    pub fn get_foreground_window_title() -> String {
        unsafe {
            let hwnd: HWND = GetForegroundWindow();
            if hwnd.is_null() {
                return String::new();
            }
            let mut buf = [0u16; 256];
            let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if n <= 0 {
                return String::new();
            }
            String::from_utf16_lossy(&buf[..n as usize])
        }
    }

    unsafe fn find_poe2_window() -> HWND {
        let poe_class = to_wide_null("POEWindowClass");
        let poe_title = to_wide_null("Path of Exile 2");
        let hwnd = FindWindowW(poe_class.as_ptr(), poe_title.as_ptr());
        if !hwnd.is_null() {
            return hwnd;
        }
        FindWindowW(null(), poe_title.as_ptr())
    }

    pub fn is_poe2_focused() -> bool {
        unsafe {
            let fg: HWND = GetForegroundWindow();
            if fg.is_null() {
                return false;
            }
            let poe_hwnd = find_poe2_window();
            !poe_hwnd.is_null()
                && fg == poe_hwnd
                && get_foreground_window_title().trim() == "Path of Exile 2"
        }
    }

    pub fn get_cursor_pos() -> (i32, i32) {
        unsafe {
            let mut pt = POINT { x: 960, y: 540 };
            GetCursorPos(&mut pt);
            (pt.x, pt.y)
        }
    }

    pub fn get_primary_work_area() -> (i32, i32, i32, i32) {
        unsafe {
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1040,
            };
            SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut rect as *mut _ as *mut _, 0);
            (rect.left, rect.top, rect.right, rect.bottom)
        }
    }

    fn key_input(vk: u16, up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn send_inputs(inputs: &[INPUT]) {
        unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            );
        }
    }

    /// Triggered ONLY by manual Ctrl+D while PoE 2 is focused:
    /// Performs read-only Ctrl+Alt+C item text copy (0 server actions, identical to Exiled Exchange 2).
    pub fn send_ctrl_alt_c() {
        std::thread::sleep(std::time::Duration::from_millis(35));
        let seq = [
            key_input(VK_D, true),
            key_input(VK_CONTROL, false),
            key_input(VK_MENU, false),
            key_input(VK_C, false),
            key_input(VK_C, true),
            key_input(VK_MENU, true),
            key_input(VK_CONTROL, true),
        ];
        send_inputs(&seq);
    }

    struct ChatClipSuppressGuard;

    impl ChatClipSuppressGuard {
        fn enter() -> Self {
            CHAT_CLIP_IN_FLIGHT_COUNT.fetch_add(1, Ordering::SeqCst);
            Self
        }
    }

    impl Drop for ChatClipSuppressGuard {
        fn drop(&mut self) {
            CHAT_CLIP_LAST_SEQ.store(clipboard_sequence_number(), Ordering::SeqCst);
            CHAT_CLIP_SUPPRESS_UNTIL_MS.store(now_unix_ms().saturating_add(450), Ordering::SeqCst);
            CHAT_CLIP_IN_FLIGHT_COUNT.fetch_sub(1, Ordering::SeqCst);
        }
    }

    /// 100% GGG ToS-compliant single-action chat macro (1 manual click/key = 1 single chat command).
    /// Used ONLY for enabled chat macros or clicking [Invite] / [Trade] / [TY] on the Trade Whisper Bar.
    pub fn send_poe2_chat_command(cmd: &str) -> bool {
        let clean = cmd.trim();
        if clean.is_empty()
            || clean.len() > 1024
            || clean.chars().count() > 180
            || clean.contains(';')
            || clean
                .chars()
                .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
        {
            return false;
        }
        unsafe {
            let poe_hwnd = find_poe2_window();
            if poe_hwnd.is_null() {
                return false;
            }
            // Never attempt to fire input into a minimized PoE 2 window
            if IsIconic(poe_hwnd) != 0 {
                return false;
            }
            if !is_poe2_focused() {
                SetForegroundWindow(poe_hwnd);
                std::thread::sleep(std::time::Duration::from_millis(70));
                if !is_poe2_focused() {
                    return false;
                }
            }
        }
        let _clip_guard = ChatClipSuppressGuard::enter();
        let prev_clip = try_get_clipboard_text();
        if !set_clipboard_text(clean) {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
        if !is_poe2_focused() {
            if let Some(prev) = prev_clip {
                let _ = set_clipboard_text(&prev);
            }
            return false;
        }
        send_inputs(&[key_input(VK_RETURN, false), key_input(VK_RETURN, true)]);
        std::thread::sleep(std::time::Duration::from_millis(35));
        send_inputs(&[
            key_input(VK_CONTROL, false),
            key_input(VK_V, false),
            key_input(VK_V, true),
            key_input(VK_CONTROL, true),
        ]);
        std::thread::sleep(std::time::Duration::from_millis(30));
        send_inputs(&[key_input(VK_RETURN, false), key_input(VK_RETURN, true)]);
        std::thread::sleep(std::time::Duration::from_millis(60));
        if let Some(prev) = prev_clip {
            let _ = set_clipboard_text(&prev);
        }
        true
    }

    pub fn open_external_url(url: &str) -> bool {
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return false;
        }
        unsafe {
            let verb = to_wide_null("open");
            let target = to_wide_null(url);
            let res = ShellExecuteW(
                null_mut(),
                verb.as_ptr(),
                target.as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            );
            (res as isize) > 32
        }
    }

    pub fn open_folder_in_explorer(path: &Path) -> bool {
        let s = path.to_string_lossy();
        unsafe {
            let verb = to_wide_null("open");
            let target = to_wide_null(&s);
            let res = ShellExecuteW(
                null_mut(),
                verb.as_ptr(),
                target.as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            );
            (res as isize) > 32
        }
    }

    pub fn pick_file_dialog(title: &str, filter_label: &str, filter_pattern: &str) -> Option<PathBuf> {
        let mut file_buf = vec![0u16; 4096];
        let title_w = to_wide_null(title);
        let mut filter_w: Vec<u16> = Vec::new();
        filter_w.extend(OsStr::new(filter_label).encode_wide());
        filter_w.push(0);
        filter_w.extend(OsStr::new(filter_pattern).encode_wide());
        filter_w.push(0);
        filter_w.extend(OsStr::new("All Files (*.*)").encode_wide());
        filter_w.push(0);
        filter_w.extend(OsStr::new("*.*").encode_wide());
        filter_w.push(0);
        filter_w.push(0);

        unsafe {
            let mut ofn: OPENFILENAMEW = std::mem::zeroed();
            ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
            ofn.lpstrFilter = filter_w.as_ptr();
            ofn.lpstrFile = file_buf.as_mut_ptr();
            ofn.nMaxFile = file_buf.len() as u32;
            ofn.lpstrTitle = title_w.as_ptr();
            ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;

            if GetOpenFileNameW(&mut ofn) != 0 {
                let len = file_buf.iter().position(|&c| c == 0).unwrap_or(0);
                if len > 0 {
                    return Some(PathBuf::from(String::from_utf16_lossy(&file_buf[..len])));
                }
            }
            None
        }
    }

    pub fn apply_overlay_exstyle(hwnd_raw: isize, click_through: bool) {
        if hwnd_raw == 0 {
            return;
        }
        let hwnd = hwnd_raw as HWND;
        unsafe {
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            let new_ex = if click_through {
                ex | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE
            } else {
                (ex & !WS_EX_TRANSPARENT & !WS_EX_NOACTIVATE) | WS_EX_TOOLWINDOW
            };
            SetWindowLongW(hwnd, GWL_EXSTYLE, new_ex as i32);
            SetWindowPos(
                hwnd,
                null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }

    pub fn apply_floating_toolwindow(hwnd_raw: isize) {
        if hwnd_raw == 0 {
            return;
        }
        let hwnd = hwnd_raw as HWND;
        unsafe {
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            let new_ex = (ex & !WS_EX_TRANSPARENT) | WS_EX_TOOLWINDOW;
            SetWindowLongW(hwnd, GWL_EXSTYLE, new_ex as i32);
            SetWindowPos(
                hwnd,
                null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }

    const MACRO_HOTKEY_ID_BASE: i32 = 9100;
    const MAX_MACRO_SLOTS: usize = 8;

    unsafe fn unregister_dynamic_macros_and_legacy_f5() {
        let _ = UnregisterHotKey(null_mut(), 9005);
        for offset in 0..MAX_MACRO_SLOTS as i32 {
            let _ = UnregisterHotKey(null_mut(), MACRO_HOTKEY_ID_BASE + offset);
        }
    }

    unsafe fn apply_poe_focus_macro_bindings(macros: &DynamicMacroRegistry) {
        unregister_dynamic_macros_and_legacy_f5();

        let snapshot: Vec<DynamicMacroBinding> = macros
            .1
            .read()
            .map(|g| g.clone())
            .unwrap_or_default();

        let mut seen_combos: HashSet<(u32, u32)> = HashSet::new();

        for b in &snapshot {
            if b.slot_index >= MAX_MACRO_SLOTS || b.vk == 0 {
                continue;
            }
            let raw_mods = b.mods & !MOD_NOREPEAT;
            // Defense-in-depth: never let a dynamic macro collide with Ctrl+D or global companion keys
            if raw_mods == MOD_CONTROL && b.vk == VK_D as u32 {
                continue;
            }
            if raw_mods == 0
                && matches!(
                    b.vk,
                    x if x == VK_F6 as u32
                        || x == VK_F7 as u32
                        || x == VK_F9 as u32
                        || x == VK_F10 as u32
                        || x == VK_F11 as u32
                )
            {
                continue;
            }
            let effective_mods = b.mods | MOD_NOREPEAT;
            if !seen_combos.insert((effective_mods, b.vk)) {
                continue;
            }
            let _ = RegisterHotKey(
                null_mut(),
                MACRO_HOTKEY_ID_BASE + b.slot_index as i32,
                effective_mods,
                b.vk,
            );
        }
    }

    /// Registers F6/F7/F9/F10/F11 globally AND dynamically registers F5 (/hideout) + Ctrl+D (Price Popup)
    /// ONLY while Path of Exile 2 is the active foreground window (never hijacks browser F5/Ctrl+D!).
    #[allow(dead_code)]
    pub fn spawn_global_hotkeys<F>(callback: F)
    where
        F: Fn(HotkeyAction) + Send + 'static,
    {
        spawn_global_hotkeys_with_macros(new_dynamic_macro_registry(), callback);
    }

    /// Same as `spawn_global_hotkeys`, plus live-reloadable PoE 2 foreground-only chat macro bindings
    /// (`WM_HOTKEY` IDs `9100..9107`) synchronized on every 220ms `WM_TIMER` tick whenever `macro_gen` changes.
    pub fn spawn_global_hotkeys_with_macros<F>(macros: DynamicMacroRegistry, callback: F)
    where
        F: Fn(HotkeyAction) + Send + 'static,
    {
        std::thread::spawn(move || unsafe {
            let _ = RegisterHotKey(null_mut(), 9006, MOD_NOREPEAT, VK_F6 as u32);
            let _ = RegisterHotKey(null_mut(), 9007, MOD_NOREPEAT, VK_F7 as u32);
            let _ = RegisterHotKey(null_mut(), 9009, MOD_NOREPEAT, VK_F9 as u32);
            let _ = RegisterHotKey(null_mut(), 9010, MOD_NOREPEAT, VK_F10 as u32);
            let _ = RegisterHotKey(null_mut(), 9011, MOD_NOREPEAT, VK_F11 as u32);

            let timer_id = SetTimer(null_mut(), 0, 220, None);
            let mut poe_keys_bound = false;
            let mut last_applied_gen: u64 = u64::MAX;

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                if msg.message == WM_TIMER {
                    let focused = is_poe2_focused();
                    let cur_gen = macros.0.load(Ordering::Acquire);
                    if focused && !poe_keys_bound {
                        let _ = RegisterHotKey(
                            null_mut(),
                            9068,
                            MOD_CONTROL | MOD_NOREPEAT,
                            VK_D as u32,
                        );
                        apply_poe_focus_macro_bindings(&macros);
                        poe_keys_bound = true;
                        last_applied_gen = cur_gen;
                    } else if focused && poe_keys_bound && cur_gen != last_applied_gen {
                        apply_poe_focus_macro_bindings(&macros);
                        last_applied_gen = cur_gen;
                    } else if !focused && poe_keys_bound {
                        unregister_dynamic_macros_and_legacy_f5();
                        let _ = UnregisterHotKey(null_mut(), 9068);
                        poe_keys_bound = false;
                    }
                } else if msg.message == WM_HOTKEY {
                    let id = msg.wParam as i32;
                    match id {
                        9005 => {
                            if is_poe2_focused() {
                                callback(HotkeyAction::Hideout);
                            }
                        }
                        9006 => callback(HotkeyAction::ToggleScanMode),
                        9007 => callback(HotkeyAction::MarkZoneDone),
                        9009 => callback(HotkeyAction::CycleHudMode),
                        9010 => callback(HotkeyAction::CycleRegex),
                        9011 => callback(HotkeyAction::ToggleMoveMode),
                        9068 => {
                            if is_poe2_focused() {
                                callback(HotkeyAction::PricePopup);
                            }
                        }
                        n if (MACRO_HOTKEY_ID_BASE
                            ..(MACRO_HOTKEY_ID_BASE + MAX_MACRO_SLOTS as i32))
                            .contains(&n) =>
                        {
                            if is_poe2_focused() {
                                callback(HotkeyAction::ChatMacro(
                                    (n - MACRO_HOTKEY_ID_BASE) as usize,
                                ));
                            }
                        }
                        _ => {}
                    }
                }
            }

            if timer_id != 0 {
                let _ = KillTimer(null_mut(), timer_id);
            }
            unregister_dynamic_macros_and_legacy_f5();
            for id in [9006, 9007, 9009, 9010, 9011, 9068] {
                let _ = UnregisterHotKey(null_mut(), id);
            }
        });
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{DynamicMacroRegistry, HotkeyAction};
    use std::path::{Path, PathBuf};

    pub fn acquire_single_instance_mutex() -> bool { true }
    pub fn focus_main_window() -> bool { false }
    pub fn clipboard_sequence_number() -> u32 { 0 }
    pub fn try_get_clipboard_text() -> Option<String> { None }
    pub fn set_clipboard_text(_text: &str) -> bool { false }
    pub fn get_foreground_window_title() -> String { String::new() }
    pub fn is_poe2_focused() -> bool { false }
    pub fn get_cursor_pos() -> (i32, i32) { (960, 540) }
    pub fn get_primary_work_area() -> (i32, i32, i32, i32) { (0, 0, 1920, 1040) }
    pub fn send_ctrl_alt_c() {}
    pub fn send_poe2_chat_command(_cmd: &str) -> bool { false }
    pub fn open_external_url(_url: &str) -> bool { false }
    pub fn open_folder_in_explorer(_path: &Path) -> bool { false }
    pub fn pick_file_dialog(_t: &str, _l: &str, _p: &str) -> Option<PathBuf> { None }
    pub fn apply_overlay_exstyle(_hwnd_raw: isize, _click_through: bool) {}
    pub fn apply_floating_toolwindow(_hwnd_raw: isize) {}
    pub fn spawn_global_hotkeys<F>(_callback: F) where F: Fn(HotkeyAction) + Send + 'static {}
    pub fn spawn_global_hotkeys_with_macros<F>(_macros: DynamicMacroRegistry, _callback: F)
    where
        F: Fn(HotkeyAction) + Send + 'static,
    {
    }
}

pub use imp::*;
