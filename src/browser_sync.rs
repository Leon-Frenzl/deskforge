use crate::theme::{ThemePalette, is_light_palette};
use serde::Serialize;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

pub const NEWTAB_PORT: u16 = 47321;

#[derive(Debug, Clone, Serialize)]
pub struct BrowserInfo {
    pub id: String,
    pub name: String,
    pub family: String,
    pub installed: bool,
    pub synced: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BrowserSyncReport {
    pub live_url: String,
    pub server_running: bool,
    pub browsers: Vec<BrowserInfo>,
}

#[derive(Debug, Clone, Serialize)]
struct LiveThemeState {
    id: String,
    name: String,
    fg: String,
    fg_muted: String,
    accent: String,
    accent_2: String,
    accent_glow: String,
    line: String,
    shadow: String,
    surface: String,
    bg_hex: String,
    accent_rgb: [u8; 3],
    is_light: bool,
    font_family: String,
    has_wallpaper: bool,
    version: u64,
}

static LIVE_STATE: OnceLock<Arc<Mutex<Option<LiveThemeState>>>> = OnceLock::new();
static LIVE_VERSION: AtomicU64 = AtomicU64::new(1);
static SERVER_STARTED: OnceLock<bool> = OnceLock::new();

fn live_state_store() -> &'static Arc<Mutex<Option<LiveThemeState>>> {
    LIVE_STATE.get_or_init(|| Arc::new(Mutex::new(None)))
}

fn parse_hex(hex: &str) -> (u8, u8, u8) {
    let s = hex.trim().trim_start_matches('#');
    if s.len() >= 6 {
        let r = u8::from_str_radix(&s[0..2], 16).unwrap_or(136);
        let g = u8::from_str_radix(&s[2..4], 16).unwrap_or(192);
        let b = u8::from_str_radix(&s[4..6], 16).unwrap_or(208);
        return (r, g, b);
    }
    (136, 192, 208)
}

fn parse_surface(surface: &str) -> (u8, u8, u8) {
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
        (16, 18, 22)
    }
}

/// Computes the adaptive browser chrome frame color (`#RRGGBB`) for light or dark wallpapers.
pub fn browser_frame_hex(theme: &ThemePalette) -> String {
    if is_light_palette(theme) {
        "#F4F6FA".to_string()
    } else {
        let (sr, sg, sb) = parse_surface(&theme.surface);
        format!(
            "#{:02X}{:02X}{:02X}",
            sr.saturating_sub(2).min(28),
            sg.saturating_sub(2).min(28),
            sb.saturating_sub(2).min(34)
        )
    }
}

/// Generates the live CSS file imported by Firefox / Zen / Floorp / LibreWolf
/// (`userChrome.css` + `userContent.css`).
pub fn build_gecko_css(theme: &ThemePalette, font_family: &str) -> String {
    let light = is_light_palette(theme);
    let bg = browser_frame_hex(theme);
    let toolbar = if light {
        "#FFFFFF".to_string()
    } else {
        let (sr, sg, sb) = parse_surface(&theme.surface);
        format!(
            "#{:02X}{:02X}{:02X}",
            sr.saturating_add(8).min(38),
            sg.saturating_add(8).min(38),
            sb.saturating_add(10).min(44)
        )
    };
    let fg = if light { "#14161A" } else { &theme.fg };
    let border = if light {
        "rgba(20, 22, 26, 0.12)"
    } else {
        "rgba(255, 255, 255, 0.10)"
    };
    let font_decl = if font_family.trim().is_empty()
        || font_family.eq_ignore_ascii_case("system")
        || font_family.eq_ignore_ascii_case("default")
    {
        String::new()
    } else {
        format!("  --df-font: \"{}\", system-ui, sans-serif;\n", font_family.replace('"', ""))
    };

    format!(
        r#"/* Auto-generated live by DeskForge — do not edit manually */
:root {{
  --df-bg: {bg};
  --df-toolbar: {toolbar};
  --df-fg: {fg};
  --df-accent: {accent};
  --df-border: {border};
{font_decl}  --toolbar-bgcolor: var(--df-toolbar) !important;
  --toolbar-color: var(--df-fg) !important;
  --lwt-accent-color: var(--df-bg) !important;
  --lwt-text-color: var(--df-fg) !important;
  --tab-selected-bgcolor: var(--df-toolbar) !important;
  --toolbar-field-background-color: var(--df-bg) !important;
  --toolbar-field-color: var(--df-fg) !important;
  --toolbar-field-focus-border-color: var(--df-accent) !important;
  --chrome-content-separator-color: var(--df-border) !important;
  --newtab-background-color: var(--df-bg) !important;
  --newtab-text-primary-color: var(--df-fg) !important;
}}

#navigator-toolbox,
#TabsToolbar,
#titlebar {{
  background-color: var(--df-bg) !important;
  color: var(--df-fg) !important;
}}

