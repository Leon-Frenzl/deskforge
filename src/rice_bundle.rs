use crate::config::{AppConfig, SyncConfig, WindowOpacityRule};
use crate::profiles::{
    self, WallpaperProfile, WidgetProfileEntry, apply_profile_to_disk, capture_current_profile,
    hash_file_content, profile_wallpaper_copy_path, save_profile, switch_wallpaper_for_profile,
};
use base64::Engine;
use image::ImageFormat;
use image::imageops::FilterType;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const BUNDLE_VERSION: u32 = 1;
const MAX_ARCHIVE_ENTRIES: usize = 32;
const MAX_MANIFEST_BYTES: usize = 2 * 1024 * 1024; // 2 MB
const MAX_WALLPAPER_BYTES: usize = 25 * 1024 * 1024; // 25 MB
const MAX_CONFIG_BYTES: usize = 512 * 1024; // 512 KB

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiceBundleManifest {
    pub bundle_version: u32,
    pub deskforge_version: String,
    pub name: String,
    pub created_at: u64,
    pub theme: String,
    #[serde(default)]
    pub font_family: String,
    #[serde(default = "default_grid")]
    pub grid_snap: u32,
    #[serde(default)]
    pub hide_taskbar: bool,
    #[serde(default)]
    pub lock_outside_edit: bool,
    #[serde(default = "default_true")]
    pub osd_enabled: bool,
    #[serde(default = "default_true")]
    pub window_opacity_enabled: bool,
    #[serde(default)]
    pub window_opacity_rules: Vec<WindowOpacityRule>,
    #[serde(default)]
    pub sync: SyncConfig,
    #[serde(default)]
    pub widgets: BTreeMap<String, WidgetProfileEntry>,
    #[serde(default)]
    pub has_wallpaper: bool,
    #[serde(default)]
    pub has_starship: bool,
    #[serde(default)]
    pub has_fastfetch: bool,
}

fn default_grid() -> u32 {
    16
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize)]
pub struct ExportResult {
    pub path: String,
    pub name: String,
    pub widget_count: usize,
    pub has_wallpaper: bool,
    pub has_starship: bool,
    pub has_fastfetch: bool,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportResult {
    pub name: String,
    pub wallpaper_id: Option<String>,
    pub widget_count: usize,
    pub restored_wallpaper: bool,
    pub restored_starship: bool,
    pub restored_fastfetch: bool,
    #[serde(skip_serializing)]
    pub widget_data_pushes: Vec<(String, Map<String, Value>)>,
}

fn sanitize_bundle_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "DeskForge Rice".to_string();
    }
    trimmed
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect()
}

pub fn default_export_filename(name: &str) -> String {
    let mut slug = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if (ch == ' ' || ch == '-' || ch == '_') && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let clean = slug.trim_matches('-');
    if clean.is_empty() {
        "deskforge-setup.deskforge-rice".to_string()
    } else {
        format!("{}.deskforge-rice", clean)
    }
}

fn user_starship_path(home: &Path) -> PathBuf {
    home.join(".config").join("starship.toml")
}

fn user_fastfetch_path(home: &Path) -> PathBuf {
    home.join(".config").join("fastfetch").join("config.jsonc")
}

fn default_user_home() -> Option<PathBuf> {
    std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .ok()
        .map(PathBuf::from)
}

