use crate::config::SyncConfig;
use crate::theme::{ThemePalette, is_light_palette};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct AdapterStatus {
    pub id: String,
    pub name: String,
    pub installed: bool,
    pub enabled: bool,
    pub has_backup: bool,
    pub detail: String,
}

fn backups_dir(app_root: &Path) -> PathBuf {
    app_root.join("backups")
}

fn atomic_write_string(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Ordner erstellen fehlgeschlagen: {}", e))?;
    }
    let tmp = path.with_extension("df-tmp");
    fs::write(&tmp, content).map_err(|e| format!("Temporäre Datei schreiben fehlgeschlagen: {}", e))?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Atomares Umbenennen fehlgeschlagen: {}", e)
    })
}

fn parse_hex_rgb(hex: &str) -> (u8, u8, u8) {
    let s = hex.trim().trim_start_matches('#');
    if s.len() >= 6 {
        let r = u8::from_str_radix(&s[0..2], 16).unwrap_or(136);
        let g = u8::from_str_radix(&s[2..4], 16).unwrap_or(192);
        let b = u8::from_str_radix(&s[4..6], 16).unwrap_or(208);
        return (r, g, b);
    }
    (136, 192, 208)
}

fn parse_surface_rgb(surface: &str) -> (u8, u8, u8) {
    let inner = surface
        .trim()
        .trim_start_matches("rgba(")
        .trim_start_matches("rgb(")
        .trim_end_matches(')');
    let nums: Vec<u8> = inner
        .split(',')
        .take(3)
        .filter_map(|p| p.trim().parse::<u8>().ok())
        .collect();
    if nums.len() == 3 {
        (nums[0], nums[1], nums[2])
    } else {
        (16, 18, 22)
    }
}

/// Strips JSONC comments (`// ...`, `/* ... */`) and trailing commas while preserving
/// string literals intact (including escaped quotes and URLs like `https://`).
// [SECURITY-HYPOTHESIS] CWE-20: Malformed user settings.json could trigger panics or corrupt
// user config if parsed naively.
// [SECURITY-VERIFIED] Pure character state machine with zero unsafe indexing; downstream
// `serde_json::from_str` fails fast without modifying the file on invalid input.
pub fn strip_jsonc(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let len = chars.len();
    let mut no_comments = String::with_capacity(input.len());
    let mut i = 0usize;
    let mut in_str = false;
    let mut escaped = false;

    while i < len {
        let c = chars[i];
        if in_str {
            no_comments.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if c == '"' {
            in_str = true;
            no_comments.push(c);
            i += 1;
            continue;
        }
        if c == '/' && i + 1 < len && chars[i + 1] == '/' {
            i += 2;
            while i < len && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && i + 1 < len && chars[i + 1] == '*' {
            i += 2;
            while i + 1 < len && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i = (i + 2).min(len);
            continue;
        }
        no_comments.push(c);
        i += 1;
    }

    // Second pass: remove trailing commas before `}` or `]` outside strings
    let nc: Vec<char> = no_comments.chars().collect();
    let nlen = nc.len();
    let mut out = String::with_capacity(no_comments.len());
    let mut j = 0usize;
    in_str = false;
    escaped = false;

    while j < nlen {
        let c = nc[j];
        if in_str {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_str = false;
            }
            j += 1;
            continue;
        }
        if c == '"' {
            in_str = true;
            out.push(c);
            j += 1;
            continue;
        }
        if c == ',' {
            let mut k = j + 1;
            while k < nlen && nc[k].is_whitespace() {
                k += 1;
            }
            if k < nlen && (nc[k] == '}' || nc[k] == ']') {
                j += 1;
                continue;
            }
        }
        out.push(c);
        j += 1;
    }

    out
}

// ---------------------------------------------------------------------------
// 1. Windows System Accent Adapter (HKCU DWM + Explorer AccentPalette ONLY)
//    Never touches ColorPrevalence (window borders) or AppsUseLightTheme.
// ---------------------------------------------------------------------------

/// Converts `#RRGGBB` to Windows DWM `0xFFBBGGRR` (ABGR) DWORD.
pub fn hex_to_abgr_dword(hex: &str) -> u32 {
    let (r, g, b) = parse_hex_rgb(hex);
    0xFF00_0000u32 | ((b as u32) << 16) | ((g as u32) << 8) | (r as u32)
}

fn mix_rgb(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| -> u8 {
        ((x as f32) * (1.0 - t) + (y as f32) * t).round().clamp(0.0, 255.0) as u8
    };
    (lerp(a.0, b.0), lerp(a.1, b.1), lerp(a.2, b.2))
}

/// Builds Windows 10/11 32-byte `AccentPalette` (8 RGBA steps from lightest to darkest).
pub fn build_accent_palette(hex: &str) -> [u8; 32] {
    let base = parse_hex_rgb(hex);
    let white = (255u8, 255u8, 255u8);
    let black = (12u8, 12u8, 14u8);
    let shades = [
        mix_rgb(base, white, 0.52),
        mix_rgb(base, white, 0.34),
        mix_rgb(base, white, 0.16),
        base,
        mix_rgb(base, black, 0.18),
        mix_rgb(base, black, 0.36),
        mix_rgb(base, black, 0.56),
        mix_rgb(base, black, 0.72),
    ];
    let mut out = [0u8; 32];
    for (idx, (r, g, b)) in shades.iter().enumerate() {
        out[idx * 4] = *r;
        out[idx * 4 + 1] = *g;
        out[idx * 4 + 2] = *b;
        out[idx * 4 + 3] = 0x00;
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct WindowsAccentBackup {
    dwm_accent_color: Option<u32>,
    explorer_accent_menu: Option<u32>,
    explorer_accent_palette: Option<Vec<u8>>,
}

#[cfg(windows)]
fn reg_read_dword(subkey: &str, name: &str) -> Option<u32> {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_DWORD, RegCloseKey, RegGetValueW,
        RegOpenKeyExW,
    };
    use windows::core::PCWSTR;
    let kw: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let nw: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(kw.as_ptr()), 0, KEY_READ, &mut hkey).is_err() {
            return None;
        }
        let mut val = 0u32;
        let mut size = core::mem::size_of::<u32>() as u32;
        let ok = RegGetValueW(
            hkey,
            None,
            PCWSTR(nw.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut val as *mut u32 as *mut core::ffi::c_void),
            Some(&mut size),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        if ok { Some(val) } else { None }
    }
}

#[cfg(windows)]
fn reg_read_binary(subkey: &str, name: &str) -> Option<Vec<u8>> {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_BINARY, RegCloseKey, RegGetValueW,
        RegOpenKeyExW,
    };
    use windows::core::PCWSTR;
    let kw: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let nw: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(kw.as_ptr()), 0, KEY_READ, &mut hkey).is_err() {
            return None;
        }
        let mut size = 0u32;
        let _ = RegGetValueW(
            hkey,
            None,
            PCWSTR(nw.as_ptr()),
            RRF_RT_REG_BINARY,
            None,
            None,
            Some(&mut size),
        );
        if size == 0 || size > 4096 {
            let _ = RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        let ok = RegGetValueW(
            hkey,
            None,
            PCWSTR(nw.as_ptr()),
            RRF_RT_REG_BINARY,
            None,
            Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
            Some(&mut size),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        if ok { Some(buf) } else { None }
    }
}

