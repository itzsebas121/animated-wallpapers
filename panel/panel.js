import { createPainter, Pointer } from './scenes.js';
import { lang, tr, translatePage } from './i18n.js';
import { busy, choice, create, percent, slider, toggle } from './controls.js';
import { paintWidgets, widgetOptions } from './widgets.js';
import { paintDock, paintDockOn } from './dock.js';
const $ = (s) => document.querySelector(s);
const send = (order, data = {}) => window.ipc ? window.ipc.postMessage(JSON.stringify({ order, ...data })) : console.log(order, data);

translatePage();
let E = { screens: [], videos: [], general: {}, dock: { apps: [] }, running: false };
let catalog = { apps: [], fonts: [], pinned: [] }, onApps = null;
let selected = null, tab = 'scenes', filter = 'all', color = 'all', dragged = null, hovered = null, reactive = false;
let painter = null, scenes = [];
const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)');
const ratios = new Map(); // path -> width / height

const video = (path) => E.videos.find((v) => v.path === path) || scenes.find((v) => v.path === path);
const label = (n, scene) => { if (scene) return n; const s = n.replace(/\.[^.]+$/, '').replace(/[-_]+/g, ' ').trim(); return s.charAt(0).toUpperCase() + s.slice(1); };
const current = () => E.screens.find((p) => p.id === selected);
const sceneName = (scene, palette) => { const s = lang === 'es' ? `${tr(scene)} ${tr(palette)}` : `${palette} ${scene}`; return s.charAt(0).toUpperCase() + s.slice(1).toLowerCase(); };
const save = () => send('save', { screens: E.screens, general: E.general, dock: E.dock });
let wait; const saveSoon = () => { clearTimeout(wait); wait = setTimeout(save, 250); };
const live = () => { paintMap(); saveSoon(); }, changed = () => { paint(); save(); };

function notify(t) {
  const a = $('#notice'); a.textContent = t; a.classList.add('show');
  clearTimeout(notify.t); notify.t = setTimeout(() => a.classList.remove('show'), 3200);
}

function player(v, animate) {
  const e = document.createElement('video');
  e.muted = e.loop = true; e.playsInline = true; e.preload = 'metadata';
  e.src = v.url + (animate ? '' : '#t=1');
  e.addEventListener('loadedmetadata', () => {
    if (!e.videoWidth || ratios.has(v.path)) return;
    ratios.set(v.path, e.videoWidth / e.videoHeight);
    paintList(); paintDetails();
  });
  if (animate) e.autoplay = true;
  return e;
}

/* ---- scenes ---- */
const inView = new IntersectionObserver((l) => { for (const e of l) if (e.isIntersecting) { draw(e.target, 14); inView.unobserve(e.target); } }, { root: $('#list'), rootMargin: '160px' });
const draw = (c, t, pointer) => { try { painter.paint(c, c.dataset.path, t, pointer); } catch (e) { console.error(e); } };
const mouse = { x: -1, y: -1 };
addEventListener('pointermove', (e) => { mouse.x = e.clientX; mouse.y = e.clientY; });
/** The real mouse while it is over a preview; otherwise nothing, and the preview moves on its own. */
function pointerOver(c, dt) {
  const r = c.getBoundingClientRect(), x = mouse.x - r.left, y = mouse.y - r.top;
  if (x < 0 || y < 0 || x > r.width || y > r.height) return void (c.pointer = null);
  const side = Math.min(r.width, r.height);
  c.pointer ??= new Pointer();
  c.pointer.step((x - r.width / 2) / side, (r.height / 2 - y) / side, dt);
  return c.pointer;
}
function canvas(v, w, h) {
  const c = create('canvas'); c.dataset.path = v.path; c.width = Math.round(w); c.height = Math.round(h); return c;
}
let previous = 0;
function animate(t) {
  requestAnimationFrame(animate);
  if (!painter || document.hidden || t - previous < 32) return;
  const dt = Math.min((t - previous) / 1000, 0.1);
  previous = t;
  if (hovered) draw(hovered, 14 + t / 1000, pointerOver(hovered, dt));
  if (reducedMotion.matches) return;
  for (const p of E.screens) {
    const c = nodes.get(p.id)?.querySelector('canvas');
    if (c && p.enabled) draw(c, 14 + (t / 1000) * (p.speed / 100), pointerOver(c, dt));
  }
}

