const KEY_LINKS = 'df_hud_links_v2';
const KEY_TODOS = 'df_hud_todos_v2';
const KEY_CITY = 'df_hud_city_v2';
const KEY_BG = 'df_hud_bg_v2';
const KEY_QUOTE = 'df_hud_quote_v2';

const DEFAULT_LINKS = [
  { name: 'GitHub', url: 'https://github.com' },
  { name: 'YouTube', url: 'https://www.youtube.com' },
  { name: 'Gmail', url: 'https://mail.google.com' },
  { name: 'Reddit', url: 'https://www.reddit.com' },
  { name: 'Localhost', url: 'http://localhost:3000' },
  { name: 'Docs', url: 'https://developer.mozilla.org' },
];

const QUOTES = [
  'Simplicity is about subtracting the obvious and adding the meaningful.',
  'Less chrome, more signal.',
  'Good design is as little design as possible. — Dieter Rams',
  'Clarity comes from removing everything that does not serve the moment.',
  'Quiet tools create room for deep work.',
];

// 1. Apply live DeskForge wallpaper theme (from theme.js or http://127.0.0.1:47321/theme.json)
let lastThemeVersion = 0;

function detectLightTheme(t) {
  if (typeof t.is_light === 'boolean') return t.is_light;
  const hex = String(t.fg || '').replace('#', '');
  if (hex.length === 6) {
    const r = parseInt(hex.slice(0, 2), 16) / 255;
    const g = parseInt(hex.slice(2, 4), 16) / 255;
    const b = parseInt(hex.slice(4, 6), 16) / 255;
    return (0.2126 * r + 0.7152 * g + 0.0722 * b) < 0.35;
  }
  return false;
}