#[cfg(windows)]
fn reg_write_dword(subkey: &str, name: &str, val: u32) -> bool {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, REG_DWORD, RegCloseKey, RegCreateKeyW, RegSetValueExW,
    };
    use windows::core::PCWSTR;
    let kw: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let nw: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = val.to_le_bytes();
    unsafe {
        let mut hkey = HKEY::default();
        if RegCreateKeyW(HKEY_CURRENT_USER, PCWSTR(kw.as_ptr()), &mut hkey).is_err() {
            return false;
        }
        let ok = RegSetValueExW(hkey, PCWSTR(nw.as_ptr()), 0, REG_DWORD, Some(&bytes)).is_ok();
        let _ = RegCloseKey(hkey);
        ok
    }
}

#[cfg(windows)]
fn reg_write_binary(subkey: &str, name: &str, data: &[u8]) -> bool {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, REG_BINARY, RegCloseKey, RegCreateKeyW, RegSetValueExW,
    };
    use windows::core::PCWSTR;
    let kw: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let nw: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut hkey = HKEY::default();
        if RegCreateKeyW(HKEY_CURRENT_USER, PCWSTR(kw.as_ptr()), &mut hkey).is_err() {
            return false;
        }
        let ok = RegSetValueExW(hkey, PCWSTR(nw.as_ptr()), 0, REG_BINARY, Some(data)).is_ok();
        let _ = RegCloseKey(hkey);
        ok
    }
}

#[cfg(windows)]
fn broadcast_accent_change() {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
    };
    let param: Vec<u16> = "ImmersiveColorSet"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let _ = SendMessageTimeoutW(
            HWND(HWND_BROADCAST.0),
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(param.as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            250,
            None,
        );
    }
}

#[cfg(windows)]
pub fn apply_windows_accent(app_root: &Path, theme: &ThemePalette) -> Result<(), String> {
    const DWM_KEY: &str = r"Software\Microsoft\Windows\DWM";
    const ACC_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent";

    let bak_path = backups_dir(app_root).join("windows-accent.json");
    if !bak_path.exists() {
        let bak = WindowsAccentBackup {
            dwm_accent_color: reg_read_dword(DWM_KEY, "AccentColor"),
            explorer_accent_menu: reg_read_dword(ACC_KEY, "AccentColorMenu"),
            explorer_accent_palette: reg_read_binary(ACC_KEY, "AccentPalette"),
        };
        if let Ok(pretty) = serde_json::to_string_pretty(&bak) {
            let _ = atomic_write_string(&bak_path, &pretty);
        }
    }

    let abgr = hex_to_abgr_dword(&theme.accent);
    let palette = build_accent_palette(&theme.accent);
    let ok1 = reg_write_dword(DWM_KEY, "AccentColor", abgr);
    let ok2 = reg_write_dword(ACC_KEY, "AccentColorMenu", abgr);
    let ok3 = reg_write_binary(ACC_KEY, "AccentPalette", &palette);
    broadcast_accent_change();
    if ok1 || ok2 || ok3 {
        Ok(())
    } else {
        Err("Windows-Akzentfarbe konnte nicht in HKCU geschrieben werden".into())
    }
}

#[cfg(not(windows))]
pub fn apply_windows_accent(_app_root: &Path, _theme: &ThemePalette) -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
pub fn reset_windows_accent(app_root: &Path) -> Result<(), String> {
    const DWM_KEY: &str = r"Software\Microsoft\Windows\DWM";
    const ACC_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent";

    let bak_path = backups_dir(app_root).join("windows-accent.json");
    let raw = fs::read_to_string(&bak_path)
        .map_err(|_| "Kein Windows-Akzent-Backup vorhanden".to_string())?;
    let bak: WindowsAccentBackup =
        serde_json::from_str(&raw).map_err(|e| format!("Backup ungültig: {}", e))?;

    if let Some(v) = bak.dwm_accent_color {
        let _ = reg_write_dword(DWM_KEY, "AccentColor", v);
    }
    if let Some(v) = bak.explorer_accent_menu {
        let _ = reg_write_dword(ACC_KEY, "AccentColorMenu", v);
    }
    if let Some(ref p) = bak.explorer_accent_palette {
        let _ = reg_write_binary(ACC_KEY, "AccentPalette", p);
    }
    broadcast_accent_change();
    let _ = fs::remove_file(&bak_path);
    Ok(())
}

#[cfg(not(windows))]
pub fn reset_windows_accent(_app_root: &Path) -> Result<(), String> {
    Ok(())
}

// ---------------------------------------------------------------------------
// 2. VS Code / Insiders / Cursor Adapter (Full Light/Dark + Editor BG + Reset)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
struct VsCodeBackup {
    had_theme: bool,
    original_theme: Option<Value>,
    had_customizations: bool,
    original_customizations: Option<Value>,
}

fn vscode_targets() -> Vec<(&'static str, &'static str, PathBuf)> {
    let Ok(appdata) = std::env::var("APPDATA") else {
        return Vec::new();
    };
    let base = PathBuf::from(appdata);
    let candidates = [
        ("code", "VS Code", base.join("Code").join("User").join("settings.json")),
        (
            "code-insiders",
            "VS Code Insiders",
            base.join("Code - Insiders").join("User").join("settings.json"),
        ),
        ("cursor", "Cursor", base.join("Cursor").join("User").join("settings.json")),
    ];
    candidates
        .into_iter()
        .filter(|(_, _, p)| p.parent().map(|d| d.is_dir()).unwrap_or(false))
        .collect()
}

pub fn build_vscode_colors(theme: &ThemePalette) -> Map<String, Value> {
    let light = is_light_palette(theme);
    let (sr, sg, sb) = parse_surface_rgb(&theme.surface);
    let (ar, ag, ab) = parse_hex_rgb(&theme.accent);
    let acc = theme.accent.to_uppercase();

    let (editor_bg, side_bg, act_bg, tab_inactive, border, fg, muted, sel_bg, acc_fg) = if light {
        (
            "#F8F9FB".to_string(),
            "#F1F3F7".to_string(),
            "#EAEDF3".to_string(),
            "#EEF0F5".to_string(),
            "#D8DCE5".to_string(),
            "#14161A".to_string(),
            "#5C6370".to_string(),
            format!("#{:02X}{:02X}{:02X}33", ar, ag, ab),
            "#FFFFFF".to_string(),
        )
    } else {
        let br = sr.saturating_sub(2).min(24);
        let bg = sg.saturating_sub(2).min(24);
        let bb = sb.saturating_sub(2).min(28);
        (
            format!("#{:02X}{:02X}{:02X}", br, bg, bb),
            format!(
                "#{:02X}{:02X}{:02X}",
                br.saturating_add(5),
                bg.saturating_add(5),
                bb.saturating_add(7)
            ),
            format!(
                "#{:02X}{:02X}{:02X}",
                br.saturating_sub(3),
                bg.saturating_sub(3),
                bb.saturating_sub(2)
            ),
            format!(
                "#{:02X}{:02X}{:02X}",
                br.saturating_add(3),
                bg.saturating_add(3),
                bb.saturating_add(4)
            ),
            format!(
                "#{:02X}{:02X}{:02X}",
                br.saturating_add(22),
                bg.saturating_add(22),
                bb.saturating_add(26)
            ),
            theme.fg.to_uppercase(),
            "#8E95A5".to_string(),
            format!("#{:02X}{:02X}{:02X}40", ar, ag, ab),
            "#101216".to_string(),
        )
    };

    let mut m = Map::new();
    for (k, v) in [
        ("editor.background", editor_bg.as_str()),
        ("editor.foreground", fg.as_str()),
        ("editorCursor.foreground", acc.as_str()),
        ("editor.selectionBackground", sel_bg.as_str()),
        ("editor.lineHighlightBackground", side_bg.as_str()),
        ("editorGutter.background", editor_bg.as_str()),
        ("sideBar.background", side_bg.as_str()),
        ("sideBar.foreground", fg.as_str()),
        ("sideBar.border", border.as_str()),
        ("activityBar.background", act_bg.as_str()),
        ("activityBar.foreground", acc.as_str()),
        ("activityBar.inactiveForeground", muted.as_str()),
        ("activityBar.activeBorder", acc.as_str()),
        ("activityBarBadge.background", acc.as_str()),
        ("activityBarBadge.foreground", acc_fg.as_str()),
        ("titleBar.activeBackground", act_bg.as_str()),
        ("titleBar.activeForeground", fg.as_str()),
        ("titleBar.inactiveBackground", act_bg.as_str()),
        ("titleBar.border", border.as_str()),
        ("statusBar.background", act_bg.as_str()),
        ("statusBar.foreground", fg.as_str()),
        ("statusBar.border", border.as_str()),
        ("editorGroupHeader.tabsBackground", act_bg.as_str()),
        ("tab.activeBackground", editor_bg.as_str()),
        ("tab.activeForeground", fg.as_str()),
        ("tab.activeBorderTop", acc.as_str()),
        ("tab.inactiveBackground", tab_inactive.as_str()),
        ("tab.inactiveForeground", muted.as_str()),
        ("tab.border", border.as_str()),
        ("panel.background", side_bg.as_str()),
        ("panel.border", border.as_str()),
        ("terminal.background", editor_bg.as_str()),
        ("terminal.foreground", fg.as_str()),
        ("terminalCursor.foreground", acc.as_str()),
        ("focusBorder", acc.as_str()),
        ("button.background", acc.as_str()),
        ("button.foreground", acc_fg.as_str()),
    ] {
        m.insert(k.to_string(), Value::String(v.to_string()));
    }
    m
}

