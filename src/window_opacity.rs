use crate::config::WindowOpacityRule;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Debug, Clone, Serialize)]
pub struct RunningAppProcess {
    pub process: String,
    pub sample_title: String,
}

#[derive(Debug, Clone)]
struct OpacityState {
    enabled: bool,
    rules: Vec<WindowOpacityRule>,
}

#[derive(Debug, Clone, Copy)]
struct TrackedWindow {
    had_layered: bool,
    last_alpha: u8,
}

static STATE: OnceLock<Arc<Mutex<OpacityState>>> = OnceLock::new();
static TRACKED: OnceLock<Mutex<HashMap<isize, TrackedWindow>>> = OnceLock::new();

fn state_store() -> &'static Arc<Mutex<OpacityState>> {
    STATE.get_or_init(|| {
        Arc::new(Mutex::new(OpacityState {
            enabled: true,
            rules: Vec::new(),
        }))
    })
}

fn tracked_store() -> &'static Mutex<HashMap<isize, TrackedWindow>> {
    TRACKED.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Normalizes a process name (e.g. "Code" or "C:\...\Code.exe" -> "code.exe").
pub fn normalize_process_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let base = trimmed
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(trimmed)
        .trim()
        .to_ascii_lowercase();
    if base.is_empty() {
        return String::new();
    }
    if base.ends_with(".exe") {
        base
    } else {
        format!("{}.exe", base)
    }
}

/// Converts a user opacity percentage (40..=100) into a Win32 `LWA_ALPHA` byte (102..=255).
pub fn opacity_percent_to_alpha(pct: u8) -> u8 {
    let clamped = pct.clamp(40, 100) as u16;
    ((clamped * 255 + 50) / 100).min(255) as u8
}

/// Browsers and internal Windows shell hosts excluded from window translucency.
pub fn is_excluded_process(proc_lower: &str) -> bool {
    matches!(
        proc_lower,
        "deskforge.exe"
            | "applicationframehost.exe"
            | "textinputhost.exe"
            | "searchhost.exe"
            | "startmenuexperiencehost.exe"
            | "shellexperiencehost.exe"
            | "lockapp.exe"
            | "systemsettings.exe"
            | "chrome.exe"
            | "msedge.exe"
            | "brave.exe"
            | "firefox.exe"
            | "zen.exe"
            | "opera.exe"
            | "vivaldi.exe"
            | "floorp.exe"
            | "librewolf.exe"
            | "waterfox.exe"
            | "arc.exe"
    )
}

/// Updates the active rule set and immediately reconciles all open windows.
pub fn update_rules(enabled: bool, rules: Vec<WindowOpacityRule>) {
    let normalized: Vec<WindowOpacityRule> = rules
        .into_iter()
        .filter_map(|mut r| {
            r.process = normalize_process_name(&r.process);
            if r.process.is_empty() || is_excluded_process(&r.process) {
                return None;
            }
            r.active_opacity = r.active_opacity.clamp(40, 100);
            r.inactive_opacity = r.inactive_opacity.clamp(40, 100);
            Some(r)
        })
        .collect();

    if let Ok(mut g) = state_store().lock() {
        g.enabled = enabled;
        g.rules = normalized;
    }
    if !enabled {
        restore_all_windows();
    } else {
        apply_pass_now();
    }
}

/// RAII guard that guarantees every modified window is restored to 100% opacity when DeskForge exits.
pub struct WindowOpacityGuard;

impl Drop for WindowOpacityGuard {
    fn drop(&mut self) {
        restore_all_windows();
    }
}

#[cfg(windows)]
fn query_process_exe_lower(pid: u32) -> Option<String> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn QueryFullProcessImageNameW(
            h_process: isize,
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
            return None;
        }
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0;
        let _ = CloseHandle(h);
        if !ok || len == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        Some(normalize_process_name(&full))
    }
}

#[cfg(windows)]
fn is_system_shell_class(cls: &str) -> bool {
    matches!(
        cls,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Windows.UI.Core.CoreWindow"
            | "XamlExplorerHostIslandWindow"
            | "NativeHWNDHost"
    )
}

#[cfg(windows)]
fn restore_single_window(hwnd_raw: isize, info: TrackedWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongW, IsWindow, LWA_ALPHA, SetLayeredWindowAttributes,
        SetWindowLongW, WS_EX_LAYERED,
    };
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe {
        if !IsWindow(hwnd).as_bool() {
            return;
        }
        let _ = SetLayeredWindowAttributes(hwnd, windows::Win32::Foundation::COLORREF(0), 255, LWA_ALPHA);
        if !info.had_layered {
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
            let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, ex & !(WS_EX_LAYERED.0 as i32));
        }
    }
}

