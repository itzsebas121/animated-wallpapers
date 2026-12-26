// The dock and the taskbar: their options, the list of apps, and the preview on the map.
import { choice, colorField, create, percent, select, slider, toggle } from './controls.js';
import { tr } from './i18n.js';

const pixels = (n) => n + ' px';
const letter = (name) => 'data:image/svg+xml,' + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" rx="12" fill="#6d7f88"/><text x="32" y="43" font-family="Segoe UI" font-size="32" font-weight="600" text-anchor="middle" fill="#fff">${(name[0] || '?').replace(/[<&]/, '?')}</text></svg>`);
function icon(a) {
  const i = create('img'); i.alt = ''; i.draggable = false; i.loading = 'lazy'; i.decoding = 'async';
  i.onerror = () => { i.onerror = null; i.src = letter(a.name); };
  i.src = 'icon/' + encodeURIComponent(a.id); return i;
}

/** The same measures as `Dock::shape` in src/logic.rs. */
export function paintDockOn(im, p, d, onClick) {
  im.querySelector('.dock')?.remove();
  if (!d?.enabled || !d.apps.length || (d.screen ? d.screen !== p.id : !p.primary)) return;
  const wide = im.clientWidth, high = im.clientHeight, unit = Math.min(wide, high) / 1080, across = d.side === 'left' || d.side === 'right';
  const n = d.apps.length, padding = Math.max(d.gap, 9), length = 2 * padding + n * d.size + (n - 1) * d.gap, thick = d.size + 2 * padding;
  const total = (across ? high : wide) - 2 * d.margin * unit, k = unit * Math.min(1, total / (length * unit));
  const e = create('span', 'dock'), at = d.margin * unit + Math.max(total - length * k, 0) * d.position / 100, edge = d.margin * unit;
  Object.assign(e.style, {
    flexDirection: across ? 'column' : 'row', gap: d.gap + 'px', padding: padding + 'px', borderRadius: thick * d.radius / 100 + 'px',
    background: `color-mix(in srgb, ${d.color} ${d.opacity}%, transparent)`, boxShadow: d.outline ? 'inset 0 0 0 1px #ffffff29' : 'none',
    transform: `scale(${k})`, left: (across ? d.side === 'left' ? edge : wide - edge - thick * k : at) + 'px', top: (across ? at : d.side === 'top' ? edge : high - edge - thick * k) + 'px',
  });
  e.append(...d.apps.map((a) => tile(a, d, d.size))); e.title = tr('Dock');
  e.onclick = (ev) => { ev.stopPropagation(); onClick(); };
  im.append(e);
}
function tile(a, d, size) {
  const t = create('span', 'tile'), i = icon(a);
  t.style.width = t.style.height = size + 'px';
  if (d.tiles) { t.style.background = d.tile; t.style.borderRadius = size * 0.225 + 'px'; i.style.width = '74%'; }
  t.append(i); return t;
}

