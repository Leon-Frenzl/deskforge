# DeskForge AI Widget Guide

Create or update any desktop widget by writing two files into `widgets/<widget-id>/`. DeskForge watches `widgets/` and hot-reloads changes immediately.

## 1. Folder Structure
- `widgets/<widget-id>/widget.toml`
- `widgets/<widget-id>/index.html`

Widget IDs must match `[a-z0-9_-]{1,48}`.

## 2. `widget.toml` Schema
```toml
id = "my-widget"
name = "My Widget"
x = 1440
y = 48
width = 432
height = 208
enabled = true
locked = false

[permissions]
system_stats = true
http = false
storage = true
shell = [] # Opt-in allowlist of bare executable names (e.g. ["git"])
```

## 3. Global Theme Tokens (Injected Automatically)
Use these CSS variables so your widget adapts live when the user switches themes in `Ctrl+Alt+W -> Design`:
- `--df-fg` (primary text)
- `--df-fg-muted` (secondary labels)
- `--df-accent` / `--df-accent-2` (primary & secondary accent)
- `--df-accent-glow` (glow shadow color)
- `--df-line` (hairline divider)
- `--df-shadow` (drop-shadow color)

For `<canvas>` widgets, listen to `window.addEventListener('deskforge:theme', (e) => { /* e.detail */ })`.

## 4. `window.deskforge` JavaScript API
- `await window.deskforge.getSystemStats()` — CPU, RAM, network, disks, uptime, hostname.
- `await window.deskforge.getMedia()` — Live Windows SMTC media session (`title`, `artist`, `album`, `status`, `position_secs`, `duration_secs`, `thumbnail_data_url`).
- `await window.deskforge.mediaControl('toggle' | 'next' | 'previous')`
- `await window.deskforge.getAudioSpectrum()` — Live Windows WASAPI loopback 32-band FFT (`{ active, rms, bands }`).
- `await window.deskforge.getTheme()` — Active global theme palette.
- `await window.deskforge.storage.get(key)` / `.set(key, value)` / `.getAll()`
- `await window.deskforge.httpGet(url)` — Requires `permissions.http = true`. Returns `{ status, body }`.
- `await window.deskforge.runCommand(program, args)` — Requires `program` in `permissions.shell`. Returns `{ code, stdout, stderr }`.
- `await window.deskforge.startDrag()` / `.moveTo(x, y)` / `.resize(w, h)` / `.close()`

## 5. Styling & Dragging Rules
- Set `html, body { margin: 0; padding: 0; background: transparent; overflow: hidden; }`.
- Use frameless Rainmeter HUD styling (no heavy opaque boxes; rely on typography, SVGs, hairlines, and `filter: drop-shadow(...)`).
- Add `data-deskforge-drag` to the root container or drag handle; users can always drag any widget with `Alt + Left-Drag` and it snaps automatically to the configured grid on release.
