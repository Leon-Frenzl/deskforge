use serde::Serialize;
use std::path::PathBuf;
#[cfg(windows)]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(windows)]
use std::sync::{Mutex, OnceLock};
#[cfg(windows)]
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, RECT, WPARAM};
#[cfg(windows)]
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFOEXW,
    MonitorFromWindow,
};
#[cfg(windows)]
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, FindWindowExW, FindWindowW, GW_HWNDPREV, GWL_EXSTYLE,
    GetCursorPos, GetForegroundWindow, GetLayeredWindowAttributes, GetSystemMetrics, GetWindow,
    GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, HWND_TOP, HWND_TOPMOST, IsIconic,
    IsWindow, IsWindowVisible, LWA_ALPHA, SM_CXSCREEN, SM_CYSCREEN, SW_HIDE, SW_SHOW,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow,
    SetLayeredWindowAttributes, SetWindowLongW, SetWindowPos, ShowWindow, WINDOWPOS,
    WM_EXITSIZEMOVE, WM_WINDOWPOSCHANGING, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT,
};
#[cfg(windows)]
use windows::core::w;

#[derive(Debug, Clone, Serialize)]
pub struct MonitorRect {
    pub index: usize,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub is_primary: bool,
}

#[cfg(windows)]
const DESKTOP_PIN_SUBCLASS_ID: usize = 0xDF01;

#[cfg(windows)]
type DragEndCallback = Box<dyn Fn(isize) + Send + Sync + 'static>;

#[cfg(windows)]
static ON_DRAG_END: OnceLock<Mutex<Option<DragEndCallback>>> = OnceLock::new();

#[cfg(windows)]
pub fn set_on_drag_end<F>(cb: F)
where
    F: Fn(isize) + Send + Sync + 'static,
{
    let slot = ON_DRAG_END.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = slot.lock() {
        *guard = Some(Box::new(cb));
    }
}

#[cfg(not(windows))]
pub fn set_on_drag_end<F>(_cb: F)
where
    F: Fn(isize) + Send + Sync + 'static,
{
}

#[cfg(windows)]
fn find_desktop_host_hwnd() -> Option<HWND> {
    unsafe {
        let progman = FindWindowW(w!("Progman"), None).ok();
        if let Some(pm) = progman
            && FindWindowExW(pm, None, w!("SHELLDLL_DefView"), None)
                .map(|h| !h.0.is_null())
                .unwrap_or(false)
            {
                return Some(pm);
            }

        let mut worker = HWND::default();
        loop {
            match FindWindowExW(None, worker, w!("WorkerW"), None) {
                Ok(w_hwnd) if !w_hwnd.0.is_null() => {
                    if FindWindowExW(w_hwnd, None, w!("SHELLDLL_DefView"), None)
                        .map(|h| !h.0.is_null())
                        .unwrap_or(false)
                    {
                        return Some(w_hwnd);
                    }
                    worker = w_hwnd;
                }
                _ => break,
            }
        }

        progman
    }
}

#[cfg(windows)]
fn desktop_insert_after(hwnd: HWND) -> Option<HWND> {
    let desktop = find_desktop_host_hwnd()?;
    unsafe {
        match GetWindow(desktop, GW_HWNDPREV) {
            Ok(above) if !above.0.is_null() => {
                if above == hwnd {
                    None
                } else {
                    Some(above)
                }
            }
            _ => Some(HWND_TOP),
        }
    }
}

#[cfg(windows)]
unsafe extern "system" fn desktop_pin_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _uid_subclass: usize,
    _dw_ref_data: usize,
) -> LRESULT {
    if msg == WM_WINDOWPOSCHANGING && lparam.0 != 0 {
        let wp = unsafe { &mut *(lparam.0 as *mut WINDOWPOS) };
        if (wp.flags & SWP_NOZORDER).0 == 0 {
            match desktop_insert_after(hwnd) {
                Some(insert_after) => {
                    wp.hwndInsertAfter = insert_after;
                }
                None => {
                    wp.flags |= SWP_NOZORDER;
                }
            }
        }
    } else if msg == WM_EXITSIZEMOVE
        && let Some(slot) = ON_DRAG_END.get()
            && let Ok(guard) = slot.lock()
                && let Some(cb) = guard.as_ref() {
                    cb(hwnd.0 as isize);
                }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

#[cfg(windows)]
pub fn pin_window_to_desktop(hwnd_raw: isize) {
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe {
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE);
        let new_style = (ex_style | WS_EX_TOOLWINDOW.0 as i32) & !(WS_EX_APPWINDOW.0 as i32);
        SetWindowLongW(hwnd, GWL_EXSTYLE, new_style);

        if let Some(insert_after) = desktop_insert_after(hwnd) {
            let _ = SetWindowPos(
                hwnd,
                insert_after,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }

        let _ = SetWindowSubclass(hwnd, Some(desktop_pin_proc), DESKTOP_PIN_SUBCLASS_ID, 0);
    }
}

#[cfg(not(windows))]
pub fn pin_window_to_desktop(_hwnd_raw: isize) {}

#[cfg(windows)]
pub fn primary_screen_size() -> (i32, i32) {
    unsafe {
        let w = GetSystemMetrics(SM_CXSCREEN);
        let h = GetSystemMetrics(SM_CYSCREEN);
        (if w > 0 { w } else { 1920 }, if h > 0 { h } else { 1080 })
    }
}

#[cfg(not(windows))]
pub fn primary_screen_size() -> (i32, i32) {
    (1920, 1080)
}

#[cfg(windows)]
fn monitor_info_from_handle(hmon: HMONITOR, index: usize) -> Option<MonitorRect> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    let ok = unsafe { GetMonitorInfoW(hmon, &mut info.monitorInfo) };
    if !ok.as_bool() {
        return None;
    }
    let rc = info.monitorInfo.rcMonitor;
    let is_primary = (info.monitorInfo.dwFlags & 1) != 0;

    Some(MonitorRect {
        index,
        name: if is_primary {
            format!("Monitor {} (Haupt)", index + 1)
        } else {
            format!("Monitor {}", index + 1)
        },
        x: rc.left,
        y: rc.top,
        width: (rc.right - rc.left).max(1) as u32,
        height: (rc.bottom - rc.top).max(1) as u32,
        is_primary,
    })
}

/// Lists all active Windows displays, sorted with the primary monitor first (index 0),
/// then left-to-right.
#[cfg(windows)]
pub fn list_monitors() -> Vec<MonitorRect> {
    unsafe extern "system" fn enum_proc(
        hmon: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        let list = unsafe { &mut *(lparam.0 as *mut Vec<MonitorRect>) };
        if let Some(m) = monitor_info_from_handle(hmon, list.len()) {
            list.push(m);
        }
        BOOL(1)
    }

    let mut monitors: Vec<MonitorRect> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(enum_proc),
            LPARAM(&mut monitors as *mut Vec<MonitorRect> as isize),
        );
    }

    monitors.sort_by(|a, b| {
        b.is_primary
            .cmp(&a.is_primary)
            .then(a.x.cmp(&b.x))
            .then(a.y.cmp(&b.y))
    });
    for (idx, m) in monitors.iter_mut().enumerate() {
        m.index = idx;
        m.name = if m.is_primary {
            format!("Monitor {} (Haupt)", idx + 1)
        } else {
            format!("Monitor {}", idx + 1)
        };
    }

    if monitors.is_empty() {
        let (w, h) = primary_screen_size();
        monitors.push(MonitorRect {
            index: 0,
            name: "Monitor 1 (Haupt)".into(),
            x: 0,
            y: 0,
            width: w.max(1) as u32,
            height: h.max(1) as u32,
            is_primary: true,
        });
    }
    monitors
}

#[cfg(not(windows))]
pub fn list_monitors() -> Vec<MonitorRect> {
    vec![MonitorRect {
        index: 0,
        name: "Monitor 1 (Haupt)".into(),
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
        is_primary: true,
    }]
}

/// Returns the monitor containing the given window handle (nearest monitor fallback).
#[cfg(windows)]
pub fn monitor_for_hwnd(hwnd_raw: isize) -> MonitorRect {
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    let hmon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let monitors = list_monitors();
    if let Some(info) = monitor_info_from_handle(hmon, 0) {
        if let Some(matched) = monitors.iter().find(|m| {
            m.x == info.x && m.y == info.y && m.width == info.width && m.height == info.height
        }) {
            return matched.clone();
        }
        return info;
    }
    monitors.into_iter().next().unwrap()
}

#[cfg(not(windows))]
pub fn monitor_for_hwnd(_hwnd_raw: isize) -> MonitorRect {
    list_monitors().into_iter().next().unwrap()
}

/// Returns the monitor containing the center of `(x, y, width, height)`.
pub fn monitor_for_rect(x: i32, y: i32, width: u32, height: u32) -> MonitorRect {
    let cx = x + (width as i32) / 2;
    let cy = y + (height as i32) / 2;
    let monitors = list_monitors();
    if let Some(m) = monitors
        .iter()
        .find(|m| cx >= m.x && cx < m.x + m.width as i32 && cy >= m.y && cy < m.y + m.height as i32)
    {
        return m.clone();
    }
    monitors.into_iter().next().unwrap()
}

/// Queries the exact wallpaper file for a specific monitor using Windows COM `IDesktopWallpaper`,
/// falling back cleanly to `SPI_GETDESKWALLPAPER` if unavailable.
#[cfg(windows)]
pub fn get_wallpaper_for_monitor(mon: &MonitorRect) -> Result<PathBuf, String> {
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    };
    use windows::Win32::UI::Shell::{DesktopWallpaper, IDesktopWallpaper};
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };

    // Try per-monitor IDesktopWallpaper COM API first (STA-safe for UI thread / tao OleInitialize)
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if let Ok(dw) = CoCreateInstance::<_, IDesktopWallpaper>(&DesktopWallpaper, None, CLSCTX_ALL)
            && let Ok(count) = dw.GetMonitorDevicePathCount() {
                for i in 0..count {
                    if let Ok(mon_id) = dw.GetMonitorDevicePathAt(i) {
                        let matched = dw
                            .GetMonitorRECT(windows::core::PCWSTR(mon_id.0))
                            .map(|rc| {
                                rc.left == mon.x
                                    && rc.top == mon.y
                                    && (rc.right - rc.left) as u32 == mon.width
                                    && (rc.bottom - rc.top) as u32 == mon.height
                            })
                            .unwrap_or(false);

                        if matched {
                            if let Ok(wp_pwstr) = dw.GetWallpaper(windows::core::PCWSTR(mon_id.0)) {
                                let wp_str = wp_pwstr.to_string().unwrap_or_default();
                                CoTaskMemFree(Some(wp_pwstr.0 as *const core::ffi::c_void));
                                CoTaskMemFree(Some(mon_id.0 as *const core::ffi::c_void));
                                let p = PathBuf::from(wp_str.trim());
                                if p.is_file() {
                                    return Ok(p);
                                }
                            } else {
                                CoTaskMemFree(Some(mon_id.0 as *const core::ffi::c_void));
                            }
                            break;
                        }
                        CoTaskMemFree(Some(mon_id.0 as *const core::ffi::c_void));
                    }
                }
            }
    }

    // Fallback: SPI_GETDESKWALLPAPER (global / TranscodedWallpaper)
    let mut buf = vec![0u16; 520];
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            buf.len() as u32,
            Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if ok.is_err() {
        return Err("Konnte Windows-Wallpaper-Pfad nicht abfragen".into());
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let path_str = String::from_utf16_lossy(&buf[..len]).trim().to_string();
    if path_str.is_empty() {
        return Err("Kein Bild-Wallpaper aktiv".into());
    }
    let path = PathBuf::from(path_str);
    if !path.is_file() {
        return Err(format!("Wallpaper nicht gefunden: {}", path.display()));
    }
    Ok(path)
}

