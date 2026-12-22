use base64::Engine;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Serialize)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub subtitle: String,
    /// "app" | "system" | "power"
    pub kind: String,
    pub keywords: String,
    pub confirm: bool,
    pub uses: u32,
    pub low_priority: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_data_url: Option<String>,
    #[serde(skip_serializing)]
    pub target: LaunchTarget,
}

#[derive(Debug, Clone)]
pub enum LaunchTarget {
    ShellOpen(PathBuf),
    PowerShutdown,
    PowerReboot,
    PowerSleep,
    PowerLock,
    PowerLogout,
    SystemTaskMgr,
    SystemSettings,
    SystemExplorer,
    SystemYazi,
    SystemTerminal,
    InternalToggleTaskbar,
    InternalOpenDeskForge,
    InternalTogglePeek,
    InternalQuakeTerminal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchOutcome {
    Launched,
    ToggleTaskbar,
    OpenDeskForge,
    TogglePeek,
    ToggleQuakeTerminal,
}

pub struct AppIndex {
    usage_path: PathBuf,
    icon_cache_dir: PathBuf,
    usage: HashMap<String, u32>,
    entries: Vec<AppEntry>,
}

pub type SharedAppIndex = Arc<Mutex<AppIndex>>;

fn hash_id(input: &str) -> String {
    let mut h = DefaultHasher::new();
    input.hash(&mut h);
    format!("app:{:016x}", h.finish())
}

fn cache_file_name(id: &str) -> String {
    format!("{}.png", id.replace(':', "_"))
}

fn should_skip_shortcut(name_lower: &str) -> bool {
    const BLOCKED: &[&str] = &[
        "uninstall",
        "deinstall",
        "readme",
        "liesmich",
        "license",
        "lizenz",
        "manual",
        "documentation",
        "release notes",
        "changelog",
        "website",
        "visit ",
        "help",
        "hilfe",
    ];
    BLOCKED.iter().any(|needle| name_lower.contains(needle))
}

fn is_low_priority_app(name_lower: &str, folder_lower: &str) -> bool {
    const LOW_FOLDERS: &[&str] = &[
        "administrative tools",
        "windows administrative tools",
        "windows system",
        "windows accessories",
        "windows powershell",
        "accessibility",
        "system tools",
        "maintenance",
        "windows kits",
    ];
    if LOW_FOLDERS.iter().any(|f| folder_lower.contains(f)) {
        return true;
    }
    const LOW_NAMES: &[&str] = &[
        "active directory",
        "odbc data sources",
        "component services",
        "iscsi initiator",
        "event viewer",
        "performance monitor",
        "resource monitor",
        "recovery drive",
        "defragment",
        "disk cleanup",
        "character map",
        "narrator",
        "magnifier",
        "on-screen keyboard",
        "steps recorder",
        "windows fax",
        "windows media player legacy",
        "xps viewer",
    ];
    LOW_NAMES.iter().any(|n| name_lower.contains(n))
}

fn load_cached_icon(cache_dir: &Path, id: &str) -> Option<String> {
    let p = cache_dir.join(cache_file_name(id));
    let bytes = fs::read(&p).ok()?;
    if bytes.is_empty() {
        return None;
    }
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&bytes)
    ))
}

fn scan_start_menu_dir(
    dir: &Path,
    depth: usize,
    seen_names: &mut HashSet<String>,
    usage: &HashMap<String, u32>,
    icon_cache_dir: &Path,
    out: &mut Vec<AppEntry>,
) {
    if depth > 4 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            scan_start_menu_dir(&path, depth + 1, seen_names, usage, icon_cache_dir, out);
            continue;
        }
        if !ft.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext != "lnk" && ext != "url" {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let name = stem.trim();
        if name.is_empty() {
            continue;
        }
        let key = name.to_ascii_lowercase();
        if should_skip_shortcut(&key) || !seen_names.insert(key.clone()) {
            continue;
        }

        let folder_hint = path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.eq_ignore_ascii_case("Programs"))
            .unwrap_or_else(|| "App".to_string());
        let folder_lower = folder_hint.to_ascii_lowercase();

        let id = hash_id(&path.to_string_lossy().to_ascii_lowercase());
        let uses = *usage.get(&id).unwrap_or(&0);
        let low_priority = is_low_priority_app(&key, &folder_lower);
        let icon_data_url = load_cached_icon(icon_cache_dir, &id);

        out.push(AppEntry {
            id,
            name: name.to_string(),
            subtitle: folder_hint,
            kind: "app".to_string(),
            keywords: format!("{} {}", key, folder_lower),
            confirm: false,
            uses,
            low_priority,
            icon_data_url,
            target: LaunchTarget::ShellOpen(path),
        });
    }
}

