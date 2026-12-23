/// Embedded HTML/CSS/JS for Kagami Studio (`Ctrl+Alt+W` or Tray Icon).
pub const LAUNCHER_HTML: &str = r#"<!doctype html>
<html lang="de">
<head>
<meta charset="utf-8" />
<title>Kagami</title>
<style>
  :root {
    --bg: #0c0e13;
    --surface: #13161f;
    --surface-2: #191d28;
    --border: rgba(255, 255, 255, 0.09);
    --border-hi: rgba(255, 255, 255, 0.16);
    --text: #f3f5f9;
    --text-2: #a0a8ba;
    --text-3: #687084;
    --accent: #5b8cff;
    --accent-2: #7aa3ff;
    --accent-glow: rgba(91, 140, 255, 0.22);
    --green: #34d399;
    --amber: #fbbf24;
    --red: #f87171;
  }

  * { box-sizing: border-box; }

  html, body {
    margin: 0;
    padding: 0;
    width: 100%;
    height: 100%;
    background: transparent;
    color: var(--text);
    font-family: "Segoe UI Variable Text", "Segoe UI Variable", "Segoe UI", system-ui, sans-serif;
    font-size: 13px;
    overflow: hidden;
    -webkit-font-smoothing: antialiased;
  }

  .frame {
    width: 100%;
    height: 100%;
    padding: 36px;
    display: flex;
  }

  .app {
    flex: 1;
    display: flex;
    flex-direction: column;
    background: radial-gradient(120% 80% at 10% 0%, rgba(91, 140, 255, 0.09), transparent 55%),
                linear-gradient(180deg, rgba(16, 19, 27, 0.97), rgba(11, 13, 18, 0.98));
    border: 1px solid var(--border-hi);
    border-radius: 18px;
    box-shadow: 0 10px 22px rgba(0, 0, 0, 0.52), inset 0 1px 0 rgba(255, 255, 255, 0.08);
    overflow: hidden;
  }

  .topbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 12px 16px;
    border-bottom: 1px solid var(--border);
    user-select: none;
    cursor: grab;
  }
  .topbar:active { cursor: grabbing; }

  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .logo {
    width: 26px;
    height: 26px;
    border-radius: 8px;
    background: linear-gradient(135deg, #5b8cff, #3b66f5);
    display: grid;
    place-items: center;
    box-shadow: 0 4px 12px rgba(91, 140, 255, 0.35);
  }
  .brand-name { font-size: 14px; font-weight: 600; letter-spacing: -0.2px; }
  .kbd {
    font-size: 11px;
    color: var(--text-3);
    background: rgba(255, 255, 255, 0.04);
    border: 1px solid var(--border);
    padding: 2px 7px;
    border-radius: 6px;
    font-family: ui-monospace, "Cascadia Code", Consolas, monospace;
  }

  .nav-pills {
    display: flex;
    gap: 3px;
    background: rgba(0, 0, 0, 0.32);
    padding: 3px;
    border-radius: 10px;
    border: 1px solid var(--border);
  }
  .pill {
    background: transparent;
    border: none;
    color: var(--text-2);
    padding: 5px 11px;
    border-radius: 7px;
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
    transition: background 0.15s, color 0.15s;
  }
  .pill:hover { color: var(--text); }
  .pill.active {
    background: var(--surface-2);
    color: var(--text);
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.35), inset 0 1px 0 rgba(255, 255, 255, 0.06);
  }

  .icon-btn {
    width: 30px;
    height: 30px;
    border-radius: 8px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-2);
    display: grid;
    place-items: center;
    cursor: pointer;
    transition: all 0.15s;
  }
  .icon-btn:hover {
    background: rgba(255, 255, 255, 0.07);
    color: var(--text);
    border-color: var(--border);
  }
  .icon-btn:focus-visible, .btn:focus-visible, .pill:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .topbar-right { display: flex; align-items: center; gap: 4px; }

  .body {
    flex: 1;
    overflow-y: auto;
    padding: 18px 20px;
  }
  .body::-webkit-scrollbar { width: 6px; }
  .body::-webkit-scrollbar-thumb { background: rgba(255,255,255,0.12); border-radius: 99px; }

  .view { display: none; }
  .view.active { display: block; }

  .hint { font-size: 11.5px; color: var(--text-3); }
  .hint b { color: var(--text-2); font-weight: 500; }

  .btn {
    background: var(--surface-2);
    color: var(--text);
    border: 1px solid var(--border);
    border-radius: 9px;
    padding: 8px 14px;
    font-size: 12.5px;
    font-weight: 500;
    cursor: pointer;
    font-family: inherit;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    transition: all 0.15s;
  }
  .btn:hover { background: rgba(255, 255, 255, 0.09); border-color: var(--border-hi); }
  .btn.sm { padding: 5px 10px; font-size: 11.5px; border-radius: 7px; }
  .btn.danger { color: var(--red); border-color: rgba(248, 113, 113, 0.25); }
  .btn.danger:hover { background: rgba(248, 113, 113, 0.14); }

  .banner {
    margin-top: 14px;
    padding: 11px 14px;
    border-radius: 11px;
    font-size: 12.5px;
    line-height: 1.45;
    display: none;
  }
  .banner.show { display: block; }
  .banner.ok   { background: rgba(52, 211, 153, 0.11); border: 1px solid rgba(52, 211, 153, 0.32); color: #d1fae5; }

  /* Design Tab: Themes, Layouts, Grid */
  .group-title {
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 1.6px;
    text-transform: uppercase;
    color: var(--text-3);
    margin: 0 0 10px 0;
  }
  .theme-grid {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 8px;
    margin-bottom: 18px;
  }
  .theme-card {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 11px;
    padding: 10px;
    cursor: pointer;
    text-align: left;
    color: var(--text);
    transition: all 0.15s;
  }
  .theme-card:hover { border-color: var(--border-hi); background: var(--surface-2); }
  .theme-card.active {
    border-color: var(--accent);
    box-shadow: 0 0 0 2px var(--accent-glow);
  }
  .swatches {
    display: flex;
    gap: 5px;
    margin-bottom: 8px;
  }
  .sw {
    width: 14px;
    height: 14px;
    border-radius: 99px;
    border: 1px solid rgba(255,255,255,0.2);
  }
  .theme-name { font-size: 12px; font-weight: 600; }

  .layout-grid {
    display: grid;
    grid-template-columns: repeat(2, 1fr);
    gap: 8px;
    margin-bottom: 18px;
  }
  .layout-card {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 11px;
    padding: 11px 13px;
    cursor: pointer;
    text-align: left;
    color: var(--text);
    transition: all 0.15s;
  }
  .layout-card:hover { border-color: var(--accent); background: var(--surface-2); }
  .layout-name { font-size: 12.5px; font-weight: 600; margin-bottom: 3px; }
  .layout-desc { font-size: 11px; color: var(--text-3); line-height: 1.35; }

  .grid-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 11px 14px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 11px;
  }
  .seg {
    display: flex;
    gap: 4px;
    background: rgba(0,0,0,0.35);
    padding: 3px;
    border-radius: 8px;
    border: 1px solid var(--border);
  }
  .seg button {
    background: transparent;
    border: none;
    color: var(--text-2);
    padding: 4px 10px;
    border-radius: 6px;
    font-size: 11.5px;
    cursor: pointer;
  }
  .seg button.active { background: var(--accent); color: #fff; font-weight: 600; }

  /* Widgets List */
  .section-head { display: flex; align-items: center; justify-content: space-between; margin-bottom: 12px; }
  .widget-list { display: flex; flex-direction: column; gap: 8px; }
  .widget-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 11px 14px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 12px;
  }
  .widget-left { display: flex; align-items: center; gap: 11px; min-width: 0; }
  .dot { width: 8px; height: 8px; border-radius: 99px; flex-shrink: 0; }
  .dot.on { background: var(--green); box-shadow: 0 0 8px rgba(52, 211, 153, 0.7); }
  .dot.off { background: var(--text-3); }
  .w-name { font-weight: 600; font-size: 13px; }
  .w-meta { font-size: 11.5px; color: var(--text-3); margin-top: 2px; font-family: ui-monospace, Consolas, monospace; }
  .w-actions { display: flex; gap: 6px; }
  .widget-settings {
    margin-top: 8px;
    padding: 14px 16px;
    background: var(--surface);
    border: 1px solid var(--border-hi);
    border-radius: 12px;
    display: none;
    flex-direction: column;
    gap: 12px;
  }
  .widget-settings.show { display: flex; }
  .ws-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-weight: 600;
    font-size: 12.5px;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--border);
  }
  .ws-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px 16px;
  }
  .ws-field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .ws-label {
    display: flex;
    justify-content: space-between;
    font-size: 11.5px;
    color: var(--text-2);
  }
  .ws-label b { color: var(--text); font-family: ui-monospace, Consolas, monospace; font-weight: 500; }
  .ws-field input[type="range"] {
    width: 100%;
    accent-color: var(--accent);
    cursor: pointer;
  }

  /* Widget Catalog */
  .catalog-toolbar {
    display: flex;
    gap: 8px;
    align-items: center;
    flex-wrap: wrap;
    margin-bottom: 12px;
  }
  .catalog-search {
    flex: 1;
    min-width: 180px;
    background: rgba(0,0,0,0.38);
    color: var(--text);
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 7px 10px;
    font-size: 12px;
    font-family: inherit;
    outline: none;
  }
  .catalog-search:focus { border-color: var(--accent); }
  .catalog-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }
  .cat-card {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 12px;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
  }
  .cat-preview {
    width: 100%;
    aspect-ratio: 16 / 9;
    object-fit: cover;
    display: block;
    border-bottom: 1px solid var(--border);
    background: #1b0a12;
  }
  .cat-body {
    padding: 11px 13px 12px;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    flex: 1;
    gap: 8px;
  }
  .cat-top {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
  }
  .cat-name { font-weight: 600; font-size: 13px; color: var(--text); }
  .cat-tag {
    font-size: 10px;
    color: var(--accent-2);
    text-transform: uppercase;
    letter-spacing: 0.7px;
    font-weight: 600;
    flex-shrink: 0;
  }
  .cat-desc { font-size: 11.5px; color: var(--text-2); line-height: 1.4; }
  .cat-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding-top: 6px;
    border-top: 1px solid var(--border);
  }
  .cat-badges { display: flex; flex-wrap: wrap; gap: 4px; }
  .cat-badge {
    font-size: 10px;
    color: var(--text-3);
    border: 1px solid var(--border);
    border-radius: 5px;
    padding: 1px 6px;
    font-family: ui-monospace, Consolas, monospace;
  }
