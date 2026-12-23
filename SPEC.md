# SPEC — DeskForge v1.0.0 Public Release Hardening

## 1. Ziel & Problem
DeskForge (`v0.14.0`) ist funktional reif, aber noch nicht für fremde Endnutzer auf GitHub gehärtet.
Das Repository enthält offene `zip`-CVEs (1 Critical, 1 High, 1 Medium), keine `LICENSE`-Datei und kein Crash-Logging.
Zusätzlich greift `install.ps1` ohne modulare Abfrage tief in Zielsysteme ein.
Dieses Release härtet Sicherheit, Reversibilität, Diagnosefähigkeit, CI-Qualität und Lizenzierung für einen öffentlichen `v1.0.0` GitHub-Release.
Ein anschließender Steam-Launch baut als Stufe 2 auf dieser gehärteten Basis auf.

## 2. Nicht-Ziele
- Kein Microsoft-Store-Release (MSIX blockiert Taskbar-Hide, `Scancode Map` und `WH_KEYBOARD_LL`).
- Kein Steam-SDK- oder Steam-Workshop-Code in `v1.0.0` (folgt in Stufe 2).
- Kein Tiling-Window-Manager.
- Kein kostenpflichtiges Code-Signing-Zertifikat für Stufe 1 (SmartScreen wird über `SHA256SUMS.txt` und transparente Doku adressiert).
- Keine Mixed-DPI- oder AMD/Intel-GPU-Neuentwicklung im Pflichtumfang von `v1.0.0`.

## 3. Architektur & Grenzen

### Betroffene `Modules` & `Seams`
1. **Dependency- & Archiv-Sicherheit (`Cargo.toml`, `src/widget_sdk.rs`, `src/rice_bundle.rs`):**
   - Aktualisiere `zip` auf eine gepatchte Version ohne bekannte CVEs und prüfe den gesamten Baum via `cargo audit`.
   - Härte den Archiv-Extraktions-`Seam` gegen Zip-Slip, Symlink-Einträge, Zip-Bomben (Dateianzahl- und Größenlimit) und Dual-Header-Anomalien.
   - Erzwinge Default-Deny (`permissions.shell = []`) bei allen importierten `.dfwidget`- und `.dfrice`-Paketen.
2. **Lokaler HTTP-Server (`src/browser_sync.rs`):**
   - Prüfe `127.0.0.1:47321` strikt auf `Host`-Header-Validierung (Schutz gegen DNS-Rebinding), striktes CORS (kein `*` auf schreibenden Routen) und Pfad-Allowlisting.
3. **Diagnose- & Crash-Logging-`Module` (`src/diagnostics.rs`):**
   - Registriere einen globalen Rust `panic::set_hook`, der Abstürze strukturiert (logfmt ohne Secrets/PII) in `<app_root>/logs/deskforge.log` mit Rotation (max. 2 MB) schreibt.
   - Biete im Studio (`Ctrl+Alt+W`) einen 1-Klick-Button „Diagnose-Bundle exportieren“ (`deskforge-diag.zip` mit Version, OS-Build, Monitor-Geometrie, Adapter-Status und letzten Logs — ohne API-Keys oder Nutzerinhalte).
4. **Interaktiver Opt-In-Installer & 100%-Rollback-Uninstaller (`install.ps1`, `uninstall.ps1`):**
   - `install.ps1` fragt interaktiv pro Baustein (mit Flags für Silent-CI/Update):
     1. Kern-Installation (DeskForge + Widgets + Autostart — Standard)
     2. Terminal-Ricing-Stack (Windows Terminal, Starship, Fastfetch, Yazi, Clink)
     3. Browser-Sync (Live-NewTab & Policies)
     4. Windows-Taste → Spotlight (`Scancode Map`, erfordert Admin + Neustart)
   - Externe Downloads im Installer (`Yazi`, `Clink`) werden gegen geprüfte SHA256-Prüfsummen validiert (Fail-Fast bei Abweichung).
   - `uninstall.ps1` setzt alle installierten Bausteine vollständig zurück (Autostart, `Scancode Map`, Chrome-Policies, Clink/PowerShell-Hooks, App-Sync-Backups, Taskbar-Sichtbarkeit).
