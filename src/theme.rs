use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemePalette {
    pub id: String,
    pub name: String,
    pub fg: String,
    pub fg_muted: String,
    pub accent: String,
    pub accent_2: String,
    pub accent_glow: String,
    pub line: String,
    pub shadow: String,
    pub surface: String,
}

/// Reads the user's active Windows wallpaper path (`SPI_GETDESKWALLPAPER`),
/// downsamples it quickly, and extracts a cohesive palette (fg, fg_muted, accent, accent_2, glow, line, shadow)
/// so all widgets blend seamlessly with the wallpaper.
#[cfg(windows)]
fn extract_wallpaper_theme() -> Option<ThemePalette> {
    use image::imageops::FilterType;
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };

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
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let path_str = String::from_utf16_lossy(&buf[..len]).trim().to_string();
    if path_str.is_empty() {
        return None;
    }
    let path = PathBuf::from(path_str);
    if !path.is_file() {
        return None;
    }

    let img = image::ImageReader::open(&path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    let small = img.resize_exact(96, 54, FilterType::Triangle).to_rgba8();

    // 12 hue buckets (30 deg each) to pick two distinct, harmonious vibrant accent colors
    let mut bucket_score = [0.0f64; 12];
    let mut bucket_r = [0.0f64; 12];
    let mut bucket_g = [0.0f64; 12];
    let mut bucket_b = [0.0f64; 12];
    let mut bucket_w = [0.0f64; 12];

    let mut lum_sum = 0.0f64;
    let mut total_px = 0.0f64;
    let mut dark_r = 0.0f64;
    let mut dark_g = 0.0f64;
    let mut dark_b = 0.0f64;
    let mut dark_count = 0.0f64;

    for px in small.pixels() {
        let [r, g, b, _] = px.0;
        let rf = r as f64 / 255.0;
        let gf = g as f64 / 255.0;
        let bf = b as f64 / 255.0;

        let lum = 0.2126 * rf + 0.7152 * gf + 0.0722 * bf;
        lum_sum += lum;
        total_px += 1.0;

        if lum < 0.35 {
            dark_r += r as f64;
            dark_g += g as f64;
            dark_b += b as f64;
            dark_count += 1.0;
        }

        let max_c = rf.max(gf).max(bf);
        let min_c = rf.min(gf).min(bf);
        let delta = max_c - min_c;
        let sat = if max_c > 0.001 { delta / max_c } else { 0.0 };

        if sat < 0.16 || lum < 0.08 || lum > 0.94 {
            continue;
        }

        let hue = if delta < 1e-6 {
            0.0
        } else if (max_c - rf).abs() < 1e-6 {
            60.0 * (((gf - bf) / delta).rem_euclid(6.0))
        } else if (max_c - gf).abs() < 1e-6 {
            60.0 * (((bf - rf) / delta) + 2.0)
        } else {
            60.0 * (((rf - gf) / delta) + 4.0)
        };

        let bi = ((hue / 30.0).floor() as usize).min(11);
        let weight = sat * sat * (1.0 - (lum - 0.52).abs() * 1.1).max(0.1);
        bucket_score[bi] += weight;
        bucket_r[bi] += r as f64 * weight;
        bucket_g[bi] += g as f64 * weight;
        bucket_b[bi] += b as f64 * weight;
        bucket_w[bi] += weight;
    }

    let avg_lum = if total_px > 0.0 {
        lum_sum / total_px
    } else {
        0.25
    };
    let is_light_bg = avg_lum > 0.62;

    // Pick strongest hue bucket for accent 1, and strongest non-adjacent bucket for accent 2
    let mut best1 = 0usize;
    for i in 1..12 {
        if bucket_score[i] > bucket_score[best1] {
            best1 = i;
        }
    }

    let mut best2 = (best1 + 2) % 12;
    let mut best2_score = -1.0f64;
    for i in 0..12 {
        let dist = ((i as i32 - best1 as i32).abs()).min(12 - (i as i32 - best1 as i32).abs());
        if dist >= 2 && bucket_score[i] > best2_score {
            best2_score = bucket_score[i];
            best2 = i;
        }
    }

    let total_sat_weight: f64 = bucket_w.iter().sum();
    let is_monochrome = total_sat_weight < (total_px * 0.008);

    let (c1, c2) = if is_monochrome {
        // Pure monochrome/grayscale wallpaper -> crisp silver & warm slate tones (never baby-blue!)
        ((232u8, 236u8, 242u8), (156u8, 163u8, 175u8))
    } else {
        let normalize_rgb = |bi: usize, fallback: (u8, u8, u8)| -> (u8, u8, u8) {
            if bucket_w[bi] <= 0.01 {
                return fallback;
            }
            let mut r = (bucket_r[bi] / bucket_w[bi]).round() as u8;
            let mut g = (bucket_g[bi] / bucket_w[bi]).round() as u8;
            let mut b = (bucket_b[bi] / bucket_w[bi]).round() as u8;

            let l = 0.2126 * (r as f32 / 255.0)
                + 0.7152 * (g as f32 / 255.0)
                + 0.0722 * (b as f32 / 255.0);
            if l < 0.48 {
                r = r.saturating_add(65);
                g = g.saturating_add(65);
                b = b.saturating_add(65);
            }
            (r, g, b)
        };

        let p1 = normalize_rgb(best1, (226, 232, 240));
        let p2 = normalize_rgb(
            best2,
            (
                p1.0.saturating_add(28),
                p1.1.saturating_add(24),
                p1.2.saturating_add(36),
            ),
        );
        (p1, p2)
    };

    // Derive cohesive dark matte surface tinted subtly from the wallpaper's own darkest tones
    let (sr, sg, sb) = if dark_count > 5.0 {
        let dr = ((dark_r / dark_count) * 0.35).round().clamp(10.0, 26.0) as u8;
        let dg = ((dark_g / dark_count) * 0.35).round().clamp(10.0, 26.0) as u8;
        let db = ((dark_b / dark_count) * 0.35).round().clamp(12.0, 30.0) as u8;
        (dr, dg, db)
    } else {
        (14, 16, 20)
    };

    let _ = is_light_bg;
    Some(ThemePalette {
        id: "wallpaper".into(),
        name: "Wallpaper Auto".into(),
        fg: "#f4f6fa".into(),
        fg_muted: "rgba(244, 246, 250, 0.58)".into(),
        accent: format!("#{:02x}{:02x}{:02x}", c1.0, c1.1, c1.2),
        accent_2: format!("#{:02x}{:02x}{:02x}", c2.0, c2.1, c2.2),
        accent_glow: format!("rgba({}, {}, {}, 0.45)", c1.0, c1.1, c1.2),
        line: "rgba(255, 255, 255, 0.11)".into(),
        shadow: "rgba(0, 0, 0, 0.45)".into(),
        surface: format!("rgba({}, {}, {}, 0.78)", sr, sg, sb),
    })
}