</style>
</head>
<body>
<div class="frame">
  <div class="app">
    <div class="topbar" id="dragHeader">
      <div class="brand">
        <div class="logo">
          <svg width="14" height="14" viewBox="0 0 16 16" fill="none">
            <rect x="1.5" y="1.5" width="5.5" height="5.5" rx="1.5" fill="white"/>
            <rect x="9" y="1.5" width="5.5" height="5.5" rx="1.5" fill="white" fill-opacity="0.7"/>
            <rect x="1.5" y="9" width="5.5" height="5.5" rx="1.5" fill="white" fill-opacity="0.7"/>
            <rect x="9" y="9" width="5.5" height="5.5" rx="1.5" fill="white"/>
          </svg>
        </div>
        <span class="brand-name">Kagami</span>
        <span class="kbd" id="versionBadge">v…</span>
        <span class="kbd">Ctrl+Alt+W</span>
        <button id="updateBadge" class="btn sm" style="padding:3px 9px;" onclick="openUpdateUrl()" title="Auf neue Kagami-Version prüfen">↻ Update</button>
      </div>

      <div class="nav-pills">
        <button class="pill active" data-tab="design">Design</button>
        <button class="pill" data-tab="widgets">Widgets</button>
        <button class="pill" data-tab="catalog">Entdecken</button>
      </div>

      <div class="topbar-right">
        <button class="icon-btn" title="Diagnose-Bundle exportieren (kagami-diag.zip)" aria-label="Diagnose-Bundle exportieren" onclick="exportDiagnostics()">
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/><line x1="12" y1="18" x2="12" y2="12"/><line x1="9" y1="15" x2="15" y2="15"/></svg>
        </button>
        <button class="icon-btn" title="Widgets-Ordner öffnen" aria-label="Widgets-Ordner öffnen" onclick="call('openWidgetsFolder')">
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/></svg>
        </button>
        <button class="icon-btn" title="Schließen (Esc)" onclick="call('hideLauncher')">
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
        </button>
      </div>
    </div>

    <div class="body">
      <!-- DESIGN VIEW (Themes + Layouts + Grid) -->
      <div id="view-design" class="view active">
        <div class="group-title">Globales Desktop-Theme (live für alle Widgets)</div>
        <div id="themeGrid" class="theme-grid"></div>

        <div class="group-title">Wallpaper-Profile (lokal in <code>profiles/</code>)</div>
        <div class="grid-row" style="margin-bottom: 10px; gap: 10px; flex-wrap: wrap;">
          <div style="min-width: 220px; flex: 1;">
            <div style="font-weight:600; font-size:12.5px;">Setup an aktuelles Wallpaper knüpfen</div>
            <div class="hint" id="wpProfileHint">Speichert Theme, Font, alle Widget-Positionen &amp; Einstellungen lokal für dieses Wallpaper.</div>
          </div>
          <div class="seg" id="autoProfileSeg">
            <button data-auto="true" onclick="setAutoProfiles(true)">Auto-Laden: An</button>
            <button data-auto="false" onclick="setAutoProfiles(false)">Aus</button>
          </div>
        </div>
        <div style="display:flex; gap:8px; margin-bottom:10px;">
          <input id="wpProfileName" type="text" placeholder="Profilname (z. B. White Oni, Orange Sunset…)" style="flex:1;background:rgba(0,0,0,0.38);color:var(--text);border:1px solid var(--border);border-radius:8px;padding:7px 10px;font-size:12px;font-family:inherit;outline:none;" />
          <button class="btn primary" onclick="saveWpProfile()">Für dieses Wallpaper speichern</button>
        </div>
        <div id="wpProfileList" style="display:flex;flex-direction:column;gap:6px;margin-bottom:14px;"></div>

        <div class="group-title">1-Klick Layout-Presets</div>
        <div id="layoutGrid" class="layout-grid"></div>

        <div class="group-title">Einheitliche Schriftart (Nerd Font für alle Widgets)</div>
        <div class="grid-row" style="margin-bottom: 14px; gap: 12px;">
          <div>
            <div style="font-weight:600; font-size:12.5px;">Globale Nerd Font</div>
            <div class="hint">Wendet eine installierte Nerd Font einheitlich live auf alle Widgets &amp; Spotlight an.</div>
          </div>
          <select id="fontSelect" onchange="setFontFamily(this.value)" style="background:rgba(0,0,0,0.38);color:var(--text);border:1px solid var(--border);border-radius:8px;padding:6px 10px;font-size:12px;font-family:inherit;outline:none;min-width:190px;cursor:pointer;">
            <option value="">Widget-Standard</option>
          </select>
        </div>

        <div class="group-title">Snap-to-Grid beim Verschieben</div>
        <div class="grid-row" style="margin-bottom: 14px;">
          <div>
            <div style="font-weight:600; font-size:12.5px;">Ausrichtungs-Raster</div>
            <div class="hint">Rastet Widgets beim Loslassen sauber auf exakten Fluchtlinien ein.</div>
          </div>
          <div class="seg" id="gridSeg">
            <button data-grid="0" onclick="setGrid(0)">Aus</button>
            <button data-grid="16" onclick="setGrid(16)">16 px</button>
            <button data-grid="24" onclick="setGrid(24)">24 px</button>
          </div>
        </div>

        <div class="group-title">Edit-Modus &amp; Desktop-Click-Through</div>
        <div class="grid-row" style="margin-bottom: 14px; gap: 10px;">
          <div>
            <div style="font-weight:600; font-size:12.5px;">Globaler Edit-Modus (<code>Ctrl+Alt+E</code>)</div>
            <div class="hint">Außerhalb von <code>Ctrl+Alt+E</code> sind alle Widgets nicht anklickbar (Click-Through). Im Edit-Modus lassen sie sich verschieben, skalieren und anpassen.</div>
          </div>
          <div style="display:flex;gap:8px;align-items:center;">
            <button class="btn sm" id="btnEditMode" onclick="toggleEditMode()">Edit-Modus: Aus</button>
          </div>
        </div>

        <div class="group-title">Durchscheinende Fenster (Pro App &amp; Prozent)</div>
        <div class="grid-row" style="margin-bottom: 14px; flex-direction: column; align-items: stretch; gap: 10px;">
          <div style="display:flex; justify-content:space-between; align-items:center; gap:10px; flex-wrap:wrap;">
            <div>
              <div style="font-weight:600; font-size:12.5px;">Per-App Fenster-Transparenz (Hyprland-Stil)</div>
              <div class="hint">Legt pro App die Deckkraft (Aktiv &amp; Inaktiv in %) live fest — auch im Vollbild/Maximiert. Browser bleiben automatisch bei 100 %.</div>
            </div>
            <div style="display:flex; gap:8px; align-items:center;">
              <button class="btn sm" onclick="loadDesign()">Apps neu laden</button>
              <div class="seg" id="winOpacitySeg">
                <button data-op="true" onclick="setWindowOpacityEnabled(true)">An</button>
                <button data-op="false" onclick="setWindowOpacityEnabled(false)">Aus</button>
              </div>
            </div>
          </div>
          <div style="display:flex; gap:8px; align-items:center; flex-wrap:wrap;">
            <input id="winOpProcInput" type="text" placeholder="Prozessname (z. B. code.exe, obsidian.exe, explorer.exe)…" style="flex:1; min-width:190px; background:rgba(0,0,0,0.34); color:var(--text); border:1px solid var(--border); border-radius:8px; padding:6px 10px; font-size:12px; font-family:inherit; outline:none;" />
            <button class="btn sm primary" onclick="addWindowOpacityRuleFromInput()">+ Regel</button>
          </div>
          <div id="runningProcChips" style="display:flex; flex-wrap:wrap; gap:6px;"></div>
          <div id="windowOpacityRuleList" style="display:flex; flex-direction:column; gap:6px;"></div>
        </div>

        <div class="group-title">SwayOSD Glass-Overlays (Lautstärke, Mute, Medien &amp; CapsLock)</div>
        <div class="grid-row" style="margin-bottom: 14px; gap: 10px;">
          <div>
            <div style="font-weight:600; font-size:12.5px;">Kagami Glass-OSD</div>
            <div class="hint">Ersetzt das Windows-Lautstärke-Popup durch eine schwebende Acrylic-Pill in deiner Wallpaper-Farbe (ohne Fokus-Klau).</div>
          </div>
          <div style="display:flex; gap:8px; align-items:center;">
            <button class="btn sm" onclick="testOsd()">OSD testen</button>
            <div class="seg" id="osdSeg">
              <button data-osd="true" onclick="setOsdEnabled(true)">An</button>
              <button data-osd="false" onclick="setOsdEnabled(false)">Aus</button>
            </div>
          </div>
        </div>

        <div class="group-title">Dotfiles Export &amp; Import (<code>.kagami-rice</code>)</div>
        <div class="grid-row" style="margin-bottom: 14px; flex-direction: column; align-items: stretch; gap: 10px;">
          <div>
            <div style="font-weight:600; font-size:12.5px;">Komplettes Setup teilen oder auf einen anderen PC übertragen</div>
            <div class="hint">Packt Wallpaper, alle Widget-Positionen &amp; Daten, Theme, Nerd Font, Sync-Regeln sowie Starship- &amp; Fastfetch-Configs in eine einzige <code>.kagami-rice</code> Datei.</div>
          </div>
          <div style="display:flex; gap:8px; align-items:center; flex-wrap:wrap;">
            <input id="riceBundleName" type="text" placeholder="Setup-Name (z. B. Obsidian Gold)…" style="flex:1; min-width:180px; background:rgba(0,0,0,0.34); color:var(--text); border:1px solid var(--border); border-radius:8px; padding:6px 10px; font-size:12px; font-family:inherit; outline:none;" />
            <button class="btn sm primary" onclick="exportRiceBundle()">Exportieren (.kagami-rice)</button>
            <button class="btn sm" onclick="importRiceBundle()">Importieren…</button>
          </div>
        </div>

        <div class="group-title">System-Wide Theme-Sync (Einzeln schaltbar &amp; 1-Klick-Reset)</div>
        <div class="grid-row" style="margin-bottom: 14px; flex-direction: column; align-items: stretch; gap: 10px;">
          <div style="display:flex; justify-content:space-between; align-items:center; gap:10px; flex-wrap:wrap;">
            <div>
              <div style="font-weight:600; font-size:12.5px;">App- &amp; System-Adapter</div>
              <div class="hint">Passt Windows-Akzentfarbe, VS Code, Obsidian, Terminal &amp; Browser live ans Wallpaper an. Jeder Adapter ist einzeln steuer- und zurücksetzbar.</div>
            </div>
            <div style="display:flex; gap:6px; flex-wrap:wrap;">
              <button class="btn sm" onclick="syncAllAppsNow()">Alle syncen</button>
              <button class="btn sm" onclick="openLiveNewTab()">Live-Startseite</button>
              <button class="btn sm" onclick="openBrowserThemeFolder()">Extension-Ordner</button>
            </div>
          </div>
          <div id="syncAdapterList" style="display:flex; flex-direction:column; gap:6px;"></div>
        </div>

        <div class="group-title">Windows-Taskbar & App-Launcher</div>
        <div class="grid-row">
          <div>
            <div style="font-weight:600; font-size:12.5px;">Windows-Taskbar</div>
            <div class="hint">Blendet die Taskbar komplett aus (wird beim Beenden automatisch wiederhergestellt). App-Launcher: <b>Alt+Space</b>.</div>
          </div>
          <div class="seg" id="taskbarSeg">
            <button data-hidden="false" onclick="setTaskbar(false)">Sichtbar</button>
            <button data-hidden="true" onclick="setTaskbar(true)">Ausblenden</button>
          </div>
        </div>
        <div id="designStatus" class="banner ok"></div>
      </div>

      <!-- WIDGETS VIEW -->
      <div id="view-widgets" class="view">
        <div class="section-head">
          <span class="hint">Skalierung, Monitor &amp; Widget-Optionen direkt am Desktop über <code>Ctrl+Alt+E</code></span>
          <div style="display:flex;gap:6px;flex-wrap:wrap;">
            <button class="btn sm" style="background:var(--accent);color:#fff;border-color:transparent;font-weight:600;" onclick="openDesktopEditMode()">Auf Desktop bearbeiten (Ctrl+Alt+E)</button>
            <button class="btn sm" style="color:var(--accent-2);border-color:rgba(91,140,255,0.4);" onclick="toggleCreateDrawer()">+ Neues Widget</button>
            <button class="btn sm" onclick="importWidgetPkg()">Import (.kgwidget)</button>
            <button class="btn sm" onclick="refreshWidgets()">Aktualisieren</button>
          </div>
        </div>

        <!-- Create New Widget Drawer -->
        <div id="createWidgetDrawer" class="widget-settings" style="margin-top:0;margin-bottom:10px;">
          <div class="ws-head">
            <span>Neues Widget erstellen</span>
            <button class="btn sm" onclick="toggleCreateDrawer(false)">Schließen</button>
          </div>
          <div class="ws-grid">
            <div class="ws-field">
              <div class="ws-label"><span>Name</span></div>
              <input id="cwName" type="text" placeholder="z. B. Meine Notizen" style="background:rgba(0,0,0,0.35);color:var(--text);border:1px solid var(--border);border-radius:8px;padding:7px 10px;font-size:12.5px;font-family:inherit;outline:none;" />
            </div>
            <div class="ws-field">
              <div class="ws-label"><span>Vorlage</span></div>
              <select id="cwTemplate" style="background:rgba(0,0,0,0.35);color:var(--text);border:1px solid var(--border);border-radius:8px;padding:7px 10px;font-size:12.5px;font-family:inherit;outline:none;">
                <option value="note">Minimal-Notiz (Storage)</option>
                <option value="metric">Live System-Metrik (CPU/RAM)</option>
                <option value="api">Web-API / Live-Ticker (HTTP)</option>
                <option value="blank">Blank Canvas (SDK-Vorlage)</option>
              </select>
            </div>
            <div class="ws-field">
              <div class="ws-label"><span>Größe</span></div>
              <div class="seg" id="cwSizeSeg">
                <button data-size="sm" onclick="pickCreateSize('sm')">S (260×120)</button>
                <button data-size="md" class="active" onclick="pickCreateSize('md')">M (360×180)</button>
                <button data-size="lg" onclick="pickCreateSize('lg')">L (480×240)</button>
              </div>
            </div>
            <div class="ws-field" style="justify-content:flex-end;align-items:flex-end;">
              <button class="btn sm" style="background:var(--accent);color:#fff;border-color:transparent;padding:7px 14px;font-weight:600;" onclick="submitCreateWidget()">Erstellen &amp; Ordner öffnen</button>
            </div>
          </div>
        </div>

        <div id="widgetStatus" class="banner ok" style="margin-top:0;margin-bottom:10px;"></div>
        <div id="widgetList" class="widget-list"></div>
      </div>

      <!-- CATALOG VIEW -->
      <div id="view-catalog" class="view">
        <div class="section-head">
          <span class="hint" id="catalogSummary">Offizielle Kagami Widget-Library — SHA256-geprüfter 1-Klick-Paketmanager (<code>permissions.shell = []</code>)</span>
          <button class="btn sm" onclick="loadCatalog(true)">Aktualisieren</button>
        </div>
        <div class="catalog-toolbar">
          <input id="catalogSearch" class="catalog-search" type="search" placeholder="Widgets durchsuchen (Name, Tag, Kategorie)…" oninput="renderCatalog()" />
          <div class="seg" id="catalogCatSeg">
            <button class="active" data-cat="all" onclick="pickCatalogCat('all')">Alle</button>
            <button data-cat="starter" onclick="pickCatalogCat('starter')">Starter</button>
            <button data-cat="productivity" onclick="pickCatalogCat('productivity')">Produktivität</button>
            <button data-cat="ricing" onclick="pickCatalogCat('ricing')">Ricing</button>
            <button data-cat="dev" onclick="pickCatalogCat('dev')">Dev</button>
          </div>
        </div>
        <div id="catalogStatus" class="banner ok" style="margin-top:0;margin-bottom:10px;"></div>
        <div id="catalogGrid" class="catalog-grid"></div>
      </div>
    </div>
  </div>
