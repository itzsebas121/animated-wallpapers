// Pieces every section of the panel is made of. They only report changes; saving is up to whoever uses them.
import { tr } from './i18n.js';

export const create = (t, c, x) => { const e = document.createElement(t); if (c) e.className = c; if (x != null) e.textContent = x; return e; };
export const percent = (n) => n + ' %';

export function slider(title, min, max, step, value, format, onChange) {
  const d = create('div', 'field'), c = create('div', 'head'), o = create('output', '', format(value)), r = create('input');
  Object.assign(r, { type: 'range', min, max, step, value }); r.setAttribute('aria-label', title);
  const p = () => r.style.setProperty('--p', ((r.value - min) / (max - min)) * 100 + '%'); p();
  r.oninput = () => { o.textContent = format(+r.value); p(); onChange(+r.value); };
  c.append(create('h3', '', title), o); d.append(c, r); return d;
}
export function toggle(text, on, onChange) {
  const row = create('label', 'row'), sw = create('input'); sw.type = 'checkbox'; sw.checked = on;
  sw.onchange = () => onChange(sw.checked);
  row.append(create('span', '', text), sw); return row;
}
/** One of a few, all in view. `list`: [[value, text], …] */
export function choice(title, list, value, onChange) {
  const d = create('div', 'field'), g = create('div', 'options'); g.setAttribute('role', 'radiogroup'); g.setAttribute('aria-label', title);
  for (const [k, t] of list) {
    const b = create('button', '', t); b.setAttribute('role', 'radio'); b.setAttribute('aria-checked', k === value);
    b.onclick = () => { for (const o of g.children) o.setAttribute('aria-checked', o === b); onChange(k); }; g.append(b);
  }
  d.append(create('h3', '', title), g); return d;
}
/** One of many. */
export function select(title, list, value, onChange) {
  const row = create('label', 'row'), s = create('select');
  for (const [k, t] of list) { const o = create('option', '', t); o.value = k; s.append(o); }
  s.value = value; s.onchange = () => onChange(s.value);
  row.append(create('span', '', title), s); return row;
}
export function colorField(title, value, onChange) {
  const row = create('label', 'row'), i = create('input'); i.type = 'color'; i.value = value;
  i.oninput = () => onChange(i.value);
  row.append(create('span', '', title), i); return row;
}
/** Whether repainting would take a control out of the user's hands. */
export const busy = (e) => e.contains(document.activeElement) && document.activeElement.matches('input:not([type=checkbox]), select');

export const alignments = () => [['auto', tr('Automatic')], ['left', tr('Left')], ['center', tr('Center')], ['right', tr('Right')]];