#[cfg(not(windows))]
fn extract_wallpaper_theme() -> Option<ThemePalette> {
    None
}

/// Reads the user's Windows accent color from the registry (`HKCU\Software\Microsoft\Windows\DWM\AccentColor`).
#[cfg(windows)]
fn read_windows_accent() -> Option<(String, String, String)> {
    use windows::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_DWORD, RegGetValueW,
    };
    use windows::core::w;

    let mut value: u32 = 0;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    let mut kind = REG_DWORD;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\DWM"),
            w!("AccentColor"),
            RRF_RT_REG_DWORD,
            Some(&mut kind),
            Some(&mut value as *mut u32 as *mut core::ffi::c_void),
            Some(&mut size),
        )
    };
    if status.is_err() {
        return None;
    }
    let r = (value & 0xFF) as u8;
    let g = ((value >> 8) & 0xFF) as u8;
    let b = ((value >> 16) & 0xFF) as u8;

    let r2 = r.saturating_add(42);
    let g2 = g.saturating_add(42);
    let b2 = b.saturating_add(52);

    Some((
        format!("#{:02x}{:02x}{:02x}", r, g, b),
        format!("#{:02x}{:02x}{:02x}", r2, g2, b2),
        format!("rgba({}, {}, {}, 0.72)", r, g, b),
    ))
}

#[cfg(not(windows))]
fn read_windows_accent() -> Option<(String, String, String)> {
    None
}

