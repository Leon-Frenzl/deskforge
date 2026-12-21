/// Embedded HTML/CSS/JS for the DeskForge AI Prompt Launcher (`Ctrl+Alt+W` or Tray Icon).
pub const LAUNCHER_HTML: &str = r#"<!doctype html>
<html lang="de">
<head>
<meta charset="utf-8" />
<title>DeskForge</title>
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

  /* Prompt Composer */
  .composer-grid {
    display: grid;
    grid-template-columns: 1fr 136px;
    gap: 14px;
    align-items: stretch;
  }

  .prompt-box {
    display: flex;
    flex-direction: column;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 14px;
    padding: 12px 14px;
    transition: border-color 0.15s, box-shadow 0.15s;
  }
  .prompt-box:focus-within {
    border-color: var(--accent);
    box-shadow: 0 0 0 3px var(--accent-glow);
  }
  .prompt-box textarea {
    flex: 1;
    width: 100%;
    min-height: 118px;
    background: transparent;
    border: none;
    outline: none;
    color: var(--text);
    font-family: inherit;
    font-size: 13.5px;
    line-height: 1.5;
    resize: none;
  }
  .prompt-box textarea::placeholder { color: var(--text-3); }

  .pos-card {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 14px;
    padding: 10px;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
  }
  .pos-label { font-size: 11px; font-weight: 600; color: var(--text-2); text-align: center; margin-bottom: 8px; }
  .pos-grid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 5px;
    aspect-ratio: 16 / 10;
    background: rgba(0, 0, 0, 0.35);
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 6px;
  }
  .pos-cell {
    border: 1px solid rgba(255, 255, 255, 0.08);
    background: rgba(255, 255, 255, 0.03);
    border-radius: 4px;
    cursor: pointer;
    padding: 0;
    transition: all 0.12s;
  }
  .pos-cell:hover { background: rgba(91, 140, 255, 0.25); border-color: rgba(91, 140, 255, 0.5); }
  .pos-cell.active { background: var(--accent); border-color: var(--accent-2); box-shadow: 0 0 10px rgba(91, 140, 255, 0.5); }
  .pos-caption { font-size: 10.5px; color: var(--text-3); text-align: center; margin-top: 7px; }

  .presets { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 12px; }
  .chip {
    background: var(--surface);
    border: 1px solid var(--border);
    color: var(--text-2);
    border-radius: 99px;
    padding: 5px 11px;
    font-size: 11.5px;
    cursor: pointer;
    transition: all 0.15s;
  }
  .chip:hover { color: var(--text); border-color: var(--border-hi); background: var(--surface-2); }

  .action-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-top: 16px;
    padding-top: 14px;
    border-top: 1px solid var(--border);
  }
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
  .btn.primary {
    background: linear-gradient(180deg, #5f91ff, #4577f5);
    border-color: rgba(255, 255, 255, 0.15);
    color: #fff;
    font-weight: 600;
    box-shadow: 0 4px 14px rgba(69, 119, 245, 0.35);
  }
  .btn.primary:hover { filter: brightness(1.08); }
  .btn.primary:disabled { opacity: 0.55; cursor: wait; }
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
  .banner.info { background: rgba(91, 140, 255, 0.12); border: 1px solid rgba(91, 140, 255, 0.32); color: #dbe7ff; }
  .banner.ok   { background: rgba(52, 211, 153, 0.11); border: 1px solid rgba(52, 211, 153, 0.32); color: #d1fae5; }
  .banner.err  { background: rgba(248, 113, 113, 0.12); border: 1px solid rgba(248, 113, 113, 0.32); color: #fee2e2; }
  .banner.warn { background: rgba(251, 191, 36, 0.11); border: 1px solid rgba(251, 191, 36, 0.35); color: #fef3c7; }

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

  /* Settings */
  .provider-presets { display: grid; grid-template-columns: repeat(4, 1fr); gap: 8px; margin-bottom: 16px; }
  .preset-card {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 9px 10px;
    text-align: center;
    cursor: pointer;
    color: var(--text-2);
    font-size: 12px;
    font-weight: 500;
    transition: all 0.15s;
  }
  .preset-card:hover { border-color: var(--accent); color: var(--text); background: var(--surface-2); }
  .preset-card span { display: block; font-size: 10.5px; color: var(--text-3); margin-top: 2px; font-weight: 400; }

  .field { margin-bottom: 12px; }
  .field label { display: block; font-size: 11.5px; color: var(--text-2); margin-bottom: 6px; font-weight: 500; }
  .field input, .field select {
    width: 100%;
    background: var(--surface);
    color: var(--text);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 9px 12px;
    font-family: inherit;
    font-size: 13px;
    outline: none;
  }
  .field input:focus, .field select:focus { border-color: var(--accent); }
  .field-row { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; }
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
        <span class="brand-name">DeskForge</span>
        <span class="kbd">Ctrl+Alt+W</span>
      </div>

      <div class="nav-pills">
        <button class="pill active" data-tab="prompt">Erstellen</button>
        <button class="pill" data-tab="design">Design</button>
        <button class="pill" data-tab="widgets">Widgets</button>
        <button class="pill" data-tab="settings">KI-Setup</button>
      </div>

      <div class="topbar-right">
        <button class="icon-btn" title="Widgets-Ordner öffnen" onclick="call('openWidgetsFolder')">
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/></svg>
        </button>
        <button class="icon-btn" title="Schließen (Esc)" onclick="call('hideLauncher')">
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
        </button>
      </div>
    </div>

    <div class="body">
      <!-- PROMPT VIEW -->
      <div id="view-prompt" class="view active">
        <div class="composer-grid">
          <div class="prompt-box">
            <textarea id="promptInput" placeholder="Beschreibe dein Widget…&#10;z. B. „Minimalistischer Countdown bis zum Wochenende mit feinen SVG-Ringen.“"></textarea>
          </div>
          <div class="pos-card">
            <div class="pos-label">Position</div>
            <div class="pos-grid" id="posGrid">
              <button class="pos-cell" data-pos="oben links" title="Oben links"></button>
              <button class="pos-cell" data-pos="oben mittig" title="Oben mittig"></button>
              <button class="pos-cell active" data-pos="oben rechts" title="Oben rechts"></button>
              <button class="pos-cell" data-pos="mitte links" title="Mitte links"></button>
              <button class="pos-cell" data-pos="zentriert" title="Zentriert"></button>
              <button class="pos-cell" data-pos="mitte rechts" title="Mitte rechts"></button>
              <button class="pos-cell" data-pos="unten links" title="Unten links"></button>
              <button class="pos-cell" data-pos="unten mittig" title="Unten mittig"></button>
              <button class="pos-cell" data-pos="unten rechts" title="Unten rechts"></button>
            </div>
            <div class="pos-caption" id="posCaption">Oben rechts</div>
          </div>
        </div>

        <div class="presets">
          <button class="chip" onclick="usePreset('Minimalistischer Radial-Audio-Visualizer (VisBubble-Stil) mit deskforge.getAudioSpectrum().')">VisBubble Audio-Ring</button>
          <button class="chip" onclick="usePreset('Kompakter Weltuhr-Streifen für Berlin, New York und Tokio im Rainmeter-HUD-Stil.')">Weltuhr-Streifen</button>
          <button class="chip" onclick="usePreset('Schwebender Bitcoin & Euro Kurs-Ticker über deskforge.httpGet() mit feiner Sparkline.')">Live Kurs-Ticker</button>
          <button class="chip" onclick="usePreset('Minimalistischer Tages-Habit-Tracker mit 5 Kreisen, gespeichert in deskforge.storage.')">Habit-Tracker</button>
        </div>

        <div class="action-bar">
          <span class="hint"><b>Alt + Ziehen</b> verschiebt & rastet am Raster ein · <b>Ctrl+Enter</b> generiert</span>
          <button id="generateBtn" class="btn primary" onclick="generateWidget()">
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"/></svg>
            Erstellen & platzieren
          </button>
        </div>

        <div id="promptStatus" class="banner"></div>
        <div id="shellApproval" class="banner warn"></div>
      </div>

      <!-- DESIGN VIEW (Themes + Layouts + Grid) -->
      <div id="view-design" class="view">
        <div class="group-title">Globales Desktop-Theme (live für alle Widgets)</div>
        <div id="themeGrid" class="theme-grid"></div>

        <div class="group-title">1-Klick Layout-Presets</div>
        <div id="layoutGrid" class="layout-grid"></div>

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
          <span class="hint">Ordner <code>widgets/</code> wird automatisch live synchronisiert.</span>
          <button class="btn sm" onclick="refreshWidgets()">Aktualisieren</button>
        </div>
        <div id="widgetList" class="widget-list"></div>

        <!-- Clock Settings Drawer -->
        <div id="clockSettings" class="widget-settings">
          <div class="ws-head">
            <span>Depth Clock – Einstellungen (live)</span>
            <button class="btn sm" onclick="closeClockSettings()">Fertig</button>
          </div>

          <div class="ws-grid">
            <div class="ws-field">
              <div class="ws-label"><span>Depth-Maskierung</span></div>
              <div class="seg" id="wsDepthMode">
                <button data-val="ai" onclick="setClockOpt('depth_mode', 'ai')">KI</button>
                <button data-val="fast" onclick="setClockOpt('depth_mode', 'fast')">Fast</button>
                <button data-val="off" onclick="setClockOpt('depth_mode', 'off')">Aus</button>
              </div>
            </div>

            <div class="ws-field">
              <div class="ws-label"><span>Farbton</span></div>
              <div class="seg" id="wsTone">
                <button data-val="light" onclick="setClockOpt('depth_tone', 'light')">Weiß</button>
                <button data-val="dark" onclick="setClockOpt('depth_tone', 'dark')">Schwarz</button>
                <button data-val="theme" onclick="setClockOpt('depth_tone', 'theme')">Theme</button>
              </div>
            </div>

            <div class="ws-field">
              <div class="ws-label"><span>Tiefe (Masken-Kante)</span><b id="valSens">50</b></div>
              <input id="wsSens" type="range" min="10" max="90" value="50" oninput="onClockRange('depth_sens_v2', this.value, 'valSens', '')" />
            </div>

            <div class="ws-field">
              <div class="ws-label"><span>Größe</span><b id="valScale">100%</b></div>
              <input id="wsScale" type="range" min="50" max="150" value="100" oninput="onClockRange('depth_scale', this.value, 'valScale', '%')" />
            </div>

            <div class="ws-field">
              <div class="ws-label"><span>Deckkraft</span><b id="valOpacity">84%</b></div>
              <input id="wsOpacity" type="range" min="25" max="100" value="84" oninput="onClockRange('depth_opacity', this.value, 'valOpacity', '%')" />
            </div>

            <div class="ws-field">
              <div class="ws-label"><span>Abstand (HH : MM)</span><b id="valSpread">0 px</b></div>
              <input id="wsSpread" type="range" min="0" max="200" value="0" oninput="onClockRange('depth_spread', this.value, 'valSpread', ' px')" />
            </div>
          </div>
        </div>
      </div>

      <!-- SETTINGS VIEW -->
      <div id="view-settings" class="view">
        <div class="provider-presets">
          <button class="preset-card" onclick="applyPreset('ollama')">Ollama<span>Lokal (kein Key)</span></button>
          <button class="preset-card" onclick="applyPreset('openai')">OpenAI<span>gpt-4o-mini</span></button>
          <button class="preset-card" onclick="applyPreset('gemini')">Gemini<span>gemini-2.5-flash</span></button>
          <button class="preset-card" onclick="applyPreset('openrouter')">OpenRouter<span>Multi-Modell</span></button>
        </div>

        <div class="field-row">
          <div class="field">
            <label>Provider</label>
            <select id="cfgProvider" onchange="onProviderChange()">
              <option value="openai_compatible">OpenAI-kompatibel</option>
              <option value="gemini">Google Gemini</option>
            </select>
          </div>
          <div class="field">
            <label>Modell</label>
            <input id="cfgModel" type="text" placeholder="gpt-4o-mini" />
          </div>
        </div>

        <div class="field" id="baseUrlField">
          <label>Base URL</label>
          <input id="cfgBaseUrl" type="text" placeholder="https://api.openai.com/v1" />
        </div>

        <div class="field">
          <label>API-Key (leer lassen für ENV-Variable oder lokales Ollama)</label>
          <input id="cfgApiKey" type="password" placeholder="sk-... / AIza..." />
        </div>

        <div class="action-bar" style="margin-top: 12px;">
          <span id="settingsHint" class="hint"></span>
          <button class="btn primary" onclick="saveSettings()">Einstellungen speichern</button>
        </div>
      </div>
    </div>
  </div>
</div>

<script>
let nextId = 1;
let selectedPos = 'oben rechts';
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
    if (btn.dataset.tab === 'settings') loadSettings();
  });
});

document.querySelectorAll('.pos-cell').forEach(cell => {
  cell.addEventListener('click', () => {
    document.querySelectorAll('.pos-cell').forEach(c => c.classList.remove('active'));
    cell.classList.add('active');
    selectedPos = cell.dataset.pos;
    document.getElementById('posCaption').textContent = cell.title;
  });
});

function usePreset(text) {
  const ta = document.getElementById('promptInput');
  ta.value = text;
  ta.focus();
}

function setStatus(kind, html) {
  const el = document.getElementById('promptStatus');
  el.className = 'banner show ' + kind;
  el.innerHTML = html;
}

async function generateWidget() {
  const raw = document.getElementById('promptInput').value.trim();
  if (!raw) return;
  const fullPrompt = `${raw}\n\nGewünschte Desktop-Position: ${selectedPos}.`;

  const btn = document.getElementById('generateBtn');
  const shellBox = document.getElementById('shellApproval');
  shellBox.className = 'banner warn';
  btn.disabled = true;
  setStatus('info', 'KI generiert dein Widget und platziert es auf dem Desktop …');
  try {
    const res = await call('generateWidget', { prompt: fullPrompt });
    setStatus('ok', `<b>${escapeHtml(res.manifest.name)}</b> erstellt und bei (${res.manifest.x}, ${res.manifest.y}) platziert.`);
    if (res.requested_shell && res.requested_shell.length > 0) {
      const cmds = res.requested_shell.map(escapeHtml).join(', ');
      shellBox.className = 'banner show warn';
      shellBox.innerHTML = `<b>Sicherheits-Hinweis:</b> Das Widget möchte diese Befehle ausführen: <code>${cmds}</code>. Sie sind standardmäßig blockiert. <div style="margin-top:8px;"><button class="btn sm primary" onclick='approveShell(${JSON.stringify(res.manifest.id)}, ${JSON.stringify(res.requested_shell)})'>Befehle freigeben</button></div>`;
    }
    refreshWidgets();
  } catch (err) {
    setStatus('err', escapeHtml(err.message || String(err)));
  } finally {
    btn.disabled = false;
  }
}

async function approveShell(widgetId, commands) {
  try {
    await call('approveShell', { id: widgetId, commands });
    const shellBox = document.getElementById('shellApproval');
    shellBox.className = 'banner show ok';
    shellBox.innerHTML = 'Shell-Befehle freigegeben und Widget neu geladen.';
  } catch (err) {
    setStatus('err', escapeHtml(err.message || String(err)));
  }
}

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

  document.querySelectorAll('#gridSeg button').forEach(b => {
    b.classList.toggle('active', Number(b.dataset.grid) === Number(state.grid_snap));
  });

  document.querySelectorAll('#taskbarSeg button').forEach(b => {
    b.classList.toggle('active', (b.dataset.hidden === 'true') === !!state.hide_taskbar);
  });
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

async function refreshWidgets() {
  const [list, monitors] = await Promise.all([call('listWidgets'), call('listMonitors')]);
  const el = document.getElementById('widgetList');
  if (!list.length) {
    el.innerHTML = '<div class="hint">Noch keine Widgets im Ordner <code>widgets/</code>.</div>';
    return;
  }
  const hasMulti = monitors && monitors.length > 1;
  el.innerHTML = list.map(w => {
    const monIdx = typeof w.active_monitor === 'number' ? w.active_monitor : (w.monitor || 0);
    const monBtns = hasMulti
      ? `<div class="seg" style="margin-right:4px;">${monitors.map(m =>
          `<button class="${m.index === monIdx ? 'active' : ''}" title="${escapeHtml(m.name)} (${m.width}×${m.height})" onclick='moveToMonitor(${JSON.stringify(w.id)}, ${m.index})'>M${m.index + 1}</button>`
        ).join('')}</div>`
      : '';
    return `
    <div class="widget-item">
      <div class="widget-left">
        <div class="dot ${w.enabled ? 'on' : 'off'}"></div>
        <div>
          <div class="w-name">${escapeHtml(w.name)}</div>
          <div class="w-meta">${escapeHtml(w.id)} · M${monIdx + 1} · ${w.width}×${w.height} @ ${w.x}, ${w.y}</div>
        </div>
      </div>
      <div class="w-actions">
        ${monBtns}
        ${w.id === 'clock-glass' ? `<button class="btn sm" onclick="openClockSettings()">Anpassen</button>` : ''}
        <button class="btn sm" onclick='toggleWidget(${JSON.stringify(w.id)}, ${!w.enabled})'>${w.enabled ? 'Ausblenden' : 'Aktivieren'}</button>
        <button class="btn sm" onclick='reloadWidget(${JSON.stringify(w.id)})'>Reload</button>
        <button class="btn sm danger" onclick='deleteWidget(${JSON.stringify(w.id)})'>Löschen</button>
      </div>
    </div>
  `;
  }).join('');
}

async function moveToMonitor(id, monitor) {
  await call('moveWidgetToMonitor', { id, monitor });
  refreshWidgets();
}

let wsTimer = null;
async function openClockSettings() {
  const s = await call('getWidgetSettings', { id: 'clock-glass' });
  const mode = s.depth_mode || 'ai';
  const tone = s.depth_tone || 'light';
  const sens = typeof s.depth_sens_v2 === 'number' ? s.depth_sens_v2 : 50;
  const scale = typeof s.depth_scale === 'number' ? s.depth_scale : 100;
  const opacity = typeof s.depth_opacity === 'number' ? s.depth_opacity : 84;
  const spread = typeof s.depth_spread === 'number' ? s.depth_spread : 0;

  document.querySelectorAll('#wsDepthMode button').forEach(b => b.classList.toggle('active', b.dataset.val === mode));
  document.querySelectorAll('#wsTone button').forEach(b => b.classList.toggle('active', b.dataset.val === tone));
  document.getElementById('wsSens').value = String(sens);
  document.getElementById('valSens').textContent = String(sens);
  document.getElementById('wsScale').value = String(scale);
  document.getElementById('valScale').textContent = `${scale}%`;
  document.getElementById('wsOpacity').value = String(opacity);
  document.getElementById('valOpacity').textContent = `${opacity}%`;
  document.getElementById('wsSpread').value = String(spread);
  document.getElementById('valSpread').textContent = `${spread} px`;

  document.getElementById('clockSettings').classList.add('show');
}
function closeClockSettings() {
  document.getElementById('clockSettings').classList.remove('show');
}
async function setClockOpt(key, val) {
  await call('updateWidgetSettings', { id: 'clock-glass', settings: { [key]: val } });
  if (key === 'depth_mode') {
    document.querySelectorAll('#wsDepthMode button').forEach(b => b.classList.toggle('active', b.dataset.val === val));
  } else if (key === 'depth_tone') {
    document.querySelectorAll('#wsTone button').forEach(b => b.classList.toggle('active', b.dataset.val === val));
  }
}
function onClockRange(key, rawVal, lblId, suffix) {
  const num = Number(rawVal);
  document.getElementById(lblId).textContent = `${num}${suffix}`;
  clearTimeout(wsTimer);
  wsTimer = setTimeout(() => {
    call('updateWidgetSettings', { id: 'clock-glass', settings: { [key]: num } }).catch(() => {});
  }, 60);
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

function applyPreset(kind) {
  if (kind === 'ollama') {
    document.getElementById('cfgProvider').value = 'openai_compatible';
    document.getElementById('cfgBaseUrl').value = 'http://localhost:11434/v1';
    document.getElementById('cfgModel').value = 'qwen2.5-coder:7b';
  } else if (kind === 'openai') {
    document.getElementById('cfgProvider').value = 'openai_compatible';
    document.getElementById('cfgBaseUrl').value = 'https://api.openai.com/v1';
    document.getElementById('cfgModel').value = 'gpt-4o-mini';
  } else if (kind === 'gemini') {
    document.getElementById('cfgProvider').value = 'gemini';
    document.getElementById('cfgModel').value = 'gemini-2.5-flash';
  } else if (kind === 'openrouter') {
    document.getElementById('cfgProvider').value = 'openai_compatible';
    document.getElementById('cfgBaseUrl').value = 'https://openrouter.ai/api/v1';
    document.getElementById('cfgModel').value = 'anthropic/claude-3.5-sonnet';
  }
  onProviderChange();
}

function onProviderChange() {
  const p = document.getElementById('cfgProvider').value;
  document.getElementById('baseUrlField').style.display = p === 'gemini' ? 'none' : 'block';
}

async function loadSettings() {
  const cfg = await call('getConfig');
  document.getElementById('cfgProvider').value = cfg.provider || 'openai_compatible';
  document.getElementById('cfgBaseUrl').value = cfg.base_url || 'https://api.openai.com/v1';
  document.getElementById('cfgModel').value = cfg.model || 'gpt-4o-mini';
  document.getElementById('cfgApiKey').value = '';
  document.getElementById('cfgApiKey').placeholder = cfg.has_api_key
    ? 'API-Key aktiv (leer lassen zum Beibehalten)'
    : 'sk-... / AIza... (leer für ENV oder Ollama)';
  onProviderChange();
}

async function saveSettings() {
  const provider = document.getElementById('cfgProvider').value;
  const base_url = document.getElementById('cfgBaseUrl').value.trim();
  const model = document.getElementById('cfgModel').value.trim();
  const api_key = document.getElementById('cfgApiKey').value.trim();
  await call('saveConfig', { provider, base_url, model, api_key });
  const h = document.getElementById('settingsHint');
  h.textContent = 'Gespeichert!';
  setTimeout(() => { h.textContent = ''; }, 2000);
}

function escapeHtml(s) {
  return String(s).replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
}

window.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') call('hideLauncher').catch(() => {});
  if (e.ctrlKey && e.key === 'Enter' && document.getElementById('view-prompt').classList.contains('active')) {
    generateWidget();
  }
});

loadDesign().catch(() => {});
loadSettings().catch(() => {});
refreshWidgets().catch(() => {});
</script>
</body>
</html>
"#;