</div>

<script>
let nextId = 1;
const pending = new Map();

window.__launcherResolve = (id, ok, payload) => {
  const entry = pending.get(id);
  if (!entry) return;
  pending.delete(id);
  if (ok) entry.resolve(payload);
  else entry.reject(new Error(typeof payload === 'string' ? payload : JSON.stringify(payload)));
};

function call(method, params = {}) {
  return new Promise((resolve, reject) => {
    const id = nextId++;
    pending.set(id, { resolve, reject });
    window.ipc.postMessage(JSON.stringify({ id, method, params }));
  });
}

document.getElementById('dragHeader').addEventListener('mousedown', (e) => {
  if (e.button === 0 && !e.target.closest('button')) {
    call('startDrag').catch(() => {});
  }
});

document.querySelectorAll('.pill').forEach(btn => {
  btn.addEventListener('click', () => {
    document.querySelectorAll('.pill').forEach(b => b.classList.remove('active'));
    document.querySelectorAll('.view').forEach(v => v.classList.remove('active'));
    btn.classList.add('active');
    document.getElementById('view-' + btn.dataset.tab).classList.add('active');
    if (btn.dataset.tab === 'widgets') refreshWidgets();
    if (btn.dataset.tab === 'design') loadDesign();
    if (btn.dataset.tab === 'catalog') loadCatalog(false);
  });
});