pub fn all_themes() -> Vec<ThemePalette> {
    let (win_acc, win_acc2, win_glow) = read_windows_accent().unwrap_or_else(|| {
        (
            "#38bdf8".into(),
            "#818cf8".into(),
            "rgba(56, 189, 248, 0.72)".into(),
        )
    });

    let wp_theme = extract_wallpaper_theme().unwrap_or_else(|| ThemePalette {
        id: "wallpaper".into(),
        name: "Wallpaper Auto".into(),
        fg: "#f4f6fa".into(),
        fg_muted: "rgba(244, 246, 250, 0.58)".into(),
        accent: "#e2e8f0".into(),
        accent_2: "#94a3b8".into(),
        accent_glow: "rgba(226, 232, 240, 0.45)".into(),
        line: "rgba(255, 255, 255, 0.11)".into(),
        shadow: "rgba(0, 0, 0, 0.45)".into(),
        surface: "rgba(14, 16, 20, 0.78)".into(),
    });

    vec![
        wp_theme,
        ThemePalette {
            id: "aether".into(),
            name: "Aether Cyan".into(),
            fg: "#f8fafc".into(),
            fg_muted: "rgba(248, 250, 252, 0.60)".into(),
            accent: "#38bdf8".into(),
            accent_2: "#818cf8".into(),
            accent_glow: "rgba(56, 189, 248, 0.55)".into(),
            line: "rgba(255, 255, 255, 0.11)".into(),
            shadow: "rgba(0, 0, 0, 0.48)".into(),
            surface: "rgba(12, 16, 24, 0.78)".into(),
        },
        ThemePalette {
            id: "swiss".into(),
            name: "Swiss Mono".into(),
            fg: "#ffffff".into(),
            fg_muted: "rgba(255, 255, 255, 0.56)".into(),
            accent: "#f1f5f9".into(),
            accent_2: "#94a3b8".into(),
            accent_glow: "rgba(255, 255, 255, 0.40)".into(),
            line: "rgba(255, 255, 255, 0.12)".into(),
            shadow: "rgba(0, 0, 0, 0.50)".into(),
            surface: "rgba(14, 15, 18, 0.80)".into(),
        },
        ThemePalette {
            id: "catppuccin".into(),
            name: "Catppuccin".into(),
            fg: "#cdd6f4".into(),
            fg_muted: "rgba(205, 214, 244, 0.60)".into(),
            accent: "#cba6f7".into(),
            accent_2: "#89b4fa".into(),
            accent_glow: "rgba(203, 166, 247, 0.50)".into(),
            line: "rgba(205, 214, 244, 0.12)".into(),
            shadow: "rgba(17, 17, 27, 0.55)".into(),
            surface: "rgba(24, 24, 37, 0.82)".into(),
        },
        ThemePalette {
            id: "nord".into(),
            name: "Nord Frost".into(),
            fg: "#eceff4".into(),
            fg_muted: "rgba(216, 222, 233, 0.62)".into(),
            accent: "#88c0d0".into(),
            accent_2: "#81a1c1".into(),
            accent_glow: "rgba(136, 192, 208, 0.50)".into(),
            line: "rgba(236, 239, 244, 0.12)".into(),
            shadow: "rgba(20, 26, 36, 0.55)".into(),
            surface: "rgba(30, 36, 48, 0.82)".into(),
        },
        ThemePalette {
            id: "amber".into(),
            name: "Cyber Amber".into(),
            fg: "#fffbeb".into(),
            fg_muted: "rgba(254, 243, 199, 0.60)".into(),
            accent: "#f59e0b".into(),
            accent_2: "#fb7185".into(),
            accent_glow: "rgba(245, 158, 11, 0.55)".into(),
            line: "rgba(254, 243, 199, 0.12)".into(),
            shadow: "rgba(0, 0, 0, 0.55)".into(),
            surface: "rgba(20, 16, 12, 0.82)".into(),
        },
        ThemePalette {
            id: "sakura".into(),
            name: "Sakura Mist".into(),
            fg: "#fff1f2".into(),
            fg_muted: "rgba(255, 228, 230, 0.60)".into(),
            accent: "#f472b6".into(),
            accent_2: "#c084fc".into(),
            accent_glow: "rgba(244, 114, 182, 0.50)".into(),
            line: "rgba(255, 228, 230, 0.12)".into(),
            shadow: "rgba(18, 10, 20, 0.55)".into(),
            surface: "rgba(24, 15, 22, 0.80)".into(),
        },
        ThemePalette {
            id: "windows".into(),
            name: "Windows Akzent".into(),
            fg: "#f8fafc".into(),
            fg_muted: "rgba(248, 250, 252, 0.60)".into(),
            accent: win_acc,
            accent_2: win_acc2,
            accent_glow: win_glow,
            line: "rgba(255, 255, 255, 0.11)".into(),
            shadow: "rgba(0, 0, 0, 0.48)".into(),
            surface: "rgba(14, 16, 22, 0.78)".into(),
        },
    ]
}