function applyLiveTheme(themeOverride) {
  const t = themeOverride || window.DESKFORGE_LIVE_THEME;
  if (!t || !t.fg) return;
  const r = document.documentElement.style;
  if (t.fg) r.setProperty('--df-fg', t.fg);
  if (t.fg_muted) r.setProperty('--df-fg-muted', t.fg_muted);
  if (t.accent) r.setProperty('--df-accent', t.accent);
  if (t.accent_2) r.setProperty('--df-accent-2', t.accent_2);
  if (t.accent_glow) r.setProperty('--df-accent-glow', t.accent_glow);
  if (t.line) r.setProperty('--df-line', t.line);
  if (t.shadow) r.setProperty('--df-shadow', t.shadow);
  if (t.surface) r.setProperty('--df-surface', t.surface);
  if (t.bg_hex) r.setProperty('--df-bg', t.bg_hex);
  if (Array.isArray(t.accent_rgb) && t.accent_rgb.length === 3) {
    r.setProperty('--df-accent-r', String(t.accent_rgb[0]));
    r.setProperty('--df-accent-g', String(t.accent_rgb[1]));
    r.setProperty('--df-accent-b', String(t.accent_rgb[2]));
  }
  if (t.font_family && t.font_family.trim() && !/^(system|default)$/i.test(t.font_family.trim())) {
    const cleanFont = t.font_family.replace(/["'\\]/g, '');
    r.setProperty('--mono', `"${cleanFont}", "Space Mono", "Cascadia Code", Consolas, monospace`);
  }

  document.body.classList.toggle('light-theme', detectLightTheme(t));

  const nameEl = document.getElementById('themeName');
  if (nameEl && t.name) nameEl.textContent = t.name.toUpperCase();

  const wp = document.getElementById('wpLayer');
  if (wp && t.has_wallpaper) {
    const v = t.version ? `?v=${t.version}` : '';
    const wpUrl = window.location.protocol.startsWith('http')
      ? `/wallpaper.jpg${v}`
      : `wallpaper.jpg${v}`;
    wp.style.backgroundImage = `url("${wpUrl}")`;
    wp.classList.add('loaded');
  }
}

async function pollLiveDeskForgeTheme() {
  if (document.visibilityState !== 'visible') return;
  const endpoint = window.location.protocol.startsWith('http')
    ? '/theme.json'
    : 'http://127.0.0.1:47321/theme.json';
  try {
    const res = await fetch(endpoint, { cache: 'no-store' });
    if (!res.ok) return;
    const t = await res.json();
    if (t && t.version && t.version !== lastThemeVersion) {
      lastThemeVersion = t.version;
      applyLiveTheme(t);
    }
  } catch {
    // DeskForge local server offline — silently keep static theme.js
  }
}

function applyBgMode(mode) {
  const isWp = mode !== 'pure';
  document.body.classList.toggle('bg-wallpaper', isWp);
  localStorage.setItem(KEY_BG, isWp ? 'wallpaper' : 'pure');
  document.getElementById('bgModeBtn').textContent = isWp ? 'BG: WALLPAPER' : 'BG: PURE';
}

// 2. Clock + 20-segment precision seconds bar + ISO week
function isoWeekNumber(d) {
  const date = new Date(Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()));
  const dayNum = date.getUTCDay() || 7;
  date.setUTCDate(date.getUTCDate() + 4 - dayNum);
  const yearStart = new Date(Date.UTC(date.getUTCFullYear(), 0, 1));
  return Math.ceil((((date - yearStart) / 86400000) + 1) / 7);
}

function initSecBar() {
  const bar = document.getElementById('secBar');
  bar.innerHTML = '';
  for (let i = 0; i < 20; i++) {
    const seg = document.createElement('span');
    seg.className = 'sec-seg';
    bar.appendChild(seg);
  }
}

function updateClock() {
  const now = new Date();
  const hh = String(now.getHours()).padStart(2, '0');
  const mm = String(now.getMinutes()).padStart(2, '0');
  document.getElementById('clockDigits').textContent = `${hh}:${mm}`;

  const dateFmt = new Intl.DateTimeFormat('de-DE', {
    weekday: 'long',
    day: '2-digit',
    month: 'long',
  });
  document.getElementById('dateLabel').textContent = dateFmt.format(now);
  document.getElementById('isoWeek').textContent = `KW ${String(isoWeekNumber(now)).padStart(2, '0')}`;

  const lit = Math.ceil(((now.getSeconds() + 1) / 60) * 20);
  const segs = document.querySelectorAll('#secBar .sec-seg');
  segs.forEach((s, i) => s.classList.toggle('on', i < lit));
}

// 3. Minimal 7-day calendar strip
function renderWeekStrip() {
  const now = new Date();
  const monthFmt = new Intl.DateTimeFormat('de-DE', { month: 'long', year: 'numeric' });
  document.getElementById('calMonth').textContent = monthFmt.format(now);

  const dayOfWeek = (now.getDay() + 6) % 7; // Monday = 0
  const monday = new Date(now);
  monday.setDate(now.getDate() - dayOfWeek);

  const labels = ['MO', 'DI', 'MI', 'DO', 'FR', 'SA', 'SO'];
  const strip = document.getElementById('weekStrip');
  strip.innerHTML = '';
  for (let i = 0; i < 7; i++) {
    const d = new Date(monday);
    d.setDate(monday.getDate() + i);
    const cell = document.createElement('div');
    cell.className = 'day-cell' + (i === dayOfWeek ? ' today' : '');
    const dw = document.createElement('span');
    dw.className = 'dw';
    dw.textContent = labels[i];
    const dn = document.createElement('span');
    dn.className = 'dn';
    dn.textContent = String(d.getDate()).padStart(2, '0');
    cell.append(dw, dn);
    strip.appendChild(cell);
  }
}

// 4. Keyless Open-Meteo Weather & Sun Arc (weather-hud aesthetic)
function weatherLabel(code) {
  if (code === 0) return 'KLAR';
  if (code <= 3) return 'BEWÖLKT';
  if (code <= 48) return 'NEBEL';
  if (code <= 67) return 'REGEN';
  if (code <= 77) return 'SCHNEE';
  if (code <= 82) return 'SCHAUER';
  return 'GEWITTER';
}

function updateSunArc(sunriseIso, sunsetIso) {
  const sr = new Date(sunriseIso);
  const ss = new Date(sunsetIso);
  const now = new Date();
  const fmt = (d) => `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
  document.getElementById('wSunrise').textContent = `↑ ${fmt(sr)}`;
  document.getElementById('wSunset').textContent = `↓ ${fmt(ss)}`;

  const t = Math.max(0, Math.min(1, (now - sr) / Math.max(1, ss - sr)));
  // Quadratic Bezier P0(16,44), P1(90,-8), P2(164,44)
  const mt = 1 - t;
  const x = mt * mt * 16 + 2 * mt * t * 90 + t * t * 164;
  const y = mt * mt * 44 + 2 * mt * t * -8 + t * t * 44;

  const dot = document.getElementById('sunDot');
  dot.setAttribute('cx', x.toFixed(1));
  dot.setAttribute('cy', y.toFixed(1));

  const path = document.getElementById('sunProgress');
  const len = path.getTotalLength();
  path.style.strokeDasharray = `${len}`;
  path.style.strokeDashoffset = `${len * (1 - t)}`;
}

async function fetchWeather() {
  const city = localStorage.getItem(KEY_CITY) || 'Berlin';
  document.getElementById('cityBtn').textContent = city.toUpperCase();
  try {
    const geoRes = await fetch(
      `https://geocoding-api.open-meteo.com/v1/search?name=${encodeURIComponent(city)}&count=1&language=de`
    );
    const geo = await geoRes.json();
    const loc = geo.results && geo.results[0];
    if (!loc) {
      document.getElementById('wDesc').textContent = 'NICHT GEFUNDEN';
      return;
    }
    document.getElementById('cityBtn').textContent = String(loc.name).toUpperCase();
    const wRes = await fetch(
      `https://api.open-meteo.com/v1/forecast?latitude=${loc.latitude}&longitude=${loc.longitude}&current=temperature_2m,apparent_temperature,weather_code&daily=sunrise,sunset&timezone=auto&forecast_days=1`
    );
    const w = await wRes.json();
    if (w.current) {
      document.getElementById('wTemp').textContent = `${Math.round(w.current.temperature_2m)}°`;
      document.getElementById('wFeels').textContent = `FEELS ${Math.round(w.current.apparent_temperature)}°`;
      document.getElementById('wDesc').textContent = weatherLabel(w.current.weather_code);
    }
    if (w.daily && w.daily.sunrise && w.daily.sunset) {
      updateSunArc(w.daily.sunrise[0], w.daily.sunset[0]);
    }
  } catch {
    document.getElementById('wDesc').textContent = 'OFFLINE';
  }
}

