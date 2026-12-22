# DeskForge Widget SDK

Build, customize, and share Windows desktop widgets with plain HTML, CSS, and JavaScript. DeskForge watches `widgets/` and hot-reloads edits immediately.

## 1. Quickstart (20 Lines)

Create a new widget in **DeskForge Studio (`Ctrl+Alt+W → Widgets → + Neues Widget`)**, or add two files under `widgets/<widget-id>/`:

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
  <div class="df-card" data-deskforge-drag>
    <div class="df-head">
      <span class="df-title">Hello HUD</span>
      <span class="df-meta">LIVE</span>
    </div>
    <div class="df-value">Ready</div>
    <div class="df-sub">Edit index.html to see instant hot-reload.</div>
  </div>
</body>
</html>
```

## 2. Built-in Design Kit (`/sdk/base.css`)

Link `/sdk/base.css` to inherit DeskForge's typography, global Nerd Font, transparent surface rules, and adaptive wallpaper theme variables:

- **Layout:** `.df-card`, `.df-glass`, `.df-head`, `.df-row`
- **Typography:** `.df-title`, `.df-meta`, `.df-value`, `.df-sub`
- **Controls:** `.df-bar`, `.df-bar-fill`, `.df-btn`, `.df-input`
- **CSS Variables (auto-synced to wallpaper & theme):**
  - `--df-fg`, `--df-fg-muted`
  - `--df-accent`, `--df-accent-2`, `--df-accent-glow`
  - `--df-line`, `--df-shadow`, `--df-surface`, `--df-surface-2`, `--df-border`
  - `--df-font` (reflects the global Nerd Font selected in Studio)

## 3. `window.deskforge` API

- `window.deskforge.isVisible()` — `false` while the widget's monitor is covered by a maximized/fullscreen window.
- `await window.deskforge.getSystemStats()` — CPU, RAM, network, disks, uptime, hostname (`permissions.system_stats = true`).
- `await window.deskforge.getGpuStats()` — Direct NVML GPU utilization, VRAM, temperature, power.
- `await window.deskforge.getMedia()` / `.mediaControl('toggle' | 'next' | 'previous')` / `.mediaSeek(secs)`
- `await window.deskforge.getAudioSpectrum()` — Live WASAPI loopback 32-band FFT (`{ active, rms, bands }`).
- `await window.deskforge.getDepthMask(sensitivity, mode)` — Returns `{ mask_url, source, x, y, width, height }` served as binary PNG over `/depth-mask/<id>`.
- `await window.deskforge.getTheme()` — Active adaptive per-widget palette.
- `await window.deskforge.storage.get(key)` / `.set(key, value)` / `.getAll()` — Stored in `data.json` (excluded from exports).
- `await window.deskforge.httpGet(url)` — Requires `permissions.http = true`.
- `await window.deskforge.runCommand(program, args)` — Requires `program` in `permissions.shell` (Default-Deny; always stripped on import).
- `await window.deskforge.startDrag()` / `.moveTo(x, y)` / `.resize(w, h)` / `.close()`

## 4. Lifecycle Events

- `deskforge:visibility` — `{ detail: { visible: boolean } }`: pause timers and animations when `visible === false`.
- `deskforge:theme` — `{ detail: palette }`: redraw `<canvas>` widgets on theme or wallpaper changes.
- `deskforge:media` — `{ detail: MediaSnapshot }`: push updates when track or playback state changes.
- `deskforge:moved` — `{ detail: { x, y } }`: fired after drag release or scaling.
- `deskforge:wallpaper-changed` — fired automatically when Windows changes the desktop wallpaper.

## 5. Sharing Widgets (`.dfwidget`)

- **Export:** Click **Export** next to any widget in `Ctrl+Alt+W → Widgets`. DeskForge creates `<id>.dfwidget` in `exports/` (automatically excluding private `data.json`).
- **Import:** Click **Import (.dfwidget)** in `Ctrl+Alt+W → Widgets`. DeskForge validates the manifest, blocks executable files, and clears `permissions.shell` by default.
