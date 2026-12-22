# SPEC — DeskForge v0.9.0 System-Wide Theme-Sync

## 1. Ziel & Problem
DeskForge synchronisiert die Wallpaper-Farbpalette aktuell in Widgets, Spotlight, Terminal und Browser.
Windows-Systemakzente sowie genutzte Desktop-Apps (VS Code und Obsidian) behalten jedoch ihre statischen Farben.
Ein einheitlicher `ThemeSync`-`Seam` soll diese Zielsysteme bei jedem Wallpaper- oder Theme-Wechsel automatisch anpassen.
Jeder `Adapter` muss im Studio einzeln ein- und ausschaltbar sein und seine Ausgangswerte per 1-Klick-Reset wiederherstellen.

## 2. Nicht-Ziele
- Kein Tiling-Window-Manager und keine Fenster-Layout-Steuerung.
- Kein erzwungener farbiger Windows-Fensterrahmen (`ColorPrevalence` bleibt unverändert).
- Kein automatisches Umschalten des globalen Windows-Light-/Dark-Modus.
- Keine Manipulation von Drittanbieter-Binaries oder nicht-standardisierten Electron-ASAR-Paketen (z. B. kein Patching von Discord/Spotify-Core-Dateien).
- Keine Pflicht-Installation neuer externer Apps.

## 3. Architektur & Grenzen

### Betroffene `Modules` & `Seam`
Das neue `Module` `src/app_sync.rs` kapselt einen gemeinsamen `ThemeSyncAdapter`-`Seam` mit einheitlichem `Interface`:
- `detect() -> AdapterStatus` (prüft, ob Zielsystem vorhanden ist)
- `apply(palette: &ThemePalette, font: &str, backup_dir: &Path) -> Result<AdapterStatus, String>`
- `reset(backup_dir: &Path) -> Result<(), String>`

Geplante `Adapter` am `Seam` (alle einzeln in `config.local.toml` unter `[sync]` schaltbar):
1. **`WindowsAccentAdapter` (`windows_accent`):**
   - Sichert vor der ersten Änderung die Originalwerte aus `HKCU\Software\Microsoft\Windows\DWM` und `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Accent` in `backups/windows-accent.json`.
   - Berechnet die ABGR-DWORD-Werte (`AccentColor`, `AccentColorMenu`) und die 8-stufige `AccentPalette` aus `palette.accent`.
   - Sendet `WM_SETTINGCHANGE("ImmersiveColorSet")` via `SendMessageTimeoutW`, damit laufende Windows-UIs sofort reagieren.
   - Verändert `ColorPrevalence` (Fensterrahmen) und `AppsUseLightTheme` ausdrücklich nicht.
2. **`VsCodeAdapter` (`vscode` — deckt VS Code, VS Code Insiders & Cursor ab):**
   - Erkennt vorhandene `User/settings.json`-Pfade unter `%APPDATA%`.
   - Parst JSONC (Kommentare und Trailing Commas werden vor dem Parsen sicher entfernt); bricht bei ungültigem JSON sofort ab (Fail-Fast), ohne die Datei zu verändern.
   - Sichert vor der ersten Änderung `workbench.colorTheme` und `workbench.colorCustomizations` in `backups/vscode-<id>.json`.
   - Schaltet `workbench.colorTheme` adaptiv zwischen `Default Light Modern` (bei hellem Wallpaper) und `Default Dark Modern` (bei dunklem Wallpaper) um.
   - Setzt `workbench.colorCustomizations` (Editor-Hintergrund, Sidebar, Activity Bar, Tabs, Statusbar, Rahmen, Cursor, Auswahl) passend zu Light Porcelain oder Smoked Obsidian.
   - Schreibt atomar über `.json.df-tmp` + `rename`.
3. **`ObsidianAdapter` (`obsidian`):**
   - Liest die registrierten Vault-Pfade aus `%APPDATA%\obsidian\obsidian.json`.
   - Schreibt `<vault>/.obsidian/snippets/deskforge-theme.css` mit adaptiven Light-/Dark-Variablen (`--background-primary`, `--background-secondary`, `--text-normal`, `--interactive-accent`, `--font-monospace`).
   - Ergänzt `"deskforge-theme"` idempotent in `<vault>/.obsidian/appearance.json` unter `enabledCssSnippets`.
   - Entfernt bei `reset()` den Eintrag aus `enabledCssSnippets` und löscht `deskforge-theme.css`.
4. **Bestehende `Adapter` im selben Studio-Panel bündeln:**
   - `terminal` (Windows Terminal + Starship + Fastfetch)
   - `browser` (Chromium-Policy + Firefox/Zen `userChrome.css` + Live-NewTab)

### Vertrauensgrenzen (Security & Datenintegrität)
- **Nutzer-Konfigurationen als unvertrauenswürdige Eingabe:** `settings.json`, `obsidian.json` und `appearance.json` können beliebig formatiert oder beschädigt sein. Alle Parser arbeiten strikt Fail-Fast und schreiben nur atomar nach erfolgreichem Backup.
- **Kein Path Traversal:** Vault-Pfade aus `obsidian.json` werden vor dem Schreiben auf existierende Verzeichnisse und vorhandenes `.obsidian/` geprüft.
- **Keine Secrets:** `backups/` enthält ausschließlich Farb- und Theme-Metadaten, niemals Tokens oder Credentials, und bleibt in `.gitignore`.

## 4. Test-`Seams` & Abnahmekriterien
- **ABGR-Konvertierung (Unit-Test):** `hex_to_abgr_dword("#C59659")` liefert exakt `0xFF5996C5` (kein Rot/Blau-Tausch); `build_accent_palette` erzeugt exakt 32 Bytes mit monotoner Helligkeitsabstufung.
- **JSONC-Parser & VS-Code-Patching (Unit-Test):** Kommentierte `settings.json` mit Trailing Commas werden sauber geparst; andere Settings bleiben 100 % erhalten; `reset()` stellt Original-Theme und Original-`colorCustomizations` exakt wieder her.
- **Obsidian-Adapter (Unit-Test im Temp-Vault):** Schreibt `deskforge-theme.css`, aktiviert `"deskforge-theme"` idempotent in `appearance.json` und entfernt beides rückstandslos bei `reset()`.
- **Studio-UI:** Jeder der 5 `Adapter` besitzt im Design-Tab einen eigenen Ein/Aus-Schalter und einen Reset-Button; ein deaktivierter `Adapter` schreibt beim Wallpaper-Wechsel keine Dateien oder Registry-Werte.

## 5. Falsifikations-Kriterium
Das Konzept gilt als widerlegt, wenn mindestens einer der folgenden Fälle eintritt:
- VS Code oder Obsidian lädt Änderungen nicht live innerhalb von 2 Sekunden ohne Neustart nach.
- Der JSONC-Parser verliert oder beschädigt bestehende Nutzereinstellungen in `settings.json`.
- Der 1-Klick-Reset stellt die ursprüngliche Windows-Akzentfarbe, das VS-Code-Theme oder die Obsidian-Snippets nicht vollständig wieder her.
