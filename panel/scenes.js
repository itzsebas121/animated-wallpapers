// Draws the scenes with a single WebGL context and copies the result to each canvas.
const POINTS = 16;

/** Follows a pointer the way the desktop does: see `Pointer` in src/logic.rs. */
export class Pointer {
  constructor() { this.data = new Float32Array(POINTS * 4); this.drop = 0; for (let i = 1; i < POINTS; i++) this.data[i * 4 + 2] = 100; }
  step(x, y, dt) {
    const m = this.data, k = 1 - Math.exp(-dt * 14), nx = m[0] + (x - m[0]) * k, ny = m[1] + (y - m[1]) * k;
    const moved = Math.hypot(nx - m[0], ny - m[1]);
    m[2] += (Math.min(moved / Math.max(dt, 0.001), 1) - m[2]) * (1 - Math.exp(-dt * 5));
    m[0] = nx; m[1] = ny;
    for (let i = 1; i < POINTS; i++) m[i * 4 + 2] += dt;
    this.drop += dt;
    if (this.drop >= 0.11 && Math.hypot(nx - m[4], ny - m[5]) > 0.012) {
      m.copyWithin(8, 4, (POINTS - 1) * 4); m[4] = nx; m[5] = ny; m[6] = 0; this.drop = 0;
    }
  }
}

/** A pointer wandering on its own, for previews nobody is touching. */
function wandering(t) {
  const m = new Float32Array(POINTS * 4), at = (s) => [0.3 * Math.sin(s * 0.9), 0.2 * Math.sin(s * 1.4 + 0.6)];
  m.set([...at(t), 0.4]);
  for (let i = 1; i < POINTS; i++) m.set([...at(t - i * 0.11), i * 0.11], i * 4);
  return m;
}

export async function createPainter(base) {
  const [list, source] = await Promise.all([fetch(base + 'scenes.json').then((r) => r.json()), fetch(base + 'scenes.txt').then((r) => r.text())]);
  const canvas = document.createElement('canvas');
  const gl = canvas.getContext('webgl2', { antialias: false, alpha: false, preserveDrawingBuffer: true, powerPreference: 'low-power' });
  const rgb = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255);
  const programs = new Map();

  function program(id) {
    if (programs.has(id)) return programs.get(id);
    const compile = (kind, text) => {
      const s = gl.createShader(kind); gl.shaderSource(s, text); gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
      return s;
    };
    const p = gl.createProgram();
    gl.attachShader(p, compile(gl.VERTEX_SHADER, '#version 300 es\nvoid main(){ vec2 v = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2)); gl_Position = vec4(v * 2.0 - 1.0, 0.0, 1.0); }'));
    gl.attachShader(p, compile(gl.FRAGMENT_SHADER, `#version 300 es
precision highp float; precision highp int;
#define atan2(y, x) atan(y, x)
uniform float T; uniform vec2 R; uniform vec3 C0, C1, C2, C3; uniform vec4 M[16]; out vec4 outColor;
${source}
void main(){ outColor = vec4(${id}((gl_FragCoord.xy - 0.5 * R) / min(R.x, R.y), T), 1.0); }`));
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
    const u = Object.fromEntries(['T', 'R', 'C0', 'C1', 'C2', 'C3', 'M'].map((n) => [n, gl.getUniformLocation(p, n)]));
    programs.set(id, { p, u });
    return programs.get(id);
  }

  function paint(target, path, t, pointer) {
    const [id, pal] = path.replace('scene:', '').split('/');
    const colors = list.palettes.find((x) => x[0] === pal);
    if (!gl || !colors || !list.scenes.some((e) => e[0] === id)) return;
    const { p, u } = program(id), w = target.width, h = target.height;
    if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
    gl.viewport(0, 0, w, h); gl.useProgram(p);
    gl.uniform1f(u.T, t); gl.uniform2f(u.R, w, h);
    if (u.M) gl.uniform4fv(u.M, pointer ? pointer.data : wandering(t));
    ['C0', 'C1', 'C2', 'C3'].forEach((c, i) => gl.uniform3fv(u[c], rgb(colors[i + 2])));
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    target.getContext('2d').drawImage(canvas, 0, 0);
  }
  return { ...list, paint };
}