#[cfg(not(windows))]
pub fn get_wallpaper_for_monitor(_mon: &MonitorRect) -> Result<PathBuf, String> {
    Err("Nur unter Windows unterstützt".into())
}

/// Switches the active Windows desktop wallpaper immediately via `SPI_SETDESKWALLPAPER`.
#[cfg(windows)]
pub fn set_windows_wallpaper(path: &std::path::Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_SETDESKWALLPAPER, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SystemParametersInfoW,
    };
    if !path.is_file() {
        return Err(format!("Wallpaper-Datei nicht gefunden: {}", path.display()));
    }
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            Some(wide.as_ptr() as *mut core::ffi::c_void),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
        .map_err(|e| format!("SPI_SETDESKWALLPAPER fehlgeschlagen: {}", e))?;
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn set_windows_wallpaper(_path: &std::path::Path) -> Result<(), String> {
    Err("Nur unter Windows unterstützt".into())
}

#[cfg(windows)]
static TASKBAR_HIDE_DESIRED: AtomicBool = AtomicBool::new(false);

#[cfg(windows)]
fn apply_taskbar_visibility(visible: bool, only_if_needed: bool) {
    let cmd = if visible { SW_SHOWNOACTIVATE } else { SW_HIDE };
    unsafe {
        if let Ok(tray) = FindWindowW(w!("Shell_TrayWnd"), None)
            && !tray.0.is_null()
                && (!only_if_needed || IsWindowVisible(tray).as_bool() != visible) {
                    let _ = ShowWindow(tray, cmd);
                }
        let mut sec = HWND::default();
        loop {
            match FindWindowExW(None, sec, w!("Shell_SecondaryTrayWnd"), None) {
                Ok(h) if !h.0.is_null() => {
                    if !only_if_needed || IsWindowVisible(h).as_bool() != visible {
                        let _ = ShowWindow(h, cmd);
                    }
                    sec = h;
                }
                _ => break,
            }
        }
    }
}

/// Shows or hides the Windows taskbar on primary and all secondary monitors.
/// Uses `SW_SHOWNOACTIVATE` when showing so it never steals keyboard focus from Kagami.
#[cfg(windows)]
pub fn set_taskbar_visible(visible: bool) {
    TASKBAR_HIDE_DESIRED.store(!visible, Ordering::SeqCst);
    apply_taskbar_visibility(visible, false);
}

#[cfg(not(windows))]
pub fn set_taskbar_visible(_visible: bool) {}

/// Starts a lightweight background watchdog that immediately re-hides the Windows taskbar
/// if explorer.exe attempts to reveal it (e.g. after notifications or fullscreen exit).
#[cfg(windows)]
pub fn start_taskbar_watchdog() {
    std::thread::spawn(|| loop {
        std::thread::sleep(std::time::Duration::from_millis(200));
        if TASKBAR_HIDE_DESIRED.load(Ordering::Relaxed) {
            apply_taskbar_visibility(false, true);
        }
    });
}

#[cfg(not(windows))]
pub fn start_taskbar_watchdog() {}

#[cfg(windows)]
pub fn current_foreground_hwnd() -> isize {
    let h = unsafe { GetForegroundWindow() };
    h.0 as isize
}

#[cfg(not(windows))]
pub fn current_foreground_hwnd() -> isize {
    0
}

/// Restores foreground focus to a previously focused window (if still valid and visible)
/// using `force_foreground_window` so hiding an always-on-top WebView2 overlay never lets
/// Windows fall through to SearchHost / StartMenu.
#[cfg(windows)]
pub fn trim_working_set() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut core::ffi::c_void;
        fn SetProcessWorkingSetSize(
            h_process: *mut core::ffi::c_void,
            dw_minimum_working_set_size: usize,
            dw_maximum_working_set_size: usize,
        ) -> i32;
    }
    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

#[cfg(not(windows))]
pub fn trim_working_set() {}

#[cfg(windows)]
pub fn is_windows_start_or_search(hwnd_raw: isize) -> bool {
    if hwnd_raw == 0 {
        return false;
    }
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    let mut cls_buf = [0u16; 128];
    let cls_len =
        unsafe { windows::Win32::UI::WindowsAndMessaging::GetClassNameW(hwnd, &mut cls_buf) };
    if cls_len > 0 {
        let cls = String::from_utf16_lossy(&cls_buf[..cls_len as usize]);
        if cls == "Windows.UI.Core.CoreWindow" {
            let mut title_buf = [0u16; 128];
            let tlen = unsafe {
                windows::Win32::UI::WindowsAndMessaging::GetWindowTextW(hwnd, &mut title_buf)
            };
            if tlen > 0 {
                let t = String::from_utf16_lossy(&title_buf[..tlen as usize]).to_ascii_lowercase();
                if t.contains("suche") || t.contains("search") || t.contains("start") {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(not(windows))]
pub fn is_windows_start_or_search(_hwnd_raw: isize) -> bool {
    false
}

/// Dismisses Windows Start Menu / SearchHost immediately if it currently holds foreground focus
/// by sending a synthetic Escape keystroke (works reliably across UWP CoreWindow boundaries).
#[cfg(windows)]
pub fn dismiss_windows_start_or_search() {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY,
    };
    if !is_windows_start_or_search(current_foreground_hwnd()) {
        return;
    }
    const VK_ESCAPE: u16 = 0x1B;
    const KAGAMI_INJECT_TAG: usize = 0xDF00_7777;
    let esc = [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(VK_ESCAPE),
                    wScan: 0x01,
                    dwExtraInfo: KAGAMI_INJECT_TAG,
                    ..Default::default()
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(VK_ESCAPE),
                    wScan: 0x01,
                    dwFlags: KEYEVENTF_KEYUP,
                    dwExtraInfo: KAGAMI_INJECT_TAG,
                    ..Default::default()
                },
            },
        },
    ];
    unsafe {
        let _ = SendInput(&esc, std::mem::size_of::<INPUT>() as i32);
    }
}

#[cfg(not(windows))]
pub fn dismiss_windows_start_or_search() {}

#[cfg(windows)]
pub fn restore_foreground_hwnd(hwnd_raw: isize) {
    if hwnd_raw == 0 {
        return;
    }
    unsafe extern "system" {
        fn AllowSetForegroundWindow(dw_process_id: u32) -> i32;
    }
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe {
        if IsWindow(hwnd).as_bool() && IsWindowVisible(hwnd).as_bool() {
            let _ = AllowSetForegroundWindow(u32::MAX); // ASFW_ANY
            // Do NOT inject synthetic Alt (VK_MENU) when restoring focus — that activates app menu bars.
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(not(windows))]
pub fn restore_foreground_hwnd(_hwnd_raw: isize) {}

/// Reliably brings a Kagami overlay window (e.g. Spotlight) to the foreground and gives it
/// keyboard focus even when triggered from a low-level keyboard hook or when another process
/// holds the foreground lock.
#[cfg(windows)]
pub fn force_foreground_window(hwnd_raw: isize) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY,
    };
    unsafe extern "system" {
        fn AllowSetForegroundWindow(dw_process_id: u32) -> i32;
        fn GetCurrentThreadId() -> u32;
        fn AttachThreadInput(id_attach: u32, id_attach_to: u32, f_attach: i32) -> i32;
    }

    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe {
        let _ = AllowSetForegroundWindow(u32::MAX);

        // Release Windows' foreground lock reliably using non-extended VK_LMENU (avoids AltGr on DE keyboards)
        const VK_LMENU: u16 = 0xA4;
        const KAGAMI_INJECT_TAG: usize = 0xDF00_7777;
        let unlock = [
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(VK_LMENU),
                        dwExtraInfo: KAGAMI_INJECT_TAG,
                        ..Default::default()
                    },
                },
            },
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(VK_LMENU),
                        dwFlags: KEYEVENTF_KEYUP,
                        dwExtraInfo: KAGAMI_INJECT_TAG,
                        ..Default::default()
                    },
                },
            },
        ];
        let _ = SendInput(&unlock, std::mem::size_of::<INPUT>() as i32);

        let fg = GetForegroundWindow();
        let fg_tid = if !fg.0.is_null() {
            GetWindowThreadProcessId(fg, None)
        } else {
            0
        };
        let cur_tid = GetCurrentThreadId();
        let attached = fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, 1) != 0;

        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE,
        );
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);

        if attached {
            AttachThreadInput(cur_tid, fg_tid, 0);
        }
    }
}

/// Immediately hides a Win32 window synchronously via `ShowWindow(SW_HIDE)`.
#[cfg(windows)]
pub fn hide_window_now(hwnd_raw: isize) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

#[cfg(not(windows))]
pub fn hide_window_now(_hwnd_raw: isize) {}

#[cfg(not(windows))]
pub fn force_foreground_window(_hwnd_raw: isize) {}

/// Updates the Windows 11 Acrylic backdrop tint between smoked dark glass (`light = false`)
/// and frosted porcelain light glass (`light = true`) so Spotlight always matches the active theme.
#[cfg(windows)]
pub fn set_glass_blur_tone(hwnd_raw: isize, light: bool) {
    #[repr(C)]
    struct AccentPolicy {
        accent_state: u32,
        accent_flags: u32,
        gradient_color: u32, // AABBGGRR
        animation_id: u32,
    }
    #[repr(C)]
    struct WindowCompositionAttribData {
        attrib: u32,
        pv_data: *mut core::ffi::c_void,
        cb_data: usize,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleA(lp_module_name: *const u8) -> *mut core::ffi::c_void;
        fn GetProcAddress(
            h_module: *mut core::ffi::c_void,
            lp_proc_name: *const u8,
        ) -> *const core::ffi::c_void;
    }

    let hwnd_ptr = hwnd_raw as *mut core::ffi::c_void;
    unsafe {
        let user32 = GetModuleHandleA(c"user32.dll".as_ptr().cast::<u8>());
        if !user32.is_null() {
            let proc = GetProcAddress(
                user32,
                c"SetWindowCompositionAttribute".as_ptr().cast::<u8>(),
            );
            if !proc.is_null() {
                type SetWcaFn = unsafe extern "system" fn(
                    *mut core::ffi::c_void,
                    *mut WindowCompositionAttribData,
                ) -> i32;
                let set_wca: SetWcaFn = std::mem::transmute(proc);
                let mut policy = AccentPolicy {
                    accent_state: 4, // ACCENT_ENABLE_ACRYLICBLURBEHIND
                    accent_flags: 2,
                    // AABBGGRR: light frosted porcelain vs dark smoked glass
                    gradient_color: if light { 0xD4FC_FAFA } else { 0x5212_0E0B },
                    animation_id: 0,
                };
                let mut data = WindowCompositionAttribData {
                    attrib: 19, // WCA_ACCENT_POLICY
                    pv_data: &mut policy as *mut AccentPolicy as *mut core::ffi::c_void,
                    cb_data: std::mem::size_of::<AccentPolicy>(),
                };
                let _ = set_wca(hwnd_ptr, &mut data);
            }
        }
    }
}