// 5. Safe inline math evaluator (no eval)
function tryEvalMath(raw) {
  const s = raw.trim().replace(/,/g, '.');
  if (!/^[0-9+\-*/%^().\s]+$/.test(s) || !/[+\-*/%^]/.test(s)) return null;
  let pos = 0;
  const ws = () => { while (pos < s.length && s[pos] === ' ') pos++; };
  const expr = () => {
    let l = term();
    while (true) { ws(); if (s[pos] === '+') { pos++; l += term(); } else if (s[pos] === '-') { pos++; l -= term(); } else break; }
    return l;
  };
  const term = () => {
    let l = pow();
    while (true) { ws(); if (s[pos] === '*') { pos++; l *= pow(); } else if (s[pos] === '/') { pos++; const r = pow(); if (r === 0) throw 0; l /= r; } else if (s[pos] === '%') { pos++; l %= pow(); } else break; }
    return l;
  };
  const pow = () => {
    const b = unary(); ws();
    if (s[pos] === '^') { pos++; return Math.pow(b, pow()); }
    return b;
  };
  const unary = () => {
    ws();
    if (s[pos] === '-') { pos++; return -unary(); }
    if (s[pos] === '+') { pos++; return unary(); }
    return primary();
  };
  const primary = () => {
    ws();
    if (s[pos] === '(') { pos++; const v = expr(); ws(); if (s[pos] !== ')') throw 0; pos++; return v; }
    const start = pos; let dot = false;
    while (pos < s.length && ((s[pos] >= '0' && s[pos] <= '9') || (s[pos] === '.' && !dot))) { if (s[pos] === '.') dot = true; pos++; }
    if (pos === start) throw 0;
    return parseFloat(s.slice(start, pos));
  };
  try {
    const v = expr(); ws();
    if (pos !== s.length || !Number.isFinite(v)) return null;
    return Math.abs(v - Math.round(v)) < 1e-9 ? String(Math.round(v)) : Number(v.toFixed(6)).toString();
  } catch { return null; }
}

