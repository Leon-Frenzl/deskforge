use crate::config::{AppConfig, WidgetManifest};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Maps legacy Nerd Fonts v2 Windows family names to the exact DirectWrite v3 31-char family name.
pub fn normalize_legacy_font_name(raw: &str) -> Option<String> {
    let t = raw.trim();
    if t.eq_ignore_ascii_case("JetBrainsMono Nerd Font") {
        Some("JetBrainsMono NF".to_string())
    } else if t.eq_ignore_ascii_case("JetBrainsMono Nerd Font Mono") {
        Some("JetBrainsMono NFM".to_string())
    } else {
        None
    }
}

/// Pure, idempotent PowerShell profile hook updater.
/// - Returns `None` if `existing` already sources the exact `shell_common_path`.
/// - Updates stale `shell_common.ps1` paths in place if DeskForge moved.
/// - Appends the DeskForge Unified Shell hook cleanly if missing.
pub fn ensure_powershell_profile_hook(existing: &str, shell_common_path: &Path) -> Option<String> {
    let escaped = shell_common_path.display().to_string().replace('\'', "''");
    let desired_line = format!("if (Test-Path '{escaped}') {{ . '{escaped}' }}");

    if existing.lines().any(|l| l.trim() == desired_line) {
        return None;
    }

    if existing.contains("shell_common.ps1") {
        let mut replaced = false;
        let mut lines: Vec<String> = Vec::new();
        for line in existing.lines() {
            if line.contains("shell_common.ps1") {
                if !replaced {
                    lines.push(desired_line.clone());
                    replaced = true;
                }
            } else {
                lines.push(line.to_string());
            }
        }
        let mut out = lines.join("\r\n");
        out.push_str("\r\n");
        return Some(out);
    }

    let mut out = existing.trim_end().to_string();
    if !out.is_empty() {
        out.push_str("\r\n\r\n");
    }
    out.push_str("# DeskForge Unified Shell (Starship + Commands)\r\n");
    out.push_str(&desired_line);
    out.push_str("\r\n");
    Some(out)
}

/// Merges a newly released `WidgetManifest` with an existing user `WidgetManifest` during an
/// upgrade so user layout (`x`, `y`, `scale`, `enabled`, `locked`, `monitor`) and user-approved
/// `permissions.shell` are 100% preserved, while newly introduced capabilities (`http`,
/// `system_stats`, `storage`) or display names from the release are kept up to date.
pub fn merge_widget_manifest_on_upgrade(
    existing_user: &WidgetManifest,
    incoming_release: &WidgetManifest,
) -> WidgetManifest {
    let mut merged = incoming_release.clone();
    merged.id = existing_user.id.clone();
    merged.x = existing_user.x;
    merged.y = existing_user.y;
    merged.width = existing_user.width;
    merged.height = existing_user.height;
    merged.scale = existing_user.scale;
    merged.enabled = existing_user.enabled;
    merged.locked = existing_user.locked;
    merged.monitor = existing_user.monitor;
    merged.permissions.system_stats =
        existing_user.permissions.system_stats || incoming_release.permissions.system_stats;
    merged.permissions.http = existing_user.permissions.http || incoming_release.permissions.http;
    merged.permissions.storage =
        existing_user.permissions.storage || incoming_release.permissions.storage;
    // Preserve only user-configured shell permissions (Default-Deny for incoming shell lists)
    merged.permissions.shell = existing_user.permissions.shell.clone();
    merged
}

/// Syncs `src_dir/*.lua` into `dst_dir/*.lua` whenever missing or changed.
pub fn sync_clink_lua_dir(src_dir: &Path, dst_dir: &Path) -> usize {
    if !src_dir.is_dir() {
        return 0;
    }
    if fs::create_dir_all(dst_dir).is_err() {
        return 0;
    }
    let Ok(entries) = fs::read_dir(src_dir) else {
        return 0;
    };
    let mut updated = 0usize;
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let is_lua = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("lua"))
            .unwrap_or(false);
        if !is_lua {
            continue;
        }
        let Some(fname) = p.file_name() else {
            continue;
        };
        let Ok(src_bytes) = fs::read(&p) else {
            continue;
        };
        let target = dst_dir.join(fname);
        let same = fs::read(&target).map(|b| b == src_bytes).unwrap_or(false);
        if !same && fs::write(&target, &src_bytes).is_ok() {
            updated += 1;
        }
    }
    updated
}

