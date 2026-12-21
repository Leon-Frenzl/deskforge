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
    GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, HWND_TOP, IsIconic, IsWindow,
    IsWindowVisible, LWA_ALPHA, SM_CXSCREEN, SM_CYSCREEN, SW_HIDE, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow,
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
        if let Some(pm) = progman {
            if FindWindowExW(pm, None, w!("SHELLDLL_DefView"), None)
                .map(|h| !h.0.is_null())
                .unwrap_or(false)
            {
                return Some(pm);
            }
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
    } else if msg == WM_EXITSIZEMOVE {
        if let Some(slot) = ON_DRAG_END.get() {
            if let Ok(guard) = slot.lock() {
                if let Some(cb) = guard.as_ref() {
                    cb(hwnd.0 as isize);
                }
            }
        }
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
    let name_len = info
        .szDevice
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(info.szDevice.len());
    let device = String::from_utf16_lossy(&info.szDevice[..name_len]);

    Some(MonitorRect {
        index,
        name: if is_primary {
            format!("Monitor {} (Haupt)", index + 1)
        } else if device.is_empty() {
            format!("Monitor {}", index + 1)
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
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    };
    use windows::Win32::UI::Shell::{DesktopWallpaper, IDesktopWallpaper};
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };

    // Try per-monitor IDesktopWallpaper COM API first
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        if let Ok(dw) = CoCreateInstance::<_, IDesktopWallpaper>(&DesktopWallpaper, None, CLSCTX_ALL)
        {
            if let Ok(count) = dw.GetMonitorDevicePathCount() {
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

#[cfg(windows)]
static TASKBAR_HIDE_DESIRED: AtomicBool = AtomicBool::new(false);

#[cfg(windows)]
fn apply_taskbar_visibility(visible: bool, only_if_needed: bool) {
    let cmd = if visible { SW_SHOWNOACTIVATE } else { SW_HIDE };
    unsafe {
        if let Ok(tray) = FindWindowW(w!("Shell_TrayWnd"), None) {
            if !tray.0.is_null() {
                if !only_if_needed || IsWindowVisible(tray).as_bool() != visible {
                    let _ = ShowWindow(tray, cmd);
                }
            }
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
/// Uses `SW_SHOWNOACTIVATE` when showing so it never steals keyboard focus from DeskForge.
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
static ON_SOLO_WIN_KEY: OnceLock<Box<dyn Fn() + Send + Sync + 'static>> = OnceLock::new();
#[cfg(windows)]
static WIN_KEY_DOWN: AtomicBool = AtomicBool::new(false);
#[cfg(windows)]
static WIN_COMBO_USED: AtomicBool = AtomicBool::new(false);
#[cfg(windows)]
static WIN_DOWN_VK: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x5B);

/// Installs a low-level keyboard hook that completely absorbs a solo Windows-key tap
/// (while `hide_taskbar` is active) so Windows Start Menu / Search NEVER receive it,
/// and instead opens/closes the DeskForge App-Launcher.
/// If any other key is pressed while Win is held (`Win+Shift+S`, `Win+V`, `Win+E`, `Win+L`, ...),
/// the deferred `Win DOWN` is immediately replayed before that key so all `Win+<Key>` combos work.
#[cfg(windows)]
pub fn start_win_key_interceptor<F>(on_solo_win: F)
where
    F: Fn() + Send + Sync + 'static,
{
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, SendInput, VIRTUAL_KEY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, KBDLLHOOKSTRUCT, SetWindowsHookExW, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP,
        WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    let _ = ON_SOLO_WIN_KEY.set(Box::new(on_solo_win));

    unsafe extern "system" fn ll_keyboard_proc(
        code: i32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if code >= 0 && TASKBAR_HIDE_DESIRED.load(Ordering::Relaxed) && lparam.0 != 0 {
            let kb = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
            const DESKFORGE_INJECT_TAG: usize = 0xDF00_7777;
            if kb.dwExtraInfo == DESKFORGE_INJECT_TAG {
                return unsafe { CallNextHookEx(None, code, wparam, lparam) };
            }
            let vk = kb.vkCode;
            let msg = wparam.0 as u32;
            let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
            let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
            const VK_LWIN: u32 = 0x5B;
            const VK_RWIN: u32 = 0x5C;

            if vk == VK_LWIN || vk == VK_RWIN {
                if is_down {
                    if !WIN_KEY_DOWN.swap(true, Ordering::SeqCst) {
                        WIN_COMBO_USED.store(false, Ordering::SeqCst);
                        WIN_DOWN_VK.store(vk, Ordering::SeqCst);
                    }
                    // Absorb Win-DOWN until we know whether it's a solo tap or a Win+combo
                    return LRESULT(1);
                } else if is_up {
                    let was_down = WIN_KEY_DOWN.swap(false, Ordering::SeqCst);
                    let had_combo = WIN_COMBO_USED.swap(false, Ordering::SeqCst);
                    if was_down && !had_combo {
                        // Solo Win tap: Windows never saw Win-DOWN, and we absorb Win-UP too!
                        if let Some(cb) = ON_SOLO_WIN_KEY.get() {
                            cb();
                        }
                        return LRESULT(1);
                    }
                    // If a combo was used, Win-DOWN was already replayed, so let Win-UP pass through!
                }
            } else if is_down && WIN_KEY_DOWN.load(Ordering::Relaxed) {
                if !WIN_COMBO_USED.swap(true, Ordering::SeqCst) {
                    // First companion key pressed while Win is held: replay deferred Win-DOWN now
                    let win_vk = WIN_DOWN_VK.load(Ordering::Relaxed) as u16;
                    let win_scan: u16 = if win_vk == VK_LWIN as u16 { 0x5B } else { 0x5C };
                    let input = [INPUT {
                        r#type: INPUT_KEYBOARD,
                        Anonymous: INPUT_0 {
                            ki: KEYBDINPUT {
                                wVk: VIRTUAL_KEY(win_vk),
                                wScan: win_scan,
                                dwFlags: KEYEVENTF_EXTENDEDKEY,
                                dwExtraInfo: DESKFORGE_INJECT_TAG,
                                ..Default::default()
                            },
                        },
                    }];
                    unsafe {
                        let _ = SendInput(&input, std::mem::size_of::<INPUT>() as i32);
                    }
                }
            }
        }
        unsafe { CallNextHookEx(None, code, wparam, lparam) }
    }

    // Install directly on the main UI thread (which runs tao's Win32 message pump)
    unsafe {
        let _ = SetWindowsHookExW(WH_KEYBOARD_LL, Some(ll_keyboard_proc), None, 0);
    }
}

#[cfg(not(windows))]
pub fn start_win_key_interceptor<F>(_on_solo_win: F)
where
    F: Fn() + Send + Sync + 'static,
{
}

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
    const DESKFORGE_INJECT_TAG: usize = 0xDF00_7777;
    let esc = [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(VK_ESCAPE),
                    wScan: 0x01,
                    dwExtraInfo: DESKFORGE_INJECT_TAG,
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
                    dwExtraInfo: DESKFORGE_INJECT_TAG,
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
            force_foreground_window(hwnd_raw);
        }
    }
}

#[cfg(not(windows))]
pub fn restore_foreground_hwnd(_hwnd_raw: isize) {}

/// Reliably brings a DeskForge overlay window (e.g. Spotlight) to the foreground and gives it
/// keyboard focus even when another process (like the Windows taskbar) currently holds focus.
#[cfg(windows)]
pub fn force_foreground_window(hwnd_raw: isize) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
        SendInput, VIRTUAL_KEY,
    };
    unsafe extern "system" {
        fn GetCurrentThreadId() -> u32;
        fn AttachThreadInput(id_attach: u32, id_attach_to: u32, f_attach: i32) -> i32;
    }

    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe {
        // Release Windows' foreground lock reliably (same pattern as PowerToys / Flow Launcher)
        const VK_MENU: u16 = 0x12;
        const DESKFORGE_INJECT_TAG: usize = 0xDF00_7777;
        let unlock = [
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(VK_MENU),
                        dwFlags: KEYEVENTF_EXTENDEDKEY,
                        dwExtraInfo: DESKFORGE_INJECT_TAG,
                        ..Default::default()
                    },
                },
            },
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(VK_MENU),
                        dwFlags: KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP,
                        dwExtraInfo: DESKFORGE_INJECT_TAG,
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

        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);

        if attached {
            AttachThreadInput(cur_tid, fg_tid, 0);
        }
    }
}

