use crate::widget_sdk;
use std::fs;
use std::path::{Path, PathBuf};

/// Discovered Steam Workshop package ready for sandboxed Kagami import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkshopItem {
    pub workshop_id: String,
    pub package_path: PathBuf,
    pub kind: WorkshopPackageKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkshopPackageKind {
    Widget,
    RiceBundle,
}

/// Summary returned after scanning and importing Steam Workshop items.
#[derive(Debug, Clone, Default)]
pub struct WorkshopSyncReport {
    pub scanned_items: usize,
    pub imported_widgets: Vec<String>,
    pub skipped_bundles: usize,
    pub errors: Vec<String>,
}

/// Parses Steam `libraryfolders.vdf` text and extracts declared Steam library root paths.
/// Pure-Rust parser with zero proprietary Steamworks SDK dependencies (GPLv3-clean).
pub fn parse_steam_library_folders(vdf_content: &str) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for line in vdf_content.lines() {
        let trimmed = line.trim();
        let mut tokens = Vec::new();
        let mut chars = trimmed.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '"' {
                let mut val = String::new();
                while let Some(inner) = chars.next() {
                    if inner == '\\' {
                        if let Some(escaped) = chars.next() {
                            val.push(escaped);
                        }
                    } else if inner == '"' {
                        break;
                    } else {
                        val.push(inner);
                    }
                }
                tokens.push(val);
            }
        }
        if tokens.len() >= 2 && tokens[0].eq_ignore_ascii_case("path") && !tokens[1].is_empty() {
            let p = PathBuf::from(&tokens[1]);
            if !roots.contains(&p) {
                roots.push(p);
            }
        }
    }
    roots
}

/// Validates that a Steam Workshop folder name is strictly ASCII digits (1..=20 chars).
fn is_valid_workshop_id(name: &str) -> bool {
    !name.is_empty() && name.len() <= 20 && name.bytes().all(|b| b.is_ascii_digit())
}

/// Scans `steamapps/workshop/content/<app_id>` for `.kgwidget` and `.kagami-rice` packages.
// [SECURITY-HYPOTHESIS] CWE-22 / CWE-59: Untrusted Workshop item folders could contain
// symlinks, path-traversal names, or arbitrary executables outside the Workshop root.
// [SECURITY-VERIFIED] Enforces strict numeric item directory names (`is_valid_workshop_id`),
// skips symlinks via `symlink_metadata`, restricts discovery to `.kgwidget` and `.kagami-rice`
// files, and routes all extraction through `widget_sdk::import_widget_package`.
pub fn discover_steam_workshop_items(workshop_content_root: &Path) -> Vec<WorkshopItem> {
    let mut items = Vec::new();
    let Ok(entries) = fs::read_dir(workshop_content_root) else {
        return items;
    };

    for entry in entries.flatten() {
        let dir_path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&dir_path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_dir() {
            continue;
        }
        let Some(id_str) = dir_path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !is_valid_workshop_id(id_str) {
            continue;
        }

        let Ok(files) = fs::read_dir(&dir_path) else {
            continue;
        };
        for file_entry in files.flatten() {
            let fpath = file_entry.path();
            let Ok(fmeta) = fs::symlink_metadata(&fpath) else {
                continue;
            };
            if fmeta.file_type().is_symlink() || !fmeta.is_file() {
                continue;
            }
            let ext = fpath
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase());
            let kind = match ext.as_deref() {
                Some("kgwidget") => WorkshopPackageKind::Widget,
                Some("kagami-rice") | Some("kgrice") => WorkshopPackageKind::RiceBundle,
                _ => continue,
            };
            items.push(WorkshopItem {
                workshop_id: id_str.to_string(),
                package_path: fpath,
                kind,
            });
        }
    }

    items.sort_by(|a, b| a.workshop_id.cmp(&b.workshop_id).then(a.package_path.cmp(&b.package_path)));
    items
}

/// Imports discovered Steam Workshop `.kgwidget` items into `widgets_root` through Kagami's
/// hardened pure-Rust package importer (25 MB cap, zip-slip guard, Default-Deny shell perms).
pub fn sync_steam_workshop_widgets(
    workshop_content_root: &Path,
    widgets_root: &Path,
) -> WorkshopSyncReport {
    let items = discover_steam_workshop_items(workshop_content_root);
    let mut report = WorkshopSyncReport {
        scanned_items: items.len(),
        ..WorkshopSyncReport::default()
    };

    for item in items {
        match item.kind {
            WorkshopPackageKind::Widget => {
                match widget_sdk::import_widget_package(widgets_root, &item.package_path) {
                    Ok(manifest) => {
                        let marker = widgets_root
                            .join(&manifest.id)
                            .join(".steam-workshop-id");
                        let _ = fs::write(marker, &item.workshop_id);
                        report.imported_widgets.push(manifest.id);
                    }
                    Err(e) => {
                        report
                            .errors
                            .push(format!("workshop:{}: {}", item.workshop_id, e));
                    }
                }
            }
            WorkshopPackageKind::RiceBundle => {
                // Full rice bundles alter wallpaper & layout and remain explicit user imports.
                report.skipped_bundles += 1;
            }
        }
    }

    report
}