#nav-bar,
#PersonalToolbar {{
  background-color: var(--df-toolbar) !important;
  color: var(--df-fg) !important;
  border-color: var(--df-border) !important;
}}

.tab-background[selected="true"] {{
  background-color: var(--df-toolbar) !important;
  outline: 1px solid var(--df-border) !important;
}}

#urlbar-background {{
  background-color: var(--df-bg) !important;
  border-color: var(--df-border) !important;
}}

#urlbar[focused="true"] > #urlbar-background {{
  border-color: var(--df-accent) !important;
}}
"#,
        accent = theme.accent
    )
}

/// Ensures `target_css` contains `@import "deskforge-theme.css";` at the top without
/// clobbering existing user rules.
pub fn ensure_gecko_import(existing: &str) -> String {
    const IMPORT_LINE: &str = "@import \"deskforge-theme.css\";";
    if existing.contains("deskforge-theme.css") {
        return existing.to_string();
    }
    if existing.trim().is_empty() {
        format!("{}\n", IMPORT_LINE)
    } else {
        format!("{}\n\n{}", IMPORT_LINE, existing)
    }
}

/// Ensures `user.js` enables `toolkit.legacyUserProfileCustomizations.stylesheets`.
pub fn ensure_gecko_user_js(existing: &str) -> String {
    const PREF_KEY: &str = "toolkit.legacyUserProfileCustomizations.stylesheets";
    const PREF_LINE: &str =
        "user_pref(\"toolkit.legacyUserProfileCustomizations.stylesheets\", true);";
    if existing.contains(PREF_KEY) {
        return existing.to_string();
    }
    if existing.trim().is_empty() {
        format!("// Enabled by DeskForge for live browser theme sync\n{}\n", PREF_LINE)
    } else {
        format!(
            "{}\n\n// Enabled by DeskForge for live browser theme sync\n{}\n",
            existing.trim_end(),
            PREF_LINE
        )
    }
}

#[cfg(windows)]
fn set_hkcu_policy_string(subkey: &str, value_name: &str, data: &str) -> bool {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, REG_SZ, RegCloseKey, RegCreateKeyW, RegSetValueExW,
    };
    use windows::core::PCWSTR;

    let key_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let name_w: Vec<u16> = value_name.encode_utf16().chain(std::iter::once(0)).collect();
    let data_w: Vec<u16> = data.encode_utf16().chain(std::iter::once(0)).collect();
    let data_bytes = unsafe {
        core::slice::from_raw_parts(data_w.as_ptr() as *const u8, data_w.len() * 2)
    };

    unsafe {
        let mut hkey = HKEY::default();
        let rc = RegCreateKeyW(HKEY_CURRENT_USER, PCWSTR(key_w.as_ptr()), &mut hkey);
        if rc.is_err() {
            return false;
        }
        let ok = RegSetValueExW(
            hkey,
            PCWSTR(name_w.as_ptr()),
            0,
            REG_SZ,
            Some(data_bytes),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        ok
    }
}

#[cfg(not(windows))]
fn set_hkcu_policy_string(_subkey: &str, _value_name: &str, _data: &str) -> bool {
    false
}

