# TASKS — DeskForge v1.0.0 Public Release Hardening

Kompiliert aus [SPEC.md](SPEC.md) nach Vertical-Slice-Prinzip.

---

### [T-001] Dependabot-CVEs schließen & Archiv-Extraktions-`Seam` härten
- **Status:** `done` | **Typ:** `[AFK]` | **Bereich:** `[SEC]`
- **blockedBy:** `none`
- **Vertikaler Umfang:** Aktualisiere `zip` (und betroffene transitive Crates) in `Cargo.toml` / `Cargo.lock` auf CVE-freie Versionen. Härte die Archiv-Extraktion in `src/widget_sdk.rs` und `src/rice_bundle.rs` über einen einheitlichen Validierungs-`Seam` (Symlink-Block, max. Dateianzahl, max. 25 MB entpackte Gesamtgröße, Zip-Slip-Schutz, Endungs-Allowlist, Default-Deny `permissions.shell = []`).
- **Sicherheits-/UI-Grenzen:** Fremde `.dfwidget`-, `.dfrice`- und Update-ZIP-Archive sind unvertrauenswürdige Eingaben (`CWE-22` Path Traversal, `CWE-409` Zip Bomb, `CWE-59` Symlink Following).
- **Abnahmekriterien (Test-Seams):**
  - `cargo test` besteht neue Unit-Tests, die Zip-Slip (`../`), Symlinks, Übergrößen (> 25 MB) und ausführbare Dateien (`.exe`, `.ps1`, `.bat`) blockieren.
  - `cargo audit` meldet 0 `Critical`- oder `High`-Schwachstellen im `zip`-Baum.

### [T-002] Lokalen HTTP-Server (`127.0.0.1:47321`) gegen DNS-Rebinding & Pfad-Missbrauch härten
- **Status:** `done` | **Typ:** `[AFK]` | **Bereich:** `[SEC]` `[API]`
- **blockedBy:** `none`
- **Vertikaler Umfang:** Ergänze in `src/browser_sync.rs` eine strikte `Host`-Header-Validierung (nur `127.0.0.1:47321` und `localhost:47321`), entferne offene Wildcard-CORS-Header auf schreibenden Routen und beschränke Datei-Auslieferung auf explizite Allowlist-Routen.
- **Sicherheits-/UI-Grenzen:** Vertrauensgrenze zwischen beliebigen Browser-Tabs und lokalem Loopback-Server (`CWE-350` DNS-Rebinding, `CWE-22` Path Traversal).
- **Abnahmekriterien (Test-Seams):**
  - Unit-Test beweist `403 Forbidden` bei fremdem `Host`-Header (z. B. `Host: evil.com`).
  - Unit-Test beweist `404 Not Found` bei unbekannten Pfaden oder `..`-Segmenten.
  - Live-NewTab (`http://127.0.0.1:47321/newtab`) lädt weiterhin fehlerfrei.

### [T-003] Strukturiertes Crash-Logging & 1-Klick-Diagnose-Bundle im Studio
- **Status:** `done` | **Typ:** `[AFK]` | **Bereich:** `[SEC]` `[UI]`
- **blockedBy:** `T-001`
- **Vertikaler Umfang:** Erstelle das `Module` `src/diagnostics.rs` mit globalem `panic::set_hook` (logfmt-Ausgabe nach `<app_root>/logs/deskforge.log`, automatische Rotation ab 2 MB) und `export_diagnostics_bundle()` (`deskforge-diag.zip` mit Version, OS-Build, Monitor-Geometrie, Adapter-Status und letzten Log-Zeilen). Verdrahte den IPC-Handler in `src/main.rs` und ergänze im Studio (`src/launcher_ui.rs`) den Button „Diagnose exportieren“.
- **Sicherheits-/UI-Grenzen:** Keine Secrets, keine Umgebungsvariablen, keine `data.json`-Inhalte und kein Clipboard im Export; CWE-117-Escaping im Log; Button im Studio per Tastatur erreichbar.
- **Abnahmekriterien (Test-Seams):**
  - Unit-Test prüft Log-Rotation ab 2 MB und verifiziert, dass `deskforge-diag.zip` keine `data.json` enthält.
  - Studio-Button exportiert `deskforge-diag.zip` und markiert die Datei im Windows Explorer.