#[cfg(not(windows))]
pub fn force_foreground_window(_hwnd_raw: isize) {}

/// Enables native Windows 11 rounded corners and subtle translucent acrylic blur behind
/// a frameless transparent WebView2 window so it floats like a frosted glass HUD.
#[cfg(windows)]
pub fn enable_glass_blur(hwnd_raw: isize) {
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

        let user32 = GetModuleHandleA(b"user32.dll\0".as_ptr());
        if !user32.is_null() {
            let proc = GetProcAddress(user32, b"SetWindowCompositionAttribute\0".as_ptr());
            if !proc.is_null() {
                type SetWcaFn = unsafe extern "system" fn(
                    *mut core::ffi::c_void,
                    *mut WindowCompositionAttribData,
                ) -> i32;
                let set_wca: SetWcaFn = std::mem::transmute(proc);
                // ACCENT_ENABLE_ACRYLICBLURBEHIND (4) with subtle dark smoked glass tint
                let mut policy = AccentPolicy {
                    accent_state: 4,
                    accent_flags: 2,
                    gradient_color: 0x4812_0E0B,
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
/// and click-through so you can see and interact with your DeskForge widgets without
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
    if let Ok(mut store) = peek_store().lock() {
        if !store.is_empty() {
            restore_saved_windows(&mut store);
        }
    }
}

#[cfg(not(windows))]
pub fn toggle_desktop_peek() -> bool {
    false
}

#[cfg(not(windows))]
pub fn restore_desktop_peek() {}

/// RAII guard that ensures all peeked windows are always restored if DeskForge exits.
pub struct PeekGuard;

impl Drop for PeekGuard {
    fn drop(&mut self) {
        restore_desktop_peek();
    }
}

/// RAII guard that ensures the Windows taskbar is always restored when DeskForge exits.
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