/// Removes DeskForge's `BrowserThemeColor` policy from Chrome, Edge, and Brave under `HKCU`.
#[cfg(windows)]
pub fn clear_chromium_policies() {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, RegCloseKey, RegDeleteValueW, RegOpenKeyExW,
    };
    use windows::core::PCWSTR;

    let val_w: Vec<u16> = "BrowserThemeColor"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    for subkey in [
        r"Software\Policies\Google\Chrome",
        r"Software\Policies\Microsoft\Edge",
        r"Software\Policies\BraveSoftware\Brave",
    ] {
        let key_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(key_w.as_ptr()),
                0,
                KEY_SET_VALUE,
                &mut hkey,
            )
            .is_ok()
            {
                let _ = RegDeleteValueW(hkey, PCWSTR(val_w.as_ptr()));
                let _ = RegCloseKey(hkey);
            }
        }
    }
}

#[cfg(not(windows))]
pub fn clear_chromium_policies() {}

fn find_gecko_profiles() -> Vec<(String, PathBuf)> {
    let Ok(appdata) = std::env::var("APPDATA") else {
        return Vec::new();
    };
    let base = PathBuf::from(appdata);
    let roots = [
        ("Firefox", base.join("Mozilla").join("Firefox").join("Profiles")),
        ("Zen", base.join("zen").join("Profiles")),
        ("Floorp", base.join("Floorp").join("Profiles")),
        ("LibreWolf", base.join("LibreWolf").join("Profiles")),
    ];
    let mut found = Vec::new();
    for (name, dir) in roots {
        if let Ok(rd) = fs::read_dir(&dir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    found.push((name.to_string(), p));
                }
            }
        }
    }
    found
}

fn sync_gecko_profiles(theme: &ThemePalette, font_family: &str) -> usize {
    let css = build_gecko_css(theme, font_family);
    let mut synced = 0usize;
    for (_browser, prof_dir) in find_gecko_profiles() {
        let chrome_dir = prof_dir.join("chrome");
        if fs::create_dir_all(&chrome_dir).is_err() {
            continue;
        }
        let theme_css_path = chrome_dir.join("deskforge-theme.css");
        if fs::write(&theme_css_path, &css).is_err() {
            continue;
        }
        for file_name in ["userChrome.css", "userContent.css"] {
            let p = chrome_dir.join(file_name);
            let existing = fs::read_to_string(&p).unwrap_or_default();
            let updated = ensure_gecko_import(&existing);
            if updated != existing || !p.exists() {
                let _ = fs::write(&p, updated);
            }
        }
        let user_js_path = prof_dir.join("user.js");
        let existing_js = fs::read_to_string(&user_js_path).unwrap_or_default();
        let updated_js = ensure_gecko_user_js(&existing_js);
        if updated_js != existing_js || !user_js_path.exists() {
            let _ = fs::write(&user_js_path, updated_js);
        }
        synced += 1;
    }
    synced
}