function applyFit(e, p) {
  e.style.objectFit = { fill: 'cover', contain: 'contain', stretch: 'fill' }[p.fit];
  e.style.objectPosition = p.fit === 'fill' ? `${p.position}% ${p.position}%` : '50% 50%';
  e.playbackRate = p.speed / 100;
}

/* ---- map ---- */
const nodes = new Map();
function paintMap() {
  const map = $('#map'), P = E.screens;
  for (const [id, n] of nodes) if (!P.some((p) => p.id === id)) { n.remove(); nodes.delete(id); }
  if (!P.length) return;
  const x0 = Math.min(...P.map((p) => p.x)), y0 = Math.min(...P.map((p) => p.y));
  const w = Math.max(...P.map((p) => p.x + p.width)) - x0, h = Math.max(...P.map((p) => p.y + p.height)) - y0;
  const sep = 10, col = P.length - 1;
  const k = Math.min((map.clientWidth - sep * col) / w, map.clientHeight / h, 0.3);
  const ox = (map.clientWidth - w * k - sep * col) / 2, oy = (map.clientHeight - h * k) / 2;
  const order = [...P].sort((a, b) => a.x - b.x);
  for (const p of P) {
    let n = nodes.get(p.id);
    if (!n) {
      n = create('button', 'screen'); n.append(create('span', 'image'), create('span', 'caption'));
      n.onclick = () => { selected = p.id; paint(); };
      n.ondragover = (e) => { if (typeof dragged === 'string') { e.preventDefault(); n.classList.add('target'); } };
      n.ondragleave = () => n.classList.remove('target');
      n.ondrop = (e) => { e.preventDefault(); n.classList.remove('target'); if (typeof dragged === 'string') apply(p.id, dragged); };
      nodes.set(p.id, n); map.append(n);
    }
    const i = order.filter((o) => o.x + o.width <= p.x).length;
    Object.assign(n.style, { left: ox + (p.x - x0) * k + i * sep + 'px', top: oy + (p.y - y0) * k + 'px', width: p.width * k + 'px', height: p.height * k + 'px' });
    n.setAttribute('aria-pressed', p.id === selected);
    n.setAttribute('aria-label', `${tr('Screen')} ${p.number}, ${p.width} × ${p.height}`);
    n.classList.toggle('off', !p.enabled);
    const caption = n.querySelector('.caption'); caption.replaceChildren(create('b', '', p.number), `${p.width} × ${p.height}`);
    const im = n.querySelector('.image'), v = video(p.video);
    if (im.dataset.v !== (v ? v.path : '-')) {
      im.dataset.v = v ? v.path : '-';
      im.replaceChildren(!v ? create('span', 'empty', tr('No wallpaper')) : v.scene ? canvas(v, p.width * k * devicePixelRatio, p.height * k * devicePixelRatio) : player(v, true));
      const c = im.querySelector('canvas'); if (c) draw(c, 14);
    }
    const e = im.querySelector('video'); if (e) applyFit(e, p);
    paintWidgets(im, p, { onSelect: () => { if (selected !== p.id) { selected = p.id; paint(); } }, onMoved: save });
    paintDockOn(im, p, E.dock, () => { tab = 'dock'; paint(); });
  }
}

