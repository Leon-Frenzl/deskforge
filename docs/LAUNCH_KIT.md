# Kagami v1.3.0 — Public Launch Kit

Ready-to-publish release notes and community showcase posts for Kagami v1.3.0. All texts follow direct, non-hyped engineering language.

---

## 1. GitHub Release Notes (`v1.3.0`)

**Title:** `Kagami v1.3.0 — 60-Widget Package Manager, Live Gallery & Steam Readiness`

```markdown
## What's New in Kagami v1.3.0

### 60-Widget Live Gallery & Package Manager
- **Interactive Web Gallery:** Browse all 60 official widgets with 2x Retina previews and direct `.kgwidget` downloads at [leon-frenzl.github.io/kagami-widgets](https://leon-frenzl.github.io/kagami-widgets/).
- **Studio Package Manager (`Ctrl+Alt+W → Entdecken`):**
  - Tracks installed catalog widget versions via `.catalog-version`.
  - Detects newer SemVer releases and offers 1-click updates (`⬆ vX.Y.Z`) while preserving widget position, monitor, and scale.
  - Adds safe 1-click uninstall (`Entfernen`) with canonical path containment checks.
  - Adds a `Starter` filter pill and a live counter (`60 Widgets · Installed · Updates`).

### Modular Core & Theme-Sync Polish
- **Clean Core Repository:** All 12 starter widgets now live in [Leon-Frenzl/kagami-widgets](https://github.com/Leon-Frenzl/kagami-widgets) and are bundled cleanly into release archives during CI.
- **Wallpaper-Synced Volume OSD:** Fixed startup timing so the Volume OSD inherits the live wallpaper glass palette immediately without hardcoded colors.

### Stage 2 Distribution Readiness
- **Steam Workshop Seam (`src/steam.rs`):** Pure-Rust, GPLv3-clean Workshop directory scanner for `.kgwidget` and `.kagami-rice` items routed through Kagami's sandboxed package importer (Default-Deny shell permissions).
- **Optional Authenticode Signing Pipeline:** Release workflow signs `kagami.exe` automatically when `CODESIGN_PFX_BASE64` and `CODESIGN_PASSWORD` secrets are configured.

### Verification
Verify the download hash against `SHA256SUMS.txt` before running `install.ps1`:
```powershell
Get-FileHash .\kagami-v1.3.0-windows-x64.zip -Algorithm SHA256
```
```

---

## 2. Reddit (`r/unixporn`, `r/desktops`, `r/Windows11`)

**Title:** `[Windows 11] Kagami v1.3 — I built a native Rust desktop widget host, Depth Clock, Spotlight HUD, and wallpaper auto-sync (60 widgets, open source)`

**Body:**
> I wanted a clean Linux-style ricing workflow on Windows 11 without replacing Explorer, breaking Windows updates, or running five heavy Electron apps in the background.
>
> **Kagami** is a single native Rust host (`kagami.exe`, GPL-3.0) with:
> - **Wallpaper-driven live theme sync:** Extracts dominant + accent colors from your wallpaper and syncs them automatically across desktop widgets, Volume OSD, Spotlight HUD (`Alt+Space`), Windows Terminal, Starship, Fastfetch, Yazi, Chrome/Edge, Discord, and Spotify.
> - **Depth Clock (local ONNX U²-Net cutout):** Places typography behind your wallpaper's foreground subject locally with cached masks — no cloud uploads.
> - **60 official widgets (1-click install, update & uninstall):** Built-in Studio package manager (`Ctrl+Alt+W`) backed by SHA256-verified `.kgwidget` archives.
> - **Full rollback:** Modular opt-in `install.ps1` and clean `uninstall.ps1` that restores Windows defaults completely.
>
> - **Source & Release:** https://github.com/Leon-Frenzl/kagami
> - **Live 60-Widget Gallery:** https://leon-frenzl.github.io/kagami-widgets/
>
> Happy to answer questions about the Win32 `Progman`/`WorkerW` layering, WebView2 low-RAM tuning, or the ONNX cutout pipeline!

---

## 3. Hacker News (`Show HN`)

**Title:** `Show HN: Kagami – Frameless Windows 11 desktop widgets, Depth Clock, and wallpaper theme-sync in Rust`

**URL:** `https://github.com/Leon-Frenzl/kagami`

**First Comment:**
> Hi HN,
>
> I built Kagami (`kagami.exe`, Rust + Win32 + shared WebView2 environment, GPL-3.0) to bring a cohesive Linux-style desktop ricing workflow to Windows 11 without replacing Explorer or breaking OS updates.
>
> Technical highlights:
> - **Desktop Layering:** Pins transparent frameless WebView2 widgets behind normal windows via `Progman`/`WorkerW` while handling multi-monitor DPI scaling and automatic pause during fullscreen apps or screen lock.
> - **Local ONNX Depth Clock:** Runs U²-Net locally (`ort`) to segment foreground wallpaper subjects and cache alpha masks so desktop typography renders behind the subject.
> - **Wallpaper Palette Sync:** Extracts dominant and focal accent tokens from the active wallpaper and propagates CSS variables and config files across widgets, Volume OSD, Spotlight HUD, Starship, Fastfetch, Windows Terminal, and Chromium.
> - **Hardened Package Manager (60 Widgets):** Pure-Rust ZIP extraction for `.kgwidget` and `.kagami-rice` archives with zip-slip/symlink/size-cap guards, SHA256 verification, Default-Deny `permissions.shell = []`, and a DNS-rebinding-hardened loopback bridge (`127.0.0.1:47321`).
>
> Live 60-widget gallery: https://leon-frenzl.github.io/kagami-widgets/
>
> Feedback on the architecture, security boundaries, or Widget SDK is very welcome.