async function loadDesign() {
  const state = await call('getDesignState');
  const tg = document.getElementById('themeGrid');
  tg.innerHTML = state.themes.map(t => `
    <button class="theme-card ${t.id === state.active_theme ? 'active' : ''}" onclick='pickTheme(${JSON.stringify(t.id)})'>
      <div class="swatches">
        <span class="sw" style="background:${t.fg}"></span>
        <span class="sw" style="background:${t.accent}"></span>
        <span class="sw" style="background:${t.accent_2}"></span>
      </div>
      <div class="theme-name">${escapeHtml(t.name)}</div>
    </button>
  `).join('');

  const lg = document.getElementById('layoutGrid');
  lg.innerHTML = state.layouts.map(l => `
    <button class="layout-card" onclick='pickLayout(${JSON.stringify(l.id)}, ${JSON.stringify(l.name)})'>
      <div class="layout-name">${escapeHtml(l.name)}</div>
      <div class="layout-desc">${escapeHtml(l.description)}</div>
    </button>
  `).join('');

  document.querySelectorAll('#autoProfileSeg button').forEach(b => {
    b.classList.toggle('active', (b.dataset.auto === 'true') === (state.auto_wallpaper_profiles !== false));
  });

  const curWp = state.current_wallpaper_id || '';
  const profs = Array.isArray(state.wallpaper_profiles) ? state.wallpaper_profiles : [];
  const activeProf = profs.find(p => p.wallpaper_id === curWp);
  const wpHint = document.getElementById('wpProfileHint');
  if (wpHint) {
    if (activeProf) {
      wpHint.innerHTML = `Aktives Wallpaper (<code>${escapeHtml(curWp.slice(0, 8))}</code>) verknüpft mit <b>${escapeHtml(activeProf.label)}</b>.`;
    } else if (curWp) {
      wpHint.innerHTML = `Aktives Wallpaper (<code>${escapeHtml(curWp.slice(0, 8))}</code>) hat noch kein gespeichertes Profil.`;
    }
  }
  const wpInput = document.getElementById('wpProfileName');
  if (wpInput && activeProf && !wpInput.value) {
    wpInput.placeholder = `Überschreiben: ${activeProf.label}`;
  }
  const wpList = document.getElementById('wpProfileList');
  if (wpList) {
    if (!profs.length) {
      wpList.innerHTML = '<div class="hint">Noch keine Wallpaper-Profile gespeichert.</div>';
    } else {
      wpList.innerHTML = profs.map(p => {
        const isCur = p.wallpaper_id === curWp;
        const thumb = p.thumbnail_data_url
          ? `<img src="${p.thumbnail_data_url}" style="width:52px;height:30px;object-fit:cover;border-radius:5px;border:1px solid var(--border);flex-shrink:0;" alt="" />`
          : '';
        return `<div class="grid-row" style="padding:8px 10px;gap:10px;${isCur ? 'border-color:rgba(91,140,255,0.55);' : ''}">
          <div style="display:flex;align-items:center;gap:10px;min-width:0;">
            ${thumb}
            <div style="min-width:0;">
              <div style="font-weight:600;font-size:12px;">${escapeHtml(p.label)} ${isCur ? '<span style="color:var(--accent-2);font-size:10px;margin-left:6px;">● AKTIV</span>' : ''}</div>
              <div class="hint">ID <code>${escapeHtml(p.wallpaper_id.slice(0, 8))}</code> · Theme: ${escapeHtml(p.theme)} · ${p.enabled_count}/${p.widget_count} Widgets</div>
            </div>
          </div>
          <div style="display:flex;gap:6px;flex-shrink:0;">
            <button class="btn sm" onclick='applyWpProfile(${JSON.stringify(p.wallpaper_id)})'>${p.has_wallpaper ? 'Wechseln' : 'Anwenden'}</button>
            <button class="btn sm danger" onclick='deleteWpProfile(${JSON.stringify(p.wallpaper_id)}, ${JSON.stringify(p.label)})'>Löschen</button>
          </div>
        </div>`;
      }).join('');
    }
  }

  document.querySelectorAll('#gridSeg button').forEach(b => {
    b.classList.toggle('active', Number(b.dataset.grid) === Number(state.grid_snap));
  });

  document.querySelectorAll('#lockOutsideSeg button').forEach(b => {
    b.classList.toggle('active', (b.dataset.locked === 'true') === !!state.lock_outside_edit);
  });
  const btnEdit = document.getElementById('btnEditMode');
  if (btnEdit) {
    btnEdit.textContent = state.edit_mode ? 'Edit-Modus: AN' : 'Edit-Modus: Aus';
    btnEdit.classList.toggle('primary', !!state.edit_mode);
  }

  document.querySelectorAll('#taskbarSeg button').forEach(b => {
    b.classList.toggle('active', (b.dataset.hidden === 'true') === !!state.hide_taskbar);
  });
  document.querySelectorAll('#osdSeg button').forEach(b => {
    b.classList.toggle('active', (b.dataset.osd === 'true') === (state.osd_enabled !== false));
  });
  document.querySelectorAll('#winOpacitySeg button').forEach(b => {
    b.classList.toggle('active', (b.dataset.op === 'true') === (state.window_opacity_enabled !== false));
  });
  renderWindowOpacityPanel(state.window_opacity_rules || [], state.running_app_processes || []);

  const sel = document.getElementById('fontSelect');
  if (sel) {
    const fonts = Array.isArray(state.installed_fonts) ? state.installed_fonts : [];
    const active = state.font_family || '';
    const opts = ['<option value="">Widget-Standard</option>'];
    for (const f of fonts) {
      opts.push(`<option value="${escapeHtml(f)}">${escapeHtml(f)}</option>`);
    }
    if (active && !fonts.includes(active)) {
      opts.push(`<option value="${escapeHtml(active)}">${escapeHtml(active)}</option>`);
    }
    sel.innerHTML = opts.join('');
    sel.value = active;
  }

  renderSyncAdapters(state.sync_adapters);
}