#[cfg(not(windows))]
pub fn set_glass_blur_tone(_hwnd_raw: isize, _light: bool) {}

/// Enables native Windows 11 rounded corners and subtle translucent acrylic blur behind
/// a frameless transparent WebView2 window so it floats like a frosted glass HUD.
#[cfg(windows)]
pub fn enable_glass_blur(hwnd_raw: isize) {
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: *mut core::ffi::c_void,
            dw_attribute: u32,
            pv_attribute: *const core::ffi::c_void,
            cb_attribute: u32,
        ) -> i32;
    }

    let hwnd_ptr = hwnd_raw as *mut core::ffi::c_void;
    unsafe {
        // DWMWA_WINDOW_CORNER_PREFERENCE (33) = DWMWCP_ROUND (2 -> exact 8px Win11 radius)
        let corner_pref: u32 = 2;
        let _ = DwmSetWindowAttribute(
            hwnd_ptr,
            33,
            &corner_pref as *const u32 as *const core::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        );

        // DWMWA_BORDER_COLOR (34) = DWMWA_COLOR_NONE (0xFFFFFFFE) to prevent double-border corner seam
        let no_border: u32 = 0xFFFF_FFFE;
        let _ = DwmSetWindowAttribute(
            hwnd_ptr,
            34,
            &no_border as *const u32 as *const core::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        );
    }
    set_glass_blur_tone(hwnd_raw, false);
}

#[cfg(not(windows))]
pub fn enable_glass_blur(_hwnd_raw: isize) {}

#[cfg(windows)]
#[derive(Debug, Clone)]
struct SavedPeekWindow {
    hwnd: isize,
    prev_ex_style: i32,
    had_layered: bool,
    prev_alpha: u8,
}

#[cfg(windows)]
static PEEK_SAVED: OnceLock<Mutex<Vec<SavedPeekWindow>>> = OnceLock::new();

#[cfg(windows)]
fn peek_store() -> &'static Mutex<Vec<SavedPeekWindow>> {
    PEEK_SAVED.get_or_init(|| Mutex::new(Vec::new()))
}

/// Toggles "Desktop Peek": makes all normal application windows completely transparent
/// and click-through so you can see and interact with your Kagami widgets without
/// minimizing anything. Calling again restores every window's exact previous state.
#[cfg(windows)]
pub fn toggle_desktop_peek() -> bool {
    let mut store = peek_store().lock().unwrap();
    if !store.is_empty() {
        restore_saved_windows(&mut store);
        return false;
    }

    let own_pid = std::process::id();
    let mut collected: Vec<SavedPeekWindow> = Vec::new();

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = unsafe { &mut *(lparam.0 as *mut (u32, Vec<SavedPeekWindow>)) };
        let own_pid = ctx.0;
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                return BOOL(1);
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 || pid == own_pid {
                return BOOL(1);
            }

            // Skip desktop host, taskbar, and system shell windows
            let mut cls_buf = [0u16; 128];
            let cls_len = windows::Win32::UI::WindowsAndMessaging::GetClassNameW(hwnd, &mut cls_buf);
            if cls_len > 0 {
                let cls = String::from_utf16_lossy(&cls_buf[..cls_len as usize]);
                if matches!(
                    cls.as_str(),
                    "Progman"
                        | "WorkerW"
                        | "Shell_TrayWnd"
                        | "Shell_SecondaryTrayWnd"
                        | "NotifyIconOverflowWindow"
                        | "TaskListThumbnailWnd"
                        | "ForegroundStaging"
                        | "ApplicationManager_DesktopShellWindow"
                ) {
                    return BOOL(1);
                }
            }

            // Skip tiny/invisible helper windows
            let mut rect = RECT::default();
            if GetWindowRect(hwnd, &mut rect).is_err()
                || (rect.right - rect.left) < 40
                || (rect.bottom - rect.top) < 40
            {
                return BOOL(1);
            }

            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
            let had_layered = (ex & WS_EX_LAYERED.0 as i32) != 0;
            let mut prev_alpha = 255u8;
            if had_layered {
                let _ = GetLayeredWindowAttributes(hwnd, None, Some(&mut prev_alpha), None);
            }

            let new_ex = ex | (WS_EX_LAYERED.0 as i32) | (WS_EX_TRANSPARENT.0 as i32);
            SetWindowLongW(hwnd, GWL_EXSTYLE, new_ex);
            if SetLayeredWindowAttributes(hwnd, windows::Win32::Foundation::COLORREF(0), 0, LWA_ALPHA)
                .is_ok()
            {
                ctx.1.push(SavedPeekWindow {
                    hwnd: hwnd.0 as isize,
                    prev_ex_style: ex,
                    had_layered,
                    prev_alpha,
                });
            } else {
                // Roll back if window refused layered attributes (e.g. elevated process)
                SetWindowLongW(hwnd, GWL_EXSTYLE, ex);
            }
        }
        BOOL(1)
    }

    let mut ctx = (own_pid, Vec::new());
    unsafe {
        let _ = EnumWindows(
            Some(enum_cb),
            LPARAM(&mut ctx as *mut (u32, Vec<SavedPeekWindow>) as isize),
        );
    }
    collected.extend(ctx.1);
    let active = !collected.is_empty();
    *store = collected;
    active
}

#[cfg(windows)]
fn restore_saved_windows(store: &mut Vec<SavedPeekWindow>) {
    for item in store.drain(..) {
        let hwnd = HWND(item.hwnd as *mut core::ffi::c_void);
        unsafe {
            if !IsWindow(hwnd).as_bool() {
                continue;
            }
            if item.had_layered {
                let _ = SetLayeredWindowAttributes(
                    hwnd,
                    windows::Win32::Foundation::COLORREF(0),
                    item.prev_alpha,
                    LWA_ALPHA,
                );
            } else {
                let _ = SetLayeredWindowAttributes(
                    hwnd,
                    windows::Win32::Foundation::COLORREF(0),
                    255,
                    LWA_ALPHA,
                );
            }
            SetWindowLongW(hwnd, GWL_EXSTYLE, item.prev_ex_style);
        }
    }
}

#[cfg(windows)]
pub fn restore_desktop_peek() {
    if let Ok(mut store) = peek_store().lock()
        && !store.is_empty() {
            restore_saved_windows(&mut store);
        }
}

#[cfg(not(windows))]
pub fn toggle_desktop_peek() -> bool {
    false
}

#[cfg(not(windows))]
pub fn restore_desktop_peek() {}

/// RAII guard that ensures all peeked windows are always restored if Kagami exits.
pub struct PeekGuard;

impl Drop for PeekGuard {
    fn drop(&mut self) {
        restore_desktop_peek();
    }
}

/// RAII guard that ensures the Windows taskbar is always restored when Kagami exits.
pub struct TaskbarGuard;

impl Drop for TaskbarGuard {
    fn drop(&mut self) {
        set_taskbar_visible(true);
    }
}

/// Returns the monitor currently containing the mouse cursor (falls back to primary monitor).
#[cfg(windows)]
pub fn monitor_under_cursor() -> MonitorRect {
    use windows::Win32::Foundation::POINT;
    let mut pt = POINT::default();
    if unsafe { GetCursorPos(&mut pt) }.is_ok() {
        return monitor_for_rect(pt.x, pt.y, 1, 1);
    }
    list_monitors().into_iter().next().unwrap()
}

#[cfg(not(windows))]
pub fn monitor_under_cursor() -> MonitorRect {
    list_monitors().into_iter().next().unwrap()
}

/// Tracks whether the Kagami Spotlight overlay is currently open so the F24 hook
/// passes `VK_F24` through to the dynamically-registered kernel GlobalHotKey (`RegisterHotKey(F24)`).
#[cfg(windows)]
static SPOTLIGHT_IS_OPEN: AtomicBool = AtomicBool::new(false);

#[cfg(windows)]
pub fn set_spotlight_open_state(open: bool) {
    SPOTLIGHT_IS_OPEN.store(open, Ordering::SeqCst);
}

#[cfg(not(windows))]
pub fn set_spotlight_open_state(_open: bool) {}