fn migrate_saved_wallpaper_profiles(app_root: &Path) {
    let profiles_dir = app_root.join("profiles");
    let Ok(entries) = fs::read_dir(&profiles_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_file() || p.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&p) else {
            continue;
        };
        let Ok(mut val) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let mut changed = false;
        if let Some(obj) = val.as_object_mut() {
            if let Some(font) = obj.get("font_family").and_then(|v| v.as_str()) {
                if let Some(fixed) = normalize_legacy_font_name(font) {
                    obj.insert("font_family".into(), Value::String(fixed));
                    changed = true;
                }
            }
        }
        if changed {
            if let Ok(pretty) = serde_json::to_string_pretty(&val) {
                let _ = fs::write(&p, pretty);
            }
        }
    }
}

fn is_installed_app_root(app_root: &Path) -> bool {
    std::env::var_os("LOCALAPPDATA")
        .map(|la| {
            let expected = PathBuf::from(la).join("DeskForge");
            expected
                .to_string_lossy()
                .eq_ignore_ascii_case(&app_root.to_string_lossy())
        })
        .unwrap_or(false)
}

#[cfg(windows)]
fn ensure_user_path_contains(bin_dir: &Path) {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_EXPAND_SZ, RRF_NOEXPAND,
        RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegCloseKey, RegOpenKeyExW, RegGetValueW,
        RegSetValueExW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
    };
    use windows::core::w;

    if !bin_dir.is_dir() {
        return;
    }
    let want = bin_dir.display().to_string();
    let want_norm = want.trim_end_matches('\\').to_ascii_lowercase();

    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Environment"),
            0,
            KEY_READ | KEY_WRITE,
            &mut hkey,
        )
        .is_err()
        {
            return;
        }

        let mut size_bytes = 0u32;
        let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
        let _ = RegGetValueW(
            hkey,
            None,
            w!("Path"),
            flags,
            None,
            None,
            Some(&mut size_bytes),
        );

        let cur = if size_bytes >= 2 && size_bytes <= 65536 {
            let mut buf = vec![0u16; (size_bytes as usize + 1) / 2];
            if RegGetValueW(
                hkey,
                None,
                w!("Path"),
                flags,
                None,
                Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
                Some(&mut size_bytes),
            )
            .is_ok()
            {
                let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                String::from_utf16_lossy(&buf[..end])
            } else {
                String::new()
            }
        } else {
            String::new()
        };

        let already = cur.split(';').any(|part| {
            part.trim()
                .trim_end_matches('\\')
                .eq_ignore_ascii_case(&want_norm)
        });
        if !already {
            let mut parts: Vec<&str> = cur
                .split(';')
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect();
            parts.push(&want);
            let joined = parts.join(";");
            let wide: Vec<u16> = joined.encode_utf16().chain(std::iter::once(0)).collect();
            let byte_slice =
                core::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
            if RegSetValueExW(hkey, w!("Path"), 0, REG_EXPAND_SZ, Some(byte_slice)).is_ok() {
                let env_param: Vec<u16> = "Environment"
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();
                let _ = SendMessageTimeoutW(
                    HWND(HWND_BROADCAST.0),
                    WM_SETTINGCHANGE,
                    WPARAM(0),
                    LPARAM(env_param.as_ptr() as isize),
                    SMTO_ABORTIFHUNG,
                    200,
                    None,
                );
            }
        }
        let _ = RegCloseKey(hkey);
    }
}

#[cfg(not(windows))]
fn ensure_user_path_contains(_bin_dir: &Path) {}