/// Syncs DeskForge's active theme & font to all detected browsers:
/// - Updates the in-memory live state served at `http://127.0.0.1:47321/theme.json`
/// - Sets `BrowserThemeColor` in `HKCU\Software\Policies` for installed Chrome / Edge / Brave
/// - Writes `deskforge-theme.css` (+ imports) into installed Firefox / Zen / Floorp / LibreWolf profiles
pub fn sync_all_browsers(app_root: &Path, theme: &ThemePalette, font_family: &str) -> BrowserSyncReport {
    let (ar, ag, ab) = parse_hex(&theme.accent);
    let light = is_light_palette(theme);
    let frame_hex = browser_frame_hex(theme);
    let has_wallpaper = app_root.join("chrome-newtab").join("wallpaper.jpg").is_file();
    let version = LIVE_VERSION.fetch_add(1, Ordering::Relaxed) + 1;

    let state = LiveThemeState {
        id: theme.id.clone(),
        name: theme.name.clone(),
        fg: theme.fg.clone(),
        fg_muted: theme.fg_muted.clone(),
        accent: theme.accent.clone(),
        accent_2: theme.accent_2.clone(),
        accent_glow: theme.accent_glow.clone(),
        line: theme.line.clone(),
        shadow: theme.shadow.clone(),
        surface: theme.surface.clone(),
        bg_hex: frame_hex.clone(),
        accent_rgb: [ar, ag, ab],
        is_light: light,
        font_family: font_family.to_string(),
        has_wallpaper,
        version,
    };
    if let Ok(mut guard) = live_state_store().lock() {
        *guard = Some(state);
    }

    let local_app = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let roaming_app = std::env::var("APPDATA").unwrap_or_default();
    let mut browsers = Vec::new();

    // Chromium browsers with native HKCU Policy BrowserThemeColor support
    let chromium_targets = [
        (
            "chrome",
            "Google Chrome",
            PathBuf::from(&local_app).join("Google").join("Chrome"),
            Some(r"Software\Policies\Google\Chrome"),
        ),
        (
            "edge",
            "Microsoft Edge",
            PathBuf::from(&local_app).join("Microsoft").join("Edge"),
            Some(r"Software\Policies\Microsoft\Edge"),
        ),
        (
            "brave",
            "Brave",
            PathBuf::from(&local_app).join("BraveSoftware").join("Brave-Browser"),
            Some(r"Software\Policies\BraveSoftware\Brave"),
        ),
        (
            "vivaldi",
            "Vivaldi",
            PathBuf::from(&local_app).join("Vivaldi"),
            None,
        ),
        (
            "opera",
            "Opera",
            PathBuf::from(&roaming_app).join("Opera Software"),
            None,
        ),
    ];

    for (id, name, dir, policy_key) in chromium_targets {
        let installed = !local_app.is_empty() && dir.is_dir();
        if !installed {
            continue;
        }
        let synced = if let Some(pk) = policy_key {
            set_hkcu_policy_string(pk, "BrowserThemeColor", &frame_hex)
        } else {
            false
        };
        let detail = if synced {
            format!("Theme-Policy ({}) + New-Tab aktiv", frame_hex)
        } else {
            "chrome-theme / Live-Startseite verfügbar".to_string()
        };
        browsers.push(BrowserInfo {
            id: id.into(),
            name: name.into(),
            family: "chromium".into(),
            installed: true,
            synced,
            detail,
        });
    }

    // Gecko browsers (Firefox, Zen, Floorp, LibreWolf)
    let gecko_profiles = find_gecko_profiles();
    if !gecko_profiles.is_empty() {
        let count = sync_gecko_profiles(theme, font_family);
        let mut names: Vec<String> = gecko_profiles.iter().map(|(n, _)| n.clone()).collect();
        names.sort();
        names.dedup();
        browsers.push(BrowserInfo {
            id: "gecko".into(),
            name: names.join(" / "),
            family: "gecko".into(),
            installed: true,
            synced: count > 0,
            detail: format!("userChrome.css in {} Profil(en) gesynct", count),
        });
    }

    BrowserSyncReport {
        live_url: format!("http://127.0.0.1:{}/newtab", NEWTAB_PORT),
        server_running: *SERVER_STARTED.get().unwrap_or(&false),
        browsers,
    }
}

