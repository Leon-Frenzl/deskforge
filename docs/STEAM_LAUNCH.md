# Kagami — Stage 2 Steam & Code-Signing Launch Guide

This guide prepares Kagami for optional distribution on Steam (similar to Wallpaper Engine / Windhawk) and Authenticode-signed Windows releases without compromising the GPLv3 open-source core.

---

## 1. Architecture & GPLv3 Compliance

Kagami stays 100% open source under **GPL-3.0-only** on GitHub.

- **Zero proprietary binaries in OSS builds:** `src/steam.rs` parses Steam's plain-text `libraryfolders.vdf` and scans `steamapps/workshop/content/<app_id>/` directly in pure Rust. It does not link against `steam_api64.dll`.
- **Sandboxed Workshop Imports:** Every `.kgwidget` file found in a Workshop item folder passes through `widget_sdk::import_widget_package`, which enforces:
  - Pure-Rust ZIP extraction (25 MB / 64-file cap, zip-slip and symlink blocking)
  - Strict asset extension allowlist
  - Default-Deny `permissions.shell = []`
- **Opt-In Activation:** Set `KAGAMI_STEAM_APP_ID=<your_app_id>` (for example via Steam Launch Options) to enable automatic Workshop widget sync on startup.

---

## 2. Steamworks Setup Checklist

1. Register a Steamworks partner account and reserve an **AppID** (application fee: \$100 recoupable).
2. Enable **Steam Workshop** in Steamworks App Admin -> Workshop -> General.
3. Configure two Workshop content tags:
   - `Widget` (packages containing one `.kgwidget` archive)
   - `Rice Bundle` (packages containing one `.kagami-rice` archive)
4. Set Steam Launch Options in Steamworks -> Installation -> General Installation:
   - Executable: `kagami.exe`
   - Arguments / Environment: `KAGAMI_STEAM_APP_ID=<APP_ID>`
5. Upload the Windows x64 build using `steamcmd` and the depot template below.

### SteamPipe `app_build.vdf` Template

```vdf
"AppBuild"
{
    "AppID" "<YOUR_APP_ID>"
    "Desc" "Kagami Windows x64 Release"
    "BuildOutput" ".\steam_output\"
    "ContentRoot" ".\kagami-stage\"
    "SetLive" "default"
    "Depots"
    {
        "<YOUR_DEPOT_ID>"
        {
            "FileMapping"
            {
                "LocalPath" "*"
                "DepotPath" "."
                "recursive" "1"
            }
            "FileExclusion" "*.pdb"
        }
    }
}
```

---

## 3. Windows Authenticode Code Signing (SmartScreen Reputation)

`.github/workflows/release.yml` already includes an optional **Sign `kagami.exe` (Authenticode)** step.

- When the repository secrets are **not set**, the step skips cleanly and GitHub Releases continue building normally.
- When you acquire an EV/OV code-signing certificate (or export a PFX from your signing provider), add two GitHub Repository Secrets in **Settings -> Secrets and variables -> Actions**:

| Secret Name | Value |
| :--- | :--- |
| `CODESIGN_PFX_BASE64` | Base64-encoded `.pfx` certificate file (`[Convert]::ToBase64String([IO.File]::ReadAllBytes("cert.pfx"))`) |
| `CODESIGN_PASSWORD` | Password protecting the `.pfx` archive |

Once both secrets exist, every tagged release (`v*`) signs `target\release\kagami.exe` using `signtool.exe` with SHA-256 and RFC 3161 timestamping (`http://timestamp.digicert.com`) before packaging `kagami-<tag>-windows-x64.zip` and generating `SHA256SUMS.txt`.

> **Tip:** For cloud-backed HSM signing without exporting a PFX (e.g., **Azure Trusted Signing**), replace the `signtool.exe` block in `.github/workflows/release.yml` with `azure/trusted-signing-action@v0.5.x`.