fn builtin_entries(usage: &HashMap<String, u32>) -> Vec<AppEntry> {
    let mut items = vec![
        AppEntry {
            id: "sys:lock".into(),
            name: "Bildschirm sperren".into(),
            subtitle: "Power · Sofort sperren".into(),
            kind: "power".into(),
            keywords: "lock sperren bildschirm screen".into(),
            confirm: false,
            uses: 0,
            low_priority: false,
            icon_data_url: None,
            target: LaunchTarget::PowerLock,
        },
        AppEntry {
            id: "sys:sleep".into(),
            name: "Energie sparen".into(),
            subtitle: "Power · Standby".into(),
            kind: "power".into(),
            keywords: "sleep standby ruhezustand energie sparen".into(),
            confirm: true,
            uses: 0,
            low_priority: false,
            icon_data_url: None,
            target: LaunchTarget::PowerSleep,
        },
        AppEntry {
            id: "sys:reboot".into(),
            name: "Neustarten".into(),
            subtitle: "Power · Windows neu starten".into(),
            kind: "power".into(),
            keywords: "reboot restart neustart neu starten".into(),
            confirm: true,
            uses: 0,
            low_priority: false,
            icon_data_url: None,
            target: LaunchTarget::PowerReboot,
        },
        AppEntry {
            id: "sys:shutdown".into(),
            name: "Herunterfahren".into(),
            subtitle: "Power · PC ausschalten".into(),
            kind: "power".into(),
            keywords: "shutdown power off ausschalten herunterfahren".into(),
            confirm: true,
            uses: 0,
            low_priority: false,
            icon_data_url: None,
            target: LaunchTarget::PowerShutdown,
        },
        AppEntry {
            id: "sys:logout".into(),
            name: "Abmelden".into(),
            subtitle: "Power · Windows-Sitzung beenden".into(),
            kind: "power".into(),
            keywords: "logout sign out abmelden".into(),
            confirm: true,
            uses: 0,
            low_priority: false,
            icon_data_url: None,
            target: LaunchTarget::PowerLogout,
        },
        AppEntry {
            id: "sys:quake".into(),
            name: "Quake-Terminal (Alt+Enter)".into(),
            subtitle: "DeskForge · Drop-down Windows Terminal Overlay".into(),
            kind: "system".into(),
            keywords: "quake terminal shell console wt powershell alt+enter".into(),
            confirm: false,
            uses: 0,
            low_priority: false,
            icon_data_url: None,
            target: LaunchTarget::InternalQuakeTerminal,
        },
        AppEntry {
            id: "sys:peek".into(),
            name: "Desktop-Peek (Alt+D)".into(),
            subtitle: "DeskForge · Durch Fenster auf Widgets schauen".into(),
            kind: "system".into(),
            keywords: "peek desktop widgets durchsichtig fenster ausblenden alt+d".into(),
            confirm: false,
            uses: 0,
            low_priority: false,
            icon_data_url: None,
            target: LaunchTarget::InternalTogglePeek,
        },
        AppEntry {
            id: "sys:taskbar".into(),
            name: "Taskbar ein-/ausblenden".into(),
            subtitle: "DeskForge · Windows-Taskleiste umschalten".into(),
            kind: "system".into(),
            keywords: "taskbar taskleiste toggle ausblenden einblenden".into(),
            confirm: false,
            uses: 0,
            low_priority: false,
            icon_data_url: None,
            target: LaunchTarget::InternalToggleTaskbar,
        },
        AppEntry {
            id: "sys:deskforge".into(),
            name: "DeskForge Studio".into(),
            subtitle: "DeskForge · Widgets, Themes & Layouts (Ctrl+Alt+W)".into(),
            kind: "system".into(),
            keywords: "deskforge widgets themes design layout einstellungen".into(),
            confirm: false,
            uses: 0,
            low_priority: false,
            icon_data_url: None,
            target: LaunchTarget::InternalOpenDeskForge,
        },
        AppEntry {
            id: "sys:taskmgr".into(),
            name: "Task-Manager".into(),
            subtitle: "System · Prozesse & Leistung".into(),
            kind: "system".into(),
            keywords: "taskmgr task manager prozesse cpu ram".into(),
            confirm: false,
            uses: 0,
            low_priority: false,
            icon_data_url: None,
            target: LaunchTarget::SystemTaskMgr,
        },
        AppEntry {
            id: "sys:settings".into(),
            name: "Windows-Einstellungen".into(),
            subtitle: "System · ms-settings".into(),
            kind: "system".into(),
            keywords: "settings einstellungen systemsteuerung wlan bluetooth display".into(),
            confirm: false,
            uses: 0,
            low_priority: false,
            icon_data_url: None,
            target: LaunchTarget::SystemSettings,
        },
        AppEntry {
            id: "sys:explorer".into(),
            name: "Datei-Explorer".into(),
            subtitle: "System · Dateien & Ordner".into(),
            kind: "system".into(),
            keywords: "explorer dateien ordner files".into(),
            confirm: false,
            uses: 0,
            low_priority: false,
            icon_data_url: None,
            target: LaunchTarget::SystemExplorer,
        },
        AppEntry {
            id: "sys:yazi".into(),
            name: "Yazi (Dateimanager)".into(),
            subtitle: "DeskForge · Wallpaper-Theme Terminal-Dateimanager".into(),
            kind: "system".into(),
            keywords: "yazi files dateien ordner explorer manager terminal".into(),
            confirm: false,
            uses: 0,
            low_priority: false,
            icon_data_url: None,
            target: LaunchTarget::SystemYazi,
        },
        AppEntry {
            id: "sys:terminal".into(),
            name: "Terminal".into(),
            subtitle: "System · Windows Terminal / PowerShell".into(),
            kind: "system".into(),
            keywords: "terminal wt powershell pwsh cmd konsole shell".into(),
            confirm: false,
            uses: 0,
            low_priority: false,
            icon_data_url: None,
            target: LaunchTarget::SystemTerminal,
        },
    ];
    for item in &mut items {
        item.uses = *usage.get(&item.id).unwrap_or(&0);
    }
    items
}

