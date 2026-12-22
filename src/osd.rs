/// SwayOSD-style floating glass overlay HTML/CSS/JS rendered inside DeskForge's
/// click-through, no-activate, Acrylic-blurred OSD WebView window.
pub const OSD_HTML: &str = r#"<!doctype html>
<html lang="de">
<head>
<meta charset="utf-8" />
<style>
  :root {
    --df-fg: #f4f6fa;
    --df-fg-muted: rgba(244, 246, 250, 0.62);
    --df-accent: #c59659;
    --df-accent-glow: rgba(197, 150, 89, 0.42);
    --df-line: rgba(255, 255, 255, 0.14);
    --mono: "JetBrainsMono NF", "JetBrainsMono Nerd Font", "Cascadia Code", Consolas, monospace;
    --sans: "Segoe UI Variable Display", "Segoe UI", system-ui, sans-serif;
  }

  *, *::before, *::after { box-sizing: border-box; }
  html, body {
    margin: 0;
    padding: 0;
    width: 100%;
    height: 100%;
    background: transparent !important;
    overflow: hidden;
    user-select: none;
    pointer-events: none;
    font-family: var(--sans);
    -webkit-font-smoothing: antialiased;
  }

  .pill {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 0 18px;
    border-radius: 8px;
    background: linear-gradient(180deg, rgba(16, 17, 21, 0.72) 0%, rgba(11, 12, 16, 0.64) 100%);
    border: 1px solid rgba(255, 255, 255, 0.13);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.10);
    color: var(--df-fg);
    opacity: 0;
    transform: translateY(6px) scale(0.97);
    transition: opacity 0.16s cubic-bezier(0.16, 1, 0.3, 1), transform 0.18s cubic-bezier(0.16, 1, 0.3, 1);
  }
  .pill.visible {
    opacity: 1;
    transform: translateY(0) scale(1);
  }

  .ico {
    width: 22px;
    height: 22px;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--df-accent);
    filter: drop-shadow(0 0 8px var(--df-accent-glow));
  }
  .ico svg {
    width: 20px;
    height: 20px;
  }
  .pill.muted .ico {
    color: var(--df-fg-muted);
    filter: none;
  }

  .center {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .top-row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 10px;
  }
  .label {
    font-family: var(--mono);
    font-size: 10.5px;
    font-weight: 600;
    letter-spacing: 0.14em;
    text-transform: uppercase;
    color: var(--df-fg-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .val {
    font-family: var(--mono);
    font-size: 13px;
    font-weight: 700;
    letter-spacing: 0.02em;
    font-variant-numeric: tabular-nums;
    color: var(--df-fg);
    white-space: nowrap;
  }
  .pill.muted .val {
    color: var(--df-fg-muted);
  }

  .track {
    width: 100%;
    height: 5px;
    border-radius: 99px;
    background: rgba(255, 255, 255, 0.13);
    overflow: hidden;
  }
  .track.hidden {
    display: none;
  }
  .fill {
    height: 100%;
    width: 0%;
    border-radius: 99px;
    background: var(--df-accent);
    box-shadow: 0 0 10px var(--df-accent-glow);
    transition: width 0.08s cubic-bezier(0.16, 1, 0.3, 1);
  }
  .pill.muted .fill {
    background: rgba(255, 255, 255, 0.30);
    box-shadow: none;
  }

  /* Light Porcelain Mode (auto-applied on bright/white wallpapers) */
  body.light-theme .pill {
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.80) 0%, rgba(246, 248, 252, 0.72) 100%);
    border-color: rgba(20, 22, 26, 0.12);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.92);
  }
  body.light-theme .ico {
    filter: none;
  }
  body.light-theme .track {
    background: rgba(20, 22, 26, 0.12);
  }
  body.light-theme .fill {
    box-shadow: none;
  }
  body.light-theme .pill.muted .fill {
    background: rgba(20, 22, 26, 0.28);
  }

  @media (prefers-reduced-motion: reduce) {
    .pill, .fill { transition: none !important; }
  }
</style>
</head>
<body>
  <div id="pill" class="pill">
    <div id="ico" class="ico"></div>
    <div class="center">
      <div class="top-row">
        <span id="lbl" class="label">VOLUME</span>
        <span id="val" class="val">50%</span>
      </div>
      <div id="track" class="track">
        <div id="fill" class="fill"></div>
      </div>
    </div>
  </div>
<script>
const ICONS = {
  vol_high: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/><path d="M19.07 4.93a10 10 0 0 1 0 14.14"/></svg>',
  vol_low: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/></svg>',
  vol_mute: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><line x1="23" y1="9" x2="17" y2="15"/><line x1="17" y1="9" x2="23" y2="15"/></svg>',
  play_pause: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="5 4 15 12 5 20 5 4"/><line x1="19" y1="5" x2="19" y2="19"/></svg>',
  next: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="5 4 15 12 5 20 5 4"/><line x1="19" y1="5" x2="19" y2="19"/></svg>',
  prev: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="19 20 9 12 19 4 19 20"/><line x1="5" y1="19" x2="5" y2="5"/></svg>',
  caps: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 4l7 8h-4v6H9v-6H5l7-8z"/><line x1="8" y1="21" x2="16" y2="21"/></svg>',
  update: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3v12"/><path d="m7 10 5 5 5-5"/><path d="M5 21h14"/></svg>',
};

