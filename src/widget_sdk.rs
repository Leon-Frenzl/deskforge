use crate::config::{
    WidgetManifest, WidgetPermissions, is_valid_widget_id, load_widget_manifest,
    save_widget_manifest,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Built-in opt-in DeskForge design kit served at `http://deskforge.localhost/sdk/base.css`.
/// Gives custom & community widgets instant visual harmony with live wallpaper theme tokens.
pub const BASE_CSS: &str = r#"/* DeskForge Widget SDK — Base Design Kit (/sdk/base.css) */
:root {
  --df-fg: #f4f6fa;
  --df-fg-muted: rgba(244, 246, 250, 0.58);
  --df-accent: #5b8cff;
  --df-accent-2: #7aa3ff;
  --df-accent-glow: rgba(91, 140, 255, 0.28);
  --df-line: rgba(255, 255, 255, 0.14);
  --df-shadow: rgba(0, 0, 0, 0.42);
  --df-surface: rgba(14, 16, 22, 0.72);
  --df-surface-2: rgba(22, 26, 36, 0.82);
  --df-border: rgba(255, 255, 255, 0.14);
  --df-font: "JetBrainsMono NF", "Cascadia Code", "Segoe UI Variable Text", system-ui, sans-serif;
}

* { box-sizing: border-box; }

html, body {
  margin: 0;
  padding: 0;
  width: 100%;
  height: 100%;
  background: transparent;
  overflow: hidden;
  user-select: none;
  color: var(--df-fg);
  font-family: var(--df-font);
  -webkit-font-smoothing: antialiased;
}

.df-card {
  width: 100%;
  height: 100%;
  padding: 12px 16px;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
  gap: 10px;
  color: var(--df-fg);
  cursor: grab;
}
.df-card:active { cursor: grabbing; }

.df-glass {
  background: var(--df-surface);
  border: 1px solid var(--df-border);
  border-radius: 14px;
  backdrop-filter: blur(16px);
}

.df-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.df-title {
  font-size: 10.5px;
  font-weight: 700;
  letter-spacing: 1.8px;
  text-transform: uppercase;
  color: var(--df-fg);
}

.df-meta {
  font-size: 10.5px;
  letter-spacing: 0.8px;
  color: var(--df-fg-muted);
}

.df-value {
  font-size: 28px;
  font-weight: 600;
  line-height: 1.05;
  letter-spacing: -0.8px;
  font-variant-numeric: tabular-nums;
  color: var(--df-fg);
}

.df-sub {
  font-size: 11.5px;
  line-height: 1.4;
  color: var(--df-fg-muted);
}

.df-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
}

.df-bar {
  width: 100%;
  height: 5px;
  border-radius: 99px;
  background: var(--df-line);
  overflow: hidden;
}

.df-bar-fill {
  height: 100%;
  width: 0%;
  border-radius: 99px;
  background: var(--df-accent);
  transition: width 0.3s ease;
}

.df-btn {
  background: transparent;
  color: var(--df-fg);
  border: 1px solid var(--df-line);
  border-radius: 7px;
  padding: 4px 9px;
  font-size: 11px;
  font-family: inherit;
  cursor: pointer;
  transition: border-color 0.15s, color 0.15s;
}
.df-btn:hover { border-color: var(--df-accent); color: var(--df-accent); }

.df-input {
  width: 100%;
  flex: 1;
  background: transparent;
  border: none;
  outline: none;
  resize: none;
  color: var(--df-fg);
  font-family: inherit;
  font-size: 12.5px;
  line-height: 1.45;
  user-select: text;
}
.df-input::placeholder { color: var(--df-fg-muted); }
"#;