/** `host.live` repaints the map and saves; `host.changed` also repaints this section. */
export function paintDock(root, host) {
  const { dock: d, general, screens, live, changed } = host, set = (name) => (v) => { d[name] = v; live(); };
  const column = (title, ...parts) => { const c = create('div', 'column'); c.append(create('h2', '', title), ...parts); return c; };
  const taskbar = column(tr('Windows taskbar'),
    slider(tr('Opacity'), 20, 100, 5, general.taskbar ?? 100, (n) => n === 100 ? tr('Unchanged') : percent(n), (n) => { general.taskbar = n; live(); }),
    create('p', 'hint', tr('Its icons fade with it. At 100 % Windows draws it as always.')));
  const on = toggle(tr('Show the dock'), d.enabled, (v) => {
    d.enabled = v;
    if (v && !d.apps.length) d.apps = host.suggestions();
    changed();
  });
  on.classList.add('switch');
  if (!d.enabled) return root.replaceChildren(on, create('p', 'hint', tr('A bar with your apps, like the one on a phone or a Mac.')), taskbar);

  const strip = create('div', 'strip');
  strip.append(...d.apps.map((a) => {
    const n = create('div', 'app'), x = create('button', 'remove', '×'); n.draggable = true; n.title = a.name;
    x.setAttribute('aria-label', `${tr('Remove')} ${a.name}`); x.onclick = () => { d.apps = d.apps.filter((o) => o !== a); changed(); };
    n.append(tile(a, d, 44), x);
    n.ondragstart = (e) => { host.dragged(a); n.classList.add('dragged'); e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', a.name); };
    n.ondragend = () => { host.dragged(null); changed(); };
    n.ondragover = (e) => {
      const m = host.dragged(); if (!m || typeof m === 'string') return;
      e.preventDefault(); if (m === a) return;
      // Apps make room while one is dragged over them.
      const r = n.getBoundingClientRect(), after = e.clientX > r.left + r.width / 2, rest = d.apps.filter((o) => o !== m);
      rest.splice(rest.indexOf(a) + after, 0, m); d.apps = rest;
      strip.insertBefore(strip.querySelector('.dragged'), after ? n.nextSibling : n);
    };
    return n;
  }));
  const add = create('button', 'button', tr('Add apps')); add.onclick = () => picker(d, host); strip.append(add);

  const icons = column(tr('Icons'),
    slider(tr('Size'), 24, 96, 2, d.size, pixels, set('size')), slider(tr('Spacing'), 0, 32, 1, d.gap, pixels, set('gap')),
    choice(tr('Under the mouse'), [['zoom', tr('Zoom')], ['lift', tr('Lift')], ['none', tr('Nothing')]], d.effect, (v) => { d.effect = v; changed(); }));
  if (d.effect === 'zoom') icons.append(slider(tr('Zoom'), 110, 220, 5, d.zoom, percent, set('zoom')));
  icons.append(toggle(tr('Same shape for all'), d.tiles, (v) => { d.tiles = v; changed(); }));
  if (d.tiles) icons.append(colorField(tr('Color behind them'), d.tile, (v) => { set('tile')(v); for (const t of strip.querySelectorAll('.tile')) t.style.background = v; }));
  icons.append(toggle(tr('Names'), d.names, set('names')), toggle(tr('Mark open apps'), d.dots, set('dots')));

  const primary = screens.find((p) => p.primary)?.id;
  const where = column(tr('Place'), choice(tr('Edge'), [['bottom', tr('Bottom')], ['top', tr('Top')], ['left', tr('Left')], ['right', tr('Right')]], d.side, set('side')));
  if (screens.length > 1) where.append(choice(tr('Screen'), screens.map((p) => [p.id, p.number]), d.screen || primary, set('screen')));
  where.append(slider(tr('Position'), 0, 100, 1, d.position, (n) => n === 50 ? tr('Center') : percent(n), set('position')),
    slider(tr('Distance from the edge'), 0, 80, 1, d.margin, pixels, set('margin')),
    select(tr('Hide'), [['covered', tr('If a window covers the screen')], ['always', tr('Until the mouse gets close')], ['never', tr('Never')]], d.hide, set('hide')));

  const look = column(tr('Background'), colorField(tr('Color'), d.color, set('color')), slider(tr('Opacity'), 0, 100, 5, d.opacity, percent, set('opacity')),
    slider(tr('Corners'), 0, 50, 1, d.radius, percent, set('radius')), toggle(tr('Outline'), d.outline, set('outline')));
  const columns = create('div', 'columns'); columns.append(where, icons, look, taskbar);
  root.replaceChildren(on, strip, columns);
}

/** List of installed apps, to add or remove them. */
function picker(d, host) {
  const w = create('dialog', 'picker'), q = create('input'), list = create('div', 'apps'), file = create('button', 'link', tr('Choose a file…')), done = create('button', 'button', tr('Done'));
  Object.assign(q, { type: 'search', placeholder: tr('Search your apps') }); q.setAttribute('aria-label', q.placeholder);
  const fill = () => {
    const t = q.value.trim().toLowerCase(), found = host.apps().filter((a) => a.name.toLowerCase().includes(t));
    list.replaceChildren(...found.map((a) => {
      const b = create('button'); b.setAttribute('aria-pressed', d.apps.some((o) => o.id === a.id));
      b.onclick = () => {
        const has = d.apps.some((o) => o.id === a.id); d.apps = has ? d.apps.filter((o) => o.id !== a.id) : [...d.apps, { id: a.id, name: a.name }];
        b.setAttribute('aria-pressed', !has); host.changed();
      };
      b.append(icon(a), create('span', '', a.name)); return b;
    }));
    if (!found.length) list.append(create('p', 'nothing', host.apps().length ? tr('No app with that name.') : tr('Reading your apps…')));
  };
  q.oninput = fill; done.onclick = () => w.close(); file.onclick = () => host.pickFile();
  const foot = create('footer'); foot.append(file, done); w.append(q, list, foot);
  w.onclose = () => { w.remove(); host.onApps(null); };
  w.onclick = (e) => { if (e.target === w) w.close(); };
  host.onApps(fill); document.body.append(w); fill(); w.showModal(); q.focus();
}
