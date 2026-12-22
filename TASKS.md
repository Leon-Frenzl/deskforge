# TASKS — DeskForge v0.9.0 System-Wide Theme-Sync

Kompiliert aus [SPEC.md](SPEC.md) nach Vertical-Slice-Prinzip.

---

### [T-001] Sync-Konfiguration (`[sync]`) & `ThemeSyncAdapter`-`Seam` anlegen
- **Status:** `done` | **Typ:** `[AFK]` | **Bereich:** `[SEC]`
- **blockedBy:** `none`
- **Vertikaler Umfang:** `AppConfig::sync` (`SyncConfig`) in `src/config.rs`, `.gitignore` für `/backups` und `chrome-newtab/.wallpaper.src`, sowie das Kern-`Interface` (`AdapterStatus`, `SyncTargets`, JSONC-Stripper + atomarer Backup-Helper) in `src/app_sync.rs`.
- **Sicherheits-/UI-Grenzen:** Fail-Fast-JSONC-Parser (unvertrauenswürdige Nutzer-JSONs dürfen nicht korrumpiert werden); Backups enthalten keine Secrets und liegen außerhalb von Git.
- **Abnahmekriterien (Test-Seams):**
  - `SyncConfig` deserialisiert abwärtskompatibel aus bestehenden `config.local.toml`-Dateien ohne `[sync]`-Block.
  - Unit-Test für `strip_jsonc` verarbeitet `//`-Kommentare, `/* ... */`-Blöcke, Strings mit `http://` und Trailing Commas korrekt.

### [T-002] `WindowsAccentAdapter` (ABGR-DWORD + `AccentPalette` + Backup/Reset)
- **Status:** `done` | **Typ:** `[AFK]` | **Bereich:** `[SEC]`
- **blockedBy:** `T-001`
- **Vertikaler Umfang:** Implementiert `detect`, `apply` und `reset` für die Windows-Systemakzentfarbe (`HKCU\Software\Microsoft\Windows\DWM\AccentColor`, `Explorer\Accent\AccentColorMenu` & `AccentPalette`) inkl. `WM_SETTINGCHANGE("ImmersiveColorSet")` Broadcast.
- **Sicherheits-/UI-Grenzen:** Schreibt ausschließlich unter `HKCU`, verändert `ColorPrevalence` und `AppsUseLightTheme` nicht, sichert Originalwerte vor der ersten Änderung in `backups/windows-accent.json`.
- **Abnahmekriterien (Test-Seams):**
  - Unit-Test: `hex_to_abgr_dword("#C59659") == 0xFF5996C5`.
  - Unit-Test: `build_accent_palette("#C59659")` liefert exakt 32 Bytes mit abgestufter Luminanz.

### [T-003] `VsCodeAdapter` (VS Code / Insiders / Cursor — Light/Dark + Editor-BG + Reset)
- **Status:** `done` | **Typ:** `[AFK]` | **Bereich:** `[SEC]`
- **blockedBy:** `T-001`
- **Vertikaler Umfang:** Erkennt `settings.json` von VS Code, VS Code Insiders & Cursor, sichert Original-`workbench.colorTheme` & `workbench.colorCustomizations` in `backups/vscode-<id>.json`, schaltet komplettes Light/Dark-Theme inkl. Editor-Hintergrund um und stellt per `reset()` alles exakt wieder her.
- **Sicherheits-/UI-Grenzen:** JSONC-Parser + Fail-Fast bei Syntaxfehler + atomares Schreiben über `.json.df-tmp` + `rename`.
- **Abnahmekriterien (Test-Seams):**
  - Unit-Test mit kommentierter `settings.json` und Trailing Comma: bestehende Nutzereinstellungen bleiben 100 % erhalten, Light- & Dark-Palette schreiben valide Hex-Farben, `reset()` stellt Original-Theme & -Customizations exakt wieder her.

### [T-004] `ObsidianAdapter` (Vault-Erkennung + CSS-Snippet + `appearance.json` + Reset)
- **Status:** `done` | **Typ:** `[AFK]` | **Bereich:** `[SEC]`
- **blockedBy:** `T-001`
- **Vertikaler Umfang:** Liest Vault-Pfade aus `%APPDATA%\obsidian\obsidian.json`, schreibt `<vault>/.obsidian/snippets/deskforge-theme.css`, aktiviert `"deskforge-theme"` idempotent in `appearance.json` und entfernt beides sauber bei `reset()`.
- **Sicherheits-/UI-Grenzen:** Validiert jeden Vault-Pfad aus `obsidian.json` auf existierendes Verzeichnis mit `.obsidian/` (kein Path Traversal / keine beliebigen Schreibziele).
- **Abnahmekriterien (Test-Seams):**
  - Unit-Test im temporären Vault: `apply()` schreibt CSS + aktiviert Snippet idempotent; `reset()` löscht CSS-Datei und entfernt nur `"deskforge-theme"` aus `enabledCssSnippets`.

### [T-005] Orchestrierung, Studio-UI (Adapter-Toggles & 1-Klick-Reset) & Release `v0.9.0`
- **Status:** `done` | **Typ:** `[AFK]` | **Bereich:** `[UI]` `[SEC]`
- **blockedBy:** `T-002`, `T-003`, `T-004`
- **Vertikaler Umfang:** Verdrahtet `app_sync` + `SyncConfig` in `src/main.rs` und `src/theme.rs` (alle 5 Adapter: `windows_accent`, `vscode`, `obsidian`, `terminal`, `browser` respektieren ihre Schalter), ersetzt den Browser-Block im Studio-Design-Tab (`src/launcher_ui.rs`) durch das einheitliche **System-Wide Theme-Sync Panel** mit Ein/Aus-Schalter + Reset-Button pro Adapter, und veröffentlicht `v0.9.0`.
- **Sicherheits-/UI-Grenzen:** Deaktivierte Adapter führen keinerlei Schreibvorgänge aus; alle Controls per Tastatur bedienbar mit klarem `:focus-visible`; `gitleaks` vor Commit.
- **Abnahmekriterien (Test-Seams):**
  - `cargo test` besteht alle Tests mit 0 Warnings.
  - Release-Build `v0.9.0` läuft lokal; `SPEC.md` und `TASKS.md` sind vollständig abgehakt; GitHub Release `v0.9.0` ist veröffentlicht.