### [T-004] Interaktiver Opt-In-Installer (SHA256-gepinnt) & 100%-Rollback-Uninstaller
- **Status:** `done` | **Typ:** `[AFK]` | **Bereich:** `[SEC]`
- **blockedBy:** `none`
- **Vertikaler Umfang:** Erweitere `install.ps1` um eine interaktive Baustein-Abfrage (1. Kern + Widgets, 2. Terminal-Ricing-Stack, 3. Browser-Sync, 4. `Win → F24` Scancode Map) sowie Silent-Flags (`-CoreOnly`, `-All`) für CI/Auto-Updates. Pinne externe Downloads (`Yazi`, `Clink`) auf feste Versionen mit verpflichtender SHA256-Prüfung (Fail-Fast bei Abweichung). Vervollständige `uninstall.ps1` für 100%-Rollback aller Bausteine inkl. Taskbar, Autostart, `Scancode Map`, Chrome-Policies, Clink/PowerShell-Hooks und App-Sync-Backups.
- **Sicherheits-/UI-Grenzen:** Supply-Chain-Vertrauensgrenze bei externen Downloads (`CWE-494` Download Without Integrity Check); kein stilles Patchen fremder Shell-/Browser-Profile ohne Zustimmung.
- **Abnahmekriterien (Test-Seams):**
  - `install.ps1` bricht sofort ab, wenn eine SHA256-Prüfsumme nicht passt.
  - `uninstall.ps1` stellt Taskbar, Autostart, Browser-Policies, Shell-Hooks und `Scancode Map` rückstandslos wieder her.

### [T-005] OSS-Governance (GPLv3), CI-Qualitätsgate & Public-Release-README
- **Status:** `done` | **Typ:** `[AFK]` | **Bereich:** `[SEC]`
- **blockedBy:** `T-001`, `T-002`
- **Vertikaler Umfang:** Füge `LICENSE` (GPLv3 + Marken-Hinweis für „DeskForge“), `SECURITY.md` und `CONTRIBUTING.md` hinzu. Erstelle `.github/workflows/ci.yml` (`cargo test --locked`, `cargo clippy -- -D warnings`, `cargo audit`). Bereinige `Cargo.toml`-Beschreibung sowie `AI_WIDGET_GUIDE.md` aus `release.yml`/`install.ps1`. Aktualisiere `README.md` mit klaren Screenshots, SmartScreen-/SHA256-Erklärung und 1-Klick-Install-Anleitung.
- **Sicherheits-/UI-Grenzen:** Reproduzierbare Builds (`--locked`); klare Meldekette für Sicherheitslücken in `SECURITY.md`.
- **Abnahmekriterien (Test-Seams):**
  - `cargo clippy --all-targets -- -D warnings` und `cargo test --locked` bestehen lokal mit 0 Warnungen.
  - `.github/workflows/ci.yml` ist syntaktisch valide und deckt `test`, `clippy` und `audit` auf Push & PR ab.

### [T-006] End-to-End-Abnahme & Public GitHub Release `v1.0.0`
- **Status:** `done` | **Typ:** `[HITL]` | **Bereich:** `[SEC]`
- **blockedBy:** `T-001`, `T-002`, `T-003`, `T-004`, `T-005`
- **Vertikaler Umfang:** Erhöhe Version in `Cargo.toml` auf `1.0.0`, führe finales `cargo audit` + `gitleaks` + lokalen Smoke-Test (Install, Studio-Diagnose-Export, Live-NewTab, Uninstall-Check) aus, pushe `main` + Tag `v1.0.0` und prüfe das automatisch gebaute GitHub Release (`deskforge-v1.0.0-windows-x64.zip` + `SHA256SUMS.txt`).
- **Sicherheits-/UI-Grenzen:** Finale Verifikation, dass GitHub Dependabot 0 `Critical`/`High`-Alarme meldet und `gitleaks` 0 Leaks findet.
- **Abnahmekriterien (Test-Seams):**
  - GitHub Actions `ci.yml` und `release.yml` für `v1.0.0` laufen vollständig grün.
  - GitHub Release `v1.0.0` ist mit `SHA256SUMS.txt` live.