#[cfg(windows)]
pub fn restore_all_windows() {
    let drained: Vec<(isize, TrackedWindow)> = match tracked_store().lock() {
        Ok(mut map) => map.drain().collect(),
        Err(_) => return,
    };
    for (hwnd_raw, info) in drained {
        restore_single_window(hwnd_raw, info);
    }
}

#[cfg(not(windows))]
pub fn restore_all_windows() {}

#[cfg(windows)]
pub fn apply_pass_now() {
    use windows::Win32::Foundation::{BOOL, COLORREF, HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GWL_EXSTYLE, GetClassNameW, GetForegroundWindow, GetWindowLongW,
        GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, LWA_ALPHA,
        SetLayeredWindowAttributes, SetWindowLongW, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
    };

    let (enabled, rules_map): (bool, HashMap<String, WindowOpacityRule>) = {
        let Ok(g) = state_store().lock() else {
            return;
        };
        let mut m = HashMap::new();
        for r in &g.rules {
            if r.enabled {
                m.insert(r.process.clone(), r.clone());
            }
        }
        (g.enabled, m)
    };

    if !enabled || rules_map.is_empty() {
        restore_all_windows();
        return;
    }

    struct Ctx {
        fg_hwnd: isize,
        self_pid: u32,
        rules: HashMap<String, WindowOpacityRule>,
        desired: HashMap<isize, u8>,
    }

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let ctx = &mut *(lparam.0 as *mut Ctx);
            if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                return BOOL(1);
            }
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
            if (ex & (WS_EX_TOOLWINDOW.0 as i32)) != 0 {
                return BOOL(1);
            }
            let mut pid = 0u32;
            let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 || pid == ctx.self_pid {
                return BOOL(1);
            }
            let mut cls_buf = [0u16; 96];
            let cls_len = GetClassNameW(hwnd, &mut cls_buf) as usize;
            if cls_len > 0 {
                let cls = String::from_utf16_lossy(&cls_buf[..cls_len]);
                if is_system_shell_class(&cls) {
                    return BOOL(1);
                }
            }
            let Some(proc_name) = query_process_exe_lower(pid) else {
                return BOOL(1);
            };
            let Some(rule) = ctx.rules.get(&proc_name) else {
                return BOOL(1);
            };
            let hwnd_raw = hwnd.0 as isize;
            let pct = if hwnd_raw == ctx.fg_hwnd {
                rule.active_opacity
            } else {
                rule.inactive_opacity
            };
            if pct < 100 {
                ctx.desired.insert(hwnd_raw, opacity_percent_to_alpha(pct));
            }
            BOOL(1)
        }
    }

    let fg = unsafe { GetForegroundWindow().0 as isize };
    let mut ctx = Ctx {
        fg_hwnd: fg,
        self_pid: std::process::id(),
        rules: rules_map,
        desired: HashMap::new(),
    };
    unsafe {
        let _ = EnumWindows(Some(enum_cb), LPARAM(&mut ctx as *mut Ctx as isize));
    }

    let Ok(mut tracked) = tracked_store().lock() else {
        return;
    };

    // 1. Restore windows that no longer match a rule, went fullscreen, or returned to 100%
    let to_restore: Vec<isize> = tracked
        .keys()
        .copied()
        .filter(|h| !ctx.desired.contains_key(h))
        .collect();
    for h in to_restore {
        if let Some(info) = tracked.remove(&h) {
            restore_single_window(h, info);
        }
    }

    // 2. Apply alpha only when changed
    for (hwnd_raw, target_alpha) in ctx.desired {
        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
        unsafe {
            if !IsWindow(hwnd).as_bool() {
                tracked.remove(&hwnd_raw);
                continue;
            }
            if let Some(entry) = tracked.get_mut(&hwnd_raw) {
                if entry.last_alpha != target_alpha {
                    let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), target_alpha, LWA_ALPHA);
                    entry.last_alpha = target_alpha;
                }
            } else {
                let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
                let had_layered = (ex & (WS_EX_LAYERED.0 as i32)) != 0;
                if !had_layered {
                    let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, ex | (WS_EX_LAYERED.0 as i32));
                    let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowPos(
                        hwnd,
                        HWND::default(),
                        0,
                        0,
                        0,
                        0,
                        windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE
                            | windows::Win32::UI::WindowsAndMessaging::SWP_NOSIZE
                            | windows::Win32::UI::WindowsAndMessaging::SWP_NOZORDER
                            | windows::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE
                            | windows::Win32::UI::WindowsAndMessaging::SWP_FRAMECHANGED,
                    );
                }
                if SetLayeredWindowAttributes(hwnd, COLORREF(0), target_alpha, LWA_ALPHA).is_ok() {
                    tracked.insert(
                        hwnd_raw,
                        TrackedWindow {
                            had_layered,
                            last_alpha: target_alpha,
                        },
                    );
                }
            }
        }
    }
}