impl AppIndex {
    pub fn load(app_root: &Path) -> Self {
        let usage_path = app_root.join("launcher_usage.json");
        let icon_cache_dir = app_root.join("icon_cache");
        let _ = fs::create_dir_all(&icon_cache_dir);
        let usage: HashMap<String, u32> = fs::read_to_string(&usage_path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();

        let mut idx = Self {
            usage_path,
            icon_cache_dir,
            usage,
            entries: Vec::new(),
        };
        idx.refresh();
        idx
    }

    pub fn refresh(&mut self) {
        let mut entries = builtin_entries(&self.usage);
        let mut seen: HashSet<String> = entries
            .iter()
            .map(|e| e.name.to_ascii_lowercase())
            .collect();

        let mut roots: Vec<PathBuf> = Vec::new();
        if let Ok(pd) = std::env::var("ProgramData") {
            roots.push(PathBuf::from(pd).join(r"Microsoft\Windows\Start Menu\Programs"));
        }
        if let Ok(ad) = std::env::var("APPDATA") {
            roots.push(PathBuf::from(ad).join(r"Microsoft\Windows\Start Menu\Programs"));
        }

        for root in roots {
            if root.is_dir() {
                scan_start_menu_dir(
                    &root,
                    0,
                    &mut seen,
                    &self.usage,
                    &self.icon_cache_dir,
                    &mut entries,
                );
            }
        }

        entries.sort_by(|a, b| {
            b.uses
                .cmp(&a.uses)
                .then_with(|| a.low_priority.cmp(&b.low_priority))
                .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
        });
        self.entries = entries;
    }

    pub fn list(&self) -> &[AppEntry] {
        &self.entries
    }

    pub fn launch(&mut self, id: &str) -> Result<LaunchOutcome, String> {
        let Some(entry) = self.entries.iter().find(|e| e.id == id).cloned() else {
            return Err(format!("Unbekannter Eintrag '{}'", id));
        };

        let outcome = execute_target(&entry.target)?;

        if entry.kind != "power" {
            let count = self.usage.entry(entry.id.clone()).or_insert(0);
            *count = count.saturating_add(1);
            if let Some(e) = self.entries.iter_mut().find(|e| e.id == id) {
                e.uses = *count;
            }
            self.entries.sort_by(|a, b| {
                b.uses
                    .cmp(&a.uses)
                    .then_with(|| a.low_priority.cmp(&b.low_priority))
                    .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
            });
            if let Ok(json) = serde_json::to_string_pretty(&self.usage) {
                let _ = fs::write(&self.usage_path, json);
            }
        }

        Ok(outcome)
    }

    /// Spawns a background thread to extract missing Windows shell icons for `.lnk` apps
    /// and persist them to `icon_cache/` so startup stays instantaneous.
    pub fn hydrate_icons_async(shared: SharedAppIndex) {
        std::thread::spawn(move || {
            let (cache_dir, todo): (PathBuf, Vec<(String, PathBuf)>) = {
                let guard = shared.lock().unwrap();
                let list = guard
                    .entries
                    .iter()
                    .filter(|e| e.icon_data_url.is_none())
                    .filter_map(|e| match &e.target {
                        LaunchTarget::ShellOpen(p) => Some((e.id.clone(), p.clone())),
                        _ => None,
                    })
                    .collect();
                (guard.icon_cache_dir.clone(), list)
            };

            if todo.is_empty() {
                return;
            }

            #[cfg(windows)]
            unsafe {
                use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }

            for (id, path) in todo {
                if let Some(png_bytes) = extract_shell_icon_png(&path) {
                    let cache_path = cache_dir.join(cache_file_name(&id));
                    let _ = fs::write(&cache_path, &png_bytes);
                    let data_url = format!(
                        "data:image/png;base64,{}",
                        base64::engine::general_purpose::STANDARD.encode(&png_bytes)
                    );
                    if let Ok(mut guard) = shared.lock() {
                        if let Some(entry) = guard.entries.iter_mut().find(|e| e.id == id) {
                            entry.icon_data_url = Some(data_url);
                        }
                    }
                }
            }
        });
    }
}

/// Opens a validated `http://` / `https://` URL or an existing local directory.
pub fn open_external_target(raw: &str) -> Result<(), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control()) {
        return Err("Ungültiges Ziel".into());
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("https://") || lower.starts_with("http://") {
        return shell_open_str(trimmed);
    }
    let p = Path::new(trimmed);
    if p.is_dir() {
        return shell_open_str(trimmed);
    }
    Err("Nur HTTP(S)-URLs oder existierende Ordner erlaubt".into())
}