#[derive(Debug, Clone)]
pub enum OsdKeyEvent {
    VolumeStep(f32),
    ToggleMute,
    CapsLock(bool),
    Media(&'static str),
}

type OsdKeyCallback = std::sync::Arc<dyn Fn(OsdKeyEvent) + Send + Sync>;

static OSD_ENABLED: AtomicBool = AtomicBool::new(true);
static OSD_KEY_CB: OnceLock<Mutex<Option<OsdKeyCallback>>> = OnceLock::new();
static OSD_LAST_SELF_VOL_MS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

pub fn set_osd_enabled(enabled: bool) {
    OSD_ENABLED.store(enabled, std::sync::atomic::Ordering::SeqCst);
    set_windows_volume_osd_suppressed(enabled);
}

pub fn set_osd_key_handler<F>(cb: F)
where
    F: Fn(OsdKeyEvent) + Send + Sync + 'static,
{
    let slot = OSD_KEY_CB.get_or_init(|| Mutex::new(None));
    if let Ok(mut g) = slot.lock() {
        *g = Some(std::sync::Arc::new(cb));
    }
}

fn now_epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn emit_osd_key(ev: OsdKeyEvent) {
    if let Some(slot) = OSD_KEY_CB.get() {
        let cb = slot.lock().ok().and_then(|g| g.clone());
        if let Some(f) = cb {
            f(ev);
        }
    }
}

/// Starts a `WH_KEYBOARD_LL` hook for `VK_F24` (used when Windows Registry `Scancode Map`
/// remaps Left Win -> F24):
/// - Solo `F24` tap (no other key pressed before release) toggles Kagami Spotlight.
///   Because the kernel sees `F24` instead of `LWin`, Windows Start Menu can NEVER open.
/// - `F24 + L` calls `LockWorkStation()` directly (since Windows ignores synthetic `Win+L`).
/// - Any other `F24 + <key>` chord (`Win+Shift+S`, `Win+E`, `Win+V`, `Win+D`, `Win+Tab`,
///   `Win+Arrows`, `Ctrl+Win+Left/Right`, etc.) dispatches `[VK_LWIN Down, <key> Down]` on a
///   dedicated non-hook worker thread so `LowLevelKeyboardProc` returns in <5us and can NEVER
///   stall, re-enter, or be unhooked by Windows `LowLevelHooksTimeout`.
#[cfg(windows)]
pub fn start_f24_win_chord_hook<FOpen>(on_open: FOpen)
where
    FOpen: Fn() + Send + Sync + 'static,
{
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::mpsc::{self, Sender};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
        KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_F24, VK_LWIN,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetMessageW, KBDLLHOOKSTRUCT, LLKHF_EXTENDED,
        LLKHF_INJECTED, MSG, SetWindowsHookExW, TranslateMessage, WH_KEYBOARD_LL, WM_KEYDOWN,
        WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    #[link(name = "user32")]
    unsafe extern "system" {
        fn LockWorkStation() -> i32;
        fn GetKeyState(n_virt_key: i32) -> i16;
    }

    const KAGAMI_F24_TAG: usize = 0xDF00_F240;

    enum HookAction {
        OpenSpotlight,
        LockPc,
        ChordStart {
            other_vk: u16,
            other_scan: u16,
            other_extended: bool,
        },
        ReleaseLWin,
        OsdKey(OsdKeyEvent),
        OsdCheckCapsLock,
    }

    static ACTION_TX: OnceLock<Mutex<Option<Sender<HookAction>>>> = OnceLock::new();
    static F24_HELD: AtomicBool = AtomicBool::new(false);
    static F24_CHORD: AtomicBool = AtomicBool::new(false);
    static WIN_INJECTED: AtomicBool = AtomicBool::new(false);
    static F24_LAST_SEEN_MS: AtomicU32 = AtomicU32::new(0);

    let (tx, rx) = mpsc::channel::<HookAction>();
    let tx_slot = ACTION_TX.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = tx_slot.lock() {
        *guard = Some(tx);
    }

    // Dedicated worker thread executes all SendInput / LockWorkStation / Spotlight callbacks
    // completely outside WH_KEYBOARD_LL so the hook never stalls or re-enters.
    std::thread::spawn(move || {
        while let Ok(action) = rx.recv() {
            match action {
                HookAction::OpenSpotlight => {
                    on_open();
                }
                HookAction::LockPc => unsafe {
                    let _ = LockWorkStation();
                },
                HookAction::ChordStart {
                    other_vk,
                    other_scan,
                    other_extended,
                } => {
                    let other_flags = if other_extended {
                        KEYEVENTF_EXTENDEDKEY
                    } else {
                        KEYBD_EVENT_FLAGS(0)
                    };
                    let inputs = [
                        INPUT {
                            r#type: INPUT_KEYBOARD,
                            Anonymous: INPUT_0 {
                                ki: KEYBDINPUT {
                                    wVk: VK_LWIN,
                                    wScan: 0x5B,
                                    dwFlags: KEYEVENTF_EXTENDEDKEY,
                                    time: 0,
                                    dwExtraInfo: KAGAMI_F24_TAG,
                                },
                            },
                        },
                        INPUT {
                            r#type: INPUT_KEYBOARD,
                            Anonymous: INPUT_0 {
                                ki: KEYBDINPUT {
                                    wVk: VIRTUAL_KEY(other_vk),
                                    wScan: other_scan,
                                    dwFlags: other_flags,
                                    time: 0,
                                    dwExtraInfo: KAGAMI_F24_TAG,
                                },
                            },
                        },
                    ];
                    unsafe {
                        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
                    }
                }
                HookAction::ReleaseLWin => {
                    let input = [INPUT {
                        r#type: INPUT_KEYBOARD,
                        Anonymous: INPUT_0 {
                            ki: KEYBDINPUT {
                                wVk: VK_LWIN,
                                wScan: 0x5B,
                                dwFlags: KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP,
                                time: 0,
                                dwExtraInfo: KAGAMI_F24_TAG,
                            },
                        },
                    }];
                    unsafe {
                        let _ = SendInput(&input, std::mem::size_of::<INPUT>() as i32);
                    }
                }
                HookAction::OsdKey(ev) => {
                    emit_osd_key(ev);
                }
                HookAction::OsdCheckCapsLock => {
                    // Wait 25ms so Windows finishes toggling the CapsLock state bit
                    std::thread::sleep(std::time::Duration::from_millis(25));
                    let on = unsafe { (GetKeyState(0x14) & 1) != 0 };
                    emit_osd_key(OsdKeyEvent::CapsLock(on));
                }
            }
        }
    });

    #[inline]
    fn enqueue(action: HookAction) {
        if let Some(slot) = ACTION_TX.get()
            && let Ok(guard) = slot.try_lock()
                && let Some(tx) = guard.as_ref() {
                    let _ = tx.send(action);
                }
    }

    unsafe extern "system" fn f24_hook_proc(
        n_code: i32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if n_code >= 0 && lparam.0 != 0 {
            let kb = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
            if (kb.flags & LLKHF_INJECTED).0 == 0 && kb.dwExtraInfo != KAGAMI_F24_TAG {
                let msg = wparam.0 as u32;
                let vk = kb.vkCode as u16;
                let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
                let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;

                // SwayOSD hardware key interception (when enabled):
                // - Absorb VK_VOLUME_UP/DOWN/MUTE so Windows never shows its legacy flyout;
                //   worker thread updates Core Audio volume directly & displays Kagami Glass OSD.
                // - Observe CapsLock & Media keys without blocking them.
                if OSD_ENABLED.load(Ordering::Relaxed) {
                    match vk {
                        0xAF => {
                            // VK_VOLUME_UP
                            if is_down {
                                enqueue(HookAction::OsdKey(OsdKeyEvent::VolumeStep(0.02)));
                            }
                            return LRESULT(1);
                        }
                        0xAE => {
                            // VK_VOLUME_DOWN
                            if is_down {
                                enqueue(HookAction::OsdKey(OsdKeyEvent::VolumeStep(-0.02)));
                            }
                            return LRESULT(1);
                        }
                        0xAD => {
                            // VK_VOLUME_MUTE
                            if is_down {
                                enqueue(HookAction::OsdKey(OsdKeyEvent::ToggleMute));
                            }
                            return LRESULT(1);
                        }
                        0x14 if is_down => {
                            // VK_CAPITAL (CapsLock) — pass through, notify after toggle
                            enqueue(HookAction::OsdCheckCapsLock);
                        }
                        0xB3 if is_down => {
                            enqueue(HookAction::OsdKey(OsdKeyEvent::Media("play_pause")));
                        }
                        0xB0 if is_down => {
                            enqueue(HookAction::OsdKey(OsdKeyEvent::Media("next")));
                        }
                        0xB1 if is_down => {
                            enqueue(HookAction::OsdKey(OsdKeyEvent::Media("prev")));
                        }
                        _ => {}
                    }
                }

                if vk == VK_F24.0 {
                    // While Spotlight is open, let VK_F24 pass through to the dynamically-registered
                    // kernel GlobalHotKey (RegisterHotKey(VK_F24)), which closes Spotlight 100%
                    // reliably regardless of WebView2 focus or wait duration.
                    if SPOTLIGHT_IS_OPEN.load(Ordering::SeqCst) {
                        F24_HELD.store(false, Ordering::SeqCst);
                        F24_CHORD.store(false, Ordering::SeqCst);
                        return unsafe { CallNextHookEx(None, n_code, wparam, lparam) };
                    }
                    if is_down {
                        F24_LAST_SEEN_MS.store(kb.time, Ordering::SeqCst);
                        if !F24_HELD.swap(true, Ordering::SeqCst) {
                            F24_CHORD.store(false, Ordering::SeqCst);
                            if WIN_INJECTED.swap(false, Ordering::SeqCst) {
                                enqueue(HookAction::ReleaseLWin);
                            }
                        }
                        // Always absorb F24 Down (including auto-repeat)
                        return LRESULT(1);
                    } else if is_up {
                        let was_held = F24_HELD.swap(false, Ordering::SeqCst);
                        let was_chord = F24_CHORD.swap(false, Ordering::SeqCst);
                        let was_win_injected = WIN_INJECTED.swap(false, Ordering::SeqCst);
                        if was_win_injected {
                            enqueue(HookAction::ReleaseLWin);
                        } else if was_held && !was_chord && !SPOTLIGHT_IS_OPEN.load(Ordering::SeqCst) {
                            enqueue(HookAction::OpenSpotlight);
                        }
                        return LRESULT(1);
                    }
                } else if F24_HELD.load(Ordering::SeqCst) {
                    // Self-heal if F24 Up was lost (e.g. elevated/secure desktop transition):
                    // auto-repeat refreshes F24_LAST_SEEN_MS while physically held, so >4s gap = stale.
                    let age_ms = kb.time.wrapping_sub(F24_LAST_SEEN_MS.load(Ordering::SeqCst));
                    if age_ms > 4000 {
                        F24_HELD.store(false, Ordering::SeqCst);
                        F24_CHORD.store(false, Ordering::SeqCst);
                        if WIN_INJECTED.swap(false, Ordering::SeqCst) {
                            enqueue(HookAction::ReleaseLWin);
                        }
                    } else if is_down && !F24_CHORD.swap(true, Ordering::SeqCst) {
                        // Special case: Win+L cannot be triggered via SendInput (Winlogon security)
                        if vk == 0x4C {
                            F24_HELD.store(false, Ordering::SeqCst);
                            F24_CHORD.store(false, Ordering::SeqCst);
                            WIN_INJECTED.store(false, Ordering::SeqCst);
                            enqueue(HookAction::LockPc);
                            return LRESULT(1);
                        }
                        WIN_INJECTED.store(true, Ordering::SeqCst);
                        let other_ext = (kb.flags & LLKHF_EXTENDED).0 != 0;
                        enqueue(HookAction::ChordStart {
                            other_vk: vk,
                            other_scan: kb.scanCode as u16,
                            other_extended: other_ext,
                        });
                        return LRESULT(1);
                    }
                }
            }
        }
        unsafe { CallNextHookEx(None, n_code, wparam, lparam) }
    }

    std::thread::spawn(move || unsafe {
        let Ok(_hook) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(f24_hook_proc), None, 0) else {
            eprintln!("[kagami] failed to install WH_KEYBOARD_LL for F24 chords");
            return;
        };
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
}

#[cfg(not(windows))]
pub fn start_f24_win_chord_hook<FOpen>(_on_open: FOpen)
where
    FOpen: Fn() + Send + Sync + 'static,
{
}

/// Checks each monitor to see whether a visible, non-minimized, non-Kagami top-level
/// window covers >= 85% of that monitor's area (maximized app or fullscreen game/video).
#[cfg(windows)]
pub fn monitor_occlusion_map() -> std::collections::HashMap<usize, bool> {
    use std::collections::HashMap;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, LAYERED_WINDOW_ATTRIBUTES_FLAGS,
    };

    let monitors = list_monitors();
    let occluded: HashMap<usize, bool> = monitors.iter().map(|m| (m.index, false)).collect();
    if monitors.is_empty() {
        return occluded;
    }

    let desktop_hwnd = find_desktop_host_hwnd();
    let progman_hwnd = unsafe { FindWindowW(w!("Progman"), None).ok() };

    struct Ctx {
        my_pid: u32,
        desktop_hwnd: Option<HWND>,
        progman_hwnd: Option<HWND>,
        monitors: Vec<MonitorRect>,
        occluded: HashMap<usize, bool>,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = unsafe { &mut *(lparam.0 as *mut Ctx) };
        unsafe {
            // EnumWindows walks Z-order from frontmost to backmost. Check Progman & WorkerW
            // BEFORE WS_EX_TOOLWINDOW filtering (Progman carries WS_EX_TOOLWINDOW on Win11!):
            // during Win+D Show Desktop, Windows raises Progman above non-minimizable fullscreen
            // apps, so anything below Progman/WorkerW is behind the desktop and cannot occlude widgets.
            if (ctx.progman_hwnd == Some(hwnd) || ctx.desktop_hwnd == Some(hwnd))
                && IsWindowVisible(hwnd).as_bool()
            {
                return BOOL(0);
            }
            if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                return BOOL(1);
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == ctx.my_pid {
                return BOOL(1);
            }
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            if (ex & WS_EX_TOOLWINDOW.0) != 0 {
                return BOOL(1);
            }
            if (ex & WS_EX_LAYERED.0) != 0 {
                let mut alpha = 255u8;
                let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
                if GetLayeredWindowAttributes(hwnd, None, Some(&mut alpha), Some(&mut flags))
                    .is_ok()
                    && (flags.0 & LWA_ALPHA.0) != 0
                    && alpha < 250
                {
                    // Translucent/peek-hidden windows still reveal widgets underneath
                    return BOOL(1);
                }
            }

            // Skip DWM-cloaked windows (hidden UWP/Settings/Input Experience/other virtual desktops)
            #[link(name = "dwmapi")]
            unsafe extern "system" {
                fn DwmGetWindowAttribute(
                    hwnd: *mut core::ffi::c_void,
                    dw_attribute: u32,
                    pv_attribute: *mut core::ffi::c_void,
                    cb_attribute: u32,
                ) -> i32;
            }
            const DWMWA_CLOAKED: u32 = 14;
            let mut cloaked: u32 = 0;
            if DwmGetWindowAttribute(
                hwnd.0,
                DWMWA_CLOAKED,
                &mut cloaked as *mut u32 as *mut core::ffi::c_void,
                std::mem::size_of::<u32>() as u32,
            ) == 0
                && cloaked != 0
            {
                return BOOL(1);
            }

            let mut cls_buf = [0u16; 64];
            let cls_len = GetClassNameW(hwnd, &mut cls_buf) as usize;
            let cls = String::from_utf16_lossy(&cls_buf[..cls_len]);
            if matches!(
                cls.as_str(),
                "Progman"
                    | "WorkerW"
                    | "Shell_TrayWnd"
                    | "Shell_SecondaryTrayWnd"
                    | "Windows.UI.Core.CoreWindow"
                    | "ApplicationFrameInputSinkWindow"
            ) {
                return BOOL(1);
            }

            let mut rc = RECT::default();
            if GetWindowRect(hwnd, &mut rc).is_err() {
                return BOOL(1);
            }
            let w = rc.right - rc.left;
            let h = rc.bottom - rc.top;
            if w < 200 || h < 200 {
                return BOOL(1);
            }

            for m in &ctx.monitors {
                if *ctx.occluded.get(&m.index).unwrap_or(&false) {
                    continue;
                }
                let ix0 = rc.left.max(m.x);
                let iy0 = rc.top.max(m.y);
                let ix1 = rc.right.min(m.x + m.width as i32);
                let iy1 = rc.bottom.min(m.y + m.height as i32);
                if ix1 > ix0 && iy1 > iy0 {
                    let inter = (ix1 - ix0) as u64 * (iy1 - iy0) as u64;
                    let mon_area = (m.width as u64 * m.height as u64).max(1);
                    if inter * 100 >= mon_area * 85 {
                        ctx.occluded.insert(m.index, true);
                    }
                }
            }
        }
        BOOL(1)
    }

    let mut ctx = Ctx {
        my_pid: std::process::id(),
        desktop_hwnd,
        progman_hwnd,
        monitors,
        occluded,
    };
    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut ctx as *mut Ctx as isize));
    }
    ctx.occluded
}