#[cfg(windows)]
fn migrate_legacy_blue_conhost() {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_DWORD, REG_SZ, RRF_RT_REG_DWORD,
        RegCloseKey, RegCreateKeyW, RegGetValueW, RegOpenKeyExW, RegSetValueExW,
    };
    use windows::core::{PCWSTR, w};

    let subkeys = [
        r"Console",
        r"Console\%SystemRoot%_System32_WindowsPowerShell_v1.0_powershell.exe",
        r"Console\%SystemRoot%_SysWOW64_WindowsPowerShell_v1.0_powershell.exe",
    ];

    for sub in subkeys {
        let kw: Vec<u16> = sub.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let mut hkey = HKEY::default();
            // Read existing ColorTable00 & ScreenColors if key exists
            let mut existing_c0: Option<u32> = None;
            let mut existing_sc: Option<u32> = None;
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(kw.as_ptr()),
                0,
                KEY_READ | KEY_WRITE,
                &mut hkey,
            )
            .is_ok()
            {
                let mut v = 0u32;
                let mut sz = 4u32;
                if RegGetValueW(
                    hkey,
                    None,
                    w!("ColorTable00"),
                    RRF_RT_REG_DWORD,
                    None,
                    Some(&mut v as *mut u32 as *mut core::ffi::c_void),
                    Some(&mut sz),
                )
                .is_ok()
                {
                    existing_c0 = Some(v);
                }
                let mut v2 = 0u32;
                let mut sz2 = 4u32;
                if RegGetValueW(
                    hkey,
                    None,
                    w!("ScreenColors"),
                    RRF_RT_REG_DWORD,
                    None,
                    Some(&mut v2 as *mut u32 as *mut core::ffi::c_void),
                    Some(&mut sz2),
                )
                .is_ok()
                {
                    existing_sc = Some(v2);
                }
                let _ = RegCloseKey(hkey);
            }

            // Migrate only if unset or using Windows legacy PowerShell blue (0x00562401 / ScreenColors 0x56)
            let is_legacy_blue = existing_c0.is_none()
                || existing_c0 == Some(0x0056_2401)
                || existing_c0 == Some(0x0000_0000)
                || existing_sc == Some(0x56);
            if !is_legacy_blue {
                continue;
            }

            let mut wkey = HKEY::default();
            if RegCreateKeyW(HKEY_CURRENT_USER, PCWSTR(kw.as_ptr()), &mut wkey).is_err() {
                continue;
            }
            let set_dw = |name: PCWSTR, val: u32| {
                let b = val.to_le_bytes();
                let _ = RegSetValueExW(wkey, name, 0, REG_DWORD, Some(&b));
            };
            set_dw(w!("ScreenColors"), 0x07);
            set_dw(w!("PopupColors"), 0xF5);
            set_dw(w!("ColorTable00"), 0x0011_0E0D);
            set_dw(w!("ColorTable05"), 0x00DD_78C6);
            set_dw(w!("ColorTable06"), 0x007B_C0E5);
            set_dw(w!("ColorTable07"), 0x00F4_F3F4);
            set_dw(w!("WindowAlpha"), 224);

            let face: Vec<u16> = "JetBrainsMono NF"
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let face_bytes =
                core::slice::from_raw_parts(face.as_ptr() as *const u8, face.len() * 2);
            let _ = RegSetValueExW(wkey, w!("FaceName"), 0, REG_SZ, Some(face_bytes));
            let _ = RegCloseKey(wkey);
        }
    }
}

#[cfg(not(windows))]
fn migrate_legacy_blue_conhost() {}

#[cfg(windows)]
fn heal_startup_run_entry(app_root: &Path) {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ, RRF_RT_REG_SZ, RegCloseKey,
        RegGetValueW, RegOpenKeyExW, RegSetValueExW,
    };
    use windows::core::w;

    let exe = app_root.join("deskforge.exe");
    if !exe.is_file() {
        return;
    }
    let desired = format!("\"{}\"", exe.display());
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            0,
            KEY_READ | KEY_WRITE,
            &mut hkey,
        )
        .is_err()
        {
            return;
        }
        let mut sz = 0u32;
        let has_entry = RegGetValueW(
            hkey,
            None,
            w!("DeskForge"),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut sz),
        )
        .is_ok()
            && sz > 2;
        if has_entry {
            let wide: Vec<u16> = desired.encode_utf16().chain(std::iter::once(0)).collect();
            let bytes = core::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
            let _ = RegSetValueExW(hkey, w!("DeskForge"), 0, REG_SZ, Some(bytes));
        }
        let _ = RegCloseKey(hkey);
    }
}

#[cfg(not(windows))]
fn heal_startup_run_entry(_app_root: &Path) {}

fn has_missing_companion_tools(app_root: &Path) -> bool {
    let bin = app_root.join("bin");
    let has_cmd = |exe: &str| -> bool {
        if bin.join(exe).is_file() {
            return true;
        }
        std::env::var_os("PATH")
            .map(|pv| std::env::split_paths(&pv).any(|d| d.join(exe).is_file()))
            .unwrap_or(false)
    };
    if !has_cmd("starship.exe")
        || !has_cmd("fastfetch.exe")
        || !has_cmd("yazi.exe")
        || !has_cmd("ya.exe")
    {
        return true;
    }
    if !app_root.join("clink").join("clink.bat").is_file() {
        return true;
    }
    let has_nf = crate::win_desktop::list_installed_nerd_fonts()
        .iter()
        .any(|f| f.eq_ignore_ascii_case("JetBrainsMono NF"));
    !has_nf
}

