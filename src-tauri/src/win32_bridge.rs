#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    ToggleScanMode,
    MarkZoneDone,
    CycleHudMode,
    CycleRegex,
    ToggleMoveMode,
}

#[cfg(windows)]
mod imp {
    use super::HotkeyAction;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND, RECT};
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
        RegisterHotKey, UnregisterHotKey, VK_F10, VK_F11, VK_F6, VK_F7, VK_F9,
    };
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetMessageW, GetWindowLongW, GetWindowTextW, SetWindowLongW,
        SetWindowPos, SystemParametersInfoW, GWL_EXSTYLE, MSG, SPI_GETWORKAREA, SWP_FRAMECHANGED,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_SHOWNORMAL, WM_HOTKEY,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    };

    const CF_UNICODETEXT: u32 = 13;

    fn to_wide_null(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn acquire_single_instance_mutex() -> bool {
        unsafe {
            let name = to_wide_null("Global\\ARC_Overdrive_Native_Rust_v3");
            let handle = CreateMutexW(null(), 1, name.as_ptr());
            if handle.is_null() {
                return true;
            }
            // Leak the handle intentionally for process lifetime so mutex stays held
            GetLastError() != ERROR_ALREADY_EXISTS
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
                // Cap at 512KB of UTF-16 code units for safety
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
            if OpenClipboard(null_mut()) == 0 {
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
                CloseClipboard();
                return false;
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
            GlobalUnlock(hmem);
            let ok = !SetClipboardData(CF_UNICODETEXT, hmem).is_null();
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
        // Filter string requires double-null terminated pairs: "Label\0*.txt\0All Files\0*.*\0\0"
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

    pub fn spawn_global_hotkeys<F>(callback: F)
    where
        F: Fn(HotkeyAction) + Send + 'static,
    {
        std::thread::spawn(move || unsafe {
            let _ = RegisterHotKey(null_mut(), 9006, 0, VK_F6 as u32);
            let _ = RegisterHotKey(null_mut(), 9007, 0, VK_F7 as u32);
            let _ = RegisterHotKey(null_mut(), 9009, 0, VK_F9 as u32);
            let _ = RegisterHotKey(null_mut(), 9010, 0, VK_F10 as u32);
            let _ = RegisterHotKey(null_mut(), 9011, 0, VK_F11 as u32);

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                if msg.message == WM_HOTKEY {
                    match msg.wParam {
                        9006 => callback(HotkeyAction::ToggleScanMode),
                        9007 => callback(HotkeyAction::MarkZoneDone),
                        9009 => callback(HotkeyAction::CycleHudMode),
                        9010 => callback(HotkeyAction::CycleRegex),
                        9011 => callback(HotkeyAction::ToggleMoveMode),
                        _ => {}
                    }
                }
            }

            for id in [9006, 9007, 9009, 9010, 9011] {
                let _ = UnregisterHotKey(null_mut(), id);
            }
        });
    }
}

#[cfg(not(windows))]
mod imp {
    use super::HotkeyAction;
    use std::path::{Path, PathBuf};

    pub fn acquire_single_instance_mutex() -> bool { true }
    pub fn clipboard_sequence_number() -> u32 { 0 }
    pub fn try_get_clipboard_text() -> Option<String> { None }
    pub fn set_clipboard_text(_text: &str) -> bool { false }
    pub fn get_foreground_window_title() -> String { String::new() }
    pub fn get_primary_work_area() -> (i32, i32, i32, i32) { (0, 0, 1920, 1040) }
    pub fn open_external_url(_url: &str) -> bool { false }
    pub fn open_folder_in_explorer(_path: &Path) -> bool { false }
    pub fn pick_file_dialog(_t: &str, _l: &str, _p: &str) -> Option<PathBuf> { None }
    pub fn apply_overlay_exstyle(_hwnd_raw: isize, _click_through: bool) {}
    pub fn spawn_global_hotkeys<F>(_callback: F) where F: Fn(HotkeyAction) + Send + 'static {}
}

pub use imp::*;