/// Returns current status without writing policies or CSS again.
pub fn status_report() -> BrowserSyncReport {
    let local_app = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let roaming_app = std::env::var("APPDATA").unwrap_or_default();
    let mut browsers = Vec::new();

    for (id, name, dir, has_policy) in [
        ("chrome", "Google Chrome", PathBuf::from(&local_app).join("Google").join("Chrome"), true),
        ("edge", "Microsoft Edge", PathBuf::from(&local_app).join("Microsoft").join("Edge"), true),
        ("brave", "Brave", PathBuf::from(&local_app).join("BraveSoftware").join("Brave-Browser"), true),
        ("vivaldi", "Vivaldi", PathBuf::from(&local_app).join("Vivaldi"), false),
        ("opera", "Opera", PathBuf::from(&roaming_app).join("Opera Software"), false),
    ] {
        if !local_app.is_empty() && dir.is_dir() {
            browsers.push(BrowserInfo {
                id: id.into(),
                name: name.into(),
                family: "chromium".into(),
                installed: true,
                synced: has_policy,
                detail: if has_policy {
                    "Auto-Sync aktiv (BrowserThemeColor + Live-NewTab)".into()
                } else {
                    "Live-Startseite & chrome-theme verfügbar".into()
                },
            });
        }
    }

    let gecko = find_gecko_profiles();
    if !gecko.is_empty() {
        let mut names: Vec<String> = gecko.iter().map(|(n, _)| n.clone()).collect();
        names.sort();
        names.dedup();
        browsers.push(BrowserInfo {
            id: "gecko".into(),
            name: names.join(" / "),
            family: "gecko".into(),
            installed: true,
            synced: true,
            detail: format!("userChrome.css Sync ({} Profil(e))", gecko.len()),
        });
    }

    BrowserSyncReport {
        live_url: format!("http://127.0.0.1:{}/newtab", NEWTAB_PORT),
        server_running: *SERVER_STARTED.get().unwrap_or(&false),
        browsers,
    }
}

fn route_request_path(raw_req: &str) -> &str {
    let first_line = raw_req.lines().next().unwrap_or("");
    let path = first_line.split_whitespace().nth(1).unwrap_or("/");
    path.split('?').next().unwrap_or("/")
}

fn extract_header<'a>(raw_req: &'a str, name: &str) -> Option<&'a str> {
    for line in raw_req.lines().skip(1) {
        let trimmed = line.trim_end_matches('\r');
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':')
            && k.trim().eq_ignore_ascii_case(name) {
                return Some(v.trim());
            }
    }
    None
}

fn is_allowed_host(host: &str) -> bool {
    let h = host.trim().to_ascii_lowercase();
    h == format!("127.0.0.1:{}", NEWTAB_PORT)
        || h == format!("localhost:{}", NEWTAB_PORT)
        || h == format!("[::1]:{}", NEWTAB_PORT)
}

fn allowed_cors_origin(raw_req: &str) -> Option<&str> {
    let origin = extract_header(raw_req, "origin")?;
    let lower = origin.to_ascii_lowercase();
    if lower == format!("http://127.0.0.1:{}", NEWTAB_PORT)
        || lower == format!("http://localhost:{}", NEWTAB_PORT)
        || lower.starts_with("chrome-extension://")
        || lower.starts_with("moz-extension://")
    {
        Some(origin)
    } else {
        None
    }
}

// [SECURITY-HYPOTHESIS] CWE-350 (DNS Rebinding) / CWE-22 (Path Traversal):
// Any website open in the user's browser could target 127.0.0.1:47321 via DNS rebinding
// or cross-origin requests to exfiltrate the user's wallpaper or theme metadata.
// [SECURITY-VERIFIED] Enforces GET/HEAD-only methods, strict Host header allowlist
// (`127.0.0.1:47321` / `localhost:47321` / `[::1]:47321`), no wildcard CORS, and fixed route matching.
fn validate_loopback_request(raw_req: &str) -> Result<&str, (&'static str, &'static str)> {
    let first_line = raw_req.lines().next().unwrap_or("");
    let method = first_line.split_whitespace().next().unwrap_or("");
    if method != "GET" && method != "HEAD" {
        return Err(("405 Method Not Allowed", "Only GET and HEAD are allowed"));
    }
    match extract_header(raw_req, "host") {
        Some(host) if is_allowed_host(host) => {}
        _ => return Err(("403 Forbidden", "Forbidden Host header")),
    }
    let path = route_request_path(raw_req);
    if path.contains("..") || path.contains('\\') {
        return Err(("404 Not Found", "Invalid path"));
    }
    Ok(path)
}

