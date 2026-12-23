# Security Policy

## Supported Versions

| Version | Supported |
| ------- | --------- |
| `1.x`   | Yes       |
| `< 1.0` | No        |

## Reporting a Vulnerability

Do not open a public GitHub issue for security vulnerabilities.

1. Open a private advisory under **Security -> Advisories -> Report a vulnerability** on GitHub (`Leon-Frenzl/deskforge`).
2. Include the DeskForge version, Windows build, reproduction steps, and expected impact.
3. Attach `deskforge-diag.zip` from the Studio diagnostics export if applicable. Remove any sensitive filenames before uploading.

We acknowledge valid reports within 72 hours and coordinate a fix before public disclosure.

## Security Model & Trust Boundaries

DeskForge enforces four explicit security boundaries:

1. **Widget & Rice Archive Import (`.dfwidget`, `.dfrice`)**
   - DeskForge extracts archives in pure Rust (`zip`) without invoking shell tools.
   - The extractor rejects path traversal (`../`), symlinks, unknown file extensions, more than 64 files per package, and more than 25 MB of decompressed data.
   - Imported third-party widgets default to `permissions.shell = []` (Default-Deny). You must approve shell commands explicitly in `widget.toml`.
2. **Local Loopback Theme Server (`127.0.0.1:47321`)**
   - Binds strictly to `127.0.0.1` (never `0.0.0.0`).
   - Allows only `GET` and `HEAD` requests on explicit allowlist routes (`/theme.json`, `/newtab`, `/wallpaper`, `/sdk/*`).
   - Validates the `Host` header against `127.0.0.1:47321`, `localhost:47321`, and `[::1]:47321` to block DNS rebinding (`403 Forbidden`).
   - Restricts CORS responses to loopback origins and browser extension origins.
3. **Installer Supply Chain (`install.ps1`)**
   - Downloads optional third-party binaries (`Starship`, `Fastfetch`, `Yazi`, `Clink`) from pinned release URLs.
   - Verifies SHA256 digests before extracting or executing any downloaded file. Installation aborts immediately on mismatch.
4. **Diagnostics Export (`deskforge-diag.zip`)**
   - Exports version, OS build, monitor geometry, adapter status, and rotated `logfmt` logs (`logs/deskforge.log`).
   - Excludes widget `data.json` files, environment variables, credentials, and clipboard contents.

## Windows SmartScreen Notice

Public GitHub releases are currently unsigned binaries built transparently via GitHub Actions (`.github/workflows/release.yml`).
Windows Defender SmartScreen may display an unknown-publisher prompt on first launch.
Always verify the release archive against `SHA256SUMS.txt` from the official GitHub Releases page before running `install.ps1`:

```powershell
Get-FileHash .\deskforge-v1.0.0-windows-x64.zip -Algorithm SHA256
```