/// Locates `steamapps/workshop/content/<app_id>` across default Steam libraries on Windows.
pub fn find_steam_workshop_root(app_id: u32) -> Option<PathBuf> {
    if app_id == 0 {
        return None;
    }
    let mut candidate_roots = Vec::new();
    for env_key in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Ok(base) = std::env::var(env_key) {
            candidate_roots.push(PathBuf::from(base).join("Steam"));
        }
    }
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        candidate_roots.push(PathBuf::from(local_app).join("Steam"));
    }

    let mut all_libraries = candidate_roots.clone();
    for root in &candidate_roots {
        let vdf = root.join("steamapps").join("libraryfolders.vdf");
        if let Ok(content) = fs::read_to_string(&vdf) {
            for lib in parse_steam_library_folders(&content) {
                if !all_libraries.contains(&lib) {
                    all_libraries.push(lib);
                }
            }
        }
    }

    let suffix = PathBuf::from("steamapps")
        .join("workshop")
        .join("content")
        .join(app_id.to_string());
    all_libraries
        .into_iter()
        .map(|lib| lib.join(&suffix))
        .find(|p| p.is_dir())
}

/// Runs Steam Workshop discovery at startup when `KAGAMI_STEAM_APP_ID` is configured (> 0).
pub fn sync_configured_workshop_on_startup(widgets_root: &Path) -> Option<WorkshopSyncReport> {
    let raw_id = std::env::var("KAGAMI_STEAM_APP_ID").ok()?;
    let app_id: u32 = raw_id.trim().parse().ok()?;
    let workshop_root = find_steam_workshop_root(app_id)?;
    Some(sync_steam_workshop_widgets(&workshop_root, widgets_root))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    #[test]
    fn parse_libraryfolders_vdf_extracts_unescaped_paths() {
        let sample = r#"
"libraryfolders"
{
    "0"
    {
        "path"		"C:\\Program Files (x86)\\Steam"
        "label"		""
    }
    "1"
    {
        "path"		"D:\\SteamLibrary"
    }
}
"#;
        let libs = parse_steam_library_folders(sample);
        assert_eq!(
            libs,
            vec![
                PathBuf::from(r"C:\Program Files (x86)\Steam"),
                PathBuf::from(r"D:\SteamLibrary"),
            ]
        );
    }

    #[test]
    fn discover_and_sync_imports_valid_kgwidget_and_ignores_invalid_dirs() {
        let tmp = std::env::temp_dir().join(format!("kagami-steam-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let workshop_root = tmp.join("workshop");
        let widgets_root = tmp.join("widgets");
        fs::create_dir_all(&workshop_root).unwrap();
        fs::create_dir_all(&widgets_root).unwrap();

        // Non-numeric dir must be ignored
        let bad_dir = workshop_root.join("not-an-id");
        fs::create_dir_all(&bad_dir).unwrap();
        fs::write(bad_dir.join("evil.kgwidget"), b"not a zip").unwrap();

        // Valid numeric Workshop item containing a .kgwidget zip with shell permissions that must be stripped
        let item_dir = workshop_root.join("314159265");
        fs::create_dir_all(&item_dir).unwrap();
        let pkg_path = item_dir.join("sample-clock.kgwidget");
        {
            let file = fs::File::create(&pkg_path).unwrap();
            let mut zip = ZipWriter::new(file);
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            zip.start_file("widget.toml", opts).unwrap();
            zip.write_all(
                br#"id = "workshop-sample"
name = "Workshop Sample"
entry = "index.html"
width = 240
height = 120
enabled = true

[permissions]
shell = ["cmd"]
"#,
            )
            .unwrap();
            zip.start_file("index.html", opts).unwrap();
            zip.write_all(b"<!doctype html><html><body>ok</body></html>")
                .unwrap();
            zip.finish().unwrap();
        }
        // Also place a rice bundle in a second valid item dir to verify it is skipped safely
        let rice_dir = workshop_root.join("271828182");
        fs::create_dir_all(&rice_dir).unwrap();
        fs::write(rice_dir.join("theme.kagami-rice"), b"placeholder").unwrap();

        let items = discover_steam_workshop_items(&workshop_root);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].workshop_id, "271828182");
        assert_eq!(items[0].kind, WorkshopPackageKind::RiceBundle);
        assert_eq!(items[1].workshop_id, "314159265");
        assert_eq!(items[1].kind, WorkshopPackageKind::Widget);

        let report = sync_steam_workshop_widgets(&workshop_root, &widgets_root);
        assert_eq!(report.scanned_items, 2);
        assert_eq!(report.imported_widgets, vec!["workshop-sample".to_string()]);
        assert_eq!(report.skipped_bundles, 1);
        assert!(report.errors.is_empty());

        let manifest = crate::config::load_widget_manifest(&widgets_root.join("workshop-sample"))
            .expect("manifest must load");
        assert!(
            manifest.permissions.shell.is_empty(),
            "Workshop import must strip shell permissions (Default-Deny)"
        );
        assert_eq!(
            fs::read_to_string(widgets_root.join("workshop-sample").join(".steam-workshop-id"))
                .unwrap(),
            "314159265"
        );

        let _ = fs::remove_dir_all(&tmp);
    }
}
