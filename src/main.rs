#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app_sync;
mod apps;
mod audio;
mod bridge;
mod browser_sync;
mod config;
mod depth;
mod diagnostics;
mod launcher_ui;
mod layout;
mod media;
mod migrate;
mod osd;
mod profiles;
mod rice_bundle;
mod spotlight_ui;
mod steam;
mod theme;
mod watcher;
mod widget_sdk;
mod win_desktop;
mod window_opacity;

use crate::apps::{AppIndex, LaunchOutcome, SharedAppIndex};

use crate::audio::{AudioService, SharedAudioService};
use crate::depth::{DepthMaskSnapshot, DepthMaskStore, DepthService, SharedDepthService};
use crate::bridge::{
    IpcRequest, SharedSystemCollector, SystemCollector, WIDGET_BRIDGE_JS, execute_gpu_stats,
    execute_http_get, execute_power_devices, execute_shell_command, format_js_resolve,
    read_storage_map, write_storage_map,
};
use crate::config::{
    AppConfig, WidgetManifest, discover_widgets, is_valid_widget_id, load_widget_manifest,
    save_widget_manifest,
};
use crate::media::{MediaService, MediaSnapshot, SharedMediaService};
use crate::theme::{ThemePalette, all_themes, resolve_theme, theme_apply_js};
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tao::dpi::{LogicalPosition, LogicalSize, PhysicalPosition};
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Window, WindowBuilder, WindowId};
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, TrayIconBuilder, TrayIconEvent};
use wry::{PageLoadEvent, WebContext, WebView, WebViewBuilder};

#[cfg(windows)]
use tao::platform::windows::{WindowBuilderExtWindows, WindowExtWindows};
#[cfg(windows)]
use wry::{MemoryUsageLevel, WebViewBuilderExtWindows, WebViewExtWindows};

#[cfg(windows)]
const WEBVIEW_LOW_RAM_ARGS: &str = "--process-per-site --renderer-process-limit=1 --disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows --disable-features=CalculateNativeWinOcclusion,SitePerProcess,Translate,BackForwardCache,MediaRouter --disable-background-networking --disable-component-update --disable-extensions --disable-sync --disable-spell-checking --disable-notifications --no-pings --disk-cache-size=1 --media-cache-size=1 --disable-gpu-shader-disk-cache --js-flags=--max-old-space-size=32";

#[cfg(windows)]
fn set_webview_low_memory(wv: &WebView, low: bool) {
    let level = if low {
        MemoryUsageLevel::Low
    } else {
        MemoryUsageLevel::Normal
    };
    let _ = wv.set_memory_usage_level(level);
}

#[cfg(not(windows))]
fn set_webview_low_memory(_wv: &WebView, _low: bool) {}

/// Computes milliseconds until the next wall-clock minute boundary (+50ms),
/// capped at 5s so sleep/hibernation or manual clock sync recovers quickly.
fn next_clock_tick_delay_ms(now_ms: u128) -> u64 {
    let rem_ms = 60_000u64.saturating_sub((now_ms % 60_000) as u64);
    rem_ms.saturating_add(50).clamp(100, 5_000)
}

fn depth_mask_store() -> &'static DepthMaskStore {
    static STORE: OnceLock<DepthMaskStore> = OnceLock::new();
    STORE.get_or_init(|| Arc::new(Mutex::new(HashMap::new())))
}

fn serve_kagami_protocol(
    widgets_root: &Path,
    req: wry::http::Request<Vec<u8>>,
) -> wry::http::Response<std::borrow::Cow<'static, [u8]>> {
    let path = req.uri().path();
    if path == "/sdk/base.css" {
        return wry::http::Response::builder()
            .status(200)
            .header("Content-Type", "text/css; charset=utf-8")
            .header("Cache-Control", "no-store")
            .body(std::borrow::Cow::Borrowed(widget_sdk::BASE_CSS.as_bytes()))
            .unwrap();
    }
    if let Some(widget_id) = path.strip_prefix("/depth-mask/") {
        if is_valid_widget_id(widget_id)
            && let Ok(store) = depth_mask_store().lock()
                && let Some(bytes) = store.get(widget_id) {
                    return wry::http::Response::builder()
                        .status(200)
                        .header("Content-Type", "image/png")
                        .header("Cache-Control", "no-store")
                        .body(std::borrow::Cow::Owned(bytes.clone()))
                        .unwrap();
                }
        return wry::http::Response::builder()
            .status(404)
            .header("Content-Type", "text/plain; charset=utf-8")
            .body(std::borrow::Cow::Borrowed(b"Mask not found".as_slice()))
            .unwrap();
    }

    let html_bytes: Option<Vec<u8>> = if path == "/spotlight/index.html" {
        Some(spotlight_ui::SPOTLIGHT_HTML.as_bytes().to_vec())
    } else if path == "/osd/index.html" {
        Some(osd::OSD_HTML.as_bytes().to_vec())
    } else if path == "/launcher/index.html" {
        Some(launcher_ui::LAUNCHER_HTML.as_bytes().to_vec())
    } else if let Some(rest) = path.strip_prefix("/widgets/") {
        if let Some(widget_id) = rest.strip_suffix("/index.html") {
            if is_valid_widget_id(widget_id) {
                fs::read(widgets_root.join(widget_id).join("index.html")).ok()
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    match html_bytes {
        Some(body) => wry::http::Response::builder()
            .status(200)
            .header("Content-Type", "text/html; charset=utf-8")
            .header("Cache-Control", "no-store")
            .body(std::borrow::Cow::Owned(body))
            .unwrap(),
        None => wry::http::Response::builder()
            .status(404)
            .header("Content-Type", "text/plain; charset=utf-8")
            .body(std::borrow::Cow::Borrowed(b"Not found".as_slice()))
            .unwrap(),
    }
}

fn kagami_url(path: &str) -> String {
    #[cfg(windows)]
    {
        format!("http://kagami.localhost{}", path)
    }
    #[cfg(not(windows))]
    {
        format!("kagami://localhost{}", path)
    }
}

#[derive(Debug)]
enum UserEvent {
    SyncWidgets,
    ReloadAllWidgets,
    WidgetPageLoaded(String),
    ToggleLauncher,
    ToggleSpotlight,
    OpenSpotlight,
    CloseSpotlight,
    ToggleTaskbar,
    TogglePeek,
    ToggleEditMode,
    DragEnded(isize),
    MonitorOcclusionChanged(HashMap<usize, bool>),
    ClockMinuteTick,
    WallpaperChanged,
    MediaChanged(MediaSnapshot),
    Quit,
    WidgetIpc {
        widget_id: String,
        body: String,
    },
    WidgetReply {
        widget_id: String,
        req_id: u64,
        ok: bool,
        payload: Value,
    },
    LauncherIpc {
        body: String,
    },
    LauncherReply {
        req_id: u64,
        ok: bool,
        payload: Value,
    },
    SpotlightIpc {
        body: String,
    },
    ToggleQuakeTerminal,
    ShowOsd(osd::OsdPayload),
    HideOsd(u64),
    HideOsdWindow(u64),
    ApplyImportedRice {
        req_id: u64,
        result: Result<rice_bundle::ImportResult, String>,
        new_cfg: AppConfig,
    },
    TriggerUpdateAction,
    UpdateCheckCompleted {
        info: Option<widget_sdk::ReleaseInfo>,
        manual: bool,
    },
    UpdateStageFinished(Result<String, String>),
}

struct ActiveWidget {
    window: Window,
    webview: WebView,
    manifest: WidgetManifest,
    dir: PathBuf,
    html_hash: u64,
    #[cfg(windows)]
    hwnd: isize,
}

fn hash_str(s: &str) -> u64 {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

fn build_tray_icon() -> Icon {
    let size = 32usize;
    let mut rgba = vec![0u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let idx = (y * size + x) * 4;
            let in_box = x >= 2 && x < size - 2 && y >= 2 && y < size - 2;
            if !in_box {
                continue;
            }
            let tile_tl = (7..14).contains(&x) && (7..14).contains(&y);
            let tile_tr = (18..25).contains(&x) && (7..14).contains(&y);
            let tile_bl = (7..14).contains(&x) && (18..25).contains(&y);
            let tile_br = (18..25).contains(&x) && (18..25).contains(&y);
            if tile_tl || tile_tr || tile_bl || tile_br {
                rgba[idx] = 240;
                rgba[idx + 1] = 246;
                rgba[idx + 2] = 255;
                rgba[idx + 3] = 255;
            } else {
                rgba[idx] = 45;
                rgba[idx + 1] = 108;
                rgba[idx + 2] = 235;
                rgba[idx + 3] = 255;
            }
        }
    }
    Icon::from_rgba(rgba, size as u32, size as u32).expect("valid tray icon RGBA")
}

fn resolve_app_root() -> PathBuf {
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        && exe_dir.join("widgets").is_dir() {
            return exe_dir;
        }
    if let Ok(cwd) = std::env::current_dir()
        && (cwd.join("widgets").exists() || cwd.join("Cargo.toml").exists()) {
            return cwd;
        }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn sanitize_font_family(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
        .take(64)
        .collect::<String>()
        .trim()
        .to_string()
}

fn normalize_widget_scale(raw_scale: f64) -> f64 {
    if raw_scale.is_finite() {
        (raw_scale.clamp(0.5, 1.5) * 100.0).round() / 100.0
    } else {
        1.0
    }
}

fn apply_active_widget_scale(w: &mut ActiveWidget, raw_scale: f64, persist: bool) -> Result<f64, String> {
    let scale = normalize_widget_scale(raw_scale);
    w.manifest.scale = scale;
    if persist {
        save_widget_manifest(&w.dir, &w.manifest)?;
    }
    let (sw, sh) = w.manifest.scaled_size();
    w.window
        .set_inner_size(LogicalSize::new(sw as f64, sh as f64));
    let _ = w.webview.evaluate_script(&scale_apply_js(scale));
    let push = format!(
        "window.dispatchEvent(new CustomEvent('kagami:moved', {{ detail: {{ x: {}, y: {}, scale: {} }} }}));",
        w.manifest.x, w.manifest.y, scale
    );
    let _ = w.webview.evaluate_script(&push);
    Ok(scale)
}

fn edit_mode_apply_js(active: bool, label: &str) -> String {
    let label_json = serde_json::to_string(label).unwrap_or_else(|_| "\"Widget\"".to_string());
    format!(
        r#"(() => {{
  const active = {active};
  const initLabel = {label_json};
  const prevOverlay = document.getElementById('__df_edit_overlay');
  const prevStyle = document.getElementById('__df_edit_style');
  if (!active) {{
    if (prevOverlay) prevOverlay.remove();
    if (prevStyle) prevStyle.remove();
    if (window.__dfEditKeyHandler) {{
      window.removeEventListener('keydown', window.__dfEditKeyHandler, true);
      window.__dfEditKeyHandler = null;
    }}
    document.body && document.body.classList.remove('df-edit-mode');
    window.dispatchEvent(new CustomEvent('kagami:edit-mode', {{ detail: {{ active: false }} }}));
    return;
  }}

  document.body && document.body.classList.add('df-edit-mode');
  if (prevOverlay) {{
    window.dispatchEvent(new CustomEvent('kagami:edit-mode', {{ detail: {{ active: true }} }}));
    return;
  }}

  if (!prevStyle) {{
    const st = document.createElement('style');
    st.id = '__df_edit_style';
    st.textContent = `
      #__df_edit_overlay {{
        position: fixed;
        inset: 0;
        z-index: 999999;
        pointer-events: auto;
        cursor: grab;
        border: 1.5px dashed var(--kg-accent, #7dd3fc);
        border-radius: 10px;
        background: rgba(125, 211, 252, 0.05);
        box-sizing: border-box;
        user-select: none;
        font-family: "Segoe UI Variable", "Segoe UI", system-ui, sans-serif;
      }}
      #__df_edit_overlay:active {{ cursor: grabbing; }}
      .__df_eb_bar {{
        position: absolute;
        top: 5px;
        left: 6px;
        display: inline-flex;
        align-items: center;
        gap: 3px;
        padding: 2px 5px;
        border-radius: 7px;
        background: rgba(11, 13, 18, 0.90);
        border: 1px solid rgba(255, 255, 255, 0.18);
        box-shadow: 0 4px 16px rgba(0, 0, 0, 0.45);
        color: #f4f6fa;
        font-size: 10px;
        line-height: 1;
        box-sizing: border-box;
        cursor: default;
      }}
      .__df_eb_name {{
        font: 700 9.5px/1.2 "Space Mono", Consolas, monospace;
        letter-spacing: 0.45px;
        text-transform: uppercase;
        color: rgba(244, 246, 250, 0.92);
        padding: 0 4px 0 2px;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        min-width: 0;
        flex: 0 1 auto;
        max-width: 135px;
      }}
      .__df_eb_sep {{
        width: 1px;
        height: 12px;
        background: rgba(255, 255, 255, 0.14);
        flex-shrink: 0;
        margin: 0 1px;
      }}
      .__df_eb_btn {{
        appearance: none;
        border: 1px solid transparent;
        background: rgba(255, 255, 255, 0.06);
        color: #e6ecf5;
        font: 600 10px/1 "Segoe UI", system-ui, sans-serif;
        min-width: 20px;
        height: 19px;
        padding: 0 5px;
        border-radius: 4px;
        cursor: pointer;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        flex-shrink: 0;
        transition: background 0.12s, border-color 0.12s, color 0.12s;
      }}
      .__df_eb_btn:hover {{
        background: rgba(255, 255, 255, 0.15);
        border-color: rgba(255, 255, 255, 0.22);
      }}
      .__df_eb_btn.active {{
        background: rgba(125, 211, 252, 0.22);
        border-color: var(--kg-accent, #7dd3fc);
        color: #ffffff;
      }}
      .__df_eb_btn.warn {{
        background: rgba(245, 158, 11, 0.22);
        border-color: rgba(245, 158, 11, 0.65);
        color: #fcd34d;
      }}
      .__df_eb_btn.danger:hover {{
        background: rgba(239, 68, 68, 0.28);
        border-color: rgba(239, 68, 68, 0.6);
        color: #fecaca;
      }}
      .__df_eb_pct {{
        font: 700 9.5px/1 "Space Mono", Consolas, monospace;
        min-width: 34px;
      }}
      .__df_eb_resize {{
        position: absolute;
        right: 1px;
        bottom: 1px;
        width: 22px;
        height: 22px;
        cursor: nwse-resize;
        display: flex;
        align-items: flex-end;
        justify-content: flex-end;
        padding: 3px;
        box-sizing: border-box;
        color: var(--kg-accent, #7dd3fc);
        border-bottom-right-radius: 8px;
        background: linear-gradient(135deg, transparent 48%, rgba(11, 13, 18, 0.72) 49%);
      }}
      .__df_eb_resize:hover {{
        color: #ffffff;
        background: linear-gradient(135deg, transparent 44%, rgba(125, 211, 252, 0.35) 45%);
      }}
      .__df_eb_tip {{
        position: absolute;
        right: 26px;
        bottom: 5px;
        padding: 2px 6px;
        border-radius: 5px;
        background: rgba(11, 13, 18, 0.92);
        border: 1px solid var(--kg-accent, #7dd3fc);
        color: #f8fafc;
        font: 700 10px/1.2 "Space Mono", Consolas, monospace;
        pointer-events: none;
        display: none;
      }}
      .__df_eb_panel {{
        position: absolute;
        top: 32px;
        left: 6px;
        width: 296px;
        padding: 9px 10px;
        border-radius: 9px;
        background: rgba(11, 13, 18, 0.94);
        border: 1px solid rgba(255, 255, 255, 0.18);
        box-shadow: 0 10px 30px rgba(0, 0, 0, 0.62);
        color: #f1f5f9;
        font-size: 11px;
        box-sizing: border-box;
        display: none;
        flex-direction: column;
        gap: 8px;
        overflow-y: auto;
        cursor: default;
      }}
      .__df_eb_panel.show {{ display: flex; }}
      .__df_eb_panel.compact {{
        width: auto;
        flex-direction: row;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px 10px;
        padding: 6px 8px;
      }}
      .__df_eb_panel::-webkit-scrollbar {{ width: 5px; }}
      .__df_eb_panel::-webkit-scrollbar-thumb {{ background: rgba(255, 255, 255, 0.2); border-radius: 99px; }}
      .__df_eb_row {{
        display: flex;
        flex-direction: column;
        gap: 4px;
      }}
      .__df_eb_panel.compact .__df_eb_row {{
        flex-direction: row;
        align-items: center;
        gap: 6px;
      }}
      .__df_eb_lbl {{
        display: flex;
        justify-content: space-between;
        align-items: center;
        gap: 8px;
        font-size: 10.5px;
        color: rgba(226, 232, 240, 0.78);
      }}
      .__df_eb_lbl b {{
        color: #ffffff;
        font: 700 10px/1 "Space Mono", Consolas, monospace;
      }}
      .__df_eb_seg {{
        display: inline-flex;
        gap: 2px;
        padding: 2px;
        border-radius: 6px;
        background: rgba(255, 255, 255, 0.06);
        border: 1px solid rgba(255, 255, 255, 0.10);
      }}
      .__df_eb_seg button {{
        appearance: none;
        border: none;
        background: transparent;
        color: rgba(226, 232, 240, 0.72);
        font: 600 10px/1 "Segoe UI", system-ui, sans-serif;
        padding: 4px 8px;
        border-radius: 4px;
        cursor: pointer;
        flex: 1;
        white-space: nowrap;
      }}
      .__df_eb_seg button:hover {{ color: #ffffff; }}
      .__df_eb_seg button.active {{
        background: rgba(125, 211, 252, 0.24);
        color: #ffffff;
      }}
      .__df_eb_range {{
        width: 100%;
        min-width: 96px;
        height: 4px;
        accent-color: var(--kg-accent, #7dd3fc);
        cursor: pointer;
        margin: 2px 0;
      }}
      .__df_eb_input_row {{
        display: flex;
        gap: 5px;
        align-items: center;
      }}
      .__df_eb_input {{
        flex: 1;
        min-width: 90px;
        background: rgba(255, 255, 255, 0.08);
        border: 1px solid rgba(255, 255, 255, 0.18);
        border-radius: 5px;
        color: #ffffff;
        font: 500 11px/1.2 "Segoe UI", system-ui, sans-serif;
        padding: 4px 7px;
        outline: none;
      }}
      .__df_eb_input:focus {{ border-color: var(--kg-accent, #7dd3fc); }}
      .__df_eb_actions {{
        display: flex;
        flex-wrap: wrap;
        gap: 4px;
        padding-top: 6px;
        border-top: 1px solid rgba(255, 255, 255, 0.10);
      }}
      .__df_eb_panel.compact .__df_eb_actions {{
        padding-top: 0;
        border-top: none;
      }}
    `;
    (document.head || document.documentElement).appendChild(st);
  }}

  const el = document.createElement('div');
  el.id = '__df_edit_overlay';
  el.setAttribute('data-kagami-drag', '');

  const state = {{
    id: '',
    name: initLabel,
    scale: 1.0,
    width: Math.max(80, window.innerWidth || 320),
    height: Math.max(38, window.innerHeight || 160),
    locked: false,
    monitor: 0,
    monitors: [],
    settings: {{}},
    panelOpen: false,
  }};

  const bar = document.createElement('div');
  bar.className = '__df_eb_bar';
  bar.setAttribute('data-kg-no-drag', '');
  bar.innerHTML = `
    <span class="__df_eb_name" id="__df_eb_name"></span>
    <span class="__df_eb_sep"></span>
    <button type="button" class="__df_eb_btn" id="__df_eb_minus" title="Verkleinern (−5 %)">−</button>
    <button type="button" class="__df_eb_btn __df_eb_pct" id="__df_eb_pct" title="Auf 100 % zurücksetzen">100%</button>
    <button type="button" class="__df_eb_btn" id="__df_eb_plus" title="Vergrößern (+5 %)">+</button>
    <button type="button" class="__df_eb_btn" id="__df_eb_mon" title="Monitor wechseln" style="display:none;">M1</button>
    <span class="__df_eb_sep"></span>
    <button type="button" class="__df_eb_btn" id="__df_eb_gear" title="Widget anpassen">⚙</button>
    <button type="button" class="__df_eb_btn" id="__df_eb_lock" title="Position sperren / entsperren">🔓</button>
    <button type="button" class="__df_eb_btn danger" id="__df_eb_hide" title="Widget ausblenden">×</button>
  `;
  bar.querySelector('#__df_eb_name').textContent = initLabel;

  const panel = document.createElement('div');
  panel.className = '__df_eb_panel';
  panel.setAttribute('data-kg-no-drag', '');

  const handle = document.createElement('div');
  handle.className = '__df_eb_resize';
  handle.setAttribute('data-kg-no-drag', '');
  handle.title = 'Ziehen zum Skalieren (50 % – 150 %)';
  handle.innerHTML = `<svg width="11" height="11" viewBox="0 0 11 11" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"><path d="M9.5 1.5L1.5 9.5M9.5 5.5L5.5 9.5M9.5 9.5L9.5 9.5"/></svg>`;

  const tip = document.createElement('div');
  tip.className = '__df_eb_tip';

  el.appendChild(bar);
  el.appendChild(panel);
  el.appendChild(tip);
  el.appendChild(handle);
  document.body.appendChild(el);

  let scaleSaveTimer = null;
  let settingTimer = null;

  function syncCounterZoom() {{
    const s = Math.max(0.5, Math.min(1.5, Number(state.scale) || 1.0));
    const inv = (1 / s).toFixed(4);
    bar.style.zoom = inv;
    panel.style.zoom = inv;
    handle.style.zoom = inv;
    tip.style.zoom = inv;

    const visW = Math.max(120, Math.round(state.width * s));
    const visH = Math.max(36, Math.round(state.height * s));
    bar.style.maxWidth = Math.max(120, visW - 12) + 'px';
    panel.style.maxWidth = Math.max(168, visW - 12) + 'px';
    panel.style.maxHeight = Math.max(54, visH - 40) + 'px';
    panel.classList.toggle('compact', visH < 155);
  }}

  function updateHeaderUi() {{
    const pct = Math.round((Number(state.scale) || 1.0) * 100);
    const pctBtn = bar.querySelector('#__df_eb_pct');
    if (pctBtn) pctBtn.textContent = pct + '%';
    const nameEl = bar.querySelector('#__df_eb_name');
    if (nameEl) nameEl.textContent = state.name || initLabel;
    const lockBtn = bar.querySelector('#__df_eb_lock');
    if (lockBtn) {{
      lockBtn.textContent = state.locked ? '🔒' : '🔓';
      lockBtn.classList.toggle('warn', Boolean(state.locked));
      lockBtn.title = state.locked ? 'Gesperrt (klicken zum Entsperren)' : 'Entsperrt (klicken zum Sperren)';
    }}
    const monBtn = bar.querySelector('#__df_eb_mon');
    if (monBtn) {{
      if (state.monitors && state.monitors.length > 1) {{
        monBtn.style.display = 'inline-flex';
        monBtn.textContent = 'M' + ((Number(state.monitor) || 0) + 1);
      }} else {{
        monBtn.style.display = 'none';
      }}
    }}
    const gearBtn = bar.querySelector('#__df_eb_gear');
    if (gearBtn) gearBtn.classList.toggle('active', state.panelOpen);

    const slider = panel.querySelector('#__df_p_scale');
    const sliderVal = panel.querySelector('#__df_p_scale_val');
    if (slider) slider.value = String(pct);
    if (sliderVal) sliderVal.textContent = pct + '%';

    const lockAct = panel.querySelector('#__df_p_lock');
    if (lockAct) {{
      lockAct.textContent = state.locked ? '🔒 Gesperrt' : '🔓 Sperren';
      lockAct.classList.toggle('warn', Boolean(state.locked));
    }}
    syncCounterZoom();
  }}

  function setScaleLive(nextScale, persistImmediate = true) {{
    const clamped = Math.round(Math.max(0.5, Math.min(1.5, Number(nextScale) || 1.0)) * 100) / 100;
    state.scale = clamped;
    updateHeaderUi();
    if (window.kagami && window.kagami.edit) {{
      window.kagami.edit.setScale(clamped, persistImmediate).catch(() => {{}});
    }}
  }}

  function pushSetting(patch, debounceMs = 0) {{
    Object.assign(state.settings, patch);
    if (!window.kagami || !window.kagami.edit) return;
    if (debounceMs > 0) {{
      clearTimeout(settingTimer);
      settingTimer = setTimeout(() => {{
        window.kagami.edit.updateSettings(patch).catch(() => {{}});
      }}, debounceMs);
    }} else {{
      window.kagami.edit.updateSettings(patch).catch(() => {{}});
    }}
  }}

  function renderPanel() {{
    const pct = Math.round((Number(state.scale) || 1.0) * 100);
    const s = state.settings || {{}};
    let html = `
      <div class="__df_eb_row">
        <div class="__df_eb_lbl"><span>Skalierung</span><b id="__df_p_scale_val">${{pct}}%</b></div>
        <div style="display:flex;align-items:center;gap:6px;">
          <input class="__df_eb_range" id="__df_p_scale" type="range" min="50" max="150" step="5" value="${{pct}}" />
          <button type="button" class="__df_eb_btn" id="__df_p_reset">100%</button>
        </div>
      </div>
    `;

    if (state.monitors && state.monitors.length > 1) {{
      const curMon = Number(state.monitor) || 0;
      const btns = state.monitors.map((m) =>
        `<button type="button" data-mon="${{m.index}}" class="${{m.index === curMon ? 'active' : ''}}" title="${{String(m.name || '')}} (${{m.width}}×${{m.height}})">M${{m.index + 1}}</button>`
      ).join('');
      html += `
        <div class="__df_eb_row">
          <div class="__df_eb_lbl"><span>Monitor</span></div>
          <div class="__df_eb_seg" id="__df_p_mons">${{btns}}</div>
        </div>
      `;
    }}

    if (state.id === 'clock-glass') {{
      const mode = s.depth_mode || 'ai';
      const tone = s.depth_tone || 'theme';
      const sens = typeof s.depth_sens_v2 === 'number' ? s.depth_sens_v2 : 50;
      const op = typeof s.depth_opacity === 'number' ? s.depth_opacity : 84;
      const spread = typeof s.depth_spread === 'number' ? s.depth_spread : 0;
      html += `
        <div class="__df_eb_row">
          <div class="__df_eb_lbl"><span>Depth-Maskierung</span></div>
          <div class="__df_eb_seg" data-opt="depth_mode">
            <button type="button" data-val="ai" class="${{mode === 'ai' ? 'active' : ''}}">KI</button>
            <button type="button" data-val="fast" class="${{mode === 'fast' ? 'active' : ''}}">Fast</button>
            <button type="button" data-val="off" class="${{mode === 'off' ? 'active' : ''}}">Aus</button>
          </div>
        </div>
        <div class="__df_eb_row">
          <div class="__df_eb_lbl"><span>Farbton</span></div>
          <div class="__df_eb_seg" data-opt="depth_tone">
            <button type="button" data-val="light" class="${{tone === 'light' ? 'active' : ''}}">Weiß</button>
            <button type="button" data-val="dark" class="${{tone === 'dark' ? 'active' : ''}}">Schwarz</button>
            <button type="button" data-val="theme" class="${{tone === 'theme' ? 'active' : ''}}">Theme</button>
          </div>
        </div>
        <div class="__df_eb_row">
          <div class="__df_eb_lbl"><span>Tiefe (Kante)</span><b id="__df_p_sens_v">${{sens}}</b></div>
          <input class="__df_eb_range" id="__df_p_sens" type="range" min="10" max="90" value="${{sens}}" />
        </div>
        <div class="__df_eb_row">
          <div class="__df_eb_lbl"><span>Deckkraft</span><b id="__df_p_op_v">${{op}}%</b></div>
          <input class="__df_eb_range" id="__df_p_op" type="range" min="25" max="100" value="${{op}}" />
        </div>
        <div class="__df_eb_row">
          <div class="__df_eb_lbl"><span>Abstand (HH : MM)</span><b id="__df_p_sp_v">${{spread}} px</b></div>
          <input class="__df_eb_range" id="__df_p_sp" type="range" min="0" max="200" value="${{spread}}" />
        </div>
      `;
    }} else if (state.id === 'cava-hud') {{
      const style = s.style || 'bars';
      html += `
        <div class="__df_eb_row">
          <div class="__df_eb_lbl"><span>Visual-Stil</span></div>
          <div class="__df_eb_seg" data-opt="style">
            <button type="button" data-val="bars" class="${{style === 'bars' ? 'active' : ''}}">BARS</button>
            <button type="button" data-val="mirror" class="${{style === 'mirror' ? 'active' : ''}}">MIRROR</button>
            <button type="button" data-val="wave" class="${{style === 'wave' ? 'active' : ''}}">WAVE</button>
          </div>
        </div>
      `;
    }} else if (state.id === 'weather-hud') {{
      const city = (s.location && s.location.name) || s.city || '';
      html += `
        <div class="__df_eb_row">
          <div class="__df_eb_lbl"><span>Ort / Stadt</span></div>
          <div class="__df_eb_input_row">
            <input class="__df_eb_input" id="__df_p_city" type="text" placeholder="z. B. Berlin" />
            <button type="button" class="__df_eb_btn" id="__df_p_city_ok">Setzen</button>
          </div>
        </div>
      `;
      panel.innerHTML = html;
      const inp = panel.querySelector('#__df_p_city');
      if (inp) inp.value = String(city);
    }} else if (state.id === 'github-heatmap') {{
      const user = s.github_user || '';
      html += `
        <div class="__df_eb_row">
          <div class="__df_eb_lbl"><span>GitHub Username</span></div>
          <div class="__df_eb_input_row">
            <input class="__df_eb_input" id="__df_p_gh" type="text" placeholder="username" />
            <button type="button" class="__df_eb_btn" id="__df_p_gh_ok">Setzen</button>
          </div>
        </div>
      `;
      panel.innerHTML = html;
      const inp = panel.querySelector('#__df_p_gh');
      if (inp) inp.value = String(user);
    }}

    const actionsHtml = `
      <div class="__df_eb_actions">
        <button type="button" class="__df_eb_btn ${{state.locked ? 'warn' : ''}}" id="__df_p_lock">${{state.locked ? '🔒 Gesperrt' : '🔓 Sperren'}}</button>
        <button type="button" class="__df_eb_btn" id="__df_p_folder">Ordner</button>
        <button type="button" class="__df_eb_btn" id="__df_p_reload">↻ Reload</button>
        <button type="button" class="__df_eb_btn danger" id="__df_p_hide">Ausblenden</button>
      </div>
    `;
    if (state.id === 'weather-hud' || state.id === 'github-heatmap') {{
      panel.insertAdjacentHTML('beforeend', actionsHtml);
    }} else {{
      panel.innerHTML = html + actionsHtml;
    }}

    const sc = panel.querySelector('#__df_p_scale');
    if (sc) {{
      sc.addEventListener('input', () => {{
        const p = Math.max(50, Math.min(150, Number(sc.value) || 100));
        state.scale = p / 100;
        updateHeaderUi();
        clearTimeout(scaleSaveTimer);
        scaleSaveTimer = setTimeout(() => setScaleLive(p / 100, true), 40);
      }});
    }}
    const rst = panel.querySelector('#__df_p_reset');
    if (rst) rst.addEventListener('click', () => setScaleLive(1.0, true));

    panel.querySelectorAll('#__df_p_mons button').forEach((b) => {{
      b.addEventListener('click', () => {{
        const idx = Number(b.dataset.mon) || 0;
        state.monitor = idx;
        updateHeaderUi();
        panel.querySelectorAll('#__df_p_mons button').forEach((x) => x.classList.toggle('active', Number(x.dataset.mon) === idx));
        window.kagami.edit.moveMonitor(idx).catch(() => {{}});
      }});
    }});

    panel.querySelectorAll('.__df_eb_seg[data-opt]').forEach((seg) => {{
      const key = seg.dataset.opt;
      seg.querySelectorAll('button').forEach((b) => {{
        b.addEventListener('click', () => {{
          const val = b.dataset.val;
          seg.querySelectorAll('button').forEach((x) => x.classList.toggle('active', x === b));
          pushSetting({{ [key]: val }}, 0);
        }});
      }});
    }});

    const bindRange = (id, lblId, key, suffix) => {{
      const r = panel.querySelector(id);
      const l = panel.querySelector(lblId);
      if (!r) return;
      r.addEventListener('input', () => {{
        const n = Number(r.value);
        if (l) l.textContent = n + suffix;
        pushSetting({{ [key]: n }}, 50);
      }});
    }};
    bindRange('#__df_p_sens', '#__df_p_sens_v', 'depth_sens_v2', '');
    bindRange('#__df_p_op', '#__df_p_op_v', 'depth_opacity', '%');
    bindRange('#__df_p_sp', '#__df_p_sp_v', 'depth_spread', ' px');

    const cityInp = panel.querySelector('#__df_p_city');
    const cityBtn = panel.querySelector('#__df_p_city_ok');
    if (cityInp && cityBtn) {{
      const commit = () => {{
        const v = cityInp.value.trim();
        if (v) pushSetting({{ city: v }}, 0);
      }};
      cityBtn.addEventListener('click', commit);
      cityInp.addEventListener('keydown', (e) => {{ if (e.key === 'Enter') commit(); }});
    }}

    const ghInp = panel.querySelector('#__df_p_gh');
    const ghBtn = panel.querySelector('#__df_p_gh_ok');
    if (ghInp && ghBtn) {{
      const commit = () => {{
        const v = ghInp.value.trim().replace(/^@/, '');
        if (v) pushSetting({{ github_user: v }}, 0);
      }};
      ghBtn.addEventListener('click', commit);
      ghInp.addEventListener('keydown', (e) => {{ if (e.key === 'Enter') commit(); }});
    }}

    const pLock = panel.querySelector('#__df_p_lock');
    if (pLock) pLock.addEventListener('click', () => toggleLock());
    const pFolder = panel.querySelector('#__df_p_folder');
    if (pFolder) pFolder.addEventListener('click', () => window.kagami.edit.openFolder().catch(() => {{}}));
    const pReload = panel.querySelector('#__df_p_reload');
    if (pReload) pReload.addEventListener('click', () => window.kagami.edit.reload().catch(() => {{}}));
    const pHide = panel.querySelector('#__df_p_hide');
    if (pHide) pHide.addEventListener('click', () => window.kagami.edit.hide().catch(() => {{}}));

    syncCounterZoom();
  }}

  function toggleLock() {{
    state.locked = !state.locked;
    updateHeaderUi();
    if (window.kagami && window.kagami.edit) {{
      window.kagami.edit.setLocked(state.locked).catch(() => {{}});
    }}
  }}

  bar.querySelector('#__df_eb_minus').addEventListener('click', () => setScaleLive((state.scale || 1) - 0.05, true));
  bar.querySelector('#__df_eb_plus').addEventListener('click', () => setScaleLive((state.scale || 1) + 0.05, true));
  bar.querySelector('#__df_eb_pct').addEventListener('click', () => setScaleLive(1.0, true));
  bar.querySelector('#__df_eb_lock').addEventListener('click', () => toggleLock());
  bar.querySelector('#__df_eb_hide').addEventListener('click', () => {{
    if (window.kagami && window.kagami.edit) window.kagami.edit.hide().catch(() => {{}});
  }});
  bar.querySelector('#__df_eb_mon').addEventListener('click', () => {{
    if (!state.monitors || state.monitors.length < 2) return;
    const nextIdx = ((Number(state.monitor) || 0) + 1) % state.monitors.length;
    state.monitor = nextIdx;
    updateHeaderUi();
    if (state.panelOpen) renderPanel();
    window.kagami.edit.moveMonitor(nextIdx).catch(() => {{}});
  }});
  bar.querySelector('#__df_eb_gear').addEventListener('click', () => {{
    state.panelOpen = !state.panelOpen;
    if (state.panelOpen) renderPanel();
    panel.classList.toggle('show', state.panelOpen);
    updateHeaderUi();
  }});

  // Mouse wheel scaling directly on widget in Edit Mode
  el.addEventListener('wheel', (e) => {{
    if (e.target && e.target.closest && e.target.closest('.__df_eb_panel')) return;
    e.preventDefault();
    const step = e.deltaY < 0 ? 0.05 : -0.05;
    const next = Math.round(Math.max(0.5, Math.min(1.5, (state.scale || 1) + step)) * 100) / 100;
    if (Math.abs(next - state.scale) < 0.001) return;
    state.scale = next;
    updateHeaderUi();
    if (window.kagami && window.kagami.edit) {{
      window.kagami.edit.setScale(next, false).catch(() => {{}});
      clearTimeout(scaleSaveTimer);
      scaleSaveTimer = setTimeout(() => {{
        window.kagami.edit.setScale(state.scale, true).catch(() => {{}});
      }}, 180);
    }}
  }}, {{ passive: false }});

  // Corner drag resize handle (diagonal proportional scaling)
  let draggingResize = false;
  let dragStartX = 0;
  let dragStartY = 0;
  let dragStartScale = 1.0;
  let lastDragSent = 0;

  handle.addEventListener('pointerdown', (e) => {{
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    draggingResize = true;
    dragStartX = e.screenX;
    dragStartY = e.screenY;
    dragStartScale = state.scale || 1.0;
    try {{ handle.setPointerCapture(e.pointerId); }} catch (_) {{}}
    tip.textContent = Math.round(dragStartScale * 100) + '%';
    tip.style.display = 'block';
  }});

  handle.addEventListener('pointermove', (e) => {{
    if (!draggingResize) return;
    const dx = e.screenX - dragStartX;
    const dy = e.screenY - dragStartY;
    const bw = Math.max(80, state.width || 320);
    const bh = Math.max(38, state.height || 160);
    const deltaScale = (dx * bw + dy * bh) / Math.max(1, bw * bw + bh * bh);
    const next = Math.round(Math.max(0.5, Math.min(1.5, dragStartScale + deltaScale)) * 100) / 100;
    tip.textContent = Math.round(next * 100) + '%';
    if (Math.abs(next - state.scale) < 0.01) return;
    state.scale = next;
    updateHeaderUi();
    const now = performance.now();
    if (now - lastDragSent >= 32 && window.kagami && window.kagami.edit) {{
      lastDragSent = now;
      window.kagami.edit.setScale(next, false).catch(() => {{}});
    }}
  }});

  const finishResize = (e) => {{
    if (!draggingResize) return;
    draggingResize = false;
    tip.style.display = 'none';
    try {{ handle.releasePointerCapture(e.pointerId); }} catch (_) {{}}
    if (window.kagami && window.kagami.edit) {{
      window.kagami.edit.setScale(state.scale, true).catch(() => {{}});
    }}
  }};
  handle.addEventListener('pointerup', finishResize);
  handle.addEventListener('pointercancel', finishResize);

  // Escape closes drawer first, then exits Edit Mode
  window.__dfEditKeyHandler = (e) => {{
    if (e.key !== 'Escape') return;
    if (state.panelOpen) {{
      e.preventDefault();
      state.panelOpen = false;
      panel.classList.remove('show');
      updateHeaderUi();
    }} else if (window.kagami && window.kagami.triggerAction) {{
      e.preventDefault();
      window.kagami.triggerAction('edit').catch(() => {{}});
    }}
  }};
  window.addEventListener('keydown', window.__dfEditKeyHandler, true);

  if (window.kagami && window.kagami.edit) {{
    window.kagami.edit.getState().then((st) => {{
      if (!st || typeof st !== 'object') return;
      state.id = st.id || '';
      state.name = st.name || initLabel;
      state.scale = typeof st.scale === 'number' ? st.scale : 1.0;
      state.width = typeof st.width === 'number' ? st.width : state.width;
      state.height = typeof st.height === 'number' ? st.height : state.height;
      state.locked = Boolean(st.locked);
      state.monitor = typeof st.monitor === 'number' ? st.monitor : 0;
      state.monitors = Array.isArray(st.monitors) ? st.monitors : [];
      state.settings = (st.settings && typeof st.settings === 'object') ? st.settings : {{}};
      updateHeaderUi();
      if (state.panelOpen) renderPanel();
    }}).catch(() => {{}});
  }} else {{
    updateHeaderUi();
  }}

  window.dispatchEvent(new CustomEvent('kagami:edit-mode', {{ detail: {{ active: true }} }}));
}})();"#
    )
}