/// Runs fast, idempotent startup self-migrations whenever DeskForge starts (and triggers
/// non-blocking companion tool provisioning in the background on version upgrades).
pub fn run_startup_migrations(app_root: &Path, cfg: &mut AppConfig) {
    let current_ver = env!("CARGO_PKG_VERSION");
    let version_changed = cfg.last_migrated_version != current_ver;
    let mut cfg_dirty = false;

    // 1. Normalize legacy Nerd Font v2 family name in config.local.toml & saved profiles
    if let Some(fixed) = normalize_legacy_font_name(&cfg.font_family) {
        cfg.font_family = fixed;
        cfg_dirty = true;
    }
    if version_changed {
        migrate_saved_wallpaper_profiles(app_root);
    }

    let is_installed = is_installed_app_root(app_root);

    // 2. Ensure %LOCALAPPDATA%\DeskForge\bin is in HKCU\Environment\Path & heal HKCU Run entry
    if is_installed {
        ensure_user_path_contains(&app_root.join("bin"));
        heal_startup_run_entry(app_root);
    }

    // 3. Auto-sync bundled Clink Lua scripts (starship.lua + deskforge_aliases.lua)
    let clink_src = app_root.join("rice").join("clink");
    if clink_src.is_dir() {
        if let Some(la) = std::env::var_os("LOCALAPPDATA") {
            let clink_user = PathBuf::from(la).join("clink");
            if clink_user.is_dir() || app_root.join("clink").is_dir() {
                let _ = sync_clink_lua_dir(&clink_src, &clink_user);
            }
        }
    }

    // 4. Terminal & Unified Shell migrations (PowerShell 5.1/7 profiles, Starship/Fastfetch seed, conhost de-blueing)
    if cfg.sync.terminal {
        migrate_legacy_blue_conhost();

        if let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
            let home_dir = PathBuf::from(home);
            let dot_cfg = home_dir.join(".config");
            let starship_dst = dot_cfg.join("starship.toml");
            let starship_src = app_root.join("rice").join("starship.toml");
            if !starship_dst.exists() && starship_src.is_file() {
                let _ = fs::create_dir_all(&dot_cfg);
                let _ = fs::copy(&starship_src, &starship_dst);
            }

            let ff_dir = dot_cfg.join("fastfetch");
            let ff_dst = ff_dir.join("config.jsonc");
            let ff_src = app_root.join("rice").join("fastfetch.jsonc");
            if !ff_dst.exists() && ff_src.is_file() {
                let _ = fs::create_dir_all(&ff_dir);
                let _ = fs::copy(&ff_src, &ff_dst);
            }

            let shell_common = app_root.join("rice").join("shell_common.ps1");
            if shell_common.is_file() && is_installed {
                let docs = home_dir.join("Documents");
                let profile_targets = [
                    docs.join("WindowsPowerShell").join("Microsoft.PowerShell_profile.ps1"),
                    docs.join("WindowsPowerShell").join("profile.ps1"),
                    docs.join("PowerShell").join("Microsoft.PowerShell_profile.ps1"),
                    docs.join("PowerShell").join("profile.ps1"),
                ];
                for prof in profile_targets {
                    let existing = fs::read_to_string(&prof).unwrap_or_default();
                    if let Some(updated) = ensure_powershell_profile_hook(&existing, &shell_common)
                    {
                        if let Some(parent) = prof.parent() {
                            let _ = fs::create_dir_all(parent);
                        }
                        let _ = fs::write(&prof, updated);
                    }
                }
            }
        }
    }

    // 5. On version bump in an installed DeskForge, silently provision any newly introduced Ricing tools
    if version_changed {
        cfg.last_migrated_version = current_ver.to_string();
        cfg_dirty = true;

        #[cfg(windows)]
        if is_installed && (cfg.sync.terminal || cfg.sync.yazi) {
            let install_script = app_root.join("install.ps1");
            if install_script.is_file() && has_missing_companion_tools(app_root) {
                let script_str = install_script.display().to_string();
                std::thread::spawn(move || {
                    let mut cmd = std::process::Command::new("powershell.exe");
                    cmd.args([
                        "-NoProfile",
                        "-NonInteractive",
                        "-ExecutionPolicy",
                        "Bypass",
                        "-File",
                        &script_str,
                        "-ToolsOnly",
                    ]);
                    cmd.creation_flags(CREATE_NO_WINDOW);
                    let _ = cmd.status();
                });
            }
        }
    }

    if cfg_dirty {
        let _ = cfg.save(app_root);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::WidgetPermissions;

    #[test]
    fn normalizes_legacy_nerd_font_v2_names() {
        assert_eq!(
            normalize_legacy_font_name("JetBrainsMono Nerd Font").as_deref(),
            Some("JetBrainsMono NF")
        );
        assert_eq!(
            normalize_legacy_font_name("jetbrainsmono nerd font mono").as_deref(),
            Some("JetBrainsMono NFM")
        );
        assert_eq!(normalize_legacy_font_name("JetBrainsMono NF"), None);
    }

    #[test]
    fn powershell_profile_hook_is_idempotent_and_heals_stale_paths() {
        let target = Path::new(r"C:\Users\alice\AppData\Local\DeskForge\rice\shell_common.ps1");
        let added = ensure_powershell_profile_hook("# user aliases\r\nSet-Alias g git\r\n", target)
            .expect("should inject hook");
        assert!(added.contains("Set-Alias g git"));
        assert!(added.contains("shell_common.ps1"));

        // Second pass must be a no-op
        assert!(ensure_powershell_profile_hook(&added, target).is_none());

        // Stale path from moved install must be updated in place without duplicating
        let moved = Path::new(r"D:\DeskForge\rice\shell_common.ps1");
        let healed = ensure_powershell_profile_hook(&added, moved).expect("should heal stale path");
        assert!(healed.contains(r"D:\DeskForge\rice\shell_common.ps1"));
        assert!(!healed.contains(r"C:\Users\alice"));
        assert_eq!(healed.matches("shell_common.ps1").count(), 2); // Test-Path + dot-source on 1 line
    }

    #[test]
    fn manifest_upgrade_preserves_user_layout_scale_and_shell_allowlist() {
        let user = WidgetManifest {
            id: "weather-hud".into(),
            name: "Wetter".into(),
            x: 1420,
            y: 340,
            width: 310,
            height: 175,
            scale: 1.25,
            enabled: false,
            locked: true,
            monitor: Some(1),
            permissions: WidgetPermissions {
                system_stats: false,
                http: true,
                storage: true,
                shell: vec!["curl".into()],
            },
        };
        let release = WidgetManifest {
            id: "weather-hud".into(),
            name: "Atmosphere & Sun Arc".into(),
            x: 40,
            y: 40,
            width: 300,
            height: 170,
            scale: 1.0,
            enabled: true,
            locked: false,
            monitor: Some(0),
            permissions: WidgetPermissions {
                system_stats: true,
                http: true,
                storage: true,
                shell: vec!["untrusted".into()],
            },
        };
        let merged = merge_widget_manifest_on_upgrade(&user, &release);
        assert_eq!(merged.name, "Atmosphere & Sun Arc");
        assert_eq!((merged.x, merged.y), (1420, 340));
        assert_eq!(merged.scale, 1.25);
        assert!(!merged.enabled);
        assert!(merged.locked);
        assert_eq!(merged.monitor, Some(1));
        assert!(merged.permissions.system_stats);
        assert_eq!(merged.permissions.shell, vec!["curl".to_string()]);
    }

    #[test]
    fn syncs_clink_lua_scripts_only_when_changed() {
        let dir = std::env::temp_dir().join(format!(
            "df-clink-sync-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let src = dir.join("src");
        let dst = dir.join("dst");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("starship.lua"), "-- v2").unwrap();
        fs::write(src.join("notes.txt"), "ignored").unwrap();

        assert_eq!(sync_clink_lua_dir(&src, &dst), 1);
        assert_eq!(fs::read_to_string(dst.join("starship.lua")).unwrap(), "-- v2");
        assert!(!dst.join("notes.txt").exists());
        // Second call is idempotent (0 writes)
        assert_eq!(sync_clink_lua_dir(&src, &dst), 0);

        let _ = fs::remove_dir_all(&dir);
    }
}