/// Converts an arbitrary user-entered widget name into a strict `[a-z0-9_-]{1,48}` ID.
pub fn slugify_widget_id(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for c in raw.trim().to_ascii_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' {
            out.push(c);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
        if out.len() >= 40 {
            break;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if is_valid_widget_id(&trimmed) {
        trimmed
    } else {
        "custom-widget".to_string()
    }
}

fn unique_widget_id(widgets_root: &Path, base: &str) -> String {
    if !widgets_root.join(base).exists() {
        return base.to_string();
    }
    for n in 2..=99 {
        let candidate = format!("{}-{}", base, n);
        if is_valid_widget_id(&candidate) && !widgets_root.join(&candidate).exists() {
            return candidate;
        }
    }
    format!(
        "widget-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(1)
    )
}

fn escape_html_text(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn render_template_html(name: &str, template: &str) -> String {
    let title = escape_html_text(name);
    match template {
        "note" => format!(
            r#"<!doctype html>
<html lang="de">
<head>
<meta charset="utf-8" />
<link rel="stylesheet" href="/sdk/base.css" />
</head>
<body>
  <div class="df-card" data-deskforge-drag>
    <div class="df-head">
      <span class="df-title">{title}</span>
      <span class="df-meta" id="savedState">LOKAL</span>
    </div>
    <textarea id="note" class="df-input" placeholder="Notiz hier eingeben (speichert automatisch)…"></textarea>
  </div>
  <script>
    const ta = document.getElementById('note');
    const st = document.getElementById('savedState');
    let timer = null;
    window.deskforge.storage.get('text').then(v => {{
      if (typeof v === 'string') ta.value = v;
    }}).catch(() => {{}});
    ta.addEventListener('input', () => {{
      st.textContent = 'SPEICHERT…';
      clearTimeout(timer);
      timer = setTimeout(() => {{
        window.deskforge.storage.set('text', ta.value)
          .then(() => {{ st.textContent = 'GESPEICHERT'; }})
          .catch(() => {{}});
      }}, 250);
    }});
  </script>
</body>
</html>
"#
        ),
        "metric" => format!(
            r#"<!doctype html>
<html lang="de">
<head>
<meta charset="utf-8" />
<link rel="stylesheet" href="/sdk/base.css" />
</head>
<body>
  <div class="df-card" data-deskforge-drag>
    <div class="df-head">
      <span class="df-title">{title}</span>
      <span class="df-meta" id="host">—</span>
    </div>
    <div class="df-row">
      <div>
        <div class="df-meta">CPU</div>
        <div class="df-value" id="cpuVal">00%</div>
      </div>
      <div style="text-align:right;">
        <div class="df-meta">RAM</div>
        <div class="df-value" id="ramVal">00%</div>
      </div>
    </div>
    <div class="df-bar"><div class="df-bar-fill" id="cpuBar"></div></div>
  </div>
  <script>
    let isVisible = true;
    async function poll() {{
      if (!isVisible) return;
      try {{
        const s = await window.deskforge.getSystemStats();
        const cpu = Math.round(s.cpu_percent || 0);
        const ram = Math.round(s.memory_percent || 0);
        document.getElementById('host').textContent = (s.hostname || 'PC').toUpperCase();
        document.getElementById('cpuVal').textContent = String(cpu).padStart(2, '0') + '%';
        document.getElementById('ramVal').textContent = String(ram).padStart(2, '0') + '%';
        document.getElementById('cpuBar').style.width = cpu + '%';
      }} catch (e) {{}}
    }}
    window.addEventListener('deskforge:visibility', (e) => {{
      isVisible = !(e.detail && e.detail.visible === false);
      if (isVisible) poll();
    }});
    poll();
    setInterval(poll, 2000);
  </script>
</body>
</html>
"#
        ),
        "api" => format!(
            r#"<!doctype html>
<html lang="de">
<head>
<meta charset="utf-8" />
<link rel="stylesheet" href="/sdk/base.css" />
</head>
<body>
  <div class="df-card" data-deskforge-drag>
    <div class="df-head">
      <span class="df-title">{title}</span>
      <button class="df-btn" onclick="refresh()">Reload</button>
    </div>
    <div class="df-value" id="price">—</div>
    <div class="df-sub" id="status">Bereit · deskforge.httpGet()</div>
  </div>
  <script>
    let isVisible = true;
    async function refresh() {{
      if (!isVisible) return;
      try {{
        const res = await window.deskforge.httpGet('https://api.coinbase.com/v2/prices/BTC-EUR/spot');
        const json = JSON.parse(res.body);
        const amt = Number(json.data.amount);
        document.getElementById('price').textContent = amt.toLocaleString('de-DE', {{ maximumFractionDigits: 0 }}) + ' €';
        document.getElementById('status').textContent = 'BTC / EUR · Live';
      }} catch (e) {{
        document.getElementById('status').textContent = 'Offline oder API nicht erreichbar';
      }}
    }}
    window.addEventListener('deskforge:visibility', (e) => {{
      isVisible = !(e.detail && e.detail.visible === false);
      if (isVisible) refresh();
    }});
    refresh();
    setInterval(refresh, 60000);
  </script>
</body>
</html>
"#
        ),
        _ => format!(
            r#"<!doctype html>
<html lang="de">
<head>
<meta charset="utf-8" />
<link rel="stylesheet" href="/sdk/base.css" />
</head>
<body>
  <div class="df-card" data-deskforge-drag>
    <div class="df-head">
      <span class="df-title">{title}</span>
      <span class="df-meta">SDK</span>
    </div>
    <div class="df-value">Hallo Welt</div>
    <div class="df-sub">Bearbeite <code>index.html</code> — Änderungen laden sofort live.</div>
  </div>
</body>
</html>
"#
        ),
    }
}

/// Creates a new widget directory with `widget.toml` and `index.html` from a clean starter template.
pub fn create_widget_from_template(
    widgets_root: &Path,
    raw_name: &str,
    template: &str,
    size_preset: &str,
    screen_w: u32,
    screen_h: u32,
) -> Result<WidgetManifest, String> {
    let name = if raw_name.trim().is_empty() {
        "Mein Widget".to_string()
    } else {
        raw_name.trim().chars().take(48).collect()
    };
    let id = unique_widget_id(widgets_root, &slugify_widget_id(&name));
    let (width, height) = match size_preset {
        "sm" => (260, 120),
        "lg" => (480, 240),
        _ => (360, 180),
    };
    let x = ((screen_w.saturating_sub(width)) / 2) as i32;
    let y = ((screen_h.saturating_sub(height)) / 2) as i32;

    let permissions = WidgetPermissions {
        system_stats: template == "metric",
        http: template == "api",
        storage: true,
        shell: Vec::new(),
    };

    let manifest = WidgetManifest {
        id: id.clone(),
        name: name.clone(),
        x,
        y,
        width,
        height,
        scale: 1.0,
        enabled: true,
        locked: false,
        monitor: Some(0),
        permissions,
    };

    let dir = widgets_root.join(&id);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    save_widget_manifest(&dir, &manifest)?;
    let html = render_template_html(&name, template);
    fs::write(dir.join("index.html"), html).map_err(|e| e.to_string())?;
    Ok(manifest)
}

/// Allowlist of safe static asset extensions permitted inside `.dfwidget` packages.
pub fn is_safe_widget_asset(file_name: &str) -> bool {
    let lower = file_name.to_ascii_lowercase();
    if lower == "data.json" || lower.contains("..") || lower.contains('/') || lower.contains('\\') {
        return false;
    }
    matches!(
        Path::new(&lower).extension().and_then(|e| e.to_str()),
        Some("toml" | "html" | "css" | "js" | "png" | "jpg" | "jpeg" | "webp" | "svg" | "woff2" | "json")
    )
}

/// Exports a widget folder (excluding private `data.json`) as a shareable `<id>.dfwidget` archive.
pub fn export_widget_package(
    widgets_root: &Path,
    id: &str,
    exports_dir: &Path,
) -> Result<PathBuf, String> {
    if !is_valid_widget_id(id) {
        return Err("Ungültige Widget-ID".into());
    }
    let src_dir = widgets_root.join(id);
    if !src_dir.join("widget.toml").is_file() || !src_dir.join("index.html").is_file() {
        return Err("Widget-Dateien (widget.toml / index.html) fehlen".into());
    }
    fs::create_dir_all(exports_dir).map_err(|e| e.to_string())?;

    let tmp_stage = std::env::temp_dir().join(format!("deskforge-export-{}-{}", id, std::process::id()));
    let _ = fs::remove_dir_all(&tmp_stage);
    fs::create_dir_all(&tmp_stage).map_err(|e| e.to_string())?;

    for entry in fs::read_dir(&src_dir).map_err(|e| e.to_string())?.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if is_safe_widget_asset(fname) {
            let _ = fs::copy(&p, tmp_stage.join(fname));
        }
    }

    let tmp_zip = exports_dir.join(format!("{}.zip", id));
    let out_file = exports_dir.join(format!("{}.dfwidget", id));
    let _ = fs::remove_file(&tmp_zip);
    let _ = fs::remove_file(&out_file);

    let mut cmd = Command::new("powershell");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        &format!(
            "Compress-Archive -Path '{}' -DestinationPath '{}' -Force",
            tmp_stage.join("*").display().to_string().replace('\'', "''"),
            tmp_zip.display().to_string().replace('\'', "''"),
        ),
    ]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let status = cmd.status().map_err(|e| e.to_string())?;
    let _ = fs::remove_dir_all(&tmp_stage);
    if !status.success() || !tmp_zip.is_file() {
        return Err("Export-Archiv konnte nicht erstellt werden".into());
    }
    fs::rename(&tmp_zip, &out_file).map_err(|e| e.to_string())?;
    Ok(out_file)
}