pub fn apply_vscode_to_file(
    settings_path: &Path,
    backup_path: &Path,
    theme: &ThemePalette,
) -> Result<(), String> {
    let raw = if settings_path.is_file() {
        fs::read_to_string(settings_path)
            .map_err(|e| format!("settings.json lesen fehlgeschlagen: {}", e))?
    } else {
        "{}".to_string()
    };

    let cleaned = strip_jsonc(&raw);
    let mut root: Value = serde_json::from_str(if cleaned.trim().is_empty() { "{}" } else { &cleaned })
        .map_err(|e| format!("Ungültiges JSON in {}: {}", settings_path.display(), e))?;
    let Some(obj) = root.as_object_mut() else {
        return Err("settings.json Wurzel ist kein JSON-Objekt".into());
    };

    if !backup_path.exists() {
        let bak = VsCodeBackup {
            had_theme: obj.contains_key("workbench.colorTheme"),
            original_theme: obj.get("workbench.colorTheme").cloned(),
            had_customizations: obj.contains_key("workbench.colorCustomizations"),
            original_customizations: obj.get("workbench.colorCustomizations").cloned(),
        };
        if let Ok(pretty) = serde_json::to_string_pretty(&bak) {
            let _ = atomic_write_string(backup_path, &pretty);
        }
        let raw_bak = settings_path.with_extension("json.deskforge.bak");
        if settings_path.is_file() && !raw_bak.exists() {
            let _ = fs::copy(settings_path, raw_bak);
        }
    }

    let base_theme = if is_light_palette(theme) {
        "Default Light Modern"
    } else {
        "Default Dark Modern"
    };
    obj.insert(
        "workbench.colorTheme".into(),
        Value::String(base_theme.to_string()),
    );
    obj.insert(
        "workbench.colorCustomizations".into(),
        Value::Object(build_vscode_colors(theme)),
    );

    let out = serde_json::to_string_pretty(&root)
        .map_err(|e| format!("JSON-Serialisierung fehlgeschlagen: {}", e))?;
    atomic_write_string(settings_path, &out)
}

pub fn reset_vscode_file(settings_path: &Path, backup_path: &Path) -> Result<(), String> {
    let bak_raw = fs::read_to_string(backup_path)
        .map_err(|_| "Kein VS-Code-Backup vorhanden".to_string())?;
    let bak: VsCodeBackup =
        serde_json::from_str(&bak_raw).map_err(|e| format!("Backup ungültig: {}", e))?;

    if settings_path.is_file() {
        let raw = fs::read_to_string(settings_path)
            .map_err(|e| format!("settings.json lesen fehlgeschlagen: {}", e))?;
        let cleaned = strip_jsonc(&raw);
        let mut root: Value = serde_json::from_str(if cleaned.trim().is_empty() { "{}" } else { &cleaned })
            .map_err(|e| format!("Ungültiges JSON: {}", e))?;
        if let Some(obj) = root.as_object_mut() {
            if bak.had_theme {
                if let Some(v) = bak.original_theme {
                    obj.insert("workbench.colorTheme".into(), v);
                }
            } else {
                obj.remove("workbench.colorTheme");
            }
            if bak.had_customizations {
                if let Some(v) = bak.original_customizations {
                    obj.insert("workbench.colorCustomizations".into(), v);
                }
            } else {
                obj.remove("workbench.colorCustomizations");
            }
            if let Ok(out) = serde_json::to_string_pretty(&root) {
                atomic_write_string(settings_path, &out)?;
            }
        }
    }
    let _ = fs::remove_file(backup_path);
    Ok(())
}

pub fn apply_vscode_all(app_root: &Path, theme: &ThemePalette) -> Result<usize, String> {
    let targets = vscode_targets();
    let mut synced = 0usize;
    for (id, _, path) in targets {
        let bak = backups_dir(app_root).join(format!("vscode-{}.json", id));
        apply_vscode_to_file(&path, &bak, theme)?;
        synced += 1;
    }
    Ok(synced)
}

pub fn reset_vscode_all(app_root: &Path) -> Result<usize, String> {
    let mut restored = 0usize;
    for (id, _, path) in vscode_targets() {
        let bak = backups_dir(app_root).join(format!("vscode-{}.json", id));
        if bak.exists() {
            reset_vscode_file(&path, &bak)?;
            restored += 1;
        }
    }
    Ok(restored)
}

// ---------------------------------------------------------------------------
// 3. Obsidian Adapter (Vault snippets/deskforge-theme.css + appearance.json)
// ---------------------------------------------------------------------------

const OBSIDIAN_SNIPPET_NAME: &str = "deskforge-theme";

fn discover_obsidian_vaults() -> Vec<PathBuf> {
    let Ok(appdata) = std::env::var("APPDATA") else {
        return Vec::new();
    };
    let cfg_path = PathBuf::from(appdata).join("obsidian").join("obsidian.json");
    let Ok(raw) = fs::read_to_string(&cfg_path) else {
        return Vec::new();
    };
    let Ok(root) = serde_json::from_str::<Value>(&raw) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(vaults) = root.get("vaults").and_then(|v| v.as_object()) {
        for v in vaults.values() {
            if let Some(p_str) = v.get("path").and_then(|p| p.as_str()) {
                let p = PathBuf::from(p_str);
                // [SECURITY-HYPOTHESIS] CWE-22: Untrusted path entries in obsidian.json.
                // [SECURITY-VERIFIED] Verify path is an existing directory containing `.obsidian/`.
                if p.is_dir() && p.join(".obsidian").is_dir() {
                    out.push(p);
                }
            }
        }
    }
    out
}