fn font_apply_js(font_family: &str) -> String {
    let clean = sanitize_font_family(font_family);
    if clean.is_empty() {
        "(() => { const apply = () => { const el = document.getElementById('kagami-global-font'); if (el) el.remove(); if (document.documentElement) document.documentElement.style.removeProperty('--kg-font'); }; apply(); if (document.readyState === 'loading') window.addEventListener('DOMContentLoaded', apply, { once: true }); })();".to_string()
    } else {
        let css = format!(
            ":root {{ --kg-font: \"{clean}\", monospace; }} html, body, body *:not(svg):not(svg *) {{ font-family: \"{clean}\", \"Segoe UI Variable\", monospace !important; }}"
        );
        let css_json = serde_json::to_string(&css).unwrap_or_else(|_| "\"\"".to_string());
        format!(
            "(() => {{ const apply = () => {{ const parent = document.head || document.documentElement; if (!parent) return; let el = document.getElementById('kagami-global-font'); if (!el) {{ el = document.createElement('style'); el.id = 'kagami-global-font'; parent.appendChild(el); }} el.textContent = {css_json}; }}; apply(); if (document.readyState === 'loading') window.addEventListener('DOMContentLoaded', apply, {{ once: true }}); }})();"
        )
    }
}

fn scale_apply_js(scale: f64) -> String {
    let s = if scale.is_finite() {
        scale.clamp(0.5, 1.5)
    } else {
        1.0
    };
    let val = if (s - 1.0).abs() < 0.005 {
        String::new()
    } else {
        format!("{:.2}", s)
    };
    format!(
        "(() => {{ const apply = () => {{ if (document.documentElement) document.documentElement.style.zoom = '{val}'; }}; apply(); if (document.readyState === 'loading') window.addEventListener('DOMContentLoaded', apply, {{ once: true }}); }})();"
    )
}

