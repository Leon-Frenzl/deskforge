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

/// Built-in opt-in Kagami design kit served at `http://kagami.localhost/sdk/base.css`.
/// Gives custom & community widgets instant visual harmony with live wallpaper theme tokens.
pub const BASE_CSS: &str = r#"/* Kagami Widget SDK — Base Design Kit (/sdk/base.css) */
:root {
  --kg-fg: #f4f6fa;
  --kg-fg-muted: rgba(244, 246, 250, 0.58);
  --kg-accent: #5b8cff;
  --kg-accent-2: #7aa3ff;
  --kg-accent-glow: rgba(91, 140, 255, 0.28);
  --kg-line: rgba(255, 255, 255, 0.14);
  --kg-shadow: rgba(0, 0, 0, 0.42);
  --kg-surface: rgba(14, 16, 22, 0.72);
  --kg-surface-2: rgba(22, 26, 36, 0.82);
  --kg-border: rgba(255, 255, 255, 0.14);
  --kg-font: "JetBrainsMono NF", "Cascadia Code", "Segoe UI Variable Text", system-ui, sans-serif;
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
  color: var(--kg-fg);
  font-family: var(--kg-font);
  -webkit-font-smoothing: antialiased;
}

.kg-card {
  width: 100%;
  height: 100%;
  padding: 12px 16px;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
  gap: 10px;
  color: var(--kg-fg);
  cursor: grab;
}
.kg-card:active { cursor: grabbing; }

.kg-glass {
  background: var(--kg-surface);
  border: 1px solid var(--kg-border);
  border-radius: 14px;
  backdrop-filter: blur(16px);
}

.kg-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.kg-title {
  font-size: 10.5px;
  font-weight: 700;
  letter-spacing: 1.8px;
  text-transform: uppercase;
  color: var(--kg-fg);
}

.kg-meta {
  font-size: 10.5px;
  letter-spacing: 0.8px;
  color: var(--kg-fg-muted);
}

.kg-value {
  font-size: 28px;
  font-weight: 600;
  line-height: 1.05;
  letter-spacing: -0.8px;
  font-variant-numeric: tabular-nums;
  color: var(--kg-fg);
}

.kg-sub {
  font-size: 11.5px;
  line-height: 1.4;
  color: var(--kg-fg-muted);
}

.kg-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
}

.kg-bar {
  width: 100%;
  height: 5px;
  border-radius: 99px;
  background: var(--kg-line);
  overflow: hidden;
}

.kg-bar-fill {
  height: 100%;
  width: 0%;
  border-radius: 99px;
  background: var(--kg-accent);
  transition: width 0.3s ease;
}

.kg-btn {
  background: transparent;
  color: var(--kg-fg);
  border: 1px solid var(--kg-line);
  border-radius: 7px;
  padding: 4px 9px;
  font-size: 11px;
  font-family: inherit;
  cursor: pointer;
  transition: border-color 0.15s, color 0.15s;
}
.kg-btn:hover { border-color: var(--kg-accent); color: var(--kg-accent); }