pub fn build_obsidian_css(theme: &ThemePalette, font_family: &str) -> String {
    let light = is_light_palette(theme);
    let (sr, sg, sb) = parse_surface_rgb(&theme.surface);
    let (bg_pri, bg_sec, fg, border): (String, String, String, &str) = if light {
        ("#F8F9FB".into(), "#F0F2F6".into(), "#14161A".into(), "rgba(20, 22, 26, 0.12)")
    } else {
        let br = sr.saturating_sub(2).min(24);
        let bg = sg.saturating_sub(2).min(24);
        let bb = sb.saturating_sub(2).min(28);
        (
            format!("#{:02X}{:02X}{:02X}", br, bg, bb),
            format!(
                "#{:02X}{:02X}{:02X}",
                br.saturating_add(6),
                bg.saturating_add(6),
                bb.saturating_add(8)
            ),
            theme.fg.clone(),
            "rgba(255, 255, 255, 0.10)",
        )
    };
    let font_line = if font_family.trim().is_empty()
        || font_family.eq_ignore_ascii_case("system")
        || font_family.eq_ignore_ascii_case("default")
    {
        String::new()
    } else {
        format!(
            "  --font-monospace: \"{}\", monospace;\n",
            font_family.replace('"', "")
        )
    };
    format!(
        r#"/* Auto-generated live by DeskForge — safe to disable via Settings -> Appearance -> CSS Snippets */
.theme-dark, .theme-light {{
  --background-primary: {bg_pri};
  --background-secondary: {bg_sec};
  --background-modifier-border: {border};
  --text-normal: {fg};
  --interactive-accent: {accent};
  --interactive-accent-hover: {accent};
  --text-accent: {accent};
  --text-accent-hover: {accent};
{font_line}}}
"#,
        accent = theme.accent
    )
}

pub fn apply_obsidian_vault(
    vault_dir: &Path,
    theme: &ThemePalette,
    font_family: &str,
) -> Result<(), String> {
    let obs_dir = vault_dir.join(".obsidian");
    if !obs_dir.is_dir() {
        return Err("Kein gültiges Obsidian-Vault (.obsidian fehlt)".into());
    }
    let snippet_path = obs_dir
        .join("snippets")
        .join(format!("{}.css", OBSIDIAN_SNIPPET_NAME));
    let css = build_obsidian_css(theme, font_family);
    atomic_write_string(&snippet_path, &css)?;

    let app_json_path = obs_dir.join("appearance.json");
    let raw = fs::read_to_string(&app_json_path).unwrap_or_else(|_| "{}".to_string());
    let mut root: Value = serde_json::from_str(&raw).unwrap_or_else(|_| serde_json::json!({}));
    if let Some(obj) = root.as_object_mut() {
        let arr = obj
            .entry("enabledCssSnippets")
            .or_insert_with(|| Value::Array(Vec::new()));
        if let Some(list) = arr.as_array_mut() {
            if !list.iter().any(|v| v.as_str() == Some(OBSIDIAN_SNIPPET_NAME)) {
                list.push(Value::String(OBSIDIAN_SNIPPET_NAME.to_string()));
            }
        }
        if let Ok(pretty) = serde_json::to_string_pretty(&root) {
            atomic_write_string(&app_json_path, &pretty)?;
        }
    }
    Ok(())
}

pub fn reset_obsidian_vault(vault_dir: &Path) -> Result<(), String> {
    let obs_dir = vault_dir.join(".obsidian");
    let snippet_path = obs_dir
        .join("snippets")
        .join(format!("{}.css", OBSIDIAN_SNIPPET_NAME));
    let _ = fs::remove_file(&snippet_path);

    let app_json_path = obs_dir.join("appearance.json");
    if let Ok(raw) = fs::read_to_string(&app_json_path) {
        if let Ok(mut root) = serde_json::from_str::<Value>(&raw) {
            if let Some(list) = root
                .get_mut("enabledCssSnippets")
                .and_then(|v| v.as_array_mut())
            {
                list.retain(|v| v.as_str() != Some(OBSIDIAN_SNIPPET_NAME));
            }
            if let Ok(pretty) = serde_json::to_string_pretty(&root) {
                let _ = atomic_write_string(&app_json_path, &pretty);
            }
        }
    }
    Ok(())
}

pub fn apply_obsidian_all(theme: &ThemePalette, font_family: &str) -> Result<usize, String> {
    let mut count = 0usize;
    for vault in discover_obsidian_vaults() {
        if apply_obsidian_vault(&vault, theme, font_family).is_ok() {
            count += 1;
        }
    }
    Ok(count)
}

pub fn reset_obsidian_all() -> Result<usize, String> {
    let mut count = 0usize;
    for vault in discover_obsidian_vaults() {
        if reset_obsidian_vault(&vault).is_ok() {
            count += 1;
        }
    }
    Ok(count)
}

// ---------------------------------------------------------------------------
// 3b. Yazi Terminal File Manager Adapter (Adaptive Light/Dark theme.toml)
// ---------------------------------------------------------------------------

const YAZI_MANAGED_HEADER: &str = "# DeskForge managed Yazi theme";

pub fn yazi_config_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("yazi").join("config"))
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config").join("yazi"))
    }
}

pub fn is_yazi_installed(app_root: &Path) -> bool {
    if app_root.join("bin").join("yazi.exe").is_file() {
        return true;
    }
    if let Some(la) = std::env::var_os("LOCALAPPDATA") {
        if PathBuf::from(la).join("DeskForge").join("bin").join("yazi.exe").is_file() {
            return true;
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            if dir.join("yazi.exe").is_file() || dir.join("yazi").is_file() {
                return true;
            }
        }
    }
    false
}