function renderSyncAdapters(adapters) {
  const box = document.getElementById('syncAdapterList');
  if (!box) return;
  if (!Array.isArray(adapters) || !adapters.length) {
    box.innerHTML = '<span class="hint">Keine Sync-Adapter verfügbar.</span>';
    return;
  }
  box.innerHTML = adapters.map(a => {
    const canReset = ['windows_accent', 'vscode', 'obsidian', 'browser', 'yazi'].includes(a.id);
    const resetBtn = canReset
      ? `<button class="btn sm" onclick="resetSyncAdapter('${escapeHtml(a.id)}')" title="Originalwerte wiederherstellen & Adapter pausieren">Reset</button>`
      : '';
    const toggleLabel = a.enabled ? 'Aktiv' : 'Aus';
    const toggleStyle = a.enabled ? 'border-color:var(--accent);color:var(--accent);' : 'opacity:0.65;';
    return `<div style="display:flex;align-items:center;justify-content:space-between;gap:10px;padding:7px 10px;border-radius:8px;border:1px solid var(--border);background:rgba(255,255,255,0.025);">
      <div style="min-width:0;flex:1;">
        <div style="font-size:12px;font-weight:600;color:var(--text);">${escapeHtml(a.name)}</div>
        <div class="hint" style="margin:0;font-size:11px;">${escapeHtml(a.detail)}</div>
      </div>
      <div style="display:flex;gap:6px;flex-shrink:0;">
        <button class="btn sm" style="${toggleStyle}" onclick="toggleSyncAdapter('${escapeHtml(a.id)}', ${!a.enabled})">${toggleLabel}</button>
        ${resetBtn}
      </div>
    </div>`;
  }).join('');
}

async function syncAllAppsNow() {
  const res = await call('syncAllAppsNow');
  renderSyncAdapters(res.adapters);
  flashDesign('Alle aktiven System- & App-Adapter wurden live synchronisiert.');
}

async function toggleSyncAdapter(id, enabled) {
  const res = await call('setSyncAdapter', { id, enabled });
  renderSyncAdapters(res.adapters);
  flashDesign(enabled ? `Adapter „${id}“ aktiviert und synchronisiert.` : `Adapter „${id}“ deaktiviert.`);
}

async function resetSyncAdapter(id) {
  try {
    const res = await call('resetSyncAdapter', { id });
    renderSyncAdapters(res.adapters);
    flashDesign(res.message || `Adapter „${id}“ zurückgesetzt.`);
  } catch (e) {
    flashDesign(`Reset Hinweis: ${e.message}`);
  }
}

async function openLiveNewTab() {
  await call('openLiveNewTab');
  flashDesign('Live-Startseite (http://127.0.0.1:47321/newtab) im Browser geöffnet.');
}

async function openBrowserThemeFolder() {
  await call('openBrowserThemeFolder');
  flashDesign('Extension-Ordner geöffnet (chrome-newtab / chrome-theme).');
}

async function setOsdEnabled(enabled) {
  await call('setOsdEnabled', { enabled });
  await loadDesign();
  flashDesign(enabled ? 'Kagami Glass-OSD aktiviert (Volume/Mute/Media/CapsLock).' : 'Kagami Glass-OSD deaktiviert (Standard-Windows-OSD aktiv).');
}

function renderRunningChips(rules, running) {
  const chips = document.getElementById('runningProcChips');
  if (!chips) return;
  const existing = new Set((rules || []).map(r => r.process));
  const avail = (running || []).filter(p => !existing.has(p.process)).slice(0, 14);
  if (!avail.length) {
    chips.innerHTML = '<span class="hint" style="margin:0;font-size:11px;">Aktive Programme: alle offenen Apps sind bereits in deiner Liste (Browser sind ausgenommen).</span>';
    return;
  }
  chips.innerHTML = `<span class="hint" style="margin:0;align-self:center;font-size:11px;">Aktive Programme:</span>` + avail.map(p =>
    `<button class="btn sm" style="padding:3px 9px;font-size:11px;display:inline-flex;align-items:center;gap:5px;" title="${escapeHtml(p.sample_title)}" onclick="quickAddOpacityRule('${escapeHtml(p.process)}')"><span style="width:6px;height:6px;border-radius:50%;background:var(--accent);display:inline-block;"></span>+ ${escapeHtml(p.process)}</button>`
  ).join('');
}