/* ---- library ---- */
function paintList() {
  for (const b of $('#tabs').children) b.setAttribute('aria-checked', b.dataset.v === tab);
  $('#dock').hidden = tab !== 'dock'; $('#list').hidden = tab === 'dock';
  $('#filter').hidden = tab !== 'videos'; $('#colors').hidden = $('#reactive').hidden = tab !== 'scenes';
  $('#sub').hidden = tab === 'favorites' || tab === 'dock'; $('#add').hidden = $('#folder').hidden = tab !== 'videos';
  if (tab === 'dock') return busy($('#dock')) || paintDock($('#dock'), dockHost());
  const fav = E.general.favorites || [];
  const list = $('#list'), vis = tab === 'scenes' ? scenes.filter((v) => (color === 'all' || v.palette === color) && (!reactive || v.reactive))
    : tab === 'favorites' ? fav.map(video).filter(Boolean)
    : E.videos.filter((v) => { const m = ratios.get(v.path); return filter === 'all' || !m || (filter === 'v') === (m < 1); });
  const old = new Map([...list.querySelectorAll('.clip')].map((n) => [n.dataset.r, n]));
  list.replaceChildren(...vis.map((v) => {
    let n = old.get(v.path);
    if (!n) {
      n = create('div', 'clip'); n.dataset.r = v.path; n.draggable = true;
      const b = create('button', 'primary'), thumb = create('span', 'thumb'), e = v.scene ? canvas(v, 206 * devicePixelRatio, 116 * devicePixelRatio) : player(v, false);
      if (v.scene) inView.observe(e);
      thumb.append(e, create('span', 'usage')); b.append(thumb, create('span', 'name', label(v.name, v.scene))); b.title = v.name;
      b.onclick = () => apply(selected, v.path);
      n.onpointerenter = () => v.scene ? (hovered = e) : e.play().catch(() => {}); n.onpointerleave = () => v.scene ? (hovered = null) : e.pause();
      n.ondragstart = (ev) => { dragged = v.path; ev.dataTransfer.effectAllowed = 'copy'; ev.dataTransfer.setData('text/plain', v.name); };
      n.ondragend = () => { dragged = null; };
      const q = create('button', 'remove', tr('Remove')); q.title = tr('Move to the Recycle Bin'); q.onclick = () => send('remove', { path: v.path });
      const s = create('button', 'favorite', '★'); s.onclick = () => toggleFavorite(v.path);
      n.append(b, s); if (!v.scene) n.append(q);
    }
    n.style.width = Math.round(116 * (ratios.get(v.path) || 16 / 9)) + 'px';
    const users = E.screens.filter((p) => p.video === v.path);
    n.classList.toggle('in-use', users.length > 0);
    n.querySelector('.usage').replaceChildren(...users.map((p) => create('i', '', p.number)));
    const q = n.querySelector('.remove'); if (q) q.hidden = users.length > 0;
    const s = n.querySelector('.favorite'), on = fav.includes(v.path); s.setAttribute('aria-pressed', on); s.setAttribute('aria-label', on ? tr('Remove from favorites') : tr('Add to favorites'));
    return n;
  }));
  if (!vis.length) list.append(create('p', 'nothing', tab === 'favorites' ? tr('Mark the wallpapers you like with ★. They will appear here and can change on their own.') : E.videos.length ? tr('No videos with this orientation.') : tr('Add your .mp4 videos and they will appear here. Then click one or drag it onto a screen.')));
  for (const b of $('#filter').children) b.setAttribute('aria-checked', b.dataset.v === filter);
  for (const b of $('#colors').children) b.setAttribute('aria-checked', b.dataset.v === color);
  $('#reactive').setAttribute('aria-pressed', reactive);
}
const dockHost = () => ({
  dock: E.dock, general: E.general, screens: E.screens, live, changed,
  dragged: (...a) => { if (a.length) dragged = a[0]; return dragged; },
  apps: () => catalog.apps, onApps: (f) => { onApps = f; }, pickFile: () => send('file'),
  // What the taskbar already had, or at least the File Explorer.
  suggestions: () => {
    const names = catalog.pinned.map((n) => n.toLowerCase()), found = catalog.apps.filter((a) => names.includes(a.name.toLowerCase()));
    return found.length ? found.map((a) => ({ ...a })) : [{ id: 'Microsoft.Windows.Explorer', name: tr('File Explorer') }];
  },
});
function toggleFavorite(path) {
  const f = E.general.favorites || [];
  E.general.favorites = f.includes(path) ? f.filter((r) => r !== path) : [...f, path];
  paintList(); save();
}
function paintColors() {
  const all = create('button', 'all', tr('All')); all.dataset.v = 'all';
  $('#colors').replaceChildren(all, ...painter.palettes.map(([id, name, , a, b]) => {
    const n = create('button', 'swatch'); n.dataset.v = id; n.title = tr(name); n.setAttribute('aria-label', tr(name));
    n.style.background = `linear-gradient(90deg, ${a} 50%, ${b} 50%)`; return n;
  }));
  for (const b of $('#colors').children) { b.setAttribute('role', 'radio'); b.onclick = () => { color = b.dataset.v; $('#list').scrollTop = 0; paintList(); }; }
}