pub fn build_yazi_theme_toml(theme: &ThemePalette) -> String {
    let light = is_light_palette(theme);
    let (sr, sg, sb) = parse_surface_rgb(&theme.surface);
    let (ar, ag, ab) = parse_hex_rgb(&theme.accent);
    let accent_lum = 0.2126 * (ar as f64 / 255.0)
        + 0.7152 * (ag as f64 / 255.0)
        + 0.0722 * (ab as f64 / 255.0);
    let accent_fg = if accent_lum > 0.45 { "#0d0f14" } else { "#f8fafc" };

    let bg = if light {
        format!("#{:02x}{:02x}{:02x}", sr.max(242), sg.max(242), sb.max(245))
    } else {
        format!("#{:02x}{:02x}{:02x}", sr.min(18), sg.min(19), sb.min(23))
    };
    let bg_alt = if light {
        format!(
            "#{:02x}{:02x}{:02x}",
            sr.saturating_sub(14).max(226),
            sg.saturating_sub(14).max(226),
            sb.saturating_sub(12).max(230)
        )
    } else {
        format!(
            "#{:02x}{:02x}{:02x}",
            sr.saturating_add(16).min(36),
            sg.saturating_add(16).min(38),
            sb.saturating_add(18).min(44)
        )
    };
    let border = if light { "#cfd4dc" } else { "#2c313c" };
    let fg = if light { "#16181f" } else { "#eef1f6" };
    let muted = if light { "#646c7a" } else { "#7e8696" };
    let accent = theme.accent.trim();
    let accent_2 = theme.accent_2.trim();
    let ok_col = if light { "#1f7a4c" } else { "#73c991" };
    let warn_col = if light { "#b4690e" } else { "#e5c07b" };
    let err_col = if light { "#c93c37" } else { "#e06c75" };

    format!(
        r#"{header} ({id}) — automatically synced with active wallpaper
[mgr]
cwd = {{ fg = "{accent}", bold = true }}
find_keyword = {{ fg = "{accent_fg}", bg = "{accent}", bold = true }}
find_position = {{ fg = "{accent_2}", bg = "reset", bold = true }}
marker_copied = {{ fg = "{ok_col}", bg = "{ok_col}" }}
marker_cut = {{ fg = "{err_col}", bg = "{err_col}" }}
marker_marked = {{ fg = "{accent_2}", bg = "{accent_2}" }}
marker_selected = {{ fg = "{accent}", bg = "{accent}" }}
count_copied = {{ fg = "{accent_fg}", bg = "{ok_col}" }}
count_cut = {{ fg = "{accent_fg}", bg = "{err_col}" }}
count_selected = {{ fg = "{accent_fg}", bg = "{accent}" }}
border_symbol = "│"
border_style = {{ fg = "{border}" }}

[indicator]
parent = {{ bg = "{bg_alt}" }}
current = {{ fg = "{accent_fg}", bg = "{accent}", bold = true }}
preview = {{ underline = true }}

[tabs]
active = {{ fg = "{accent_fg}", bg = "{accent}", bold = true }}
inactive = {{ fg = "{muted}", bg = "{bg_alt}" }}
sep_inner = {{ open = " ", close = " " }}
sep_outer = {{ open = "", close = "" }}

[mode]
normal_main = {{ fg = "{accent_fg}", bg = "{accent}", bold = true }}
normal_alt = {{ fg = "{accent}", bg = "{bg_alt}" }}
select_main = {{ fg = "{accent_fg}", bg = "{accent_2}", bold = true }}
select_alt = {{ fg = "{accent_2}", bg = "{bg_alt}" }}
unset_main = {{ fg = "{accent_fg}", bg = "{err_col}", bold = true }}
unset_alt = {{ fg = "{err_col}", bg = "{bg_alt}" }}

[status]
overall = {{ fg = "{fg}", bg = "{bg}" }}
sep_left = {{ open = "", close = "" }}
sep_right = {{ open = "", close = "" }}
perm_sep = {{ fg = "{muted}" }}
perm_type = {{ fg = "{accent}" }}
perm_read = {{ fg = "{warn_col}" }}
perm_write = {{ fg = "{err_col}" }}
perm_exec = {{ fg = "{ok_col}" }}
progress_label = {{ fg = "{fg}", bold = true }}
progress_normal = {{ fg = "{accent}", bg = "{bg_alt}" }}
progress_error = {{ fg = "{err_col}", bg = "{bg_alt}" }}

[input]
border = {{ fg = "{accent}" }}
title = {{ fg = "{fg}", bold = true }}
value = {{ fg = "{fg}" }}
selected = {{ reversed = true }}

[pick]
border = {{ fg = "{accent}" }}
active = {{ fg = "{accent}", bold = true }}
inactive = {{ fg = "{fg}" }}

[which]
cols = 3
mask = {{ bg = "{bg}" }}
cand = {{ fg = "{accent}", bold = true }}
rest = {{ fg = "{muted}" }}
desc = {{ fg = "{fg}" }}
separator = " · "
separator_style = {{ fg = "{muted}" }}

[confirm]
border = {{ fg = "{accent}" }}
title = {{ fg = "{accent}", bold = true }}
body = {{ fg = "{fg}" }}
list = {{ fg = "{muted}" }}
btn_yes = {{ fg = "{accent_fg}", bg = "{accent}", bold = true }}
btn_no = {{ fg = "{fg}", bg = "{bg_alt}" }}

[help]
on = {{ fg = "{accent}", bold = true }}
run = {{ fg = "{accent_2}" }}
desc = {{ fg = "{fg}" }}
hovered = {{ fg = "{accent_fg}", bg = "{accent}", bold = true }}
footer = {{ fg = "{muted}", bg = "{bg_alt}" }}

[filetype]
rules = [
  {{ url = "*/", fg = "{accent}", bold = true }},
  {{ mime = "image/*", fg = "{accent_2}" }},
  {{ mime = "{{audio,video}}/*", fg = "{warn_col}" }},
  {{ mime = "application/{{zip,rar,7z*,tar,gzip,xz,zstd,bzip*,lzma,compress,archive,cpio,arj,xar,ms-cab*}}", fg = "{err_col}" }},
  {{ mime = "application/{{pdf,doc,rtf}}", fg = "{ok_col}" }},
  {{ url = "*", fg = "{fg}" }},
]

[icon]
prepend_dirs = [
  {{ name = ".config", text = "", fg = "{accent}" }},
  {{ name = ".git", text = "", fg = "{accent_2}" }},
  {{ name = "Desktop", text = "", fg = "{accent}" }},
  {{ name = "Documents", text = "󰈙", fg = "{accent}" }},
  {{ name = "Downloads", text = "󰉍", fg = "{accent}" }},
  {{ name = "Music", text = "󰎈", fg = "{accent}" }},
  {{ name = "Pictures", text = "󰉏", fg = "{accent}" }},
  {{ name = "Public", text = "󰉋", fg = "{accent}" }},
  {{ name = "Videos", text = "󰕧", fg = "{accent}" }},
]
prepend_conds = [
  {{ if = "hidden & dir", text = "󰉋", fg = "{muted}" }},
  {{ if = "dir & link", text = "", fg = "{accent_2}" }},
  {{ if = "dir", text = "", fg = "{accent}" }},
]
"#,
        header = YAZI_MANAGED_HEADER,
        id = theme.id,
    )
}

pub fn apply_yazi_theme_at(
    app_root: &Path,
    cfg_dir: &Path,
    theme: &ThemePalette,
) -> Result<(), String> {
    let theme_path = cfg_dir.join("theme.toml");
    let bak_path = backups_dir(app_root).join("yazi-theme.toml");

    if !bak_path.exists() && theme_path.is_file() {
        if let Ok(existing) = fs::read_to_string(&theme_path) {
            if !existing.starts_with(YAZI_MANAGED_HEADER) {
                let _ = atomic_write_string(&bak_path, &existing);
            }
        }
    }

    let toml_out = build_yazi_theme_toml(theme);
    atomic_write_string(&theme_path, &toml_out)?;

    // Create a clean minimal starter yazi.toml only if user has none yet
    let yazi_cfg_path = cfg_dir.join("yazi.toml");
    if !yazi_cfg_path.exists() {
        let starter = r#"# DeskForge starter config for Yazi
[mgr]
ratio = [1, 3, 4]
sort_by = "natural"
sort_dir_first = true
linemode = "size"
show_hidden = false
show_symlink = true
"#;
        let _ = atomic_write_string(&yazi_cfg_path, starter);
    }
    Ok(())
}

pub fn apply_yazi_theme(app_root: &Path, theme: &ThemePalette) -> Result<(), String> {
    let Some(cfg_dir) = yazi_config_dir() else {
        return Err("Yazi-Konfigurationspfad nicht gefunden".into());
    };
    apply_yazi_theme_at(app_root, &cfg_dir, theme)
}