/// Extracts the 32x32 Windows shell icon for a shortcut/file as PNG bytes.
#[cfg(windows)]
fn extract_shell_icon_png(path: &Path) -> Option<Vec<u8>> {
    use image::{ImageFormat, RgbaImage};
    use std::ffi::OsStr;
    use std::io::Cursor;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC,
        GetDIBits, GetObjectW, ReleaseDC,
    };
    use windows::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHGetFileInfoW(
            psz_path: *const u16,
            dw_file_attributes: u32,
            psfi: *mut SHFILEINFOW,
            cb_file_info: u32,
            u_flags: u32,
        ) -> usize;
    }

    let wide: Vec<u16> = OsStr::new(path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    unsafe {
        let mut shfi = SHFILEINFOW::default();
        let res = SHGetFileInfoW(
            wide.as_ptr(),
            0,
            &mut shfi as *mut SHFILEINFOW,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            (SHGFI_ICON | SHGFI_LARGEICON).0,
        );
        if res == 0 || shfi.hIcon.is_invalid() {
            return None;
        }
        let hicon = shfi.hIcon;

        let mut icon_info = ICONINFO::default();
        if GetIconInfo(hicon, &mut icon_info).is_err() {
            let _ = DestroyIcon(hicon);
            return None;
        }

        let mut bmp = BITMAP::default();
        let got_bmp = if !icon_info.hbmColor.is_invalid() {
            GetObjectW(
                icon_info.hbmColor,
                std::mem::size_of::<BITMAP>() as i32,
                Some(&mut bmp as *mut BITMAP as *mut core::ffi::c_void),
            ) > 0
        } else {
            false
        };

        let mut png_out: Option<Vec<u8>> = None;
        if got_bmp && bmp.bmWidth > 0 && bmp.bmHeight > 0 {
            let w = bmp.bmWidth as u32;
            let h = bmp.bmHeight as u32;
            let mut bi = BITMAPINFO::default();
            bi.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32), // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            };

            let mut bgra = vec![0u8; (w * h * 4) as usize];
            let hdc = GetDC(None);
            let lines = GetDIBits(
                hdc,
                icon_info.hbmColor,
                0,
                h,
                Some(bgra.as_mut_ptr() as *mut core::ffi::c_void),
                &mut bi,
                DIB_RGB_COLORS,
            );
            let _ = ReleaseDC(None, hdc);

            if lines > 0 {
                // Convert BGRA -> RGBA and handle icons without an explicit alpha channel
                let has_alpha = bgra.chunks_exact(4).any(|px| px[3] != 0);
                for px in bgra.chunks_exact_mut(4) {
                    px.swap(0, 2);
                    if !has_alpha {
                        px[3] = 255;
                    }
                }
                if let Some(img) = RgbaImage::from_raw(w, h, bgra) {
                    let mut buf = Vec::new();
                    if img.write_to(&mut Cursor::new(&mut buf), ImageFormat::Png).is_ok() {
                        png_out = Some(buf);
                    }
                }
            }
        }

        if !icon_info.hbmColor.is_invalid() {
            let _ = DeleteObject(icon_info.hbmColor);
        }
        if !icon_info.hbmMask.is_invalid() {
            let _ = DeleteObject(icon_info.hbmMask);
        }
        let _ = DestroyIcon(hicon);
        png_out
    }
}