function syncLightMode(theme) {
  const fg = (theme && theme.fg) || getComputedStyle(document.documentElement).getPropertyValue('--df-fg').trim();
  const hex = fg.replace('#', '');
  if (hex.length === 6) {
    const r = parseInt(hex.slice(0, 2), 16) / 255;
    const g = parseInt(hex.slice(2, 4), 16) / 255;
    const b = parseInt(hex.slice(4, 6), 16) / 255;
    const lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    document.body.classList.toggle('light-theme', lum < 0.38);
  }
}

window.addEventListener('deskforge:theme', (e) => syncLightMode(e.detail));
syncLightMode(window.__deskforgeTheme);

window.showOsd = (payload) => {
  const pill = document.getElementById('pill');
  const ico = document.getElementById('ico');
  const lbl = document.getElementById('lbl');
  const val = document.getElementById('val');
  const track = document.getElementById('track');
  const fill = document.getElementById('fill');
  if (!pill || !payload) return;

  const iconKey = payload.icon || 'vol_high';
  ico.innerHTML = ICONS[iconKey] || ICONS.vol_high;
  lbl.textContent = payload.label || 'VOLUME';
  val.textContent = payload.value_text || '';
  pill.classList.toggle('muted', !!payload.muted);

  if (typeof payload.percent === 'number' && Number.isFinite(payload.percent)) {
    const pct = Math.max(0, Math.min(100, Math.round(payload.percent)));
    track.classList.remove('hidden');
    fill.style.width = pct + '%';
  } else {
    track.classList.add('hidden');
  }

  pill.classList.add('visible');
};

window.hideOsd = () => {
  const pill = document.getElementById('pill');
  if (pill) pill.classList.remove('visible');
};
</script>
</body>
</html>
"#;

#[derive(Debug, Clone)]
pub struct OsdPayload {
    pub icon: String,
    pub label: String,
    pub value_text: String,
    pub percent: Option<u8>,
    pub muted: bool,
}

impl OsdPayload {
    pub fn volume(scalar: f32, muted: bool) -> Self {
        let pct = (scalar.clamp(0.0, 1.0) * 100.0).round() as u8;
        let icon = if muted || pct == 0 {
            "vol_mute"
        } else if pct < 45 {
            "vol_low"
        } else {
            "vol_high"
        };
        Self {
            icon: icon.into(),
            label: if muted { "STUMM".into() } else { "LAUTSTÄRKE".into() },
            value_text: if muted { "MUTE".into() } else { format!("{}%", pct) },
            percent: Some(pct),
            muted,
        }
    }

    pub fn capslock(on: bool) -> Self {
        Self {
            icon: "caps".into(),
            label: "FESTSTELLTASTE".into(),
            value_text: if on { "AN".into() } else { "AUS".into() },
            percent: None,
            muted: !on,
        }
    }

    pub fn media(kind: &str) -> Self {
        let (icon, label, value_text) = match kind {
            "next" => ("next", "MEDIEN", "NÄCHSTER"),
            "prev" => ("prev", "MEDIEN", "VORHERIGER"),
            _ => ("play_pause", "MEDIEN", "PLAY / PAUSE"),
        };
        Self {
            icon: icon.into(),
            label: label.into(),
            value_text: value_text.into(),
            percent: None,
            muted: false,
        }
    }

    pub fn update_status(label: &str, value_text: &str, percent: Option<u8>) -> Self {
        Self {
            icon: "update".into(),
            label: label.into(),
            value_text: value_text.into(),
            percent,
            muted: false,
        }
    }

    pub fn to_js_call(&self) -> String {
        let json = serde_json::json!({
            "icon": self.icon,
            "label": self.label,
            "value_text": self.value_text,
            "percent": self.percent,
            "muted": self.muted,
        });
        format!("window.showOsd && window.showOsd({});", json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_payload_formats_states_accurately() {
        let high = OsdPayload::volume(0.82, false);
        assert_eq!(high.icon, "vol_high");
        assert_eq!(high.percent, Some(82));
        assert_eq!(high.value_text, "82%");
        assert!(!high.muted);

        let low = OsdPayload::volume(0.24, false);
        assert_eq!(low.icon, "vol_low");
        assert_eq!(low.percent, Some(24));

        let muted = OsdPayload::volume(0.55, true);
        assert_eq!(muted.icon, "vol_mute");
        assert_eq!(muted.value_text, "MUTE");
        assert!(muted.muted);
    }

    #[test]
    fn capslock_and_media_payloads_omit_progress_bar() {
        let caps = OsdPayload::capslock(true);
        assert_eq!(caps.value_text, "AN");
        assert_eq!(caps.percent, None);
        assert!(!caps.muted);

        let media = OsdPayload::media("next");
        assert_eq!(media.icon, "next");
        assert_eq!(media.percent, None);
    }
}