/* ---- details of the selected screen ---- */
function paintDetails() {
  const f = $('#details'), p = current(); if (!p) return f.replaceChildren();
  if (busy(f)) return;
  const v = video(p.video), ratio = ratios.get(p.video), parts = [create('h2', '', `${tr('Screen')} ${p.number}`), create('p', 'path', v ? label(v.name, v.scene) : tr('No wallpaper'))];
  parts.push(toggle(tr('Animated wallpaper'), p.enabled, (on) => { p.enabled = on; paintMap(); save(); }));
  if (v && v.broken) parts.push(create('p', 'broken', tr('Windows cannot play this video. Try an H.264 MP4.')));
  if (v && !v.scene) {
    parts.push(choice(tr('Fit'), [['fill', tr('Fill')], ['contain', tr('Contain')], ['stretch', tr('Stretch')]], p.fit, (k) => { p.fit = k; changed(); }));
    if (p.fit === 'fill' && ratio && Math.abs(ratio - p.width / p.height) > 0.02)
      parts.push(slider(tr('Position'), 0, 100, 1, p.position, (n) => n === 50 ? tr('Center') : percent(n), (n) => { p.position = n; live(); }));
  }
  if (v) {
    parts.push(slider(tr('Speed'), 25, 200, 5, p.speed, (n) => (n / 100).toLocaleString(lang) + '×', (n) => { p.speed = n; live(); }));
    if (E.screens.length > 1) {
      const b = create('button', 'link', tr('Use on every screen'));
      b.onclick = () => { for (const q of E.screens) q.video = p.video; paint(); save(); }; parts.push(b);
    }
  }
  parts.push(...widgetOptions(p, catalog.fonts, live, changed));
  f.replaceChildren(...parts);
}

function apply(id, path) {
  const p = E.screens.find((q) => q.id === id); if (!p || !path) return;
  p.video = path; p.enabled = true; p.position = 50; selected = id; paint(); save();
}
function paintGeneral() {
  for (const i of document.querySelectorAll('[data-g]')) i.checked = !!E.general[i.dataset.g];
  for (const b of $('#rotate').children) b.setAttribute('aria-checked', +b.dataset.v === (E.general.rotate || 0));
  $('#state').textContent = E.running ? tr('Running') : tr('Stopped');
  $('#engine').textContent = E.running ? tr('Stop') : tr('Start');
}
function paint() { paintMap(); paintList(); paintDetails(); paintGeneral(); }

