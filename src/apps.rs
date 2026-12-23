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
    /// Canonical family key for collapsing variants (e.g. PowerShell + ISE + x86)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Lower rank = preferred primary entry of the group (0 = main 64-bit app)
    #[serde(default)]
    pub variant_rank: u8,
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
    InternalCheckUpdate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchOutcome {
    Launched,
    ToggleTaskbar,
    OpenDeskForge,
    TogglePeek,
    ToggleQuakeTerminal,
    CheckUpdate,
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
        "faq",
        "frequently asked",
        "install additional tools",
        "report a problem",
        "check for updates",
    ];
    BLOCKED.iter().any(|needle| name_lower.contains(needle))
}

/// Computes `(group_key, variant_rank)` so related Start Menu variants (such as
/// PowerShell / PowerShell ISE / PowerShell (x86) / Developer PowerShell, or VS Command Prompts,
/// Git Bash/CMD/GUI, Node.js + command prompt, or 64-bit/x86 pairs) collapse cleanly into one
/// expandable family in Spotlight. Lower `variant_rank` wins as the primary item.
fn classify_app_family(name_lower: &str, folder_lower: &str) -> (String, u8) {
    let is_x86 = name_lower.contains("(x86)")
        || name_lower.contains("32-bit")
        || name_lower.contains("32bit")
        || name_lower.starts_with("x86 ");
    let arch_penalty: u8 = if is_x86 { 20 } else { 0 };

    // 1. PowerShell family (PowerShell 7 > Windows PowerShell > Dev PowerShell > ISE > x86)
    if name_lower.contains("powershell") {
        let base_rank: u8 = if name_lower.contains("ise") {
            30
        } else if name_lower.contains("developer") || name_lower.contains(" for vs") {
            15
        } else if name_lower.starts_with("powershell 7") || name_lower == "powershell" {
            0
        } else {
            2
        };
        return ("powershell".to_string(), base_rank.saturating_add(arch_penalty));
    }

    // 2. Visual Studio / VC Command Prompts
    if name_lower.contains("command prompt for vs")
        || (folder_lower == "vc" && name_lower.contains("command prompt"))
    {
        let base_rank: u8 = if name_lower.starts_with("developer command prompt") {
            0
        } else if name_lower.starts_with("x64 native") {
            5
        } else if name_lower.contains("cross tools") {
            15
        } else {
            10
        };
        return ("vs-command-prompt".to_string(), base_rank.saturating_add(arch_penalty));
    }

    // 3. Git suite (Git Bash > Git CMD > Git GUI)
    if name_lower == "git bash" || name_lower == "git cmd" || name_lower == "git gui" {
        let rank = if name_lower == "git bash" {
            0
        } else if name_lower == "git cmd" {
            5
        } else {
            10
        };
        return ("git-suite".to_string(), rank);
    }

    // 4. Node.js + Node.js command prompt
    if name_lower == "node.js" || name_lower.starts_with("node.js ") {
        let rank: u8 = if name_lower == "node.js" { 0 } else { 10 };
        return ("nodejs".to_string(), rank.saturating_add(arch_penalty));
    }

    // 5. Python (Python 3.x > IDLE > Module Docs)
    if (name_lower.starts_with("python 3.") || name_lower.starts_with("idle (python"))
        && folder_lower.starts_with("python")
    {
        let rank: u8 = if name_lower.starts_with("python ") && !name_lower.contains("manuals") && !name_lower.contains("module docs") {
            0
        } else if name_lower.starts_with("idle") {
            8
        } else {
            25
        };
        return (folder_lower.to_string(), rank.saturating_add(arch_penalty));
    }

    // 6. Generic normalized stem (collapses e.g. "App (64-bit)" + "App (x86)" + "App (Safe Mode)")
    let mut stem = name_lower.to_string();
    for suffix in [
        " (x86)",
        " (x64)",
        " (64-bit)",
        " (32-bit)",
        " (64bit)",
        " (32bit)",
        " (arm64)",
        " (safe mode)",
        " (debug)",
        " (legacy)",
        " command prompt",
    ] {
        stem = stem.replace(suffix, "");
    }
    let stem = stem.trim().to_string();
    let mode_penalty: u8 = if name_lower.contains("safe mode")
        || name_lower.contains("legacy")
        || name_lower.contains("debug")
        || name_lower.ends_with("command prompt")
    {
        12
    } else {
        0
    };
    (
        if stem.is_empty() { name_lower.to_string() } else { stem },
        mode_penalty.saturating_add(arch_penalty),
    )
}