/// Exports the active DeskForge setup (wallpaper + widget positions/data + theme + font +
/// sync settings + Starship & Fastfetch dotfiles) into a self-contained `.deskforge-rice` archive.
pub fn export_bundle_to_path(
    app_root: &Path,
    widgets_root: &Path,
    cfg: &AppConfig,
    bundle_name: &str,
    dst_path: &Path,
    wallpaper_override: Option<&Path>,
    user_home_override: Option<&Path>,
) -> Result<ExportResult, String> {
    let name = sanitize_bundle_name(bundle_name);
    let temp_id = "0000000000000000";
    let captured = capture_current_profile(widgets_root, cfg, temp_id, Some(&name));

    let wp_path = wallpaper_override
        .map(PathBuf::from)
        .or_else(profiles::current_wallpaper_path);

    let mut wp_jpeg_bytes: Option<Vec<u8>> = None;
    if let Some(ref wp) = wp_path
        && let Ok(reader) = image::ImageReader::open(wp).and_then(|r| r.with_guessed_format())
            && let Ok(img) = reader.decode() {
                let bounded = if img.width() > 3840 || img.height() > 2160 {
                    img.thumbnail(3840, 2160)
                } else {
                    img
                };
                let rgb = bounded.to_rgb8();
                let mut buf = Vec::new();
                let mut cur = Cursor::new(&mut buf);
                if rgb.write_to(&mut cur, ImageFormat::Jpeg).is_ok() && !buf.is_empty() {
                    wp_jpeg_bytes = Some(buf);
                }
            }

    let home = user_home_override
        .map(PathBuf::from)
        .or_else(default_user_home);
    let starship_bytes = home
        .as_ref()
        .and_then(|h| fs::read(user_starship_path(h)).ok())
        .filter(|b| !b.is_empty() && b.len() <= MAX_CONFIG_BYTES);
    let fastfetch_bytes = home
        .as_ref()
        .and_then(|h| fs::read(user_fastfetch_path(h)).ok())
        .filter(|b| !b.is_empty() && b.len() <= MAX_CONFIG_BYTES);

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let manifest = RiceBundleManifest {
        bundle_version: BUNDLE_VERSION,
        deskforge_version: env!("CARGO_PKG_VERSION").to_string(),
        name: name.clone(),
        created_at: now,
        theme: cfg.theme.clone(),
        font_family: cfg.font_family.clone(),
        grid_snap: cfg.grid_snap,
        hide_taskbar: cfg.hide_taskbar,
        lock_outside_edit: cfg.lock_outside_edit,
        osd_enabled: cfg.osd_enabled,
        window_opacity_enabled: cfg.window_opacity_enabled,
        window_opacity_rules: cfg.window_opacity_rules.clone(),
        sync: cfg.sync.clone(),
        widgets: captured.widgets,
        has_wallpaper: wp_jpeg_bytes.is_some(),
        has_starship: starship_bytes.is_some(),
        has_fastfetch: fastfetch_bytes.is_some(),
    };

    if let Some(parent) = dst_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Zielordner nicht erstellbar: {}", e))?;
    }

    let tmp_path = dst_path.with_extension("deskforge-rice.df-tmp");
    {
        let file = File::create(&tmp_path)
            .map_err(|e| format!("Export-Datei konnte nicht erstellt werden: {}", e))?;
        let mut zip = ZipWriter::new(file);

        let deflate = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);

        let manifest_json = serde_json::to_string_pretty(&manifest)
            .map_err(|e| format!("Manifest-Serialisierung fehlgeschlagen: {}", e))?;
        zip.start_file("manifest.json", deflate)
            .map_err(|e| e.to_string())?;
        zip.write_all(manifest_json.as_bytes())
            .map_err(|e| e.to_string())?;

        if let Some(ref wp) = wp_jpeg_bytes {
            zip.start_file("wallpaper.jpg", stored)
                .map_err(|e| e.to_string())?;
            zip.write_all(wp).map_err(|e| e.to_string())?;
        }
        if let Some(ref st) = starship_bytes {
            zip.start_file("starship.toml", deflate)
                .map_err(|e| e.to_string())?;
            zip.write_all(st).map_err(|e| e.to_string())?;
        }
        if let Some(ref ff) = fastfetch_bytes {
            zip.start_file("fastfetch.jsonc", deflate)
                .map_err(|e| e.to_string())?;
            zip.write_all(ff).map_err(|e| e.to_string())?;
        }

        zip.finish().map_err(|e| format!("ZIP-Abschluss fehlgeschlagen: {}", e))?;
    }

    if dst_path.exists() {
        let _ = fs::remove_file(dst_path);
    }
    fs::rename(&tmp_path, dst_path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!("Export-Datei konnte nicht gespeichert werden: {}", e)
    })?;

    let bytes = fs::metadata(dst_path).map(|m| m.len()).unwrap_or(0);
    let _ = app_root; // reserved for future bundled assets
    Ok(ExportResult {
        path: dst_path.display().to_string(),
        name,
        widget_count: manifest.widgets.len(),
        has_wallpaper: manifest.has_wallpaper,
        has_starship: manifest.has_starship,
        has_fastfetch: manifest.has_fastfetch,
        bytes,
    })
}

fn read_bounded_entry<R: Read>(mut reader: R, limit: usize, label: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut chunk = [0u8; 16384];
    loop {
        let n = reader
            .read(&mut chunk)
            .map_err(|e| format!("Fehler beim Lesen von {}: {}", label, e))?;
        if n == 0 {
            break;
        }
        if out.len().saturating_add(n) > limit {
            return Err(format!("{} überschreitet das Größenlimit ({} Bytes)", label, limit));
        }
        out.extend_from_slice(&chunk[..n]);
    }
    Ok(out)
}

