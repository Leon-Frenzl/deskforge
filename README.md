# DeskForge

A next-generation Windows Desktop Widget System written in Rust (`tao` + `wry` WebView2 + native Win32/WinRT + ONNX Runtime) for frameless Rainmeter-style HUDs, local AI depth-masking, and instant AI widget generation.

## Highlights
- **True Frameless Desktop Layer:** Transparent WebView2 widgets pinned directly above the Windows desktop wallpaper (`Progman` / `WorkerW`) and behind all normal windows, hidden from taskbar and Alt+Tab.
- **Local AI Depth Clock (`BiRefNet_lite` + Guided Filter + Foreground Decontamination):** Places a giant minimalist clock *behind* foreground subjects in your Windows wallpaper (hair, buildings, mountains, characters) using local ONNX Runtime inference (`1024×1024`) with zero gray edge halos. All settings (`Depth`, `Tiefe`, `Größe`, `Deckkraft`, `Abstand`, `Farbton`) live cleanly in `Ctrl+Alt+W → Widgets → Anpassen`.
- **Global Theme Engine (`Wallpaper Auto` + 7 Themes):** Automatically extracts cohesive colors (including true monochrome grayscale palettes for B&W wallpapers) from your active Windows wallpaper, or switch live between *Swiss Mono*, *Catppuccin*, *Nord Frost*, *Aether Cyan*, *Cyber Amber*, *Sakura Mist*, and *Windows Accent*.
- **Native Windows Media (SMTC) + 32-Band WASAPI Audio Visualizer:** Live Now-Playing metadata, album cover, clickable seek bar, reliable `Play/Pause/Next/Prev` controls (with native media-key fallback), and a 60fps pure-Rust FFT visualizer.
- **Built-in AI Widget Generator (`Ctrl+Alt+W`):** Describe any widget + pick its screen placement on a 3×3 grid; supports OpenAI-compatible APIs (OpenAI, OpenRouter, Ollama, LM Studio) and Google Gemini.
- **Snap-to-Grid & Hot-Reload:** Native `WM_EXITSIZEMOVE` grid snapping (`16px` / `24px`) and instant live reload when editing files in `widgets/`.

## Included Widgets
- **Depth Clock** (`clock-glass`) — Giant mono clock with local AI foreground occlusion (`BiRefNet_lite`).
- **Atmosphere & Sun Arc** (`weather-hud`) — Keyless Open-Meteo weather, clickable city search, 12h curve, and live sun-path arc.
- **System Telemetry** (`system-monitor`) — Segmented CPU/RAM/Disk bars, live CPU sparkline, network rates, and uptime.
- **GPU & Thermals** (`gpu-hud`) — Live NVIDIA GPU load, VRAM, temperature, and power draw (`nvidia-smi`).
- **Sonic Now-Playing** (`media-visualizer`) — Cover art, transport controls, clickable progress bar, and 60fps WASAPI FFT visualizer.
- **Minimal Calendar** (`calendar-hud`) — Clean monospace monthly grid with ISO week and month navigation.
- **GitHub Heatmap** (`github-heatmap`) — 20-week contribution grid + streak (click `@GITHUB` to set your username, no API key needed).
- **Zen Haiku & Quote** (`haiku-hud`) — Minimalist serif haikus & quotes (daily rotation or click for next).
- **Focus & Scratchpad** (`focus-hud`) — Pomodoro ring + persistent desktop checklist.

## Installation & Seamless Auto-Updates (Windows x64)
1. Download the latest `deskforge-v*-windows-x64.zip` from the [Releases](../../releases) page and extract it.
2. Right-click `install.ps1` → **Run with PowerShell** (or run `.\install.ps1` in PowerShell).
   - Installs to `%LOCALAPPDATA%\DeskForge`, registers Windows Startup (`HKCU\...\Run`), wires the full Ricing stack (Windows Terminal 88 % flat, `JetBrainsMono NF`, Starship + Admin badge, Clink, Fastfetch, Yazi), and launches DeskForge silently in the system tray.
3. **Seamless 1-Click Auto-Update:**
   - DeskForge checks GitHub Releases automatically in the background and lets you update in **1 click** via the **System Tray**, **Spotlight (`Win` / `Alt+Space` → `Update`)**, or **Studio (`Ctrl+Alt+W`)**.
   - Updates verify SHA-256 integrity, preserve all widget positions, scales, `data.json`, and wallpaper profiles, add newly introduced widgets/tools automatically, and self-migrate shell/terminal/font configs on startup (`install.ps1 -Upgrade`).

## Build from Source
```powershell
cargo build --release
```
For external AI coding agents, see [AI_WIDGET_GUIDE.md](AI_WIDGET_GUIDE.md).
