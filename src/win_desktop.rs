#[cfg(windows)]
use std::sync::{Mutex, OnceLock};
#[cfg(windows)]
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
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

#[cfg(windows)]
const DESKTOP_PIN_SUBCLASS_ID: usize = 0xDF01;

#[cfg(windows)]
type DragEndCallback = Box<dyn Fn(isize) + Send + Sync + 'static>;

#[cfg(windows)]
static ON_DRAG_END: OnceLock<Mutex<Option<DragEndCallback>>> = OnceLock::new();

/// Registers a global callback fired whenever a pinned widget finishes a native drag (`WM_EXITSIZEMOVE`),
/// allowing clean grid snapping on mouse release without fighting the cursor mid-drag.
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

/// Finds the top-level desktop window (`Progman` or the `WorkerW` hosting `SHELLDLL_DefView`)
/// so widgets sit directly *above* the wallpaper and *below* all normal application windows.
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

/// Computes the `hwndInsertAfter` handle that places `hwnd` directly above the desktop wallpaper
/// and below all normal windows. Returns `None` if `hwnd` is already in that exact slot.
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

/// Subclass procedure keeping widget windows right above the desktop wallpaper
/// and behind all normal windows, and notifying on `WM_EXITSIZEMOVE` for grid snapping.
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

/// Pins a widget window behind all normal application windows (directly above the desktop wallpaper)
/// and hides it from Alt+Tab via `WS_EX_TOOLWINDOW`. Leaves `GWL_STYLE` and DWM untouched so
/// `tao`'s native frameless transparency works cleanly.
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

/// Returns the primary screen dimensions `(width, height)` in pixels.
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