fn backup_and_write_dotfile(target: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let bak = target.with_extension("deskforge.bak");
    if target.is_file() && !bak.exists() {
        let _ = fs::copy(target, &bak);
    }
    let tmp = target.with_extension("df-tmp");
    fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    fs::rename(&tmp, target).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })
}

/// Imports a `.deskforge-rice` bundle safely (strict filename allowlist, Zip-Slip & Zip-Bomb
/// protection, zero shell-permission escalation) and applies wallpaper, profile, widgets,
/// config, and optional Starship/Fastfetch dotfiles live.
// [SECURITY-HYPOTHESIS] CWE-22 / CWE-409: Untrusted `.deskforge-rice` archive shared online
// could contain path-traversal entries (`../`), decompression bombs, or malicious JSON.
// [SECURITY-VERIFIED] Strict 4-file allowlist, `enclosed_name()` check, hard byte limits
// (`read_bounded_entry`), `image::decode` validation before saving wallpaper, and zero changes
// to `widget.permissions.shell`.
pub fn import_bundle_from_path(
    app_root: &Path,
    widgets_root: &Path,
    cfg: &mut AppConfig,
    src_path: &Path,
    apply_windows_wallpaper: bool,
    user_home_override: Option<&Path>,
) -> Result<ImportResult, String> {
    let file = File::open(src_path)
        .map_err(|e| format!("Bundle konnte nicht geöffnet werden: {}", e))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| format!("Ungültiges .deskforge-rice Archiv: {}", e))?;

    if archive.len() > MAX_ARCHIVE_ENTRIES {
        return Err("Archiv enthält zu viele Einträge".into());
    }

    let mut manifest_bytes: Option<Vec<u8>> = None;
    let mut wp_bytes: Option<Vec<u8>> = None;
    let mut starship_bytes: Option<Vec<u8>> = None;
    let mut fastfetch_bytes: Option<Vec<u8>> = None;

    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| format!("Archiv-Eintrag {} unlesbar: {}", i, e))?;
        if entry.is_symlink() {
            return Err("Symlink-Eintrag im Archiv blockiert".into());
        }
        let Some(safe_path) = entry.enclosed_name() else {
            return Err("Unsicherer Pfad im Archiv erkannt (Zip-Slip blockiert)".into());
        };
        let name = safe_path.to_string_lossy().replace('\\', "/");
        match name.as_str() {
            "manifest.json" => {
                manifest_bytes = Some(read_bounded_entry(entry, MAX_MANIFEST_BYTES, "manifest.json")?);
            }
            "wallpaper.jpg" => {
                wp_bytes = Some(read_bounded_entry(entry, MAX_WALLPAPER_BYTES, "wallpaper.jpg")?);
            }
            "starship.toml" => {
                starship_bytes = Some(read_bounded_entry(entry, MAX_CONFIG_BYTES, "starship.toml")?);
            }
            "fastfetch.jsonc" => {
                fastfetch_bytes = Some(read_bounded_entry(entry, MAX_CONFIG_BYTES, "fastfetch.jsonc")?);
            }
            _ => {
                // Ignore any unknown files safely without extracting them
            }
        }
    }

    let manifest_raw = manifest_bytes.ok_or_else(|| "manifest.json fehlt im Bundle".to_string())?;
    let manifest: RiceBundleManifest = serde_json::from_slice(&manifest_raw)
        .map_err(|e| format!("manifest.json ungültig: {}", e))?;
    if manifest.bundle_version == 0 || manifest.bundle_version > BUNDLE_VERSION {
        return Err(format!(
            "Nicht unterstützte Bundle-Version {}",
            manifest.bundle_version
        ));
    }

    let clean_name = sanitize_bundle_name(&manifest.name);

    // 1. Validate & save wallpaper + create local WallpaperProfile
    let mut wallpaper_id: Option<String> = None;
    let mut restored_wallpaper = false;
    let mut thumb_data_url: Option<String> = None;

    if let Some(ref raw_wp) = wp_bytes {
        // Validate image integrity before writing to disk
        let img = image::load_from_memory(raw_wp)
            .map_err(|e| format!("Ungültige Wallpaper-Bilddatei im Bundle: {}", e))?;
        let dir = profiles::profiles_dir(app_root);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let tmp_wp = dir.join("import-wp.tmp.jpg");
        img.to_rgb8()
            .save_with_format(&tmp_wp, ImageFormat::Jpeg)
            .map_err(|e| format!("Wallpaper speichern fehlgeschlagen: {}", e))?;
        if let Some(wp_id) = hash_file_content(&tmp_wp) {
            let final_wp = profile_wallpaper_copy_path(app_root, &wp_id);
            if final_wp.exists() {
                let _ = fs::remove_file(&final_wp);
            }
            fs::rename(&tmp_wp, &final_wp).map_err(|e| e.to_string())?;

            // Thumbnail for Studio & Spotlight profile card
            let thumb = img.resize_exact(144, 81, FilterType::Triangle).to_rgb8();
            let mut tb = Vec::new();
            let mut cur = Cursor::new(&mut tb);
            if thumb.write_to(&mut cur, ImageFormat::Jpeg).is_ok() {
                thumb_data_url = Some(format!(
                    "data:image/jpeg;base64,{}",
                    base64::engine::general_purpose::STANDARD.encode(&tb)
                ));
            }

            if apply_windows_wallpaper {
                restored_wallpaper = switch_wallpaper_for_profile(app_root, &wp_id);
            } else {
                restored_wallpaper = true;
            }
            wallpaper_id = Some(wp_id);
        } else {
            let _ = fs::remove_file(&tmp_wp);
        }
    }

    // 2. Apply profile to AppConfig & matching local widgets (never escalates shell permissions)
    let prof_id = wallpaper_id
        .clone()
        .unwrap_or_else(|| "0000000000000001".to_string());
    let profile = WallpaperProfile {
        wallpaper_id: prof_id.clone(),
        label: clean_name.clone(),
        theme: manifest.theme.clone(),
        font_family: manifest.font_family.clone(),
        grid_snap: manifest.grid_snap,
        updated_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        thumbnail_data_url: thumb_data_url,
        widgets: manifest.widgets.clone(),
    };
    if wallpaper_id.is_some() {
        let _ = save_profile(app_root, &profile);
    }

    cfg.hide_taskbar = manifest.hide_taskbar;
    cfg.lock_outside_edit = manifest.lock_outside_edit;
    cfg.osd_enabled = manifest.osd_enabled;
    cfg.window_opacity_enabled = manifest.window_opacity_enabled;
    cfg.window_opacity_rules = manifest.window_opacity_rules.clone();
    cfg.sync = manifest.sync.clone();

    let pushes = apply_profile_to_disk(app_root, widgets_root, cfg, &profile)?;

    // 3. Restore Starship & Fastfetch dotfiles (with `.deskforge.bak` safety backup)
    let home = user_home_override
        .map(PathBuf::from)
        .or_else(default_user_home);
    let mut restored_starship = false;
    let mut restored_fastfetch = false;

    if let Some(ref h) = home {
        if let Some(ref st) = starship_bytes {
            // Verify valid UTF-8 TOML before writing
            if let Ok(txt) = std::str::from_utf8(st)
                && toml::from_str::<toml::Value>(txt).is_ok()
                    && backup_and_write_dotfile(&user_starship_path(h), st).is_ok()
                {
                    restored_starship = true;
                }
        }
        if let Some(ref ff) = fastfetch_bytes
            && serde_json::from_slice::<Value>(ff).is_ok()
                && backup_and_write_dotfile(&user_fastfetch_path(h), ff).is_ok()
            {
                restored_fastfetch = true;
            }
    }

    Ok(ImportResult {
        name: clean_name,
        wallpaper_id,
        widget_count: pushes.len(),
        restored_wallpaper,
        restored_starship,
        restored_fastfetch,
        widget_data_pushes: pushes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{WidgetManifest, WidgetPermissions, save_widget_manifest};

    #[test]
    fn roundtrip_export_and_import_restores_widgets_wallpaper_and_dotfiles() {
        let base = std::env::temp_dir().join(format!(
            "deskforge-rice-test-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let src_app = base.join("src-app");
        let src_widgets = src_app.join("widgets");
        let src_home = base.join("src-home");
        let dst_app = base.join("dst-app");
        let dst_widgets = dst_app.join("widgets");
        let dst_home = base.join("dst-home");

        fs::create_dir_all(src_widgets.join("clock")).unwrap();
        fs::create_dir_all(dst_widgets.join("clock")).unwrap();
        fs::write(src_widgets.join("clock").join("index.html"), "<html></html>").unwrap();
        fs::write(dst_widgets.join("clock").join("index.html"), "<html></html>").unwrap();
        fs::create_dir_all(src_home.join(".config").join("fastfetch")).unwrap();

        // Source widget manifest + data
        let m_src = WidgetManifest {
            id: "clock".into(),
            name: "Clock".into(),
            x: 320,
            y: 140,
            width: 500,
            height: 220,
            scale: 1.25,
            enabled: true,
            locked: true,
            monitor: Some(0),
            permissions: WidgetPermissions::default(),
        };
        save_widget_manifest(&src_widgets.join("clock"), &m_src).unwrap();
        fs::write(
            src_widgets.join("clock").join("data.json"),
            r#"{"opacity":0.88}"#,
        )
        .unwrap();

        // Destination starts with different defaults
        let m_dst = WidgetManifest {
            id: "clock".into(),
            name: "Clock".into(),
            x: 20,
            y: 20,
            width: 300,
            height: 150,
            scale: 1.0,
            enabled: false,
            locked: false,
            monitor: None,
            permissions: WidgetPermissions::default(),
        };
        save_widget_manifest(&dst_widgets.join("clock"), &m_dst).unwrap();

        // Source dotfiles + fake wallpaper image
        fs::write(
            src_home.join(".config").join("starship.toml"),
            "[directory]\nstyle = \"bold #c59659\"\n",
        )
        .unwrap();
        fs::write(
            src_home.join(".config").join("fastfetch").join("config.jsonc"),
            r##"{"display":{"color":{"keys":"#c59659"}}}"##,
        )
        .unwrap();
        let wp_src = base.join("wp.png");
        image::RgbaImage::from_pixel(64, 36, image::Rgba([30, 26, 22, 255]))
            .save(&wp_src)
            .unwrap();

        let src_cfg = AppConfig {
            theme: "nord".into(),
            font_family: "JetBrainsMono Nerd Font".into(),
            grid_snap: 24,
            osd_enabled: true,
            ..Default::default()
        };

        let bundle_file = base.join("my-rice.deskforge-rice");
        let exp = export_bundle_to_path(
            &src_app,
            &src_widgets,
            &src_cfg,
            "Obsidian Gold",
            &bundle_file,
            Some(&wp_src),
            Some(&src_home),
        )
        .expect("export should succeed");
        assert!(exp.has_wallpaper);
        assert!(exp.has_starship);
        assert!(exp.has_fastfetch);
        assert_eq!(exp.widget_count, 1);

        let mut dst_cfg = AppConfig::default();
        let imp = import_bundle_from_path(
            &dst_app,
            &dst_widgets,
            &mut dst_cfg,
            &bundle_file,
            false,
            Some(&dst_home),
        )
        .expect("import should succeed");

        assert_eq!(imp.name, "Obsidian Gold");
        assert!(imp.restored_wallpaper);
        assert!(imp.restored_starship);
        assert!(imp.restored_fastfetch);
        assert_eq!(dst_cfg.theme, "nord");
        assert_eq!(dst_cfg.font_family, "JetBrainsMono Nerd Font");
        assert_eq!(dst_cfg.grid_snap, 24);

        let loaded_m = crate::config::load_widget_manifest(&dst_widgets.join("clock")).unwrap();
        assert_eq!(loaded_m.x, 320);
        assert_eq!(loaded_m.y, 140);
        assert_eq!(loaded_m.scale, 1.25);
        assert!(loaded_m.enabled);
        assert!(loaded_m.locked);

        let restored_st = fs::read_to_string(dst_home.join(".config").join("starship.toml")).unwrap();
        assert!(restored_st.contains("#c59659"));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn import_blocks_zip_slip_entries() {
        let base = std::env::temp_dir().join(format!(
            "deskforge-zipslip-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&base).unwrap();
        let bad_zip = base.join("evil.deskforge-rice");
        {
            let f = File::create(&bad_zip).unwrap();
            let mut z = ZipWriter::new(f);
            z.start_file("../evil.txt", SimpleFileOptions::default()).unwrap();
            z.write_all(b"pwned").unwrap();
            z.finish().unwrap();
        }
        let mut cfg = AppConfig::default();
        let res = import_bundle_from_path(&base, &base, &mut cfg, &bad_zip, false, Some(&base));
        assert!(res.is_err());
        assert!(!base.join("../evil.txt").exists());
        let _ = fs::remove_dir_all(&base);
    }
}