#[allow(clippy::too_many_arguments)]
fn create_widget_instance(
    event_loop: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
    proxy: EventLoopProxy<UserEvent>,
    web_context: &mut WebContext,
    widgets_root: &Path,
    dir: PathBuf,
    manifest: WidgetManifest,
    active_theme: &ThemePalette,
    active_font: &str,
) -> Result<(ActiveWidget, String), String> {
    let html_path = dir.join("index.html");
    let html = fs::read_to_string(&html_path)
        .map_err(|e| format!("Failed to read {}: {}", html_path.display(), e))?;
    let html_hash = hash_str(&html);

    let (sw, sh) = manifest.scaled_size();
    let mut wb = WindowBuilder::new()
        .with_title(format!("Kagami - {}", manifest.name))
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_inner_size(LogicalSize::new(sw as f64, sh as f64))
        .with_position(PhysicalPosition::new(manifest.x, manifest.y));

    #[cfg(windows)]
    {
        wb = wb.with_skip_taskbar(true).with_undecorated_shadow(false);
    }

    let window = wb.build(event_loop).map_err(|e| e.to_string())?;
    let init_script = format!(
        "{}\n{}\n{}\n{}",
        WIDGET_BRIDGE_JS,
        theme_apply_js(active_theme),
        scale_apply_js(manifest.scale),
        font_apply_js(active_font)
    );

    let widget_id = manifest.id.clone();
    let wid_load = manifest.id.clone();
    let proxy_load = proxy.clone();
    let proto_root = widgets_root.to_path_buf();
    let url = kagami_url(&format!("/widgets/{}/index.html?v={}", manifest.id, html_hash));
    let mut wvb = WebViewBuilder::with_web_context(web_context)
        .with_transparent(true)
        .with_background_color((0, 0, 0, 0))
        // `main_only = false` makes wry 0.50 use WebView2 AddScriptToExecuteOnDocumentCreated
        // so `window.kagami` is guaranteed defined synchronously BEFORE any inline `<script>`.
        .with_initialization_script_for_main_only(&init_script, false)
        .with_custom_protocol("kagami".into(), move |_wv_id, req| {
            serve_kagami_protocol(&proto_root, req)
        })
        .with_on_page_load_handler(move |event, _url| {
            if matches!(event, PageLoadEvent::Finished) {
                let _ = proxy_load.send_event(UserEvent::WidgetPageLoaded(wid_load.clone()));
            }
        })
        .with_ipc_handler(move |req| {
            let _ = proxy.send_event(UserEvent::WidgetIpc {
                widget_id: widget_id.clone(),
                body: req.body().clone(),
            });
        });
    #[cfg(windows)]
    {
        wvb = wvb.with_additional_browser_args(WEBVIEW_LOW_RAM_ARGS);
    }
    let webview = wvb.build(&window).map_err(|e| e.to_string())?;
    // Keep WebView2's origin-level zoom locked at 1.0 so per-widget scaling never bleeds across widgets
    let _ = webview.zoom(1.0);
    set_webview_low_memory(&webview, true);

    #[cfg(windows)]
    let hwnd = {
        let h = window.hwnd();
        win_desktop::pin_window_to_desktop(h);
        h
    };
    // Widgets are strictly click-through outside Ctrl+Alt+E Edit Mode
    let _ = window.set_ignore_cursor_events(true);

    println!(
        "[kagami] Spawned widget '{}' ({}x{}) at ({}, {})",
        manifest.id, manifest.width, manifest.height, manifest.x, manifest.y
    );

    Ok((
        ActiveWidget {
            window,
            webview,
            manifest,
            dir,
            html_hash,
            #[cfg(windows)]
            hwnd,
        },
        url,
    ))
}

fn create_launcher_window(
    event_loop: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
    proxy: EventLoopProxy<UserEvent>,
    web_context: &mut WebContext,
    widgets_root: &Path,
) -> Result<(Window, WebView), String> {
    let (sw, sh) = win_desktop::primary_screen_size();
    let width = 760.0;
    let height = 620.0;
    let x = ((sw as f64 - width) / 2.0).max(40.0) as i32;
    let y = ((sh as f64 - height) / 2.0).max(40.0) as i32;

    let mut wb = WindowBuilder::new()
        .with_title("Kagami Launcher")
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_always_on_top(true)
        .with_visible(false)
        .with_inner_size(LogicalSize::new(width, height))
        .with_position(LogicalPosition::new(x, y));

    #[cfg(windows)]
    {
        wb = wb.with_skip_taskbar(true).with_undecorated_shadow(false);
    }

    let window = wb.build(event_loop).map_err(|e| e.to_string())?;

    let proto_root = widgets_root.to_path_buf();
    let url = kagami_url("/launcher/index.html");
    let mut wvb = WebViewBuilder::with_web_context(web_context)
        .with_transparent(true)
        .with_custom_protocol("kagami".into(), move |_wv_id, req| {
            serve_kagami_protocol(&proto_root, req)
        })
        .with_url(&url)
        .with_ipc_handler(move |req| {
            let _ = proxy.send_event(UserEvent::LauncherIpc {
                body: req.body().clone(),
            });
        });
    #[cfg(windows)]
    {
        wvb = wvb.with_additional_browser_args(WEBVIEW_LOW_RAM_ARGS);
    }
    let webview = wvb.build(&window).map_err(|e| e.to_string())?;

    Ok((window, webview))
}

fn create_spotlight_window(
    event_loop: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
    proxy: EventLoopProxy<UserEvent>,
    web_context: &mut WebContext,
    widgets_root: &Path,
    active_theme: &ThemePalette,
    active_font: &str,
) -> Result<(Window, WebView), String> {
    let (sw, sh) = win_desktop::primary_screen_size();
    let width = 660.0;
    let height = 468.0;
    let x = ((sw as f64 - width) / 2.0).max(40.0) as i32;
    let y = ((sh as f64) * 0.22).max(60.0) as i32;

    let mut wb = WindowBuilder::new()
        .with_title("Kagami App-Launcher")
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_always_on_top(true)
        .with_visible(false)
        .with_inner_size(LogicalSize::new(width, height))
        .with_position(PhysicalPosition::new(x, y));

    #[cfg(windows)]
    {
        wb = wb.with_skip_taskbar(true).with_undecorated_shadow(false);
    }

    let window = wb.build(event_loop).map_err(|e| e.to_string())?;

    #[cfg(windows)]
    {
        win_desktop::enable_glass_blur(window.hwnd());
        win_desktop::set_glass_blur_tone(window.hwnd(), theme::is_light_palette(active_theme));
    }

    let init_theme = format!(
        "{}\n{}",
        theme_apply_js(active_theme),
        font_apply_js(active_font)
    );
    let proto_root = widgets_root.to_path_buf();
    let url = kagami_url("/spotlight/index.html");
    let mut wvb = WebViewBuilder::with_web_context(web_context)
        .with_transparent(true)
        .with_background_color((0, 0, 0, 0))
        .with_initialization_script_for_main_only(&init_theme, false)
        .with_custom_protocol("kagami".into(), move |_wv_id, req| {
            serve_kagami_protocol(&proto_root, req)
        })
        .with_url(&url)
        .with_ipc_handler(move |req| {
            let _ = proxy.send_event(UserEvent::SpotlightIpc {
                body: req.body().clone(),
            });
        });
    #[cfg(windows)]
    {
        wvb = wvb.with_additional_browser_args(WEBVIEW_LOW_RAM_ARGS);
    }
    let webview = wvb.build(&window).map_err(|e| e.to_string())?;
    set_webview_low_memory(&webview, true);

    Ok((window, webview))
}

fn create_osd_window(
    event_loop: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
    web_context: &mut WebContext,
    widgets_root: &Path,
    active_theme: &ThemePalette,
    active_font: &str,
) -> Result<(Window, WebView), String> {
    let mut builder = WindowBuilder::new()
        .with_title("Kagami OSD")
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_always_on_top(true)
        .with_visible(false)
        .with_inner_size(LogicalSize::new(304.0, 64.0));

    #[cfg(windows)]
    {
        builder = builder
            .with_skip_taskbar(true)
            .with_undecorated_shadow(false);
    }

    let window = builder.build(event_loop).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    {
        let hwnd = window.hwnd();
        win_desktop::configure_osd_window(hwnd, theme::is_light_palette(active_theme));
    }

    let init_theme = format!(
        "{}\n{}",
        theme_apply_js(active_theme),
        font_apply_js(active_font)
    );
    let proto_root = widgets_root.to_path_buf();
    let url = kagami_url("/osd/index.html");
    let mut wvb = WebViewBuilder::with_web_context(web_context)
        .with_transparent(true)
        .with_background_color((0, 0, 0, 0))
        .with_initialization_script_for_main_only(&init_theme, false)
        .with_custom_protocol("kagami".into(), move |_wv_id, req| {
            serve_kagami_protocol(&proto_root, req)
        })
        .with_url(&url);
    #[cfg(windows)]
    {
        wvb = wvb.with_additional_browser_args(WEBVIEW_LOW_RAM_ARGS);
    }
    let webview = wvb.build(&window).map_err(|e| e.to_string())?;
    set_webview_low_memory(&webview, true);
    Ok((window, webview))
}

fn format_spotlight_resolve(req_id: u64, ok: bool, payload: &Value) -> String {
    let encoded = serde_json::to_string(payload).unwrap_or_else(|_| "null".to_string());
    format!(
        "window.__spotlightResolve && window.__spotlightResolve({}, {}, {});",
        req_id,
        if ok { "true" } else { "false" },
        encoded
    )
}