pub fn resolve_theme(id: &str) -> ThemePalette {
    let themes = all_themes();
    themes
        .iter()
        .find(|t| t.id.eq_ignore_ascii_case(id))
        .cloned()
        .unwrap_or_else(|| themes.into_iter().next().unwrap())
}

/// Generates a tiny JS snippet that applies `--df-*` CSS custom properties onto `:root`
/// and dispatches a `deskforge:theme` event so Canvas/SVG widgets can update live.
pub fn theme_apply_js(theme: &ThemePalette) -> String {
    let payload = serde_json::to_string(theme).unwrap_or_else(|_| "{}".to_string());
    format!(
        r#"(() => {{
  const t = {payload};
  const r = document.documentElement;
  if (r && r.style) {{
    r.style.setProperty('--df-fg', t.fg);
    r.style.setProperty('--df-fg-muted', t.fg_muted);
    r.style.setProperty('--df-accent', t.accent);
    r.style.setProperty('--df-accent-2', t.accent_2);
    r.style.setProperty('--df-accent-glow', t.accent_glow);
    r.style.setProperty('--df-line', t.line);
    r.style.setProperty('--df-shadow', t.shadow);
    r.style.setProperty('--df-surface', t.surface);
  }}
  window.__deskforgeTheme = t;
  window.dispatchEvent(new CustomEvent('deskforge:theme', {{ detail: t }}));
}})();"#
    )
}

fn parse_hex_rgb(hex: &str) -> (u8, u8, u8) {
    let s = hex.trim().trim_start_matches('#');
    if s.len() >= 6 {
        let r = u8::from_str_radix(&s[0..2], 16).unwrap_or(200);
        let g = u8::from_str_radix(&s[2..4], 16).unwrap_or(140);
        let b = u8::from_str_radix(&s[4..6], 16).unwrap_or(155);
        return (r, g, b);
    }
    (200, 140, 155)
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
        (14, 16, 20)
    }
}

