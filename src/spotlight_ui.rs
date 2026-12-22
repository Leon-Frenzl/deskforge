pub const SPOTLIGHT_HTML: &str = r#"<!doctype html>
<html lang="de">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>DeskForge Spotlight</title>
<link rel="preconnect" href="https://fonts.googleapis.com">
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link href="https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600&family=Space+Mono:wght@400;700&display=swap" rel="stylesheet">
<style>
  :root {
    --df-fg: #f4f6fa;
    --df-fg-muted: rgba(244, 246, 250, 0.54);
    --df-accent: #7dd3fc;
    --df-accent-2: #a5b4fc;
    --df-accent-glow: rgba(125, 211, 252, 0.28);
    --df-line: rgba(255, 255, 255, 0.10);
    --df-shadow: rgba(0, 0, 0, 0.55);
    --danger: #f87171;
    --danger-glow: rgba(248, 113, 113, 0.26);
  }

  * { box-sizing: border-box; }
  html, body {
    margin: 0; padding: 0;
    width: 100%; height: 100%;
    background: transparent;
    color: var(--df-fg);
    font-family: "Inter", "Segoe UI Variable Display", system-ui, -apple-system, sans-serif;
    overflow: hidden;
    user-select: none;
    -webkit-font-smoothing: antialiased;
  }

  /* Matches Windows 11 DWMWCP_ROUND (8px) seamlessly with zero corner gap */
  .hud {
    width: 100%; height: 100%;
    display: flex;
    flex-direction: column;
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.045) 0%, rgba(255, 255, 255, 0.012) 100%);
    border: 1px solid var(--df-line);
    border-radius: 8px;
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.12);
    overflow: hidden;
    animation: hudIn 130ms cubic-bezier(0.22, 1, 0.36, 1);
  }
  @keyframes hudIn {
    from { opacity: 0; transform: translateY(-5px) scale(0.99); }
    to   { opacity: 1; transform: translateY(0) scale(1); }
  }

  /* Precision Search Header */
  .search-wrap {
    position: relative;
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 15px 18px 14px 18px;
    border-bottom: 1px solid var(--df-line);
  }
  .search-wrap::after {
    content: "";
    position: absolute;
    left: 18px; right: 18px; bottom: -1px;
    height: 1px;
    background: linear-gradient(90deg, transparent, var(--df-accent), transparent);
    opacity: 0.45;
    pointer-events: none;
  }

  .prompt-glyph {
    width: 17px; height: 17px;
    color: var(--df-accent);
    flex-shrink: 0;
    filter: drop-shadow(0 0 8px var(--df-accent-glow));
  }

  #query {
    flex: 1;
    background: transparent;
    border: none;
    outline: none;
    color: var(--df-fg);
    font-size: 17px;
    font-weight: 400;
    letter-spacing: -0.02em;
    font-family: inherit;
    text-shadow: 0 1px 10px var(--df-shadow);
  }
  #query::placeholder {
    color: var(--df-fg-muted);
    font-weight: 400;
  }

  .filter-pills {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  .fpill {
    background: transparent;
    border: 1px solid transparent;
    color: var(--df-fg-muted);
    font-family: "Space Mono", Consolas, monospace;
    font-size: 9.5px;
    font-weight: 700;
    letter-spacing: 1.2px;
    text-transform: uppercase;
    padding: 4px 8px;
    border-radius: 5px;
    cursor: pointer;
    transition: all 0.14s ease;
  }
  .fpill:hover {
    color: var(--df-fg);
    background: rgba(255, 255, 255, 0.06);
  }
  .fpill.active {
    color: var(--df-accent);
    background: rgba(255, 255, 255, 0.08);
    border-color: var(--df-line);
  }

  /* Results Stream with soft bottom fade */
  .results {
    flex: 1;
    overflow-y: auto;
    padding: 8px 10px 26px 10px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    -webkit-mask-image: linear-gradient(to bottom, #000 0%, #000 88%, transparent 100%);
    mask-image: linear-gradient(to bottom, #000 0%, #000 88%, transparent 100%);
  }
  .results::-webkit-scrollbar { width: 4px; }
  .results::-webkit-scrollbar-thumb {
    background: rgba(255, 255, 255, 0.14);
    border-radius: 99px;
  }

  .sec-label {
    font-family: "Space Mono", Consolas, monospace;
    font-size: 9px;
    font-weight: 700;
    letter-spacing: 1.6px;
    text-transform: uppercase;
    color: var(--df-fg-muted);
    padding: 8px 14px 4px 14px;
    opacity: 0.72;
  }
  .sec-label:first-child { padding-top: 2px; }

  .row {
    position: relative;
    display: flex;
    align-items: center;
    gap: 13px;
    padding: 8px 14px;
    border-radius: 8px;
    cursor: pointer;
    border: 1px solid transparent;
    transition: background 0.09s ease, border-color 0.09s ease;
  }
  .row:hover {
    background: rgba(255, 255, 255, 0.05);
  }
  .row.selected {
    background: rgba(255, 255, 255, 0.085);
    border-color: var(--df-line);
  }
  .row.selected::before {
    content: "";
    position: absolute;
    left: 0; top: 7px; bottom: 7px;
    width: 2.5px;
    border-radius: 0 3px 3px 0;
    background: var(--df-accent);
    box-shadow: 0 0 10px var(--df-accent-glow);
  }
  .row.confirming {
    background: rgba(248, 113, 113, 0.15);
    border-color: rgba(248, 113, 113, 0.45);
  }
  .row.confirming::before {
    background: var(--danger);
    box-shadow: 0 0 12px var(--danger-glow);
  }
  .row.kind-calc .title {
    font-family: "Space Mono", Consolas, monospace;
    font-size: 16px;
    color: var(--df-accent);
  }

  .ico {
    width: 30px; height: 30px;
    border-radius: 7px;
    display: grid;
    place-items: center;
    flex-shrink: 0;
    background: rgba(255, 255, 255, 0.045);
    border: 1px solid rgba(255, 255, 255, 0.08);
    color: var(--df-fg);
    font-family: "Space Mono", Consolas, monospace;
    font-size: 10.5px;
    font-weight: 700;
    overflow: hidden;
  }
  .ico.has-img {
    background: transparent;
    border-color: transparent;
  }
  .ico img {
    width: 24px; height: 24px;
    object-fit: contain;
    filter: drop-shadow(0 2px 5px rgba(0, 0, 0, 0.45));
  }
  .row.selected .ico:not(.has-img) {
    border-color: rgba(255, 255, 255, 0.20);
    color: var(--df-accent);
  }
  .row.kind-power .ico {
    color: var(--danger);
    border-color: rgba(248, 113, 113, 0.22);
    background: rgba(248, 113, 113, 0.08);
  }
  .row.kind-system .ico, .row.kind-calc .ico, .row.kind-web .ico {
    color: var(--df-accent);
    border-color: rgba(255, 255, 255, 0.14);
  }
  .ico svg { width: 15px; height: 15px; }

  .meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .title {
    font-size: 13.5px;
    font-weight: 500;
    color: var(--df-fg);
    letter-spacing: -0.01em;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    text-shadow: 0 1px 8px var(--df-shadow);
  }
  .title mark {
    background: transparent;
    color: var(--df-accent);
    font-weight: 600;
  }
  .sub {
    font-family: "Space Mono", Consolas, monospace;
    font-size: 9.5px;
    letter-spacing: 0.35px;
    color: var(--df-fg-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .row.confirming .sub {
    color: #fca5a5;
    font-weight: 700;
  }

  .row.variant-child {
    padding-left: 34px;
    opacity: 0.92;
  }
  .row.variant-child::after {
    content: "";
    position: absolute;
    left: 20px;
    top: 4px;
    bottom: 4px;
    width: 1.5px;
    border-radius: 2px;
    background: var(--df-line);
  }
  .grp-pill {
    font-family: "Space Mono", Consolas, monospace;
    font-size: 9px;
    font-weight: 700;
    letter-spacing: 0.5px;
    color: var(--df-accent);
    background: rgba(255, 255, 255, 0.055);
    border: 1px solid var(--df-line);
    border-radius: 99px;
    padding: 2.5px 7px;
    cursor: pointer;
    flex-shrink: 0;
    transition: background 0.12s ease, border-color 0.12s ease, color 0.12s ease;
  }
  .grp-pill:hover, .grp-pill.open {
    background: rgba(255, 255, 255, 0.13);
    border-color: var(--df-accent);
  }
  .adm-btn {
    display: none;
    align-items: center;
    gap: 4px;
    font-family: "Space Mono", Consolas, monospace;
    font-size: 8.5px;
    font-weight: 700;
    letter-spacing: 0.7px;
    text-transform: uppercase;
    color: var(--df-fg-muted);
    background: rgba(255, 255, 255, 0.045);
    border: 1px solid var(--df-line);
    border-radius: 5px;
    padding: 3px 6px;
    cursor: pointer;
    flex-shrink: 0;
    transition: background 0.12s ease, border-color 0.12s ease, color 0.12s ease;
  }
  .row.selected .adm-btn, .row:hover .adm-btn {
    display: inline-flex;
  }
  .adm-btn:hover {
    color: var(--df-accent);
    border-color: var(--df-accent);
    background: rgba(255, 255, 255, 0.12);
  }
  .adm-btn svg { width: 10px; height: 10px; flex-shrink: 0; }
  .tag {
    font-family: "Space Mono", Consolas, monospace;
    font-size: 9px;
    letter-spacing: 1px;
    text-transform: uppercase;
    color: var(--df-fg-muted);
    padding: 3px 6px;
    border-radius: 5px;
    border: 1px solid transparent;
    flex-shrink: 0;
    opacity: 0.75;
  }
  .row.selected .tag {
    opacity: 1;
    color: var(--df-fg);
    border-color: var(--df-line);
    background: rgba(255, 255, 255, 0.06);
  }
  .row.confirming .tag {
    opacity: 1;
    color: #fecaca;
    border-color: rgba(248, 113, 113, 0.5);
    background: rgba(248, 113, 113, 0.2);
  }

  .empty {
    flex: 1;
    display: grid;
    place-items: center;
    font-family: "Space Mono", Consolas, monospace;
    font-size: 10.5px;
    letter-spacing: 1.2px;
    text-transform: uppercase;
    color: var(--df-fg-muted);
  }

  /* Calm, frameless ghost footer */
  .footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 8px 14px;
    border-top: 1px solid var(--df-line);
    background: rgba(0, 0, 0, 0.14);
  }

  .dock-actions {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .act {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    background: transparent;
    border: 1px solid transparent;
    color: var(--df-fg-muted);
    border-radius: 6px;
    padding: 5px 8px;
    font-family: "Space Mono", Consolas, monospace;
    font-size: 9.5px;
    font-weight: 700;
    letter-spacing: 0.6px;
    text-transform: uppercase;
    cursor: pointer;
    transition: all 0.12s ease;
  }
  .act svg { width: 13px; height: 13px; flex-shrink: 0; opacity: 0.85; }
  .act:hover {
    color: var(--df-fg);
    background: rgba(255, 255, 255, 0.08);
    border-color: var(--df-line);
  }
  .act:hover svg { opacity: 1; }
  .act.danger:hover, .act.confirming {
    color: #fecaca;
    background: rgba(248, 113, 113, 0.20);
    border-color: rgba(248, 113, 113, 0.45);
  }
  .act.on {
    color: var(--df-accent);
  }
  .dot {
    width: 6px; height: 6px;
    border-radius: 50%;
    background: var(--df-fg-muted);
    opacity: 0.65;
  }
  .act.on .dot {
    opacity: 1;
    background: var(--df-accent);
    box-shadow: 0 0 8px var(--df-accent-glow);
  }

  .divider {
    width: 1px; height: 14px;
    background: var(--df-line);
    margin: 0 4px;
  }

  .kbd-hint {
    font-family: "Space Mono", Consolas, monospace;
    font-size: 9px;
    letter-spacing: 0.8px;
    color: var(--df-fg-muted);
    opacity: 0.72;
    white-space: nowrap;
  }

  /* Frosted Porcelain Light Mode (auto-applied on bright/white wallpapers) */
  body.light-theme .hud {
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.76) 0%, rgba(248, 249, 252, 0.66) 100%);
    border-color: rgba(20, 22, 26, 0.12);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.90);
  }
  body.light-theme #query,
  body.light-theme .title {
    text-shadow: none;
  }
  body.light-theme .prompt-glyph {
    filter: none;
  }
  body.light-theme .fpill:hover,
  body.light-theme .row:hover,
  body.light-theme .act:hover {
    background: rgba(20, 22, 26, 0.055);
  }
  body.light-theme .fpill.active,
  body.light-theme .row.selected {
    background: rgba(20, 22, 26, 0.085);
    border-color: rgba(20, 22, 26, 0.12);
  }
  body.light-theme .row.selected .tag {
    background: rgba(20, 22, 26, 0.06);
    border-color: rgba(20, 22, 26, 0.14);
  }
  body.light-theme .ico {
    background: rgba(20, 22, 26, 0.045);
    border-color: rgba(20, 22, 26, 0.10);
  }
  body.light-theme .ico.has-img {
    background: transparent;
    border-color: transparent;
  }
  body.light-theme .ico img {
    filter: drop-shadow(0 1px 3px rgba(0, 0, 0, 0.16));
  }
  body.light-theme .results::-webkit-scrollbar-thumb {
    background: rgba(20, 22, 26, 0.18);
  }
  body.light-theme .footer {
    background: rgba(20, 22, 26, 0.035);
    border-top-color: rgba(20, 22, 26, 0.10);
  }
  body.light-theme .row.confirming,
  body.light-theme .act.danger:hover,
  body.light-theme .act.confirming {
    color: #b91c1c;
    background: rgba(220, 38, 38, 0.12);
    border-color: rgba(220, 38, 38, 0.35);
  }
  body.light-theme .row.confirming .sub,
  body.light-theme .row.confirming .tag {
    color: #b91c1c;
  }
</style>
</head>
<body>
<div class="hud">
  <div class="search-wrap">
    <svg class="prompt-glyph" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
      <circle cx="11" cy="11" r="7.5"/><line x1="20.5" y1="20.5" x2="16.4" y2="16.4"/>
    </svg>
    <input id="query" type="text" placeholder="App, Fenster (w), Audio (aud), Clip (cb), Wallpaper (wp)…" autocomplete="off" spellcheck="false" />
    <div class="filter-pills">
      <button class="fpill active" data-filter="all" onclick="setFilter('all')">All</button>
      <button class="fpill" data-filter="window" onclick="setFilter('window')">Win</button>
      <button class="fpill" data-filter="audio" onclick="setFilter('audio')">Audio</button>
      <button class="fpill" data-filter="clip" onclick="setFilter('clip')">Clip</button>
      <button class="fpill" data-filter="power" onclick="setFilter('power')">Sys</button>
    </div>
  </div>

  <div id="results" class="results"></div>

  <div class="footer">
    <div class="dock-actions">
      <button class="act" id="btnLock" onclick="quickAction('sys:lock', false, this)" title="Bildschirm sperren">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="11" width="18" height="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/></svg>
        <span>Lock</span>
      </button>
      <button class="act" id="btnSleep" onclick="quickAction('sys:sleep', true, this)" title="Energie sparen">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/></svg>
        <span>Sleep</span>
      </button>
      <button class="act danger" id="btnReboot" onclick="quickAction('sys:reboot', true, this)" title="Windows neu starten">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="23 4 23 10 17 10"/><path d="M20.49 15a9 9 0 1 1-2.12-9.36L23 10"/></svg>
        <span>Reboot</span>
      </button>
      <button class="act danger" id="btnShutdown" onclick="quickAction('sys:shutdown', true, this)" title="PC herunterfahren">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M18.36 6.64a9 9 0 1 1-12.73 0"/><line x1="12" y1="2" x2="12" y2="12"/></svg>
        <span>Off</span>
      </button>
      <div class="divider"></div>
      <button class="act" id="btnTaskbar" onclick="quickAction('sys:taskbar', false, this)" title="Windows-Taskbar umschalten">
        <span class="dot"></span>
        <span id="lblTaskbar">Bar</span>
      </button>
    </div>
    <div class="kbd-hint" id="kbdHint">↑↓ · ↵ · CTRL+↵ ADMIN · ESC</div>
  </div>
</div>

<script>
let nextId = 1;
const pending = new Map();
let allItems = [];
let openWindows = [];
let audioDevices = [];
let clipItems = [];
let wpProfiles = [];
let renderList = []; // flat selectable items
let renderRows = []; // mix of { type: 'section', label } and { type: 'item', item, idx }
let selectedIdx = 0;
let activeFilter = 'all';
let confirmId = null;
let taskbarHidden = false;

window.__spotlightResolve = (id, ok, payload) => {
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

function escapeHtml(s) {
  return String(s).replace(/[&<>"']/g, c => ({ '&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;' }[c]));
}

// Safe recursive-descent math evaluator (no eval / Function)
function tryEvalMath(raw) {
  const s = raw.trim().replace(/,/g, '.');
  if (!/^[0-9+\-*/%^().\s]+$/.test(s)) return null;
  if (!/[+\-*/%^]/.test(s)) return null;
  let pos = 0;
  function skipWs() { while (pos < s.length && s[pos] === ' ') pos++; }
  function parseExpr() {
    let left = parseTerm();
    while (true) {
      skipWs();
      if (s[pos] === '+') { pos++; left += parseTerm(); }
      else if (s[pos] === '-') { pos++; left -= parseTerm(); }
      else break;
    }
    return left;
  }
  function parseTerm() {
    let left = parsePower();
    while (true) {
      skipWs();
      if (s[pos] === '*') { pos++; left *= parsePower(); }
      else if (s[pos] === '/') { pos++; const r = parsePower(); if (r === 0) throw new Error('div0'); left /= r; }
      else if (s[pos] === '%') { pos++; left %= parsePower(); }
      else break;
    }
    return left;
  }
  function parsePower() {
    let base = parseUnary();
    skipWs();
    if (s[pos] === '^') { pos++; return Math.pow(base, parsePower()); }
    return base;
  }
  function parseUnary() {
    skipWs();
    if (s[pos] === '-') { pos++; return -parseUnary(); }
    if (s[pos] === '+') { pos++; return parseUnary(); }
    return parsePrimary();
  }
  function parsePrimary() {
    skipWs();
    if (s[pos] === '(') {
      pos++;
      const v = parseExpr();
      skipWs();
      if (s[pos] !== ')') throw new Error('paren');
      pos++;
      return v;
    }
    const start = pos;
    let seenDot = false;
    while (pos < s.length && ((s[pos] >= '0' && s[pos] <= '9') || (s[pos] === '.' && !seenDot))) {
      if (s[pos] === '.') seenDot = true;
      pos++;
    }
    if (pos === start) throw new Error('num');
    return parseFloat(s.slice(start, pos));
  }
  try {
    const val = parseExpr();
    skipWs();
    if (pos !== s.length || !Number.isFinite(val)) return null;
    const rounded = Math.abs(val - Math.round(val)) < 1e-9 ? String(Math.round(val)) : Number(val.toFixed(6)).toString();
    return rounded;
  } catch {
    return null;
  }
}

function buildSmartItems(raw) {
  const q = raw.trim();
  if (!q) return [];
  const out = [];

  const calc = tryEvalMath(q);
  if (calc !== null) {
    out.push({
      id: '__calc__',
      name: '= ' + calc,
      subtitle: q + ' · Enter kopiert Ergebnis',
      kind: 'calc',
      confirm: false,
      calcValue: calc,
    });
  }

  if (/^g\s+\S/i.test(q)) {
    const term = q.replace(/^g\s+/i, '').trim();
    out.push({
      id: '__web__',
      name: 'Websuche: ' + term,
      subtitle: 'Im Standardbrowser suchen',
      kind: 'web',
      confirm: false,
      externalTarget: 'https://www.google.com/search?q=' + encodeURIComponent(term),
    });
  } else if (/^(https?:\/\/\S+|localhost:\d+\S*|[a-z0-9-]+(\.[a-z0-9-]+)+\/?\S*)$/i.test(q) && !q.includes(' ')) {
    const url = /^https?:\/\//i.test(q) ? q : 'https://' + q;
    out.push({
      id: '__url__',
      name: 'Öffnen: ' + q,
      subtitle: url,
      kind: 'web',
      confirm: false,
      externalTarget: url,
    });
  } else if (/^[a-zA-Z]:\\/.test(q)) {
    out.push({
      id: '__path__',
      name: 'Ordner öffnen: ' + q,
      subtitle: 'Im Datei-Explorer öffnen',
      kind: 'system',
      confirm: false,
      externalTarget: q,
    });
  }

  return out;
}

function highlightName(name, q) {
  if (!q) return escapeHtml(name);
  const lower = name.toLowerCase();
  const idx = lower.indexOf(q);
  if (idx >= 0) {
    return escapeHtml(name.slice(0, idx))
      + '<mark>' + escapeHtml(name.slice(idx, idx + q.length)) + '</mark>'
      + escapeHtml(name.slice(idx + q.length));
  }
  // Subsequence highlight
  let qi = 0;
  let res = '';
  for (let i = 0; i < name.length; i++) {
    if (qi < q.length && lower[i] === q[qi]) {
      res += '<mark>' + escapeHtml(name[i]) + '</mark>';
      qi++;
    } else {
      res += escapeHtml(name[i]);
    }
  }
  return res;
}

function iconMarkup(item) {
  if (item.icon_data_url) {
    return `<img src="${item.icon_data_url}" alt="" />`;
  }
  if (item.kind === 'calc') {
    return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="2" width="16" height="20" rx="2"/><line x1="8" y1="6" x2="16" y2="6"/><line x1="8" y1="12" x2="8.01" y2="12"/><line x1="12" y1="12" x2="12.01" y2="12"/><line x1="16" y1="12" x2="16.01" y2="12"/><line x1="8" y1="16" x2="8.01" y2="16"/><line x1="12" y1="16" x2="12.01" y2="16"/><line x1="16" y1="16" x2="16.01" y2="16"/></svg>';
  }
  if (item.kind === 'web') {
    return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><line x1="2" y1="12" x2="22" y2="12"/><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/></svg>';
  }
  if (item.kind === 'window') {
    return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="2"/><line x1="3" y1="9" x2="21" y2="9"/></svg>';
  }
  if (item.kind === 'audio') {
    return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/><path d="M19.07 4.93a10 10 0 0 1 0 14.14"/></svg>';
  }
  if (item.kind === 'clip') {
    return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/><rect x="8" y="2" width="8" height="4" rx="1"/></svg>';
  }
  if (item.kind === 'wallpaper') {
    return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="18" height="18" rx="2"/><circle cx="8.5" cy="8.5" r="1.5"/><polyline points="21 15 16 10 5 21"/></svg>';
  }
  switch (item.id) {
    case 'sys:shutdown':
      return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M18.36 6.64a9 9 0 1 1-12.73 0"/><line x1="12" y1="2" x2="12" y2="12"/></svg>';
    case 'sys:reboot':
      return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="23 4 23 10 17 10"/><path d="M20.49 15a9 9 0 1 1-2.12-9.36L23 10"/></svg>';
    case 'sys:sleep':
      return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/></svg>';
    case 'sys:lock':
      return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="11" width="18" height="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/></svg>';
    case 'sys:logout':
      return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/><polyline points="16 17 21 12 16 7"/><line x1="21" y1="12" x2="9" y2="12"/></svg>';
    case 'sys:terminal':
    case 'sys:quake':
      return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/></svg>';
    case 'sys:explorer':
      return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/></svg>';
    case 'sys:settings':
    case 'sys:deskforge':
      return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/></svg>';
    case 'sys:taskmgr':
      return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="22 12 18 12 15 21 9 3 6 12 2 12"/></svg>';
    case 'sys:peek':
      return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/></svg>';
    case 'sys:taskbar':
      return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="3" width="20" height="18" rx="2"/><line x1="2" y1="16" x2="22" y2="16"/></svg>';
    default: {
      const parts = item.name.trim().split(/\s+/);
      const mono = parts.length >= 2
        ? (parts[0][0] + parts[1][0]).toUpperCase()
        : item.name.slice(0, 2).toUpperCase();
      return escapeHtml(mono);
    }
  }
}

function scoreEntry(item, q) {
  const name = item.name.toLowerCase();
  const kw = (item.keywords || '').toLowerCase();
  const lowPenalty = item.low_priority ? 1200 : 0;
  if (name === q) return 10000 - lowPenalty;
  if (name.startsWith(q)) return 6000 + (item.uses || 0) * 10 - name.length - lowPenalty;
  const words = name.split(/[\s\-_]+/);
  if (words.some(w => w.startsWith(q))) return 4000 + (item.uses || 0) * 10 - name.length - lowPenalty;
  const idx = name.indexOf(q);
  if (idx >= 0) return 2500 + (item.uses || 0) * 5 - idx * 5 - lowPenalty;
  if (kw.includes(q)) return 1500 + (item.uses || 0) * 5 - lowPenalty;
  let qi = 0;
  for (let i = 0; i < name.length && qi < q.length; i++) {
    if (name[i] === q[qi]) qi++;
  }
  if (qi === q.length) return 600 + (item.uses || 0) * 2 - name.length - Math.min(lowPenalty, 500);
  return 0;
}

function setFilter(f) {
  activeFilter = f;
  confirmId = null;
  document.querySelectorAll('.fpill').forEach(b => b.classList.toggle('active', b.dataset.filter === f));
  updateResults();
  document.getElementById('query').focus();
}

let expandedGroups = new Set();

function collapseAppFamilies(items, qLower) {
  const buckets = new Map();
  for (const it of items) {
    if (it.kind === 'app' && it.group) {
      let arr = buckets.get(it.group);
      if (!arr) { arr = []; buckets.set(it.group, arr); }
      arr.push(it);
    }
  }

  const qTokens = qLower ? qLower.split(/\s+/).filter(Boolean) : [];
  const emittedGroups = new Set();
  const out = [];

  for (const it of items) {
    if (!(it.kind === 'app' && it.group)) {
      out.push(it);
      continue;
    }
    const g = it.group;
    if (emittedGroups.has(g)) continue;
    emittedGroups.add(g);

    const members = buckets.get(g) || [it];
    if (members.length <= 1) {
      out.push(it);
      continue;
    }

    // Rank members: prefer specific multi-token query hit (e.g. "ise" or "x86"), else highest uses + lowest variant_rank
    const sorted = [...members].sort((a, b) => {
      if (qTokens.length > 0) {
        const aName = a.name.toLowerCase();
        const bName = b.name.toLowerCase();
        const aAll = qTokens.every(t => aName.includes(t));
        const bAll = qTokens.every(t => bName.includes(t));
        if (aAll !== bAll) return aAll ? -1 : 1;
      }
      const aPri = (a.uses || 0) * 100 - (a.variant_rank || 0);
      const bPri = (b.uses || 0) * 100 - (b.variant_rank || 0);
      if (aPri !== bPri) return bPri - aPri;
      return a.name.localeCompare(b.name);
    });

    const head = sorted[0];
    const variants = sorted.slice(1);
    const isExp = expandedGroups.has(g);
    out.push({
      ...head,
      _groupKey: g,
      _variantCount: variants.length,
      _expanded: isExp,
    });
    if (isExp) {
      for (const v of variants) {
        out.push({
          ...v,
          _isVariant: true,
          _parentGroup: g,
        });
      }
    }
  }
  return out;
}

function toggleGroup(ev, groupKey) {
  if (ev) {
    ev.preventDefault();
    ev.stopPropagation();
  }
  if (!groupKey) return;
  if (expandedGroups.has(groupKey)) expandedGroups.delete(groupKey);
  else expandedGroups.add(groupKey);
  updateResults();
  document.getElementById('query').focus();
}

function updateResults() {
  const raw = document.getElementById('query').value;
  const q = raw.trim().toLowerCase();
  renderList = [];
  renderRows = [];

  const pushSection = (label, list) => {
    if (!list.length) return;
    renderRows.push({ type: 'section', label });
    for (const item of list) {
      renderRows.push({ type: 'item', item, idx: renderList.length });
      renderList.push(item);
    }
  };

  // Explicit prefix shortcuts: w <q> (Windows), aud <q> (Audio), cb <q> (Clipboard), wp <q> (Wallpaper Profiles)
  if (activeFilter === 'window' || q === 'w' || q.startsWith('w ')) {
    const sub = q.startsWith('w ') ? q.slice(2).trim() : (q === 'w' ? '' : q);
    const list = openWindows.filter(w => !sub || w.name.toLowerCase().includes(sub) || w.keywords.toLowerCase().includes(sub));
    pushSection('Offene Fenster', list.slice(0, 24));
    selectedIdx = Math.min(selectedIdx, Math.max(0, renderList.length - 1));
    render();
    return;
  }
  if (activeFilter === 'audio' || q === 'aud' || q.startsWith('aud ')) {
    const sub = q.startsWith('aud ') ? q.slice(4).trim() : (q === 'aud' ? '' : q);
    const list = audioDevices.filter(a => !sub || a.name.toLowerCase().includes(sub) || a.keywords.toLowerCase().includes(sub));
    pushSection('Audio-Ausgabegeräte', list.slice(0, 20));
    selectedIdx = Math.min(selectedIdx, Math.max(0, renderList.length - 1));
    render();
    return;
  }
  if (activeFilter === 'clip' || q === 'cb' || q.startsWith('cb ')) {
    const sub = q.startsWith('cb ') ? q.slice(3).trim() : (q === 'cb' ? '' : q);
    const list = clipItems.filter(c => !sub || c.name.toLowerCase().includes(sub) || (c.clipText || '').toLowerCase().includes(sub));
    pushSection('Zwischenablage (In-Memory)', list.slice(0, 24));
    selectedIdx = Math.min(selectedIdx, Math.max(0, renderList.length - 1));
    render();
    return;
  }
  if (q === 'wp' || q.startsWith('wp ')) {
    const sub = q.startsWith('wp ') ? q.slice(3).trim() : '';
    const list = wpProfiles.filter(p => !sub || p.name.toLowerCase().includes(sub) || p.subtitle.toLowerCase().includes(sub));
    pushSection('Wallpaper-Profile', list.slice(0, 20));
    selectedIdx = Math.min(selectedIdx, Math.max(0, renderList.length - 1));
    render();
    return;
  }

  if (!q) {
    if (activeFilter === 'all' && openWindows.length) {
      pushSection('Offene Fenster', openWindows.slice(0, 4));
    }
    // Curated view when query is empty (no Administrative Tools spam)
    const pool = allItems.filter(item => {
      if (activeFilter === 'app' && item.kind !== 'app') return false;
      if (activeFilter === 'power' && item.kind === 'app') return false;
      if (item.low_priority && !(item.uses > 0)) return false;
      return true;
    });

    const recent = pool.filter(i => (i.uses || 0) > 0).slice(0, 6);
    const recentIds = new Set(recent.map(i => i.id));
    pushSection('Zuletzt genutzt', recent);

    if (activeFilter !== 'app') {
      const quickSys = pool.filter(i => i.kind !== 'app' && !recentIds.has(i.id));
      pushSection(activeFilter === 'power' ? 'Power & System' : 'Quick Actions', quickSys.slice(0, activeFilter === 'power' ? 12 : 5));
    }

    if (activeFilter !== 'power') {
      const apps = collapseAppFamilies(
        pool.filter(i => i.kind === 'app' && !recentIds.has(i.id)),
        ''
      );
      pushSection('Apps', apps.slice(0, 20));
    }
  } else {
    const smart = buildSmartItems(raw);
    for (const s of smart) {
      renderRows.push({ type: 'item', item: s, idx: renderList.length });
      renderList.push(s);
    }

    const scored = [];
    const searchPool = activeFilter === 'all'
      ? [...openWindows, ...audioDevices, ...wpProfiles, ...allItems]
      : allItems;
    for (const item of searchPool) {
      if (activeFilter === 'app' && item.kind !== 'app') continue;
      if (activeFilter === 'power' && item.kind === 'app') continue;
      const sc = scoreEntry(item, q);
      if (sc > 0) scored.push({ item, sc: sc + (item.kind === 'window' ? 400 : 0) });
    }
    scored.sort((a, b) => b.sc - a.sc || (a.item.variant_rank || 0) - (b.item.variant_rank || 0) || a.item.name.localeCompare(b.item.name));
    const collapsed = collapseAppFamilies(scored.map(s => s.item), q);
    for (const item of collapsed.slice(0, 28)) {
      renderRows.push({ type: 'item', item, idx: renderList.length });
      renderList.push(item);
    }
  }

  selectedIdx = Math.min(selectedIdx, Math.max(0, renderList.length - 1));
  render();
}

function canRunAdmin(item) {
  if (!item) return false;
  if (item.kind === 'app') return true;
  return ['sys:terminal', 'sys:yazi', 'sys:taskmgr', 'sys:explorer'].includes(item.id);
}

function render() {
  const box = document.getElementById('results');
  const q = document.getElementById('query').value.trim().toLowerCase();
  if (!renderList.length) {
    box.innerHTML = '<div class="empty">Keine Treffer</div>';
    return;
  }
  box.innerHTML = renderRows.map(r => {
    if (r.type === 'section') {
      return `<div class="sec-label">${escapeHtml(r.label)}</div>`;
    }
    const { item, idx: i } = r;
    const sel = i === selectedIdx ? ' selected' : '';
    const conf = confirmId === item.id ? ' confirming' : '';
    const varCls = item._isVariant ? ' variant-child' : '';
    const baseSub = item._variantCount && !item._expanded
      ? `${item.subtitle} · ${item._variantCount} weitere Variante${item._variantCount > 1 ? 'n' : ''} (→)`
      : item.subtitle;
    const sub = confirmId === item.id
      ? 'NOCHMAL ↵ ZUM BESTÄTIGEN · ESC ABBRUCH'
      : baseSub;
    const tag = confirmId === item.id
      ? 'CONFIRM'
      : (item.kind === 'calc' || item.kind === 'clip' ? '↵ COPY'
        : (item.kind === 'web' ? '↵ WEB'
          : (item.kind === 'window' ? '↵ FOCUS'
            : (item.kind === 'audio' ? (item.isDefault ? '● AKTIV' : '↵ AUDIO')
              : (item.kind === 'wallpaper' ? '↵ SWITCH'
                : (i === selectedIdx ? '↵ OPEN' : (item.kind === 'power' ? 'PWR' : (item.kind === 'system' ? 'SYS' : 'APP'))))))));
    const titleHtml = (item.kind === 'calc' || item.kind === 'web')
      ? escapeHtml(item.name)
      : highlightName(item.name, q);
    const hasImg = item.icon_data_url ? ' has-img' : '';
    const grpPill = item._variantCount
      ? `<button type="button" class="grp-pill${item._expanded ? ' open' : ''}" onclick='toggleGroup(event, ${JSON.stringify(item._groupKey)})' title="Varianten ein-/ausklappen (→ / ←)">+${item._variantCount} ${item._expanded ? '▾' : '▸'}</button>`
      : '';
    const admBtn = canRunAdmin(item)
      ? `<button type="button" class="adm-btn" onclick="triggerAdminIdx(event, ${i})" title="Als Administrator starten (Ctrl+↵ / Ctrl+Shift+↵)"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/></svg><span>Admin</span></button>`
      : '';
    return `<div class="row kind-${item.kind}${sel}${conf}${varCls}" data-idx="${i}" onmouseenter="hoverIdx(${i})" onclick="triggerIdx(${i}, event)">
      <div class="ico${hasImg}">${iconMarkup(item)}</div>
      <div class="meta">
        <div class="title">${titleHtml}</div>
        <div class="sub">${escapeHtml(sub)}</div>
      </div>
      ${grpPill}
      ${admBtn}
      <span class="tag">${tag}</span>
    </div>`;
  }).join('');

  const selEl = box.querySelector('.row.selected');
  if (selEl) selEl.scrollIntoView({ block: 'nearest' });
}

function hoverIdx(i) {
  if (selectedIdx === i) return;
  selectedIdx = i;
  render();
}

function resetFooterConfirm() {
  [
    ['btnSleep', 'Sleep'],
    ['btnReboot', 'Reboot'],
    ['btnShutdown', 'Off'],
  ].forEach(([id, label]) => {
    const el = document.getElementById(id);
    if (el) {
      el.classList.remove('confirming');
      const sp = el.querySelector('span');
      if (sp) sp.textContent = label;
    }
  });
}

function updateTaskbarBtn() {
  const btn = document.getElementById('btnTaskbar');
  const lbl = document.getElementById('lblTaskbar');
  if (!btn || !lbl) return;
  lbl.textContent = taskbarHidden ? 'Bar: Aus' : 'Bar: An';
  btn.classList.toggle('on', !taskbarHidden);
}

function flashHint(text) {
  const el = document.getElementById('kbdHint');
  if (!el) return;
  el.textContent = text;
  clearTimeout(window.__hintTimer);
  window.__hintTimer = setTimeout(() => { el.textContent = '↑↓ · ↵ · CTRL+↵ ADMIN · ESC'; }, 1400);
}

async function triggerEntry(item, asAdmin = false) {
  if (!item) return;
  if (item.kind === 'window' && item.hwnd) {
    await call('focusWindow', { hwnd: item.hwnd }).catch(() => {});
    return;
  }
  if (item.kind === 'audio' && item.audioId) {
    try {
      const res = await call('setAudioDevice', { id: item.audioId });
      if (res && Array.isArray(res.audio_devices)) {
        audioDevices = mapAudioDevices(res.audio_devices);
        updateResults();
      }
      flashHint('AUDIO: ' + item.name.slice(0, 26).toUpperCase());
      setTimeout(() => call('hideSpotlight').catch(() => {}), 320);
    } catch (e) {
      flashHint('AUDIO FEHLER');
    }
    return;
  }
  if (item.kind === 'clip' && item.clipText !== undefined) {
    await call('copyClipboard', { text: item.clipText }).catch(() => {});
    flashHint('IN ZWISCHENABLAGE KOPIERT');
    setTimeout(() => call('hideSpotlight').catch(() => {}), 220);
    return;
  }
  if (item.kind === 'wallpaper' && item.wallpaperId) {
    await call('switchWallpaperProfile', { id: item.wallpaperId }).catch(() => {});
    return;
  }
  if (item.kind === 'calc' && item.calcValue !== undefined) {
    try { await navigator.clipboard.writeText(item.calcValue); } catch {}
    flashHint('KOPIERT: ' + item.calcValue);
    setTimeout(() => call('hideSpotlight').catch(() => {}), 380);
    return;
  }
  if (item.externalTarget) {
    await call('openExternal', { target: item.externalTarget }).catch(() => {});
    return;
  }
  if (item.confirm && confirmId !== item.id) {
    confirmId = item.id;
    render();
    return;
  }
  confirmId = null;
  resetFooterConfirm();
  try {
    const res = await call('launchApp', { id: item.id, as_admin: !!(asAdmin && canRunAdmin(item)) });
    if (res && typeof res.hide_taskbar === 'boolean') {
      taskbarHidden = res.hide_taskbar;
      updateTaskbarBtn();
      document.getElementById('query').focus();
    }
  } catch (e) {
    console.error(e);
  }
}

function triggerIdx(i, ev) {
  selectedIdx = i;
  const wantAdmin = !!(ev && ev.ctrlKey);
  triggerEntry(renderList[i], wantAdmin);
}

function triggerAdminIdx(ev, i) {
  if (ev) {
    ev.preventDefault();
    ev.stopPropagation();
  }
  selectedIdx = i;
  triggerEntry(renderList[i], true);
}

async function quickAction(id, needsConfirm, btnEl) {
  if (needsConfirm && confirmId !== id) {
    resetFooterConfirm();
    confirmId = id;
    btnEl.classList.add('confirming');
    const sp = btnEl.querySelector('span');
    if (sp) sp.textContent = 'Sicher?';
    return;
  }
  confirmId = null;
  resetFooterConfirm();
  try {
    const res = await call('launchApp', { id });
    if (res && typeof res.hide_taskbar === 'boolean') {
      taskbarHidden = res.hide_taskbar;
      updateTaskbarBtn();
      document.getElementById('query').focus();
    }
  } catch (e) {
    console.error(e);
  }
}

document.getElementById('query').addEventListener('input', () => {
  selectedIdx = 0;
  confirmId = null;
  resetFooterConfirm();
  updateResults();
});

document.addEventListener('keydown', (e) => {
  if (e.key === 'F24' || e.keyCode === 135) {
    e.preventDefault();
    call('hideSpotlight').catch(() => {});
  } else if (e.key === 'Escape') {
    e.preventDefault();
    if (confirmId) {
      confirmId = null;
      resetFooterConfirm();
      render();
    } else {
      call('hideSpotlight').catch(() => {});
    }
  } else if (e.key === 'ArrowDown') {
    e.preventDefault();
    if (renderList.length) {
      selectedIdx = (selectedIdx + 1) % renderList.length;
      confirmId = null;
      render();
    }
  } else if (e.key === 'ArrowUp') {
    e.preventDefault();
    if (renderList.length) {
      selectedIdx = (selectedIdx - 1 + renderList.length) % renderList.length;
      confirmId = null;
      render();
    }
  } else if (e.key === 'ArrowRight') {
    const inp = document.getElementById('query');
    const cur = renderList[selectedIdx];
    if (cur && cur._groupKey && !cur._expanded && (!inp || inp.selectionStart === inp.value.length)) {
      e.preventDefault();
      expandedGroups.add(cur._groupKey);
      updateResults();
    }
  } else if (e.key === 'ArrowLeft') {
    const inp = document.getElementById('query');
    const cur = renderList[selectedIdx];
    const gk = cur && (cur._expanded ? cur._groupKey : cur._parentGroup);
    if (gk && expandedGroups.has(gk) && (!inp || inp.selectionStart === inp.value.length)) {
      e.preventDefault();
      expandedGroups.delete(gk);
      updateResults();
      const headIdx = renderList.findIndex(x => x._groupKey === gk);
      if (headIdx >= 0) {
        selectedIdx = headIdx;
        render();
      }
    }
  } else if (e.key === 'Enter') {
    e.preventDefault();
    triggerEntry(renderList[selectedIdx], !!(e.ctrlKey || (e.ctrlKey && e.shiftKey)));
  } else if (e.key === 'Tab') {
    e.preventDefault();
    const order = ['all', 'window', 'audio', 'clip', 'power'];
    const next = order[(order.indexOf(activeFilter) + 1) % order.length];
    setFilter(next);
  }
});

function mapAudioDevices(list) {
  return Array.isArray(list)
    ? list.map(a => ({
        id: 'aud:' + a.id,
        name: a.name,
        subtitle: a.is_default ? 'Standard-Ausgabegerät · Aktiv' : 'Klicken / ↵ zum Umschalten',
        kind: 'audio',
        keywords: 'audio sound speaker kopfhoerer headset ausgabe ' + a.name,
        audioId: a.id,
        isDefault: !!a.is_default,
        uses: 0,
      }))
    : [];
}

window.openSpotlight = async () => {
  confirmId = null;
  expandedGroups.clear();
  resetFooterConfirm();
  const input = document.getElementById('query');
  input.value = '';
  selectedIdx = 0;
  const hud = document.querySelector('.hud');
  if (hud) {
    hud.style.animation = 'none';
    void hud.offsetHeight;
    hud.style.animation = '';
  }
  try {
    const data = await call('listApps');
    allItems = Array.isArray(data.items) ? data.items : [];
    openWindows = Array.isArray(data.windows)
      ? data.windows.map(w => ({
          id: 'win:' + w.hwnd,
          name: w.title,
          subtitle: (w.process ? w.process.toUpperCase() : 'FENSTER') + (w.minimized ? ' · MINIMIERT' : ' · OFFEN'),
          kind: 'window',
          keywords: (w.process || '') + ' fenster window ' + w.title,
          hwnd: w.hwnd,
          uses: 0,
        }))
      : [];
    audioDevices = mapAudioDevices(data.audio_devices);
    clipItems = Array.isArray(data.clipboard)
      ? data.clipboard.map(c => ({
          id: 'clip:' + c.id,
          name: c.preview,
          subtitle: `${c.chars} Zeichen · Zwischenablage`,
          kind: 'clip',
          keywords: 'clip clipboard ' + c.preview,
          clipText: c.text,
          uses: 0,
        }))
      : [];
    wpProfiles = Array.isArray(data.profiles)
      ? data.profiles.map(p => ({
          id: 'wp:' + p.wallpaper_id,
          name: p.label,
          subtitle: `Wallpaper-Profil · ${p.enabled_count}/${p.widget_count} Widgets · ${p.theme}`,
          kind: 'wallpaper',
          keywords: 'wp wallpaper profil ' + p.label + ' ' + p.theme,
          wallpaperId: p.wallpaper_id,
          icon_data_url: p.thumbnail_data_url || null,
          uses: 0,
        }))
      : [];
    taskbarHidden = !!data.hide_taskbar;
    updateTaskbarBtn();
  } catch (e) {
    allItems = [];
    openWindows = [];
    audioDevices = [];
    clipItems = [];
    wpProfiles = [];
  }
  updateResults();
  setTimeout(() => { input.focus(); input.select(); }, 20);
};

function syncLightMode(theme) {
  const fg = (theme && theme.fg) || getComputedStyle(document.documentElement).getPropertyValue('--df-fg').trim();
  const hex = fg.replace('#', '');
  if (hex.length === 6) {
    const r = parseInt(hex.slice(0, 2), 16) / 255;
    const g = parseInt(hex.slice(2, 4), 16) / 255;
    const b = parseInt(hex.slice(4, 6), 16) / 255;
    const lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    document.body.classList.toggle('light-theme', lum < 0.38);
  }
}
window.addEventListener('deskforge:theme', (e) => syncLightMode(e.detail));
syncLightMode(window.__deskforgeTheme);

window.openSpotlight();
</script>
</body>
</html>
"#;