/// Imports a `.dfwidget` (or `.zip`) package safely with strict manifest validation and
/// Default-Deny for shell permissions (`permissions.shell = []`).
pub fn import_widget_package(
    widgets_root: &Path,
    package_path: &Path,
) -> Result<WidgetManifest, String> {
    if !package_path.is_file() {
        return Err("Paketdatei nicht gefunden".into());
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let tmp_root = std::env::temp_dir().join(format!("deskforge-import-{}", stamp));
    let tmp_zip = tmp_root.join("pkg.zip");
    let tmp_ext = tmp_root.join("extracted");
    fs::create_dir_all(&tmp_ext).map_err(|e| e.to_string())?;
    fs::copy(package_path, &tmp_zip).map_err(|e| e.to_string())?;

    let mut cmd = Command::new("powershell");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        &format!(
            "Expand-Archive -Path '{}' -DestinationPath '{}' -Force",
            tmp_zip.display().to_string().replace('\'', "''"),
            tmp_ext.display().to_string().replace('\'', "''"),
        ),
    ]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let status = cmd.status().map_err(|e| e.to_string())?;
    if !status.success() {
        let _ = fs::remove_dir_all(&tmp_root);
        return Err("Paket konnte nicht entpackt werden".into());
    }

    // Locate widget root (either directly in extracted/ or one subfolder deep)
    let src_dir = if tmp_ext.join("widget.toml").is_file() {
        tmp_ext.clone()
    } else {
        fs::read_dir(&tmp_ext)
            .ok()
            .and_then(|mut rd| {
                rd.find_map(|e| {
                    let p = e.ok()?.path();
                    if p.is_dir() && p.join("widget.toml").is_file() {
                        Some(p)
                    } else {
                        None
                    }
                })
            })
            .ok_or_else(|| {
                let _ = fs::remove_dir_all(&tmp_root);
                "Keine gültige widget.toml im Paket gefunden".to_string()
            })?
    };

    if !src_dir.join("index.html").is_file() {
        let _ = fs::remove_dir_all(&tmp_root);
        return Err("Keine index.html im Paket gefunden".into());
    }

    let mut manifest = load_widget_manifest(&src_dir).map_err(|e| {
        let _ = fs::remove_dir_all(&tmp_root);
        e
    })?;
    // Security: always strip shell execution permissions on imported widgets (Default-Deny)
    manifest.permissions.shell.clear();
    manifest.enabled = true;

    let target_dir = widgets_root.join(&manifest.id);
    fs::create_dir_all(&target_dir).map_err(|e| {
        let _ = fs::remove_dir_all(&tmp_root);
        e.to_string()
    })?;

    for entry in fs::read_dir(&src_dir).map_err(|e| e.to_string())?.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if is_safe_widget_asset(fname) && fname.to_ascii_lowercase() != "widget.toml" {
            let _ = fs::copy(&p, target_dir.join(fname));
        }
    }
    save_widget_manifest(&target_dir, &manifest)?;
    let _ = fs::remove_dir_all(&tmp_root);
    Ok(manifest)
}