/// Syncs DeskForge's active wallpaper/theme palette (and current wallpaper preview)
/// into `<app_root>/chrome-theme/` and `<app_root>/chrome-newtab/` whenever those folders exist.
pub fn sync_chrome_theme(app_root: &std::path::Path, theme: &ThemePalette) {
    let (sr, sg, sb) = parse_surface_rgb(&theme.surface);
    let (ar, ag, ab) = parse_hex_rgb(&theme.accent);
    let (fr, fg_c, fb) = parse_hex_rgb(&theme.fg);

    // 1. Update Chrome UI theme manifest.json
    let theme_dir = app_root.join("chrome-theme");
    if theme_dir.is_dir() {
        let frame = [sr.saturating_sub(2), sg.saturating_sub(2), sb.saturating_sub(2)];
        let frame_inact = [sr.saturating_sub(4), sg.saturating_sub(4), sb.saturating_sub(4)];
        let toolbar = [sr.saturating_add(8), sg.saturating_add(7), sb.saturating_add(8)];
        let omnibox = [sr.saturating_add(1), sg.saturating_add(1), sb.saturating_add(1)];
        let bg_tab = [sr.saturating_add(2), sg.saturating_add(1), sb.saturating_add(2)];
        let manifest = serde_json::json!({
            "manifest_version": 3,
            "name": format!("DeskForge — {}", theme.name),
            "version": "1.0.0",
            "description": "Live wallpaper-derived Chrome theme synced by DeskForge.",
            "theme": {
                "colors": {
                    "frame": frame,
                    "frame_inactive": frame_inact,
                    "frame_incognito": [10, 8, 12],
                    "frame_incognito_inactive": [8, 6, 10],
                    "toolbar": toolbar,
                    "tab_text": [fr, fg_c, fb],
                    "tab_background_text": [
                        ((fr as u16 * 62 + sr as u16 * 38) / 100) as u8,
                        ((fg_c as u16 * 62 + sg as u16 * 38) / 100) as u8,
                        ((fb as u16 * 62 + sb as u16 * 38) / 100) as u8
                    ],
                    "background_tab": bg_tab,
                    "background_tab_inactive": frame_inact,
                    "bookmark_text": [
                        ((fr as u16 * 82 + ar as u16 * 18) / 100) as u8,
                        ((fg_c as u16 * 82 + ag as u16 * 18) / 100) as u8,
                        ((fb as u16 * 82 + ab as u16 * 18) / 100) as u8
                    ],
                    "toolbar_button_icon": [
                        ((fr as u16 * 75 + ar as u16 * 25) / 100) as u8,
                        ((fg_c as u16 * 75 + ag as u16 * 25) / 100) as u8,
                        ((fb as u16 * 75 + ab as u16 * 25) / 100) as u8
                    ],
                    "omnibox_background": omnibox,
                    "omnibox_text": [fr, fg_c, fb],
                    "ntp_background": frame,
                    "ntp_text": [fr, fg_c, fb],
                    "ntp_link": [ar, ag, ab],
                    "ntp_header": toolbar
                }
            }
        });
        if let Ok(pretty) = serde_json::to_string_pretty(&manifest) {
            let _ = std::fs::write(theme_dir.join("manifest.json"), pretty);
        }
    }

    // 2. Update Chrome New Tab theme.js + wallpaper.jpg
    let ntp_dir = app_root.join("chrome-newtab");
    if ntp_dir.is_dir() {
        let mut has_wallpaper = false;
        #[cfg(windows)]
        {
            let mons = crate::win_desktop::list_monitors();
            if let Some(primary) = mons.first() {
                if let Ok(wp_path) = crate::win_desktop::get_wallpaper_for_monitor(primary) {
                    let dst_wp = ntp_dir.join("wallpaper.jpg");
                    let needs_copy = match (
                        std::fs::metadata(&wp_path).and_then(|m| m.modified()),
                        std::fs::metadata(&dst_wp).and_then(|m| m.modified()),
                    ) {
                        (Ok(src_t), Ok(dst_t)) => src_t > dst_t,
                        _ => true,
                    };
                    if needs_copy {
                        if let Ok(img) = image::ImageReader::open(&wp_path)
                            .and_then(|r| r.with_guessed_format())
                            .map_err(|_| ())
                            .and_then(|r| r.decode().map_err(|_| ()))
                        {
                            let resized = img.thumbnail(1920, 1080);
                            if resized.save(&dst_wp).is_ok() {
                                has_wallpaper = true;
                            }
                        }
                    } else if dst_wp.is_file() {
                        has_wallpaper = true;
                    }
                }
            }
        }

        let payload = serde_json::json!({
            "id": theme.id,
            "name": theme.name,
            "fg": theme.fg,
            "fg_muted": theme.fg_muted,
            "accent": theme.accent,
            "accent_2": theme.accent_2,
            "accent_glow": theme.accent_glow,
            "line": theme.line,
            "shadow": theme.shadow,
            "surface": theme.surface,
            "bg_hex": format!("#{:02x}{:02x}{:02x}", sr.saturating_sub(2), sg.saturating_sub(2), sb.saturating_sub(2)),
            "accent_rgb": [ar, ag, ab],
            "surface_rgb": [sr, sg, sb],
            "has_wallpaper": has_wallpaper,
        });
        let js = format!(
            "// Auto-generated live by DeskForge\nwindow.DESKFORGE_LIVE_THEME = {};\n",
            serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".into())
        );
        let _ = std::fs::write(ntp_dir.join("theme.js"), js);
    }

    // 3. Also sync Starship, Windows Terminal, and Fastfetch if present
    sync_starship_theme(theme);
    sync_windows_terminal_theme(theme);
    sync_fastfetch_theme(theme);
}

fn update_starship_toml_accent(raw: &str, accent_hex: &str) -> String {
    let mut section = String::new();
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed.to_string();
            out.push(line.to_string());
            continue;
        }
        if section == "[directory]" && trimmed.starts_with("style = ") {
            out.push(format!("style = \"bold {}\"", accent_hex));
        } else if section == "[character]" && trimmed.starts_with("success_symbol = ") {
            out.push(format!("success_symbol = \"[❯](bold {})\"", accent_hex));
        } else {
            out.push(line.to_string());
        }
    }
    let mut joined = out.join("\n");
    if raw.ends_with('\n') {
        joined.push('\n');
    }
    joined
}