fn is_low_priority_app(name_lower: &str, folder_lower: &str, variant_rank: u8) -> bool {
    if variant_rank >= 12 {
        return true;
    }
    const LOW_FOLDERS: &[&str] = &[
        "administrative tools",
        "windows administrative tools",
        "windows accessories",
        "accessibility",
        "maintenance",
        "windows kits",
    ];
    if LOW_FOLDERS.iter().any(|f| folder_lower.contains(f)) {
        return true;
    }
    if (folder_lower.contains("windows system") || folder_lower.contains("system tools"))
        && name_lower != "command prompt"
    {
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
        let (group_key, variant_rank) = classify_app_family(&key, &folder_lower);
        let low_priority = is_low_priority_app(&key, &folder_lower, variant_rank);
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
            group: Some(group_key),
            variant_rank,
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
            group: None,
            variant_rank: 0,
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
            group: None,
            variant_rank: 0,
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
            group: None,
            variant_rank: 0,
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
            group: None,
            variant_rank: 0,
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
            group: None,
            variant_rank: 0,
            icon_data_url: None,
            target: LaunchTarget::PowerLogout,
        },
        AppEntry {
            id: "sys:quake".into(),
            name: "Quake-Terminal (Alt+Enter)".into(),
            subtitle: "DeskForge · Drop-down Windows Terminal Overlay".into(),
            kind: "system".into(),
            keywords: "quake terminal shell console wt alt+enter".into(),
            confirm: false,
            uses: 0,
            low_priority: false,
            group: None,
            variant_rank: 0,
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
            group: None,
            variant_rank: 0,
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
            group: None,
            variant_rank: 0,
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
            group: None,
            variant_rank: 0,
            icon_data_url: None,
            target: LaunchTarget::InternalOpenDeskForge,
        },
        AppEntry {
            id: "sys:update".into(),
            name: "DeskForge Update prüfen / installieren".into(),
            subtitle: format!(
                "DeskForge v{} · 1-Klick Auto-Update & Migration",
                env!("CARGO_PKG_VERSION")
            ),
            kind: "system".into(),
            keywords: "update upgrade version aktualisieren deskforge release neu".into(),
            confirm: false,
            uses: 0,
            low_priority: false,
            group: None,
            variant_rank: 0,
            icon_data_url: None,
            target: LaunchTarget::InternalCheckUpdate,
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
            group: None,
            variant_rank: 0,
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
            group: None,
            variant_rank: 0,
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
            group: None,
            variant_rank: 0,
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
            group: None,
            variant_rank: 0,
            icon_data_url: None,
            target: LaunchTarget::SystemYazi,
        },
        AppEntry {
            id: "sys:terminal".into(),
            name: "Terminal".into(),
            subtitle: "System · Windows Terminal".into(),
            kind: "system".into(),
            keywords: "terminal wt konsole shell".into(),
            confirm: false,
            uses: 0,
            low_priority: false,
            group: None,
            variant_rank: 0,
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

    pub fn launch(&mut self, id: &str, as_admin: bool) -> Result<LaunchOutcome, String> {
        let Some(entry) = self.entries.iter().find(|e| e.id == id).cloned() else {
            return Err(format!("Unbekannter Eintrag '{}'", id));
        };

        let outcome = execute_target(&entry.target, as_admin)?;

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
                    if let Ok(mut guard) = shared.lock()
                        && let Some(entry) = guard.entries.iter_mut().find(|e| e.id == id) {
                            entry.icon_data_url = Some(data_url);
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
            let mut bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32), // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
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
                let has_alpha = bgra.as_chunks::<4>().0.iter().any(|px| px[3] != 0);
                for px in bgra.as_chunks_mut::<4>().0 {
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
fn encode_wide_null(s: &str) -> Vec<u16> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn resolve_lnk_shortcut(lnk_path: &Path) -> Option<(String, String, String)> {
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        IPersistFile, STGM_READ,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::core::{Interface, PCWSTR};

    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let persist: IPersistFile = link.cast().ok()?;
        let wide_lnk = encode_wide_null(&lnk_path.to_string_lossy());
        persist.Load(PCWSTR(wide_lnk.as_ptr()), STGM_READ).ok()?;

        let mut target_buf = [0u16; 1024];
        link.GetPath(&mut target_buf, std::ptr::null_mut(), 0).ok()?;
        let t_len = target_buf.iter().position(|&c| c == 0).unwrap_or(target_buf.len());
        let target = String::from_utf16_lossy(&target_buf[..t_len]).trim().to_string();
        if target.is_empty() {
            return None;
        }

        let mut args_buf = [0u16; 2048];
        let args = if link.GetArguments(&mut args_buf).is_ok() {
            let a_len = args_buf.iter().position(|&c| c == 0).unwrap_or(args_buf.len());
            String::from_utf16_lossy(&args_buf[..a_len]).trim().to_string()
        } else {
            String::new()
        };

        let mut dir_buf = [0u16; 1024];
        let cwd = if link.GetWorkingDirectory(&mut dir_buf).is_ok() {
            let d_len = dir_buf.iter().position(|&c| c == 0).unwrap_or(dir_buf.len());
            String::from_utf16_lossy(&dir_buf[..d_len]).trim().to_string()
        } else {
            String::new()
        };

        Some((target, args, cwd))
    }
}

#[cfg(windows)]
fn shell_run_as_admin(file: &str, args: Option<&str>, cwd: Option<&str>) -> Result<(), String> {
    use windows::Win32::UI::Shell::{
        SEE_MASK_INVOKEIDLIST, SHELLEXECUTEINFOW, ShellExecuteExW, ShellExecuteW,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{PCWSTR, w};

    // Resolve `.lnk` shortcuts via IShellLinkW first because `HKCR\lnkfile` has no direct `runas` verb
    let ext_is_lnk = Path::new(file)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("lnk"));

    if ext_is_lnk {
        if let Some((mut target, mut lnk_args, lnk_cwd)) = resolve_lnk_shortcut(Path::new(file)) {
            let exe_name = Path::new(&target)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();

            // Windows 11 bypasses DefTerm delegation across UAC elevation, which otherwise opens
            // elevated PowerShell/CMD in the legacy blue `conhost.exe`. Wrap console shells in `wt.exe`
            // so elevated terminals keep DeskForge Obsidian colors, 88% transparency, Nerd Font & Starship!
            if matches!(exe_name.as_str(), "powershell.exe" | "pwsh.exe" | "cmd.exe")
                && !lnk_args.to_ascii_lowercase().contains("-windowstyle hidden")
            {
                let mut wt_args = String::new();
                if !lnk_cwd.is_empty() {
                    wt_args.push_str(&format!("-d \"{}\" ", lnk_cwd.trim_end_matches('\\')));
                }
                wt_args.push_str(&format!("\"{}\"", target));
                if !lnk_args.is_empty() {
                    wt_args.push(' ');
                    wt_args.push_str(&lnk_args);
                }
                let w_wt = encode_wide_null("wt.exe");
                let w_wt_args = encode_wide_null(&wt_args);
                let wt_res = unsafe {
                    ShellExecuteW(
                        None,
                        w!("runas"),
                        PCWSTR(w_wt.as_ptr()),
                        PCWSTR(w_wt_args.as_ptr()),
                        PCWSTR::null(),
                        SW_SHOWNORMAL,
                    )
                };
                let wt_code = wt_res.0 as isize;
                if wt_code > 32 || wt_code == 5 {
                    return Ok(());
                }
            }

            if target.to_ascii_lowercase().ends_with(".msc") {
                lnk_args = if lnk_args.is_empty() {
                    format!("\"{}\"", target)
                } else {
                    format!("\"{}\" {}", target, lnk_args)
                };
                target = "mmc.exe".to_string();
            }
            let w_file = encode_wide_null(&target);
            let w_args = (!lnk_args.is_empty()).then(|| encode_wide_null(&lnk_args));
            let w_cwd = (!lnk_cwd.is_empty()).then(|| encode_wide_null(&lnk_cwd));
            let res = unsafe {
                ShellExecuteW(
                    None,
                    w!("runas"),
                    PCWSTR(w_file.as_ptr()),
                    w_args.as_ref().map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())),
                    w_cwd.as_ref().map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())),
                    SW_SHOWNORMAL,
                )
            };
            let code = res.0 as isize;
            if code > 32 || code == 5 {
                // code == 5 (SE_ERR_ACCESSDENIED) means user declined UAC prompt — treat cleanly
                return Ok(());
            }
        }

        // Fallback for UWP / special shell shortcuts: invoke context-menu `runas` via IDList
        let w_lnk = encode_wide_null(file);
        let mut sei = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_INVOKEIDLIST,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(w_lnk.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        let ok = unsafe { ShellExecuteExW(&mut sei).is_ok() };
        return if ok {
            Ok(())
        } else {
            Err(format!("Konnte '{}' nicht als Administrator starten", file))
        };
    }

    let w_file = encode_wide_null(file);
    let w_args = args.filter(|s| !s.is_empty()).map(encode_wide_null);
    let w_cwd = cwd.filter(|s| !s.is_empty()).map(encode_wide_null);
    let res = unsafe {
        ShellExecuteW(
            None,
            w!("runas"),
            PCWSTR(w_file.as_ptr()),
            w_args.as_ref().map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())),
            w_cwd.as_ref().map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())),
            SW_SHOWNORMAL,
        )
    };
    let code = res.0 as isize;
    if code <= 32 && code != 5 {
        return Err(format!(
            "Konnte '{}' nicht als Administrator starten (Code {})",
            file, code
        ));
    }
    Ok(())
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
fn execute_target(target: &LaunchTarget, as_admin: bool) -> Result<LaunchOutcome, String> {
    match target {
        LaunchTarget::ShellOpen(path) => {
            let p = path.to_string_lossy().to_string();
            if as_admin {
                std::thread::spawn(move || {
                    let _ = shell_run_as_admin(&p, None, None);
                });
            } else {
                shell_open_str(&p)?;
            }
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
            if as_admin {
                std::thread::spawn(|| {
                    let _ = shell_run_as_admin("taskmgr.exe", None, None);
                });
            } else {
                shell_open_str("taskmgr.exe")?;
            }
            Ok(LaunchOutcome::Launched)
        }
        LaunchTarget::SystemSettings => {
            shell_open_str("ms-settings:")?;
            Ok(LaunchOutcome::Launched)
        }
        LaunchTarget::SystemExplorer => {
            if as_admin {
                std::thread::spawn(|| {
                    let _ = shell_run_as_admin("explorer.exe", None, None);
                });
            } else {
                shell_open_str("explorer.exe")?;
            }
            Ok(LaunchOutcome::Launched)
        }
        LaunchTarget::SystemYazi => {
            let yazi_exe = std::env::var_os("LOCALAPPDATA")
                .map(|la| PathBuf::from(la).join("DeskForge").join("bin").join("yazi.exe"))
                .filter(|p| p.is_file())
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| "yazi".to_string());
            if as_admin {
                std::thread::spawn(move || {
                    let args = format!("--title \"Yazi (Admin)\" \"{}\"", yazi_exe);
                    if shell_run_as_admin("wt.exe", Some(&args), None).is_err() {
                        let _ = shell_run_as_admin(&yazi_exe, None, None);
                    }
                });
            } else if spawn_detached("wt.exe", &["--title", "Yazi", &yazi_exe]).is_err()
                && spawn_detached("wt.exe", &[&yazi_exe]).is_err()
            {
                shell_open_str(&yazi_exe)?;
            }
            Ok(LaunchOutcome::Launched)
        }
        LaunchTarget::SystemTerminal => {
            if as_admin {
                std::thread::spawn(|| {
                    if shell_run_as_admin("wt.exe", None, None).is_err() {
                        let _ = shell_run_as_admin("pwsh.exe", None, None)
                            .or_else(|_| shell_run_as_admin("powershell.exe", None, None));
                    }
                });
            } else if shell_open_str("wt.exe").is_err() {
                shell_open_str("pwsh.exe").or_else(|_| shell_open_str("powershell.exe"))?;
            }
            Ok(LaunchOutcome::Launched)
        }
        LaunchTarget::InternalToggleTaskbar => Ok(LaunchOutcome::ToggleTaskbar),
        LaunchTarget::InternalOpenDeskForge => Ok(LaunchOutcome::OpenDeskForge),
        LaunchTarget::InternalTogglePeek => Ok(LaunchOutcome::TogglePeek),
        LaunchTarget::InternalQuakeTerminal => Ok(LaunchOutcome::ToggleQuakeTerminal),
        LaunchTarget::InternalCheckUpdate => Ok(LaunchOutcome::CheckUpdate),
    }
}