function renderWindowOpacityPanel(rules, running) {
  renderRunningChips(rules, running);
  const list = document.getElementById('windowOpacityRuleList');
  const runningSet = new Set((running || []).map(p => p.process));
  if (list) {
    if (!rules || !rules.length) {
      list.innerHTML = '<div class="hint" style="margin:0;font-size:11.5px;">Noch keine Regeln — klicke oben auf ein aktives Programm oder gib z. B. <code>code.exe</code> ein.</div>';
      return;
    }
    list.innerHTML = rules.map(r => {
      const p = escapeHtml(r.process);
      const isRunning = runningSet.has(r.process);
      const liveBadge = isRunning
        ? `<span style="font-size:10px;color:var(--accent);font-family:monospace;letter-spacing:0.06em;">● AKTIV</span>`
        : `<span style="font-size:10px;color:var(--muted);font-family:monospace;opacity:0.65;">OFFLINE</span>`;
      const toggleStyle = r.enabled ? 'border-color:var(--accent);color:var(--accent);' : 'opacity:0.6;';
      return `<div style="display:flex;flex-direction:column;gap:6px;padding:8px 10px;border-radius:8px;border:1px solid var(--border);background:rgba(255,255,255,0.025);">
        <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;">
          <div style="display:flex;align-items:center;gap:8px;">
            <b style="font-size:12px;color:var(--text);font-family:monospace;">${p}</b>
            ${liveBadge}
          </div>
          <div style="display:flex;gap:6px;">
            <button class="btn sm" style="${toggleStyle}" onclick="saveOpacityRule('${p}', ${r.active_opacity}, ${r.inactive_opacity}, ${!r.enabled})">${r.enabled ? 'Aktiv' : 'Aus'}</button>
            <button class="btn sm" onclick="deleteOpacityRule('${p}')" title="Regel entfernen & auf 100 % zurücksetzen">×</button>
          </div>
        </div>
        <div style="display:grid;grid-template-columns:1fr 1fr;gap:10px;align-items:center;">
          <label style="display:flex;align-items:center;gap:8px;font-size:11px;color:var(--muted);">
            <span style="min-width:68px;">Aktiv: <b id="opA_${p.replace(/[^a-z0-9]/g,'_')}">${r.active_opacity}%</b></span>
            <input type="range" min="40" max="100" value="${r.active_opacity}" style="flex:1;accent-color:var(--accent);"
              oninput="document.getElementById('opA_${p.replace(/[^a-z0-9]/g,'_')}').textContent=this.value+'%'; liveSaveOpacityRule('${p}', Number(this.value), ${r.inactive_opacity}, ${r.enabled})"
              onchange="saveOpacityRule('${p}', Number(this.value), ${r.inactive_opacity}, ${r.enabled})" />
          </label>
          <label style="display:flex;align-items:center;gap:8px;font-size:11px;color:var(--muted);">
            <span style="min-width:76px;">Inaktiv: <b id="opI_${p.replace(/[^a-z0-9]/g,'_')}">${r.inactive_opacity}%</b></span>
            <input type="range" min="40" max="100" value="${r.inactive_opacity}" style="flex:1;accent-color:var(--accent);"
              oninput="document.getElementById('opI_${p.replace(/[^a-z0-9]/g,'_')}').textContent=this.value+'%'; liveSaveOpacityRule('${p}', ${r.active_opacity}, Number(this.value), ${r.enabled})"
              onchange="saveOpacityRule('${p}', ${r.active_opacity}, Number(this.value), ${r.enabled})" />
          </label>
        </div>
      </div>`;
    }).join('');
  }
}

setInterval(async () => {
  if (document.visibilityState !== 'visible') return;
  const designView = document.getElementById('view-design');
  if (!designView || !designView.classList.contains('active')) return;
  try {
    const res = await call('listRunningAppProcesses');
    if (res && Array.isArray(res.running)) {
      renderRunningChips(res.rules || [], res.running);
    }
  } catch {}
}, 2500);

async function setWindowOpacityEnabled(enabled) {
  await call('setWindowOpacityEnabled', { enabled });
  await loadDesign();
  flashDesign(enabled ? 'Per-App Fenster-Transparenz aktiviert.' : 'Per-App Fenster-Transparenz deaktiviert (alle Fenster auf 100 %).');
}

async function quickAddOpacityRule(proc) {
  await call('upsertWindowOpacityRule', { process: proc, active_opacity: 92, inactive_opacity: 82, enabled: true });
  await loadDesign();
  flashDesign(`Transparenz-Regel für ${proc} (92% / 82%) live angewendet.`);
}

async function addWindowOpacityRuleFromInput() {
  const input = document.getElementById('winOpProcInput');
  const raw = input ? input.value.trim() : '';
  if (!raw) return;
  try {
    await call('upsertWindowOpacityRule', { process: raw, active_opacity: 92, inactive_opacity: 82, enabled: true });
    if (input) input.value = '';
    await loadDesign();
    flashDesign(`Transparenz-Regel für ${raw} hinzugefügt.`);
  } catch (e) {
    flashDesign(`Fehler: ${e.message}`);
  }
}

let __opTimer = null;
function liveSaveOpacityRule(proc, active, inactive, enabled) {
  clearTimeout(__opTimer);
  __opTimer = setTimeout(() => {
    call('upsertWindowOpacityRule', { process: proc, active_opacity: active, inactive_opacity: inactive, enabled }).catch(() => {});
  }, 45);
}

async function saveOpacityRule(proc, active, inactive, enabled) {
  clearTimeout(__opTimer);
  await call('upsertWindowOpacityRule', { process: proc, active_opacity: active, inactive_opacity: inactive, enabled });
  await loadDesign();
}

async function deleteOpacityRule(proc) {
  await call('deleteWindowOpacityRule', { process: proc });
  await loadDesign();
  flashDesign(`Regel für ${proc} entfernt (Fenster auf 100 % zurückgesetzt).`);
}

async function testOsd() {
  await call('testOsd');
  flashDesign('Live Glass-OSD ausgelöst.');
}

async function exportRiceBundle() {
  const input = document.getElementById('riceBundleName');
  const name = (input && input.value.trim()) ? input.value.trim() : 'Kagami Rice';
  try {
    const res = await call('exportRiceBundle', { name });
    if (res && res.cancelled) return;
    const kb = Math.max(1, Math.round((res.bytes || 0) / 1024));
    flashDesign(`Exportiert: „${res.name}“ (${kb} KB · ${res.widget_count} Widgets${res.has_wallpaper ? ' · inkl. Wallpaper' : ''}).`);
  } catch (e) {
    flashDesign(`Export fehlgeschlagen: ${e.message}`);
  }
}

async function importRiceBundle() {
  try {
    const res = await call('importRiceBundle');
    if (res && res.cancelled) return;
    await loadDesign();
    flashDesign(`Setup „${res.name}“ importiert (${res.widget_count} Widgets${res.restored_wallpaper ? ' · Wallpaper aktiv' : ''}${res.restored_starship ? ' · Starship' : ''}${res.restored_fastfetch ? ' · Fastfetch' : ''}).`);
  } catch (e) {
    flashDesign(`Import fehlgeschlagen: ${e.message}`);
  }
}

function flashDesign(msg) {
  const el = document.getElementById('designStatus');
  el.textContent = msg;
  el.className = 'banner show ok';
  clearTimeout(window.__designTimer);
  window.__designTimer = setTimeout(() => { el.className = 'banner ok'; }, 2200);
}

async function pickTheme(id) {
  const t = await call('setTheme', { id });
  await loadDesign();
  flashDesign(`Theme „${t.name}“ live auf alle Widgets angewendet.`);
}

async function pickLayout(id, name) {
  await call('applyLayout', { id });
  flashDesign(`Layout „${name}“ angewendet.`);
}

async function setGrid(grid) {
  await call('setGridSnap', { grid });
  await loadDesign();
  flashDesign(grid === 0 ? 'Grid-Snap deaktiviert.' : `Grid-Snap auf ${grid} px gestellt.`);
}

async function setTaskbar(hidden) {
  await call('setTaskbarHidden', { hidden });
  await loadDesign();
  flashDesign(hidden ? 'Windows-Taskbar ausgeblendet (Alt+Space für App-Launcher).' : 'Windows-Taskbar wieder eingeblendet.');
}

async function setFontFamily(font) {
  await call('setFontFamily', { font });
  await loadDesign();
  flashDesign(font ? `Nerd Font „${font}“ live auf alle Widgets angewendet.` : 'Widget-Standard-Schriften wiederhergestellt.');
}

async function setAutoProfiles(enabled) {
  await call('setAutoWallpaperProfiles', { enabled });
  await loadDesign();
  flashDesign(enabled ? 'Wallpaper-Profile werden beim Wallpaper-Wechsel automatisch geladen.' : 'Automatisches Laden von Wallpaper-Profilen deaktiviert.');
}

async function saveWpProfile() {
  const input = document.getElementById('wpProfileName');
  const label = input ? input.value.trim() : '';
  try {
    const res = await call('saveWallpaperProfile', { label });
    if (input) input.value = '';
    await loadDesign();
    flashDesign(`Profil „${res.label}“ (${res.widget_count} Widgets) lokal mit dem aktuellen Wallpaper verknüpft.`);
  } catch (e) {
    flashDesign(`Fehler: ${e.message || e}`);
  }
}