#[cfg(not(windows))]
pub fn monitor_occlusion_map() -> std::collections::HashMap<usize, bool> {
    std::collections::HashMap::new()
}

/// Event-driven monitor occlusion watcher using Win32 `SetWinEventHook` (foreground, minimize,
/// move/size end) with a gentle 4s fallback timer for borderless fullscreen transitions.
/// Consumes ~0% CPU while the user stays inside an application.
#[cfg(windows)]
pub fn start_occlusion_hook<F>(on_change: F)
where
    F: Fn(std::collections::HashMap<usize, bool>) + Send + Sync + 'static,
{
    use std::collections::HashMap;
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, KillTimer, MSG, SetTimer, TranslateMessage, WM_TIMER,
    };

    const EVENT_SYSTEM_FOREGROUND: u32 = 0x0003;
    const EVENT_SYSTEM_MOVESIZEEND: u32 = 0x000B;
    const EVENT_SYSTEM_MINIMIZESTART: u32 = 0x0016;
    const EVENT_SYSTEM_MINIMIZEEND: u32 = 0x0017;
    const WINEVENT_OUTOFCONTEXT: u32 = 0x0000;
    const WINEVENT_SKIPOWNPROCESS: u32 = 0x0002;

    type WinEventProc = unsafe extern "system" fn(
        h_win_event_hook: isize,
        event: u32,
        hwnd: HWND,
        id_object: i32,
        id_child: i32,
        id_event_thread: u32,
        dwms_event_time: u32,
    );

    unsafe extern "system" {
        fn SetWinEventHook(
            event_min: u32,
            event_max: u32,
            hmod_win_event_proc: isize,
            pfn_win_event_proc: WinEventProc,
            id_process: u32,
            id_thread: u32,
            dw_flags: u32,
        ) -> isize;
    }

    static DIRTY: AtomicBool = AtomicBool::new(false);
    // Win32 SetTimer(NULL, ...) ignores nIDEvent and returns a newly allocated system timer ID;
    // store the actual returned UINT_PTR so WM_TIMER always matches and updates occlusion live.
    static DEBOUNCE_TIMER_ID: AtomicUsize = AtomicUsize::new(0);
    static LAST_OCC: OnceLock<std::sync::Mutex<HashMap<usize, bool>>> = OnceLock::new();
    let _ = LAST_OCC.set(std::sync::Mutex::new(HashMap::new()));

    unsafe extern "system" fn win_event_cb(
        _hook: isize,
        _event: u32,
        _hwnd: HWND,
        _id_object: i32,
        _id_child: i32,
        _thread: u32,
        _time: u32,
    ) {
        if !DIRTY.swap(true, Ordering::Relaxed) {
            let tid = unsafe { SetTimer(HWND::default(), 0, 120, None) };
            DEBOUNCE_TIMER_ID.store(tid, Ordering::Relaxed);
        }
    }

    std::thread::spawn(move || unsafe {
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        let _h1 = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            0,
            win_event_cb,
            0,
            0,
            flags,
        );
        let _h2 = SetWinEventHook(
            EVENT_SYSTEM_MOVESIZEEND,
            EVENT_SYSTEM_MOVESIZEEND,
            0,
            win_event_cb,
            0,
            0,
            flags,
        );
        let _h3 = SetWinEventHook(
            EVENT_SYSTEM_MINIMIZESTART,
            EVENT_SYSTEM_MINIMIZEEND,
            0,
            win_event_cb,
            0,
            0,
            flags,
        );
        // Gentle 2.5s safety-net for Win+D, Snap Assist, and borderless fullscreen transitions
        let fallback_timer_id = SetTimer(HWND::default(), 0, 2500, None);

        let check_and_emit = |cb: &F| {
            let cur = monitor_occlusion_map();
            if let Some(slot) = LAST_OCC.get()
                && let Ok(mut guard) = slot.lock()
                    && *guard != cur {
                        *guard = cur.clone();
                        drop(guard);
                        cb(cur);
                    }
        };

        // Initial snapshot
        check_and_emit(&on_change);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            if msg.message == WM_TIMER {
                let deb_id = DEBOUNCE_TIMER_ID.load(Ordering::Relaxed);
                if deb_id != 0 && msg.wParam.0 == deb_id {
                    let _ = KillTimer(HWND::default(), deb_id);
                    DEBOUNCE_TIMER_ID.store(0, Ordering::Relaxed);
                    DIRTY.store(false, Ordering::Relaxed);
                    check_and_emit(&on_change);
                } else if fallback_timer_id != 0 && msg.wParam.0 == fallback_timer_id {
                    check_and_emit(&on_change);
                }
            } else {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    });
}

#[cfg(not(windows))]
pub fn start_occlusion_hook<F>(_on_change: F)
where
    F: Fn(std::collections::HashMap<usize, bool>) + Send + Sync + 'static,
{
}

/// Zero-CPU kernel-blocked watcher on `HKCU\Control Panel\Desktop` via `RegNotifyChangeKeyValue`.
/// Fires `on_change` automatically whenever the user changes their Windows wallpaper.
#[cfg(windows)]
pub fn start_wallpaper_watcher<F>(on_change: F)
where
    F: Fn() + Send + Sync + 'static,
{
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET, RegCloseKey,
        RegNotifyChangeKeyValue, RegOpenKeyExW,
    };

    fn current_wallpaper_fingerprint() -> String {
        let mut out = String::new();
        for mon in list_monitors() {
            if let Ok(p) = get_wallpaper_for_monitor(&mon) {
                let mtime = std::fs::metadata(&p)
                    .ok()
                    .and_then(|m| m.modified().ok());
                out.push_str(&format!("{}:{}:{:?}|", mon.index, p.display(), mtime));
            }
        }
        out
    }

    std::thread::spawn(move || {
        let mut last_fp = current_wallpaper_fingerprint();
        let mut hkey = HKEY::default();
        let subkey = w!("Control Panel\\Desktop");
        unsafe {
            if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, 0, KEY_NOTIFY, &mut hkey).is_err() {
                return;
            }
        }
        loop {
            let wait_res = unsafe {
                RegNotifyChangeKeyValue(hkey, false, REG_NOTIFY_CHANGE_LAST_SET, None, false)
            };
            if wait_res.is_err() {
                break;
            }
            // Brief settle for Windows to finish writing TranscodedWallpaper
            std::thread::sleep(std::time::Duration::from_millis(350));
            let next_fp = current_wallpaper_fingerprint();
            if !next_fp.is_empty() && next_fp != last_fp {
                last_fp = next_fp;
                on_change();
            }
        }
        unsafe {
            let _ = RegCloseKey(hkey);
        }
    });
}

#[cfg(not(windows))]
pub fn start_wallpaper_watcher<F>(_on_change: F)
where
    F: Fn() + Send + Sync + 'static,
{
}

/// Acquires a per-user Windows named mutex so Kagami never spawns duplicate instances.
/// Returns `Some(guard)` if this is the primary instance, or `None` if Kagami is already running.
#[cfg(windows)]
pub struct SingleInstanceGuard(isize);