pub fn reset_yazi_theme_at(app_root: &Path, cfg_dir: &Path) -> Result<(), String> {
    let theme_path = cfg_dir.join("theme.toml");
    let bak_path = backups_dir(app_root).join("yazi-theme.toml");
    if bak_path.is_file() {
        let raw = fs::read_to_string(&bak_path)
            .map_err(|e| format!("Yazi-Backup lesen fehlgeschlagen: {}", e))?;
        atomic_write_string(&theme_path, &raw)?;
        let _ = fs::remove_file(&bak_path);
    } else if theme_path.is_file() {
        let _ = fs::remove_file(&theme_path);
    }
    Ok(())
}

pub fn reset_yazi_theme(app_root: &Path) -> Result<(), String> {
    let Some(cfg_dir) = yazi_config_dir() else {
        return Err("Yazi-Konfigurationspfad nicht gefunden".into());
    };
    reset_yazi_theme_at(app_root, &cfg_dir)
}

// ---------------------------------------------------------------------------
// 4. Unified Orchestrator & Status Report for Studio UI
// ---------------------------------------------------------------------------
// 7. Discord (Vencord / Vesktop quickCss.css) & Spotify (Spicetify color.ini)
// ---------------------------------------------------------------------------

const VENCORD_BEGIN: &str = "/* DESKFORGE-THEME-START */";
const VENCORD_END: &str = "/* DESKFORGE-THEME-END */";

pub fn vencord_css_targets() -> Vec<(&'static str, PathBuf)> {
    let mut out = Vec::new();
    if let Ok(appdata) = std::env::var("APPDATA") {
        let base = PathBuf::from(appdata);
        for (name, rel) in [
            ("Vencord", "Vencord\\settings"),
            ("Vesktop", "vesktop\\settings"),
            ("Equicord", "Equicord\\settings"),
        ] {
            let dir = base.join(rel);
            if dir.is_dir() {
                out.push((name, dir.join("quickCss.css")));
            }
        }
    }
    out
}

pub fn build_vencord_css_block(theme: &ThemePalette) -> String {
    let light = is_light_palette(theme);
    let (bg_r, bg_g, bg_b) = parse_surface_rgb(&theme.surface);
    let bg_hex = if light {
        format!("#{:02x}{:02x}{:02x}", bg_r.max(236), bg_g.max(236), bg_b.max(238))
    } else {
        format!("#{:02x}{:02x}{:02x}", bg_r.min(26), bg_g.min(26), bg_b.min(32))
    };
    let bg_sec = if light {
        format!("#{:02x}{:02x}{:02x}", bg_r.saturating_sub(8), bg_g.saturating_sub(8), bg_b.saturating_sub(6))
    } else {
        format!("#{:02x}{:02x}{:02x}", bg_r.saturating_add(7).min(38), bg_g.saturating_add(7).min(38), bg_b.saturating_add(9).min(44))
    };
    format!(
        "{VENCORD_BEGIN}\n:root, .theme-dark, .theme-light {{\n  --brand-experiment: {accent};\n  --brand-500: {accent};\n  --brand-560: {accent2};\n  --background-primary: {bg_hex};\n  --background-secondary: {bg_sec};\n  --background-tertiary: {bg_hex};\n  --text-normal: {fg};\n}}\n{VENCORD_END}\n",
        accent = theme.accent,
        accent2 = theme.accent_2,
        fg = theme.fg,
    )
}

pub fn merge_marked_block(existing: &str, block: &str) -> String {
    if let (Some(s), Some(e)) = (existing.find(VENCORD_BEGIN), existing.find(VENCORD_END)) {
        if e >= s {
            let after = &existing[e + VENCORD_END.len()..];
            let before = existing[..s].trim_end();
            if before.is_empty() {
                return format!("{}{}", block, after.trim_start_matches('\n'));
            }
            return format!("{}\n\n{}{}", before, block, after.trim_start_matches('\n'));
        }
    }
    if existing.trim().is_empty() {
        block.to_string()
    } else {
        format!("{}\n\n{}", existing.trim_end(), block)
    }
}

pub fn strip_marked_block(existing: &str) -> String {
    if let (Some(s), Some(e)) = (existing.find(VENCORD_BEGIN), existing.find(VENCORD_END)) {
        if e >= s {
            let before = existing[..s].trim_end();
            let after = existing[e + VENCORD_END.len()..].trim_start();
            return match (before.is_empty(), after.is_empty()) {
                (true, true) => String::new(),
                (true, false) => format!("{}\n", after),
                (false, true) => format!("{}\n", before),
                (false, false) => format!("{}\n\n{}\n", before, after),
            };
        }
    }
    existing.to_string()
}

pub fn apply_discord_all(theme: &ThemePalette) -> Result<usize, String> {
    let targets = vencord_css_targets();
    let block = build_vencord_css_block(theme);
    let mut count = 0;
    for (_, path) in targets {
        let existing = fs::read_to_string(&path).unwrap_or_default();
        let next = merge_marked_block(&existing, &block);
        atomic_write_string(&path, &next)?;
        count += 1;
    }
    Ok(count)
}

pub fn reset_discord_all() -> Result<usize, String> {
    let mut count = 0;
    for (_, path) in vencord_css_targets() {
        if let Ok(existing) = fs::read_to_string(&path) {
            if existing.contains(VENCORD_BEGIN) {
                let cleaned = strip_marked_block(&existing);
                atomic_write_string(&path, &cleaned)?;
                count += 1;
            }
        }
    }
    Ok(count)
}

pub fn spicetify_themes_dir() -> Option<PathBuf> {
    let appdata = std::env::var("APPDATA").ok()?;
    let dir = PathBuf::from(appdata).join("spicetify").join("Themes");
    if dir.is_dir() { Some(dir) } else { None }
}

pub fn build_spicetify_color_ini(theme: &ThemePalette) -> String {
    let clean = |hex: &str| hex.trim().trim_start_matches('#').to_string();
    let (r, g, b) = parse_surface_rgb(&theme.surface);
    let main_bg = format!("{:02x}{:02x}{:02x}", r, g, b);
    let sidebar = format!("{:02x}{:02x}{:02x}", r.saturating_sub(4), g.saturating_sub(4), b.saturating_sub(4));
    let card = format!("{:02x}{:02x}{:02x}", r.saturating_add(10).min(255), g.saturating_add(10).min(255), b.saturating_add(12).min(255));
    let accent = clean(&theme.accent);
    let fg = clean(&theme.fg);
    format!(
        "[DeskForge]\ntext               = {fg}\nsubtext            = a0a8ba\nmain               = {main_bg}\nsidebar            = {sidebar}\nplayer             = {sidebar}\ncard               = {card}\nshadow             = 000000\nselected-row       = {card}\nbutton             = {accent}\nbutton-active      = {accent}\nbutton-disabled    = 4b5563\ntab-active         = {accent}\nnotification       = {accent}\nnotification-error = f87171\n"
    )
}

pub fn apply_spicetify_theme(theme: &ThemePalette) -> Result<bool, String> {
    let Some(themes_dir) = spicetify_themes_dir() else {
        return Ok(false);
    };
    let df_dir = themes_dir.join("DeskForge");
    fs::create_dir_all(&df_dir).map_err(|e| e.to_string())?;
    atomic_write_string(&df_dir.join("color.ini"), &build_spicetify_color_ini(theme))?;
    Ok(true)
}

pub fn reset_spicetify_theme() -> Result<bool, String> {
    let Some(themes_dir) = spicetify_themes_dir() else {
        return Ok(false);
    };
    let df_dir = themes_dir.join("DeskForge");
    if df_dir.is_dir() {
        fs::remove_dir_all(&df_dir).map_err(|e| e.to_string())?;
        return Ok(true);
    }
    Ok(false)
}