#[cfg(not(windows))]
fn extract_shell_icon_png(_path: &Path) -> Option<Vec<u8>> {
    None
}

#[cfg(windows)]
fn shell_open_str(target: &str) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{PCWSTR, w};

    let wide: Vec<u16> = OsStr::new(target)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let res = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (res.0 as isize) <= 32 {
        return Err(format!(
            "Konnte '{}' nicht starten (Code {})",
            target, res.0 as isize
        ));
    }
    Ok(())
}

#[cfg(not(windows))]
fn shell_open_str(_target: &str) -> Result<(), String> {
    Err("Nur unter Windows unterstützt".into())
}

#[cfg(windows)]
fn spawn_detached(program: &str, args: &[&str]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Fehler beim Starten von '{}': {}", program, e))
}

#[cfg(windows)]
fn execute_target(target: &LaunchTarget) -> Result<LaunchOutcome, String> {
    match target {
        LaunchTarget::ShellOpen(path) => {
            shell_open_str(&path.to_string_lossy())?;
            Ok(LaunchOutcome::Launched)
        }
        LaunchTarget::PowerShutdown => {
            crate::win_desktop::set_taskbar_visible(true);
            spawn_detached("shutdown.exe", &["/s", "/t", "0"])?;
            Ok(LaunchOutcome::Launched)
        }
        LaunchTarget::PowerReboot => {
            crate::win_desktop::set_taskbar_visible(true);
            spawn_detached("shutdown.exe", &["/r", "/t", "0"])?;
            Ok(LaunchOutcome::Launched)
        }
        LaunchTarget::PowerSleep => {
            spawn_detached("rundll32.exe", &["powrprof.dll,SetSuspendState", "0,1,0"])?;
            Ok(LaunchOutcome::Launched)
        }
        LaunchTarget::PowerLock => {
            spawn_detached("rundll32.exe", &["user32.dll,LockWorkStation"])?;
            Ok(LaunchOutcome::Launched)
        }
        LaunchTarget::PowerLogout => {
            crate::win_desktop::set_taskbar_visible(true);
            spawn_detached("shutdown.exe", &["/l"])?;
            Ok(LaunchOutcome::Launched)
        }
        LaunchTarget::SystemTaskMgr => {
            shell_open_str("taskmgr.exe")?;
            Ok(LaunchOutcome::Launched)
        }
        LaunchTarget::SystemSettings => {
            shell_open_str("ms-settings:")?;
            Ok(LaunchOutcome::Launched)
        }
        LaunchTarget::SystemExplorer => {
            shell_open_str("explorer.exe")?;
            Ok(LaunchOutcome::Launched)
        }
        LaunchTarget::SystemYazi => {
            let yazi_exe = std::env::var_os("LOCALAPPDATA")
                .map(|la| PathBuf::from(la).join("DeskForge").join("bin").join("yazi.exe"))
                .filter(|p| p.is_file())
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| "yazi".to_string());
            if spawn_detached("wt.exe", &["-p", "DeskForge Obsidian", &yazi_exe]).is_err()
                && spawn_detached("wt.exe", &[&yazi_exe]).is_err()
            {
                shell_open_str(&yazi_exe)?;
            }
            Ok(LaunchOutcome::Launched)
        }
        LaunchTarget::SystemTerminal => {
            if shell_open_str("wt.exe").is_err() {
                shell_open_str("pwsh.exe").or_else(|_| shell_open_str("powershell.exe"))?;
            }
            Ok(LaunchOutcome::Launched)
        }
        LaunchTarget::InternalToggleTaskbar => Ok(LaunchOutcome::ToggleTaskbar),
        LaunchTarget::InternalOpenDeskForge => Ok(LaunchOutcome::OpenDeskForge),
        LaunchTarget::InternalTogglePeek => Ok(LaunchOutcome::TogglePeek),
        LaunchTarget::InternalQuakeTerminal => Ok(LaunchOutcome::ToggleQuakeTerminal),
    }
}