fn write_http_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
    cors_origin: Option<&str>,
) {
    let cors_hdr = match cors_origin {
        Some(o) if !o.contains(['\r', '\n']) => format!("Access-Control-Allow-Origin: {o}\r\nVary: Origin\r\n"),
        _ => String::new(),
    };
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\n{cors_hdr}Connection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn write_problem_response(stream: &mut TcpStream, status: &str, status_code: u16, detail: &str) {
    let body = serde_json::json!({
        "type": "about:blank",
        "title": status,
        "status": status_code,
        "detail": detail,
    })
    .to_string();
    write_http_response(
        stream,
        status,
        "application/problem+json; charset=utf-8",
        body.as_bytes(),
        None,
    );
}

fn handle_client(mut stream: TcpStream, app_root: &Path) {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(1500)));
    let mut buf = [0u8; 2048];
    let n = match stream.read(&mut buf) {
        Ok(n) if n > 0 => n,
        _ => return,
    };
    let req_str = String::from_utf8_lossy(&buf[..n]);
    let path = match validate_loopback_request(&req_str) {
        Ok(p) => p,
        Err((status, detail)) => {
            let code = status
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<u16>().ok())
                .unwrap_or(403);
            write_problem_response(&mut stream, status, code, detail);
            return;
        }
    };
    let cors = allowed_cors_origin(&req_str);
    let ntp_dir = app_root.join("chrome-newtab");

    match path {
        "/" | "/newtab" | "/index.html" => {
            if let Ok(bytes) = fs::read(ntp_dir.join("newtab.html")) {
                write_http_response(&mut stream, "200 OK", "text/html; charset=utf-8", &bytes, cors);
            } else {
                write_problem_response(&mut stream, "404 Not Found", 404, "newtab.html not found");
            }
        }
        "/newtab.css" => {
            if let Ok(bytes) = fs::read(ntp_dir.join("newtab.css")) {
                write_http_response(&mut stream, "200 OK", "text/css; charset=utf-8", &bytes, cors);
            } else {
                write_problem_response(&mut stream, "404 Not Found", 404, "Not found");
            }
        }
        "/newtab.js" => {
            if let Ok(bytes) = fs::read(ntp_dir.join("newtab.js")) {
                write_http_response(
                    &mut stream,
                    "200 OK",
                    "application/javascript; charset=utf-8",
                    &bytes,
                    cors,
                );
            } else {
                write_problem_response(&mut stream, "404 Not Found", 404, "Not found");
            }
        }
        "/theme.js" => {
            if let Ok(bytes) = fs::read(ntp_dir.join("theme.js")) {
                write_http_response(
                    &mut stream,
                    "200 OK",
                    "application/javascript; charset=utf-8",
                    &bytes,
                    cors,
                );
            } else {
                write_http_response(
                    &mut stream,
                    "200 OK",
                    "application/javascript; charset=utf-8",
                    b"window.DESKFORGE_LIVE_THEME = null;",
                    cors,
                );
            }
        }
        "/theme.json" => {
            let json_bytes = live_state_store()
                .lock()
                .ok()
                .and_then(|g| g.as_ref().and_then(|s| serde_json::to_vec(s).ok()))
                .unwrap_or_else(|| b"{}".to_vec());
            write_http_response(
                &mut stream,
                "200 OK",
                "application/json; charset=utf-8",
                &json_bytes,
                cors,
            );
        }
        "/wallpaper.jpg" => {
            if let Ok(bytes) = fs::read(ntp_dir.join("wallpaper.jpg")) {
                write_http_response(&mut stream, "200 OK", "image/jpeg", &bytes, cors);
            } else {
                write_problem_response(&mut stream, "404 Not Found", 404, "No wallpaper");
            }
        }
        _ => {
            write_problem_response(&mut stream, "404 Not Found", 404, "Route not found");
        }
    }
}