#[cfg(windows)]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        unsafe extern "system" {
            fn CloseHandle(h_object: isize) -> i32;
        }
        if self.0 != 0 {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

#[cfg(windows)]
pub fn acquire_single_instance() -> Option<SingleInstanceGuard> {
    const ERROR_ALREADY_EXISTS: u32 = 183;
    unsafe extern "system" {
        fn CreateMutexW(
            lp_mutex_attributes: *const core::ffi::c_void,
            b_initial_owner: i32,
            lp_name: *const u16,
        ) -> isize;
        fn GetLastError() -> u32;
        fn CloseHandle(h_object: isize) -> i32;
    }
    let name: Vec<u16> = "Local\\KagamiSingleInstance\0".encode_utf16().collect();
    unsafe {
        let h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        if h == 0 {
            return Some(SingleInstanceGuard(0));
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(h);
            return None;
        }
        Some(SingleInstanceGuard(h))
    }
}

#[cfg(not(windows))]
pub struct SingleInstanceGuard;

#[cfg(not(windows))]
pub fn acquire_single_instance() -> Option<SingleInstanceGuard> {
    Some(SingleInstanceGuard)
}

/// Lists installed Nerd Fonts and popular monospace coding fonts on Windows via GDI
/// (`EnumFontFamiliesExW`), deduplicating weight variants (Thin/Light/Medium/SemiBold/ExtraBold).
#[cfg(windows)]
pub fn list_installed_nerd_fonts() -> Vec<String> {
    use std::collections::BTreeSet;
    use windows::Win32::Graphics::Gdi::{
        DEFAULT_CHARSET, EnumFontFamiliesExW, GetDC, LOGFONTW, ReleaseDC, TEXTMETRICW,
    };

    unsafe extern "system" fn enum_font_cb(
        lpelfe: *const LOGFONTW,
        _lpntme: *const TEXTMETRICW,
        _font_type: u32,
        lparam: LPARAM,
    ) -> i32 {
        let set = unsafe { &mut *(lparam.0 as *mut BTreeSet<String>) };
        let lf = unsafe { &*lpelfe };
        let len = lf
            .lfFaceName
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(lf.lfFaceName.len());
        let name = String::from_utf16_lossy(&lf.lfFaceName[..len]).trim().to_string();
        if name.is_empty() || name.starts_with('@') {
            return 1;
        }
        let lower = name.to_ascii_lowercase();
        let is_nerd_or_mono = lower.contains("nerd")
            || lower.ends_with(" nf")
            || lower.ends_with(" nfp")
            || lower.ends_with(" nfm")
            || lower.contains(" nf ")
            || lower.contains(" nfp ")
            || lower.contains(" nfm ")
            || lower.contains("jetbrains")
            || lower.contains("cascadia")
            || lower.contains("caskaydia")
            || lower.contains("fira")
            || lower.contains("hack")
            || lower.contains("meslo")
            || lower.contains("iosevka")
            || lower.contains("space mono");
        if !is_nerd_or_mono {
            return 1;
        }
        // Skip weight sub-families so the picker stays clean
        let is_subweight = [
            " thin",
            " extralight",
            " light",
            " semilight",
            " medium",
            " semibold",
            " extrabold",
            " black",
            " heavy",
        ]
        .iter()
        .any(|s| lower.ends_with(s));
        if !is_subweight {
            set.insert(name);
        }
        1
    }

    let mut found = BTreeSet::new();
    unsafe {
        let hdc = GetDC(HWND::default());
        if !hdc.0.is_null() {
            let lf = LOGFONTW {
                lfCharSet: DEFAULT_CHARSET,
                ..Default::default()
            };
            EnumFontFamiliesExW(
                hdc,
                &lf,
                Some(enum_font_cb),
                LPARAM(&mut found as *mut BTreeSet<String> as isize),
                0,
            );
            ReleaseDC(HWND::default(), hdc);
        }
    }

    // Sort Nerd Fonts first, then other monospace fonts alphabetically
    let mut list: Vec<String> = found.into_iter().collect();
    list.sort_by(|a, b| {
        let is_nf = |s: &str| {
            let l = s.to_ascii_lowercase();
            l.contains("nerd") || l.ends_with(" nf") || l.ends_with(" nfp") || l.ends_with(" nfm")
        };
        is_nf(b).cmp(&is_nf(a)).then_with(|| a.cmp(b))
    });
    list
}

#[cfg(not(windows))]
pub fn list_installed_nerd_fonts() -> Vec<String> {
    Vec::new()
}

#[derive(Debug, Clone, Serialize)]
pub struct OpenWindowEntry {
    pub hwnd: isize,
    pub title: String,
    pub process: String,
    pub minimized: bool,
}

#[cfg(windows)]
fn process_name_for_pid(pid: u32) -> String {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn QueryFullProcessImageNameW(
            h_proc: isize,
            flags: u32,
            exe_name: *mut u16,
            size: *mut u32,
        ) -> i32;
        fn CloseHandle(h_object: isize) -> i32;
    }
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h == 0 {
            return String::new();
        }
        let mut buf = [0u16; 520];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
        let _ = CloseHandle(h);
        if ok == 0 || len == 0 {
            return String::new();
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        std::path::Path::new(&full)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string()
    }
}

/// Lists all visible top-level user application windows (excluding Kagami, tool windows,
/// shell windows, and cloaked UWP background windows) for the Spotlight Window Switcher.
#[cfg(windows)]
pub fn list_open_windows() -> Vec<OpenWindowEntry> {
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmGetWindowAttribute(
            hwnd: *mut core::ffi::c_void,
            dw_attribute: u32,
            pv_attribute: *mut core::ffi::c_void,
            cb_attribute: u32,
        ) -> i32;
    }
    const DWMWA_CLOAKED: u32 = 14;
    let own_pid = std::process::id();

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = unsafe { &mut *(lparam.0 as *mut (u32, Vec<OpenWindowEntry>)) };
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() {
                return BOOL(1);
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 || pid == ctx.0 {
                return BOOL(1);
            }
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
            if (ex & WS_EX_TOOLWINDOW.0 as i32) != 0 && (ex & WS_EX_APPWINDOW.0 as i32) == 0 {
                return BOOL(1);
            }
            let mut cloaked: u32 = 0;
            if DwmGetWindowAttribute(
                hwnd.0,
                DWMWA_CLOAKED,
                &mut cloaked as *mut u32 as *mut core::ffi::c_void,
                std::mem::size_of::<u32>() as u32,
            ) == 0
                && cloaked != 0
            {
                return BOOL(1);
            }
            let mut title_buf = [0u16; 256];
            let tlen = windows::Win32::UI::WindowsAndMessaging::GetWindowTextW(hwnd, &mut title_buf);
            if tlen <= 0 {
                return BOOL(1);
            }
            let title = String::from_utf16_lossy(&title_buf[..tlen as usize])
                .trim()
                .to_string();
            if title.is_empty() || title == "Program Manager" {
                return BOOL(1);
            }
            let mut cls_buf = [0u16; 128];
            let clen =
                windows::Win32::UI::WindowsAndMessaging::GetClassNameW(hwnd, &mut cls_buf);
            if clen > 0 {
                let cls = String::from_utf16_lossy(&cls_buf[..clen as usize]);
                if matches!(
                    cls.as_str(),
                    "Progman"
                        | "WorkerW"
                        | "Shell_TrayWnd"
                        | "Shell_SecondaryTrayWnd"
                        | "Windows.UI.Core.CoreWindow"
                        | "ApplicationManager_DesktopShellWindow"
                ) {
                    return BOOL(1);
                }
            }
            let process = process_name_for_pid(pid);
            ctx.1.push(OpenWindowEntry {
                hwnd: hwnd.0 as isize,
                title,
                process,
                minimized: IsIconic(hwnd).as_bool(),
            });
        }
        BOOL(1)
    }

    let mut ctx = (own_pid, Vec::new());
    unsafe {
        let _ = EnumWindows(
            Some(enum_cb),
            LPARAM(&mut ctx as *mut (u32, Vec<OpenWindowEntry>) as isize),
        );
    }
    ctx.1
}

#[cfg(not(windows))]
pub fn list_open_windows() -> Vec<OpenWindowEntry> {
    Vec::new()
}

/// Restores (if minimized) and focuses a top-level application window by its HWND.
#[cfg(windows)]
pub fn focus_open_window(hwnd_raw: isize) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::SW_RESTORE;
    if hwnd_raw == 0 {
        return false;
    }
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe {
        if !IsWindow(hwnd).as_bool() {
            return false;
        }
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        force_foreground_window(hwnd_raw);
    }
    true
}

#[cfg(not(windows))]
pub fn focus_open_window(_hwnd_raw: isize) -> bool {
    false
}

/// Returns the active foreground window's title & process name (ignoring Kagami itself)
/// for the minimalist Status Pill widget.
#[cfg(windows)]
pub fn active_window_info() -> Option<(String, String)> {
    let fg = unsafe { GetForegroundWindow() };
    if fg.0.is_null() {
        return None;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(fg, Some(&mut pid)) };
    if pid == 0 || pid == std::process::id() {
        return None;
    }
    let mut buf = [0u16; 256];
    let len = unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowTextW(fg, &mut buf) };
    if len <= 0 {
        return None;
    }
    let title = String::from_utf16_lossy(&buf[..len as usize]).trim().to_string();
    if title.is_empty() || title == "Program Manager" {
        return None;
    }
    Some((title, process_name_for_pid(pid)))
}

#[cfg(not(windows))]
pub fn active_window_info() -> Option<(String, String)> {
    None
}

#[derive(Debug, Clone, Serialize)]
pub struct ClipboardEntry {
    pub id: u64,
    pub text: String,
    pub preview: String,
    pub chars: usize,
}

#[cfg(windows)]
static CLIPBOARD_HISTORY: OnceLock<Mutex<Vec<ClipboardEntry>>> = OnceLock::new();

#[cfg(windows)]
fn clipboard_store() -> &'static Mutex<Vec<ClipboardEntry>> {
    CLIPBOARD_HISTORY.get_or_init(|| Mutex::new(Vec::new()))
}

#[cfg(windows)]
fn read_clipboard_unicode_text() -> Option<String> {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn OpenClipboard(hwnd: *mut core::ffi::c_void) -> i32;
        fn CloseClipboard() -> i32;
        fn GetClipboardData(format: u32) -> *mut core::ffi::c_void;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalLock(hmem: *mut core::ffi::c_void) -> *mut u16;
        fn GlobalUnlock(hmem: *mut core::ffi::c_void) -> i32;
        fn GlobalSize(hmem: *mut core::ffi::c_void) -> usize;
    }
    const CF_UNICODETEXT: u32 = 13;
    unsafe {
        if OpenClipboard(core::ptr::null_mut()) == 0 {
            return None;
        }
        let handle = GetClipboardData(CF_UNICODETEXT);
        let result = if !handle.is_null() {
            let max_u16 = (GlobalSize(handle) / 2).min(16_384);
            let ptr = GlobalLock(handle) as *const u16;
            let text = if !ptr.is_null() && max_u16 > 0 {
                let slice = core::slice::from_raw_parts(ptr, max_u16);
                let len = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
                Some(String::from_utf16_lossy(&slice[..len]))
            } else {
                None
            };
            let _ = GlobalUnlock(handle);
            text
        } else {
            None
        };
        let _ = CloseClipboard();
        result
    }
}