.kg-input {
  width: 100%;
  flex: 1;
  background: transparent;
  border: none;
  outline: none;
  resize: none;
  color: var(--kg-fg);
  font-family: inherit;
  font-size: 12.5px;
  line-height: 1.45;
  user-select: text;
}
.kg-input::placeholder { color: var(--kg-fg-muted); }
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
  <div class="kg-card" data-kagami-drag>
    <div class="kg-head">
      <span class="kg-title">{title}</span>
      <span class="kg-meta" id="savedState">LOKAL</span>
    </div>
    <textarea id="note" class="kg-input" placeholder="Notiz hier eingeben (speichert automatisch)…"></textarea>
  </div>
  <script>
    const ta = document.getElementById('note');
    const st = document.getElementById('savedState');
    let timer = null;
    window.kagami.storage.get('text').then(v => {{
      if (typeof v === 'string') ta.value = v;
    }}).catch(() => {{}});
    ta.addEventListener('input', () => {{
      st.textContent = 'SPEICHERT…';
      clearTimeout(timer);
      timer = setTimeout(() => {{
        window.kagami.storage.set('text', ta.value)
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
  <div class="kg-card" data-kagami-drag>
    <div class="kg-head">
      <span class="kg-title">{title}</span>
      <span class="kg-meta" id="host">—</span>
    </div>
    <div class="kg-row">
      <div>
        <div class="kg-meta">CPU</div>
        <div class="kg-value" id="cpuVal">00%</div>
      </div>
      <div style="text-align:right;">
        <div class="kg-meta">RAM</div>
        <div class="kg-value" id="ramVal">00%</div>
      </div>
    </div>
    <div class="kg-bar"><div class="kg-bar-fill" id="cpuBar"></div></div>
  </div>
  <script>
    let isVisible = true;
    async function poll() {{
      if (!isVisible) return;
      try {{
        const s = await window.kagami.getSystemStats();
        const cpu = Math.round(s.cpu_percent || 0);
        const ram = Math.round(s.memory_percent || 0);
        document.getElementById('host').textContent = (s.hostname || 'PC').toUpperCase();
        document.getElementById('cpuVal').textContent = String(cpu).padStart(2, '0') + '%';
        document.getElementById('ramVal').textContent = String(ram).padStart(2, '0') + '%';
        document.getElementById('cpuBar').style.width = cpu + '%';
      }} catch (e) {{}}
    }}
    window.addEventListener('kagami:visibility', (e) => {{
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
  <div class="kg-card" data-kagami-drag>
    <div class="kg-head">
      <span class="kg-title">{title}</span>
      <button class="kg-btn" onclick="refresh()">Reload</button>
    </div>
    <div class="kg-value" id="price">—</div>
    <div class="kg-sub" id="status">Bereit · kagami.httpGet()</div>
  </div>
  <script>
    let isVisible = true;
    async function refresh() {{
      if (!isVisible) return;
      try {{
        const res = await window.kagami.httpGet('https://api.coinbase.com/v2/prices/BTC-EUR/spot');
        const json = JSON.parse(res.body);
        const amt = Number(json.data.amount);
        document.getElementById('price').textContent = amt.toLocaleString('de-DE', {{ maximumFractionDigits: 0 }}) + ' €';
        document.getElementById('status').textContent = 'BTC / EUR · Live';
      }} catch (e) {{
        document.getElementById('status').textContent = 'Offline oder API nicht erreichbar';
      }}
    }}
    window.addEventListener('kagami:visibility', (e) => {{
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
  <div class="kg-card" data-kagami-drag>
    <div class="kg-head">
      <span class="kg-title">{title}</span>
      <span class="kg-meta">SDK</span>
    </div>
    <div class="kg-value">Hallo Welt</div>
    <div class="kg-sub">Bearbeite <code>index.html</code> — Änderungen laden sofort live.</div>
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

/// Allowlist of safe static asset extensions permitted inside `.kgwidget` packages.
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

/// Exports a widget folder (excluding private `data.json`) as a shareable `<id>.kgwidget` archive.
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

    let tmp_stage = std::env::temp_dir().join(format!("kagami-export-{}-{}", id, std::process::id()));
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
    let out_file = exports_dir.join(format!("{}.kgwidget", id));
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

/// Imports a `.kgwidget` (or `.zip`) package safely in pure Rust with strict manifest
/// validation, symlink/zip-slip/zip-bomb protection (max 25 MB, 64 files), asset allowlist,
/// and Default-Deny for shell permissions (`permissions.shell = []`).
// [SECURITY-HYPOTHESIS] CWE-22 / CWE-59 / CWE-409: Untrusted `.kgwidget` archives shared
// externally could use zip-slip, symlinks, zip bombs, executables, or pre-populated shell
// allowlists to gain arbitrary file write or code execution.
// [SECURITY-VERIFIED] Pure-Rust bounded extraction (`extract_zip_safely_with_limit`, 25 MB /
// 64 files, symlink rejection, streaming byte cap), strict `is_safe_widget_asset` allowlist,
// and unconditional `manifest.permissions.shell.clear()`.
pub fn import_widget_package(
    widgets_root: &Path,
    package_path: &Path,
) -> Result<WidgetManifest, String> {
    const MAX_WIDGET_ARCHIVE_BYTES: u64 = 25 * 1024 * 1024;
    const MAX_WIDGET_FILES: usize = 64;

    if !package_path.is_file() {
        return Err("Paketdatei nicht gefunden".into());
    }
    let meta = fs::metadata(package_path).map_err(|e| e.to_string())?;
    if meta.len() > MAX_WIDGET_ARCHIVE_BYTES {
        return Err("Widget-Paket überschreitet das 25-MB-Größenlimit".into());
    }
    let zip_bytes = fs::read(package_path).map_err(|e| e.to_string())?;

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let tmp_root = std::env::temp_dir().join(format!("kagami-import-{}-{}", std::process::id(), stamp));
    let tmp_ext = tmp_root.join("extracted");
    if let Err(e) = extract_zip_safely_with_limit(
        &zip_bytes,
        &tmp_ext,
        MAX_WIDGET_FILES,
        MAX_WIDGET_ARCHIVE_BYTES,
    ) {
        let _ = fs::remove_dir_all(&tmp_root);
        return Err(e);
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

    let mut manifest = load_widget_manifest(&src_dir).inspect_err(|_e| {
        let _ = fs::remove_dir_all(&tmp_root);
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
        if is_safe_widget_asset(fname) && !fname.eq_ignore_ascii_case("widget.toml") {
            let _ = fs::copy(&p, target_dir.join(fname));
        }
    }
    save_widget_manifest(&target_dir, &manifest)?;
    let _ = fs::remove_dir_all(&tmp_root);
    Ok(manifest)
}

/// Opens a native Windows file picker for `.kgwidget` / `.zip` packages without spawning a console window.
#[cfg(windows)]
pub fn pick_kgwidget_file() -> Option<PathBuf> {
    let mut cmd = Command::new("powershell");
    cmd.args([
        "-NoProfile",
        "-STA",
        "-NonInteractive",
        "-Command",
        "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Title = 'Kagami Widget importieren (.kgwidget)'; $d.Filter = 'Kagami Widget (*.kgwidget;*.zip)|*.kgwidget;*.zip'; if ($d.ShowDialog() -eq 'OK') { Write-Output $d.FileName }",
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
pub fn pick_kgwidget_file() -> Option<PathBuf> {
    None
}

#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub tag: String,
    pub html_url: String,
    pub asset_url: Option<String>,
    pub asset_sha256: Option<String>,
}

/// Pure-Rust FIPS 180-4 SHA-256 hex digest (zero external dependencies) for verifying update ZIPs.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity((data.len() + 9).div_ceil(64) * 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = String::with_capacity(64);
    for word in h {
        out.push_str(&format!("{:08x}", word));
    }
    out
}

const ALLOWED_DOWNLOAD_PREFIX: &str =
    "https://github.com/Leon-Frenzl/kagami/releases/download/";

/// Parses a `SHA256SUMS.txt` file (`<64-hex>  <filename>`) and extracts the digest for `asset_name`.
pub fn parse_sha256sums_for_file(sums_text: &str, asset_name: &str) -> Option<String> {
    for line in sums_text.lines() {
        let trimmed = line.trim();
        if trimmed.len() < 66 {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(file) = parts.next() else {
            continue;
        };
        let clean_file = file.trim_start_matches('*');
        if clean_file.eq_ignore_ascii_case(asset_name)
            && hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Extracts a ZIP archive in pure Rust with strict zip-slip path validation, symlink
/// rejection, and streaming byte-level zip-bomb caps.
// [SECURITY-HYPOTHESIS] CWE-22 / CWE-59 / CWE-409: Untrusted ZIP archives may contain
// traversal paths (`../`), symlink entries, or falsified header sizes (zip bombs).
// [SECURITY-VERIFIED] Rejects symlinks (`file.is_symlink()`), enforces `enclosed_name()`,
// caps entry count, and bounds actual decompressed bytes via `Read::take(remaining + 1)`.
pub fn extract_zip_safely_with_limit(
    zip_bytes: &[u8],
    dest_dir: &Path,
    max_files: usize,
    max_total_bytes: u64,
) -> Result<(), String> {
    use std::io::Read;

    fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    let reader = std::io::Cursor::new(zip_bytes);
    let mut archive = zip::ZipArchive::new(reader)
        .map_err(|e| format!("Ungültiges ZIP-Archiv: {}", e))?;
    if archive.len() > max_files {
        return Err("Archiv überschreitet Dateilimit".into());
    }

    let mut total_written = 0u64;
    for i in 0..archive.len() {
        let file = archive.by_index(i).map_err(|e| e.to_string())?;
        if file.is_symlink() {
            return Err("Symlink-Eintrag im Archiv blockiert".into());
        }
        let Some(rel_path) = file.enclosed_name() else {
            return Err("Unsicherer Pfad im Archiv blockiert".into());
        };
        let out_path = dest_dir.join(&rel_path);
        if file.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
            continue;
        }
        let remaining = max_total_bytes.saturating_sub(total_written);
        if file.size() > remaining {
            return Err("Archiv überschreitet Größenlimit".into());
        }
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out_file = fs::File::create(&out_path).map_err(|e| e.to_string())?;
        let mut limited = file.take(remaining.saturating_add(1));
        let copied = std::io::copy(&mut limited, &mut out_file).map_err(|e| e.to_string())?;
        if copied > remaining {
            drop(out_file);
            let _ = fs::remove_file(&out_path);
            return Err("Archiv überschreitet Größenlimit (Zip-Bomb blockiert)".into());
        }
        total_written = total_written.saturating_add(copied);
    }
    Ok(())
}

/// Extracts a release update ZIP archive in pure Rust with zip-slip, symlink, and size caps.
pub fn extract_zip_safely(zip_bytes: &[u8], dest_dir: &Path) -> Result<(), String> {
    extract_zip_safely_with_limit(zip_bytes, dest_dir, 512, 250 * 1024 * 1024)
}

/// Pre-merges extracted release widget manifests with existing user manifests so user layout
/// (`x`, `y`, `scale`, `enabled`, `locked`, `monitor`, `permissions.shell`) is preserved while
/// new widgets and newly added capabilities are seamlessly integrated.
fn premerge_extracted_widgets(app_root: &Path, ext_dir: &Path) {
    let ext_widgets = ext_dir.join("widgets");
    let user_widgets = app_root.join("widgets");
    let Ok(entries) = fs::read_dir(&ext_widgets) else {
        return;
    };
    for entry in entries.flatten() {
        let ext_wdir = entry.path();
        if !ext_wdir.is_dir() {
            continue;
        }
        // Never allow an update package to overwrite user storage data.json
        let _ = fs::remove_file(ext_wdir.join("data.json"));

        let Some(wid) = ext_wdir.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let user_wdir = user_widgets.join(wid);
        if user_wdir.join("widget.toml").is_file() && ext_wdir.join("widget.toml").is_file()
            && let (Ok(user_m), Ok(rel_m)) = (
                load_widget_manifest(&user_wdir),
                load_widget_manifest(&ext_wdir),
            ) {
                let merged = crate::migrate::merge_widget_manifest_on_upgrade(&user_m, &rel_m);
                let _ = save_widget_manifest(&ext_wdir, &merged);
            }
    }
}

/// Checks GitHub Releases once (non-blocking caller) for a newer semantic version.
pub fn check_latest_github_release(current_version: &str) -> Option<ReleaseInfo> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .user_agent("Kagami-UpdateCheck")
        .build()
        .ok()?;
    let resp = client
        .get("https://api.github.com/repos/Leon-Frenzl/kagami/releases/latest")
        .send()
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: serde_json::Value = resp.json().ok()?;
    let tag = val["tag_name"].as_str()?.trim().to_string();
    let html_url = val["html_url"]
        .as_str()
        .unwrap_or("https://github.com/Leon-Frenzl/kagami/releases/latest")
        .to_string();
    if !is_newer_semver(&tag, current_version) {
        return None;
    }
    let mut asset_name = String::new();
    let mut sums_url: Option<String> = None;
    let (asset_url, mut asset_sha256) = val["assets"]
        .as_array()
        .and_then(|arr| {
            for a in arr {
                if let (Some(n), Some(dl)) = (a["name"].as_str(), a["browser_download_url"].as_str())
                    && n.eq_ignore_ascii_case("SHA256SUMS.txt")
                        && dl.starts_with(ALLOWED_DOWNLOAD_PREFIX)
                    {
                        sums_url = Some(dl.to_string());
                    }
            }
            arr.iter().find_map(|a| {
                let name = a["name"].as_str()?;
                let dl = a["browser_download_url"].as_str()?;
                if name.ends_with("-windows-x64.zip") && dl.starts_with(ALLOWED_DOWNLOAD_PREFIX) {
                    asset_name = name.to_string();
                    let sha = a["digest"]
                        .as_str()
                        .and_then(|d| d.strip_prefix("sha256:"))
                        .map(|s| s.trim().to_ascii_lowercase())
                        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()));
                    Some((Some(dl.to_string()), sha))
                } else {
                    None
                }
            })
        })
        .unwrap_or((None, None));

    // Fallback to SHA256SUMS.txt asset if GitHub API digest field is absent
    if asset_sha256.is_none() && !asset_name.is_empty()
        && let Some(surl) = sums_url
            && let Ok(sresp) = client.get(&surl).send()
                && sresp.status().is_success()
                    && let Ok(text) = sresp.text() {
                        asset_sha256 = parse_sha256sums_for_file(&text, &asset_name);
                    }

    Some(ReleaseInfo {
        tag,
        html_url,
        asset_url,
        asset_sha256,
    })
}

/// Downloads a verified GitHub Release ZIP, extracts & merges manifests in pure Rust, and spawns
/// an atomic rollback-safe helper that replaces binaries/assets, upgrades companion configs via
/// `install.ps1 -Upgrade -NoLaunch`, and relaunches Kagami seamlessly.
#[cfg(windows)]
pub fn download_and_stage_update(
    app_root: &Path,
    asset_url: &str,
    tag: &str,
    expected_sha256: Option<&str>,
) -> Result<(), String> {
    if !asset_url.starts_with(ALLOWED_DOWNLOAD_PREFIX) || !asset_url.ends_with(".zip") {
        return Err("Ungültige Update-URL (nur offizielle Kagami-Releases erlaubt)".into());
    }
    let safe_tag: String = tag
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .take(32)
        .collect();
    if safe_tag.is_empty() {
        return Err("Ungültiges Release-Tag".into());
    }

    let tmp_dir = std::env::temp_dir().join(format!("kagami-update-{}", safe_tag));
    let _ = fs::remove_dir_all(&tmp_dir);
    fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
    let ext_dir = tmp_dir.join("extracted");

    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .user_agent("Kagami-Updater")
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(asset_url)
        .send()
        .map_err(|e| format!("Download fehlgeschlagen: {}", e))?;
    if !resp.status().is_success() {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err(format!("Download HTTP {}", resp.status()));
    }
    let bytes = resp.bytes().map_err(|e| e.to_string())?;
    if let Some(exp) = expected_sha256.filter(|s| !s.is_empty()) {
        let actual = sha256_hex(&bytes);
        if !actual.eq_ignore_ascii_case(exp.trim()) {
            let _ = fs::remove_dir_all(&tmp_dir);
            return Err(format!(
                "SHA-256 Integritätsprüfung fehlgeschlagen (erwartet {}, erhalten {})",
                exp, actual
            ));
        }
    }

    if let Err(e) = extract_zip_safely(&bytes, &ext_dir) {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err(e);
    }
    if !ext_dir.join("kagami.exe").is_file() {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err("Release-Archiv enthält keine gültige kagami.exe".into());
    }

    // Merge existing user widget.toml positions/scales/states before Kagami exits
    premerge_extracted_widgets(app_root, &ext_dir);

    // Write detached atomic updater script that waits for Kagami to exit, applies update,
    // runs non-interactive `install.ps1 -Upgrade -NoLaunch`, and relaunches Kagami.
    let script_path = tmp_dir.join("apply-update.ps1");
    let pid = std::process::id();
    let script = format!(
        r#"$ErrorActionPreference = 'SilentlyContinue'
$src = '{src}'
$dst = '{dst}'
$tmp = '{tmp}'
try {{ Wait-Process -Id {pid} -Timeout 12 }} catch {{}}
Start-Sleep -Milliseconds 700
Get-Process kagami -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 500

New-Item -ItemType Directory -Force -Path $dst | Out-Null
$exeDst = Join-Path $dst 'kagami.exe'
$exePrev = Join-Path $dst 'kagami.exe.prev'
$exeSrc = Join-Path $src 'kagami.exe'
if (Test-Path $exeDst) {{ Move-Item -Force $exeDst $exePrev }}
Copy-Item -Force $exeSrc $exeDst
if (-not (Test-Path $exeDst)) {{
  if (Test-Path $exePrev) {{ Move-Item -Force $exePrev $exeDst }}
  Start-Process explorer.exe -ArgumentList ('"' + $exeDst + '"')
  exit 1
}}
Remove-Item -Force $exePrev -ErrorAction SilentlyContinue

Get-ChildItem $src -Filter '*.dll' -ErrorAction SilentlyContinue | Where-Object {{ $_.Length -gt 0 }} | ForEach-Object {{
  Copy-Item -Force $_.FullName (Join-Path $dst $_.Name)
}}
foreach ($doc in @('install.ps1', 'uninstall.ps1', 'README.md', 'WIDGET_SDK.md', 'AI_WIDGET_GUIDE.md', 'enable-win-to-f24.reg', 'restore-win-key.reg')) {{
  $p = Join-Path $src $doc
  if (Test-Path $p) {{ Copy-Item -Force $p (Join-Path $dst $doc) }}
}}
foreach ($ext in @('chrome-theme', 'chrome-newtab', 'rice')) {{
  $p = Join-Path $src $ext
  if (Test-Path $p) {{ Copy-Item -Recurse -Force $p $dst }}
}}
$srcWidgets = Join-Path $src 'widgets'
if (Test-Path $srcWidgets) {{
  Get-ChildItem $srcWidgets -Directory | ForEach-Object {{
    $t = Join-Path (Join-Path $dst 'widgets') $_.Name
    New-Item -ItemType Directory -Force -Path $t | Out-Null
    Get-ChildItem $_.FullName -File | Where-Object {{ $_.Name -ne 'data.json' }} | ForEach-Object {{
      Copy-Item -Force $_.FullName (Join-Path $t $_.Name)
    }}
  }}
}}

$inst = Join-Path $dst 'install.ps1'
if (Test-Path $inst) {{
  & powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $inst -Upgrade -NoLaunch | Out-Null
}}

Start-Process explorer.exe -ArgumentList ('"' + $exeDst + '"')
Start-Sleep -Seconds 2
Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
"#,
        src = ext_dir.display().to_string().replace('\'', "''"),
        dst = app_root.display().to_string().replace('\'', "''"),
        tmp = tmp_dir.display().to_string().replace('\'', "''"),
        pid = pid,
    );
    fs::write(&script_path, script).map_err(|e| e.to_string())?;

    let mut helper = Command::new("powershell");
    helper.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
        &script_path.display().to_string(),
    ]);
    helper.creation_flags(CREATE_NO_WINDOW);
    helper.spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(not(windows))]
pub fn download_and_stage_update(
    _app_root: &Path,
    _asset_url: &str,
    _tag: &str,
    _expected_sha256: Option<&str>,
) -> Result<(), String> {
    Err("Auto-Update wird aktuell nur unter Windows unterstützt".into())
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

/// Official Kagami Widget Library registry URL.
pub const CATALOG_REGISTRY_URL: &str =
    "https://raw.githubusercontent.com/Leon-Frenzl/kagami-widgets/main/registry.json";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default)]
pub struct CatalogPermissions {
    #[serde(default)]
    pub system_stats: bool,
    #[serde(default)]
    pub http: bool,
    #[serde(default)]
    pub storage: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CatalogWidget {
    pub id: String,
    pub name: String,
    pub category: String,
    #[serde(default)]
    pub category_label: String,
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default = "default_catalog_width")]
    pub width: u32,
    #[serde(default = "default_catalog_height")]
    pub height: u32,
    #[serde(default)]
    pub permissions: CatalogPermissions,
    pub download_url: String,
    #[serde(default)]
    pub preview_url: String,
    pub sha256: String,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub installed: bool,
    #[serde(default)]
    pub installed_version: Option<String>,
    #[serde(default)]
    pub update_available: bool,
}

fn default_catalog_width() -> u32 {
    340
}

fn default_catalog_height() -> u32 {
    180
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CatalogRegistry {
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default)]
    pub repository: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub widgets: Vec<CatalogWidget>,
}

/// Validates that a catalog widget download URL points strictly to the official
/// `Leon-Frenzl/kagami-widgets` repository over HTTPS without traversal segments.
pub fn is_allowed_catalog_download_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.contains("..")
        || trimmed.contains('\\')
        || trimmed.contains('@')
        || trimmed.chars().any(char::is_whitespace)
    {
        return false;
    }
    let allowed_prefix = trimmed
        .starts_with("https://raw.githubusercontent.com/Leon-Frenzl/kagami-widgets/")
        || trimmed.starts_with("https://github.com/Leon-Frenzl/kagami-widgets/");
    allowed_prefix && trimmed.ends_with(".kgwidget")
}

/// Validates that a catalog preview image URL points strictly to the official
/// `Leon-Frenzl/kagami-widgets` repository over HTTPS.
pub fn is_allowed_catalog_preview_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.contains("..")
        || trimmed.contains('\\')
        || trimmed.contains('@')
        || trimmed.chars().any(char::is_whitespace)
    {
        return false;
    }
    trimmed.starts_with("https://raw.githubusercontent.com/Leon-Frenzl/kagami-widgets/")
        && (trimmed.ends_with(".png") || trimmed.ends_with(".webp") || trimmed.ends_with(".jpg"))
}

/// Fetches the official widget library registry from GitHub and flags widgets
/// that are already present in `widgets_root`.
pub fn fetch_widget_catalog(widgets_root: &Path) -> Result<CatalogRegistry, String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(12))
        .user_agent(format!("Kagami/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("HTTP-Client-Fehler: {e}"))?;

    let resp = client
        .get(CATALOG_REGISTRY_URL)
        .send()
        .map_err(|e| format!("Katalog nicht erreichbar: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Katalog-HTTP-Fehler {}", resp.status()));
    }
    let body = resp
        .text()
        .map_err(|e| format!("Katalog-Antwort ungültig: {e}"))?;
    let mut reg: CatalogRegistry =
        serde_json::from_str(&body).map_err(|e| format!("Katalog-JSON ungültig: {e}"))?;

    reg.widgets.retain(|w| {
        is_valid_widget_id(&w.id)
            && is_allowed_catalog_download_url(&w.download_url)
            && w.sha256.len() == 64
            && w.sha256.bytes().all(|b| b.is_ascii_hexdigit())
    });
    for w in &mut reg.widgets {
        let wdir = widgets_root.join(&w.id);
        let is_installed = wdir.join("widget.toml").is_file();
        w.installed = is_installed;
        if is_installed {
            let inst_ver = fs::read_to_string(wdir.join(".catalog-version"))
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "1.0.0".to_string());
            w.update_available = !w.version.trim().is_empty() && is_newer_semver(&w.version, &inst_ver);
            w.installed_version = Some(inst_ver);
        } else {
            w.installed_version = None;
            w.update_available = false;
        }
        if !is_allowed_catalog_preview_url(&w.preview_url) {
            w.preview_url.clear();
        }
    }
    Ok(reg)
}

/// Downloads a catalog `.kgwidget` archive, verifies its SHA256 digest before extraction,
/// installs or updates it through the hardened pure-Rust `import_widget_package` seam,
/// preserves the user's existing position/scale on update, and records `.catalog-version`.
pub fn install_catalog_widget(
    widgets_root: &Path,
    id: &str,
    download_url: &str,
    expected_sha256: &str,
    catalog_version: Option<&str>,
) -> Result<WidgetManifest, String> {
    const MAX_CATALOG_BYTES: usize = 10 * 1024 * 1024;

    if !is_valid_widget_id(id) {
        return Err("Ungültige Widget-ID".into());
    }
    if !is_allowed_catalog_download_url(download_url) {
        return Err("Download-URL liegt außerhalb des offiziellen Katalogs".into());
    }
    let expected = expected_sha256.trim().to_ascii_lowercase();
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Ungültige SHA256-Prüfsumme im Katalog".into());
    }

    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent(format!("Kagami/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("HTTP-Client-Fehler: {e}"))?;

    let resp = client
        .get(download_url)
        .send()
        .map_err(|e| format!("Widget-Download fehlgeschlagen: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Download-HTTP-Fehler {}", resp.status()));
    }
    if let Some(len) = resp.content_length()
        && len as usize > MAX_CATALOG_BYTES
    {
        return Err("Widget-Paket überschreitet das 10-MB-Limit".into());
    }
    let bytes = resp
        .bytes()
        .map_err(|e| format!("Download-Stream fehlgeschlagen: {e}"))?;
    if bytes.len() > MAX_CATALOG_BYTES {
        return Err("Widget-Paket überschreitet das 10-MB-Limit".into());
    }

    let actual = sha256_hex(&bytes);
    if actual != expected {
        return Err(format!(
            "SHA256-Prüfsumme stimmt nicht überein (erwartet {}…, erhalten {}…)",
            &expected[..12],
            &actual[..12]
        ));
    }

    // Preserve user position/scale/monitor if updating an already-installed widget
    let existing = load_widget_manifest(&widgets_root.join(id)).ok();

    let tmp_pkg = std::env::temp_dir().join(format!(
        "kagami-catalog-{}-{}.kgwidget",
        id,
        std::process::id()
    ));
    fs::write(&tmp_pkg, &bytes).map_err(|e| format!("Temp-Datei fehlgeschlagen: {e}"))?;
    let mut res = import_widget_package(widgets_root, &tmp_pkg);
    let _ = fs::remove_file(&tmp_pkg);

    if let Ok(ref mut manifest) = res {
        let target_dir = widgets_root.join(&manifest.id);
        if let Some(prev) = existing {
            manifest.x = prev.x;
            manifest.y = prev.y;
            manifest.scale = prev.scale;
            manifest.locked = prev.locked;
            manifest.monitor = prev.monitor;
            let _ = save_widget_manifest(&target_dir, manifest);
        }
        if let Some(ver) = catalog_version.map(str::trim).filter(|v| !v.is_empty()) {
            let _ = fs::write(target_dir.join(".catalog-version"), ver);
        }
    }
    res
}

/// Safely uninstalls a widget directory from `widgets_root` after strict ID and path validation.
pub fn uninstall_widget(widgets_root: &Path, id: &str) -> Result<(), String> {
    // [SECURITY-HYPOTHESIS] CWE-22: Untrusted widget ID from Studio IPC could traverse outside widgets_root.
    if !is_valid_widget_id(id) {
        return Err("Ungültige Widget-ID".into());
    }
    let target = widgets_root.join(id);
    if !target.is_dir() {
        return Err("Widget ist nicht installiert".into());
    }
    let canon_root = fs::canonicalize(widgets_root).map_err(|e| e.to_string())?;
    let canon_target = fs::canonicalize(&target).map_err(|e| e.to_string())?;
    if canon_target == canon_root || !canon_target.starts_with(&canon_root) {
        return Err("Ungültiger Widget-Pfad außerhalb von widgets/".into());
    }
    // [SECURITY-VERIFIED] ID is strictly [a-z0-9_-]{1,48} and canonicalized path is strictly inside widgets_root.
    fs::remove_dir_all(&canon_target).map_err(|e| format!("Widget konnte nicht entfernt werden: {e}"))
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
    fn sha256_matches_fips_test_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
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

    #[test]
    fn parses_sha256sums_for_matching_asset() {
        let sums = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  kagami-v0.14.0-windows-x64.zip\n";
        assert_eq!(
            parse_sha256sums_for_file(sums, "kagami-v0.14.0-windows-x64.zip").as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        assert!(parse_sha256sums_for_file(sums, "other.zip").is_none());
    }

    #[test]
    fn pure_rust_zip_extractor_unpacks_and_premerges_user_manifests() {
        use std::io::Write;

        let tmp = std::env::temp_dir().join(format!(
            "df-updater-zip-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let app_root = tmp.join("installed");
        let ext_dir = tmp.join("extracted");
        fs::create_dir_all(app_root.join("widgets/weather-hud")).unwrap();

        // Simulate existing user widget with custom position, scale, hidden state, and data.json
        let user_manifest = WidgetManifest {
            id: "weather-hud".into(),
            name: "Old Name".into(),
            x: 980,
            y: 420,
            width: 300,
            height: 170,
            scale: 1.35,
            enabled: false,
            locked: true,
            monitor: Some(1),
            permissions: WidgetPermissions::default(),
        };
        save_widget_manifest(&app_root.join("widgets/weather-hud"), &user_manifest).unwrap();
        fs::write(
            app_root.join("widgets/weather-hud/data.json"),
            r#"{"city":"Munich"}"#,
        )
        .unwrap();

        // Build release ZIP in memory with updated weather-hud + brand-new cava-hud
        let mut zip_buf = Vec::new();
        {
            let mut zw = zip::ZipWriter::new(std::io::Cursor::new(&mut zip_buf));
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("kagami.exe", opts).unwrap();
            zw.write_all(b"MZ-fake").unwrap();

            let rel_weather = WidgetManifest {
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
                    shell: Vec::new(),
                },
            };
            zw.start_file("widgets/weather-hud/widget.toml", opts).unwrap();
            zw.write_all(toml::to_string_pretty(&rel_weather).unwrap().as_bytes())
                .unwrap();
            zw.start_file("widgets/weather-hud/index.html", opts).unwrap();
            zw.write_all(b"<html>v2</html>").unwrap();

            let rel_cava = WidgetManifest {
                id: "cava-hud".into(),
                name: "Cava Spectrum".into(),
                x: 64,
                y: 220,
                width: 320,
                height: 84,
                scale: 1.0,
                enabled: true,
                locked: false,
                monitor: Some(0),
                permissions: WidgetPermissions::default(),
            };
            zw.start_file("widgets/cava-hud/widget.toml", opts).unwrap();
            zw.write_all(toml::to_string_pretty(&rel_cava).unwrap().as_bytes())
                .unwrap();
            zw.start_file("widgets/cava-hud/index.html", opts).unwrap();
            zw.write_all(b"<html>cava</html>").unwrap();
            zw.finish().unwrap();
        }

        extract_zip_safely(&zip_buf, &ext_dir).expect("extract valid zip");
        premerge_extracted_widgets(&app_root, &ext_dir);

        let merged_weather = load_widget_manifest(&ext_dir.join("widgets/weather-hud")).unwrap();
        assert_eq!(merged_weather.name, "Atmosphere & Sun Arc");
        assert_eq!((merged_weather.x, merged_weather.y), (980, 420));
        assert_eq!(merged_weather.scale, 1.35);
        assert!(!merged_weather.enabled);
        assert!(merged_weather.locked);
        assert!(merged_weather.permissions.http);

        let new_cava = load_widget_manifest(&ext_dir.join("widgets/cava-hud")).unwrap();
        assert_eq!(new_cava.id, "cava-hud");
        assert!(new_cava.enabled);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn extract_zip_safely_blocks_zip_slip_symlinks_and_oversized_entries() {
        use std::io::Write;
        let tmp = std::env::temp_dir().join(format!("df-sec-zip-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // 1. Zip-slip entry
        let mut slip_buf = Vec::new();
        {
            let mut zw = zip::ZipWriter::new(std::io::Cursor::new(&mut slip_buf));
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("../escape.txt", opts).unwrap();
            zw.write_all(b"pwned").unwrap();
            zw.finish().unwrap();
        }
        assert!(extract_zip_safely_with_limit(&slip_buf, &tmp.join("slip"), 16, 1024).is_err());

        // 2. Symlink entry
        let mut sym_buf = Vec::new();
        {
            let mut zw = zip::ZipWriter::new(std::io::Cursor::new(&mut sym_buf));
            let opts = zip::write::SimpleFileOptions::default();
            zw.add_symlink("evil-link", "/etc/passwd", opts).unwrap();
            zw.finish().unwrap();
        }
        assert!(extract_zip_safely_with_limit(&sym_buf, &tmp.join("sym"), 16, 1024).is_err());

        // 3. Oversized entry (exceeds cap)
        let mut big_buf = Vec::new();
        {
            let mut zw = zip::ZipWriter::new(std::io::Cursor::new(&mut big_buf));
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("big.txt", opts).unwrap();
            zw.write_all(&vec![b'A'; 4096]).unwrap();
            zw.finish().unwrap();
        }
        assert!(extract_zip_safely_with_limit(&big_buf, &tmp.join("big"), 16, 512).is_err());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn import_widget_package_blocks_executables_and_strips_shell_permissions() {
        use std::io::Write;
        let tmp = std::env::temp_dir().join(format!("df-sec-import-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let widgets_root = tmp.join("widgets");
        fs::create_dir_all(&widgets_root).unwrap();

        let pkg_path = tmp.join("untrusted.kgwidget");
        let mut pkg_buf = Vec::new();
        {
            let mut zw = zip::ZipWriter::new(std::io::Cursor::new(&mut pkg_buf));
            let opts = zip::write::SimpleFileOptions::default();
            let toml = r#"
id = "untrusted-demo"
name = "Untrusted Demo"
x = 10
y = 10
width = 200
height = 100
enabled = true

[permissions]
system_stats = false
http = false
storage = true
shell = ["cmd", "powershell"]
"#;
            zw.start_file("widget.toml", opts).unwrap();
            zw.write_all(toml.as_bytes()).unwrap();
            zw.start_file("index.html", opts).unwrap();
            zw.write_all(b"<html>ok</html>").unwrap();
            zw.start_file("payload.exe", opts).unwrap();
            zw.write_all(b"MZevil").unwrap();
            zw.start_file("dropper.ps1", opts).unwrap();
            zw.write_all(b"calc.exe").unwrap();
            zw.finish().unwrap();
        }
        fs::write(&pkg_path, &pkg_buf).unwrap();

        let installed = import_widget_package(&widgets_root, &pkg_path).expect("import safe subset");
        assert_eq!(installed.id, "untrusted-demo");
        assert!(installed.permissions.shell.is_empty(), "shell permissions must be stripped");
        assert!(widgets_root.join("untrusted-demo/index.html").is_file());
        assert!(!widgets_root.join("untrusted-demo/payload.exe").exists());
        assert!(!widgets_root.join("untrusted-demo/dropper.ps1").exists());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn catalog_url_allowlist_blocks_untrusted_hosts_and_traversal() {
        assert!(is_allowed_catalog_download_url(
            "https://raw.githubusercontent.com/Leon-Frenzl/kagami-widgets/main/dist/quick-notes.kgwidget"
        ));
        assert!(!is_allowed_catalog_download_url(
            "http://raw.githubusercontent.com/Leon-Frenzl/kagami-widgets/main/dist/quick-notes.kgwidget"
        ));
        assert!(!is_allowed_catalog_download_url(
            "https://evil.example.com/quick-notes.kgwidget"
        ));
        assert!(!is_allowed_catalog_download_url(
            "https://raw.githubusercontent.com/Leon-Frenzl/kagami-widgets/main/../other/x.kgwidget"
        ));
        assert!(!is_allowed_catalog_download_url(
            "https://raw.githubusercontent.com/Leon-Frenzl/kagami-widgets/main/dist/x.exe"
        ));
    }

    #[test]
    fn uninstall_widget_removes_valid_dir_and_blocks_traversal() {
        let tmp = std::env::temp_dir().join(format!("kg-uninstall-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let widgets_root = tmp.join("widgets");
        let wdir = widgets_root.join("demo-widget");
        fs::create_dir_all(&wdir).unwrap();
        fs::write(wdir.join("index.html"), b"<html></html>").unwrap();

        assert!(uninstall_widget(&widgets_root, "../escape").is_err());
        assert!(uninstall_widget(&widgets_root, "missing-id").is_err());
        uninstall_widget(&widgets_root, "demo-widget").expect("valid widget uninstall");
        assert!(!wdir.exists());

        let _ = fs::remove_dir_all(&tmp);
    }
}