function normalizeUrl(raw) {
  const t = raw.trim();
  return /^https?:\/\//i.test(t) ? t : `https://${t}`;
}

function extractHost(url) {
  try { return new URL(url).host.replace(/^www\./, ''); } catch { return url; }
}

// 6. Indexed Quick Links (01..08 + Alt+1..8)
function loadLinks() {
  try {
    const p = JSON.parse(localStorage.getItem(KEY_LINKS) || 'null');
    if (Array.isArray(p)) return p;
  } catch {}
  return DEFAULT_LINKS.slice();
}

function saveLinks(list) {
  localStorage.setItem(KEY_LINKS, JSON.stringify(list));
}

function renderLinks() {
  const box = document.getElementById('linksList');
  const links = loadLinks();
  box.innerHTML = '';
  links.forEach((item, idx) => {
    const a = document.createElement('a');
    a.className = 'link-row';
    a.href = item.url;

    const num = document.createElement('span');
    num.className = 'link-idx';
    num.textContent = String(idx + 1).padStart(2, '0');

    const meta = document.createElement('span');
    meta.className = 'link-meta';
    const name = document.createElement('span');
    name.className = 'link-name';
    name.textContent = item.name;
    const host = document.createElement('span');
    host.className = 'link-host';
    host.textContent = extractHost(item.url);
    meta.append(name, host);

    const del = document.createElement('button');
    del.type = 'button';
    del.className = 'link-del';
    del.textContent = '×';
    del.title = 'Entfernen';
    del.addEventListener('click', (e) => {
      e.preventDefault();
      e.stopPropagation();
      const next = loadLinks();
      next.splice(idx, 1);
      saveLinks(next);
      renderLinks();
    });

    a.append(num, meta, del);
    box.appendChild(a);
  });
}

// 7. Focus Scratchpad (focus-hud style)
function loadTodos() {
  try {
    const p = JSON.parse(localStorage.getItem(KEY_TODOS) || 'null');
    if (Array.isArray(p)) return p;
  } catch {}
  return [];
}

function saveTodos(list) {
  localStorage.setItem(KEY_TODOS, JSON.stringify(list));
}

function renderTodos() {
  const list = loadTodos();
  const open = list.filter((t) => !t.done).length;
  document.getElementById('todoCount').textContent = `${open} OPEN`;
  const box = document.getElementById('todoList');
  box.innerHTML = '';
  list.forEach((item, idx) => {
    const row = document.createElement('div');
    row.className = 'todo-item' + (item.done ? ' done' : '');

    const chk = document.createElement('button');
    chk.type = 'button';
    chk.className = 'todo-check';
    chk.addEventListener('click', () => {
      const next = loadTodos();
      next[idx].done = !next[idx].done;
      saveTodos(next);
      renderTodos();
    });

    const txt = document.createElement('span');
    txt.className = 'todo-text';
    txt.textContent = item.text;

    const del = document.createElement('button');
    del.type = 'button';
    del.className = 'todo-del';
    del.textContent = '×';
    del.addEventListener('click', () => {
      const next = loadTodos();
      next.splice(idx, 1);
      saveTodos(next);
      renderTodos();
    });

    row.append(chk, txt, del);
    box.appendChild(row);
  });
}

// 8. Zen Quote footer
function renderQuote() {
  const idx = Number(localStorage.getItem(KEY_QUOTE) || 0) % QUOTES.length;
  document.getElementById('zenQuote').textContent = `“${QUOTES[idx]}”`;
}

