use crate::config::{AiConfig, WidgetManifest, WidgetPermissions, sanitize_widget_id};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Deserialize)]
struct AiWidgetOutput {
    id: String,
    name: String,
    #[serde(default = "default_x")]
    x: i32,
    #[serde(default = "default_y")]
    y: i32,
    #[serde(default = "default_w")]
    width: u32,
    #[serde(default = "default_h")]
    height: u32,
    #[serde(default)]
    permissions: WidgetPermissions,
    html: String,
}

fn default_x() -> i32 {
    80
}
fn default_y() -> i32 {
    80
}
fn default_w() -> u32 {
    320
}
fn default_h() -> u32 {
    180
}

#[derive(Debug, Serialize)]
pub struct GenerateResult {
    pub manifest: WidgetManifest,
    pub requested_shell: Vec<String>,
}

fn build_system_prompt(screen_w: i32, screen_h: i32) -> String {
    format!(
        r#"You are DeskForge Widget Architect. You create self-contained, visually refined Windows desktop widgets rendered in transparent WebView2 windows.

Primary screen resolution: {screen_w}x{screen_h} pixels.
Use these screen dimensions to calculate clean x, y placement when the user specifies a position (e.g. "top right" -> x = screen_w - width - 32, y = 32; "bottom right" -> x = screen_w - width - 32, y = screen_h - height - 72; "center" -> centered).

Return ONLY a valid JSON object (no prose before or after) matching this exact schema:
{{
  "id": "lowercase-kebab-id",
  "name": "Human Readable Widget Name",
  "x": 40,
  "y": 40,
  "width": 320,
  "height": 180,
  "permissions": {{
    "system_stats": true,
    "http": false,
    "storage": true,
    "shell": []
  }},
  "html": "<!doctype html><html>...</html>"
}}

Rules for the HTML:
1. Self-contained single HTML document with inline <style> and <script>. No external CDN scripts unless strictly necessary.
2. Root background MUST be 100% transparent (`html, body {{ margin: 0; padding: 0; background: transparent; overflow: hidden; user-select: none; }}`).
3. Aesthetic: **Next-Gen Rainmeter HUD style by default!** NEVER wrap widgets in heavy opaque rectangular window boxes unless the user explicitly asks for a card/panel. Design sculptural, floating desktop telemetry directly over the wallpaper:
   - Editorial/Swiss typography contrast (ultra-light 200 paired with semibold 600, tracked uppercase micro-labels `letter-spacing: 2.5px`, `font-variant-numeric: tabular-nums`).
   - Use DeskForge's live global theme CSS variables (with sensible fallbacks in `:root`): `var(--df-fg, #f8fafc)`, `var(--df-fg-muted, rgba(248,250,252,0.68))`, `var(--df-accent, #38bdf8)`, `var(--df-accent-2, #818cf8)`, `var(--df-accent-glow, rgba(56,189,248,0.78))`, `var(--df-line, rgba(255,255,255,0.16))`, `var(--df-shadow, rgba(0,0,0,0.62))`. Listen to `window.addEventListener('deskforge:theme', ...)` if drawing on `<canvas>`.
   - Precision SVG visualizers: 270° cockpit arc gauges with dashed tick-marks, orbital rings, live `<canvas>` sparklines, subtle accent glows, and hairline 1px dividers.
   - Always apply `filter: drop-shadow(0 5px 18px var(--df-shadow, rgba(0,0,0,0.62)))` on the root `.hud` container so floating elements stay razor-sharp on any wallpaper.
4. Add `data-deskforge-drag` to the root HUD container so the user can drag it smoothly on the desktop (interactive inputs/buttons remain clickable).
5. Available `window.deskforge` async API:
   - `await window.deskforge.getSystemStats()` -> `{{ cpu_percent, memory_used_mb, memory_total_mb, memory_percent, uptime_secs, hostname, os_name, net_rx_kbps, net_tx_kbps, disks: [{{ name, mount, used_gb, total_gb }}] }}`
   - `await window.deskforge.getMedia()` -> `{{ has_session, title, artist, album, status, app_id, position_secs, duration_secs, thumbnail_data_url }}`
   - `await window.deskforge.mediaControl('toggle' | 'next' | 'previous')`
   - `await window.deskforge.getAudioSpectrum()` -> `{{ active, rms, bands: [32 floats in 0..1] }}` (live WASAPI loopback FFT)
   - `await window.deskforge.getTheme()` -> `{{ id, name, fg, fg_muted, accent, accent_2, accent_glow, line, shadow }}`
   - `await window.deskforge.storage.get(key)` / `await window.deskforge.storage.set(key, value)` / `await window.deskforge.storage.getAll()`
   - `await window.deskforge.httpGet(url)` -> `{{ status, body }}` (requires `permissions.http = true`)
   - `await window.deskforge.runCommand(program, args)` -> `{{ code, stdout, stderr }}` (requires `program` in `permissions.shell`)
   - `await window.deskforge.startDrag()`
6. Only request `permissions.http = true` or `permissions.shell = [...]` if the widget genuinely needs them."#
    )
}