/// Opens a native Windows file picker for `.dfwidget` / `.zip` packages without spawning a console window.
#[cfg(windows)]
pub fn pick_dfwidget_file() -> Option<PathBuf> {
    let mut cmd = Command::new("powershell");
    cmd.args([
        "-NoProfile",
        "-STA",
        "-NonInteractive",
        "-Command",
        "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Title = 'DeskForge Widget importieren (.dfwidget)'; $d.Filter = 'DeskForge Widget (*.dfwidget;*.zip)|*.dfwidget;*.zip'; if ($d.ShowDialog() -eq 'OK') { Write-Output $d.FileName }",
    ]);
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(PathBuf::from(s))
    }
}

#[cfg(not(windows))]
pub fn pick_dfwidget_file() -> Option<PathBuf> {
    None
}

/// Checks GitHub Releases once (non-blocking caller) for a newer semantic version.
pub fn check_latest_github_release(current_version: &str) -> Option<(String, String)> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(4))
        .user_agent("DeskForge-UpdateCheck")
        .build()
        .ok()?;
    let resp = client
        .get("https://api.github.com/repos/Leon-Frenzl/deskforge/releases/latest")
        .send()
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: serde_json::Value = resp.json().ok()?;
    let tag = val["tag_name"].as_str()?.trim().to_string();
    let url = val["html_url"]
        .as_str()
        .unwrap_or("https://github.com/Leon-Frenzl/deskforge/releases/latest")
        .to_string();
    if is_newer_semver(&tag, current_version) {
        Some((tag, url))
    } else {
        None
    }
}

