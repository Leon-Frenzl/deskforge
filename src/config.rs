use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WidgetPermissions {
    #[serde(default = "default_true")]
    pub system_stats: bool,
    #[serde(default)]
    pub http: bool,
    #[serde(default = "default_true")]
    pub storage: bool,
    /// Opt-in allowlist of executable names (e.g. ["git", "winget"]).
    /// Never auto-enabled from AI output without explicit user approval.
    #[serde(default)]
    pub shell: Vec<String>,
}

impl Default for WidgetPermissions {
    fn default() -> Self {
        Self {
            system_stats: true,
            http: false,
            storage: true,
            shell: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WidgetManifest {
    pub id: String,
    pub name: String,
    #[serde(default = "default_pos")]
    pub x: i32,
    #[serde(default = "default_pos")]
    pub y: i32,
    #[serde(default = "default_width")]
    pub width: u32,
    #[serde(default = "default_height")]
    pub height: u32,
    #[serde(default = "default_scale")]
    pub scale: f64,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub locked: bool,
    /// Optional target monitor index (0 = primary, 1 = second display, etc.)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monitor: Option<usize>,
    #[serde(default)]
    pub permissions: WidgetPermissions,
}

fn default_true() -> bool {
    true
}
fn default_pos() -> i32 {
    60
}
fn default_width() -> u32 {
    320
}
fn default_height() -> u32 {
    180
}
fn default_scale() -> f64 {
    1.0
}

impl WidgetManifest {
    pub fn scaled_size(&self) -> (u32, u32) {
        let s = self.scale.clamp(0.5, 1.5);
        let w = ((self.width as f64 * s).round() as u32).clamp(60, 3840);
        let h = ((self.height as f64 * s).round() as u32).clamp(30, 2160);
        (w, h)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WindowOpacityRule {
    /// Lowercase process executable name (e.g. "code.exe", "obsidian.exe")
    pub process: String,
    /// Opacity percentage when focused (40..=100)
    #[serde(default = "default_active_opacity")]
    pub active_opacity: u8,
    /// Opacity percentage when unfocused (40..=100)
    #[serde(default = "default_inactive_opacity")]
    pub inactive_opacity: u8,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_active_opacity() -> u8 {
    94
}
fn default_inactive_opacity() -> u8 {
    84
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncConfig {
    #[serde(default = "default_true")]
    pub windows_accent: bool,
    #[serde(default = "default_true")]
    pub vscode: bool,
    #[serde(default = "default_true")]
    pub obsidian: bool,
    #[serde(default = "default_true")]
    pub terminal: bool,
    #[serde(default = "default_true")]
    pub browser: bool,
    #[serde(default = "default_true")]
    pub yazi: bool,
    #[serde(default = "default_true")]
    pub discord: bool,
    #[serde(default = "default_true")]
    pub spicetify: bool,
}

impl Default for SyncConfig {
    fn default() -> Self {
        Self {
            windows_accent: true,
            vscode: true,
            obsidian: true,
            terminal: true,
            browser: true,
            yazi: true,
            discord: true,
            spicetify: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default = "default_theme_id")]
    pub theme: String,
    /// Grid snap size in pixels (0 = disabled, default = 16)
    #[serde(default = "default_grid_snap")]
    pub grid_snap: u32,
    /// Hide the Windows taskbar while DeskForge is running (auto-restored on exit)
    #[serde(default)]
    pub hide_taskbar: bool,
    /// Optional global font family (e.g. "JetBrainsMono NF") applied uniformly to all widgets
    #[serde(default)]
    pub font_family: String,
    /// Automatically load saved local wallpaper profiles when the Windows wallpaper changes
    #[serde(default = "default_true")]
    pub auto_wallpaper_profiles: bool,
    /// When true, widgets can only be dragged while Global Edit Mode (Ctrl+Alt+E) is active
    #[serde(default)]
    pub lock_outside_edit: bool,
    /// Show DeskForge SwayOSD-style glass overlays for volume, mute, media & CapsLock
    #[serde(default = "default_true")]
    pub osd_enabled: bool,
    /// Enable Hyprland-style per-app window transparency rules
    #[serde(default = "default_true")]
    pub window_opacity_enabled: bool,
    /// Per-process opacity rules (active/inactive %)
    #[serde(default)]
    pub window_opacity_rules: Vec<WindowOpacityRule>,
    /// Per-adapter toggle flags for System-Wide Theme-Sync
    #[serde(default)]
    pub sync: SyncConfig,
    /// Last DeskForge version that completed automatic startup migration
    #[serde(default)]
    pub last_migrated_version: String,
}

fn default_theme_id() -> String {
    "wallpaper".to_string()
}
fn default_grid_snap() -> u32 {
    16
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: default_theme_id(),
            grid_snap: default_grid_snap(),
            hide_taskbar: false,
            font_family: String::new(),
            auto_wallpaper_profiles: true,
            lock_outside_edit: true,
            osd_enabled: true,
            window_opacity_enabled: true,
            window_opacity_rules: Vec::new(),
            sync: SyncConfig::default(),
            last_migrated_version: String::new(),
        }
    }
}

impl AppConfig {
    pub fn load(root: &Path) -> Self {
        let path = root.join("config.local.toml");
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(cfg) = toml::from_str::<AppConfig>(&raw) {
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self, root: &Path) -> Result<(), String> {
        let path = root.join("config.local.toml");
        let content = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(&path, content).map_err(|e| e.to_string())
    }
}

/// Validates a widget ID to strictly allow `[a-z0-9_-]` (1..=48 chars), preventing path traversal.
pub fn is_valid_widget_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 48
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

pub fn load_widget_manifest(widget_dir: &Path) -> Result<WidgetManifest, String> {
    let manifest_path = widget_dir.join("widget.toml");
    let raw = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("Failed to read {}: {}", manifest_path.display(), e))?;
    let mut manifest: WidgetManifest = toml::from_str(&raw)
        .map_err(|e| format!("Invalid TOML in {}: {}", manifest_path.display(), e))?;
    if !is_valid_widget_id(&manifest.id) {
        return Err(format!("Invalid widget id '{}'", manifest.id));
    }
    manifest.width = manifest.width.clamp(80, 3840);
    manifest.height = manifest.height.clamp(40, 2160);
    manifest.scale = if manifest.scale.is_finite() {
        manifest.scale.clamp(0.5, 1.5)
    } else {
        1.0
    };
    Ok(manifest)
}

pub fn save_widget_manifest(widget_dir: &Path, manifest: &WidgetManifest) -> Result<(), String> {
    if !is_valid_widget_id(&manifest.id) {
        return Err(format!("Invalid widget id '{}'", manifest.id));
    }
    fs::create_dir_all(widget_dir).map_err(|e| e.to_string())?;
    let manifest_path = widget_dir.join("widget.toml");
    let content = toml::to_string_pretty(manifest).map_err(|e| e.to_string())?;
    fs::write(&manifest_path, content).map_err(|e| e.to_string())
}

pub fn discover_widgets(widgets_root: &Path) -> Vec<(PathBuf, WidgetManifest)> {
    let mut found = Vec::new();
    let Ok(entries) = fs::read_dir(widgets_root) else {
        return found;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let html_path = path.join("index.html");
        if !html_path.is_file() {
            continue;
        }
        if let Ok(manifest) = load_widget_manifest(&path) {
            found.push((path, manifest));
        }
    }
    found.sort_by(|a, b| a.1.id.cmp(&b.1.id));
    found
}
