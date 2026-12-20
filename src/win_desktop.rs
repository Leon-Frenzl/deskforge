use serde::Serialize;
use std::path::PathBuf;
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
    FindWindowExW, FindWindowW, GW_HWNDPREV, GWL_EXSTYLE, GetSystemMetrics, GetWindow,
    GetWindowLongW, HWND_TOP, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SetWindowLongW, SetWindowPos, WINDOWPOS, WM_EXITSIZEMOVE, WM_WINDOWPOSCHANGING,
    WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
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
