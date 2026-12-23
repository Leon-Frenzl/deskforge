# Kagami Widget SDK

Build, customize, and share Windows desktop widgets with plain HTML, CSS, and JavaScript. Kagami watches `widgets/` and hot-reloads edits immediately.

## 1. Quickstart (20 Lines)

Create a new widget in **Kagami Studio (`Ctrl+Alt+W → Widgets → + Neues Widget`)**, or add two files under `widgets/<widget-id>/`:

### `widgets/hello-hud/widget.toml`
```toml
id = "hello-hud"
name = "Hello HUD"
x = 120
y = 120
width = 320
height = 140
scale = 1.0
enabled = true
locked = false
monitor = 0

[permissions]
system_stats = false
http = false
storage = true
shell = []
```

### `widgets/hello-hud/index.html`
```html
<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<link rel="stylesheet" href="/sdk/base.css" />
</head>
<body>
  <div class="kg-card" data-kagami-drag>
    <div class="kg-head">
      <span class="kg-title">Hello HUD</span>
      <span class="kg-meta">LIVE</span>
    </div>
    <div class="kg-value">Ready</div>
    <div class="kg-sub">Edit index.html to see instant hot-reload.</div>
  </div>
</body>
</html>
```

## 2. Built-in Design Kit (`/sdk/base.css`)

Link `/sdk/base.css` to inherit Kagami's typography, global Nerd Font, transparent surface rules, and adaptive wallpaper theme variables:

- **Layout:** `.kg-card`, `.kg-glass`, `.kg-head`, `.kg-row`
- **Typography:** `.kg-title`, `.kg-meta`, `.kg-value`, `.kg-sub`
- **Controls:** `.kg-bar`, `.kg-bar-fill`, `.kg-btn`, `.kg-input`
- **CSS Variables (auto-synced to wallpaper & theme):**
  - `--kg-fg`, `--kg-fg-muted`
  - `--kg-accent`, `--kg-accent-2`, `--kg-accent-glow`
  - `--kg-line`, `--kg-shadow`, `--kg-surface`, `--kg-surface-2`, `--kg-border`
  - `--kg-font` (reflects the global Nerd Font selected in Studio)

## 3. `window.kagami` API

- `window.kagami.isVisible()` — `false` while the widget's monitor is covered by a maximized/fullscreen window.
- `await window.kagami.getSystemStats()` — CPU, RAM, network, disks, uptime, hostname (`permissions.system_stats = true`).
- `await window.kagami.getGpuStats()` — Direct NVML GPU utilization, VRAM, temperature, power.
- `await window.kagami.getMedia()` / `.mediaControl('toggle' | 'next' | 'previous')` / `.mediaSeek(secs)`
- `await window.kagami.getAudioSpectrum()` — Live WASAPI loopback 32-band FFT (`{ active, rms, bands }`).
- `await window.kagami.getDepthMask(sensitivity, mode)` — Returns `{ mask_url, source, x, y, width, height }` served as binary PNG over `/depth-mask/<id>`.
- `await window.kagami.getTheme()` — Active adaptive per-widget palette.
- `await window.kagami.storage.get(key)` / `.set(key, value)` / `.getAll()` — Stored in `data.json` (excluded from exports).
- `await window.kagami.httpGet(url)` — Requires `permissions.http = true`.
- `await window.kagami.runCommand(program, args)` — Requires `program` in `permissions.shell` (Default-Deny; always stripped on import).
- `await window.kagami.startDrag()` / `.moveTo(x, y)` / `.resize(w, h)` / `.close()`

## 4. Lifecycle Events

- `kagami:visibility` — `{ detail: { visible: boolean } }`: pause timers and animations when `visible === false`.
- `kagami:theme` — `{ detail: palette }`: redraw `<canvas>` widgets on theme or wallpaper changes.
- `kagami:media` — `{ detail: MediaSnapshot }`: push updates when track or playback state changes.
- `kagami:moved` — `{ detail: { x, y } }`: fired after drag release or scaling.
- `kagami:wallpaper-changed` — fired automatically when Windows changes the desktop wallpaper.

## 5. Sharing Widgets (`.kgwidget`)

- **Export:** Click **Export** next to any widget in `Ctrl+Alt+W → Widgets`. Kagami creates `<id>.kgwidget` in `exports/` (automatically excluding private `data.json`).
- **Import:** Click **Import (.kgwidget)** in `Ctrl+Alt+W → Widgets`. Kagami validates the manifest, blocks executable files, and clears `permissions.shell` by default.