/// Starts the loopback-only (`127.0.0.1:47321`) DeskForge Live New-Tab & Theme server.
/// Works in every browser without requiring an extension or internet access.
pub fn start_local_newtab_server(app_root: PathBuf) {
    let addr = format!("127.0.0.1:{}", NEWTAB_PORT);
    let Ok(listener) = TcpListener::bind(&addr) else {
        let _ = SERVER_STARTED.set(false);
        return;
    };
    let _ = SERVER_STARTED.set(true);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            handle_client(stream, &app_root);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{extract_theme_from_image, resolve_theme};

    #[test]
    fn browser_frame_hex_adapts_light_and_dark() {
        let white_img = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            64,
            36,
            image::Rgba([250, 250, 250, 255]),
        ));
        let light = extract_theme_from_image(&white_img);
        assert_eq!(browser_frame_hex(&light), "#F4F6FA");

        let nord = resolve_theme("nord");
        let dark_hex = browser_frame_hex(&nord);
        assert!(dark_hex.starts_with('#') && dark_hex.len() == 7);
        assert_ne!(dark_hex, "#F4F6FA");
    }

    #[test]
    fn gecko_css_and_imports_are_idempotent() {
        let nord = resolve_theme("nord");
        let css = build_gecko_css(&nord, "JetBrainsMono Nerd Font");
        assert!(css.contains("--df-accent: #88c0d0"));
        assert!(css.contains("JetBrainsMono Nerd Font"));

        let once = ensure_gecko_import("/* custom */\n");
        let twice = ensure_gecko_import(&once);
        assert_eq!(once, twice);
        assert!(once.starts_with("@import \"deskforge-theme.css\";"));

        let js_once = ensure_gecko_user_js("");
        let js_twice = ensure_gecko_user_js(&js_once);
        assert_eq!(js_once, js_twice);
        assert!(js_once.contains("toolkit.legacyUserProfileCustomizations.stylesheets"));
    }

    #[test]
    fn routes_query_strings_cleanly() {
        assert_eq!(route_request_path("GET /wallpaper.jpg?v=42 HTTP/1.1\r\n"), "/wallpaper.jpg");
        assert_eq!(route_request_path("GET /theme.json HTTP/1.1\r\n"), "/theme.json");
        assert_eq!(route_request_path("GET /newtab HTTP/1.1\r\n"), "/newtab");
    }

    #[test]
    fn loopback_guard_blocks_dns_rebinding_traversal_and_mutating_methods() {
        // Valid loopback Host passes
        assert_eq!(
            validate_loopback_request("GET /newtab HTTP/1.1\r\nHost: 127.0.0.1:47321\r\n\r\n"),
            Ok("/newtab")
        );
        assert_eq!(
            validate_loopback_request("GET /theme.json HTTP/1.1\r\nHost: localhost:47321\r\n\r\n"),
            Ok("/theme.json")
        );
        // Foreign Host (DNS rebinding) rejected with 403
        assert_eq!(
            validate_loopback_request("GET /theme.json HTTP/1.1\r\nHost: evil.com:47321\r\n\r\n")
                .unwrap_err()
                .0,
            "403 Forbidden"
        );
        // Missing Host rejected with 403
        assert_eq!(
            validate_loopback_request("GET /theme.json HTTP/1.1\r\n\r\n")
                .unwrap_err()
                .0,
            "403 Forbidden"
        );
        // POST rejected with 405
        assert_eq!(
            validate_loopback_request("POST /newtab HTTP/1.1\r\nHost: 127.0.0.1:47321\r\n\r\n")
                .unwrap_err()
                .0,
            "405 Method Not Allowed"
        );
        // Path traversal rejected with 404
        assert_eq!(
            validate_loopback_request("GET /../../etc/passwd HTTP/1.1\r\nHost: 127.0.0.1:47321\r\n\r\n")
                .unwrap_err()
                .0,
            "404 Not Found"
        );
        // CORS allows only loopback/extensions, never foreign web origins
        assert_eq!(
            allowed_cors_origin("GET /theme.json HTTP/1.1\r\nOrigin: https://evil.com\r\n\r\n"),
            None
        );
        assert_eq!(
            allowed_cors_origin("GET /theme.json HTTP/1.1\r\nOrigin: chrome-extension://abcdef\r\n\r\n"),
            Some("chrome-extension://abcdef")
        );
    }
}