fn parse_semver(s: &str) -> (u32, u32, u32) {
    let clean = s.trim().trim_start_matches(['v', 'V']);
    let mut parts = clean.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

pub fn is_newer_semver(remote: &str, current: &str) -> bool {
    parse_semver(remote) > parse_semver(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugifies_and_validates_widget_names() {
        assert_eq!(slugify_widget_id("Mein Timer 2026!"), "mein-timer-2026");
        assert_eq!(slugify_widget_id("   "), "custom-widget");
        assert!(is_valid_widget_id(&slugify_widget_id("BTC / EUR Ticker")));
    }

    #[test]
    fn safe_asset_allowlist_blocks_executables_and_private_data() {
        assert!(is_safe_widget_asset("index.html"));
        assert!(is_safe_widget_asset("widget.toml"));
        assert!(is_safe_widget_asset("style.css"));
        assert!(!is_safe_widget_asset("data.json"));
        assert!(!is_safe_widget_asset("evil.exe"));
        assert!(!is_safe_widget_asset("run.ps1"));
        assert!(!is_safe_widget_asset("../escape.html"));
    }

    #[test]
    fn semver_comparison_handles_v_prefix() {
        assert!(is_newer_semver("v0.4.1", "0.4.0"));
        assert!(is_newer_semver("v1.0.0", "0.9.9"));
        assert!(!is_newer_semver("v0.4.0", "0.4.0"));
        assert!(!is_newer_semver("v0.3.2", "0.4.0"));
    }

    #[test]
    fn creates_unique_widgets_from_templates() {
        let tmp = std::env::temp_dir().join(format!("df-sdk-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let m1 = create_widget_from_template(&tmp, "My Note", "note", "sm", 1920, 1080).unwrap();
        assert_eq!(m1.id, "my-note");
        assert_eq!((m1.width, m1.height), (260, 120));
        assert!(tmp.join("my-note/index.html").is_file());
        assert!(tmp.join("my-note/widget.toml").is_file());

        let m2 = create_widget_from_template(&tmp, "My Note", "api", "lg", 1920, 1080).unwrap();
        assert_eq!(m2.id, "my-note-2");
        assert!(m2.permissions.http);
        assert!(m2.permissions.shell.is_empty());

        let _ = fs::remove_dir_all(&tmp);
    }
}