fn sync_starship_theme(theme: &ThemePalette) {
    let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) else {
        return;
    };
    let path = PathBuf::from(home).join(".config").join("starship.toml");
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return;
    };
    let updated = update_starship_toml_accent(&raw, &theme.accent);
    if updated != raw {
        let _ = std::fs::write(&path, updated);
    }
}

fn update_wt_settings_json(raw: &str, theme: &ThemePalette) -> Option<String> {
    let mut root: serde_json::Value = serde_json::from_str(raw).ok()?;
    let schemes = root.get_mut("schemes")?.as_array_mut()?;
    let (sr, sg, sb) = parse_surface_rgb(&theme.surface);
    let (ar, ag, ab) = parse_hex_rgb(&theme.accent);

    let bg_hex = format!(
        "#{:02X}{:02X}{:02X}",
        sr.saturating_sub(2),
        sg.saturating_sub(2),
        sb.saturating_sub(2)
    );
    let sel_hex = format!(
        "#{:02X}{:02X}{:02X}",
        sr.saturating_add(ar / 5),
        sg.saturating_add(ag / 5),
        sb.saturating_add(ab / 5)
    );
    let acc_hex = theme.accent.to_uppercase();
    let fg_hex = theme.fg.to_uppercase();

    let mut changed = false;
    for scheme in schemes.iter_mut() {
        let is_df = scheme
            .get("name")
            .and_then(|v| v.as_str())
            .map(|n| n == "DeskForge Obsidian")
            .unwrap_or(false);
        if is_df {
            if let Some(obj) = scheme.as_object_mut() {
                obj.insert("background".into(), serde_json::Value::String(bg_hex.clone()));
                obj.insert("foreground".into(), serde_json::Value::String(fg_hex.clone()));
                obj.insert("cursorColor".into(), serde_json::Value::String(acc_hex.clone()));
                obj.insert(
                    "selectionBackground".into(),
                    serde_json::Value::String(sel_hex.clone()),
                );
                changed = true;
            }
        }
    }
    if !changed {
        return None;
    }
    serde_json::to_string_pretty(&root).ok()
}

#[cfg(windows)]
fn sync_windows_terminal_theme(theme: &ThemePalette) {
    let Ok(local_app_data) = std::env::var("LOCALAPPDATA") else {
        return;
    };
    let pkgs = PathBuf::from(local_app_data).join("Packages");
    let Ok(entries) = std::fs::read_dir(&pkgs) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if !name_str.starts_with("Microsoft.WindowsTerminal") {
            continue;
        }
        let settings_path = entry.path().join("LocalState").join("settings.json");
        let Ok(raw) = std::fs::read_to_string(&settings_path) else {
            continue;
        };
        if let Some(updated) = update_wt_settings_json(&raw, theme) {
            let tmp_path = settings_path.with_extension("json.df-tmp");
            if std::fs::write(&tmp_path, updated).is_ok() {
                let _ = std::fs::rename(&tmp_path, &settings_path);
            }
        }
    }
}

#[cfg(not(windows))]
fn sync_windows_terminal_theme(_theme: &ThemePalette) {}

