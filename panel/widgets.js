// Widgets of each screen: their options and the preview on the map, which can be dragged.
import { alignments, choice, colorField, create, percent, select, slider, toggle } from './controls.js';
import { lang, tr } from './i18n.js';

// Sizes on a 1080p screen, as in `Widget::place` in src/logic.rs.
const KINDS = {
  clock: { title: 'Clock', detail: 'Date', size: (w) => [w.seconds ? 620 : 460, 176], start: { x: 100, y: 0 } },
  system: { title: 'CPU and RAM', detail: 'Bars', size: () => [300, 92], start: { x: 100, y: 100 } },
  music: { title: 'Music playing', detail: 'Artist', size: () => [420, 70], start: { x: 50, y: 100 } },
};
const DEFAULT = { size: 100, font: '', weight: 0, color: '#ffffff', opacity: 100, shadow: true, align: 'auto', detail: true, hours: 'auto', seconds: false };
const locale = window.LOCALE || lang;
const open = new Set(); // Widgets whose options are unfolded.
let moving = null;

function body(w) {
  const now = new Date(), text = (t, x) => create(t, '', x);
  if (w.kind === 'clock') {
    const o = { hour: 'numeric', minute: '2-digit', ...(w.seconds && { second: '2-digit' }), ...(w.hours !== 'auto' && { hour12: w.hours === '12' }) };
    return [text('b', now.toLocaleTimeString(locale, o).replace(/\s?[ap]\.?\s?m\.?/i, '')),
      text('span', now.toLocaleDateString(locale, { weekday: 'long', month: 'long', day: 'numeric' }))];
  }
  if (w.kind === 'music') return [text('b', tr('Song title')), text('span', tr('Artist'))];
  return [['CPU', 18], ['RAM', 46]].map(([name, n]) => {
    const r = create('div', 'meter'), bar = create('i'); bar.style.setProperty('--n', n + '%');
    r.append(text('span', name), text('b', n + '%'), bar); return r;
  });
}
function place(n, w, im) {
  const unit = Math.min(im.clientWidth, im.clientHeight) / 1080, k = unit * w.size / 100, [bw, bh] = KINDS[w.kind].size(w), margin = 64 * unit;
  const free = (total, own) => Math.max(total - own * k - 2 * margin, 0);
  const fx = free(im.clientWidth, bw), fy = free(im.clientHeight, bh);
  Object.assign(n.style, {
    width: bw + 'px', height: bh + 'px', left: margin + fx * w.x / 100 + 'px', top: margin + fy * w.y / 100 + 'px', transform: `scale(${k})`,
    textAlign: w.align !== 'auto' ? w.align : w.x < 34 ? 'left' : w.x < 67 ? 'center' : 'right',
  });
  return { fx, fy };
}

export function paintWidgets(im, p, { onSelect, onMoved }) {
  if (moving) return;
  for (const n of im.querySelectorAll('.widget')) n.remove();
  for (const w of p.widgets || []) {
    const n = create('span', `widget ${w.kind}`); n.title = tr('Drag to move'); n.append(...body(w)); im.append(n);
    n.classList.toggle('plain', !w.detail); n.classList.toggle('flat', !w.shadow); n.classList.toggle('steady', w.seconds);
    n.style.setProperty('--ink', w.color); n.style.opacity = w.opacity / 100;
    if (w.font) n.style.fontFamily = `"${w.font}"`;
    if (w.weight) n.style.setProperty('--weight', w.weight);
    place(n, w, im);
    // Like the real one, the time gets smaller if its font is too wide.
    if (w.kind === 'clock') for (const e of n.children) if (e.scrollWidth > e.clientWidth) e.style.fontSize = parseFloat(getComputedStyle(e).fontSize) * e.clientWidth / e.scrollWidth * 0.98 + 'px';
    n.onpointerdown = (e) => {
      if (e.button) return;
      n.setPointerCapture(e.pointerId); moving = { x: e.clientX, y: e.clientY, wx: w.x, wy: w.y };
      onSelect();
    };
    n.onpointermove = (e) => {
      if (!moving) return;
      const { fx, fy } = place(n, w, im);
      const at = (from, by, room) => { const v = Math.min(100, Math.max(0, from + (room ? by / room * 100 : 0))); return Math.round([0, 50, 100].find((s) => Math.abs(s - v) < 4) ?? v); };
      w.x = at(moving.wx, e.clientX - moving.x, fx); w.y = at(moving.wy, e.clientY - moving.y, fy); place(n, w, im);
    };
    n.onpointerup = n.onpointercancel = () => { if (!moving) return; const { wx, wy } = moving; moving = null; if (wx !== w.x || wy !== w.y) onMoved(); };
  }
}

function options(w, key, fonts, live) {
  const d = create('details', 'nested'), set = (name) => (v) => { w[name] = v; live(); };
  d.open = open.has(key); d.ontoggle = () => d.open ? open.add(key) : open.delete(key);
  d.append(create('summary', '', tr('Customize')),
    select(tr('Font'), [['', tr('Default')], ...fonts.map((f) => [f, f])], w.font, set('font')),
    select(tr('Weight'), [[0, tr('Default')], [300, tr('Light')], [400, tr('Regular')], [700, tr('Bold')]], w.weight, (v) => set('weight')(+v)),
    colorField(tr('Color'), w.color, set('color')));
  if (w.kind !== 'system') d.append(select(tr('Alignment'), alignments(), w.align, set('align')));
  if (w.kind === 'clock') d.append(
    select(tr('Hours'), [['auto', tr('As in Windows')], ['12', '12 h'], ['24', '24 h']], w.hours, set('hours')),
    toggle(tr('Seconds'), w.seconds, set('seconds')));
  d.append(toggle(tr(KINDS[w.kind].detail), w.detail, set('detail')), toggle(tr('Shadow'), w.shadow, set('shadow')),
    slider(tr('Opacity'), 10, 100, 5, w.opacity, percent, set('opacity')));
  return d;
}

/** `live` repaints the map and saves; `changed` also repaints the options. */
export function widgetOptions(p, fonts, live, changed) {
  p.widgets ??= [];
  const parts = [create('h3', 'group', tr('Widgets'))];
  for (const [kind, { title, start }] of Object.entries(KINDS)) {
    const w = p.widgets.find((x) => x.kind === kind);
    parts.push(toggle(tr(title), !!w, (on) => {
      p.widgets = on ? [...p.widgets, { kind, ...start, ...DEFAULT }] : p.widgets.filter((x) => x.kind !== kind);
      changed();
    }));
    if (!w) continue;
    const s = slider(tr('Size'), 50, 200, 5, w.size, percent, (n) => { w.size = n; live(); }); s.classList.add('nested');
    parts.push(s, options(w, p.id + kind, fonts, live));
  }
  if (p.widgets.length) parts.push(create('p', 'hint', tr('Drag them on the screen above to move them.')));
  return parts;
}