fn extract_json_object(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    // Strip markdown fences if present
    let unfenced = if let Some(rest) = trimmed.strip_prefix("```") {
        let rest = rest
            .strip_prefix("json")
            .or_else(|| rest.strip_prefix("JSON"))
            .unwrap_or(rest);
        rest.trim().trim_end_matches("```").trim()
    } else {
        trimmed
    };

    let start = unfenced
        .find('{')
        .ok_or_else(|| "Model response did not contain a JSON object".to_string())?;
    let end = unfenced
        .rfind('}')
        .ok_or_else(|| "Model response JSON object was incomplete".to_string())?;
    if end <= start {
        return Err("Invalid JSON boundaries in model response".to_string());
    }
    Ok(unfenced[start..=end].to_string())
}

fn call_llm(cfg: &AiConfig, system_prompt: &str, user_prompt: &str) -> Result<String, String> {
    let api_key = cfg.resolved_api_key();
    let is_local = cfg.base_url.contains("localhost") || cfg.base_url.contains("127.0.0.1");

    if api_key.is_empty() && !is_local {
        return Err(
            "Kein API-Key konfiguriert. Bitte API-Key in den Einstellungen eingeben oder OPENAI_API_KEY / GEMINI_API_KEY / DESKFORGE_API_KEY setzen."
                .into(),
        );
    }

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(90))
        .build()
        .map_err(|e| e.to_string())?;

    if cfg.provider == "gemini" {
        let model = if cfg.model.trim().is_empty() {
            "gemini-2.5-flash"
        } else {
            cfg.model.trim()
        };
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent?key={}",
            model, api_key
        );
        let body = json!({
            "systemInstruction": {
                "parts": [{ "text": system_prompt }]
            },
            "contents": [{
                "role": "user",
                "parts": [{ "text": user_prompt }]
            }],
            "generationConfig": {
                "temperature": 0.4,
                "responseMimeType": "application/json"
            }
        });
        let resp = client
            .post(url)
            .json(&body)
            .send()
            .map_err(|e| format!("Gemini request failed: {}", e))?;
        let status = resp.status();
        let val: Value = resp.json().map_err(|e| e.to_string())?;
        if !status.is_success() {
            return Err(format!("Gemini API error ({}): {}", status, val));
        }
        let text = val["candidates"][0]["content"]["parts"][0]["text"]
            .as_str()
            .ok_or_else(|| "Unexpected Gemini response format".to_string())?;
        Ok(text.to_string())
    } else {
        let base = cfg.base_url.trim().trim_end_matches('/');
        let url = format!("{}/chat/completions", base);
        let model = if cfg.model.trim().is_empty() {
            "gpt-4o-mini"
        } else {
            cfg.model.trim()
        };
        let body = json!({
            "model": model,
            "temperature": 0.4,
            "response_format": { "type": "json_object" },
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": user_prompt }
            ]
        });

        let mut req = client.post(url).json(&body);
        if !api_key.is_empty() {
            req = req.bearer_auth(api_key);
        }
        let resp = req
            .send()
            .map_err(|e| format!("LLM request failed: {}", e))?;
        let status = resp.status();
        let val: Value = resp.json().map_err(|e| e.to_string())?;
        if !status.is_success() {
            return Err(format!("LLM API error ({}): {}", status, val));
        }
        let text = val["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| "Unexpected OpenAI-compatible response format".to_string())?;
        Ok(text.to_string())
    }
}

pub fn generate_and_install_widget(
    cfg: &AiConfig,
    widgets_root: &Path,
    user_prompt: &str,
    screen_w: i32,
    screen_h: i32,
) -> Result<GenerateResult, String> {
    let sys_prompt = build_system_prompt(screen_w, screen_h);
    let raw = call_llm(cfg, &sys_prompt, user_prompt)?;
    let json_str = extract_json_object(&raw)?;
    let parsed: AiWidgetOutput = serde_json::from_str(&json_str)
        .map_err(|e| format!("KI-Antwort konnte nicht als Widget-JSON gelesen werden: {}", e))?;

    let safe_id = sanitize_widget_id(&parsed.id);
    let requested_shell = parsed.permissions.shell.clone();

    // Never auto-enable shell commands from AI output; require explicit user approval.
    let mut safe_perms = parsed.permissions;
    safe_perms.shell = Vec::new();

    let manifest = WidgetManifest {
        id: safe_id.clone(),
        name: if parsed.name.trim().is_empty() {
            safe_id.clone()
        } else {
            parsed.name.trim().to_string()
        },
        x: parsed.x.clamp(-3840, screen_w.max(1920)),
        y: parsed.y.clamp(-2160, screen_h.max(1080)),
        width: parsed.width.clamp(120, 1600),
        height: parsed.height.clamp(60, 1200),
        enabled: true,
        locked: false,
        monitor: None,
        permissions: safe_perms,
    };

    let widget_dir = widgets_root.join(&manifest.id);
    fs::create_dir_all(&widget_dir).map_err(|e| e.to_string())?;
    crate::config::save_widget_manifest(&widget_dir, &manifest)?;
    fs::write(widget_dir.join("index.html"), parsed.html).map_err(|e| e.to_string())?;

    Ok(GenerateResult {
        manifest,
        requested_shell,
    })
}
