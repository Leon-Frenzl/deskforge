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

/// Linearized WCAG 2.1 relative luminance for 8-bit sRGB channels (0.0 = black, 1.0 = white).
fn rel_lum(r: u8, g: u8, b: u8) -> f64 {
    let lin = |c: u8| -> f64 {
        let s = c as f64 / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

fn contrast_ratio(l1: f64, l2: f64) -> f64 {
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f64, f64, f64) {
    let rf = r as f64 / 255.0;
    let gf = g as f64 / 255.0;
    let bf = b as f64 / 255.0;
    let max_c = rf.max(gf).max(bf);
    let min_c = rf.min(gf).min(bf);
    let l = (max_c + min_c) * 0.5;
    let d = max_c - min_c;
    if d < 1e-6 {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 {
        d / (2.0 - max_c - min_c)
    } else {
        d / (max_c + min_c)
    };
    let h = if (max_c - rf).abs() < 1e-6 {
        60.0 * (((gf - bf) / d).rem_euclid(6.0))
    } else if (max_c - gf).abs() < 1e-6 {
        60.0 * (((bf - rf) / d) + 2.0)
    } else {
        60.0 * (((rf - gf) / d) + 4.0)
    };
    (h, s, l)
}

fn hsl_to_rgb(h: f64, s: f64, l: f64) -> (u8, u8, u8) {
    let s = s.clamp(0.0, 1.0);
    let l = l.clamp(0.0, 1.0);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let h_prime = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (h_prime % 2.0 - 1.0).abs());
    let (r1, g1, b1) = match h_prime as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c * 0.5;
    (
        ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

/// Adjusts an accent color's lightness in HSL so it achieves strong WCAG contrast against the
/// wallpaper's background luminance (`bg_lum`), darkening on light wallpapers and lifting on
/// dark/mid-tone wallpapers while preserving the original hue.
fn tune_accent_for_bg(rgb: (u8, u8, u8), bg_lum: f64, is_light_bg: bool, target_cr: f64) -> (u8, u8, u8) {
    let (h, mut s, mut l) = rgb_to_hsl(rgb.0, rgb.1, rgb.2);
    // Keep focal accents vivid without becoming neon-garish
    if s > 0.12 {
        s = s.clamp(0.48, 0.86);
    }
    // Start in an aesthetically pleasing band for the background polarity
    l = if is_light_bg {
        l.clamp(0.24, 0.48)
    } else {
        l.clamp(0.56, 0.88)
    };

    for _ in 0..24 {
        let cand = hsl_to_rgb(h, s, l);
        let cr = contrast_ratio(rel_lum(cand.0, cand.1, cand.2), bg_lum);
        if cr >= target_cr {
            return cand;
        }
        if is_light_bg {
            l = (l - 0.03).max(0.16);
        } else {
            l = (l + 0.035).min(0.95);
            // If lifting toward cream/white on a bright mid-tone bg (like orange), gently soften saturation
            if l > 0.82 {
                s = (s * 0.90).max(0.18);
            }
        }
    }
    hsl_to_rgb(h, s, l)
}

/// Extracts a perceptually balanced, WCAG-contrast-safe `ThemePalette` from any wallpaper image.
/// - Measures perimeter/widget-region luminance separately from center subjects so light/white
///   wallpapers automatically switch to dark ink + rich deep accents, while dark/mid-tone
///   wallpapers (e.g. orange, slate, night) keep crisp off-white typography + lifted accents.
/// - Uses 160x90 sampling + 24 hue buckets + vivid focal-pop detection so even small iconic
///   accents (e.g. 0.4% crimson horns on a B&W/white wallpaper) are extracted cleanly instead
///   of falling back to grayscale, while truly B&W wallpapers stay pure monochrome.
pub fn extract_theme_from_image(img: &image::DynamicImage) -> ThemePalette {
    use image::imageops::FilterType;

    const W: u32 = 160;
    const H: u32 = 90;
    let small = img.resize_exact(W, H, FilterType::Triangle).to_rgba8();

    // 24 hue buckets (15 deg each)
    let mut bucket_score = [0.0f64; 24];
    let mut bucket_r = [0.0f64; 24];
    let mut bucket_g = [0.0f64; 24];
    let mut bucket_b = [0.0f64; 24];
    let mut bucket_w = [0.0f64; 24];
    let mut bucket_vivid_px = [0u32; 24];
    let mut bucket_total_px = [0u32; 24];

    let mut bg_lum_sum = 0.0f64;
    let mut bg_r_sum = 0.0f64;
    let mut bg_g_sum = 0.0f64;
    let mut bg_b_sum = 0.0f64;
    let mut bg_weight_sum = 0.0f64;
    let mut perim_light_px = 0.0f64;
    let mut perim_px = 0.0f64;

    let mut dark_r = 0.0f64;
    let mut dark_g = 0.0f64;
    let mut dark_b = 0.0f64;
    let mut dark_count = 0.0f64;
    let total_px = (W * H) as f64;

    for (x, y, px) in small.enumerate_pixels() {
        let [r, g, b, _] = px.0;
        let rl = rel_lum(r, g, b);

        // Widgets live primarily along the left/right 28% and top 20% margins
        let in_perimeter = !((W * 28 / 100)..(W * 72 / 100)).contains(&x)
            || !((H * 20 / 100)..(H * 85 / 100)).contains(&y);
        let region_w = if in_perimeter { 3.0 } else { 1.0 };

        bg_lum_sum += rl * region_w;
        bg_r_sum += r as f64 * region_w;
        bg_g_sum += g as f64 * region_w;
        bg_b_sum += b as f64 * region_w;
        bg_weight_sum += region_w;

        if in_perimeter {
            perim_px += 1.0;
            if rl > 0.55 {
                perim_light_px += 1.0;
            }
        }

        if rl < 0.14 {
            dark_r += r as f64;
            dark_g += g as f64;
            dark_b += b as f64;
            dark_count += 1.0;
        }

        let rf = r as f64 / 255.0;
        let gf = g as f64 / 255.0;
        let bf = b as f64 / 255.0;
        let max_c = rf.max(gf).max(bf);
        let min_c = rf.min(gf).min(bf);
        let delta = max_c - min_c;
        let sat = if max_c > 0.001 { delta / max_c } else { 0.0 };

        // Skip grays, near-black shadows, and blown-out white highlights
        if sat < 0.22 || max_c < 0.14 || (max_c > 0.97 && sat < 0.28) {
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

        let bi = ((hue / 15.0).floor() as usize).min(23);
        bucket_total_px[bi] += 1;
        let is_vivid = sat >= 0.52 && max_c >= 0.26;
        if is_vivid {
            bucket_vivid_px[bi] += 1;
        }

        // Strongly reward vivid focal colors (sat^4) over large dull skin/beige regions
        let val_bonus = (1.0 - (max_c - 0.55).abs() * 0.75).max(0.2);
        let vivid_mult = if is_vivid { 2.6 } else { 0.45 };
        let weight = sat * sat * sat * sat * val_bonus * vivid_mult;
        bucket_score[bi] += weight;
        bucket_r[bi] += r as f64 * weight;
        bucket_g[bi] += g as f64 * weight;
        bucket_b[bi] += b as f64 * weight;
        bucket_w[bi] += weight;
    }

    let bg_lum = if bg_weight_sum > 0.0 {
        bg_lum_sum / bg_weight_sum
    } else {
        0.15
    };
    let bg_r = (bg_r_sum / bg_weight_sum.max(1.0)).round().clamp(0.0, 255.0) as u8;
    let bg_g = (bg_g_sum / bg_weight_sum.max(1.0)).round().clamp(0.0, 255.0) as u8;
    let bg_b = (bg_b_sum / bg_weight_sum.max(1.0)).round().clamp(0.0, 255.0) as u8;
    let light_ratio = if perim_px > 0.0 {
        perim_light_px / perim_px
    } else {
        0.0
    };

    // Perceptual crossover: >0.44 linearized relative lum (~sRGB #B5B5B5) or >=65% bright margins
    let is_light_bg = bg_lum > 0.44 || light_ratio > 0.65;

    // Pick strongest hue bucket for accent 1, and strongest well-separated bucket for accent 2
    let mut best1 = 0usize;
    for i in 1..24 {
        if bucket_score[i] > bucket_score[best1] {
            best1 = i;
        }
    }

    let mut best2 = (best1 + 4) % 24;
    let mut best2_score = -1.0f64;
    for (i, &score) in bucket_score.iter().enumerate() {
        let dist = ((i as i32 - best1 as i32).abs()).min(24 - (i as i32 - best1 as i32).abs());
        if dist >= 3 && score > best2_score {
            best2_score = score;
            best2 = i;
        }
    }

    // Percentage-based monochrome vs focal-pop check:
    // - Vivid focal pop color: >= 0.10% vivid pixels (>= 15 px at 160x90, e.g. crimson oni horns!)
    // - Broad chromatic color: >= 1.5% chromatic pixels in winning bucket
    let vivid_pct = bucket_vivid_px[best1] as f64 / total_px;
    let total_pct = bucket_total_px[best1] as f64 / total_px;
    let is_monochrome = vivid_pct < 0.0010 && total_pct < 0.015;

    let (c1, c2) = if is_monochrome {
        if is_light_bg {
            ((28u8, 32u8, 40u8), (92u8, 100u8, 114u8))
        } else {
            ((234u8, 238u8, 244u8), (160u8, 168u8, 180u8))
        }
    } else {
        let raw1 = (
            (bucket_r[best1] / bucket_w[best1].max(1e-6)).round().clamp(0.0, 255.0) as u8,
            (bucket_g[best1] / bucket_w[best1].max(1e-6)).round().clamp(0.0, 255.0) as u8,
            (bucket_b[best1] / bucket_w[best1].max(1e-6)).round().clamp(0.0, 255.0) as u8,
        );
        let p1 = tune_accent_for_bg(raw1, bg_lum, is_light_bg, 3.8);

        let raw2 = if bucket_w[best2] > (bucket_w[best1] * 0.12) {
            (
                (bucket_r[best2] / bucket_w[best2]).round().clamp(0.0, 255.0) as u8,
                (bucket_g[best2] / bucket_w[best2]).round().clamp(0.0, 255.0) as u8,
                (bucket_b[best2] / bucket_w[best2]).round().clamp(0.0, 255.0) as u8,
            )
        } else {
            let (h1, s1, l1) = rgb_to_hsl(p1.0, p1.1, p1.2);
            hsl_to_rgb((h1 + 24.0) % 360.0, (s1 * 0.85).max(0.22), l1)
        };
        let p2 = tune_accent_for_bg(raw2, bg_lum, is_light_bg, 3.2);
        (p1, p2)
    };

    build_wallpaper_palette(bg_r, bg_g, bg_b, is_light_bg, c1, c2, dark_r, dark_g, dark_b, dark_count)
}

#[allow(clippy::too_many_arguments)]
fn build_wallpaper_palette(
    bg_r: u8,
    bg_g: u8,
    bg_b: u8,
    is_light_bg: bool,
    c1: (u8, u8, u8),
    c2: (u8, u8, u8),
    dark_r: f64,
    dark_g: f64,
    dark_b: f64,
    dark_count: f64,
) -> ThemePalette {
    let blend = |base: u8, tint: u8, t: f64| -> u8 {
        ((base as f64) * (1.0 - t) + (tint as f64) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };

    let (fg, fg_muted, line, shadow, surface) = if is_light_bg {
        let fr = blend(20, c1.0, 0.05);
        let fg_g = blend(22, c1.1, 0.05);
        let fb = blend(26, c1.2, 0.05);
        let sr = blend(248, bg_r, 0.15);
        let sg = blend(249, bg_g, 0.15);
        let sb = blend(252, bg_b, 0.15);
        (
            format!("#{:02x}{:02x}{:02x}", fr, fg_g, fb),
            format!("rgba({}, {}, {}, 0.66)", fr, fg_g, fb),
            format!("rgba({}, {}, {}, 0.16)", fr, fg_g, fb),
            "rgba(255, 255, 255, 0.65)".to_string(),
            format!("rgba({}, {}, {}, 0.86)", sr, sg, sb),
        )
    } else {
        let fr = blend(246, c1.0, 0.05);
        let fg_g = blend(248, c1.1, 0.05);
        let fb = blend(252, c1.2, 0.05);
        let (sr, sg, sb) = if dark_count > 5.0 {
            (
                ((dark_r / dark_count) * 0.35).round().clamp(10.0, 26.0) as u8,
                ((dark_g / dark_count) * 0.35).round().clamp(10.0, 26.0) as u8,
                ((dark_b / dark_count) * 0.35).round().clamp(12.0, 30.0) as u8,
            )
        } else {
            (14, 16, 20)
        };
        (
            format!("#{:02x}{:02x}{:02x}", fr, fg_g, fb),
            format!("rgba({}, {}, {}, 0.68)", fr, fg_g, fb),
            "rgba(255, 255, 255, 0.16)".to_string(),
            "rgba(0, 0, 0, 0.42)".to_string(),
            format!("rgba({}, {}, {}, 0.80)", sr, sg, sb),
        )
    };

    ThemePalette {
        id: "wallpaper".into(),
        name: "Wallpaper Auto".into(),
        fg,
        fg_muted,
        accent: format!("#{:02x}{:02x}{:02x}", c1.0, c1.1, c1.2),
        accent_2: format!("#{:02x}{:02x}{:02x}", c2.0, c2.1, c2.2),
        accent_glow: format!("rgba({}, {}, {}, 0.42)", c1.0, c1.1, c1.2),
        line,
        shadow,
        surface,
    }
}

/// Adapts a global `wallpaper` ThemePalette to the exact wallpaper region behind a specific widget
/// `(x, y, w, h)` on its monitor. Keeps the global accent hue cohesive across the entire desktop,
/// while flipping local text/lines (`fg`, `fg_muted`, `line`, `shadow`) and accent lightness
/// whenever a widget sits over a contrasting patch (e.g. Haiku over a dark subject on a white wallpaper).
#[allow(clippy::too_many_arguments)]
pub fn adapt_palette_for_widget_rect(
    base: &ThemePalette,
    wp_small: &image::RgbaImage,
    mon_x: i32,
    mon_y: i32,
    mon_w: u32,
    mon_h: u32,
    wx: i32,
    wy: i32,
    ww: u32,
    wh: u32,
) -> ThemePalette {
    if base.id != "wallpaper" || mon_w == 0 || mon_h == 0 {
        return base.clone();
    }
    let img_w = wp_small.width() as f64;
    let img_h = wp_small.height() as f64;
    if img_w < 2.0 || img_h < 2.0 {
        return base.clone();
    }

    let rx0 = ((wx - mon_x) as f64 / mon_w as f64).clamp(0.0, 1.0);
    let ry0 = ((wy - mon_y) as f64 / mon_h as f64).clamp(0.0, 1.0);
    let rx1 = ((wx - mon_x + ww as i32) as f64 / mon_w as f64).clamp(0.0, 1.0);
    let ry1 = ((wy - mon_y + wh as i32) as f64 / mon_h as f64).clamp(0.0, 1.0);

    let x0 = (rx0 * img_w).floor().clamp(0.0, img_w - 1.0) as u32;
    let y0 = (ry0 * img_h).floor().clamp(0.0, img_h - 1.0) as u32;
    let x1 = (rx1 * img_w).ceil().clamp((x0 + 1) as f64, img_w) as u32;
    let y1 = (ry1 * img_h).ceil().clamp((y0 + 1) as f64, img_h) as u32;

    let mut lum_sum = 0.0f64;
    let mut r_sum = 0.0f64;
    let mut g_sum = 0.0f64;
    let mut b_sum = 0.0f64;
    let mut count = 0.0f64;

    for py in y0..y1 {
        for px in x0..x1 {
            let [r, g, b, _] = wp_small.get_pixel(px, py).0;
            lum_sum += rel_lum(r, g, b);
            r_sum += r as f64;
            g_sum += g as f64;
            b_sum += b as f64;
            count += 1.0;
        }
    }
    if count < 1.0 {
        return base.clone();
    }

    let local_lum = lum_sum / count;
    let local_is_light = local_lum > 0.42;
    let lr = (r_sum / count).round().clamp(0.0, 255.0) as u8;
    let lg = (g_sum / count).round().clamp(0.0, 255.0) as u8;
    let lb = (b_sum / count).round().clamp(0.0, 255.0) as u8;

    let base_c1 = parse_hex_rgb(&base.accent);
    let base_c2 = parse_hex_rgb(&base.accent_2);
    let (_, s1, _) = rgb_to_hsl(base_c1.0, base_c1.1, base_c1.2);
    let (c1, c2) = if s1 < 0.12 {
        if local_is_light {
            ((28u8, 32u8, 40u8), (92u8, 100u8, 114u8))
        } else {
            ((234u8, 238u8, 244u8), (160u8, 168u8, 180u8))
        }
    } else {
        (
            tune_accent_for_bg(base_c1, local_lum, local_is_light, 3.8),
            tune_accent_for_bg(base_c2, local_lum, local_is_light, 3.2),
        )
    };

    let mut out = build_wallpaper_palette(lr, lg, lb, local_is_light, c1, c2, 0.0, 0.0, 0.0, 0.0);
    out.surface = base.surface.clone();
    out
}

/// Loads a cached 160x90 RGBA thumbnail of the active Windows wallpaper for fast per-widget sampling.
#[cfg(windows)]
pub fn load_wallpaper_thumbnail_for_monitor(mon: &crate::win_desktop::MonitorRect) -> Option<image::RgbaImage> {
    use image::imageops::FilterType;
    let path = crate::win_desktop::get_wallpaper_for_monitor(mon).ok()?;
    let img = image::ImageReader::open(&path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    Some(img.resize_exact(160, 90, FilterType::Triangle).to_rgba8())
}

#[cfg(not(windows))]
pub fn load_wallpaper_thumbnail_for_monitor(_mon: &crate::win_desktop::MonitorRect) -> Option<image::RgbaImage> {
    None
}

/// Reads the user's active Windows wallpaper path (`SPI_GETDESKWALLPAPER`),
/// downsamples it quickly, and extracts a cohesive palette (fg, fg_muted, accent, accent_2, glow, line, shadow)
/// so all widgets blend seamlessly with the wallpaper.
#[cfg(windows)]
fn extract_wallpaper_theme() -> Option<ThemePalette> {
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
    Some(extract_theme_from_image(&img))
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

/// Generates a tiny JS snippet that applies `--kg-*` CSS custom properties onto `:root`
/// and dispatches a `kagami:theme` event so Canvas/SVG widgets can update live.
pub fn is_light_palette(theme: &ThemePalette) -> bool {
    let (r, g, b) = parse_hex_rgb(&theme.fg);
    rel_lum(r, g, b) < 0.25
}

pub fn theme_apply_js(theme: &ThemePalette) -> String {
    let payload = serde_json::to_string(theme).unwrap_or_else(|_| "{}".to_string());
    let (ar, ag, ab) = parse_hex_rgb(&theme.accent);
    let accent_fg = if rel_lum(ar, ag, ab) < 0.34 {
        "#ffffff"
    } else {
        "#101216"
    };
    format!(
        r#"(() => {{
  const t = {payload};
  window.__kagamiTheme = t;
  const apply = () => {{
    const r = document.documentElement;
    if (r && r.style) {{
      r.style.setProperty('--kg-fg', t.fg);
      r.style.setProperty('--kg-fg-muted', t.fg_muted);
      r.style.setProperty('--kg-accent', t.accent);
      r.style.setProperty('--kg-accent-fg', '{accent_fg}');
      r.style.setProperty('--kg-accent-2', t.accent_2);
      r.style.setProperty('--kg-accent-glow', t.accent_glow);
      r.style.setProperty('--kg-line', t.line);
      r.style.setProperty('--kg-shadow', t.shadow);
      r.style.setProperty('--kg-surface', t.surface);
    }}
    window.dispatchEvent(new CustomEvent('kagami:theme', {{ detail: t }}));
  }};
  apply();
  if (document.readyState === 'loading') {{
    window.addEventListener('DOMContentLoaded', apply, {{ once: true }});
  }}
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

/// Syncs Kagami's active wallpaper/theme palette across all enabled adapters
/// (`terminal`, `browser`, `windows_accent`, `vscode`, `obsidian`).
pub fn sync_external_themes(
    app_root: &std::path::Path,
    theme: &ThemePalette,
    font_family: &str,
    sync_cfg: &crate::config::SyncConfig,
) {
    if sync_cfg.browser {
        sync_browser_assets(app_root, theme);
        let _ = crate::browser_sync::sync_all_browsers(app_root, theme, font_family);
    }
    if sync_cfg.terminal {
        sync_starship_theme(theme);
        sync_windows_terminal_theme(
            theme,
            if font_family.trim().is_empty() {
                None
            } else {
                Some(font_family)
            },
        );
        sync_fastfetch_theme(theme);
    }
    crate::app_sync::sync_enabled_adapters(app_root, theme, font_family, sync_cfg);
}

fn sync_browser_assets(app_root: &std::path::Path, theme: &ThemePalette) {
    let (sr, sg, sb) = parse_surface_rgb(&theme.surface);
    let (ar, ag, ab) = parse_hex_rgb(&theme.accent);
    let (fr, fg_c, fb) = parse_hex_rgb(&theme.fg);
    let light = is_light_palette(theme);

    // 1. Update Chrome/Edge/Brave/Vivaldi/Opera UI theme manifest.json (Light/Dark adaptive)
    let theme_dir = app_root.join("chrome-theme");
    if theme_dir.is_dir() {
        let (frame, frame_inact, toolbar, omnibox, bg_tab, text_rgb, muted_rgb) = if light {
            (
                [244u8, 246, 250],
                [236u8, 239, 244],
                [255u8, 255, 255],
                [242u8, 244, 248],
                [238u8, 241, 246],
                [20u8, 22, 26],
                [92u8, 98, 112],
            )
        } else {
            let br = sr.saturating_sub(2).min(28);
            let bg = sg.saturating_sub(2).min(28);
            let bb = sb.saturating_sub(2).min(34);
            (
                [br, bg, bb],
                [br.saturating_sub(3), bg.saturating_sub(3), bb.saturating_sub(3)],
                [br.saturating_add(10), bg.saturating_add(9), bb.saturating_add(11)],
                [br.saturating_add(3), bg.saturating_add(3), bb.saturating_add(4)],
                [br.saturating_add(4), bg.saturating_add(3), bb.saturating_add(5)],
                [fr, fg_c, fb],
                [
                    ((fr as u16 * 62 + br as u16 * 38) / 100) as u8,
                    ((fg_c as u16 * 62 + bg as u16 * 38) / 100) as u8,
                    ((fb as u16 * 62 + bb as u16 * 38) / 100) as u8,
                ],
            )
        };
        let manifest = serde_json::json!({
            "manifest_version": 3,
            "name": format!("Kagami — {}", theme.name),
            "version": "1.1.0",
            "description": "Live wallpaper-derived Light/Dark browser theme synced by Kagami.",
            "theme": {
                "colors": {
                    "frame": frame,
                    "frame_inactive": frame_inact,
                    "frame_incognito": [12, 14, 18],
                    "frame_incognito_inactive": [9, 11, 14],
                    "toolbar": toolbar,
                    "tab_text": text_rgb,
                    "tab_background_text": muted_rgb,
                    "background_tab": bg_tab,
                    "background_tab_inactive": frame_inact,
                    "bookmark_text": [
                        ((text_rgb[0] as u16 * 82 + ar as u16 * 18) / 100) as u8,
                        ((text_rgb[1] as u16 * 82 + ag as u16 * 18) / 100) as u8,
                        ((text_rgb[2] as u16 * 82 + ab as u16 * 18) / 100) as u8
                    ],
                    "toolbar_button_icon": [
                        ((text_rgb[0] as u16 * 75 + ar as u16 * 25) / 100) as u8,
                        ((text_rgb[1] as u16 * 75 + ag as u16 * 25) / 100) as u8,
                        ((text_rgb[2] as u16 * 75 + ab as u16 * 25) / 100) as u8
                    ],
                    "omnibox_background": omnibox,
                    "omnibox_text": text_rgb,
                    "ntp_background": frame,
                    "ntp_text": text_rgb,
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
            if let Some(primary) = mons.first()
                && let Ok(wp_path) = crate::win_desktop::get_wallpaper_for_monitor(primary) {
                    let dst_wp = ntp_dir.join("wallpaper.jpg");
                    let sig_path = ntp_dir.join(".wallpaper.src");
                    let cur_sig = std::fs::metadata(&wp_path)
                        .map(|m| {
                            format!(
                                "{}|{}|{:?}",
                                wp_path.display(),
                                m.len(),
                                m.modified().ok()
                            )
                        })
                        .unwrap_or_else(|_| wp_path.display().to_string());
                    let prev_sig = std::fs::read_to_string(&sig_path).unwrap_or_default();
                    let needs_copy = !dst_wp.is_file() || prev_sig != cur_sig;
                    if needs_copy {
                        if let Ok(img) = image::ImageReader::open(&wp_path)
                            .and_then(|r| r.with_guessed_format())
                            .map_err(|_| ())
                            .and_then(|r| r.decode().map_err(|_| ()))
                        {
                            let resized = img.thumbnail(1920, 1080);
                            if resized.save(&dst_wp).is_ok() {
                                let _ = std::fs::write(&sig_path, &cur_sig);
                                has_wallpaper = true;
                            }
                        }
                    } else if dst_wp.is_file() {
                        has_wallpaper = true;
                    }
                }
        }

        let bg_hex = crate::browser_sync::browser_frame_hex(theme);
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
            "bg_hex": bg_hex,
            "accent_rgb": [ar, ag, ab],
            "surface_rgb": [sr, sg, sb],
            "is_light": light,
            "has_wallpaper": has_wallpaper,
        });
        let js = format!(
            "// Auto-generated live by Kagami\nwindow.KAGAMI_LIVE_THEME = {};\n",
            serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".into())
        );
        let _ = std::fs::write(ntp_dir.join("theme.js"), js);
    }
}

fn build_kagami_wt_scheme(theme: &ThemePalette) -> serde_json::Map<String, serde_json::Value> {
    let (sr, sg, sb) = parse_surface_rgb(&theme.surface);
    let (ar, ag, ab) = parse_hex_rgb(&theme.accent);
    let light = is_light_palette(theme);
    let acc_hex = theme.accent.to_uppercase();

    let mut obj = serde_json::Map::new();
    obj.insert("name".into(), serde_json::Value::String("Kagami Obsidian".into()));

    if light {
        // Light Porcelain mode for bright/white wallpapers
        let bg_hex = "#F6F7F9".to_string();
        let fg_hex = "#14161A".to_string();
        let sel_hex = format!(
            "#{:02X}{:02X}{:02X}",
            (230u16 + (ar as u16) / 10).min(246) as u8,
            (232u16 + (ag as u16) / 10).min(246) as u8,
            (236u16 + (ab as u16) / 10).min(248) as u8,
        );
        obj.insert("background".into(), bg_hex.into());
        obj.insert("foreground".into(), fg_hex.into());
        obj.insert("cursorColor".into(), acc_hex.into());
        obj.insert("selectionBackground".into(), sel_hex.into());
        obj.insert("black".into(), "#1E222A".into());
        obj.insert("brightBlack".into(), "#5C6370".into());
        obj.insert("red".into(), "#C02636".into());
        obj.insert("brightRed".into(), "#D63344".into());
        obj.insert("green".into(), "#1F7A4C".into());
        obj.insert("brightGreen".into(), "#26945C".into());
        obj.insert("yellow".into(), "#A66A00".into());
        obj.insert("brightYellow".into(), "#C47F00".into());
        obj.insert("blue".into(), "#1D5FA8".into());
        obj.insert("brightBlue".into(), "#2774C9".into());
        obj.insert("purple".into(), "#7A3EB1".into());
        obj.insert("brightPurple".into(), "#934FD1".into());
        obj.insert("cyan".into(), "#137483".into());
        obj.insert("brightCyan".into(), "#1A8FA1".into());
        obj.insert("white".into(), "#D8DCE4".into());
        obj.insert("brightWhite".into(), "#F6F7F9".into());
    } else {
        // Smoked Obsidian dark mode for dark/saturated wallpapers
        let br = sr.saturating_sub(2).min(26);
        let bg = sg.saturating_sub(2).min(26);
        let bb = sb.saturating_sub(2).min(30);
        let bg_hex = format!("#{:02X}{:02X}{:02X}", br, bg, bb);
        let sel_hex = format!(
            "#{:02X}{:02X}{:02X}",
            br.saturating_add(ar / 4),
            bg.saturating_add(ag / 4),
            bb.saturating_add(ab / 4),
        );
        let fg_hex = theme.fg.to_uppercase();
        obj.insert("background".into(), bg_hex.into());
        obj.insert("foreground".into(), fg_hex.into());
        obj.insert("cursorColor".into(), acc_hex.into());
        obj.insert("selectionBackground".into(), sel_hex.into());
        obj.insert("black".into(), "#181B22".into());
        obj.insert("brightBlack".into(), "#5C6475".into());
        obj.insert("red".into(), "#E06C75".into());
        obj.insert("brightRed".into(), "#F0848D".into());
        obj.insert("green".into(), "#8FBC8F".into());
        obj.insert("brightGreen".into(), "#A6D4A6".into());
        obj.insert("yellow".into(), "#E5C07B".into());
        obj.insert("brightYellow".into(), "#F0D194".into());
        obj.insert("blue".into(), "#61AFEF".into());
        obj.insert("brightBlue".into(), "#7CC0F7".into());
        obj.insert("purple".into(), "#C678DD".into());
        obj.insert("brightPurple".into(), "#D694EB".into());
        obj.insert("cyan".into(), "#56B6C2".into());
        obj.insert("brightCyan".into(), "#72CCD7".into());
        obj.insert("white".into(), "#D4D8E0".into());
        obj.insert("brightWhite".into(), "#F4F6FA".into());
    }
    obj
}

fn update_wt_font_in_root(root: &mut serde_json::Value, font_family: &str) -> bool {
    let trimmed = font_family.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("system")
        || trimmed.eq_ignore_ascii_case("default")
    {
        return false;
    }
    let Some(root_obj) = root.as_object_mut() else {
        return false;
    };
    let profiles = root_obj
        .entry("profiles")
        .or_insert_with(|| serde_json::json!({}));
    let Some(profiles_obj) = profiles.as_object_mut() else {
        return false;
    };
    let defaults = profiles_obj
        .entry("defaults")
        .or_insert_with(|| serde_json::json!({}));
    let Some(defaults_obj) = defaults.as_object_mut() else {
        return false;
    };
    let font = defaults_obj
        .entry("font")
        .or_insert_with(|| serde_json::json!({}));
    let Some(font_obj) = font.as_object_mut() else {
        return false;
    };
    let same = font_obj
        .get("face")
        .and_then(|v| v.as_str())
        .map(|s| s == trimmed)
        .unwrap_or(false);
    if same {
        return false;
    }
    font_obj.insert("face".into(), serde_json::Value::String(trimmed.to_string()));
    true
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
    // Auto-upgrade Kagami starship configs formed before v0.13.3 with the ADMIN badge
    if joined.contains("# Kagami minimal Starship prompt")
        && !joined.contains("KAGAMI_ADMIN")
    {
        joined = joined.replacen(
            "format = \"\"\"\n$directory\\",
            "format = \"\"\"\n${env_var.KAGAMI_ADMIN}\\\n$directory\\",
            1,
        );
        joined = joined.replacen(
            "format = \"\"\"\r\n$directory\\",
            "format = \"\"\"\r\n${env_var.KAGAMI_ADMIN}\\\r\n$directory\\",
            1,
        );
        joined.push_str(
            "\n[env_var.KAGAMI_ADMIN]\nvariable = \"KAGAMI_ADMIN\"\nsymbol = \"󰒃 \"\nformat = \"[ $symbolADMIN ](bold fg:#0d0f14 bg:#e06c75) \"\n",
        );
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

pub(crate) fn update_wt_settings_json(
    raw: &str,
    theme: &ThemePalette,
    font_family: Option<&str>,
) -> Option<String> {
    let cleaned = crate::app_sync::strip_jsonc(raw);
    let mut root: serde_json::Value = serde_json::from_str(&cleaned).ok()?;
    let root_obj = root.as_object_mut()?;
    let schemes = root_obj
        .entry("schemes")
        .or_insert_with(|| serde_json::Value::Array(Vec::new()))
        .as_array_mut()?;

    let built = build_kagami_wt_scheme(theme);
    let mut found = false;
    for scheme in schemes.iter_mut() {
        let is_df = scheme
            .get("name")
            .and_then(|v| v.as_str())
            .map(|n| n == "Kagami Obsidian")
            .unwrap_or(false);
        if is_df
            && let Some(obj) = scheme.as_object_mut() {
                for (k, v) in &built {
                    obj.insert(k.clone(), v.clone());
                }
                found = true;
            }
    }
    if !found {
        schemes.push(serde_json::Value::Object(built));
    }

    // Auto-migrate legacy Nerd Font v2 name & flat uniform transparency on Kagami-managed WT profiles
    if let Some(defaults_obj) = root_obj
        .get_mut("profiles")
        .and_then(|p| p.as_object_mut())
        .and_then(|p| p.get_mut("defaults"))
        .and_then(|d| d.as_object_mut())
    {
        if let Some(font_obj) = defaults_obj.get_mut("font").and_then(|f| f.as_object_mut())
            && let Some(cur_face) = font_obj.get("face").and_then(|v| v.as_str())
                && let Some(fixed) = crate::migrate::normalize_legacy_font_name(cur_face) {
                    font_obj.insert("face".into(), serde_json::Value::String(fixed));
                }
        let is_df_profile = defaults_obj
            .get("colorScheme")
            .and_then(|v| v.as_str())
            .map(|s| s == "Kagami Obsidian")
            .unwrap_or(false);
        if is_df_profile {
            defaults_obj.insert("useAcrylic".into(), serde_json::Value::Bool(false));
            if !defaults_obj.contains_key("opacity") {
                defaults_obj.insert("opacity".into(), serde_json::json!(88));
            }
            defaults_obj.remove("unfocusedAppearance");
            root_obj.insert("useAcrylicInTabRow".into(), serde_json::Value::Bool(false));
        }
    }

    if let Some(font) = font_family {
        let normalized = crate::migrate::normalize_legacy_font_name(font)
            .unwrap_or_else(|| font.to_string());
        let _ = update_wt_font_in_root(&mut root, &normalized);
    }

    serde_json::to_string_pretty(&root).ok()
}

#[cfg(windows)]
fn windows_terminal_settings_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let Ok(local_app_data) = std::env::var("LOCALAPPDATA") else {
        return paths;
    };
    let pkgs = PathBuf::from(&local_app_data).join("Packages");
    if let Ok(entries) = std::fs::read_dir(&pkgs) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if name_str.starts_with("Microsoft.WindowsTerminal") {
                let p = entry.path().join("LocalState").join("settings.json");
                if p.is_file() {
                    paths.push(p);
                }
            }
        }
    }
    // Unpackaged / portable Windows Terminal fallback
    let unpackaged = PathBuf::from(&local_app_data)
        .join("Microsoft")
        .join("Windows Terminal")
        .join("settings.json");
    if unpackaged.is_file() {
        paths.push(unpackaged);
    }
    paths
}

#[cfg(windows)]
fn sync_windows_terminal_theme(theme: &ThemePalette, font_family: Option<&str>) {
    for settings_path in windows_terminal_settings_paths() {
        let Ok(raw) = std::fs::read_to_string(&settings_path) else {
            continue;
        };
        if let Some(updated) = update_wt_settings_json(&raw, theme, font_family)
            && updated != raw {
                let tmp_path = settings_path.with_extension("json.df-tmp");
                if std::fs::write(&tmp_path, updated).is_ok() {
                    let _ = std::fs::rename(&tmp_path, &settings_path);
                }
            }
    }
}

#[cfg(not(windows))]
fn sync_windows_terminal_theme(_theme: &ThemePalette, _font_family: Option<&str>) {}

/// Syncs Kagami's active Nerd Font into Windows Terminal (`profiles.defaults.font.face`).
#[cfg(windows)]
pub fn sync_terminal_font(font_family: &str) {
    for settings_path in windows_terminal_settings_paths() {
        let Ok(raw) = std::fs::read_to_string(&settings_path) else {
            continue;
        };
        let Ok(mut root) = serde_json::from_str::<serde_json::Value>(&raw) else {
            continue;
        };
        if update_wt_font_in_root(&mut root, font_family)
            && let Ok(updated) = serde_json::to_string_pretty(&root) {
                let tmp_path = settings_path.with_extension("json.df-tmp");
                if std::fs::write(&tmp_path, updated).is_ok() {
                    let _ = std::fs::rename(&tmp_path, &settings_path);
                }
            }
    }
}

#[cfg(not(windows))]
pub fn sync_terminal_font(_font_family: &str) {}

fn update_fastfetch_json(raw: &str, theme: &ThemePalette) -> Option<String> {
    let mut root: serde_json::Value = serde_json::from_str(raw).ok()?;
    let (sr, sg, sb) = parse_surface_rgb(&theme.surface);
    let (ar, ag, ab) = parse_hex_rgb(&theme.accent);
    let (fr, fg_c, fb) = parse_hex_rgb(&theme.fg);
    let light = is_light_palette(theme);
    let track_hex = if light {
        "#c8cdd6".to_string()
    } else {
        format!(
            "#{:02x}{:02x}{:02x}",
            sr.saturating_add(ar / 6),
            sg.saturating_add(ag / 6),
            sb.saturating_add(ab / 6)
        )
    };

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
        let at_rgb = if light { (130u8, 136u8, 148u8) } else { (110u8, 100u8, 108u8) };
        let title_fmt = format!(
            "{{#1;38;2;{};{};{}}}{{user-name}}{{#38;2;{};{};{}}}@{{#38;2;{};{};{}}}{{host-name}}{{#}}",
            ar, ag, ab, at_rgb.0, at_rgb.1, at_rgb.2, fr, fg_c, fb
        );
        let sep_rgb = if light {
            (196u8, 200u8, 208u8)
        } else {
            (
                sr.saturating_add(ar / 6),
                sg.saturating_add(ag / 6),
                sb.saturating_add(ab / 6),
            )
        };
        let sep_fmt = format!(
            "{{#38;2;{};{};{}}}─────────────────────────────────────────{{#}}",
            sep_rgb.0, sep_rgb.1, sep_rgb.2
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
        assert!(js.contains("--kg-accent"));
        assert!(js.contains("#88c0d0"));
        assert!(js.contains("kagami:theme"));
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
    fn wt_sync_updates_only_kagami_obsidian() {
        let sample = r##"{"schemes":[{"name":"Other","cursorColor":"#000000"},{"name":"Kagami Obsidian","background":"#000000","foreground":"#ffffff","cursorColor":"#111111","selectionBackground":"#222222"}]}"##;
        let nord = resolve_theme("nord");
        let updated = update_wt_settings_json(sample, &nord, None).expect("should update");
        assert!(updated.contains("#88C0D0"));
        assert!(updated.contains("\"name\": \"Other\""));
        assert!(updated.contains("#000000"));
    }

    #[test]
    fn wt_sync_auto_inserts_light_porcelain_and_font() {
        let sample = r##"{"schemes":[],"profiles":{"defaults":{"opacity":84}}}"##;
        let white_img = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            96,
            54,
            image::Rgba([250, 250, 250, 255]),
        ));
        let light_palette = extract_theme_from_image(&white_img);
        let updated = update_wt_settings_json(sample, &light_palette, Some("JetBrainsMono NF"))
            .expect("should insert scheme and font");
        assert!(updated.contains("\"name\": \"Kagami Obsidian\""));
        assert!(updated.contains("#F6F7F9"));
        assert!(updated.contains("#14161A"));
        assert!(updated.contains("\"face\": \"JetBrainsMono NF\""));
        assert!(updated.contains("\"opacity\": 84"));
    }

    #[test]
    fn wt_sync_migrates_legacy_acrylic_and_v2_nerd_font_name() {
        let legacy = r##"{
            // JSONC comment in user settings
            "schemes": [],
            "useAcrylicInTabRow": true,
            "profiles": {
                "defaults": {
                    "colorScheme": "Kagami Obsidian",
                    "useAcrylic": true,
                    "opacity": 88,
                    "unfocusedAppearance": { "opacity": 70, "useAcrylic": true },
                    "font": { "face": "JetBrainsMono Nerd Font" },
                }
            }
        }"##;
        let nord = resolve_theme("nord");
        let updated = update_wt_settings_json(legacy, &nord, None).expect("migrated WT json");
        let parsed: serde_json::Value = serde_json::from_str(&updated).unwrap();
        assert_eq!(parsed["useAcrylicInTabRow"], false);
        assert_eq!(parsed["profiles"]["defaults"]["useAcrylic"], false);
        assert_eq!(parsed["profiles"]["defaults"]["opacity"], 88);
        assert!(parsed["profiles"]["defaults"].get("unfocusedAppearance").is_none());
        assert_eq!(parsed["profiles"]["defaults"]["font"]["face"], "JetBrainsMono NF");
    }

    #[test]
    fn fastfetch_sync_updates_keys_and_ansi_title() {
        let sample = r##"{"display":{"color":{"keys":"#111111","title":"#ffffff"},"bar":{"color":{"elapsed":"#111111","total":"#222222"}}},"modules":[{"type":"title","format":"old"},{"type":"custom","format":"old"}]}"##;
        let nord = resolve_theme("nord");
        let updated = update_fastfetch_json(sample, &nord).expect("should update");
        assert!(updated.contains("\"keys\": \"#88c0d0\""));
        assert!(updated.contains("38;2;136;192;208"));
    }

    #[test]
    fn wallpaper_auto_switches_to_dark_ink_and_crimson_on_white_bg() {
        let mut buf = image::RgbaImage::from_pixel(96, 54, image::Rgba([252, 252, 252, 255]));
        // Small crimson accent (like oni horns, ~2.5% of image)
        for y in 6..18 {
            for x in 42..53 {
                buf.put_pixel(x, y, image::Rgba([195, 24, 34, 255]));
            }
        }
        let img = image::DynamicImage::ImageRgba8(buf);
        let p = extract_theme_from_image(&img);
        let (fr, fg, fb) = parse_hex_rgb(&p.fg);
        let (ar, ag, ab) = parse_hex_rgb(&p.accent);
        assert!(
            contrast_ratio(rel_lum(fr, fg, fb), rel_lum(252, 252, 252)) >= 7.0,
            "expected dark ink fg on white bg, got {}",
            p.fg
        );
        assert!(
            ar > ag.saturating_add(60) && ar > ab.saturating_add(60),
            "expected crimson accent, got {}",
            p.accent
        );
        assert!(
            contrast_ratio(rel_lum(ar, ag, ab), rel_lum(252, 252, 252)) >= 3.5,
            "expected high-contrast accent on white bg, got {}",
            p.accent
        );
    }

    #[test]
    fn wallpaper_auto_keeps_crisp_light_ink_on_orange_bg() {
        let buf = image::RgbaImage::from_pixel(96, 54, image::Rgba([218, 128, 42, 255]));
        let img = image::DynamicImage::ImageRgba8(buf);
        let p = extract_theme_from_image(&img);
        let (fr, fg, fb) = parse_hex_rgb(&p.fg);
        assert!(
            rel_lum(fr, fg, fb) > 0.85,
            "expected light off-white fg on orange bg, got {}",
            p.fg
        );
    }

    #[test]
    fn wallpaper_auto_monochrome_light_and_dark() {
        let white_img = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            96,
            54,
            image::Rgba([245, 245, 245, 255]),
        ));
        let pw = extract_theme_from_image(&white_img);
        let (wr, wg, wb) = parse_hex_rgb(&pw.fg);
        assert!(rel_lum(wr, wg, wb) < 0.05, "expected dark fg on white B&W: {}", pw.fg);

        let gray_img = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            96,
            54,
            image::Rgba([128, 128, 128, 255]),
        ));
        let pg = extract_theme_from_image(&gray_img);
        let (gr, gg, gb) = parse_hex_rgb(&pg.fg);
        assert!(rel_lum(gr, gg, gb) > 0.85, "expected light fg on mid-gray B&W: {}", pg.fg);
    }
}