fn update_fastfetch_json(raw: &str, theme: &ThemePalette) -> Option<String> {
    let mut root: serde_json::Value = serde_json::from_str(raw).ok()?;
    let (sr, sg, sb) = parse_surface_rgb(&theme.surface);
    let (ar, ag, ab) = parse_hex_rgb(&theme.accent);
    let track_hex = format!(
        "#{:02x}{:02x}{:02x}",
        sr.saturating_add(ar / 6),
        sg.saturating_add(ag / 6),
        sb.saturating_add(ab / 6)
    );

    if let Some(disp) = root.get_mut("display").and_then(|v| v.as_object_mut()) {
        if let Some(colors) = disp.get_mut("color").and_then(|v| v.as_object_mut()) {
            colors.insert("keys".into(), serde_json::Value::String(theme.accent.clone()));
            colors.insert("title".into(), serde_json::Value::String(theme.fg.clone()));
        }
        if let Some(bar_colors) = disp
            .get_mut("bar")
            .and_then(|b| b.get_mut("color"))
            .and_then(|v| v.as_object_mut())
        {
            bar_colors.insert(
                "elapsed".into(),
                serde_json::Value::String(theme.accent.clone()),
            );
            bar_colors.insert("total".into(), serde_json::Value::String(track_hex));
        }
    }

    if let Some(mods) = root.get_mut("modules").and_then(|v| v.as_array_mut()) {
        let title_fmt = format!(
            "{{#1;38;2;{};{};{}}}{{user-name}}{{#38;2;94;77;85}}@{{#38;2;244;239;241}}{{host-name}}{{#}}",
            ar, ag, ab
        );
        let sep_fmt = format!(
            "{{#38;2;{};{};{}}}─────────────────────────────────────────{{#}}",
            sr.saturating_add(ar / 6),
            sg.saturating_add(ag / 6),
            sb.saturating_add(ab / 6)
        );
        for m in mods.iter_mut() {
            if let Some(obj) = m.as_object_mut() {
                match obj.get("type").and_then(|v| v.as_str()) {
                    Some("title") => {
                        obj.insert("format".into(), serde_json::Value::String(title_fmt.clone()));
                    }
                    Some("custom") => {
                        obj.insert("format".into(), serde_json::Value::String(sep_fmt.clone()));
                    }
                    _ => {}
                }
            }
        }
    }

    serde_json::to_string_pretty(&root).ok()
}

fn sync_fastfetch_theme(theme: &ThemePalette) {
    let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) else {
        return;
    };
    let path = PathBuf::from(home)
        .join(".config")
        .join("fastfetch")
        .join("config.jsonc");
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return;
    };
    if let Some(updated) = update_fastfetch_json(&raw, theme) {
        let _ = std::fs::write(&path, updated);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_known_and_fallback_themes() {
        let cat = resolve_theme("catppuccin");
        assert_eq!(cat.id, "catppuccin");
        assert_eq!(cat.accent, "#cba6f7");

        let fallback = resolve_theme("nonexistent-theme");
        assert_eq!(fallback.id, "wallpaper");
    }

    #[test]
    fn theme_js_contains_css_vars() {
        let js = theme_apply_js(&resolve_theme("nord"));
        assert!(js.contains("--df-accent"));
        assert!(js.contains("#88c0d0"));
        assert!(js.contains("deskforge:theme"));
    }

    #[test]
    fn starship_sync_updates_directory_and_character_accent() {
        let sample = "[directory]\nstyle = \"bold #112233\"\n\n[character]\nsuccess_symbol = \"[❯](bold #112233)\"\nerror_symbol = \"[❯](bold #e06c75)\"\n";
        let out = update_starship_toml_accent(sample, "#88c0d0");
        assert!(out.contains("style = \"bold #88c0d0\""));
        assert!(out.contains("success_symbol = \"[❯](bold #88c0d0)\""));
        assert!(out.contains("error_symbol = \"[❯](bold #e06c75)\""));
    }

    #[test]
    fn wt_sync_updates_only_deskforge_obsidian() {
        let sample = r##"{"schemes":[{"name":"Other","cursorColor":"#000000"},{"name":"DeskForge Obsidian","background":"#000000","foreground":"#ffffff","cursorColor":"#111111","selectionBackground":"#222222"}]}"##;
        let nord = resolve_theme("nord");
        let updated = update_wt_settings_json(sample, &nord).expect("should update");
        assert!(updated.contains("#88C0D0"));
        assert!(updated.contains("\"name\": \"Other\""));
        assert!(updated.contains("#000000"));
    }

    #[test]
    fn fastfetch_sync_updates_keys_and_ansi_title() {
        let sample = r##"{"display":{"color":{"keys":"#111111","title":"#ffffff"},"bar":{"color":{"elapsed":"#111111","total":"#222222"}}},"modules":[{"type":"title","format":"old"},{"type":"custom","format":"old"}]}"##;
        let nord = resolve_theme("nord");
        let updated = update_fastfetch_json(sample, &nord).expect("should update");
        assert!(updated.contains("\"keys\": \"#88c0d0\""));
        assert!(updated.contains("38;2;136;192;208"));
    }
}
