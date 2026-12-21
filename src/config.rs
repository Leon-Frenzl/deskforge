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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiConfig {
    /// "openai_compatible" (OpenAI, OpenRouter, Ollama, LM Studio) or "gemini"
    #[serde(default = "default_provider")]
    pub provider: String,
    #[serde(default = "default_base_url")]
    pub base_url: String,
    #[serde(default = "default_model")]
    pub model: String,
    /// Optional local API key override. Prefer setting DESKFORGE_API_KEY, OPENAI_API_KEY, or GEMINI_API_KEY.
    #[serde(default)]
    pub api_key: String,
}

fn default_provider() -> String {
    "openai_compatible".to_string()
}
fn default_base_url() -> String {
    "https://api.openai.com/v1".to_string()
}
fn default_model() -> String {
    "gpt-4o-mini".to_string()
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            provider: default_provider(),
            base_url: default_base_url(),
            model: default_model(),
            api_key: String::new(),
        }
    }
}

impl AiConfig {
    /// Resolves API key from local config or environment variables.
    pub fn resolved_api_key(&self) -> String {
        if !self.api_key.trim().is_empty() {
            return self.api_key.trim().to_string();
        }
        if let Ok(v) = std::env::var("DESKFORGE_API_KEY") {
            if !v.trim().is_empty() {
                return v.trim().to_string();
            }
        }
        match self.provider.as_str() {
            "gemini" => std::env::var("GEMINI_API_KEY").unwrap_or_default(),
            _ => std::env::var("OPENAI_API_KEY").unwrap_or_default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub ai: AiConfig,
    #[serde(default = "default_theme_id")]
    pub theme: String,
    /// Grid snap size in pixels (0 = disabled, default = 16)
    #[serde(default = "default_grid_snap")]
    pub grid_snap: u32,
    /// Hide the Windows taskbar while DeskForge is running (auto-restored on exit)
    #[serde(default)]
    pub hide_taskbar: bool,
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
            ai: AiConfig::default(),
            theme: default_theme_id(),
            grid_snap: default_grid_snap(),
            hide_taskbar: false,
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

/// Sanitizes an arbitrary string into a safe widget ID.
pub fn sanitize_widget_id(raw: &str) -> String {
    let cleaned: String = raw
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('-');
    let truncated: String = trimmed.chars().take(48).collect();
    if is_valid_widget_id(&truncated) {
        truncated
    } else {
        format!(
            "widget-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(1)
        )
    }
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