/// Copies UTF-8 text into the Windows clipboard cleanly (`CF_UNICODETEXT`).
#[cfg(windows)]
pub fn set_clipboard_text(text: &str) -> Result<(), String> {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn OpenClipboard(hwnd: *mut core::ffi::c_void) -> i32;
        fn EmptyClipboard() -> i32;
        fn SetClipboardData(format: u32, hmem: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
        fn CloseClipboard() -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> *mut core::ffi::c_void;
        fn GlobalLock(hmem: *mut core::ffi::c_void) -> *mut u16;
        fn GlobalUnlock(hmem: *mut core::ffi::c_void) -> i32;
        fn GlobalFree(hmem: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
    }
    const CF_UNICODETEXT: u32 = 13;
    const GMEM_MOVEABLE: u32 = 0x0002;

    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let byte_len = wide.len() * 2;
    unsafe {
        if OpenClipboard(core::ptr::null_mut()) == 0 {
            return Err("Zwischenablage ist aktuell belegt".into());
        }
        let _ = EmptyClipboard();
        let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
        if hmem.is_null() {
            let _ = CloseClipboard();
            return Err("Speicherallokation für Zwischenablage fehlgeschlagen".into());
        }
        let dst = GlobalLock(hmem);
        if dst.is_null() {
            let _ = GlobalFree(hmem);
            let _ = CloseClipboard();
            return Err("GlobalLock fehlgeschlagen".into());
        }
        core::ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
        let _ = GlobalUnlock(hmem);
        if SetClipboardData(CF_UNICODETEXT, hmem).is_null() {
            let _ = GlobalFree(hmem);
            let _ = CloseClipboard();
            return Err("SetClipboardData fehlgeschlagen".into());
        }
        let _ = CloseClipboard();
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn set_clipboard_text(_text: &str) -> Result<(), String> {
    Err("Nur unter Windows unterstützt".into())
}

/// Starts a zero-overhead in-memory clipboard history watcher (last 30 unique text snippets,
/// never written to disk) using `GetClipboardSequenceNumber()`.
#[cfg(windows)]
pub fn start_clipboard_watcher() {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetClipboardSequenceNumber() -> u32;
    }
    std::thread::spawn(|| {
        let mut last_seq = 0u32;
        let mut next_id = 1u64;
        loop {
            let seq = unsafe { GetClipboardSequenceNumber() };
            if seq != last_seq {
                last_seq = seq;
                if let Some(raw) = read_clipboard_unicode_text() {
                    let trimmed = raw.trim();
                    if !trimmed.is_empty() && trimmed.len() <= 32_768 {
                        let preview_one_line: String = trimmed
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ")
                            .chars()
                            .take(120)
                            .collect();
                        let chars = trimmed.chars().count();
                        if let Ok(mut list) = clipboard_store().lock() {
                            list.retain(|e| e.text != raw);
                            list.insert(
                                0,
                                ClipboardEntry {
                                    id: next_id,
                                    text: raw,
                                    preview: preview_one_line,
                                    chars,
                                },
                            );
                            next_id = next_id.wrapping_add(1);
                            if list.len() > 30 {
                                list.truncate(30);
                            }
                        }
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(550));
        }
    });
}

#[cfg(not(windows))]
pub fn start_clipboard_watcher() {}

#[cfg(windows)]
pub fn list_clipboard_history() -> Vec<ClipboardEntry> {
    clipboard_store()
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

#[cfg(not(windows))]
pub fn list_clipboard_history() -> Vec<ClipboardEntry> {
    Vec::new()
}

/// Toggles Windows Terminal's borderless Quake drop-down overlay (`wt.exe -w _quake`).
/// Falls back to `pwsh.exe` or `powershell.exe` if Windows Terminal is not installed.
#[cfg(windows)]
pub fn toggle_quake_terminal() -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let wt = Command::new("wt.exe")
        .args(["-w", "_quake"])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
    if wt.is_ok() {
        return Ok(());
    }
    Command::new("pwsh.exe")
        .spawn()
        .or_else(|_| Command::new("powershell.exe").spawn())
        .map(|_| ())
        .map_err(|e| format!("Terminal konnte nicht gestartet werden: {}", e))
}

#[cfg(not(windows))]
pub fn toggle_quake_terminal() -> Result<(), String> {
    Err("Nur unter Windows unterstützt".into())
}

#[derive(Debug, Clone, Serialize)]
pub struct AudioDeviceEntry {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

/// Enumerates all active Windows audio output (render) devices using native Core Audio COM.
#[cfg(windows)]
pub fn list_audio_output_devices() -> Vec<AudioDeviceEntry> {
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::{
        DEVICE_STATE_ACTIVE, IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender,
    };
    use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
        CoUninitialize, STGM_READ,
    };

    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let should_uninit = hr.is_ok();

        let mut out = Vec::new();
        let res = (|| -> windows::core::Result<()> {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;

            let default_id = enumerator
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .ok()
                .and_then(|dev| dev.GetId().ok())
                .and_then(|pw| {
                    let s = pw.to_string().ok();
                    CoTaskMemFree(Some(pw.0 as *const core::ffi::c_void));
                    s
                })
                .unwrap_or_default();

            let collection = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            let count = collection.GetCount()?;
            for idx in 0..count {
                let Ok(dev) = collection.Item(idx) else {
                    continue;
                };
                let Ok(pw_id) = dev.GetId() else {
                    continue;
                };
                let id = pw_id.to_string().unwrap_or_default();
                CoTaskMemFree(Some(pw_id.0 as *const core::ffi::c_void));
                if id.is_empty() {
                    continue;
                }

                let mut friendly = String::new();
                if let Ok(store) = dev.OpenPropertyStore(STGM_READ)
                    && let Ok(pv) = store.GetValue(&PKEY_Device_FriendlyName)
                        && let Ok(pw_name) = PropVariantToStringAlloc(&pv) {
                            friendly = pw_name.to_string().unwrap_or_default();
                            CoTaskMemFree(Some(pw_name.0 as *const core::ffi::c_void));
                        }
                if friendly.trim().is_empty() {
                    friendly = format!("Ausgabegerät {}", idx + 1);
                }

                out.push(AudioDeviceEntry {
                    is_default: id == default_id,
                    id,
                    name: friendly,
                });
            }
            Ok(())
        })();
        let _ = res;

        if should_uninit {
            CoUninitialize();
        }
        // Put current default device first, then sort alphabetically
        out.sort_by(|a, b| {
            b.is_default
                .cmp(&a.is_default)
                .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
        });
        out
    }
}

#[cfg(not(windows))]
pub fn list_audio_output_devices() -> Vec<AudioDeviceEntry> {
    Vec::new()
}

/// Switches the Windows default audio output device across Console, Multimedia & Communications
/// roles via the native `IPolicyConfig` COM interface (instant, zero external dependencies).
#[cfg(windows)]
pub fn set_default_audio_device(device_id: &str) -> Result<(), String> {
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    };
    use windows::core::{GUID, HRESULT, IUnknown, Interface};

    let trimmed = device_id.trim();
    if trimmed.is_empty() || trimmed.len() > 512 || trimmed.chars().any(|c| c.is_control()) {
        return Err("Ungültige Audio-Geräte-ID".into());
    }

    // PolicyConfigClient CLSID & IPolicyConfig IID (Windows 7 / 10 / 11)
    const CLSID_POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    const IID_IPOLICY_CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);

    #[derive(Clone)]
    #[repr(transparent)]
    struct PolicyConfig(IUnknown);

    #[repr(C)]
    struct PolicyConfigVtbl {
        base: windows::core::IUnknown_Vtbl,
        _slots: [usize; 10], // slots 3..=12
        set_default_endpoint: unsafe extern "system" fn(
            this: *mut core::ffi::c_void,
            wsz_device_id: *const u16,
            role: u32,
        ) -> HRESULT,
    }

    unsafe impl Interface for PolicyConfig {
        type Vtable = PolicyConfigVtbl;
        const IID: GUID = IID_IPOLICY_CONFIG;
    }

    let wide: Vec<u16> = trimmed.encode_utf16().chain(std::iter::once(0)).collect();

    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let should_uninit = hr.is_ok();

        let result = (|| -> Result<(), String> {
            let cfg: PolicyConfig = CoCreateInstance(&CLSID_POLICY_CONFIG, None, CLSCTX_ALL)
                .map_err(|e| format!("PolicyConfig COM nicht verfügbar: {}", e))?;
            let raw = cfg.as_raw();
            let vtbl = *(raw as *const *const PolicyConfigVtbl);
            // Roles: 0 = eConsole, 1 = eMultimedia, 2 = eCommunications
            for role in 0u32..=2u32 {
                let r = ((*vtbl).set_default_endpoint)(raw, wide.as_ptr(), role);
                if r.is_err() {
                    return Err(format!("SetDefaultEndpoint (role {}) fehlgeschlagen: {:?}", role, r));
                }
            }
            Ok(())
        })();

        if should_uninit {
            CoUninitialize();
        }
        result
    }
}

#[cfg(not(windows))]
pub fn set_default_audio_device(_device_id: &str) -> Result<(), String> {
    Err("Nur unter Windows unterstützt".into())
}

// ---------------------------------------------------------------------------
// Core Audio Master Volume (IAudioEndpointVolume) + Delta Watcher for SwayOSD
// ---------------------------------------------------------------------------

#[cfg(windows)]
fn with_endpoint_volume<T, F>(f: F) -> Option<T>
where
    F: FnOnce(&windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume) -> Option<T>,
{
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender};
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    };

    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let should_uninit = hr.is_ok();
        let out = (|| -> Option<T> {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let dev = enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
            let ep: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None).ok()?;
            f(&ep)
        })();
        if should_uninit {
            CoUninitialize();
        }
        out
    }
}

#[cfg(windows)]
pub fn get_master_volume() -> Option<(f32, bool)> {
    with_endpoint_volume(|ep| unsafe {
        let vol = ep.GetMasterVolumeLevelScalar().ok()?;
        let muted = ep.GetMute().ok()?.as_bool();
        Some((vol.clamp(0.0, 1.0), muted))
    })
}

#[cfg(not(windows))]
pub fn get_master_volume() -> Option<(f32, bool)> {
    None
}

#[cfg(windows)]
pub fn step_master_volume(delta: f32) -> Option<(f32, bool)> {
    OSD_LAST_SELF_VOL_MS.store(now_epoch_ms(), std::sync::atomic::Ordering::SeqCst);
    with_endpoint_volume(|ep| unsafe {
        let cur = ep.GetMasterVolumeLevelScalar().ok()?;
        let next = (cur + delta).clamp(0.0, 1.0);
        // Snap cleanly to exact 2% step multiples for crisp percentage display
        let snapped = (next * 50.0).round() / 50.0;
        let _ = ep.SetMasterVolumeLevelScalar(snapped, core::ptr::null());
        let mut muted = ep.GetMute().ok().map(|b| b.as_bool()).unwrap_or(false);
        if delta > 0.0 && muted {
            let _ = ep.SetMute(false, core::ptr::null());
            muted = false;
        }
        OSD_LAST_SELF_VOL_MS.store(now_epoch_ms(), std::sync::atomic::Ordering::SeqCst);
        Some((snapped, muted))
    })
}

#[cfg(not(windows))]
pub fn step_master_volume(_delta: f32) -> Option<(f32, bool)> {
    None
}

#[cfg(windows)]
pub fn toggle_master_mute() -> Option<(f32, bool)> {
    OSD_LAST_SELF_VOL_MS.store(now_epoch_ms(), std::sync::atomic::Ordering::SeqCst);
    with_endpoint_volume(|ep| unsafe {
        let cur_muted = ep.GetMute().ok()?.as_bool();
        let next_muted = !cur_muted;
        let _ = ep.SetMute(next_muted, core::ptr::null());
        let vol = ep.GetMasterVolumeLevelScalar().ok().unwrap_or(0.0).clamp(0.0, 1.0);
        OSD_LAST_SELF_VOL_MS.store(now_epoch_ms(), std::sync::atomic::Ordering::SeqCst);
        Some((vol, next_muted))
    })
}

#[cfg(not(windows))]
pub fn toggle_master_mute() -> Option<(f32, bool)> {
    None
}

/// Watches for external master volume changes (e.g., USB headset dials or Windows Volume Mixer)
/// so the Kagami Glass OSD appears even when changes did not come from keyboard media keys.
#[cfg(windows)]
pub fn start_external_volume_watcher<F>(on_change: F)
where
    F: Fn(f32, bool) + Send + 'static,
{
    std::thread::spawn(move || {
        let mut last: Option<(i32, bool)> = get_master_volume().map(|(v, m)| ((v * 100.0).round() as i32, m));
        loop {
            std::thread::sleep(std::time::Duration::from_millis(120));
            if !OSD_ENABLED.load(std::sync::atomic::Ordering::Relaxed) {
                last = get_master_volume().map(|(v, m)| ((v * 100.0).round() as i32, m));
                continue;
            }
            let Some((vol, muted)) = get_master_volume() else {
                continue;
            };
            let pct = (vol * 100.0).round() as i32;
            let cur = (pct, muted);
            if last != Some(cur) {
                last = Some(cur);
                let age = now_epoch_ms().saturating_sub(
                    OSD_LAST_SELF_VOL_MS.load(std::sync::atomic::Ordering::SeqCst),
                );
                if age > 260 {
                    on_change(vol, muted);
                }
            }
        }
    });
}