window.receive = (e) => {
  E = e;
  if (!current()) selected = (E.screens.find((p) => p.primary) || E.screens[0] || {}).id;
  if (e.accent) document.documentElement.style.setProperty('--accent', e.accent);
  document.documentElement.dataset.theme = e.light ? 'light' : 'dark';
  paint();
};
window.notify = notify;
window.receiveCatalog = (c) => { catalog = c; onApps?.(); paint(); };
window.addApp = (a) => { if (!E.dock.apps.some((o) => o.id === a.id)) E.dock.apps.push(a); changed(); };
for (const i of document.querySelectorAll('[data-g]')) i.onchange = () => { E.general[i.dataset.g] = i.checked; save(); };
for (const b of $('#filter').children) b.onclick = () => { filter = b.dataset.v; paintList(); };
for (const b of $('#tabs').children) b.onclick = () => { tab = b.dataset.v; $('#list').scrollTop = 0; paintList(); };
for (const b of $('#rotate').children) b.onclick = () => {
  E.general.rotate = +b.dataset.v; paintGeneral(); save();
  if (E.general.rotate && (E.general.favorites || []).length < 2) notify(tr('Mark at least two favorites with ★ so they can change'));
};
$('#reactive').onclick = () => { reactive = !reactive; $('#list').scrollTop = 0; paintList(); };
$('#add').onclick = () => send('add');
$('#folder').onclick = () => send('folder');
$('#engine').onclick = () => send('engine', { start: !E.running });
addEventListener('resize', () => { for (const n of nodes.values()) delete n.querySelector('.image').dataset.v; paintMap(); });
for (const t of ['dragover', 'drop']) addEventListener(t, (e) => { if (!dragged) e.preventDefault(); });
addEventListener('contextmenu', (e) => e.preventDefault());
document.addEventListener('visibilitychange', () => { for (const v of document.querySelectorAll('.screen video')) document.hidden ? v.pause() : v.play().catch(() => {}); });
try {
  painter = await createPainter('../assets/');
  // Interleaved, so every row shows different scenes and colors.
  const { scenes: s, palettes: p } = painter;
  for (let j = 0; j < p.length; j++) for (let i = 0; i < s.length; i++) {
    const q = p[(i + j) % p.length];
    scenes.push({ path: `scene:${s[i][0]}/${q[0]}`, name: sceneName(s[i][1], q[1]), palette: q[0], scene: true, reactive: s[i][3] });
  }
  paintColors();
} catch (e) { console.error(e); tab = 'videos'; }
requestAnimationFrame(animate);
setInterval(paintMap, 20000); // Keeps the clock previews on time.
send('state');
send('catalog');

// Preview in a regular browser, without the app.
if (!window.ipc) {
  const v = (name) => ({ path: name, name, url: '../tests/' + name });
  const p = (number, x, width, height, video, primary) => ({ id: 'D' + number, number, x, y: 0, width, height, primary, video, fit: 'fill', position: 50, speed: 100, enabled: true, widgets: [] });
  const apps = ['Google Chrome', 'Discord', 'File Explorer', 'Spotify', 'Steam', 'Visual Studio Code', 'Settings', 'VALORANT', 'Calculator', 'Notepad'].map((name) => ({ id: name.replaceAll(' ', ''), name }));
  window.receiveCatalog({ apps, fonts: ['Bahnschrift', 'Cascadia Code', 'Consolas', 'Georgia', 'Impact', 'Segoe Script'], pinned: ['Google Chrome', 'File Explorer', 'Discord', 'Steam', 'Visual Studio Code'] });
  window.receive({
    dock: { enabled: false, screen: '', side: 'bottom', position: 50, margin: 12, autohide: false, size: 52, gap: 10, effect: 'zoom', zoom: 150, tiles: true, tile: '#f4f4f2', names: true, dots: true, color: '#16171a', opacity: 55, radius: 36, outline: true, apps: [] },
    screens: [p(1, -1920, 1920, 1080, 'bars-landscape.mp4'), p(2, 0, 1920, 1080, 'scene:grid/neon', true), p(3, 1920, 900, 1440, 'scene:city/sunset')],
    videos: [v('bars-landscape.mp4'), v('color-vertical.mp4')],
    general: { game: true, covered: true, battery: true, autostart: false, rotate: 0, favorites: ['scene:aurora/abyss'], taskbar: 100 }, running: true, accent: '#506773',
  });
}
