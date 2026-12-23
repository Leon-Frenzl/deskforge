# DeskForge

**Frameless Windows 11 desktop widgets, Spotlight HUD launcher, and live wallpaper theme synchronization — built in Rust.**

[![CI Quality Gate](https://github.com/Leon-Frenzl/deskforge/actions/workflows/ci.yml/badge.svg)](https://github.com/Leon-Frenzl/deskforge/actions/workflows/ci.yml)
[![Release Windows x64](https://github.com/Leon-Frenzl/deskforge/actions/workflows/release.yml/badge.svg)](https://github.com/Leon-Frenzl/deskforge/actions/workflows/release.yml)
[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](LICENSE)

DeskForge turns a standard Windows desktop into a fast, cohesive Linux-style ricing environment without replacing Explorer or breaking Windows updates. Every widget, launcher overlay, browser theme, terminal prompt, and optional app skin adapts automatically to your current wallpaper.

---

## Showcase

| Depth Clock (Subject Cutout) | Frameless Desktop Widgets |
| :---: | :---: |
| ![DeskForge Depth Clock](docs/screenshots/depth-clock.jpg) | ![DeskForge Desktop Widgets](docs/screenshots/desktop-widgets.jpg) |

| Spotlight HUD Launcher (`Alt+Space` / `Win`) |
| :---: |
| ![DeskForge Spotlight HUD](docs/screenshots/spotlight-hud.jpg) |

---

## Core Features

- **Frameless Desktop Widgets:** Transparent WebView2 widgets pinned behind normal windows on the Windows desktop (`Progman`/`WorkerW`) with multi-monitor support, per-widget scaling, and snap-to-grid positioning.
- **Depth Clock (Local ONNX Cutout):** Places typography behind your wallpaper foreground subject using local U²-Net/ONNX inference with cached alpha masks. No cloud uploads.
- **Spotlight HUD & Quake Terminal:** Instant app launcher, power controls, taskbar toggle (`Alt+Space`), and slide-down Quake terminal (`Alt+\``) with frosted acrylic glass.
- **Wallpaper-Driven Live Theme Sync:** Extracts dominant and focal-pop accent colors from your wallpaper and synchronizes them across all widgets, Windows Terminal, Starship, Fastfetch, Yazi, Chrome/Edge/Brave, Discord (Vencord/Vesktop), and Spotify (Spicetify).
- **Per-Wallpaper Profiles & `.dfrice` Bundles:** Automatically remembers widget layouts per wallpaper and exports/imports complete setups as portable `.dfrice` archives.
- **Standardized Widget SDK & Live Catalog:** Browse and install SHA256-verified community and official widgets with 1 click inside DeskForge Studio (`Ctrl+Alt+W → Entdecken`) from [Leon-Frenzl/deskforge-widgets](https://github.com/Leon-Frenzl/deskforge-widgets), or build custom `.dfwidget` packages using [WIDGET_SDK.md](WIDGET_SDK.md).
- **Low Resource Overhead:** Native Rust host, shared WebView2 environment, single-pass telemetry, and automatic pause during fullscreen apps or screen lock.
- **Diagnostics & 1-Click Auto-Update:** Built-in GitHub release checker, rotating structured `logfmt` logs, and 1-click privacy-safe `deskforge-diag.zip` export in DeskForge Studio.

---

## Installation

### Recommended: GitHub Release Zip

1. Download `deskforge-v1.0.0-windows-x64.zip` and `SHA256SUMS.txt` from [GitHub Releases](https://github.com/Leon-Frenzl/deskforge/releases/latest).
2. Verify the archive hash in PowerShell:
   ```powershell
   Get-FileHash .\deskforge-v1.0.0-windows-x64.zip -Algorithm SHA256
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
| 1 | **Core:** `deskforge.exe`, widgets, Autostart, Start Menu shortcut | Always installed |
| 2 | **Terminal Ricing Stack:** Starship, Fastfetch, Yazi, Clink, Windows Terminal theme (SHA256-verified) | Opt-In (`[J/n]`) |
| 3 | **Browser Sync:** Chromium theme + DeskForge HUD New Tab | Opt-In (`[J/n]`) |
| 4 | **`Win` -> `F24` Scancode Map:** Rebinds the Windows key to the DeskForge Spotlight HUD (requires Admin + reboot) | Opt-In (`[j/N]`) |

For automated or minimal installs, pass `-CoreOnly` or `-All`:
```powershell
.\install.ps1 -CoreOnly
```

### Complete Rollback / Uninstall

Run `uninstall.ps1` from `%LOCALAPPDATA%\DeskForge` to cleanly restore Windows:
```powershell
& "$env:LOCALAPPDATA\DeskForge\uninstall.ps1"
```
Add `-Purge` to also delete saved widgets, profiles, logs, and local configuration. The uninstaller stops DeskForge, restores the Windows taskbar, removes Autostart entries, removes browser policies, removes Clink and PowerShell hooks, and offers to restore the `Win` key (`Scancode Map`) and default mouse cursor.

---

## Windows SmartScreen & Security FAQ

**Why does Windows Defender SmartScreen warn on first launch?**
Public GitHub releases are unsigned open-source binaries compiled directly by GitHub Actions ([`.github/workflows/release.yml`](.github/workflows/release.yml)). Until code-signing certificates are funded, Windows displays an unknown-publisher dialog. Always verify `SHA256SUMS.txt` before executing `install.ps1`, or compile from source with `cargo build --release --locked`.

**How does DeskForge protect my system?**
- **Strict Archive Sandboxing:** `.dfwidget` and `.dfrice` packages are unpacked in pure Rust with zip-slip protection, symlink blocking, extension allowlists, and a 25 MB size cap.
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
git clone https://github.com/Leon-Frenzl/deskforge.git
cd deskforge
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
cargo build --release --locked
```

---

## Documentation

- [Widget SDK Guide](WIDGET_SDK.md) — Create and package custom `.dfwidget` widgets
- [Security Policy](SECURITY.md) — Trust boundaries, verification, and vulnerability reporting
- [Contributing Guide](CONTRIBUTING.md) — Local build gates and pull request rules
- [Trademark Policy](TRADEMARK.md) — Rules for using the DeskForge name and brand

---

## License

DeskForge is open-source software licensed under the **GNU General Public License v3.0 (GPL-3.0-only)**. See [LICENSE](LICENSE).
The name **DeskForge** and official branding remain subject to [TRADEMARK.md](TRADEMARK.md).