#[cfg(not(windows))]
pub fn start_external_volume_watcher<F>(_on_change: F)
where
    F: Fn(f32, bool) + Send + 'static,
{
}

// ---------------------------------------------------------------------------
// Click-Through, No-Activate, Topmost Glass OSD Window Helpers
// ---------------------------------------------------------------------------

#[cfg(windows)]
pub fn configure_osd_window(hwnd_raw: isize, light: bool) {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongW, SWP_FRAMECHANGED, SetWindowLongW, WS_EX_NOACTIVATE, WS_EX_TOPMOST,
    };
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe {
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
        let new_ex = (ex & !(WS_EX_APPWINDOW.0 as i32))
            | (WS_EX_TOOLWINDOW.0 as i32)
            | (WS_EX_NOACTIVATE.0 as i32)
            | (WS_EX_TRANSPARENT.0 as i32)
            | (WS_EX_LAYERED.0 as i32)
            | (WS_EX_TOPMOST.0 as i32);
        let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, new_ex);
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
    enable_glass_blur(hwnd_raw);
    set_glass_blur_tone(hwnd_raw, light);
}

#[cfg(not(windows))]
pub fn configure_osd_window(_hwnd_raw: isize, _light: bool) {}

/// Positions and displays the OSD glass pill at bottom-center of the monitor under the mouse
/// cursor WITHOUT ever stealing keyboard focus (`SWP_NOACTIVATE`).
#[cfg(windows)]
pub fn show_osd_window_no_activate(hwnd_raw: isize, width_px: i32, height_px: i32) {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::SWP_SHOWWINDOW;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetCursorPos(pt: *mut POINT) -> i32;
    }
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    let mut pt = POINT { x: 0, y: 0 };
    unsafe {
        let _ = GetCursorPos(&mut pt);
    }
    let monitors = list_monitors();
    let mon = monitors
        .iter()
        .find(|m| {
            pt.x >= m.x
                && pt.x < m.x + m.width as i32
                && pt.y >= m.y
                && pt.y < m.y + m.height as i32
        })
        .or_else(|| monitors.iter().find(|m| m.is_primary))
        .or_else(|| monitors.first());

    let (x, y) = if let Some(m) = mon {
        let cx = m.x + (m.width as i32 - width_px) / 2;
        let cy = m.y + m.height as i32 - height_px - 68;
        (cx, cy)
    } else {
        (800, 920)
    };

    unsafe {
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            x,
            y,
            width_px,
            height_px,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

#[cfg(not(windows))]
pub fn show_osd_window_no_activate(_hwnd_raw: isize, _width_px: i32, _height_px: i32) {}

/// Permanently sets Windows 11's reused `XamlExplorerHostIslandWindow` volume flyout to
/// `LWA_ALPHA = 0` (zero-frame flicker suppression) when `suppressed == true`, and cleanly
/// restores `LWA_ALPHA = 255` when `suppressed == false` or when Kagami exits.
#[cfg(windows)]
pub fn set_windows_volume_osd_suppressed(suppressed: bool) {
    use windows::Win32::Foundation::{COLORREF, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, GetWindowLongW, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
        IsWindowVisible, LWA_ALPHA, SW_HIDE, SetLayeredWindowAttributes, SetWindowLongW,
        ShowWindow,
    };
    use windows::core::PCWSTR;

    let xaml_cls: Vec<u16> = "XamlExplorerHostIslandWindow\0".encode_utf16().collect();
    let native_cls: Vec<u16> = "NativeHWNDHost\0".encode_utf16().collect();
    let dui_cls: Vec<u16> = "DirectUIHWND\0".encode_utf16().collect();

    unsafe {
        let mut after = HWND::default();
        while let Ok(hwnd) = FindWindowExW(
            HWND::default(),
            after,
            PCWSTR(xaml_cls.as_ptr()),
            PCWSTR::null(),
        ) {
            if hwnd.is_invalid() {
                break;
            }
            after = hwnd;
            let mut title_buf = [0u16; 64];
            if GetWindowTextW(hwnd, &mut title_buf) != 0 {
                continue;
            }
            let mut rect = RECT::default();
            if GetWindowRect(hwnd, &mut rect).is_ok() {
                let w = rect.right - rect.left;
                let h = rect.bottom - rect.top;
                if (120..=440).contains(&w) && (32..=124).contains(&h) {
                    let mut pid = 0u32;
                    let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
                    if pid != std::process::id() {
                        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
                        if (ex & (WS_EX_LAYERED.0 as i32)) == 0 {
                            let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, ex | (WS_EX_LAYERED.0 as i32));
                        }
                        if suppressed {
                            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, LWA_ALPHA);
                            if IsWindowVisible(hwnd).as_bool() {
                                let _ = ShowWindow(hwnd, SW_HIDE);
                            }
                        } else {
                            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
                        }
                    }
                }
            }
        }

        if suppressed {
            let mut after_n = HWND::default();
            while let Ok(hwnd) = FindWindowExW(
                HWND::default(),
                after_n,
                PCWSTR(native_cls.as_ptr()),
                PCWSTR::null(),
            ) {
                if hwnd.is_invalid() {
                    break;
                }
                after_n = hwnd;
                if let Ok(child) = FindWindowExW(
                    hwnd,
                    HWND::default(),
                    PCWSTR(dui_cls.as_ptr()),
                    PCWSTR::null(),
                )
                    && !child.is_invalid() {
                        let _ = ShowWindow(hwnd, SW_HIDE);
                    }
            }
        }
    }
}

#[cfg(not(windows))]
pub fn set_windows_volume_osd_suppressed(_suppressed: bool) {}

#[cfg(windows)]
pub fn suppress_windows_volume_osd_once() {
    set_windows_volume_osd_suppressed(true);
}

/// Runs a brief 350ms suppression burst right after a volume/media trigger so even
/// HID-triggered Windows 11 volume flyouts are hidden immediately.
#[cfg(windows)]
pub fn suppress_windows_volume_osd_burst() {
    suppress_windows_volume_osd_once();
    std::thread::spawn(|| {
        for _ in 0..10 {
            std::thread::sleep(std::time::Duration::from_millis(35));
            suppress_windows_volume_osd_once();
        }
    });
}

#[cfg(not(windows))]
pub fn suppress_windows_volume_osd_burst() {}

// ---------------------------------------------------------------------------
// Native Windows File Dialogs for `.kagami-rice` Export / Import
// ---------------------------------------------------------------------------

#[cfg(windows)]
fn run_rice_file_dialog(save: bool, default_name: &str) -> Option<std::path::PathBuf> {
    #[repr(C)]
    struct OpenFileNameW {
        l_struct_size: u32,
        hwnd_owner: *mut core::ffi::c_void,
        h_instance: *mut core::ffi::c_void,
        lpstr_filter: *const u16,
        lpstr_custom_filter: *mut u16,
        n_max_cust_filter: u32,
        n_filter_index: u32,
        lpstr_file: *mut u16,
        n_max_file: u32,
        lpstr_file_title: *mut u16,
        n_max_file_title: u32,
        lpstr_initial_dir: *const u16,
        lpstr_title: *const u16,
        flags: u32,
        n_file_offset: u16,
        n_file_extension: u16,
        lpstr_def_ext: *const u16,
        l_cust_data: isize,
        lpfn_hook: *mut core::ffi::c_void,
        lp_template_name: *const u16,
        pv_reserved: *mut core::ffi::c_void,
        dw_reserved: u32,
        flags_ex: u32,
    }

    #[link(name = "comdlg32")]
    unsafe extern "system" {
        fn GetSaveFileNameW(ofn: *mut OpenFileNameW) -> i32;
        fn GetOpenFileNameW(ofn: *mut OpenFileNameW) -> i32;
    }

    const OFN_OVERWRITEPROMPT: u32 = 0x0000_0002;
    const OFN_NOCHANGEDIR: u32 = 0x0000_0008;
    const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
    const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
    const OFN_EXPLORER: u32 = 0x0008_0000;

    // Double-NUL terminated filter string
    let filter: Vec<u16> = "Kagami Rice Bundle (*.kagami-rice)\0*.kagami-rice\0Alle Dateien (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = if save {
        "Kagami Rice Bundle exportieren\0"
    } else {
        "Kagami Rice Bundle importieren\0"
    }
    .encode_utf16()
    .collect();
    let def_ext: Vec<u16> = "kagami-rice\0".encode_utf16().collect();

    let mut file_buf = vec![0u16; 1024];
    if save && !default_name.is_empty() {
        for (i, u) in default_name.encode_utf16().take(file_buf.len() - 1).enumerate() {
            file_buf[i] = u;
        }
    }

    let mut ofn = OpenFileNameW {
        l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
        hwnd_owner: core::ptr::null_mut(),
        h_instance: core::ptr::null_mut(),
        lpstr_filter: filter.as_ptr(),
        lpstr_custom_filter: core::ptr::null_mut(),
        n_max_cust_filter: 0,
        n_filter_index: 1,
        lpstr_file: file_buf.as_mut_ptr(),
        n_max_file: file_buf.len() as u32,
        lpstr_file_title: core::ptr::null_mut(),
        n_max_file_title: 0,
        lpstr_initial_dir: core::ptr::null(),
        lpstr_title: title.as_ptr(),
        flags: if save {
            OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST | OFN_OVERWRITEPROMPT
        } else {
            OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST | OFN_FILEMUSTEXIST
        },
        n_file_offset: 0,
        n_file_extension: 0,
        lpstr_def_ext: def_ext.as_ptr(),
        l_cust_data: 0,
        lpfn_hook: core::ptr::null_mut(),
        lp_template_name: core::ptr::null(),
        pv_reserved: core::ptr::null_mut(),
        dw_reserved: 0,
        flags_ex: 0,
    };

    let ok = unsafe {
        if save {
            GetSaveFileNameW(&mut ofn) != 0
        } else {
            GetOpenFileNameW(&mut ofn) != 0
        }
    };
    if !ok {
        return None;
    }
    let end = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
    let path_str = String::from_utf16_lossy(&file_buf[..end]);
    if path_str.trim().is_empty() {
        None
    } else {
        Some(std::path::PathBuf::from(path_str))
    }
}

#[cfg(windows)]
pub fn pick_save_rice_path(default_name: &str) -> Option<std::path::PathBuf> {
    run_rice_file_dialog(true, default_name)
}

#[cfg(not(windows))]
pub fn pick_save_rice_path(_default_name: &str) -> Option<std::path::PathBuf> {
    None
}

#[cfg(windows)]
pub fn pick_open_rice_path() -> Option<std::path::PathBuf> {
    run_rice_file_dialog(false, "")
}

#[cfg(not(windows))]
pub fn pick_open_rice_path() -> Option<std::path::PathBuf> {
    None
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn core_audio_reads_master_volume_and_output_devices() {
        let devices = list_audio_output_devices();
        // On a Windows desktop with audio outputs, verify valid scalar range if an endpoint exists
        if !devices.is_empty() {
            let (vol, _muted) = get_master_volume().expect("master volume should be readable");
            assert!((0.0..=1.0).contains(&vol), "volume out of range: {}", vol);
        }
    }
}