// Event bindings
document.getElementById('bgModeBtn').addEventListener('click', () => {
  const cur = localStorage.getItem(KEY_BG) || 'wallpaper';
  applyBgMode(cur === 'pure' ? 'wallpaper' : 'pure');
});

document.getElementById('cmdInput').addEventListener('input', (e) => {
  const val = tryEvalMath(e.target.value);
  document.getElementById('cmdLive').textContent = val !== null ? `= ${val}` : '';
});

document.getElementById('cmdForm').addEventListener('submit', async (e) => {
  e.preventDefault();
  const raw = document.getElementById('cmdInput').value.trim();
  if (!raw) return;
  const calc = tryEvalMath(raw);
  if (calc !== null) {
    try { await navigator.clipboard.writeText(calc); } catch {}
    document.getElementById('cmdLive').textContent = `COPIED: ${calc}`;
    return;
  }
  const looksUrl = /^(https?:\/\/\S+|localhost:\d+\S*|[a-z0-9-]+(\.[a-z0-9-]+)+\/?\S*)$/i.test(raw) && !raw.includes(' ');
  window.location.href = looksUrl ? normalizeUrl(raw) : `https://www.google.com/search?q=${encodeURIComponent(raw)}`;
});

document.getElementById('openAddLink').addEventListener('click', () => {
  document.getElementById('linkName').value = '';
  document.getElementById('linkUrl').value = '';
  document.getElementById('linkDialog').showModal();
  document.getElementById('linkName').focus();
});
document.getElementById('cancelLink').addEventListener('click', () => document.getElementById('linkDialog').close());
document.getElementById('linkForm').addEventListener('submit', (e) => {
  e.preventDefault();
  const name = document.getElementById('linkName').value.trim();
  const url = normalizeUrl(document.getElementById('linkUrl').value);
  if (!name || !url) return;
  const next = loadLinks();
  next.push({ name, url });
  saveLinks(next);
  renderLinks();
  document.getElementById('linkDialog').close();
});

document.getElementById('cityBtn').addEventListener('click', () => {
  document.getElementById('cityInput').value = localStorage.getItem(KEY_CITY) || 'Berlin';
  document.getElementById('cityDialog').showModal();
  document.getElementById('cityInput').select();
});
document.getElementById('cancelCity').addEventListener('click', () => document.getElementById('cityDialog').close());
document.getElementById('cityForm').addEventListener('submit', (e) => {
  e.preventDefault();
  const c = document.getElementById('cityInput').value.trim();
  if (!c) return;
  localStorage.setItem(KEY_CITY, c);
  document.getElementById('cityDialog').close();
  fetchWeather();
});

document.getElementById('todoForm').addEventListener('submit', (e) => {
  e.preventDefault();
  const input = document.getElementById('todoInput');
  const text = input.value.trim();
  if (!text) return;
  const next = loadTodos();
  next.unshift({ text, done: false });
  saveTodos(next.slice(0, 12));
  input.value = '';
  renderTodos();
});

document.getElementById('zenQuote').addEventListener('click', () => {
  const next = (Number(localStorage.getItem(KEY_QUOTE) || 0) + 1) % QUOTES.length;
  localStorage.setItem(KEY_QUOTE, String(next));
  renderQuote();
});

// Keyboard shortcuts: '/' focuses search, Alt+1..8 opens quick links
document.addEventListener('keydown', (e) => {
  if (e.key === '/' && document.activeElement.tagName !== 'INPUT') {
    e.preventDefault();
    document.getElementById('cmdInput').focus();
  } else if (e.altKey && e.key >= '1' && e.key <= '8') {
    const links = loadLinks();
    const target = links[Number(e.key) - 1];
    if (target) {
      e.preventDefault();
      window.location.href = target.url;
    }
  }
});

// Init
applyLiveTheme();
pollLiveDeskForgeTheme();
setInterval(pollLiveDeskForgeTheme, 4000);
applyBgMode(localStorage.getItem(KEY_BG) || 'wallpaper');
initSecBar();
updateClock();
setInterval(updateClock, 1000);
renderWeekStrip();
renderLinks();
renderTodos();
renderQuote();
fetchWeather();