5. **OSS-Governance, Lizenz & CI-Gate (`LICENSE`, `SECURITY.md`, `CONTRIBUTING.md`, `.github/workflows/ci.yml`, `README.md`):**
   - Füge **GPLv3** (`LICENSE`) plus Marken-Hinweis für „DeskForge“ hinzu (verhindert Closed-Source-Klone vor dem Steam-Launch).
   - Entferne veraltete Artefakte (`AI_WIDGET_GUIDE.md` aus Release-ZIP, veraltete `Cargo.toml`-Beschreibung).
   - Richte `.github/workflows/ci.yml` für jeden Push und PR ein: `cargo test --locked`, `cargo clippy -- -D warnings`, `cargo audit`.
   - Erstelle ein visuelles `README.md` mit Screenshots, klarer Sicherheits-/SmartScreen-Erklärung und 1-Klick-Install-Anleitung.

### Vertrauensgrenzen (Security)
- **Fremde Archive (`.dfwidget`, `.dfrice`, Update-ZIPs):** Unvertrauenswürdige Eingabe; nur gepatchter `zip`-Parser, Größenlimit, keine Symlinks, strikte Endungs-Allowlist, kein Shell-Exec.
- **Lokaler Port `127.0.0.1:47321`:** Erreichbar durch lokale Browser-Tabs; `Host`-Header-Check blockiert DNS-Rebinding von fremden Webseiten.
- **Externe Installer-Downloads (`Yazi`, `Clink`, `BiRefNet`):** SHA256-Verifikation verhindert Supply-Chain-Manipulation.
- **Diagnose-Export:** Darf niemals `data.json`, Umgebungsvariablen, Clipboard-Daten oder Benutzernamen-Secrets enthalten.

## 4. Test-`Seams` & Abnahmekriterien
- **CVE-Freiheit:** `cargo audit` und GitHub Dependabot melden **0 Critical/High/Moderate** Vulnerabilities auf `main`.
- **Archiv-Security (Unit-Tests):** Tests beweisen Blockierung von Zip-Slip (`../`), Symlinks, Übergrößen (> 25 MB) und ausführbaren Dateien (`.exe`, `.ps1`, `.bat`).
- **HTTP-Server (Unit-Tests):** Tests beweisen `403`/`404` bei fremdem `Host`-Header (`evil.com`) und unbekannten Pfaden auf `browser_sync`.
- **Panic-Logger & Diagnose-Export (Unit-Test):** Schreibtest prüft Log-Rotation und bestätigt, dass `deskforge-diag.zip` keine `data.json` enthält.
- **Installer/Uninstaller-Roundtrip:** Sauberer Install-Test mit ausgewählten Bausteinen + `uninstall.ps1` hinterlässt keine verwaisten Autostart-Einträge, Policies oder versteckte Taskbar.
- **CI-Gate:** `.github/workflows/ci.yml` läuft auf GitHub Actions vollständig grün (`test`, `clippy`, `audit`).

## 5. Falsifikations-Kriterium
Die Public-Release-Härtung gilt als fehlgeschlagen, wenn mindestens einer dieser Fälle eintritt:
- Ein `cargo audit`-Lauf oder Dependabot meldet nach Abschluss weiterhin eine offene `High`- oder `Critical`-Schwachstelle.
- Ein frischer Nutzer kann über `uninstall.ps1` nicht innerhalb von 30 Sekunden alle Änderungen (inkl. Taskbar, Autostart, Browser-Policy und Shell-Hooks) rückstandslos entfernen.
- Ein Crash von `deskforge.exe` erzeugt keinen auswertbaren Eintrag in `logs/deskforge.log`.