// ---------------------------------------------------------------------------

pub fn sync_enabled_adapters(
    app_root: &Path,
    theme: &ThemePalette,
    font_family: &str,
    sync_cfg: &SyncConfig,
) {
    if sync_cfg.windows_accent {
        let _ = apply_windows_accent(app_root, theme);
    }
    if sync_cfg.vscode {
        let _ = apply_vscode_all(app_root, theme);
    }
    if sync_cfg.obsidian {
        let _ = apply_obsidian_all(theme, font_family);
    }
    if sync_cfg.yazi {
        let _ = apply_yazi_theme(app_root, theme);
    }
    if sync_cfg.discord {
        let _ = apply_discord_all(theme);
    }
    if sync_cfg.spicetify {
        let _ = apply_spicetify_theme(theme);
    }
}

pub fn adapter_statuses(app_root: &Path, sync_cfg: &SyncConfig) -> Vec<AdapterStatus> {
    let bak = backups_dir(app_root);
    let mut out = Vec::new();

    // 1. Windows Accent
    out.push(AdapterStatus {
        id: "windows_accent".into(),
        name: "Windows Akzentfarbe".into(),
        installed: cfg!(windows),
        enabled: sync_cfg.windows_accent,
        has_backup: bak.join("windows-accent.json").is_file(),
        detail: "System-Akzentfarbe (ohne Fensterrahmen / Dark-Mode-Zwang)".into(),
    });

    // 2. VS Code / Forks
    let vsc = vscode_targets();
    let vsc_names: Vec<&str> = vsc.iter().map(|(_, n, _)| *n).collect();
    let vsc_has_bak = vsc
        .iter()
        .any(|(id, _, _)| bak.join(format!("vscode-{}.json", id)).is_file());
    out.push(AdapterStatus {
        id: "vscode".into(),
        name: if vsc_names.is_empty() {
            "VS Code / Cursor".into()
        } else {
            vsc_names.join(" · ")
        },
        installed: !vsc.is_empty(),
        enabled: sync_cfg.vscode,
        has_backup: vsc_has_bak,
        detail: if vsc.is_empty() {
            "Nicht installiert".into()
        } else {
            "Komplettes Light/Dark-Theme + Editor-Hintergrund (live)".into()
        },
    });

    // 3. Obsidian
    let vaults = discover_obsidian_vaults();
    let obs_has_snippet = vaults.iter().any(|v| {
        v.join(".obsidian")
            .join("snippets")
            .join(format!("{}.css", OBSIDIAN_SNIPPET_NAME))
            .is_file()
    });
    out.push(AdapterStatus {
        id: "obsidian".into(),
        name: "Obsidian".into(),
        installed: !vaults.is_empty(),
        enabled: sync_cfg.obsidian,
        has_backup: obs_has_snippet,
        detail: if vaults.is_empty() {
            "Kein registriertes Vault gefunden".into()
        } else {
            format!("CSS-Snippet in {} Vault(s) live synchronisiert", vaults.len())
        },
    });

    // 4. Terminal Stack
    out.push(AdapterStatus {
        id: "terminal".into(),
        name: "Terminal (WT · Starship · Fastfetch)".into(),
        installed: true,
        enabled: sync_cfg.terminal,
        has_backup: false,
        detail: "DeskForge Obsidian Light/Dark + Nerd Font + Prompt".into(),
    });

    // 5. Browser Stack
    let br = crate::browser_sync::status_report();
    let br_names: Vec<String> = br.browsers.iter().map(|b| b.name.clone()).collect();
    out.push(AdapterStatus {
        id: "browser".into(),
        name: "Browser (Chromium · Firefox · NewTab)".into(),
        installed: true,
        enabled: sync_cfg.browser,
        has_backup: false,
        detail: if br_names.is_empty() {
            "Live-Startseite aktiv (http://127.0.0.1:47321/newtab)".into()
        } else {
            format!("{} + Live-Startseite", br_names.join(", "))
        },
    });

    // 6. Yazi Terminal File Manager
    let yazi_ok = is_yazi_installed(app_root);
    let yazi_has_theme = yazi_config_dir()
        .map(|d| d.join("theme.toml").is_file())
        .unwrap_or(false);
    out.push(AdapterStatus {
        id: "yazi".into(),
        name: "Yazi (Dateimanager)".into(),
        installed: yazi_ok,
        enabled: sync_cfg.yazi,
        has_backup: bak.join("yazi-theme.toml").is_file() || yazi_has_theme,
        detail: if yazi_ok {
            "Wallpaper Light/Dark theme.toml · Start per `y` oder Spotlight".into()
        } else {
            "Nicht installiert (install.ps1 oder `yazi` in PATH)".into()
        },
    });

    // 7. Discord (Vencord / Vesktop)
    let disc_targets = vencord_css_targets();
    let disc_names: Vec<&str> = disc_targets.iter().map(|(n, _)| *n).collect();
    let disc_has_block = disc_targets.iter().any(|(_, p)| {
        fs::read_to_string(p)
            .map(|s| s.contains(VENCORD_BEGIN))
            .unwrap_or(false)
    });
    out.push(AdapterStatus {
        id: "discord".into(),
        name: if disc_names.is_empty() {
            "Discord (Vencord / Vesktop)".into()
        } else {
            format!("Discord ({})", disc_names.join(" · "))
        },
        installed: !disc_targets.is_empty(),
        enabled: sync_cfg.discord,
        has_backup: disc_has_block,
        detail: if disc_targets.is_empty() {
            "Kein Vencord / Vesktop gefunden".into()
        } else {
            "quickCss.css Marken-Block live synchronisiert".into()
        },
    });

    // 8. Spotify (Spicetify)
    let spice_dir = spicetify_themes_dir();
    let spice_has = spice_dir
        .as_ref()
        .map(|d| d.join("DeskForge").join("color.ini").is_file())
        .unwrap_or(false);
    out.push(AdapterStatus {
        id: "spicetify".into(),
        name: "Spotify (Spicetify)".into(),
        installed: spice_dir.is_some(),
        enabled: sync_cfg.spicetify,
        has_backup: spice_has,
        detail: if spice_dir.is_some() {
            "Themes/DeskForge/color.ini live synchronisiert".into()
        } else {
            "Spicetify nicht installiert".into()
        },
    });

    out
}