#[cfg(not(windows))]
pub fn apply_pass_now() {}

/// Starts the low-overhead background reconciler (idles with zero Win32 work when no rules are active).
#[cfg(windows)]
pub fn start_watcher() {
    std::thread::spawn(|| loop {
        std::thread::sleep(std::time::Duration::from_millis(240));
        let has_active = state_store()
            .lock()
            .map(|g| g.enabled && g.rules.iter().any(|r| r.enabled))
            .unwrap_or(false);
        if has_active {
            apply_pass_now();
        }
    });
}

#[cfg(not(windows))]
pub fn start_watcher() {}

/// Returns a deduplicated list of currently open user application processes for 1-click rule creation.
#[cfg(windows)]
pub fn list_running_app_processes() -> Vec<RunningAppProcess> {
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GWL_EXSTYLE, GetClassNameW, GetWindowLongW, GetWindowTextW,
        GetWindowThreadProcessId, IsWindowVisible, WS_EX_TOOLWINDOW,
    };

    struct ListCtx {
        self_pid: u32,
        seen: HashSet<String>,
        out: Vec<RunningAppProcess>,
    }

    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let ctx = &mut *(lparam.0 as *mut ListCtx);
            if !IsWindowVisible(hwnd).as_bool() {
                return BOOL(1);
            }
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
            if (ex & (WS_EX_TOOLWINDOW.0 as i32)) != 0 {
                return BOOL(1);
            }
            let mut pid = 0u32;
            let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 || pid == ctx.self_pid {
                return BOOL(1);
            }
            let mut cls_buf = [0u16; 96];
            let cls_len = GetClassNameW(hwnd, &mut cls_buf) as usize;
            if cls_len > 0 {
                let cls = String::from_utf16_lossy(&cls_buf[..cls_len]);
                if is_system_shell_class(&cls) {
                    return BOOL(1);
                }
            }
            let mut title_buf = [0u16; 128];
            let title_len = GetWindowTextW(hwnd, &mut title_buf) as usize;
            if title_len == 0 {
                return BOOL(1);
            }
            let title = String::from_utf16_lossy(&title_buf[..title_len]);
            let Some(proc_name) = query_process_exe_lower(pid) else {
                return BOOL(1);
            };
            if is_excluded_process(&proc_name) {
                return BOOL(1);
            }
            if ctx.seen.insert(proc_name.clone()) {
                ctx.out.push(RunningAppProcess {
                    process: proc_name,
                    sample_title: title.chars().take(42).collect(),
                });
            }
            BOOL(1)
        }
    }

    let mut ctx = ListCtx {
        self_pid: std::process::id(),
        seen: HashSet::new(),
        out: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut ctx as *mut ListCtx as isize));
    }
    ctx.out.sort_by(|a, b| a.process.cmp(&b.process));
    ctx.out
}

#[cfg(not(windows))]
pub fn list_running_app_processes() -> Vec<RunningAppProcess> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_process_names_consistently() {
        assert_eq!(normalize_process_name("Code"), "code.exe");
        assert_eq!(normalize_process_name("  OBSIDIAN.EXE "), "obsidian.exe");
        assert_eq!(
            normalize_process_name(r"C:\Program Files\App\Discord.exe"),
            "discord.exe"
        );
        assert_eq!(normalize_process_name(""), "");
    }

    #[test]
    fn opacity_percent_clamps_and_maps_to_byte() {
        assert_eq!(opacity_percent_to_alpha(100), 255);
        assert_eq!(opacity_percent_to_alpha(80), 204);
        // Minimum safety floor 40% so windows can never become accidentally invisible
        assert_eq!(opacity_percent_to_alpha(5), opacity_percent_to_alpha(40));
    }
}
