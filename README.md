# Kagami

**Frameless Windows 11 desktop widgets, Spotlight HUD launcher, and live wallpaper theme synchronization — built in Rust.**

[![CI Quality Gate](https://github.com/Leon-Frenzl/kagami/actions/workflows/ci.yml/badge.svg)](https://github.com/Leon-Frenzl/kagami/actions/workflows/ci.yml)
[![Release Windows x64](https://github.com/Leon-Frenzl/kagami/actions/workflows/release.yml/badge.svg)](https://github.com/Leon-Frenzl/kagami/actions/workflows/release.yml)
[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](LICENSE)

Kagami turns a standard Windows desktop into a fast, cohesive Linux-style ricing environment without replacing Explorer or breaking Windows updates. Every widget, launcher overlay, browser theme, terminal prompt, and optional app skin adapts automatically to your current wallpaper.

---

## Showcase

![Kagami Live Wallpaper Theme Sync, Spotlight HUD & 60-Widget Catalog](docs/screenshots/kagami-showcase.gif)

| Depth Clock (Subject Cutout) | Frameless Desktop Widgets |
| :---: | :---: |
| ![Kagami Depth Clock](docs/screenshots/depth-clock.jpg) | ![Kagami Desktop Widgets](docs/screenshots/desktop-widgets.jpg) |

| Spotlight HUD Launcher (`Alt+Space` / `Win`) |
| :---: |
| ![Kagami Spotlight HUD](docs/screenshots/spotlight-hud.jpg) |

> **Explore all 60 official widgets live:** [leon-frenzl.github.io/kagami-widgets](https://leon-frenzl.github.io/kagami-widgets/)

---

## Core Features

- **Frameless Desktop Widgets:** Transparent WebView2 widgets pinned behind normal windows on the Windows desktop (`Progman`/`WorkerW`) with multi-monitor support, per-widget scaling, and snap-to-grid positioning.
- **Depth Clock (Local ONNX Cutout):** Places typography behind your wallpaper foreground subject using local U²-Net/ONNX inference with cached alpha masks. No cloud uploads.
- **Spotlight HUD, Volume OSD & Quake Terminal:** Instant app launcher, power controls, taskbar toggle (`Alt+Space`), wallpaper-synced Volume OSD, and slide-down Quake terminal (`Alt+\``) with frosted acrylic glass.
- **Wallpaper-Driven Live Theme Sync:** Extracts dominant and focal-pop accent colors from your wallpaper and synchronizes them across all widgets, Volume OSD, Windows Terminal, Starship, Fastfetch, Yazi, Chrome/Edge/Brave, Discord (Vencord/Vesktop), and Spotify (Spicetify).
- **Per-Wallpaper Profiles & `.kagami-rice` Bundles:** Automatically remembers widget layouts per wallpaper and exports/imports complete setups as portable `.kagami-rice` archives.
- **60-Widget Package Manager & Live Gallery:** Browse, install, update (`⬆ vX.Y.Z`), and uninstall SHA256-verified widgets with 1 click inside Kagami Studio (`Ctrl+Alt+W → Entdecken`) or online at [leon-frenzl.github.io/kagami-widgets](https://leon-frenzl.github.io/kagami-widgets/). Build custom `.kgwidget` packages using [WIDGET_SDK.md](WIDGET_SDK.md).
- **Steam Workshop Readiness:** Pure-Rust, GPLv3-clean Steam Workshop directory seam (`src/steam.rs`) that safely imports `.kgwidget` and `.kagami-rice` items through Kagami's hardened sandboxed extractor.
- **Low Resource Overhead:** Native Rust host, shared WebView2 environment, single-pass telemetry, and automatic pause during fullscreen apps or screen lock.
- **Diagnostics & 1-Click Auto-Update:** Built-in GitHub release checker, rotating structured `logfmt` logs, and 1-click privacy-safe `kagami-diag.zip` export in Kagami Studio.

---

## Installation

### Recommended: GitHub Release Zip

1. Download `kagami-v1.3.0-windows-x64.zip` and `SHA256SUMS.txt` from [GitHub Releases](https://github.com/Leon-Frenzl/kagami/releases/latest).
2. Verify the archive hash in PowerShell:
   ```powershell
   Get-FileHash .\kagami-v1.3.0-windows-x64.zip -Algorithm SHA256
   ```
   Compare the output with `SHA256SUMS.txt`.
3. Extract the archive and run the interactive installer:
   ```powershell
   .\install.ps1
   ```

### Modular Opt-In Installer

`install.ps1` asks before modifying optional system components:

| Step | Component | Default |
| :--- | :--- | :--- |
| 1 | **Core:** `kagami.exe`, widgets, Autostart, Start Menu shortcut | Always installed |
| 2 | **Terminal Ricing Stack:** Starship, Fastfetch, Yazi, Clink, Windows Terminal theme (SHA256-verified) | Opt-In (`[J/n]`) |
| 3 | **Browser Sync:** Chromium theme + Kagami HUD New Tab | Opt-In (`[J/n]`) |
| 4 | **`Win` -> `F24` Scancode Map:** Rebinds the Windows key to the Kagami Spotlight HUD (requires Admin + reboot) | Opt-In (`[j/N]`) |

For automated or minimal installs, pass `-CoreOnly` or `-All`:
```powershell
.\install.ps1 -CoreOnly
```

### Complete Rollback / Uninstall

Run `uninstall.ps1` from `%LOCALAPPDATA%\Kagami` to cleanly restore Windows:
```powershell
& "$env:LOCALAPPDATA\Kagami\uninstall.ps1"
```
Add `-Purge` to also delete saved widgets, profiles, logs, and local configuration. The uninstaller stops Kagami, restores the Windows taskbar, removes Autostart entries, removes browser policies, removes Clink and PowerShell hooks, and offers to restore the `Win` key (`Scancode Map`) and default mouse cursor.

---

## Windows SmartScreen & Security FAQ

**Why does Windows Defender SmartScreen warn on first launch?**
Public GitHub releases are unsigned open-source binaries compiled directly by GitHub Actions ([`.github/workflows/release.yml`](.github/workflows/release.yml)). Until code-signing certificates are funded, Windows displays an unknown-publisher dialog. Always verify `SHA256SUMS.txt` before executing `install.ps1`, or compile from source with `cargo build --release --locked`.

**How does Kagami protect my system?**
- **Strict Archive Sandboxing:** `.kgwidget` and `.kgrice` packages are unpacked in pure Rust with zip-slip protection, symlink blocking, extension allowlists, and a 25 MB size cap.
- **Default-Deny Widget Permissions:** Imported third-party widgets start with `permissions.shell = []`.
- **Hardened Loopback Server (`127.0.0.1:47321`):** Validates `Host` headers against DNS rebinding (`403 Forbidden`) and serves only explicit read-only allowlist routes.
- **SHA256-Pinned External Downloads:** Optional terminal binaries are pinned to explicit versions and verified via SHA256 before extraction.

Read [SECURITY.md](SECURITY.md) for the complete security policy and vulnerability disclosure process.

---

## Building from Source

### Requirements
- Windows 10/11 (x64)
- Rust stable toolchain (Edition 2024)
- WebView2 Runtime (pre-installed on Windows 11)

```powershell
git clone https://github.com/Leon-Frenzl/kagami.git
cd kagami
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
cargo build --release --locked
```

---

## Documentation

- [Live 60-Widget Gallery](https://leon-frenzl.github.io/kagami-widgets/) — Interactive browser catalog with previews and `.kgwidget` downloads
- [Widget SDK Guide](WIDGET_SDK.md) — Create and package custom `.kgwidget` widgets
- [Stage 2 Steam & Code-Signing Guide](docs/STEAM_LAUNCH.md) — Steam Workshop seam, depot template, and Authenticode setup
- [Public Launch Kit](docs/LAUNCH_KIT.md) — Release notes and community showcase templates
- [Security Policy](SECURITY.md) — Trust boundaries, verification, and vulnerability reporting
- [Contributing Guide](CONTRIBUTING.md) — Local build gates and pull request rules
- [Trademark Policy](TRADEMARK.md) — Rules for using the Kagami name and brand

---

## License

Kagami is open-source software licensed under the **GNU General Public License v3.0 (GPL-3.0-only)**. See [LICENSE](LICENSE).
The name **Kagami** and official branding remain subject to [TRADEMARK.md](TRADEMARK.md).