pub fn reset_adapter_by_id(app_root: &Path, id: &str) -> Result<String, String> {
    match id {
        "windows_accent" => {
            reset_windows_accent(app_root)?;
            Ok("Windows-Akzentfarbe aus Backup wiederhergestellt.".into())
        }
        "vscode" => {
            let n = reset_vscode_all(app_root)?;
            if n == 0 {
                Ok("Kein VS-Code-Backup aktiv (nichts zurückzusetzen).".into())
            } else {
                Ok(format!("VS Code Theme in {} Installation(en) wiederhergestellt.", n))
            }
        }
        "obsidian" => {
            let n = reset_obsidian_all()?;
            Ok(format!("Obsidian CSS-Snippet in {} Vault(s) entfernt.", n))
        }
        "browser" => {
            crate::browser_sync::clear_chromium_policies();
            Ok("Chromium BrowserThemeColor-Policies zurückgesetzt.".into())
        }
        "yazi" => {
            reset_yazi_theme(app_root)?;
            Ok("Yazi theme.toml zurückgesetzt.".into())
        }
        "discord" => {
            let n = reset_discord_all()?;
            Ok(format!("DeskForge CSS-Block in {} Discord-Konfig(s) entfernt.", n))
        }
        "spicetify" => {
            let _ = reset_spicetify_theme()?;
            Ok("Spicetify DeskForge-Theme entfernt.".into())
        }
        _ => Err(format!("Reset für Adapter '{}' nicht unterstützt.", id)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{extract_theme_from_image, resolve_theme};

    #[test]
    fn strip_jsonc_handles_comments_urls_and_trailing_commas() {
        let raw = r#"{
            // line comment
            "url": "https://example.com//not-a-comment",
            /* block
               comment */
            "editor.fontSize": 14,
            "nested": [1, 2,],
        }"#;
        let clean = strip_jsonc(raw);
        let parsed: Value = serde_json::from_str(&clean).expect("valid JSON after strip_jsonc");
        assert_eq!(parsed["url"], "https://example.com//not-a-comment");
        assert_eq!(parsed["editor.fontSize"], 14);
        assert_eq!(parsed["nested"][1], 2);
    }

    #[test]
    fn windows_accent_abgr_and_palette_bytes_are_exact() {
        assert_eq!(hex_to_abgr_dword("#C59659"), 0xFF5996C5);
        assert_eq!(hex_to_abgr_dword("#112233"), 0xFF332211);

        let pal = build_accent_palette("#C59659");
        assert_eq!(pal.len(), 32);
        // Lightest shade (slot 0) must be brighter than base (slot 3) and darkest (slot 7)
        assert!(pal[0] > pal[12]);
        assert!(pal[12] > pal[28]);
    }

    #[test]
    fn vscode_adapter_applies_and_resets_cleanly() {
        let dir = std::env::temp_dir().join(format!(
            "deskforge-vsc-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let settings = dir.join("settings.json");
        let backup = dir.join("vscode-code.json");

        fs::write(
            &settings,
            r#"{
                // user comment
                "editor.tabSize": 2,
                "workbench.colorTheme": "One Dark Pro",
            }"#,
        )
        .unwrap();

        let white_img = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            48,
            27,
            image::Rgba([250, 250, 250, 255]),
        ));
        let light = extract_theme_from_image(&white_img);
        apply_vscode_to_file(&settings, &backup, &light).expect("apply light");

        let after: Value = serde_json::from_str(&fs::read_to_string(&settings).unwrap()).unwrap();
        assert_eq!(after["editor.tabSize"], 2);
        assert_eq!(after["workbench.colorTheme"], "Default Light Modern");
        assert_eq!(after["workbench.colorCustomizations"]["editor.background"], "#F8F9FB");

        reset_vscode_file(&settings, &backup).expect("reset");
        let restored: Value = serde_json::from_str(&fs::read_to_string(&settings).unwrap()).unwrap();
        assert_eq!(restored["editor.tabSize"], 2);
        assert_eq!(restored["workbench.colorTheme"], "One Dark Pro");
        assert!(restored.get("workbench.colorCustomizations").is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn obsidian_adapter_applies_idempotently_and_resets() {
        let dir = std::env::temp_dir().join(format!(
            "deskforge-obs-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let obs = dir.join(".obsidian");
        fs::create_dir_all(&obs).unwrap();
        fs::write(
            obs.join("appearance.json"),
            r#"{"enabledCssSnippets":["custom-user"]}"#,
        )
        .unwrap();

        let nord = resolve_theme("nord");
        apply_obsidian_vault(&dir, &nord, "JetBrainsMono Nerd Font").expect("apply 1");
        apply_obsidian_vault(&dir, &nord, "JetBrainsMono Nerd Font").expect("apply 2");

        let css = fs::read_to_string(obs.join("snippets").join("deskforge-theme.css")).unwrap();
        assert!(css.contains("#88c0d0"));
        assert!(css.contains("JetBrainsMono Nerd Font"));

        let app: Value = serde_json::from_str(&fs::read_to_string(obs.join("appearance.json")).unwrap()).unwrap();
        let snips = app["enabledCssSnippets"].as_array().unwrap();
        assert_eq!(snips.len(), 2);

        reset_obsidian_vault(&dir).expect("reset");
        assert!(!obs.join("snippets").join("deskforge-theme.css").exists());
        let app2: Value = serde_json::from_str(&fs::read_to_string(obs.join("appearance.json")).unwrap()).unwrap();
        let snips2 = app2["enabledCssSnippets"].as_array().unwrap();
        assert_eq!(snips2.len(), 1);
        assert_eq!(snips2[0], "custom-user");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn yazi_adapter_generates_valid_light_and_dark_theme_and_resets() {
        let dir = std::env::temp_dir().join(format!(
            "deskforge-yazi-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let app_root = dir.join("app");
        let yazi_cfg = dir.join("yazi-cfg");
        fs::create_dir_all(&yazi_cfg).unwrap();
        fs::write(yazi_cfg.join("theme.toml"), "# User custom theme\n").unwrap();

        let nord = resolve_theme("nord");
        apply_yazi_theme_at(&app_root, &yazi_cfg, &nord).expect("apply dark");
        let raw_dark = fs::read_to_string(yazi_cfg.join("theme.toml")).unwrap();
        let parsed_dark: toml::Value = toml::from_str(&raw_dark).expect("valid Yazi TOML");
        assert!(parsed_dark.get("mgr").is_some());
        assert!(parsed_dark.get("indicator").is_some());
        assert!(parsed_dark.get("tabs").is_some());
        assert!(parsed_dark.get("mode").is_some());
        assert!(parsed_dark.get("filetype").is_some());
        assert!(parsed_dark.get("icon").is_some());
        assert!(raw_dark.contains("#88c0d0"));
        assert!(yazi_cfg.join("yazi.toml").is_file());

        // White background -> light Yazi palette
        let white_img = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            32,
            32,
            image::Rgba([250, 250, 252, 255]),
        ));
        let light_theme = extract_theme_from_image(&white_img);
        apply_yazi_theme_at(&app_root, &yazi_cfg, &light_theme).expect("apply light");
        let raw_light = fs::read_to_string(yazi_cfg.join("theme.toml")).unwrap();
        let _: toml::Value = toml::from_str(&raw_light).expect("valid light Yazi TOML");
        assert!(raw_light.contains("#16181f"));

        // Reset restores original custom user theme
        reset_yazi_theme_at(&app_root, &yazi_cfg).expect("reset");
        let restored = fs::read_to_string(yazi_cfg.join("theme.toml")).unwrap();
        assert_eq!(restored, "# User custom theme\n");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn vencord_block_merges_and_strips_preserving_user_css() {
        let theme = resolve_theme("nord");
        let block = build_vencord_css_block(&theme);
        let user_css = ".my-custom { color: red; }\n";
        let merged = merge_marked_block(user_css, &block);
        assert!(merged.contains(".my-custom { color: red; }"));
        assert!(merged.contains(VENCORD_BEGIN));
        assert!(merged.contains(&theme.accent));
        let stripped = strip_marked_block(&merged);
        assert_eq!(stripped.trim(), ".my-custom { color: red; }");
    }

    #[test]
    fn spicetify_color_ini_contains_deskforge_section_and_accent() {
        let theme = resolve_theme("nord");
        let ini = build_spicetify_color_ini(&theme);
        assert!(ini.starts_with("[DeskForge]\n"));
        assert!(ini.contains(theme.accent.trim_start_matches('#')));
    }
}