#[cfg(not(windows))]
fn execute_target(target: &LaunchTarget) -> Result<LaunchOutcome, String> {
    match target {
        LaunchTarget::InternalToggleTaskbar => Ok(LaunchOutcome::ToggleTaskbar),
        LaunchTarget::InternalOpenDeskForge => Ok(LaunchOutcome::OpenDeskForge),
        LaunchTarget::InternalTogglePeek => Ok(LaunchOutcome::TogglePeek),
        LaunchTarget::InternalQuakeTerminal => Ok(LaunchOutcome::ToggleQuakeTerminal),
        _ => Err("Nur unter Windows unterstützt".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_uninstall_and_docs_shortcuts() {
        assert!(should_skip_shortcut("uninstall firefox"));
        assert!(should_skip_shortcut("deinstallieren"));
        assert!(should_skip_shortcut("python 3.12 manuals"));
        assert!(!should_skip_shortcut("visual studio code"));
        assert!(!should_skip_shortcut("google chrome"));
    }

    #[test]
    fn deprioritizes_admin_tools() {
        assert!(is_low_priority_app(
            "active directory administrative center",
            "administrative tools"
        ));
        assert!(!is_low_priority_app("visual studio code", "visual studio code"));
    }

    #[test]
    fn builtins_include_power_and_system_actions() {
        let items = builtin_entries(&HashMap::new());
        assert!(items.iter().any(|e| e.id == "sys:shutdown" && e.confirm));
        assert!(items.iter().any(|e| e.id == "sys:reboot" && e.confirm));
        assert!(items.iter().any(|e| e.id == "sys:lock" && !e.confirm));
        assert!(items.iter().any(|e| e.id == "sys:taskbar"));
    }

    #[test]
    fn rejects_invalid_external_targets() {
        assert!(open_external_target("javascript:alert(1)").is_err());
        assert!(open_external_target("cmd.exe").is_err());
    }
}