#[allow(clippy::too_many_arguments)]
fn sync_widgets(
    event_loop: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
    proxy: &EventLoopProxy<UserEvent>,
    web_context: &mut WebContext,
    widgets_root: &Path,
    active_theme: &ThemePalette,
    active_font: &str,
    active: &mut HashMap<String, ActiveWidget>,
    window_to_widget: &mut HashMap<WindowId, String>,
) {
    let discovered = discover_widgets(widgets_root);
    let mut wanted: HashMap<String, (PathBuf, WidgetManifest)> = HashMap::new();
    for (dir, manifest) in discovered {
        if manifest.enabled {
            wanted.insert(manifest.id.clone(), (dir, manifest));
        }
    }

    // Remove disabled or deleted widgets
    let existing_ids: Vec<String> = active.keys().cloned().collect();
    for id in existing_ids {
        if !wanted.contains_key(&id)
            && let Some(removed) = active.remove(&id) {
                window_to_widget.remove(&removed.window.id());
            }
    }

    let mut wp_cache: HashMap<usize, Option<image::RgbaImage>> = HashMap::new();
    let mut pending_loads: Vec<(String, String)> = Vec::new();
    // Add new or update existing widgets
    for (id, (dir, manifest)) in wanted {
        if let Some(w) = active.get_mut(&id) {
            let moved = w.manifest.x != manifest.x || w.manifest.y != manifest.y;
            let resized = w.manifest.width != manifest.width
                || w.manifest.height != manifest.height
                || (w.manifest.scale - manifest.scale).abs() > 0.001;
            if moved {
                w.window
                    .set_outer_position(PhysicalPosition::new(manifest.x, manifest.y));
            }
            if resized {
                let (sw, sh) = manifest.scaled_size();
                w.window.set_inner_size(LogicalSize::new(sw as f64, sh as f64));
                let _ = w.webview.evaluate_script(&scale_apply_js(manifest.scale));
            }
            if moved || resized {
                if active_theme.id == "wallpaper" {
                    let (sw, sh) = manifest.scaled_size();
                    let mon = win_desktop::monitor_for_rect(manifest.x, manifest.y, sw, sh);
                    let eff = resolve_widget_palette(
                        active_theme,
                        &id,
                        manifest.x,
                        manifest.y,
                        sw,
                        sh,
                        &mon,
                        &mut wp_cache,
                    );
                    let _ = w.webview.evaluate_script(&theme_apply_js(&eff));
                }
                if id == "clock-glass" {
                    let js = format!(
                        "window.dispatchEvent(new CustomEvent('kagami:moved', {{ detail: {{ x: {}, y: {} }} }}));",
                        manifest.x, manifest.y
                    );
                    let _ = w.webview.evaluate_script(&js);
                }
            }
            if let Ok(html) = fs::read_to_string(dir.join("index.html")) {
                let new_hash = hash_str(&html);
                if new_hash != w.html_hash {
                    let url = kagami_url(&format!("/widgets/{}/index.html?v={}", id, new_hash));
                    let _ = w.webview.load_url(&url);
                    w.html_hash = new_hash;
                }
            }
            w.manifest = manifest;
            w.dir = dir;
        } else {
            let mon = win_desktop::monitor_for_rect(
                manifest.x,
                manifest.y,
                manifest.width,
                manifest.height,
            );
            let eff = resolve_widget_palette(
                active_theme,
                &id,
                manifest.x,
                manifest.y,
                manifest.width,
                manifest.height,
                &mon,
                &mut wp_cache,
            );
            match create_widget_instance(
                event_loop,
                proxy.clone(),
                web_context,
                widgets_root,
                dir,
                manifest,
                &eff,
                active_font,
            ) {
                Ok((instance, url)) => {
                    window_to_widget.insert(instance.window.id(), id.clone());
                    active.insert(id.clone(), instance);
                    pending_loads.push((id, url));
                }
                Err(err) => eprintln!("[kagami] failed to spawn widget '{}': {}", id, err),
            }
        }
    }

    // Navigate newly spawned widgets AFTER all instances are registered in `active`
    // so early startup IPC messages are never dropped while sibling WebViews initialize.
    for (id, url) in pending_loads {
        if let Some(w) = active.get(&id) {
            let _ = w.webview.load_url(&url);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn resolve_widget_palette(
    base: &ThemePalette,
    widget_id: &str,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    mon: &win_desktop::MonitorRect,
    wp_cache: &mut HashMap<usize, Option<image::RgbaImage>>,
) -> ThemePalette {
    // Full-width depth clock intentionally sits behind the center subject, so use the
    // perimeter-weighted global wallpaper theme; all other widgets adapt to their exact local rect.
    if base.id != "wallpaper" || widget_id == "clock-glass" {
        return base.clone();
    }
    let thumb = wp_cache
        .entry(mon.index)
        .or_insert_with(|| theme::load_wallpaper_thumbnail_for_monitor(mon));
    if let Some(img) = thumb.as_ref() {
        theme::adapt_palette_for_widget_rect(base, img, mon.x, mon.y, mon.width, mon.height, x, y, w, h)
    } else {
        base.clone()
    }
}

fn broadcast_theme(active: &HashMap<String, ActiveWidget>, palette: &ThemePalette) {
    let mut wp_cache: HashMap<usize, Option<image::RgbaImage>> = HashMap::new();
    for (id, w) in active {
        #[cfg(windows)]
        let mon = win_desktop::monitor_for_hwnd(w.hwnd);
        #[cfg(not(windows))]
        let mon = win_desktop::monitor_for_rect(w.manifest.x, w.manifest.y, w.manifest.width, w.manifest.height);
        let pos = w
            .window
            .outer_position()
            .unwrap_or(PhysicalPosition::new(w.manifest.x, w.manifest.y));
        let size = w.window.inner_size();
        let eff = resolve_widget_palette(
            palette,
            id,
            pos.x,
            pos.y,
            size.width.max(w.manifest.width),
            size.height.max(w.manifest.height),
            &mon,
            &mut wp_cache,
        );
        let js = theme_apply_js(&eff);
        let _ = w.webview.evaluate_script(&js);
    }
}

fn format_launcher_resolve(req_id: u64, ok: bool, payload: &Value) -> String {
    let encoded = serde_json::to_string(payload).unwrap_or_else(|_| "null".to_string());
    format!(
        "window.__launcherResolve && window.__launcherResolve({}, {}, {});",
        req_id,
        if ok { "true" } else { "false" },
        encoded
    )
}

fn main() {
    let Some(_single_instance) = win_desktop::acquire_single_instance() else {
        return;
    };
    let app_root = resolve_app_root();
    diagnostics::init_logging_and_panic_hook(app_root.clone());
    let widgets_root = app_root.join("widgets");
    let _ = fs::create_dir_all(&widgets_root);
    if let Some(report) = steam::sync_configured_workshop_on_startup(&widgets_root) {
        let scanned = report.scanned_items.to_string();
        let imported = report.imported_widgets.len().to_string();
        let skipped = report.skipped_bundles.to_string();
        let errors = report.errors.len().to_string();
        diagnostics::log_event(
            "INFO",
            "STEAM_WORKSHOP_SYNC",
            "steam",
            "Synced Steam Workshop packages",
            &[
                ("scanned", &scanned),
                ("imported", &imported),
                ("skipped_bundles", &skipped),
                ("errors", &errors),
            ],
        );
    }

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    // Shared app config (auto-migrated at startup), system stats, media (SMTC), audio FFT (WASAPI loopback), depth mask, and app index
    let mut initial_cfg = AppConfig::load(&app_root);
    migrate::run_startup_migrations(&app_root, &mut initial_cfg);
    let app_config = Arc::new(Mutex::new(initial_cfg));
    let sys_collector: SharedSystemCollector = Arc::new(Mutex::new(SystemCollector::new()));
    let media_service: SharedMediaService = {
        let proxy_media = proxy.clone();
        MediaService::start_with_notify(move |snap| {
            let _ = proxy_media.send_event(UserEvent::MediaChanged(snap));
        })
    };
    let audio_service: SharedAudioService = AudioService::start();
    let depth_service: SharedDepthService = Arc::new(Mutex::new(DepthService::new(&app_root)));
    let app_index: SharedAppIndex = Arc::new(Mutex::new(AppIndex::load(&app_root)));
    AppIndex::hydrate_icons_async(app_index.clone());

    // RAII guards ensure taskbar, peeked windows, and translucent app windows are always restored on exit
    let _taskbar_guard = win_desktop::TaskbarGuard;
    let _peek_guard = win_desktop::PeekGuard;
    let _opacity_guard = window_opacity::WindowOpacityGuard;
    {
        let cfg = app_config.lock().unwrap().clone();
        if cfg.hide_taskbar {
            win_desktop::set_taskbar_visible(false);
        }
        window_opacity::update_rules(cfg.window_opacity_enabled, cfg.window_opacity_rules);
    }
    window_opacity::start_watcher();
    win_desktop::start_taskbar_watchdog();
    win_desktop::start_clipboard_watcher();
    win_desktop::set_osd_enabled(app_config.lock().unwrap().osd_enabled);
    {
        let proxy_osd = proxy.clone();
        win_desktop::set_osd_key_handler(move |ev| match ev {
            win_desktop::OsdKeyEvent::VolumeStep(delta) => {
                if let Some((vol, muted)) = win_desktop::step_master_volume(delta) {
                    let _ = proxy_osd.send_event(UserEvent::ShowOsd(osd::OsdPayload::volume(
                        vol, muted,
                    )));
                }
            }
            win_desktop::OsdKeyEvent::ToggleMute => {
                if let Some((vol, muted)) = win_desktop::toggle_master_mute() {
                    let _ = proxy_osd.send_event(UserEvent::ShowOsd(osd::OsdPayload::volume(
                        vol, muted,
                    )));
                }
            }
            win_desktop::OsdKeyEvent::CapsLock(on) => {
                let _ = proxy_osd.send_event(UserEvent::ShowOsd(osd::OsdPayload::capslock(on)));
            }
            win_desktop::OsdKeyEvent::Media(kind) => {
                let _ = proxy_osd.send_event(UserEvent::ShowOsd(osd::OsdPayload::media(kind)));
            }
        });
    }
    {
        let proxy_vol = proxy.clone();
        win_desktop::start_external_volume_watcher(move |vol, muted| {
            let _ = proxy_vol.send_event(UserEvent::ShowOsd(osd::OsdPayload::volume(vol, muted)));
        });
    }
    {
        let proxy_open = proxy.clone();
        win_desktop::start_f24_win_chord_hook(move || {
            let _ = proxy_open.send_event(UserEvent::OpenSpotlight);
        });
    }

    // Register WM_EXITSIZEMOVE callback for crisp grid snapping on drag release
    {
        let proxy_drag = proxy.clone();
        win_desktop::set_on_drag_end(move |hwnd| {
            let _ = proxy_drag.send_event(UserEvent::DragEnded(hwnd));
        });
    }

    // Tray icon + menu
    let tray_menu = Menu::new();
    let item_spotlight = MenuItem::new("App-Launcher (Win / Alt+Space)", true, None);
    let item_peek = MenuItem::new("Desktop-Peek (Alt+D)", true, None);
    let item_quake = MenuItem::new("Quake-Terminal (Alt+Enter)", true, None);
    let item_edit = MenuItem::new("Edit-Modus umschalten (Ctrl+Alt+E)", true, None);
    let item_launcher = MenuItem::new("Kagami Studio & Design (Ctrl+Alt+W)", true, None);
    let item_taskbar = MenuItem::new("Windows-Taskbar ein-/ausblenden", true, None);
    let item_reload = MenuItem::new("Alle Widgets neu laden", true, None);
    let item_update = MenuItem::new(
        format!("Kagami v{} · Nach Updates suchen", env!("CARGO_PKG_VERSION")),
        true,
        None,
    );
    let item_quit = MenuItem::new("Beenden (Taskbar wiederherstellen)", true, None);
    let id_spotlight = item_spotlight.id().clone();
    let id_peek = item_peek.id().clone();
    let id_quake = item_quake.id().clone();
    let id_edit = item_edit.id().clone();
    let id_launcher = item_launcher.id().clone();
    let id_taskbar = item_taskbar.id().clone();
    let id_reload = item_reload.id().clone();
    let id_update = item_update.id().clone();
    let id_quit = item_quit.id().clone();
    let _ = tray_menu.append(&item_spotlight);
    let _ = tray_menu.append(&item_peek);
    let _ = tray_menu.append(&item_quake);
    let _ = tray_menu.append(&item_edit);
    let _ = tray_menu.append(&item_launcher);
    let _ = tray_menu.append(&item_taskbar);
    let _ = tray_menu.append(&item_reload);
    let _ = tray_menu.append(&item_update);
    let _ = tray_menu.append(&item_quit);

    let _tray_icon = TrayIconBuilder::new()
        .with_tooltip("Kagami – Spotlight (Alt+Space) · Quake (Alt+Enter) · Peek (Alt+D)")
        .with_menu(Box::new(tray_menu))
        .with_icon(build_tray_icon())
        .build()
        .expect("Failed to create system tray icon");

    {
        let proxy_menu = proxy.clone();
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            if event.id == id_spotlight {
                let _ = proxy_menu.send_event(UserEvent::ToggleSpotlight);
            } else if event.id == id_peek {
                let _ = proxy_menu.send_event(UserEvent::TogglePeek);
            } else if event.id == id_quake {
                let _ = proxy_menu.send_event(UserEvent::ToggleQuakeTerminal);
            } else if event.id == id_edit {
                let _ = proxy_menu.send_event(UserEvent::ToggleEditMode);
            } else if event.id == id_launcher {
                let _ = proxy_menu.send_event(UserEvent::ToggleLauncher);
            } else if event.id == id_taskbar {
                let _ = proxy_menu.send_event(UserEvent::ToggleTaskbar);
            } else if event.id == id_reload {
                let _ = proxy_menu.send_event(UserEvent::ReloadAllWidgets);
            } else if event.id == id_update {
                let _ = proxy_menu.send_event(UserEvent::TriggerUpdateAction);
            } else if event.id == id_quit {
                let _ = proxy_menu.send_event(UserEvent::Quit);
            }
        }));
    }

    {
        let proxy_tray = proxy.clone();
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if let TrayIconEvent::DoubleClick { .. } = event {
                let _ = proxy_tray.send_event(UserEvent::ToggleLauncher);
            }
        }));
    }

    // Global Hotkeys: Ctrl+Alt+W (Studio), Alt+Space (Spotlight), Alt+D (Desktop-Peek)
    // Dynamic F24 hotkey: registered ONLY while Spotlight is open (for 100% reliable kernel-level close),
    // unregistered while Spotlight is closed so the F24 chord hook handles Win solo + Win+<key> shortcuts.
    let hotkey_manager = GlobalHotKeyManager::new().ok();
    let launcher_hotkey = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyW);
    let edit_mode_hotkey = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyE);
    let spotlight_hotkey = HotKey::new(Some(Modifiers::ALT), Code::Space);
    let spotlight_fallback_hotkey =
        HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::Space);
    let spotlight_f24_close_hotkey = HotKey::new(None, Code::F24);
    let peek_hotkey = HotKey::new(Some(Modifiers::ALT), Code::KeyD);
    let peek_fallback_hotkey = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyD);
    let quake_hotkey = HotKey::new(Some(Modifiers::ALT), Code::Enter);
    let mut active_spotlight_hk_id = spotlight_hotkey.id();
    let f24_close_hk_id = spotlight_f24_close_hotkey.id();
    let mut f24_close_registered = false;
    let mut active_peek_hk_id = peek_hotkey.id();
    let quake_hk_id = quake_hotkey.id();
    if let Some(ref mgr) = hotkey_manager {
        if let Err(e) = mgr.register(launcher_hotkey) {
            eprintln!("[kagami] could not register Ctrl+Alt+W hotkey: {}", e);
        }
        if let Err(e) = mgr.register(edit_mode_hotkey) {
            eprintln!("[kagami] could not register Ctrl+Alt+E hotkey: {}", e);
        }
        if let Err(e) = mgr.register(quake_hotkey) {
            eprintln!("[kagami] could not register Alt+Enter quake hotkey: {}", e);
        }
        if let Err(e) = mgr.register(spotlight_hotkey) {
            eprintln!(
                "[kagami] could not register Alt+Space hotkey ({}), trying Ctrl+Alt+Space...",
                e
            );
            if let Err(e2) = mgr.register(spotlight_fallback_hotkey) {
                eprintln!("[kagami] could not register Ctrl+Alt+Space hotkey: {}", e2);
            } else {
                active_spotlight_hk_id = spotlight_fallback_hotkey.id();
            }
        }
        if let Err(e) = mgr.register(peek_hotkey) {
            eprintln!(
                "[kagami] could not register Alt+D hotkey ({}), trying Ctrl+Alt+D...",
                e
            );
            if let Err(e2) = mgr.register(peek_fallback_hotkey) {
                eprintln!("[kagami] could not register Ctrl+Alt+D hotkey: {}", e2);
            } else {
                active_peek_hk_id = peek_fallback_hotkey.id();
            }
        }
    }
    {
        let proxy_hk = proxy.clone();
        let hk_id = launcher_hotkey.id();
        let edit_hk_id = edit_mode_hotkey.id();
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.state != HotKeyState::Pressed {
                return;
            }
            if event.id == hk_id {
                let _ = proxy_hk.send_event(UserEvent::ToggleLauncher);
            } else if event.id == edit_hk_id {
                let _ = proxy_hk.send_event(UserEvent::ToggleEditMode);
            } else if event.id == active_spotlight_hk_id {
                let _ = proxy_hk.send_event(UserEvent::ToggleSpotlight);
            } else if event.id == f24_close_hk_id {
                let _ = proxy_hk.send_event(UserEvent::CloseSpotlight);
            } else if event.id == active_peek_hk_id {
                let _ = proxy_hk.send_event(UserEvent::TogglePeek);
            } else if event.id == quake_hk_id {
                let _ = proxy_hk.send_event(UserEvent::ToggleQuakeTerminal);
            }
        }));
    }

    // Hot-Reload file watcher on widgets/
    let _watcher = {
        let proxy_watch = proxy.clone();
        watcher::start_widgets_watcher(widgets_root.clone(), move || {
            let _ = proxy_watch.send_event(UserEvent::SyncWidgets);
        })
        .ok()
    };

    // Shared WebView2 WebContext so all widgets + Spotlight share one low-RAM browser/renderer
    let mut web_context = WebContext::new(Some(app_root.join("kagami.exe.WebView2")));

    // Studio Launcher is created lazily on first Ctrl+Alt+W to save ~65 MB RAM at startup
    let mut launcher_instance: Option<(Window, WebView)> = None;
    let mut launcher_visible = false;

    let (initial_palette, initial_font) = {
        let cfg = app_config.lock().unwrap();
        (resolve_theme(&cfg.theme), cfg.font_family.clone())
    };
    browser_sync::start_local_newtab_server(app_root.clone());
    {
        let cfg = app_config.lock().unwrap().clone();
        theme::sync_external_themes(&app_root, &initial_palette, &cfg.font_family, &cfg.sync);
    }
    let (spotlight_window, spotlight_webview) = create_spotlight_window(
        &event_loop,
        proxy.clone(),
        &mut web_context,
        &widgets_root,
        &initial_palette,
        &initial_font,
    )
    .expect("Failed to create spotlight");
    let spotlight_win_id = spotlight_window.id();
    let mut spotlight_visible = false;
    let mut spotlight_opened_at = std::time::Instant::now();
    let mut spotlight_closed_by_blur_at: Option<std::time::Instant> = None;
    let mut spotlight_prev_fg: isize = 0;

    let (osd_window, osd_webview) = create_osd_window(
        &event_loop,
        &mut web_context,
        &widgets_root,
        &initial_palette,
        &initial_font,
    )
    .expect("Failed to create Kagami OSD window");
    let osd_gen = Arc::new(AtomicU64::new(0));

    // Active widgets state
    let mut active_widgets: HashMap<String, ActiveWidget> = HashMap::new();
    let mut window_to_widget: HashMap<WindowId, String> = HashMap::new();
    let mut reload_nonce: u64 = 1;
    let mut edit_mode = false;
    let mut monitor_occluded: HashMap<usize, bool> = HashMap::new();

    // Event-driven occlusion hook (SetWinEventHook) + zero-CPU wallpaper watcher (RegNotifyChangeKeyValue)
    {
        let proxy_occ = proxy.clone();
        win_desktop::start_occlusion_hook(move |occ| {
            let _ = proxy_occ.send_event(UserEvent::MonitorOcclusionChanged(occ));
        });
    }
    {
        let proxy_wp = proxy.clone();
        win_desktop::start_wallpaper_watcher(move || {
            let _ = proxy_wp.send_event(UserEvent::WallpaperChanged);
        });
    }
    // Native wall-clock minute notifier: immune to WebView2 background throttling and
    // automatically recovers within <=5s after Windows sleep/hibernation or clock sync.
    {
        let proxy_clock = proxy.clone();
        std::thread::spawn(move || {
            let now_ms = || {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis())
                    .unwrap_or(0)
            };
            let mut last_minute = now_ms() / 60_000;
            loop {
                let wait_ms = next_clock_tick_delay_ms(now_ms());
                std::thread::sleep(std::time::Duration::from_millis(wait_ms));
                let cur_minute = now_ms() / 60_000;
                if cur_minute != last_minute {
                    last_minute = cur_minute;
                    if proxy_clock.send_event(UserEvent::ClockMinuteTick).is_err() {
                        break;
                    }
                }
            }
        });
    }

    // Apply any matching local wallpaper profile before entering the event loop,
    // then spawn widgets on `StartCause::Init` so the event loop is active for every startup IPC.
    {
        let should_auto = app_config.lock().unwrap().auto_wallpaper_profiles;
        if should_auto
            && let Some(wp_id) = profiles::current_wallpaper_id()
                && let Some(prof) = profiles::load_profile(&app_root, &wp_id) {
                    let mut cfg = app_config.lock().unwrap();
                    let _ = profiles::apply_profile_to_disk(&app_root, &widgets_root, &mut cfg, &prof);
                }
    }

    println!("[kagami] Running! Press Ctrl+Alt+W or double-click the tray icon to open Kagami.");
    let mut initial_widgets_spawned = false;
    let mut pending_release: Option<widget_sdk::ReleaseInfo> = None;
    let mut update_in_progress = false;

    event_loop.run(move |event, event_loop_target, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::NewEvents(StartCause::Init) if !initial_widgets_spawned => {
                initial_widgets_spawned = true;
                let (palette, font) = {
                    let cfg = app_config.lock().unwrap();
                    (resolve_theme(&cfg.theme), cfg.font_family.clone())
                };
                sync_widgets(
                    event_loop_target,
                    &proxy,
                    &mut web_context,
                    &widgets_root,
                    &palette,
                    &font,
                    &mut active_widgets,
                    &mut window_to_widget,
                );
                // Reclaim one-time startup pages (wallpaper sampling, font scan) after widgets settle,
                // then perform one passive non-blocking GitHub Release check.
                let proxy_upd = proxy.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(5));
                    win_desktop::trim_working_set();
                    std::thread::sleep(std::time::Duration::from_secs(3));
                    let info = widget_sdk::check_latest_github_release(env!("CARGO_PKG_VERSION"));
                    if info.is_some() {
                        let _ = proxy_upd.send_event(UserEvent::UpdateCheckCompleted {
                            info,
                            manual: false,
                        });
                    }
                });
            }
            Event::UserEvent(UserEvent::Quit) => {
                win_desktop::restore_desktop_peek();
                win_desktop::set_taskbar_visible(true);
                *control_flow = ControlFlow::Exit;
            }
            Event::LoopDestroyed => {
                win_desktop::set_windows_volume_osd_suppressed(false);
                win_desktop::restore_desktop_peek();
                win_desktop::set_taskbar_visible(true);
            }
            Event::UserEvent(UserEvent::TogglePeek) => {
                let _ = win_desktop::toggle_desktop_peek();
                let next_occ = win_desktop::monitor_occlusion_map();
                let _ = proxy.send_event(UserEvent::MonitorOcclusionChanged(next_occ));
            }
            Event::UserEvent(UserEvent::ToggleQuakeTerminal) => {
                let _ = win_desktop::toggle_quake_terminal();
            }
            Event::UserEvent(UserEvent::ShowOsd(payload)) => {
                if !app_config.lock().unwrap().osd_enabled {
                    return;
                }
                win_desktop::suppress_windows_volume_osd_burst();
                let g = osd_gen.fetch_add(1, Ordering::SeqCst) + 1;
                let sf = osd_window.scale_factor();
                let w_px = (304.0 * sf).round() as i32;
                let h_px = (64.0 * sf).round() as i32;
                #[cfg(windows)]
                win_desktop::show_osd_window_no_activate(osd_window.hwnd(), w_px, h_px);
                let _ = osd_webview.evaluate_script(&payload.to_js_call());
                let proxy_hide = proxy.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(1650));
                    let _ = proxy_hide.send_event(UserEvent::HideOsd(g));
                });
            }
            Event::UserEvent(UserEvent::HideOsd(g)) => {
                if osd_gen.load(Ordering::SeqCst) == g {
                    let _ = osd_webview.evaluate_script("window.hideOsd && window.hideOsd();");
                    let proxy_win = proxy.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_millis(180));
                        let _ = proxy_win.send_event(UserEvent::HideOsdWindow(g));
                    });
                }
            }
            Event::UserEvent(UserEvent::HideOsdWindow(g)) => {
                if osd_gen.load(Ordering::SeqCst) == g {
                    #[cfg(windows)]
                    win_desktop::hide_window_now(osd_window.hwnd());
                }
            }
            Event::UserEvent(UserEvent::TriggerUpdateAction) => {
                if update_in_progress {
                    let _ = proxy.send_event(UserEvent::ShowOsd(osd::OsdPayload::update_status(
                        "KAGAMI UPDATE",
                        "LÄDT BEREITS…",
                        Some(50),
                    )));
                    return;
                }
                if let Some(ref rel) = pending_release
                    && let Some(ref asset_url) = rel.asset_url {
                        update_in_progress = true;
                        let url = asset_url.clone();
                        let tag = rel.tag.clone();
                        let sha = rel.asset_sha256.clone();
                        let root = app_root.clone();
                        let proxy_bg = proxy.clone();
                        let _ = proxy.send_event(UserEvent::ShowOsd(
                            osd::OsdPayload::update_status(
                                "KAGAMI UPDATE",
                                &format!("{} LÄDT…", tag),
                                Some(45),
                            ),
                        ));
                        std::thread::spawn(move || {
                            let res = widget_sdk::download_and_stage_update(
                                &root,
                                &url,
                                &tag,
                                sha.as_deref(),
                            )
                            .map(|_| tag);
                            let _ = proxy_bg.send_event(UserEvent::UpdateStageFinished(res));
                        });
                        return;
                    }
                let _ = proxy.send_event(UserEvent::ShowOsd(osd::OsdPayload::update_status(
                    "KAGAMI UPDATE",
                    "PRÜFE GITHUB…",
                    None,
                )));
                let proxy_bg = proxy.clone();
                std::thread::spawn(move || {
                    let info = widget_sdk::check_latest_github_release(env!("CARGO_PKG_VERSION"));
                    let _ = proxy_bg.send_event(UserEvent::UpdateCheckCompleted {
                        info,
                        manual: true,
                    });
                });
            }
            Event::UserEvent(UserEvent::UpdateCheckCompleted { info, manual }) => {
                match info {
                    Some(rel) => {
                        item_update.set_text(format!("⬆ Update {} jetzt installieren", rel.tag));
                        if let Some((_, ref lwv)) = launcher_instance {
                            let u_json = json!({
                                "available": true,
                                "tag": rel.tag,
                                "url": rel.html_url,
                                "asset_url": rel.asset_url,
                                "asset_sha256": rel.asset_sha256,
                                "current": env!("CARGO_PKG_VERSION"),
                            });
                            let js = format!(
                                "window.onUpdateFound && window.onUpdateFound({});",
                                u_json
                            );
                            let _ = lwv.evaluate_script(&js);
                        }
                        pending_release = Some(rel.clone());
                        if manual && rel.asset_url.is_some() {
                            let _ = proxy.send_event(UserEvent::TriggerUpdateAction);
                        } else if manual {
                            let _ = apps::open_external_target(&rel.html_url);
                        } else {
                            let _ = proxy.send_event(UserEvent::ShowOsd(
                                osd::OsdPayload::update_status(
                                    "KAGAMI UPDATE",
                                    &format!("{} BEREIT", rel.tag),
                                    None,
                                ),
                            ));
                        }
                    }
                    None => {
                        if manual {
                            let _ = proxy.send_event(UserEvent::ShowOsd(
                                osd::OsdPayload::update_status(
                                    "KAGAMI",
                                    &format!("v{} AKTUELL", env!("CARGO_PKG_VERSION")),
                                    None,
                                ),
                            ));
                        }
                    }
                }
            }
            Event::UserEvent(UserEvent::UpdateStageFinished(res)) => {
                match res {
                    Ok(tag) => {
                        let _ = proxy.send_event(UserEvent::ShowOsd(
                            osd::OsdPayload::update_status(
                                "KAGAMI UPDATE",
                                &format!("{} STARTET…", tag),
                                Some(100),
                            ),
                        ));
                        let proxy_quit = proxy.clone();
                        std::thread::spawn(move || {
                            std::thread::sleep(std::time::Duration::from_millis(400));
                            let _ = proxy_quit.send_event(UserEvent::Quit);
                        });
                    }
                    Err(err) => {
                        update_in_progress = false;
                        eprintln!("[kagami] update failed: {}", err);
                        let _ = proxy.send_event(UserEvent::ShowOsd(
                            osd::OsdPayload::update_status("UPDATE FEHLER", "SIEHE STUDIO", None),
                        ));
                    }
                }
            }
            Event::UserEvent(UserEvent::ApplyImportedRice {
                req_id,
                result,
                new_cfg,
            }) => {
                match result {
                    Ok(imp) => {
                        {
                            let mut cfg = app_config.lock().unwrap();
                            *cfg = new_cfg.clone();
                            let _ = cfg.save(&app_root);
                        }
                        win_desktop::set_osd_enabled(new_cfg.osd_enabled);
                        win_desktop::set_taskbar_visible(!new_cfg.hide_taskbar);
                        window_opacity::update_rules(
                            new_cfg.window_opacity_enabled,
                            new_cfg.window_opacity_rules.clone(),
                        );
                        let palette = resolve_theme(&new_cfg.theme);
                        sync_widgets(
                            event_loop_target,
                            &proxy,
                            &mut web_context,
                            &widgets_root,
                            &palette,
                            &new_cfg.font_family,
                            &mut active_widgets,
                            &mut window_to_widget,
                        );
                        broadcast_theme(&active_widgets, &palette);
                        let tjs = theme_apply_js(&palette);
                        let fjs = font_apply_js(&new_cfg.font_family);
                        let _ = spotlight_webview.evaluate_script(&tjs);
                        let _ = spotlight_webview.evaluate_script(&fjs);
                        let _ = osd_webview.evaluate_script(&tjs);
                        let _ = osd_webview.evaluate_script(&fjs);
                        #[cfg(windows)]
                        {
                            let is_light = theme::is_light_palette(&palette);
                            win_desktop::set_glass_blur_tone(spotlight_window.hwnd(), is_light);
                            win_desktop::set_glass_blur_tone(osd_window.hwnd(), is_light);
                        }
                        theme::sync_external_themes(
                            &app_root,
                            &palette,
                            &new_cfg.font_family,
                            &new_cfg.sync,
                        );
                        for w in active_widgets.values() {
                            let _ = w.webview.evaluate_script(&fjs);
                        }
                        for (wid, data_map) in &imp.widget_data_pushes {
                            if let Some(w) = active_widgets.get(wid) {
                                let encoded = serde_json::to_string(data_map)
                                    .unwrap_or_else(|_| "{}".to_string());
                                let push_js = format!(
                                    "window.dispatchEvent(new CustomEvent('kagami:widget-settings', {{ detail: {} }}));",
                                    encoded
                                );
                                let _ = w.webview.evaluate_script(&push_js);
                            }
                        }
                        if let Some((_, ref lwv)) = launcher_instance {
                            let js = format_launcher_resolve(req_id, true, &json!(imp));
                            let _ = lwv.evaluate_script(&js);
                        }
                    }
                    Err(e) => {
                        if let Some((_, ref lwv)) = launcher_instance {
                            let js = format_launcher_resolve(req_id, false, &json!(e));
                            let _ = lwv.evaluate_script(&js);
                        }
                    }
                }
            }
            Event::UserEvent(UserEvent::ToggleEditMode) => {
                edit_mode = !edit_mode;
                for w in active_widgets.values() {
                    let _ = w.window.set_ignore_cursor_events(!edit_mode);
                    let _ = w
                        .webview
                        .evaluate_script(&edit_mode_apply_js(edit_mode, &w.manifest.name));
                }
                if launcher_visible
                    && let Some((_, ref lwv)) = launcher_instance {
                        let _ = lwv.evaluate_script("loadDesign && loadDesign();");
                    }
            }
            Event::UserEvent(UserEvent::MonitorOcclusionChanged(next_occ)) => {
                for w in active_widgets.values() {
                    #[cfg(windows)]
                    let mon_idx = win_desktop::monitor_for_hwnd(w.hwnd).index;
                    #[cfg(not(windows))]
                    let mon_idx = w.manifest.monitor.unwrap_or(0);
                    let was_occ = *monitor_occluded.get(&mon_idx).unwrap_or(&false);
                    let is_occ = *next_occ.get(&mon_idx).unwrap_or(&false);
                    if was_occ != is_occ {
                        let visible = !is_occ;
                        let js = format!(
                            "window.__kagamiVisible = {v}; window.dispatchEvent(new CustomEvent('kagami:visibility', {{ detail: {{ visible: {v} }} }}));",
                            v = if visible { "true" } else { "false" }
                        );
                        let _ = w.webview.evaluate_script(&js);
                    }
                }
                monitor_occluded = next_occ;
                let has_visible_audio_widget = ["media-visualizer", "cava-hud"]
                    .iter()
                    .any(|id| {
                        active_widgets.get(*id).is_some_and(|w| {
                            #[cfg(windows)]
                            let mon_idx = win_desktop::monitor_for_hwnd(w.hwnd).index;
                            #[cfg(not(windows))]
                            let mon_idx = w.manifest.monitor.unwrap_or(0);
                            !*monitor_occluded.get(&mon_idx).unwrap_or(&false)
                        })
                    });
                audio_service.set_paused(!has_visible_audio_widget);
            }
            Event::UserEvent(UserEvent::ClockMinuteTick) => {
                for w in active_widgets.values() {
                    let _ = w
                        .webview
                        .evaluate_script("window.dispatchEvent(new CustomEvent('kagami:clock-tick'));");
                }
            }
            Event::UserEvent(UserEvent::WallpaperChanged) => {
                // If auto-profiles are enabled and a local profile exists for the new wallpaper,
                // restore its theme, font, widget layout/positions, and widget data.json automatically.
                let mut applied_widget_data: Vec<(String, serde_json::Map<String, Value>)> =
                    Vec::new();
                let mut applied_profile = false;
                let auto_profiles = app_config.lock().unwrap().auto_wallpaper_profiles;
                if auto_profiles
                    && let Some(wp_id) = profiles::current_wallpaper_id()
                        && let Some(prof) = profiles::load_profile(&app_root, &wp_id) {
                            let mut cfg = app_config.lock().unwrap();
                            if let Ok(data_list) = profiles::apply_profile_to_disk(
                                &app_root,
                                &widgets_root,
                                &mut cfg,
                                &prof,
                            ) {
                                applied_widget_data = data_list;
                                applied_profile = true;
                            }
                        }

                let (theme_id, font_family) = {
                    let cfg = app_config.lock().unwrap();
                    (cfg.theme.clone(), cfg.font_family.clone())
                };
                let palette = resolve_theme(&theme_id);
                if applied_profile {
                    sync_widgets(
                        event_loop_target,
                        &proxy,
                        &mut web_context,
                        &widgets_root,
                        &palette,
                        &font_family,
                        &mut active_widgets,
                        &mut window_to_widget,
                    );
                    let fjs = font_apply_js(&font_family);
                    let _ = spotlight_webview.evaluate_script(&fjs);
                    let _ = osd_webview.evaluate_script(&fjs);
                    for w in active_widgets.values() {
                        let _ = w.webview.evaluate_script(&fjs);
                    }
                    for (wid, data_map) in applied_widget_data {
                        if let Some(w) = active_widgets.get(&wid) {
                            let encoded = serde_json::to_string(&data_map)
                                .unwrap_or_else(|_| "{}".to_string());
                            let push_js = format!(
                                "window.dispatchEvent(new CustomEvent('kagami:widget-settings', {{ detail: {} }}));",
                                encoded
                            );
                            let _ = w.webview.evaluate_script(&push_js);
                        }
                    }
                }
                {
                    let cfg = app_config.lock().unwrap().clone();
                    theme::sync_external_themes(&app_root, &palette, &cfg.font_family, &cfg.sync);
                }
                #[cfg(windows)]
                {
                    let is_light = theme::is_light_palette(&palette);
                    win_desktop::set_glass_blur_tone(spotlight_window.hwnd(), is_light);
                    win_desktop::set_glass_blur_tone(osd_window.hwnd(), is_light);
                }
                let tjs = theme_apply_js(&palette);
                let _ = spotlight_webview.evaluate_script(&tjs);
                let _ = osd_webview.evaluate_script(&tjs);
                let mut wp_cache: HashMap<usize, Option<image::RgbaImage>> = HashMap::new();
                for (wid, w) in active_widgets.iter() {
                    let pos = w
                        .window
                        .outer_position()
                        .unwrap_or(PhysicalPosition::new(w.manifest.x, w.manifest.y));
                    let size = w.window.inner_size();
                    #[cfg(windows)]
                    let mon = win_desktop::monitor_for_hwnd(w.hwnd);
                    #[cfg(not(windows))]
                    let mon = win_desktop::monitor_for_rect(
                        pos.x,
                        pos.y,
                        size.width.max(1),
                        size.height.max(1),
                    );
                    let eff = resolve_widget_palette(
                        &palette,
                        wid,
                        pos.x,
                        pos.y,
                        size.width.max(w.manifest.width),
                        size.height.max(w.manifest.height),
                        &mon,
                        &mut wp_cache,
                    );
                    let _ = w.webview.evaluate_script(&theme_apply_js(&eff));
                    if wid == "clock-glass" {
                        let _ = w.webview.evaluate_script(
                            "window.dispatchEvent(new CustomEvent('kagami:wallpaper-changed'));",
                        );
                    }
                }
                if launcher_visible
                    && let Some((_, ref lwv)) = launcher_instance {
                        let _ = lwv.evaluate_script("loadDesign && loadDesign();");
                    }
            }
            Event::UserEvent(UserEvent::MediaChanged(snap)) => {
                if let Some(w) = active_widgets.get("media-visualizer") {
                    #[cfg(windows)]
                    let mon_idx = win_desktop::monitor_for_hwnd(w.hwnd).index;
                    #[cfg(not(windows))]
                    let mon_idx = w.manifest.monitor.unwrap_or(0);
                    if !*monitor_occluded.get(&mon_idx).unwrap_or(&false)
                        && let Ok(encoded) = serde_json::to_string(&snap) {
                            let push = format!(
                                "window.dispatchEvent(new CustomEvent('kagami:media', {{ detail: {} }}));",
                                encoded
                            );
                            let _ = w.webview.evaluate_script(&push);
                        }
                }
            }
            Event::UserEvent(UserEvent::ToggleTaskbar) => {
                let new_hidden = {
                    let mut cfg = app_config.lock().unwrap();
                    cfg.hide_taskbar = !cfg.hide_taskbar;
                    let _ = cfg.save(&app_root);
                    cfg.hide_taskbar
                };
                win_desktop::set_taskbar_visible(!new_hidden);
                if launcher_visible
                    && let Some((_, ref lwv)) = launcher_instance {
                        let _ = lwv.evaluate_script("loadDesign && loadDesign();");
                    }
            }
            Event::UserEvent(UserEvent::OpenSpotlight) => {
                if spotlight_closed_by_blur_at
                    .is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(250))
                {
                    spotlight_closed_by_blur_at = None;
                    return;
                }
                spotlight_closed_by_blur_at = None;
                spotlight_visible = true;
                win_desktop::set_spotlight_open_state(true);
                if !f24_close_registered
                    && let Some(ref mgr) = hotkey_manager
                        && mgr.register(spotlight_f24_close_hotkey).is_ok() {
                            f24_close_registered = true;
                        }
                let fg = win_desktop::current_foreground_hwnd();
                #[cfg(windows)]
                if fg != 0 && fg != spotlight_window.hwnd() {
                    spotlight_prev_fg = fg;
                }
                spotlight_opened_at = std::time::Instant::now();
                let mon = win_desktop::monitor_under_cursor();
                let size = spotlight_window.outer_size();
                let w = size.width.max(660) as i32;
                let x = mon.x + ((mon.width as i32 - w) / 2).max(16);
                let y = mon.y + ((mon.height as f64) * 0.20) as i32;
                spotlight_window.set_outer_position(PhysicalPosition::new(x, y));
                spotlight_window.set_visible(true);
                set_webview_low_memory(&spotlight_webview, false);
                #[cfg(windows)]
                win_desktop::force_foreground_window(spotlight_window.hwnd());
                spotlight_window.set_focus();
                let palette = resolve_theme(&app_config.lock().unwrap().theme);
                #[cfg(windows)]
                {
                    let is_light = theme::is_light_palette(&palette);
                    win_desktop::set_glass_blur_tone(spotlight_window.hwnd(), is_light);
                    win_desktop::set_glass_blur_tone(osd_window.hwnd(), is_light);
                }
                let tjs = theme_apply_js(&palette);
                let _ = spotlight_webview.evaluate_script(&tjs);
                let _ = osd_webview.evaluate_script(&tjs);
                let _ = spotlight_webview
                    .evaluate_script("window.openSpotlight && window.openSpotlight();");
            }
            Event::UserEvent(UserEvent::CloseSpotlight) => {
                spotlight_closed_by_blur_at = None;
                spotlight_visible = false;
                win_desktop::set_spotlight_open_state(false);
                if f24_close_registered {
                    if let Some(ref mgr) = hotkey_manager {
                        let _ = mgr.unregister(spotlight_f24_close_hotkey);
                    }
                    f24_close_registered = false;
                }
                win_desktop::restore_foreground_hwnd(spotlight_prev_fg);
                spotlight_window.set_visible(false);
                set_webview_low_memory(&spotlight_webview, true);
                #[cfg(windows)]
                win_desktop::hide_window_now(spotlight_window.hwnd());
            }
            Event::UserEvent(UserEvent::ToggleSpotlight) => {
                // Truth source: if the window is visibly on screen OR tracked as visible, ALWAYS close it.
                let win_vis = spotlight_window.is_visible();
                let is_open = spotlight_visible || win_vis;
                if is_open {
                    let _ = proxy.send_event(UserEvent::CloseSpotlight);
                } else {
                    let _ = proxy.send_event(UserEvent::OpenSpotlight);
                }
            }
            Event::UserEvent(UserEvent::SpotlightIpc { body }) => {
                let Ok(req) = serde_json::from_str::<IpcRequest>(&body) else {
                    return;
                };
                match req.method.as_str() {
                    "hideSpotlight" => {
                        let _ = proxy.send_event(UserEvent::CloseSpotlight);
                        let js = format_spotlight_resolve(req.id, true, &json!(true));
                        let _ = spotlight_webview.evaluate_script(&js);
                    }
                    "listApps" => {
                        let hide_taskbar = app_config.lock().unwrap().hide_taskbar;
                        let items = app_index.lock().unwrap().list().to_vec();
                        let windows = win_desktop::list_open_windows();
                        let clipboard = win_desktop::list_clipboard_history();
                        let wp_profiles = profiles::list_profiles(&app_root);
                        let audio_devices = win_desktop::list_audio_output_devices();
                        let payload = json!({
                            "items": items,
                            "windows": windows,
                            "clipboard": clipboard,
                            "profiles": wp_profiles,
                            "audio_devices": audio_devices,
                            "hide_taskbar": hide_taskbar,
                        });
                        let js = format_spotlight_resolve(req.id, true, &payload);
                        let _ = spotlight_webview.evaluate_script(&js);
                    }
                    "setAudioDevice" => {
                        let id = req.params["id"].as_str().unwrap_or("");
                        let res = win_desktop::set_default_audio_device(id);
                        let js = match res {
                            Ok(()) => {
                                let updated = win_desktop::list_audio_output_devices();
                                format_spotlight_resolve(
                                    req.id,
                                    true,
                                    &json!({ "ok": true, "audio_devices": updated }),
                                )
                            }
                            Err(e) => format_spotlight_resolve(req.id, false, &json!(e)),
                        };
                        let _ = spotlight_webview.evaluate_script(&js);
                    }
                    "focusWindow" => {
                        let hwnd = req.params["hwnd"].as_i64().unwrap_or(0) as isize;
                        let _ = proxy.send_event(UserEvent::CloseSpotlight);
                        let ok = win_desktop::focus_open_window(hwnd);
                        let js = format_spotlight_resolve(req.id, true, &json!({ "ok": ok }));
                        let _ = spotlight_webview.evaluate_script(&js);
                    }
                    "copyClipboard" => {
                        let text = req.params["text"].as_str().unwrap_or("");
                        let res = win_desktop::set_clipboard_text(text);
                        let js = match res {
                            Ok(()) => format_spotlight_resolve(req.id, true, &json!(true)),
                            Err(e) => format_spotlight_resolve(req.id, false, &json!(e)),
                        };
                        let _ = spotlight_webview.evaluate_script(&js);
                    }
                    "switchWallpaperProfile" => {
                        let id = req.params["id"].as_str().unwrap_or("");
                        let _ = proxy.send_event(UserEvent::CloseSpotlight);
                        let ok = if let Some(prof) = profiles::load_profile(&app_root, id) {
                            let _ = profiles::switch_wallpaper_for_profile(&app_root, id);
                            let applied = {
                                let mut cfg = app_config.lock().unwrap();
                                profiles::apply_profile_to_disk(&app_root, &widgets_root, &mut cfg, &prof)
                            };
                            if let Ok(data_list) = applied {
                                let (theme_id, font_family) = {
                                    let cfg = app_config.lock().unwrap();
                                    (cfg.theme.clone(), cfg.font_family.clone())
                                };
                                let palette = resolve_theme(&theme_id);
                                sync_widgets(
                                    event_loop_target,
                                    &proxy,
                                    &mut web_context,
                                    &widgets_root,
                                    &palette,
                                    &font_family,
                                    &mut active_widgets,
                                    &mut window_to_widget,
                                );
                                broadcast_theme(&active_widgets, &palette);
                                let fjs = font_apply_js(&font_family);
                                let _ = spotlight_webview.evaluate_script(&fjs);
                                let _ = spotlight_webview.evaluate_script(&theme_apply_js(&palette));
                                #[cfg(windows)]
                                win_desktop::set_glass_blur_tone(
                                    spotlight_window.hwnd(),
                                    theme::is_light_palette(&palette),
                                );
                                {
                                    let sync_cfg = app_config.lock().unwrap().sync.clone();
                                    theme::sync_external_themes(&app_root, &palette, &font_family, &sync_cfg);
                                }
                                for w in active_widgets.values() {
                                    let _ = w.webview.evaluate_script(&fjs);
                                }
                                for (wid, data_map) in data_list {
                                    if let Some(w) = active_widgets.get(&wid) {
                                        let encoded = serde_json::to_string(&data_map)
                                            .unwrap_or_else(|_| "{}".to_string());
                                        let push_js = format!(
                                            "window.dispatchEvent(new CustomEvent('kagami:widget-settings', {{ detail: {} }}));",
                                            encoded
                                        );
                                        let _ = w.webview.evaluate_script(&push_js);
                                    }
                                }
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        };
                        let js = format_spotlight_resolve(req.id, true, &json!({ "ok": ok }));
                        let _ = spotlight_webview.evaluate_script(&js);
                    }
                    "openExternal" => {
                        let target = req.params["target"].as_str().unwrap_or("");
                        let res = apps::open_external_target(target);
                        match res {
                            Ok(()) => {
                                let _ = proxy.send_event(UserEvent::CloseSpotlight);
                                let js = format_spotlight_resolve(req.id, true, &json!({ "ok": true }));
                                let _ = spotlight_webview.evaluate_script(&js);
                            }
                            Err(e) => {
                                let js = format_spotlight_resolve(req.id, false, &json!(e));
                                let _ = spotlight_webview.evaluate_script(&js);
                            }
                        }
                    }
                    "launchApp" => {
                        let id = req.params["id"].as_str().unwrap_or("");
                        let as_admin = req.params["as_admin"].as_bool().unwrap_or(false);
                        if as_admin {
                            // Hide always-on-top Spotlight immediately so the UAC prompt sits cleanly on top
                            spotlight_visible = false;
                            win_desktop::set_spotlight_open_state(false);
                            spotlight_window.set_visible(false);
                            #[cfg(windows)]
                            win_desktop::hide_window_now(spotlight_window.hwnd());
                        }
                        let res = app_index.lock().unwrap().launch(id, as_admin);
                        match res {
                            Ok(LaunchOutcome::Launched) => {
                                let _ = proxy.send_event(UserEvent::CloseSpotlight);
                                let js = format_spotlight_resolve(req.id, true, &json!({ "ok": true }));
                                let _ = spotlight_webview.evaluate_script(&js);
                            }
                            Ok(LaunchOutcome::ToggleTaskbar) => {
                                spotlight_opened_at = std::time::Instant::now();
                                let new_hidden = {
                                    let mut cfg = app_config.lock().unwrap();
                                    cfg.hide_taskbar = !cfg.hide_taskbar;
                                    let _ = cfg.save(&app_root);
                                    cfg.hide_taskbar
                                };
                                win_desktop::set_taskbar_visible(!new_hidden);
                                #[cfg(windows)]
                                win_desktop::force_foreground_window(spotlight_window.hwnd());
                                spotlight_window.set_focus();
                                if launcher_visible
                                    && let Some((_, ref lwv)) = launcher_instance {
                                        let _ = lwv.evaluate_script("loadDesign && loadDesign();");
                                    }
                                let js = format_spotlight_resolve(
                                    req.id,
                                    true,
                                    &json!({ "ok": true, "hide_taskbar": new_hidden }),
                                );
                                let _ = spotlight_webview.evaluate_script(&js);
                            }
                            Ok(LaunchOutcome::OpenKagami) => {
                                let _ = proxy.send_event(UserEvent::CloseSpotlight);
                                if !launcher_visible {
                                    let _ = proxy.send_event(UserEvent::ToggleLauncher);
                                } else if let Some((ref lwin, _)) = launcher_instance {
                                    lwin.set_focus();
                                }
                                let js = format_spotlight_resolve(req.id, true, &json!({ "ok": true }));
                                let _ = spotlight_webview.evaluate_script(&js);
                            }
                            Ok(LaunchOutcome::TogglePeek) => {
                                let _ = proxy.send_event(UserEvent::CloseSpotlight);
                                let _ = win_desktop::toggle_desktop_peek();
                                let js = format_spotlight_resolve(req.id, true, &json!({ "ok": true }));
                                let _ = spotlight_webview.evaluate_script(&js);
                            }
                            Ok(LaunchOutcome::ToggleQuakeTerminal) => {
                                let _ = proxy.send_event(UserEvent::CloseSpotlight);
                                let _ = win_desktop::toggle_quake_terminal();
                                let js = format_spotlight_resolve(req.id, true, &json!({ "ok": true }));
                                let _ = spotlight_webview.evaluate_script(&js);
                            }
                            Ok(LaunchOutcome::CheckUpdate) => {
                                let _ = proxy.send_event(UserEvent::CloseSpotlight);
                                let _ = proxy.send_event(UserEvent::TriggerUpdateAction);
                                let js = format_spotlight_resolve(req.id, true, &json!({ "ok": true }));
                                let _ = spotlight_webview.evaluate_script(&js);
                            }
                            Err(e) => {
                                let js = format_spotlight_resolve(req.id, false, &json!(e));
                                let _ = spotlight_webview.evaluate_script(&js);
                            }
                        }
                    }
                    _ => {
                        let js = format_spotlight_resolve(
                            req.id,
                            false,
                            &json!(format!("Unknown spotlight method '{}'", req.method)),
                        );
                        let _ = spotlight_webview.evaluate_script(&js);
                    }
                }
            }
            Event::UserEvent(UserEvent::ToggleLauncher) => {
                if launcher_instance.is_none()
                    && let Ok(inst) = create_launcher_window(
                        event_loop_target,
                        proxy.clone(),
                        &mut web_context,
                        &widgets_root,
                    ) {
                        launcher_instance = Some(inst);
                    }
                if let Some((ref lwin, ref lwv)) = launcher_instance {
                    launcher_visible = !launcher_visible;
                    lwin.set_visible(launcher_visible);
                    set_webview_low_memory(lwv, !launcher_visible);
                    if launcher_visible {
                        lwin.set_focus();
                        let _ = lwv.evaluate_script(
                            "refreshWidgets && refreshWidgets(); loadDesign && loadDesign();",
                        );
                    }
                }
            }
            Event::UserEvent(UserEvent::SyncWidgets) => {
                let (palette, font) = {
                    let cfg = app_config.lock().unwrap();
                    (resolve_theme(&cfg.theme), cfg.font_family.clone())
                };
                sync_widgets(
                    event_loop_target,
                    &proxy,
                    &mut web_context,
                    &widgets_root,
                    &palette,
                    &font,
                    &mut active_widgets,
                    &mut window_to_widget,
                );
            }
            Event::UserEvent(UserEvent::ReloadAllWidgets) => {
                let (palette, font) = {
                    let cfg = app_config.lock().unwrap();
                    (resolve_theme(&cfg.theme), cfg.font_family.clone())
                };
                sync_widgets(
                    event_loop_target,
                    &proxy,
                    &mut web_context,
                    &widgets_root,
                    &palette,
                    &font,
                    &mut active_widgets,
                    &mut window_to_widget,
                );
                for (id, w) in active_widgets.iter_mut() {
                    if let Ok(html) = fs::read_to_string(w.dir.join("index.html")) {
                        w.html_hash = hash_str(&html);
                    }
                    reload_nonce = reload_nonce.wrapping_add(1);
                    let url = kagami_url(&format!(
                        "/widgets/{}/index.html?v={}&r={}",
                        id, w.html_hash, reload_nonce
                    ));
                    let _ = w.webview.load_url(&url);
                }
                {
                    let cfg = app_config.lock().unwrap().clone();
                    theme::sync_external_themes(&app_root, &palette, &cfg.font_family, &cfg.sync);
                }
                #[cfg(windows)]
                {
                    let is_light = theme::is_light_palette(&palette);
                    win_desktop::set_glass_blur_tone(spotlight_window.hwnd(), is_light);
                    win_desktop::set_glass_blur_tone(osd_window.hwnd(), is_light);
                }
                let tjs = theme_apply_js(&palette);
                let _ = spotlight_webview.evaluate_script(&tjs);
                let _ = osd_webview.evaluate_script(&tjs);
                let _ = spotlight_webview.evaluate_script(&font_apply_js(&font));
            }
            Event::UserEvent(UserEvent::WidgetPageLoaded(widget_id)) => {
                if let Some(w) = active_widgets.get(&widget_id) {
                    let (palette, font) = {
                        let cfg = app_config.lock().unwrap();
                        (resolve_theme(&cfg.theme), cfg.font_family.clone())
                    };
                    let pos = w
                        .window
                        .outer_position()
                        .unwrap_or(PhysicalPosition::new(w.manifest.x, w.manifest.y));
                    let size = w.window.inner_size();
                    #[cfg(windows)]
                    let mon = win_desktop::monitor_for_hwnd(w.hwnd);
                    #[cfg(not(windows))]
                    let mon = win_desktop::monitor_for_rect(
                        pos.x,
                        pos.y,
                        size.width.max(w.manifest.width),
                        size.height.max(w.manifest.height),
                    );
                    let mut wp_cache = HashMap::new();
                    let eff = resolve_widget_palette(
                        &palette,
                        &widget_id,
                        pos.x,
                        pos.y,
                        size.width.max(w.manifest.width),
                        size.height.max(w.manifest.height),
                        &mon,
                        &mut wp_cache,
                    );
                    let _ = w.webview.evaluate_script(&theme_apply_js(&eff));
                    let _ = w.webview.evaluate_script(&scale_apply_js(w.manifest.scale));
                    let _ = w.webview.evaluate_script(&font_apply_js(&font));
                    let _ = w.window.set_ignore_cursor_events(!edit_mode);
                    set_webview_low_memory(&w.webview, true);
                    let visible = !*monitor_occluded.get(&mon.index).unwrap_or(&false);
                    let vis_js = format!(
                        "window.__kagamiVisible = {v}; window.dispatchEvent(new CustomEvent('kagami:visibility', {{ detail: {{ visible: {v} }} }}));",
                        v = if visible { "true" } else { "false" }
                    );
                    let _ = w.webview.evaluate_script(&vis_js);
                    if edit_mode {
                        let _ = w
                            .webview
                            .evaluate_script(&edit_mode_apply_js(true, &w.manifest.name));
                    }
                    if widget_id == "media-visualizer" {
                        let snap = media_service.snapshot();
                        if let Ok(payload) = serde_json::to_string(&snap) {
                            let js = format!(
                                "window.dispatchEvent(new CustomEvent('kagami:media', {{ detail: {} }}));",
                                payload
                            );
                            let _ = w.webview.evaluate_script(&js);
                        }
                    }
                }
            }
            Event::UserEvent(UserEvent::DragEnded(hwnd_raw)) => {
                let grid = app_config.lock().unwrap().grid_snap;
                #[cfg(windows)]
                {
                    let neighbors: Vec<(i32, i32, i32, i32)> = active_widgets
                        .values()
                        .filter(|other| other.hwnd != hwnd_raw)
                        .map(|other| {
                            let (ow, oh) = other.manifest.scaled_size();
                            (other.manifest.x, other.manifest.y, ow as i32, oh as i32)
                        })
                        .collect();
                    if let Some(w) = active_widgets.values_mut().find(|w| w.hwnd == hwnd_raw)
                        && let Ok(pos) = w.window.outer_position() {
                            let (sw, sh) = w.manifest.scaled_size();
                            let (sx, sy) = layout::snap_to_neighbors(
                                pos.x,
                                pos.y,
                                sw as i32,
                                sh as i32,
                                &neighbors,
                                grid,
                                14,
                            );
                            if sx != pos.x || sy != pos.y {
                                w.window.set_outer_position(PhysicalPosition::new(sx, sy));
                            }
                            let mon = win_desktop::monitor_for_hwnd(hwnd_raw);
                            if w.manifest.x != sx || w.manifest.y != sy {
                                w.manifest.x = sx;
                                w.manifest.y = sy;
                                w.manifest.monitor = Some(mon.index);
                                let _ = save_widget_manifest(&w.dir, &w.manifest);
                            }
                            let base_palette = resolve_theme(&app_config.lock().unwrap().theme);
                            if base_palette.id == "wallpaper" {
                                let size = w.window.inner_size();
                                let mut wp_cache = HashMap::new();
                                let eff = resolve_widget_palette(
                                    &base_palette,
                                    &w.manifest.id,
                                    sx,
                                    sy,
                                    size.width.max(w.manifest.width),
                                    size.height.max(w.manifest.height),
                                    &mon,
                                    &mut wp_cache,
                                );
                                let _ = w.webview.evaluate_script(&theme_apply_js(&eff));
                            }
                            let js = format!(
                                "window.dispatchEvent(new CustomEvent('kagami:moved', {{ detail: {{ x: {}, y: {} }} }}));",
                                sx, sy
                            );
                            let _ = w.webview.evaluate_script(&js);
                        }
                }
                #[cfg(not(windows))]
                {
                    let _ = (hwnd_raw, grid);
                }
            }
            Event::UserEvent(UserEvent::WidgetReply {
                widget_id,
                req_id,
                ok,
                payload,
            }) => {
                if let Some(w) = active_widgets.get(&widget_id) {
                    let js = format_js_resolve(req_id, ok, &payload);
                    let _ = w.webview.evaluate_script(&js);
                }
            }
            Event::UserEvent(UserEvent::LauncherReply {
                req_id,
                ok,
                payload,
            }) => {
                if let Some((_, ref launcher_webview)) = launcher_instance {
                    let js = format_launcher_resolve(req_id, ok, &payload);
                    let _ = launcher_webview.evaluate_script(&js);
                }
            }
            Event::UserEvent(UserEvent::WidgetIpc { widget_id, body }) => {
                let Ok(req) = serde_json::from_str::<IpcRequest>(&body) else {
                    return;
                };
                let Some(w) = active_widgets.get_mut(&widget_id) else {
                    return;
                };

                match req.method.as_str() {
                    "startDrag" => {
                        if edit_mode && !w.manifest.locked {
                            let _ = w.window.drag_window();
                        }
                        let js = format_js_resolve(req.id, true, &json!(true));
                        let _ = w.webview.evaluate_script(&js);
                    }
                    "moveTo" => {
                        let grid = app_config.lock().unwrap().grid_snap;
                        let x = layout::snap_coord(
                            req.params["x"].as_i64().unwrap_or(w.manifest.x as i64) as i32,
                            grid,
                        );
                        let y = layout::snap_coord(
                            req.params["y"].as_i64().unwrap_or(w.manifest.y as i64) as i32,
                            grid,
                        );
                        w.manifest.x = x;
                        w.manifest.y = y;
                        w.window.set_outer_position(PhysicalPosition::new(x, y));
                        let _ = save_widget_manifest(&w.dir, &w.manifest);
                        let js = format_js_resolve(req.id, true, &json!(true));
                        let _ = w.webview.evaluate_script(&js);
                    }
                    "resize" => {
                        let width = req.params["width"]
                            .as_u64()
                            .unwrap_or(w.manifest.width as u64)
                            .clamp(80, 3840) as u32;
                        let height = req.params["height"]
                            .as_u64()
                            .unwrap_or(w.manifest.height as u64)
                            .clamp(40, 2160) as u32;
                        w.manifest.width = width;
                        w.manifest.height = height;
                        let (sw, sh) = w.manifest.scaled_size();
                        w.window
                            .set_inner_size(LogicalSize::new(sw as f64, sh as f64));
                        let _ = w.webview.evaluate_script(&scale_apply_js(w.manifest.scale));
                        let _ = save_widget_manifest(&w.dir, &w.manifest);
                        let js = format_js_resolve(req.id, true, &json!(true));
                        let _ = w.webview.evaluate_script(&js);
                    }
                    "close" => {
                        w.manifest.enabled = false;
                        let _ = save_widget_manifest(&w.dir, &w.manifest);
                        let _ = proxy.send_event(UserEvent::SyncWidgets);
                    }
                    "getDepthMask" => {
                        let sensitivity = req.params["sensitivity"].as_u64().unwrap_or(50) as u32;
                        let mode = req.params["mode"].as_str().unwrap_or("ai").to_string();
                        let pos = w
                            .window
                            .outer_position()
                            .unwrap_or(PhysicalPosition::new(w.manifest.x, w.manifest.y));
                        let size = w.window.inner_size();
                        #[cfg(windows)]
                        let monitor = win_desktop::monitor_for_hwnd(w.hwnd);
                        #[cfg(not(windows))]
                        let monitor = win_desktop::monitor_for_rect(
                            pos.x,
                            pos.y,
                            size.width.max(1),
                            size.height.max(1),
                        );
                        let dir = w.dir.clone();
                        let svc = depth_service.clone();
                        let proxy_bg = proxy.clone();
                        let wid = widget_id.clone();
                        let req_id = req.id;
                        std::thread::spawn(move || {
                            static MASK_NONCE: AtomicU64 = AtomicU64::new(1);
                            let my_gen = MASK_NONCE.fetch_add(1, Ordering::Relaxed) + 1;
                            let res = svc.lock().unwrap().get_mask_crop_png(
                                &dir,
                                pos.x,
                                pos.y,
                                size.width.max(1),
                                size.height.max(1),
                                &monitor,
                                &mode,
                                sensitivity,
                            );
                            let (ok, payload) = match res {
                                Ok((png_bytes, source, cw, ch)) => {
                                    if let Ok(mut store) = depth_mask_store().lock() {
                                        store.insert(wid.clone(), png_bytes);
                                    }
                                    let snap = DepthMaskSnapshot {
                                        mask_url: kagami_url(&format!(
                                            "/depth-mask/{}?v={}",
                                            wid, my_gen
                                        )),
                                        source,
                                        x: pos.x,
                                        y: pos.y,
                                        width: cw,
                                        height: ch,
                                    };
                                    (true, serde_json::to_value(snap).unwrap_or(Value::Null))
                                }
                                Err(e) => (false, json!(e)),
                            };
                            let _ = proxy_bg.send_event(UserEvent::WidgetReply {
                                widget_id: wid,
                                req_id,
                                ok,
                                payload,
                            });

                            // Keep full-res bitmaps hot for 12s while user drags/tunes sliders, then drop ~70 MB
                            std::thread::sleep(std::time::Duration::from_secs(12));
                            if MASK_NONCE.load(Ordering::Relaxed) == my_gen
                                && let Ok(mut guard) = svc.lock() {
                                    guard.release_in_memory_caches();
                                }
                        });
                    }
                    "getTheme" => {
                        let base = resolve_theme(&app_config.lock().unwrap().theme);
                        let pos = w
                            .window
                            .outer_position()
                            .unwrap_or(PhysicalPosition::new(w.manifest.x, w.manifest.y));
                        let size = w.window.inner_size();
                        #[cfg(windows)]
                        let mon = win_desktop::monitor_for_hwnd(w.hwnd);
                        #[cfg(not(windows))]
                        let mon = win_desktop::monitor_for_rect(
                            pos.x,
                            pos.y,
                            size.width.max(w.manifest.width),
                            size.height.max(w.manifest.height),
                        );
                        let mut wp_cache = HashMap::new();
                        let palette = resolve_widget_palette(
                            &base,
                            &widget_id,
                            pos.x,
                            pos.y,
                            size.width.max(w.manifest.width),
                            size.height.max(w.manifest.height),
                            &mon,
                            &mut wp_cache,
                        );
                        let js = format_js_resolve(
                            req.id,
                            true,
                            &serde_json::to_value(palette).unwrap_or(Value::Null),
                        );
                        let _ = w.webview.evaluate_script(&js);
                    }
                    "getMedia" => {
                        let snap = media_service.snapshot();
                        let js = format_js_resolve(
                            req.id,
                            true,
                            &serde_json::to_value(snap).unwrap_or(Value::Null),
                        );
                        let _ = w.webview.evaluate_script(&js);
                    }
                    "mediaControl" => {
                        let action = req.params["action"].as_str().unwrap_or("");
                        let js = match media_service.send(action) {
                            Ok(()) => format_js_resolve(req.id, true, &json!(true)),
                            Err(e) => format_js_resolve(req.id, false, &json!(e)),
                        };
                        let _ = w.webview.evaluate_script(&js);
                    }
                    "mediaSeek" => {
                        let seconds = req.params["seconds"].as_f64().unwrap_or(0.0);
                        let js = match media_service.seek(seconds) {
                            Ok(()) => format_js_resolve(req.id, true, &json!(true)),
                            Err(e) => format_js_resolve(req.id, false, &json!(e)),
                        };
                        let _ = w.webview.evaluate_script(&js);
                    }
                    "getAudioSpectrum" => {
                        let snap = audio_service.snapshot();
                        let js = format_js_resolve(
                            req.id,
                            true,
                            &serde_json::to_value(snap).unwrap_or(Value::Null),
                        );
                        let _ = w.webview.evaluate_script(&js);
                    }
                    "getGpuStats" => {
                        if !w.manifest.permissions.system_stats {
                            let js = format_js_resolve(
                                req.id,
                                false,
                                &json!("system_stats permission disabled"),
                            );
                            let _ = w.webview.evaluate_script(&js);
                        } else {
                            let proxy_bg = proxy.clone();
                            let wid = widget_id.clone();
                            let req_id = req.id;
                            std::thread::spawn(move || {
                                let (ok, payload) = match execute_gpu_stats() {
                                    Ok(v) => (true, v),
                                    Err(e) => (false, json!(e)),
                                };
                                let _ = proxy_bg.send_event(UserEvent::WidgetReply {
                                    widget_id: wid,
                                    req_id,
                                    ok,
                                    payload,
                                });
                            });
                        }
                    }
                    "getPowerDevices" => {
                        if !w.manifest.permissions.system_stats {
                            let js = format_js_resolve(
                                req.id,
                                false,
                                &json!("system_stats permission disabled"),
                            );
                            let _ = w.webview.evaluate_script(&js);
                        } else {
                            let proxy_bg = proxy.clone();
                            let wid = widget_id.clone();
                            let req_id = req.id;
                            std::thread::spawn(move || {
                                let payload = execute_power_devices();
                                let _ = proxy_bg.send_event(UserEvent::WidgetReply {
                                    widget_id: wid,
                                    req_id,
                                    ok: true,
                                    payload,
                                });
                            });
                        }
                    }
                    "getActiveWindow" => {
                        let info = win_desktop::active_window_info();
                        let win_count = win_desktop::list_open_windows().len();
                        let payload = match info {
                            Some((title, process)) => json!({
                                "title": title,
                                "process": process,
                                "open_windows": win_count,
                                "edit_mode": edit_mode,
                            }),
                            None => json!({
                                "title": "Desktop",
                                "process": "",
                                "open_windows": win_count,
                                "edit_mode": edit_mode,
                            }),
                        };
                        let js = format_js_resolve(req.id, true, &payload);
                        let _ = w.webview.evaluate_script(&js);
                    }
                    "triggerAction" => {
                        let act = req.params["action"].as_str().unwrap_or("");
                        let ok = match act {
                            "spotlight" => {
                                let _ = proxy.send_event(UserEvent::ToggleSpotlight);
                                true
                            }
                            "peek" => {
                                let _ = proxy.send_event(UserEvent::TogglePeek);
                                true
                            }
                            "edit" => {
                                let _ = proxy.send_event(UserEvent::ToggleEditMode);
                                true
                            }
                            "studio" => {
                                let _ = proxy.send_event(UserEvent::ToggleLauncher);
                                true
                            }
                            _ => false,
                        };
                        let js = format_js_resolve(req.id, ok, &json!(ok));
                        let _ = w.webview.evaluate_script(&js);
                    }
                    "getSystemStats" => {
                        if !w.manifest.permissions.system_stats {
                            let js = format_js_resolve(
                                req.id,
                                false,
                                &json!("system_stats permission disabled"),
                            );
                            let _ = w.webview.evaluate_script(&js);
                        } else {
                            let snap = sys_collector.lock().unwrap().snapshot();
                            let js = format_js_resolve(
                                req.id,
                                true,
                                &serde_json::to_value(snap).unwrap_or(Value::Null),
                            );
                            let _ = w.webview.evaluate_script(&js);
                        }
                    }
                    "storageGet" => {
                        if !w.manifest.permissions.storage {
                            let js = format_js_resolve(
                                req.id,
                                false,
                                &json!("storage permission disabled"),
                            );
                            let _ = w.webview.evaluate_script(&js);
                        } else {
                            let key = req.params["key"].as_str().unwrap_or("");
                            let map = read_storage_map(&w.dir);
                            let val = map.get(key).cloned().unwrap_or(Value::Null);
                            let js = format_js_resolve(req.id, true, &val);
                            let _ = w.webview.evaluate_script(&js);
                        }
                    }
                    "storageGetAll" => {
                        if !w.manifest.permissions.storage {
                            let js = format_js_resolve(
                                req.id,
                                false,
                                &json!("storage permission disabled"),
                            );
                            let _ = w.webview.evaluate_script(&js);
                        } else {
                            let map = read_storage_map(&w.dir);
                            let js = format_js_resolve(req.id, true, &Value::Object(map));
                            let _ = w.webview.evaluate_script(&js);
                        }
                    }
                    "storageSet" => {
                        if !w.manifest.permissions.storage {
                            let js = format_js_resolve(
                                req.id,
                                false,
                                &json!("storage permission disabled"),
                            );
                            let _ = w.webview.evaluate_script(&js);
                        } else {
                            let key = req.params["key"].as_str().unwrap_or("").to_string();
                            let val = req.params.get("value").cloned().unwrap_or(Value::Null);
                            let mut map = read_storage_map(&w.dir);
                            map.insert(key, val);
                            let res = write_storage_map(&w.dir, &map);
                            let js = match res {
                                Ok(()) => format_js_resolve(req.id, true, &json!(true)),
                                Err(e) => format_js_resolve(req.id, false, &json!(e)),
                            };
                            let _ = w.webview.evaluate_script(&js);
                        }
                    }
                    "httpGet" => {
                        let url = req.params["url"].as_str().unwrap_or("").to_string();
                        let perms = w.manifest.permissions.clone();
                        let proxy_bg = proxy.clone();
                        let wid = widget_id.clone();
                        let req_id = req.id;
                        std::thread::spawn(move || {
                            let (ok, payload) = match execute_http_get(&url, &perms) {
                                Ok(v) => (true, v),
                                Err(e) => (false, json!(e)),
                            };
                            let _ = proxy_bg.send_event(UserEvent::WidgetReply {
                                widget_id: wid,
                                req_id,
                                ok,
                                payload,
                            });
                        });
                    }
                    "runCommand" => {
                        let program = req.params["program"].as_str().unwrap_or("").to_string();
                        let args: Vec<String> = req.params["args"]
                            .as_array()
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                                    .collect()
                            })
                            .unwrap_or_default();
                        let perms = w.manifest.permissions.clone();
                        let proxy_bg = proxy.clone();
                        let wid = widget_id.clone();
                        let req_id = req.id;
                        std::thread::spawn(move || {
                            let (ok, payload) = match execute_shell_command(&program, &args, &perms) {
                                Ok(v) => (true, v),
                                Err(e) => (false, json!(e)),
                            };
                            let _ = proxy_bg.send_event(UserEvent::WidgetReply {
                                widget_id: wid,
                                req_id,
                                ok,
                                payload,
                            });
                        });
                    }
                    "editGetState" => {
                        let monitors = win_desktop::list_monitors();
                        #[cfg(windows)]
                        let cur_mon = win_desktop::monitor_for_hwnd(w.hwnd).index;
                        #[cfg(not(windows))]
                        let cur_mon = w.manifest.monitor.unwrap_or(0);
                        let settings = Value::Object(read_storage_map(&w.dir));
                        let payload = json!({
                            "id": w.manifest.id,
                            "name": w.manifest.name,
                            "scale": w.manifest.scale,
                            "width": w.manifest.width,
                            "height": w.manifest.height,
                            "locked": w.manifest.locked,
                            "monitor": cur_mon,
                            "monitors": monitors,
                            "settings": settings,
                        });
                        let js = format_js_resolve(req.id, true, &payload);
                        let _ = w.webview.evaluate_script(&js);
                    }
                    "editSetScale" => {
                        let js = if !edit_mode {
                            format_js_resolve(req.id, false, &json!("Edit mode inactive"))
                        } else {
                            let raw_scale = req.params["scale"].as_f64().unwrap_or(1.0);
                            let persist = req.params["persist"].as_bool().unwrap_or(true);
                            match apply_active_widget_scale(w, raw_scale, persist) {
                                Ok(scale) => {
                                    if persist && launcher_visible
                                        && let Some((_, ref lwv)) = launcher_instance {
                                            let _ = lwv.evaluate_script("refreshWidgets && refreshWidgets();");
                                        }
                                    format_js_resolve(req.id, true, &json!({ "scale": scale }))
                                }
                                Err(e) => format_js_resolve(req.id, false, &json!(e)),
                            }
                        };
                        let _ = w.webview.evaluate_script(&js);
                    }
                    "editUpdateSettings" => {
                        let js = if !edit_mode {
                            format_js_resolve(req.id, false, &json!("Edit mode inactive"))
                        } else {
                            let patch = req.params.get("settings").and_then(|v| v.as_object());
                            let mut map = read_storage_map(&w.dir);
                            if let Some(obj) = patch {
                                for (k, v) in obj {
                                    map.insert(k.clone(), v.clone());
                                }
                            }
                            match write_storage_map(&w.dir, &map) {
                                Ok(()) => {
                                    let full_map = Value::Object(map);
                                    let encoded = serde_json::to_string(&full_map)
                                        .unwrap_or_else(|_| "{}".to_string());
                                    let push_js = format!(
                                        "window.dispatchEvent(new CustomEvent('kagami:widget-settings', {{ detail: {} }}));",
                                        encoded
                                    );
                                    let _ = w.webview.evaluate_script(&push_js);
                                    format_js_resolve(req.id, true, &full_map)
                                }
                                Err(e) => format_js_resolve(req.id, false, &json!(e)),
                            }
                        };
                        let _ = w.webview.evaluate_script(&js);
                    }
                    "editSetLocked" => {
                        let js = if !edit_mode {
                            format_js_resolve(req.id, false, &json!("Edit mode inactive"))
                        } else {
                            let locked = req.params["locked"].as_bool().unwrap_or(!w.manifest.locked);
                            w.manifest.locked = locked;
                            match save_widget_manifest(&w.dir, &w.manifest) {
                                Ok(()) => {
                                    if launcher_visible
                                        && let Some((_, ref lwv)) = launcher_instance {
                                            let _ = lwv.evaluate_script("refreshWidgets && refreshWidgets();");
                                        }
                                    format_js_resolve(req.id, true, &json!({ "locked": locked }))
                                }
                                Err(e) => format_js_resolve(req.id, false, &json!(e)),
                            }
                        };
                        let _ = w.webview.evaluate_script(&js);
                    }
                    "editMoveMonitor" => {
                        let js = if !edit_mode {
                            format_js_resolve(req.id, false, &json!("Edit mode inactive"))
                        } else {
                            let target_idx = req.params["monitor"].as_u64().unwrap_or(0) as usize;
                            let monitors = win_desktop::list_monitors();
                            let grid = app_config.lock().unwrap().grid_snap;
                            if let Some(target_mon) = monitors.get(target_idx) {
                                let (sw, sh) = w.manifest.scaled_size();
                                let cur_mon = win_desktop::monitor_for_rect(
                                    w.manifest.x,
                                    w.manifest.y,
                                    sw,
                                    sh,
                                );
                                let rel_x = (w.manifest.x - cur_mon.x) as f64 / cur_mon.width.max(1) as f64;
                                let rel_y = (w.manifest.y - cur_mon.y) as f64 / cur_mon.height.max(1) as f64;
                                let max_x = target_mon.x + (target_mon.width as i32 - sw as i32).max(0);
                                let max_y = target_mon.y + (target_mon.height as i32 - sh as i32).max(0);
                                let new_x = layout::snap_coord(
                                    (target_mon.x + (rel_x * target_mon.width as f64).round() as i32)
                                        .clamp(target_mon.x, max_x),
                                    grid,
                                );
                                let new_y = layout::snap_coord(
                                    (target_mon.y + (rel_y * target_mon.height as f64).round() as i32)
                                        .clamp(target_mon.y, max_y),
                                    grid,
                                );
                                w.manifest.x = new_x;
                                w.manifest.y = new_y;
                                w.manifest.monitor = Some(target_mon.index);
                                let _ = save_widget_manifest(&w.dir, &w.manifest);
                                w.window.set_outer_position(PhysicalPosition::new(new_x, new_y));
                                let base_palette = resolve_theme(&app_config.lock().unwrap().theme);
                                if base_palette.id == "wallpaper" {
                                    let mut wp_cache = HashMap::new();
                                    let eff = resolve_widget_palette(
                                        &base_palette,
                                        &w.manifest.id,
                                        new_x,
                                        new_y,
                                        sw.max(w.manifest.width),
                                        sh.max(w.manifest.height),
                                        target_mon,
                                        &mut wp_cache,
                                    );
                                    let _ = w.webview.evaluate_script(&theme_apply_js(&eff));
                                }
                                let push = format!(
                                    "window.dispatchEvent(new CustomEvent('kagami:moved', {{ detail: {{ x: {}, y: {}, monitor: {} }} }}));",
                                    new_x, new_y, target_mon.index
                                );
                                let _ = w.webview.evaluate_script(&push);
                                if launcher_visible
                                    && let Some((_, ref lwv)) = launcher_instance {
                                        let _ = lwv.evaluate_script("refreshWidgets && refreshWidgets();");
                                    }
                                format_js_resolve(req.id, true, &json!({ "monitor": target_mon.index }))
                            } else {
                                format_js_resolve(req.id, false, &json!("Invalid monitor index"))
                            }
                        };
                        let _ = w.webview.evaluate_script(&js);
                    }
                    "editReload" => {
                        if edit_mode {
                            if let Ok(m) = load_widget_manifest(&w.dir) {
                                w.manifest = m;
                            }
                            if let Ok(html) = fs::read_to_string(w.dir.join("index.html")) {
                                w.html_hash = hash_str(&html);
                            }
                            reload_nonce = reload_nonce.wrapping_add(1);
                            let url = kagami_url(&format!(
                                "/widgets/{}/index.html?v={}&r={}",
                                widget_id, w.html_hash, reload_nonce
                            ));
                            let _ = w.webview.load_url(&url);
                        } else {
                            let js = format_js_resolve(req.id, false, &json!("Edit mode inactive"));
                            let _ = w.webview.evaluate_script(&js);
                        }
                    }
                    "editOpenFolder" => {
                        let js = if !edit_mode {
                            format_js_resolve(req.id, false, &json!("Edit mode inactive"))
                        } else {
                            #[cfg(windows)]
                            {
                                let _ = std::process::Command::new("explorer")
                                    .arg(&w.dir)
                                    .spawn();
                            }
                            format_js_resolve(req.id, true, &json!(true))
                        };
                        let _ = w.webview.evaluate_script(&js);
                    }
                    "editHide" => {
                        if edit_mode {
                            w.manifest.enabled = false;
                            let _ = save_widget_manifest(&w.dir, &w.manifest);
                            let _ = proxy.send_event(UserEvent::SyncWidgets);
                            if launcher_visible
                                && let Some((_, ref lwv)) = launcher_instance {
                                    let _ = lwv.evaluate_script("refreshWidgets && refreshWidgets();");
                                }
                        } else {
                            let js = format_js_resolve(req.id, false, &json!("Edit mode inactive"));
                            let _ = w.webview.evaluate_script(&js);
                        }
                    }
                    _ => {
                        let js = format_js_resolve(
                            req.id,
                            false,
                            &json!(format!("Unknown method '{}'", req.method)),
                        );
                        let _ = w.webview.evaluate_script(&js);
                    }
                }
            }
            Event::UserEvent(UserEvent::LauncherIpc { body }) => {
                let Some((ref launcher_window, ref launcher_webview)) = launcher_instance else {
                    return;
                };
                let Ok(req) = serde_json::from_str::<IpcRequest>(&body) else {
                    return;
                };
                match req.method.as_str() {
                    "startDrag" => {
                        let _ = launcher_window.drag_window();
                        let js = format_launcher_resolve(req.id, true, &json!(true));
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "hideLauncher" => {
                        launcher_visible = false;
                        launcher_window.set_visible(false);
                        let js = format_launcher_resolve(req.id, true, &json!(true));
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "openWidgetsFolder" => {
                        #[cfg(windows)]
                        {
                            let _ = std::process::Command::new("explorer")
                                .arg(&widgets_root)
                                .spawn();
                        }
                        let js = format_launcher_resolve(req.id, true, &json!(true));
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "exportDiagnostics" => {
                        let cfg_snap = app_config.lock().unwrap().clone();
                        let res = diagnostics::export_diagnostics_bundle(
                            &app_root,
                            &widgets_root,
                            &cfg_snap,
                        );
                        let js = match res {
                            Ok(path) => {
                                #[cfg(windows)]
                                {
                                    let _ = std::process::Command::new("explorer")
                                        .arg(format!("/select,{}", path.display()))
                                        .spawn();
                                }
                                format_launcher_resolve(
                                    req.id,
                                    true,
                                    &json!({ "path": path.display().to_string() }),
                                )
                            }
                            Err(e) => format_launcher_resolve(req.id, false, &json!(e)),
                        };
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "openWidgetFolder" => {
                        let id = req.params["id"].as_str().unwrap_or("");
                        let ok = if is_valid_widget_id(id) {
                            let dir = widgets_root.join(id);
                            if dir.is_dir() {
                                #[cfg(windows)]
                                {
                                    let _ = std::process::Command::new("explorer").arg(&dir).spawn();
                                }
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        };
                        let js = format_launcher_resolve(req.id, ok, &json!(ok));
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "createWidget" => {
                        let name = req.params["name"].as_str().unwrap_or("Mein Widget");
                        let template = req.params["template"].as_str().unwrap_or("note");
                        let size = req.params["size"].as_str().unwrap_or("md");
                        let open_folder = req.params["open_folder"].as_bool().unwrap_or(true);
                        let (sw, sh) = win_desktop::primary_screen_size();
                        let res = widget_sdk::create_widget_from_template(
                            &widgets_root,
                            name,
                            template,
                            size,
                            sw.max(320) as u32,
                            sh.max(240) as u32,
                        );
                        let js = match res {
                            Ok(manifest) => {
                                if open_folder {
                                    #[cfg(windows)]
                                    {
                                        let _ = std::process::Command::new("explorer")
                                            .arg(widgets_root.join(&manifest.id))
                                            .spawn();
                                    }
                                }
                                let _ = proxy.send_event(UserEvent::SyncWidgets);
                                format_launcher_resolve(
                                    req.id,
                                    true,
                                    &serde_json::to_value(manifest).unwrap_or(Value::Null),
                                )
                            }
                            Err(e) => format_launcher_resolve(req.id, false, &json!(e)),
                        };
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "exportWidget" => {
                        let id = req.params["id"].as_str().unwrap_or("").to_string();
                        let root = widgets_root.clone();
                        let exports_dir = app_root.join("exports");
                        let proxy_bg = proxy.clone();
                        let req_id = req.id;
                        std::thread::spawn(move || {
                            let (ok, payload) = match widget_sdk::export_widget_package(
                                &root,
                                &id,
                                &exports_dir,
                            ) {
                                Ok(path) => {
                                    #[cfg(windows)]
                                    {
                                        let _ = std::process::Command::new("explorer")
                                            .arg(format!("/select,{}", path.display()))
                                            .spawn();
                                    }
                                    (true, json!({ "path": path.display().to_string() }))
                                }
                                Err(e) => (false, json!(e)),
                            };
                            let _ = proxy_bg.send_event(UserEvent::LauncherReply {
                                req_id,
                                ok,
                                payload,
                            });
                        });
                    }
                    "importWidget" => {
                        let root = widgets_root.clone();
                        let proxy_bg = proxy.clone();
                        let req_id = req.id;
                        std::thread::spawn(move || {
                            let (ok, payload) = match widget_sdk::pick_kgwidget_file() {
                                Some(file) => match widget_sdk::import_widget_package(&root, &file) {
                                    Ok(manifest) => {
                                        let _ = proxy_bg.send_event(UserEvent::SyncWidgets);
                                        (
                                            true,
                                            serde_json::to_value(manifest).unwrap_or(Value::Null),
                                        )
                                    }
                                    Err(e) => (false, json!(e)),
                                },
                                None => (true, json!({ "cancelled": true })),
                            };
                            let _ = proxy_bg.send_event(UserEvent::LauncherReply {
                                req_id,
                                ok,
                                payload,
                            });
                        });
                    }
                    "fetchWidgetCatalog" => {
                        let root = widgets_root.clone();
                        let proxy_bg = proxy.clone();
                        let req_id = req.id;
                        std::thread::spawn(move || {
                            let (ok, payload) = match widget_sdk::fetch_widget_catalog(&root) {
                                Ok(reg) => {
                                    (true, serde_json::to_value(reg).unwrap_or(Value::Null))
                                }
                                Err(e) => (false, json!(e)),
                            };
                            let _ = proxy_bg.send_event(UserEvent::LauncherReply {
                                req_id,
                                ok,
                                payload,
                            });
                        });
                    }
                    "installCatalogWidget" => {
                        let root = widgets_root.clone();
                        let proxy_bg = proxy.clone();
                        let req_id = req.id;
                        let id = req.params["id"].as_str().unwrap_or("").to_string();
                        let url = req.params["download_url"]
                            .as_str()
                            .unwrap_or("")
                            .to_string();
                        let sha = req.params["sha256"].as_str().unwrap_or("").to_string();
                        let ver = req.params["version"]
                            .as_str()
                            .map(ToString::to_string);
                        std::thread::spawn(move || {
                            let (ok, payload) = match widget_sdk::install_catalog_widget(
                                &root,
                                &id,
                                &url,
                                &sha,
                                ver.as_deref(),
                            ) {
                                Ok(manifest) => {
                                    let _ = proxy_bg.send_event(UserEvent::SyncWidgets);
                                    (true, serde_json::to_value(manifest).unwrap_or(Value::Null))
                                }
                                Err(e) => (false, json!(e)),
                            };
                            let _ = proxy_bg.send_event(UserEvent::LauncherReply {
                                req_id,
                                ok,
                                payload,
                            });
                        });
                    }
                    "uninstallCatalogWidget" => {
                        let id = req.params["id"].as_str().unwrap_or("");
                        let (ok, payload) = match widget_sdk::uninstall_widget(&widgets_root, id) {
                            Ok(()) => {
                                let _ = proxy.send_event(UserEvent::SyncWidgets);
                                (true, json!({ "id": id }))
                            }
                            Err(e) => (false, json!(e)),
                        };
                        let js = format_launcher_resolve(req.id, ok, &payload);
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "checkUpdate" => {
                        let proxy_bg = proxy.clone();
                        let req_id = req.id;
                        std::thread::spawn(move || {
                            let current = env!("CARGO_PKG_VERSION");
                            let found = widget_sdk::check_latest_github_release(current);
                            let payload = match found.as_ref() {
                                Some(info) => json!({
                                    "available": true,
                                    "tag": info.tag,
                                    "url": info.html_url,
                                    "asset_url": info.asset_url,
                                    "asset_sha256": info.asset_sha256,
                                    "current": current,
                                }),
                                None => json!({
                                    "available": false,
                                    "current": current,
                                }),
                            };
                            if found.is_some() {
                                let _ = proxy_bg.send_event(UserEvent::UpdateCheckCompleted {
                                    info: found,
                                    manual: false,
                                });
                            }
                            let _ = proxy_bg.send_event(UserEvent::LauncherReply {
                                req_id,
                                ok: true,
                                payload,
                            });
                        });
                    }
                    "installUpdate" => {
                        let asset_url = req.params["asset_url"].as_str().unwrap_or("").to_string();
                        let tag = req.params["tag"].as_str().unwrap_or("").to_string();
                        let sha256 = req.params["sha256"]
                            .as_str()
                            .map(|s| s.to_string())
                            .filter(|s| !s.is_empty());
                        let root = app_root.clone();
                        let proxy_bg = proxy.clone();
                        let req_id = req.id;
                        std::thread::spawn(move || {
                            match widget_sdk::download_and_stage_update(
                                &root,
                                &asset_url,
                                &tag,
                                sha256.as_deref(),
                            ) {
                                Ok(()) => {
                                    let _ = proxy_bg.send_event(UserEvent::LauncherReply {
                                        req_id,
                                        ok: true,
                                        payload: json!({ "installing": true }),
                                    });
                                    std::thread::sleep(std::time::Duration::from_millis(350));
                                    let _ = proxy_bg.send_event(UserEvent::Quit);
                                }
                                Err(e) => {
                                    let _ = proxy_bg.send_event(UserEvent::LauncherReply {
                                        req_id,
                                        ok: false,
                                        payload: json!(e),
                                    });
                                }
                            }
                        });
                    }
                    "openUrl" => {
                        let url = req.params["url"].as_str().unwrap_or("");
                        let ok = url.starts_with("https://github.com/Leon-Frenzl/kagami");
                        if ok {
                            #[cfg(windows)]
                            {
                                let _ = std::process::Command::new("explorer").arg(url).spawn();
                            }
                        }
                        let js = format_launcher_resolve(req.id, ok, &json!(ok));
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "getDesignState" => {
                        let cfg = app_config.lock().unwrap();
                        let current_wp_id = profiles::current_wallpaper_id();
                        let wp_profiles = profiles::list_profiles(&app_root);
                        let payload = json!({
                            "active_theme": cfg.theme,
                            "grid_snap": cfg.grid_snap,
                            "hide_taskbar": cfg.hide_taskbar,
                            "font_family": cfg.font_family,
                            "auto_wallpaper_profiles": cfg.auto_wallpaper_profiles,
                            "lock_outside_edit": cfg.lock_outside_edit,
                            "osd_enabled": cfg.osd_enabled,
                            "window_opacity_enabled": cfg.window_opacity_enabled,
                            "window_opacity_rules": cfg.window_opacity_rules,
                            "running_app_processes": window_opacity::list_running_app_processes(),
                            "edit_mode": edit_mode,
                            "current_wallpaper_id": current_wp_id,
                            "wallpaper_profiles": wp_profiles,
                            "installed_fonts": win_desktop::list_installed_nerd_fonts(),
                            "browser_sync": browser_sync::status_report(),
                            "sync_adapters": app_sync::adapter_statuses(&app_root, &cfg.sync),
                            "themes": all_themes(),
                            "layouts": layout::all_presets(),
                        });
                        let js = format_launcher_resolve(req.id, true, &payload);
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "syncBrowsersNow" | "syncAllAppsNow" => {
                        let cfg = app_config.lock().unwrap().clone();
                        let palette = resolve_theme(&cfg.theme);
                        theme::sync_external_themes(&app_root, &palette, &cfg.font_family, &cfg.sync);
                        let adapters = app_sync::adapter_statuses(&app_root, &cfg.sync);
                        let js = format_launcher_resolve(req.id, true, &json!({ "adapters": adapters }));
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "setSyncAdapter" => {
                        let id = req.params["id"].as_str().unwrap_or("");
                        let enabled = req.params["enabled"].as_bool().unwrap_or(true);
                        let cfg = {
                            let mut c = app_config.lock().unwrap();
                            match id {
                                "windows_accent" => c.sync.windows_accent = enabled,
                                "vscode" => c.sync.vscode = enabled,
                                "obsidian" => c.sync.obsidian = enabled,
                                "terminal" => c.sync.terminal = enabled,
                                "browser" => c.sync.browser = enabled,
                                "yazi" => c.sync.yazi = enabled,
                                "discord" => c.sync.discord = enabled,
                                "spicetify" => c.sync.spicetify = enabled,
                                _ => {}
                            }
                            let _ = c.save(&app_root);
                            c.clone()
                        };
                        if enabled {
                            let palette = resolve_theme(&cfg.theme);
                            theme::sync_external_themes(&app_root, &palette, &cfg.font_family, &cfg.sync);
                        }
                        let adapters = app_sync::adapter_statuses(&app_root, &cfg.sync);
                        let js = format_launcher_resolve(req.id, true, &json!({ "adapters": adapters }));
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "resetSyncAdapter" => {
                        let id = req.params["id"].as_str().unwrap_or("");
                        let cfg = {
                            let mut c = app_config.lock().unwrap();
                            match id {
                                "windows_accent" => c.sync.windows_accent = false,
                                "vscode" => c.sync.vscode = false,
                                "obsidian" => c.sync.obsidian = false,
                                "browser" => c.sync.browser = false,
                                "yazi" => c.sync.yazi = false,
                                "discord" => c.sync.discord = false,
                                "spicetify" => c.sync.spicetify = false,
                                _ => {}
                            }
                            let _ = c.save(&app_root);
                            c.clone()
                        };
                        let res = app_sync::reset_adapter_by_id(&app_root, id);
                        let adapters = app_sync::adapter_statuses(&app_root, &cfg.sync);
                        let js = match res {
                            Ok(msg) => format_launcher_resolve(
                                req.id,
                                true,
                                &json!({ "message": msg, "adapters": adapters }),
                            ),
                            Err(e) => format_launcher_resolve(req.id, false, &json!(e)),
                        };
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "openLiveNewTab" => {
                        let url = format!("http://127.0.0.1:{}/newtab", browser_sync::NEWTAB_PORT);
                        let res = apps::open_external_target(&url);
                        let js = match res {
                            Ok(()) => format_launcher_resolve(req.id, true, &json!({ "url": url })),
                            Err(e) => format_launcher_resolve(req.id, false, &json!(e)),
                        };
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "openBrowserThemeFolder" => {
                        let folder = app_root.join("chrome-newtab");
                        let res = apps::open_external_target(&folder.to_string_lossy());
                        let js = match res {
                            Ok(()) => format_launcher_resolve(req.id, true, &json!(true)),
                            Err(e) => format_launcher_resolve(req.id, false, &json!(e)),
                        };
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "setAutoWallpaperProfiles" => {
                        let enabled = req.params["enabled"].as_bool().unwrap_or(true);
                        {
                            let mut cfg = app_config.lock().unwrap();
                            cfg.auto_wallpaper_profiles = enabled;
                            let _ = cfg.save(&app_root);
                        }
                        let js = format_launcher_resolve(req.id, true, &json!(enabled));
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "setLockOutsideEdit" => {
                        let locked = req.params["locked"].as_bool().unwrap_or(false);
                        {
                            let mut cfg = app_config.lock().unwrap();
                            cfg.lock_outside_edit = locked;
                            let _ = cfg.save(&app_root);
                        }
                        let js = format_launcher_resolve(req.id, true, &json!(locked));
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "setOsdEnabled" => {
                        let enabled = req.params["enabled"].as_bool().unwrap_or(true);
                        {
                            let mut cfg = app_config.lock().unwrap();
                            cfg.osd_enabled = enabled;
                            let _ = cfg.save(&app_root);
                        }
                        win_desktop::set_osd_enabled(enabled);
                        let js = format_launcher_resolve(req.id, true, &json!(enabled));
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "testOsd" => {
                        let (vol, muted) = win_desktop::get_master_volume().unwrap_or((0.64, false));
                        let _ = proxy.send_event(UserEvent::ShowOsd(osd::OsdPayload::volume(
                            vol, muted,
                        )));
                        let js = format_launcher_resolve(req.id, true, &json!(true));
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "setWindowOpacityEnabled" => {
                        let enabled = req.params["enabled"].as_bool().unwrap_or(true);
                        let rules = {
                            let mut cfg = app_config.lock().unwrap();
                            cfg.window_opacity_enabled = enabled;
                            let _ = cfg.save(&app_root);
                            cfg.window_opacity_rules.clone()
                        };
                        window_opacity::update_rules(enabled, rules);
                        let js = format_launcher_resolve(req.id, true, &json!(enabled));
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "listRunningAppProcesses" => {
                        let running = window_opacity::list_running_app_processes();
                        let rules = app_config.lock().unwrap().window_opacity_rules.clone();
                        let js = format_launcher_resolve(
                            req.id,
                            true,
                            &json!({ "running": running, "rules": rules }),
                        );
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "upsertWindowOpacityRule" => {
                        let proc_norm = window_opacity::normalize_process_name(
                            req.params["process"].as_str().unwrap_or(""),
                        );
                        if proc_norm.is_empty() || window_opacity::is_excluded_process(&proc_norm) {
                            let js = format_launcher_resolve(
                                req.id,
                                false,
                                &json!("Browser und Kagami sind von Fenster-Transparenz ausgenommen."),
                            );
                            let _ = launcher_webview.evaluate_script(&js);
                        } else {
                            let active = req.params["active_opacity"]
                                .as_u64()
                                .unwrap_or(92)
                                .clamp(40, 100) as u8;
                            let inactive = req.params["inactive_opacity"]
                                .as_u64()
                                .unwrap_or(82)
                                .clamp(40, 100) as u8;
                            let enabled = req.params["enabled"].as_bool().unwrap_or(true);
                            let (global_en, rules) = {
                                let mut cfg = app_config.lock().unwrap();
                                if let Some(existing) = cfg
                                    .window_opacity_rules
                                    .iter_mut()
                                    .find(|r| r.process == proc_norm)
                                {
                                    existing.active_opacity = active;
                                    existing.inactive_opacity = inactive;
                                    existing.enabled = enabled;
                                } else {
                                    cfg.window_opacity_rules.push(config::WindowOpacityRule {
                                        process: proc_norm.clone(),
                                        active_opacity: active,
                                        inactive_opacity: inactive,
                                        enabled,
                                    });
                                }
                                let _ = cfg.save(&app_root);
                                (cfg.window_opacity_enabled, cfg.window_opacity_rules.clone())
                            };
                            window_opacity::update_rules(global_en, rules.clone());
                            let js = format_launcher_resolve(
                                req.id,
                                true,
                                &json!({ "rules": rules }),
                            );
                            let _ = launcher_webview.evaluate_script(&js);
                        }
                    }
                    "deleteWindowOpacityRule" => {
                        let proc_norm = window_opacity::normalize_process_name(
                            req.params["process"].as_str().unwrap_or(""),
                        );
                        let (global_en, rules) = {
                            let mut cfg = app_config.lock().unwrap();
                            cfg.window_opacity_rules.retain(|r| r.process != proc_norm);
                            let _ = cfg.save(&app_root);
                            (cfg.window_opacity_enabled, cfg.window_opacity_rules.clone())
                        };
                        window_opacity::update_rules(global_en, rules.clone());
                        let js = format_launcher_resolve(
                            req.id,
                            true,
                            &json!({ "rules": rules }),
                        );
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "exportRiceBundle" => {
                        let req_id = req.id;
                        let name = req.params["name"]
                            .as_str()
                            .unwrap_or("Kagami Rice")
                            .to_string();
                        let cfg_snap = app_config.lock().unwrap().clone();
                        let app_bg = app_root.clone();
                        let wid_bg = widgets_root.clone();
                        let proxy_bg = proxy.clone();
                        std::thread::spawn(move || {
                            let default_file = rice_bundle::default_export_filename(&name);
                            let Some(dst) = win_desktop::pick_save_rice_path(&default_file) else {
                                let _ = proxy_bg.send_event(UserEvent::LauncherReply {
                                    req_id,
                                    ok: true,
                                    payload: json!({ "cancelled": true }),
                                });
                                return;
                            };
                            match rice_bundle::export_bundle_to_path(
                                &app_bg,
                                &wid_bg,
                                &cfg_snap,
                                &name,
                                &dst,
                                None,
                                None,
                            ) {
                                Ok(res) => {
                                    let _ = proxy_bg.send_event(UserEvent::LauncherReply {
                                        req_id,
                                        ok: true,
                                        payload: json!(res),
                                    });
                                }
                                Err(e) => {
                                    let _ = proxy_bg.send_event(UserEvent::LauncherReply {
                                        req_id,
                                        ok: false,
                                        payload: json!(e),
                                    });
                                }
                            }
                        });
                    }
                    "importRiceBundle" => {
                        let req_id = req.id;
                        let mut cfg_snap = app_config.lock().unwrap().clone();
                        let app_bg = app_root.clone();
                        let wid_bg = widgets_root.clone();
                        let proxy_bg = proxy.clone();
                        std::thread::spawn(move || {
                            let Some(src) = win_desktop::pick_open_rice_path() else {
                                let _ = proxy_bg.send_event(UserEvent::LauncherReply {
                                    req_id,
                                    ok: true,
                                    payload: json!({ "cancelled": true }),
                                });
                                return;
                            };
                            let result = rice_bundle::import_bundle_from_path(
                                &app_bg,
                                &wid_bg,
                                &mut cfg_snap,
                                &src,
                                true,
                                None,
                            );
                            let _ = proxy_bg.send_event(UserEvent::ApplyImportedRice {
                                req_id,
                                result,
                                new_cfg: cfg_snap,
                            });
                        });
                    }
                    "toggleEditMode" => {
                        let desired = req.params.get("active").and_then(|v| v.as_bool());
                        let hide_launcher = req.params["hide_launcher"].as_bool().unwrap_or(false);
                        let next_state = desired.unwrap_or(!edit_mode);
                        if next_state != edit_mode {
                            let _ = proxy.send_event(UserEvent::ToggleEditMode);
                        }
                        if hide_launcher {
                            launcher_visible = false;
                            launcher_window.set_visible(false);
                        }
                        let js = format_launcher_resolve(req.id, true, &json!(next_state));
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "saveWallpaperProfile" => {
                        let label = req.params["label"].as_str();
                        let res = match profiles::current_wallpaper_id() {
                            Some(wp_id) => {
                                let cfg = app_config.lock().unwrap().clone();
                                let mut prof = profiles::capture_current_profile(
                                    &widgets_root,
                                    &cfg,
                                    &wp_id,
                                    label,
                                );
                                prof.thumbnail_data_url =
                                    profiles::snapshot_wallpaper_assets(&app_root, &wp_id);
                                profiles::save_profile(&app_root, &prof).map(|_| prof)
                            }
                            None => Err("Aktives Windows-Wallpaper konnte nicht ermittelt werden.".into()),
                        };
                        let js = match res {
                            Ok(prof) => format_launcher_resolve(
                                req.id,
                                true,
                                &json!({
                                    "wallpaper_id": prof.wallpaper_id,
                                    "label": prof.label,
                                    "widget_count": prof.widgets.len(),
                                }),
                            ),
                            Err(e) => format_launcher_resolve(req.id, false, &json!(e)),
                        };
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "applyWallpaperProfile" => {
                        let id = req.params["id"].as_str().unwrap_or("");
                        let res = match profiles::load_profile(&app_root, id) {
                            Some(prof) => {
                                // Also switch the Windows wallpaper itself if a local copy was saved
                                let _ = profiles::switch_wallpaper_for_profile(&app_root, id);
                                let applied_data = {
                                    let mut cfg = app_config.lock().unwrap();
                                    profiles::apply_profile_to_disk(
                                        &app_root,
                                        &widgets_root,
                                        &mut cfg,
                                        &prof,
                                    )
                                };
                                match applied_data {
                                    Ok(data_list) => {
                                        let (theme_id, font_family) = {
                                            let cfg = app_config.lock().unwrap();
                                            (cfg.theme.clone(), cfg.font_family.clone())
                                        };
                                        let palette = resolve_theme(&theme_id);
                                        sync_widgets(
                                            event_loop_target,
                                            &proxy,
                                            &mut web_context,
                                            &widgets_root,
                                            &palette,
                                            &font_family,
                                            &mut active_widgets,
                                            &mut window_to_widget,
                                        );
                                        broadcast_theme(&active_widgets, &palette);
                                        let fjs = font_apply_js(&font_family);
                                        let _ = spotlight_webview.evaluate_script(&fjs);
                                        let _ = spotlight_webview
                                            .evaluate_script(&theme_apply_js(&palette));
                                        #[cfg(windows)]
                                        win_desktop::set_glass_blur_tone(
                                            spotlight_window.hwnd(),
                                            theme::is_light_palette(&palette),
                                        );
                                        {
                                            let sync_cfg = app_config.lock().unwrap().sync.clone();
                                            theme::sync_external_themes(&app_root, &palette, &font_family, &sync_cfg);
                                        }
                                        for w in active_widgets.values() {
                                            let _ = w.webview.evaluate_script(&fjs);
                                        }
                                        for (wid, data_map) in data_list {
                                            if let Some(w) = active_widgets.get(&wid) {
                                                let encoded = serde_json::to_string(&data_map)
                                                    .unwrap_or_else(|_| "{}".to_string());
                                                let push_js = format!(
                                                    "window.dispatchEvent(new CustomEvent('kagami:widget-settings', {{ detail: {} }}));",
                                                    encoded
                                                );
                                                let _ = w.webview.evaluate_script(&push_js);
                                            }
                                        }
                                        Ok(prof.label)
                                    }
                                    Err(e) => Err(e),
                                }
                            }
                            None => Err("Wallpaper-Profil nicht gefunden.".into()),
                        };
                        let js = match res {
                            Ok(label) => format_launcher_resolve(req.id, true, &json!({ "label": label })),
                            Err(e) => format_launcher_resolve(req.id, false, &json!(e)),
                        };
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "deleteWallpaperProfile" => {
                        let id = req.params["id"].as_str().unwrap_or("");
                        let js = match profiles::delete_profile(&app_root, id) {
                            Ok(()) => format_launcher_resolve(req.id, true, &json!(true)),
                            Err(e) => format_launcher_resolve(req.id, false, &json!(e)),
                        };
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "setFontFamily" => {
                        let clean = sanitize_font_family(
                            req.params["font"].as_str().unwrap_or(""),
                        );
                        {
                            let mut cfg = app_config.lock().unwrap();
                            cfg.font_family = clean.clone();
                            let _ = cfg.save(&app_root);
                        }
                        let fjs = font_apply_js(&clean);
                        let _ = spotlight_webview.evaluate_script(&fjs);
                        let _ = osd_webview.evaluate_script(&fjs);
                        for w in active_widgets.values() {
                            let _ = w.webview.evaluate_script(&fjs);
                        }
                        {
                            let cfg = app_config.lock().unwrap().clone();
                            let palette = resolve_theme(&cfg.theme);
                            if cfg.sync.terminal {
                                theme::sync_terminal_font(&clean);
                            }
                            theme::sync_external_themes(&app_root, &palette, &clean, &cfg.sync);
                        }
                        let js = format_launcher_resolve(req.id, true, &json!({ "font": clean }));
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "setTaskbarHidden" => {
                        let hidden = req.params["hidden"].as_bool().unwrap_or(false);
                        {
                            let mut cfg = app_config.lock().unwrap();
                            cfg.hide_taskbar = hidden;
                            let _ = cfg.save(&app_root);
                        }
                        win_desktop::set_taskbar_visible(!hidden);
                        let js = format_launcher_resolve(req.id, true, &json!(hidden));
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "setTheme" => {
                        let theme_id = req.params["id"].as_str().unwrap_or("aether").to_string();
                        let palette = resolve_theme(&theme_id);
                        {
                            let mut cfg = app_config.lock().unwrap();
                            cfg.theme = palette.id.clone();
                            let _ = cfg.save(&app_root);
                        }
                        broadcast_theme(&active_widgets, &palette);
                        let tjs = theme_apply_js(&palette);
                        let _ = spotlight_webview.evaluate_script(&tjs);
                        let _ = osd_webview.evaluate_script(&tjs);
                        #[cfg(windows)]
                        {
                            let is_light = theme::is_light_palette(&palette);
                            win_desktop::set_glass_blur_tone(spotlight_window.hwnd(), is_light);
                            win_desktop::set_glass_blur_tone(osd_window.hwnd(), is_light);
                        }
                        {
                            let cfg = app_config.lock().unwrap().clone();
                            theme::sync_external_themes(&app_root, &palette, &cfg.font_family, &cfg.sync);
                        }
                        let js = format_launcher_resolve(
                            req.id,
                            true,
                            &serde_json::to_value(palette).unwrap_or(Value::Null),
                        );
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "setGridSnap" => {
                        let grid = req.params["grid"].as_u64().unwrap_or(16).min(64) as u32;
                        {
                            let mut cfg = app_config.lock().unwrap();
                            cfg.grid_snap = grid;
                            let _ = cfg.save(&app_root);
                        }
                        let js = format_launcher_resolve(req.id, true, &json!(grid));
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "applyLayout" => {
                        let preset_id = req.params["id"].as_str().unwrap_or("dual_wing");
                        let grid = app_config.lock().unwrap().grid_snap;
                        let (sw, sh) = win_desktop::primary_screen_size();
                        let res = layout::apply_preset(preset_id, &widgets_root, sw, sh, grid);
                        let js = match res {
                            Ok(()) => {
                                let _ = proxy.send_event(UserEvent::SyncWidgets);
                                format_launcher_resolve(req.id, true, &json!(true))
                            }
                            Err(e) => format_launcher_resolve(req.id, false, &json!(e)),
                        };
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "listMonitors" => {
                        let mons = win_desktop::list_monitors();
                        let js = format_launcher_resolve(
                            req.id,
                            true,
                            &serde_json::to_value(mons).unwrap_or(json!([])),
                        );
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "moveWidgetToMonitor" => {
                        let id = req.params["id"].as_str().unwrap_or("");
                        let target_idx = req.params["monitor"].as_u64().unwrap_or(0) as usize;
                        let monitors = win_desktop::list_monitors();
                        let grid = app_config.lock().unwrap().grid_snap;
                        if is_valid_widget_id(id)
                            && let Some(target_mon) = monitors.get(target_idx) {
                                let dir = widgets_root.join(id);
                                if let Ok(mut m) = load_widget_manifest(&dir) {
                                    let cur_mon = win_desktop::monitor_for_rect(
                                        m.x, m.y, m.width, m.height,
                                    );
                                    // Preserve relative placement ratio on the target monitor
                                    let rel_x = (m.x - cur_mon.x) as f64 / cur_mon.width.max(1) as f64;
                                    let rel_y = (m.y - cur_mon.y) as f64 / cur_mon.height.max(1) as f64;
                                    let max_x = target_mon.x + (target_mon.width as i32 - m.width as i32).max(0);
                                    let max_y = target_mon.y + (target_mon.height as i32 - m.height as i32).max(0);
                                    let new_x = layout::snap_coord(
                                        (target_mon.x + (rel_x * target_mon.width as f64).round() as i32)
                                            .clamp(target_mon.x, max_x),
                                        grid,
                                    );
                                    let new_y = layout::snap_coord(
                                        (target_mon.y + (rel_y * target_mon.height as f64).round() as i32)
                                            .clamp(target_mon.y, max_y),
                                        grid,
                                    );
                                    m.x = new_x;
                                    m.y = new_y;
                                    m.monitor = Some(target_mon.index);
                                    let _ = save_widget_manifest(&dir, &m);

                                    if let Some(w) = active_widgets.get_mut(id) {
                                        w.manifest.x = new_x;
                                        w.manifest.y = new_y;
                                        w.manifest.monitor = Some(target_mon.index);
                                        w.window.set_outer_position(PhysicalPosition::new(new_x, new_y));
                                        let push = format!(
                                            "window.dispatchEvent(new CustomEvent('kagami:moved', {{ detail: {{ x: {}, y: {} }} }}));",
                                            new_x, new_y
                                        );
                                        let _ = w.webview.evaluate_script(&push);
                                    } else {
                                        let _ = proxy.send_event(UserEvent::SyncWidgets);
                                    }
                                }
                            }
                        let js = format_launcher_resolve(req.id, true, &json!(true));
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "listWidgets" => {
                        let list: Vec<Value> = discover_widgets(&widgets_root)
                            .into_iter()
                            .map(|(_, m)| {
                                let mon = win_desktop::monitor_for_rect(m.x, m.y, m.width, m.height);
                                let mut v = serde_json::to_value(&m).unwrap_or(json!({}));
                                if let Some(obj) = v.as_object_mut() {
                                    obj.insert("active_monitor".into(), json!(mon.index));
                                }
                                v
                            })
                            .collect();
                        let js = format_launcher_resolve(
                            req.id,
                            true,
                            &Value::Array(list),
                        );
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "getWidgetSettings" => {
                        let id = req.params["id"].as_str().unwrap_or("");
                        let payload = if is_valid_widget_id(id) {
                            Value::Object(read_storage_map(&widgets_root.join(id)))
                        } else {
                            json!({})
                        };
                        let js = format_launcher_resolve(req.id, true, &payload);
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "updateWidgetSettings" => {
                        let id = req.params["id"].as_str().unwrap_or("");
                        let patch = req.params.get("settings").and_then(|v| v.as_object());
                        let res = if is_valid_widget_id(id) {
                            let dir = widgets_root.join(id);
                            let mut map = read_storage_map(&dir);
                            if let Some(obj) = patch {
                                for (k, v) in obj {
                                    map.insert(k.clone(), v.clone());
                                }
                            }
                            write_storage_map(&dir, &map).map(|()| Value::Object(map))
                        } else {
                            Err("Invalid widget ID".into())
                        };
                        let js = match res {
                            Ok(full_map) => {
                                if let Some(w) = active_widgets.get(id) {
                                    let encoded = serde_json::to_string(&full_map)
                                        .unwrap_or_else(|_| "{}".to_string());
                                    let push_js = format!(
                                        "window.dispatchEvent(new CustomEvent('kagami:widget-settings', {{ detail: {} }}));",
                                        encoded
                                    );
                                    let _ = w.webview.evaluate_script(&push_js);
                                }
                                format_launcher_resolve(req.id, true, &full_map)
                            }
                            Err(e) => format_launcher_resolve(req.id, false, &json!(e)),
                        };
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "toggleWidget" => {
                        let id = req.params["id"].as_str().unwrap_or("");
                        let enabled = req.params["enabled"].as_bool().unwrap_or(true);
                        if is_valid_widget_id(id) {
                            let dir = widgets_root.join(id);
                            if let Ok(mut m) = load_widget_manifest(&dir) {
                                m.enabled = enabled;
                                let _ = save_widget_manifest(&dir, &m);
                                let _ = proxy.send_event(UserEvent::SyncWidgets);
                            }
                        }
                        let js = format_launcher_resolve(req.id, true, &json!(true));
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "setWidgetScale" => {
                        let id = req.params["id"].as_str().unwrap_or("");
                        let raw_scale = req.params["scale"].as_f64().unwrap_or(1.0);
                        let scale = normalize_widget_scale(raw_scale);
                        let res = if is_valid_widget_id(id) {
                            if let Some(w) = active_widgets.get_mut(id) {
                                apply_active_widget_scale(w, scale, true)
                            } else {
                                let dir = widgets_root.join(id);
                                load_widget_manifest(&dir).and_then(|mut m| {
                                    m.scale = scale;
                                    save_widget_manifest(&dir, &m)?;
                                    Ok(scale)
                                })
                            }
                        } else {
                            Err("Invalid widget ID".into())
                        };
                        let js = match res {
                            Ok(s) => format_launcher_resolve(req.id, true, &json!({ "scale": s })),
                            Err(e) => format_launcher_resolve(req.id, false, &json!(e)),
                        };
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "reloadWidget" => {
                        let id = req.params["id"].as_str().unwrap_or("");
                        if let Some(w) = active_widgets.get_mut(id) {
                            if let Ok(m) = load_widget_manifest(&w.dir) {
                                w.manifest = m;
                            }
                            if let Ok(html) = fs::read_to_string(w.dir.join("index.html")) {
                                w.html_hash = hash_str(&html);
                            }
                            reload_nonce = reload_nonce.wrapping_add(1);
                            let url = kagami_url(&format!(
                                "/widgets/{}/index.html?v={}&r={}",
                                id, w.html_hash, reload_nonce
                            ));
                            let _ = w.webview.load_url(&url);
                        } else {
                            let _ = proxy.send_event(UserEvent::SyncWidgets);
                        }
                        let js = format_launcher_resolve(req.id, true, &json!(true));
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    "deleteWidget" => {
                        let id = req.params["id"].as_str().unwrap_or("");
                        if is_valid_widget_id(id) {
                            let dir = widgets_root.join(id);
                            if dir.is_dir() {
                                let _ = fs::remove_dir_all(&dir);
                            }
                            let _ = proxy.send_event(UserEvent::SyncWidgets);
                        }
                        let js = format_launcher_resolve(req.id, true, &json!(true));
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                    _ => {
                        let js = format_launcher_resolve(
                            req.id,
                            false,
                            &json!(format!("Unknown launcher method '{}'", req.method)),
                        );
                        let _ = launcher_webview.evaluate_script(&js);
                    }
                }
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if let Some((ref lwin, _)) = launcher_instance
                    && window_id == lwin.id() {
                        launcher_visible = false;
                        lwin.set_visible(false);
                    }
                if window_id == spotlight_win_id {
                    let _ = proxy.send_event(UserEvent::CloseSpotlight);
                }
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::Focused(false),
                ..
            } => {
                #[cfg(windows)]
                let still_foreground =
                    win_desktop::current_foreground_hwnd() == spotlight_window.hwnd();
                #[cfg(not(windows))]
                let still_foreground = false;

                if window_id == spotlight_win_id
                    && spotlight_visible
                    && !still_foreground
                    && spotlight_opened_at.elapsed() > std::time::Duration::from_millis(300)
                {
                    spotlight_closed_by_blur_at = Some(std::time::Instant::now());
                    spotlight_visible = false;
                    win_desktop::set_spotlight_open_state(false);
                    if f24_close_registered {
                        if let Some(ref mgr) = hotkey_manager {
                            let _ = mgr.unregister(spotlight_f24_close_hotkey);
                        }
                        f24_close_registered = false;
                    }
                    spotlight_window.set_visible(false);
                    #[cfg(windows)]
                    win_desktop::hide_window_now(spotlight_window.hwnd());
                    if app_config.lock().unwrap().hide_taskbar {
                        win_desktop::dismiss_windows_start_or_search();
                        std::thread::spawn(|| {
                            for delay in [35u64, 90, 180] {
                                std::thread::sleep(std::time::Duration::from_millis(delay));
                                win_desktop::dismiss_windows_start_or_search();
                            }
                        });
                    }
                }
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::Moved(pos),
                ..
            } => {
                // Keep in-memory coordinates fresh; final grid snap & manifest write happen on WM_EXITSIZEMOVE
                if let Some(widget_id) = window_to_widget.get(&window_id).cloned()
                    && let Some(w) = active_widgets.get_mut(&widget_id) {
                        w.manifest.x = pos.x;
                        w.manifest.y = pos.y;
                    }
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{edit_mode_apply_js, next_clock_tick_delay_ms, normalize_widget_scale};

    #[test]
    fn clock_tick_delay_targets_next_minute_and_caps_for_sleep_recovery() {
        // 58.200s into a minute -> 1850ms until :00 + 50ms
        assert_eq!(next_clock_tick_delay_ms(58_200), 1_850);
        // 10.000s into a minute -> capped at 5000ms so sleep/resume heals quickly
        assert_eq!(next_clock_tick_delay_ms(10_000), 5_000);
        // Exactly at minute boundary -> 5000ms cap (next minute is 60_050ms away)
        assert_eq!(next_clock_tick_delay_ms(120_000), 5_000);
        // 59.990s -> clamped to at least 100ms
        assert_eq!(next_clock_tick_delay_ms(59_990), 100);
    }

    #[test]
    fn normalize_widget_scale_clamps_and_rounds() {
        assert_eq!(normalize_widget_scale(0.1), 0.5);
        assert_eq!(normalize_widget_scale(2.4), 1.5);
        assert_eq!(normalize_widget_scale(1.126), 1.13);
        assert_eq!(normalize_widget_scale(f64::NAN), 1.0);
        assert_eq!(normalize_widget_scale(f64::INFINITY), 1.0);
    }

    #[test]
    fn edit_mode_apply_js_includes_controls_and_teardown() {
        let on = edit_mode_apply_js(true, "Depth Clock");
        assert!(on.contains("__df_edit_overlay"));
        assert!(on.contains("__df_eb_resize"));
        assert!(on.contains("edit.getState"));
        assert!(on.contains("depth_mode"));

        let off = edit_mode_apply_js(false, "Depth Clock");
        assert!(off.contains("const active = false;"));
        assert!(off.contains("__dfEditKeyHandler"));
    }
}