#[cfg(not(windows))]
fn execute_target(target: &LaunchTarget, _as_admin: bool) -> Result<LaunchOutcome, String> {
    match target {
        LaunchTarget::InternalToggleTaskbar => Ok(LaunchOutcome::ToggleTaskbar),
        LaunchTarget::InternalOpenDeskForge => Ok(LaunchOutcome::OpenDeskForge),
        LaunchTarget::InternalTogglePeek => Ok(LaunchOutcome::TogglePeek),
        LaunchTarget::InternalQuakeTerminal => Ok(LaunchOutcome::ToggleQuakeTerminal),
        LaunchTarget::InternalCheckUpdate => Ok(LaunchOutcome::CheckUpdate),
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
        assert!(should_skip_shortcut("git faqs (frequently asked questions)"));
        assert!(should_skip_shortcut("install additional tools for node.js"));
        assert!(!should_skip_shortcut("visual studio code"));
        assert!(!should_skip_shortcut("google chrome"));
    }

    #[test]
    fn deprioritizes_admin_tools() {
        assert!(is_low_priority_app(
            "active directory administrative center",
            "administrative tools",
            0
        ));
        assert!(!is_low_priority_app("visual studio code", "visual studio code", 0));
        assert!(!is_low_priority_app("windows powershell", "windows powershell", 2));
        assert!(is_low_priority_app("windows powershell ise 5.1", "windows powershell", 30));
    }

    #[test]
    fn groups_powershell_and_vs_variants_with_clean_primary_ranking() {
        let (g_main, r_main) = classify_app_family("windows powershell", "windows powershell");
        let (g_ps7, r_ps7) = classify_app_family("powershell 7 (x64)", "powershell");
        let (g_x86, r_x86) = classify_app_family("windows powershell (x86)", "windows powershell");
        let (g_ise, r_ise) = classify_app_family("windows powershell ise 5.1", "windows powershell");
        let (g_dev, r_dev) = classify_app_family("developer powershell for vs", "visual studio tools");

        assert_eq!(g_main, "powershell");
        assert_eq!(g_ps7, "powershell");
        assert_eq!(g_x86, "powershell");
        assert_eq!(g_ise, "powershell");
        assert_eq!(g_dev, "powershell");
        assert!(r_ps7 < r_main);
        assert!(r_main < r_dev);
        assert!(r_dev < r_x86);
        assert!(r_x86 < r_ise);

        let (g_vs1, r_vs1) = classify_app_family("developer command prompt for vs", "visual studio tools");
        let (g_vs2, r_vs2) = classify_app_family("x86_x64 cross tools command prompt for vs", "vc");
        assert_eq!(g_vs1, "vs-command-prompt");
        assert_eq!(g_vs2, "vs-command-prompt");
        assert!(r_vs1 < r_vs2);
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

    #[cfg(windows)]
    #[test]
    fn resolves_windows_lnk_shortcut_cleanly() {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let lnk = PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs\DeskForge.lnk");
            if lnk.is_file() {
                let (target, _args, _cwd) = resolve_lnk_shortcut(&lnk).expect("resolve DeskForge.lnk");
                assert!(target.to_ascii_lowercase().ends_with("deskforge.exe"));
            }
        }
    }
}
