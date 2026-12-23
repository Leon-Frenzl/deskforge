use crate::config::{
    AppConfig, discover_widgets, is_valid_widget_id, load_widget_manifest, save_widget_manifest,
};
use base64::Engine;
use image::imageops::FilterType;
use image::ImageFormat;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WidgetProfileEntry {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    #[serde(default = "default_scale")]
    pub scale: f64,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monitor: Option<usize>,
    #[serde(default)]
    pub data: Map<String, Value>,
}

fn default_scale() -> f64 {
    1.0
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WallpaperProfile {
    pub wallpaper_id: String,
    pub label: String,
    pub theme: String,
    #[serde(default)]
    pub font_family: String,
    #[serde(default = "default_grid")]
    pub grid_snap: u32,
    #[serde(default)]
    pub updated_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail_data_url: Option<String>,
    #[serde(default)]
    pub widgets: BTreeMap<String, WidgetProfileEntry>,
}

fn default_grid() -> u32 {
    16
}

#[derive(Debug, Clone, Serialize)]
pub struct WallpaperProfileSummary {
    pub wallpaper_id: String,
    pub label: String,
    pub theme: String,
    pub font_family: String,
    pub widget_count: usize,
    pub enabled_count: usize,
    pub updated_at: u64,
    pub has_wallpaper: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumbnail_data_url: Option<String>,
}

/// Strictly validates a profile ID (16 lowercase hex chars) to prevent path traversal.
pub fn is_valid_profile_id(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn profiles_dir(app_root: &Path) -> PathBuf {
    app_root.join("profiles")
}

/// Streams a file in 64 KB chunks and returns a deterministic 16-hex-char FNV-1a 64-bit hash.
pub fn hash_file_content(path: &Path) -> Option<String> {
    let mut file = fs::File::open(path).ok()?;
    let mut hash: u64 = 0xcbf29ce484222325;
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        for &b in &buf[..n] {
            hash ^= b as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    Some(format!("{:016x}", hash))
}

#[cfg(windows)]
pub fn current_wallpaper_path() -> Option<PathBuf> {
    let monitors = crate::win_desktop::list_monitors();
    let primary = monitors
        .iter()
        .find(|m| m.is_primary)
        .or_else(|| monitors.first())?;
    crate::win_desktop::get_wallpaper_for_monitor(primary).ok()
}

#[cfg(not(windows))]
pub fn current_wallpaper_path() -> Option<PathBuf> {
    None
}

/// Computes a stable content-based ID for the active primary Windows wallpaper.
pub fn current_wallpaper_id() -> Option<String> {
    let path = current_wallpaper_path()?;
    hash_file_content(&path)
}

pub fn profile_wallpaper_copy_path(app_root: &Path, wallpaper_id: &str) -> PathBuf {
    profiles_dir(app_root).join(format!("{}.jpg", wallpaper_id))
}

/// Generates a compact 144x81 JPEG data URL thumbnail and saves a local `.jpg` copy of the
/// active wallpaper so 1-click profile switching also switches the Windows wallpaper itself.
pub fn snapshot_wallpaper_assets(app_root: &Path, wallpaper_id: &str) -> Option<String> {
    if !is_valid_profile_id(wallpaper_id) {
        return None;
    }
    let src = current_wallpaper_path()?;
    let img = image::ImageReader::open(&src)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;

    let dir = profiles_dir(app_root);
    let _ = fs::create_dir_all(&dir);
    let wp_dst = profile_wallpaper_copy_path(app_root, wallpaper_id);
    if !wp_dst.is_file() {
        let rgb = img.to_rgb8();
        let _ = rgb.save_with_format(&wp_dst, ImageFormat::Jpeg);
    }

    let thumb = img.resize_exact(144, 81, FilterType::Triangle).to_rgb8();
    let mut bytes = Vec::new();
    let mut cur = Cursor::new(&mut bytes);
    thumb.write_to(&mut cur, ImageFormat::Jpeg).ok()?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Some(format!("data:image/jpeg;base64,{}", b64))
}

/// Switches the active Windows wallpaper to the saved copy for `wallpaper_id` (if present).
pub fn switch_wallpaper_for_profile(app_root: &Path, wallpaper_id: &str) -> bool {
    if !is_valid_profile_id(wallpaper_id) {
        return false;
    }
    let wp_path = profile_wallpaper_copy_path(app_root, wallpaper_id);
    if wp_path.is_file() {
        crate::win_desktop::set_windows_wallpaper(&wp_path).is_ok()
    } else {
        false
    }
}

fn read_widget_data(widget_dir: &Path) -> Map<String, Value> {
    let path = widget_dir.join("data.json");
    if let Ok(raw) = fs::read_to_string(&path)
        && let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&raw) {
            return map;
        }
    Map::new()
}

fn write_widget_data(widget_dir: &Path, map: &Map<String, Value>) -> Result<(), String> {
    fs::create_dir_all(widget_dir).map_err(|e| e.to_string())?;
    let path = widget_dir.join("data.json");
    let raw = serde_json::to_string_pretty(&Value::Object(map.clone()))
        .map_err(|e| e.to_string())?;
    fs::write(path, raw).map_err(|e| e.to_string())
}

pub fn capture_current_profile(
    widgets_root: &Path,
    cfg: &AppConfig,
    wallpaper_id: &str,
    label: Option<&str>,
) -> WallpaperProfile {
    let clean_label = label
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(48).collect::<String>())
        .unwrap_or_else(|| format!("Wallpaper {}", &wallpaper_id[..wallpaper_id.len().min(8)]));

    let mut widgets = BTreeMap::new();
    for (dir, m) in discover_widgets(widgets_root) {
        let data = read_widget_data(&dir);
        widgets.insert(
            m.id.clone(),
            WidgetProfileEntry {
                x: m.x,
                y: m.y,
                width: m.width,
                height: m.height,
                scale: m.scale,
                enabled: m.enabled,
                locked: m.locked,
                monitor: m.monitor,
                data,
            },
        );
    }

    let updated_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    WallpaperProfile {
        wallpaper_id: wallpaper_id.to_string(),
        label: clean_label,
        theme: cfg.theme.clone(),
        font_family: cfg.font_family.clone(),
        grid_snap: cfg.grid_snap,
        updated_at,
        thumbnail_data_url: None,
        widgets,
    }
}

pub fn save_profile(app_root: &Path, profile: &WallpaperProfile) -> Result<PathBuf, String> {
    if !is_valid_profile_id(&profile.wallpaper_id) {
        return Err(format!("Invalid wallpaper profile ID '{}'", profile.wallpaper_id));
    }
    let dir = profiles_dir(app_root);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{}.json", profile.wallpaper_id));
    let json = serde_json::to_string_pretty(profile).map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn load_profile(app_root: &Path, wallpaper_id: &str) -> Option<WallpaperProfile> {
    if !is_valid_profile_id(wallpaper_id) {
        return None;
    }
    let path = profiles_dir(app_root).join(format!("{}.json", wallpaper_id));
    let raw = fs::read_to_string(&path).ok()?;
    serde_json::from_str::<WallpaperProfile>(&raw).ok()
}

pub fn delete_profile(app_root: &Path, wallpaper_id: &str) -> Result<(), String> {
    if !is_valid_profile_id(wallpaper_id) {
        return Err(format!("Invalid wallpaper profile ID '{}'", wallpaper_id));
    }
    let path = profiles_dir(app_root).join(format!("{}.json", wallpaper_id));
    if path.is_file() {
        fs::remove_file(&path).map_err(|e| e.to_string())?;
    }
    let wp_copy = profile_wallpaper_copy_path(app_root, wallpaper_id);
    if wp_copy.is_file() {
        let _ = fs::remove_file(&wp_copy);
    }
    Ok(())
}

pub fn list_profiles(app_root: &Path) -> Vec<WallpaperProfileSummary> {
    let dir = profiles_dir(app_root);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(&p)
            && let Ok(prof) = serde_json::from_str::<WallpaperProfile>(&raw) {
                if !is_valid_profile_id(&prof.wallpaper_id) {
                    continue;
                }
                let enabled_count = prof.widgets.values().filter(|w| w.enabled).count();
                let has_wallpaper = profile_wallpaper_copy_path(app_root, &prof.wallpaper_id).is_file();
                out.push(WallpaperProfileSummary {
                    wallpaper_id: prof.wallpaper_id,
                    label: prof.label,
                    theme: prof.theme,
                    font_family: prof.font_family,
                    widget_count: prof.widgets.len(),
                    enabled_count,
                    updated_at: prof.updated_at,
                    has_wallpaper,
                    thumbnail_data_url: prof.thumbnail_data_url,
                });
            }
    }
    out.sort_by_key(|p| std::cmp::Reverse(p.updated_at));
    out
}

pub type AppliedWidgetData = Vec<(String, Map<String, Value>)>;

/// Applies a saved `WallpaperProfile` to `AppConfig` and every matching widget's `widget.toml`
/// and `data.json`. Returns `(widget_id, data_map)` for live WebView settings push.
pub fn apply_profile_to_disk(
    app_root: &Path,
    widgets_root: &Path,
    cfg: &mut AppConfig,
    profile: &WallpaperProfile,
) -> Result<AppliedWidgetData, String> {
    cfg.theme = profile.theme.clone();
    cfg.font_family = profile.font_family.clone();
    cfg.grid_snap = profile.grid_snap.min(64);
    cfg.save(app_root)?;

    let mut applied_data = Vec::new();
    for (wid, entry) in &profile.widgets {
        if !is_valid_widget_id(wid) {
            continue;
        }
        let wdir = widgets_root.join(wid);
        if !wdir.is_dir() {
            continue;
        }
        if let Ok(mut m) = load_widget_manifest(&wdir) {
            m.x = entry.x;
            m.y = entry.y;
            m.width = entry.width.clamp(80, 3840);
            m.height = entry.height.clamp(40, 2160);
            m.scale = if entry.scale.is_finite() {
                entry.scale.clamp(0.5, 1.5)
            } else {
                1.0
            };
            m.enabled = entry.enabled;
            m.locked = entry.locked;
            m.monitor = entry.monitor;
            let _ = save_widget_manifest(&wdir, &m);
        }
        if write_widget_data(&wdir, &entry.data).is_ok() {
            applied_data.push((wid.clone(), entry.data.clone()));
        }
    }
    Ok(applied_data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{WidgetManifest, WidgetPermissions};

    #[test]
    fn rejects_invalid_or_traversal_profile_ids() {
        assert!(is_valid_profile_id("0123456789abcdef"));
        assert!(!is_valid_profile_id("../secret"));
        assert!(!is_valid_profile_id("0123456789ABCDEF"));
        assert!(!is_valid_profile_id("short"));
    }

    #[test]
    fn roundtrip_capture_save_apply_and_delete() {
        let base = std::env::temp_dir().join(format!(
            "deskforge_profile_test_{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let widgets = base.join("widgets");
        let clock_dir = widgets.join("clock-glass");
        fs::create_dir_all(&clock_dir).unwrap();
        fs::write(clock_dir.join("index.html"), "<html></html>").unwrap();
        save_widget_manifest(
            &clock_dir,
            &WidgetManifest {
                id: "clock-glass".into(),
                name: "Depth Clock".into(),
                x: 200,
                y: 120,
                width: 1520,
                height: 424,
                scale: 1.25,
                enabled: true,
                locked: false,
                monitor: Some(0),
                permissions: WidgetPermissions::default(),
            },
        )
        .unwrap();
        let mut d = Map::new();
        d.insert("depth_opacity".into(), Value::from(75));
        d.insert("depth_tone".into(), Value::from("dark"));
        write_widget_data(&clock_dir, &d).unwrap();

        let mut cfg = AppConfig {
            theme: "wallpaper".into(),
            font_family: "JetBrainsMono NF".into(),
            ..Default::default()
        };

        let wp_id = "a1b2c3d4e5f60718";
        let prof = capture_current_profile(&widgets, &cfg, wp_id, Some("White Oni"));
        assert_eq!(prof.label, "White Oni");
        assert_eq!(prof.widgets["clock-glass"].x, 200);
        assert_eq!(prof.widgets["clock-glass"].data["depth_opacity"], 75);

        save_profile(&base, &prof).unwrap();
        let listed = list_profiles(&base);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].wallpaper_id, wp_id);

        // Mutate state, then apply saved profile and verify restoration
        cfg.theme = "nord".into();
        let mut mutated = load_widget_manifest(&clock_dir).unwrap();
        mutated.x = 999;
        mutated.enabled = false;
        save_widget_manifest(&clock_dir, &mutated).unwrap();

        let loaded = load_profile(&base, wp_id).unwrap();
        let applied = apply_profile_to_disk(&base, &widgets, &mut cfg, &loaded).unwrap();
        assert_eq!(applied.len(), 1);
        assert_eq!(cfg.theme, "wallpaper");
        assert_eq!(cfg.font_family, "JetBrainsMono NF");
        let restored = load_widget_manifest(&clock_dir).unwrap();
        assert_eq!(restored.x, 200);
        assert!(restored.enabled);

        delete_profile(&base, wp_id).unwrap();
        assert!(load_profile(&base, wp_id).is_none());
        let _ = fs::remove_dir_all(&base);
    }
}