async function applyWpProfile(id) {
  try {
    const res = await call('applyWallpaperProfile', { id });
    await loadDesign();
    await refreshWidgets();
    flashDesign(`Profil „${res.label}“ angewendet.`);
  } catch (e) {
    flashDesign(`Fehler: ${e.message || e}`);
  }
}

async function deleteWpProfile(id, label) {
  await call('deleteWallpaperProfile', { id });
  await loadDesign();
  flashDesign(`Profil „${label}“ gelöscht.`);
}

async function toggleEditMode() {
  const active = await call('toggleEditMode');
  await loadDesign();
  flashDesign(active ? 'Edit-Modus aktiv — alle Widgets sind verschiebbar (Ctrl+Alt+E zum Beenden).' : 'Edit-Modus beendet.');
}

async function setLockOutsideEdit(locked) {
  await call('setLockOutsideEdit', { locked });
  await loadDesign();
  flashDesign(locked ? 'Widgets sind außerhalb des Edit-Modus gegen versehentliches Verschieben gesperrt.' : 'Widgets können wieder frei verschoben werden.');
}

async function openDesktopEditMode() {
  await call('toggleEditMode', { active: true, hide_launcher: true }).catch(() => {});
}

async function refreshWidgets() {
  const list = await call('listWidgets');
  const el = document.getElementById('widgetList');
  if (!list.length) {
    el.innerHTML = '<div class="hint">Noch keine Widgets im Ordner <code>widgets/</code>.</div>';
    return;
  }
  el.innerHTML = list.map(w => {
    const monIdx = typeof w.active_monitor === 'number' ? w.active_monitor : (w.monitor || 0);
    const scalePct = Math.round((typeof w.scale === 'number' ? w.scale : 1.0) * 100);
    const lockTag = w.locked ? ' · Gesperrt' : '';
    return `
    <div class="widget-item">
      <div class="widget-left">
        <div class="dot ${w.enabled ? 'on' : 'off'}"></div>
        <div>
          <div class="w-name">${escapeHtml(w.name)}</div>
          <div class="w-meta">${escapeHtml(w.id)} · M${monIdx + 1} · ${w.width}×${w.height} · ${scalePct}%${lockTag}</div>
        </div>
      </div>
      <div class="w-actions">
        <button class="btn sm" title="Widget-Ordner öffnen" onclick='openWidgetFolder(${JSON.stringify(w.id)})'>Ordner</button>
        <button class="btn sm" title="Als .kgwidget exportieren" onclick='exportWidgetPkg(${JSON.stringify(w.id)})'>Export</button>
        <button class="btn sm" onclick='toggleWidget(${JSON.stringify(w.id)}, ${!w.enabled})'>${w.enabled ? 'Ausblenden' : 'Aktivieren'}</button>
        <button class="btn sm" onclick='reloadWidget(${JSON.stringify(w.id)})'>Reload</button>
        <button class="btn sm danger" onclick='deleteWidget(${JSON.stringify(w.id)})'>Löschen</button>
      </div>
    </div>
  `;
  }).join('');
}

async function toggleWidget(id, enabled) {
  await call('toggleWidget', { id, enabled });
  refreshWidgets();
}
async function reloadWidget(id) {
  await call('reloadWidget', { id });
}
async function deleteWidget(id) {
  await call('deleteWidget', { id });
  refreshWidgets();
}

let createSize = 'md';
let latestUpdate = null;

function flashWidgetStatus(msg) {
  const el = document.getElementById('widgetStatus');
  el.textContent = msg;
  el.className = 'banner show ok';
  clearTimeout(window.__widgetStatusTimer);
  window.__widgetStatusTimer = setTimeout(() => { el.className = 'banner ok'; }, 3200);
}

function toggleCreateDrawer(force) {
  const el = document.getElementById('createWidgetDrawer');
  const show = typeof force === 'boolean' ? force : !el.classList.contains('show');
  el.classList.toggle('show', show);
  if (show) document.getElementById('cwName').focus();
}

function pickCreateSize(sz) {
  createSize = sz;
  document.querySelectorAll('#cwSizeSeg button').forEach(b => b.classList.toggle('active', b.dataset.size === sz));
}

async function submitCreateWidget() {
  const name = document.getElementById('cwName').value.trim() || 'Mein Widget';
  const template = document.getElementById('cwTemplate').value;
  try {
    const m = await call('createWidget', { name, template, size: createSize, open_folder: true });
    document.getElementById('cwName').value = '';
    toggleCreateDrawer(false);
    await refreshWidgets();
    flashWidgetStatus(`Widget „${m.name}“ (${m.id}) erstellt und live gestartet.`);
  } catch (e) {
    flashWidgetStatus(`Fehler: ${e.message || e}`);
  }
}

async function openWidgetFolder(id) {
  await call('openWidgetFolder', { id }).catch(() => {});
}

async function exportWidgetPkg(id) {
  try {
    const res = await call('exportWidget', { id });
    flashWidgetStatus(`Exportiert: ${res.path}`);
  } catch (e) {
    flashWidgetStatus(`Export fehlgeschlagen: ${e.message || e}`);
  }
}

async function importWidgetPkg() {
  try {
    const res = await call('importWidget');
    if (res && res.cancelled) return;
    await refreshWidgets();
    flashWidgetStatus(`Widget „${res.name}“ (${res.id}) sicher importiert & aktiviert.`);
  } catch (e) {
    flashWidgetStatus(`Import fehlgeschlagen: ${e.message || e}`);
  }
}

function applyUpdateBadgeState(u) {
  const vb = document.getElementById('versionBadge');
  if (vb && u && u.current) vb.textContent = 'v' + u.current;
  const b = document.getElementById('updateBadge');
  if (!b) return;
  if (u && u.available && u.tag) {
    latestUpdate = u;
    b.disabled = false;
    b.style.color = 'var(--green)';
    b.style.borderColor = 'rgba(52,211,153,0.38)';
    b.textContent = u.asset_url ? `⬆ Update ${u.tag} installieren` : `Update ${u.tag}`;
    b.title = u.asset_url ? '1-Klick Auto-Update (lädt, migriert & startet Kagami nahtlos neu)' : 'GitHub Release öffnen';
  } else {
    latestUpdate = null;
    b.disabled = false;
    b.style.color = '';
    b.style.borderColor = '';
    b.textContent = '↻ Update';
    b.title = 'Auf neue Kagami-Version prüfen';
  }
}

window.onUpdateFound = (u) => {
  applyUpdateBadgeState(u);
};

async function openUpdateUrl() {
  const b = document.getElementById('updateBadge');
  if (!latestUpdate) {
    if (b) {
      b.disabled = true;
      b.textContent = 'Prüft…';
    }
    await checkUpdateOnce(true);
    return;
  }
  if (latestUpdate.asset_url) {
    b.disabled = true;
    b.textContent = 'Lädt & migriert…';
    try {
      await call('installUpdate', { asset_url: latestUpdate.asset_url, tag: latestUpdate.tag, sha256: latestUpdate.asset_sha256 || '' });
      b.textContent = 'Startet neu…';
    } catch (e) {
      b.disabled = false;
      b.textContent = `⬆ Update ${latestUpdate.tag} installieren`;
      flashDesign(`Update-Fehler: ${e.message || e}`);
    }
  } else if (latestUpdate.url) {
    call('openUrl', { url: latestUpdate.url }).catch(() => {});
  }
}

async function checkUpdateOnce(manual = false) {
  try {
    const u = await call('checkUpdate');
    applyUpdateBadgeState(u);
    if (manual && u && !u.available) {
      flashDesign(`Kagami v${u.current || ''} ist auf dem neuesten Stand.`);
    }
  } catch (e) {
    const b = document.getElementById('updateBadge');
    if (b) {
      b.disabled = false;
      b.textContent = '↻ Update';
    }
    if (manual) flashDesign('Update-Prüfung fehlgeschlagen (Netzwerk prüfen).');
  }
}

async function exportDiagnostics() {
  try {
    const res = await call('exportDiagnostics');
    flashDesign(`Diagnose-Bundle gespeichert: ${res.path}`);
  } catch (e) {
    flashDesign(`Diagnose-Export fehlgeschlagen: ${e.message || e}`);
  }
}

let catalogWidgets = [];
let catalogLoaded = false;
let catalogCategory = 'all';

function flashCatalog(msg, isErr = false) {
  const el = document.getElementById('catalogStatus');
  if (!el) return;
  el.textContent = msg;
  el.className = 'banner show ' + (isErr ? 'err' : 'ok');
  clearTimeout(window.__catalogStatusTimer);
  window.__catalogStatusTimer = setTimeout(() => { el.className = 'banner ok'; }, 4000);
}

function pickCatalogCat(cat) {
  catalogCategory = cat;
  document.querySelectorAll('#catalogCatSeg button').forEach(b => b.classList.toggle('active', b.dataset.cat === cat));
  renderCatalog();
}

async function loadCatalog(force = false) {
  if (catalogLoaded && !force) {
    renderCatalog();
    return;
  }
  const grid = document.getElementById('catalogGrid');
  if (grid) grid.innerHTML = '<div class="hint" style="grid-column:1/-1;padding:12px 2px;">Lade Widget-Katalog von GitHub…</div>';
  try {
    const reg = await call('fetchWidgetCatalog');
    catalogWidgets = Array.isArray(reg && reg.widgets) ? reg.widgets : [];
    catalogLoaded = true;
    renderCatalog();
  } catch (e) {
    if (grid) grid.innerHTML = '';
    flashCatalog(`Katalog konnte nicht geladen werden: ${e.message || e}`, true);
  }
}

function renderCatalog() {
  const grid = document.getElementById('catalogGrid');
  if (!grid) return;
  const installedCount = catalogWidgets.filter(w => w.installed).length;
  const updateCount = catalogWidgets.filter(w => w.update_available).length;
  const sumEl = document.getElementById('catalogSummary');
  if (sumEl && catalogWidgets.length) {
    sumEl.textContent = `${catalogWidgets.length} Widgets · ${installedCount} installiert` + (updateCount > 0 ? ` · ${updateCount} Update${updateCount === 1 ? '' : 's'} verfügbar` : ' · SHA256-verifiziert');
  }

  const q = (document.getElementById('catalogSearch')?.value || '').trim().toLowerCase();
  const list = catalogWidgets.filter(w => {
    const tags = Array.isArray(w.tags) ? w.tags : [];
    if (catalogCategory === 'starter' && !tags.includes('starter')) return false;
    if (catalogCategory !== 'all' && catalogCategory !== 'starter' && w.category !== catalogCategory) return false;
    if (!q) return true;
    const hay = `${w.name} ${w.id} ${w.description} ${tags.join(' ')}`.toLowerCase();
    return hay.includes(q);
  });

  if (!list.length) {
    grid.innerHTML = '<div class="hint" style="grid-column:1/-1;padding:12px 2px;">Keine passenden Widgets gefunden.</div>';
    return;
  }

  grid.innerHTML = list.map(w => {
    const perms = [];
    if (w.permissions && w.permissions.system_stats) perms.push('Stats');
    if (w.permissions && w.permissions.http) perms.push('HTTP');
    if (w.permissions && w.permissions.storage) perms.push('Storage');
    if (!perms.length) perms.push('Offline');
    perms.push(`v${w.version || '1.0.0'}`);
    const badgesHtml = perms.map(p => `<span class="cat-badge">${escapeHtml(p)}</span>`).join('');
    let actionHtml = '';
    if (w.installed && w.update_available) {
      actionHtml = `
        <div style="display:flex;gap:5px;flex-shrink:0;">
          <button class="btn sm" id="catBtn-${escapeHtml(w.id)}" style="background:var(--green);color:#0a0f12;border-color:transparent;font-weight:700;" onclick='installFromCatalog(${JSON.stringify(w.id)})'>⬆ v${escapeHtml(w.version)}</button>
          <button class="btn sm" title="Widget deinstallieren" style="color:#f87171;border-color:rgba(248,113,113,0.32);" onclick='uninstallFromCatalog(${JSON.stringify(w.id)})'>Entfernen</button>
        </div>`;
    } else if (w.installed) {
      actionHtml = `
        <div style="display:flex;gap:5px;flex-shrink:0;">
          <button class="btn sm" id="catBtn-${escapeHtml(w.id)}" style="color:var(--green);border-color:rgba(52,211,153,0.35);" onclick='installFromCatalog(${JSON.stringify(w.id)})' title="Erneut laden / reparieren">Installiert ✓</button>
          <button class="btn sm" title="Widget deinstallieren" style="color:#f87171;border-color:rgba(248,113,113,0.32);" onclick='uninstallFromCatalog(${JSON.stringify(w.id)})'>Entfernen</button>
        </div>`;
    } else {
      actionHtml = `<button class="btn sm" id="catBtn-${escapeHtml(w.id)}" style="background:var(--accent);color:#fff;border-color:transparent;font-weight:600;flex-shrink:0;" onclick='installFromCatalog(${JSON.stringify(w.id)})'>Installieren</button>`;
    }
    const previewHtml = (w.preview_url && w.preview_url.startsWith('https://raw.githubusercontent.com/Leon-Frenzl/kagami-widgets/'))
      ? `<img class="cat-preview" src="${escapeHtml(w.preview_url)}" alt="${escapeHtml(w.name)}" loading="lazy" />`
      : '';
    return `
      <div class="cat-card">
        ${previewHtml}
        <div class="cat-body">
          <div>
            <div class="cat-top">
              <span class="cat-name">${escapeHtml(w.name)}</span>
              <span class="cat-tag">${escapeHtml(w.category_label || w.category)}</span>
            </div>
            <div class="cat-desc" style="margin-top:5px;">${escapeHtml(w.description)}</div>
          </div>
          <div class="cat-foot">
            <div class="cat-badges">${badgesHtml}</div>
            ${actionHtml}
          </div>
        </div>
      </div>`;
  }).join('');
}

async function installFromCatalog(id) {
  const item = catalogWidgets.find(w => w.id === id);
  if (!item) return;
  const btn = document.getElementById('catBtn-' + id);
  if (btn) {
    btn.disabled = true;
    btn.textContent = 'Prüft SHA256…';
  }
  try {
    const m = await call('installCatalogWidget', {
      id: item.id,
      download_url: item.download_url,
      sha256: item.sha256,
      version: item.version || '1.0.0',
    });
    item.installed = true;
    item.installed_version = item.version || '1.0.0';
    item.update_available = false;
    renderCatalog();
    await refreshWidgets();
    flashCatalog(`Widget „${m.name}“ (${m.id} v${item.installed_version}) SHA256-geprüft installiert & live gestartet.`);
  } catch (e) {
    if (btn) {
      btn.disabled = false;
      btn.textContent = item.installed ? 'Installiert ✓' : 'Installieren';
    }
    flashCatalog(`Installation fehlgeschlagen: ${e.message || e}`, true);
  }
}

async function uninstallFromCatalog(id) {
  const item = catalogWidgets.find(w => w.id === id);
  if (!item) return;
  try {
    await call('uninstallCatalogWidget', { id });
    item.installed = false;
    item.installed_version = null;
    item.update_available = false;
    renderCatalog();
    await refreshWidgets();
    flashCatalog(`Widget „${item.name}“ (${id}) sauber deinstalliert.`);
  } catch (e) {
    flashCatalog(`Deinstallation fehlgeschlagen: ${e.message || e}`, true);
  }
}

function escapeHtml(s) {
  return String(s).replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
}

window.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') call('hideLauncher').catch(() => {});
});

loadDesign().catch(() => {});
refreshWidgets().catch(() => {});
checkUpdateOnce();
</script>
</body>
</html>
"#;
