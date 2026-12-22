const CLOTH = `#version 300 es
precision highp float;
precision highp int;
uniform vec2 uGrid;
uniform vec2 uView;
uniform float uTime;
uniform float uWords;
uniform float uOrder;
uniform float uPull;
uniform float uForm;
uniform float uSeen;
uniform float uSpark;
uniform float uDot;
uniform vec3 uC1;
uniform vec3 uC2;
uniform vec3 uC3;
uniform vec2 uHand;
uniform float uPush;
uniform float uHas;
uniform highp sampler2D uSpots;
uniform sampler2D uSketch;
uniform sampler2D uImage;
flat out vec3 vTint;
flat out float vGlow;
flat out float vTile;
flat out float vSolid;
flat out vec2 vHome;
flat out vec2 vSpan;

uint mixed(uint n) {
  n = (n ^ 61u) ^ (n >> 16);
  n *= 9u;
  n ^= n >> 4;
  n *= 0x27d4eb2du;
  return n ^ (n >> 15);
}
float chance(int id, uint salt) {
  return float(mixed(uint(id) * 7919u + salt * 104729u)) / 4294967295.0;
}
vec2 turned(vec2 p, float a) {
  float c = cos(a), s = sin(a);
  return vec2(c * p.x - s * p.y, s * p.x + c * p.y);
}
vec2 ribbon(float u, float v, float t, float n) {
  float a = u * 3.4 + n * 2.1;
  float bend = 0.52 * sin(a * 0.9 + t * 0.5 + n) + 0.3 * sin(a * 1.7 - t * 0.37 + n * 1.7);
  float twist = sin(a * 0.75 + t * 0.62 + n * 2.6);
  float wide = 0.05 + 0.5 * twist * twist;
  float fold = v * wide + 0.07 * sin(v * 7.0 + a * 2.0 + t);
  return vec2(u * 1.32 + 0.24 * fold * cos(a + t * 0.3), bend * 0.72 + fold);
}
float landing(float x) {
  float u = x - 1.0;
  return 1.0 + 2.1 * u * u * u + 1.1 * u * u;
}

void main() {
  int id = gl_VertexID;
  int cols = int(uGrid.x);
  vec2 cell = vec2(float(id % cols), float(id / cols));
  vec2 uv = (cell + 0.5) / uGrid;
  float a = uView.x / uView.y;
  vec2 wide = vec2(a, 1.0);
  vec2 home = (uv * 2.0 - 1.0) * vec2(1.0, -1.0) * wide;
  float r1 = chance(id, 1u), r2 = chance(id, 2u), r3 = chance(id, 3u);

  float layer = floor(r3 * 4.0);
  float drift = fract(r1 + uTime * (0.012 + 0.008 * layer)) * 2.0 - 1.0;
  float across = (r2 * 2.0 - 1.0);
  vec2 silk = ribbon(drift, across, uTime * (0.75 + layer * 0.12), layer);
  silk = turned(silk, 0.35 * sin(uTime * 0.13 + layer * 1.9)) * max(wide, vec2(1.0));
  float loose = step(0.86, fract(r3 * 17.0));
  silk += loose * vec2(sin(uTime * 0.31 + r1 * 60.0), cos(uTime * 0.27 + r2 * 60.0)) * 0.34;

  float settled = smoothstep(r1 - 0.12, r1 + 0.12, uOrder * 1.24 - 0.12);
  vec2 at = mix(silk, home, settled * 0.985);
  at += vec2(sin(uTime * 2.1 + r1 * 40.0), cos(uTime * 1.8 + r2 * 40.0)) * 0.012 * settled;

  int side = textureSize(uSpots, 0).x;
  vec2 spot = texelFetch(uSpots, ivec2(id % side, id / side), 0).xy;
  spot.y += 0.012 * sin(spot.x * 5.0 - uTime * 2.6);
  float held = smoothstep(0.0, 1.0, clamp(uWords * 1.7 - r2 * 0.7, 0.0, 1.0));
  float mid = held * (1.0 - held) * 4.0;
  at = mix(at, spot, held);
  at += mid * 0.34 * vec2(sin(r1 * 6.283 + uTime * 2.0), cos(r1 * 6.283 + uTime * 1.7)) * (0.3 + r3);

  vec2 off = at - uHand;
  float near = exp(-dot(off, off) * 9.0) * uPush * (1.0 - uForm);
  at += normalize(off + 1e-4) * near * 0.24 + turned(off, 1.57) * near * 0.5;

  float fall = uPull * uPull * (3.0 - 2.0 * uPull);
  at = turned(at, fall * (5.5 - 3.0 * r1)) * mix(1.0, 0.015 + 0.05 * r2, fall);

  float reach = length((uv - 0.5) * 2.0) / 1.4142;
  float go = clamp(uForm * 1.75 - reach * 0.62 - r2 * 0.13, 0.0, 1.0);
  float land = landing(go);
  vec2 sweep = turned(home, (1.0 - go) * (1.0 - go) * 1.5);
  at = mix(at, sweep, uForm > 0.0 ? land : 0.0);

  gl_Position = vec4(at / wide, 0.0, 1.0);
  vec2 tile = uView / uGrid;
  float whole = max(tile.x, tile.y) + 1.5;
  float grown = smoothstep(0.35, 1.0, go);
  float size = uDot * (0.7 + 1.1 * r3 * r3);
  size = mix(size, whole * 0.92, settled * uSeen * 0.85);
  gl_PointSize = mix(size, whole, grown);

  float hue = 0.5 + 0.5 * sin(at.x * 1.5 + at.y * 1.9 + uTime * 0.37 + layer * 1.57);
  vec3 tint = mix(uC1, uC2, hue);
  tint = mix(tint, uC3, step(0.94, fract(r3 * 9.0)));
  tint = mix(tint, vec3(1.0), 0.32 * held + 0.55 * fall);
  vec3 seen = textureLod(uSketch, uv, 0.0).rgb;
  vTint = mix(tint, seen + tint * 0.06, uSeen * (0.35 + 0.65 * settled) * (1.0 - held));
  float shine = 0.55 + 0.45 * sin(uTime * (1.2 + r1 * 3.0) + r2 * 50.0);
  vGlow = mix(uSpark, 0.92, max(held * 0.55, settled * uSeen * 0.8)) * mix(1.0, shine, 0.5);
  float flying = step(0.0001, uForm) * uHas;
  vec3 mine = textureLod(uImage, uv, 0.0).rgb;
  vTint = mix(vTint, mine * 1.12 + 0.05, flying * smoothstep(0.02, 0.4, go));
  vGlow = mix(vGlow, 0.75, flying * smoothstep(0.0, 0.25, go));
  vTile = grown;
  vSolid = max(flying * 0.85 * smoothstep(0.0, 0.2, go), 0.0);
  vSolid = max(vSolid, settled * uSeen * (1.0 - fall) * (1.0 - held));
  vSolid = max(vSolid, 0.22 * held);
  vHome = uv;
  vSpan = vec2(gl_PointSize) / uView;
}`;

const LIGHT = `#version 300 es
precision highp float;
uniform sampler2D uImage;
uniform float uHas;
flat in vec3 vTint;
flat in float vGlow;
flat in float vTile;
flat in float vSolid;
flat in vec2 vHome;
flat in vec2 vSpan;
out vec4 color;
void main() {
  vec2 d = gl_PointCoord - 0.5;
  float edge = smoothstep(0.5, 0.18, length(d));
  vec3 piece = texture(uImage, clamp(vHome + d * vSpan, 0.0, 1.0)).rgb;
  float body = mix(edge * vGlow, 1.0, vTile);
  vec3 rgb = mix(vTint, piece, uHas * smoothstep(0.0, 0.6, vTile));
  float solid = max(vTile, vSolid);
  float whole = mix(body, max(body, edge), step(0.5, vSolid));
  color = vec4(rgb * whole, whole * solid);
}`;

const SHEET = `#version 300 es
const vec2 at[3] = vec2[3](vec2(-1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
out vec2 vUv;
void main() {
  vUv = at[gl_VertexID] * 0.5 + 0.5;
  gl_Position = vec4(at[gl_VertexID], 0.0, 1.0);
}`;

const FADE = `#version 300 es
precision highp float;
uniform sampler2D uTrail;
uniform float uKeep;
in vec2 vUv;
out vec4 color;
void main() {
  color = max(texture(uTrail, vUv) * uKeep - 0.0012, 0.0);
}`;

const GLOW = `#version 300 es
precision highp float;
uniform sampler2D uTrail;
in vec2 vUv;
out vec4 color;
void main() {
  color = vec4(1.0 - exp(-textureLod(uTrail, vUv, 1.5).rgb), 1.0);
}`;

const FINISH = `#version 300 es
precision highp float;
uniform sampler2D uTrail;
uniform sampler2D uGlow;
uniform vec2 uView;
uniform float uForm;
uniform float uRing;
uniform float uBloom;
uniform vec3 uC1;
uniform vec3 uC2;
in vec2 vUv;
out vec4 color;
vec3 soft(vec2 uv, float lod) {
  vec2 e = exp2(lod) * 0.75 / vec2(textureSize(uGlow, 0));
  vec3 sum = textureLod(uGlow, uv, lod).rgb * 0.25;
  sum += 0.125 * (textureLod(uGlow, uv + vec2(e.x, 0.0), lod).rgb + textureLod(uGlow, uv - vec2(e.x, 0.0), lod).rgb);
  sum += 0.125 * (textureLod(uGlow, uv + vec2(0.0, e.y), lod).rgb + textureLod(uGlow, uv - vec2(0.0, e.y), lod).rgb);
  sum += 0.0625 * (textureLod(uGlow, uv + e, lod).rgb + textureLod(uGlow, uv - e, lod).rgb);
  sum += 0.0625 * (textureLod(uGlow, uv + vec2(e.x, -e.y), lod).rgb + textureLod(uGlow, uv + vec2(-e.x, e.y), lod).rgb);
  return sum;
}
void main() {
  vec2 wide = vec2(uView.x / uView.y, 1.0);
  vec2 p = (vUv * 2.0 - 1.0) * wide;
  float d = length(p);
  float r = uRing * 2.6;
  float thin = 7.0 + 9.0 * (1.0 - uRing);
  float band = exp(-pow((d - r) * thin, 2.0)) * pow(1.0 - uRing, 0.7) * step(0.001, uRing);
  float wake = exp(-max(r - d, 0.0) * 5.0) * step(d, r) * (1.0 - uRing) * step(0.001, uRing);
  vec2 uv = vUv - normalize(p + 1e-4) / wide * band * 0.045;
  vec4 c;
  c.r = texture(uTrail, uv + band * 0.006).r;
  c.ga = texture(uTrail, uv).ga;
  c.b = texture(uTrail, uv - band * 0.006).b;
  vec3 halo = soft(uv, 0.6) * 0.45 + soft(uv, 1.9) * 0.6 + soft(uv, 3.2) * 0.75;
  float calm = smoothstep(0.55, 1.0, uForm);
  vec3 lit = 1.0 - exp(-(c.rgb * 1.25 + halo * uBloom));
  float solid = max(calm, smoothstep(0.62, 0.95, c.a));
  vec3 rgb = mix(lit, c.rgb + halo * uBloom * 0.14 * (1.0 - calm), solid);
  float flash = exp(-d * d * mix(26.0, 3.0, uRing)) * pow(1.0 - uRing, 3.0) * step(0.001, uRing);
  vec3 shell = mix(uC1, uC2, 0.5 + 0.5 * sin(atan(p.y, p.x) * 2.0 + uRing * 4.0));
  rgb += flash * vec3(0.93, 0.95, 1.0) + band * (shell * 0.85 + 0.4) + wake * shell * 0.3;
  float alpha = clamp(max(c.a, max(rgb.r, max(rgb.g, rgb.b))), 0.0, 1.0);
  color = vec4(min(rgb, vec3(1.0)), mix(alpha, 1.0, calm * step(0.99, c.a)));
  color.rgb = min(color.rgb, color.a);
}`;

type Gl = WebGL2RenderingContext;
type Rgb = [number, number, number];

interface Pass {
  program: WebGLProgram;
  at: (name: string) => WebGLUniformLocation | null;
}

interface Sheet {
  texture: WebGLTexture;
  frame: WebGLFramebuffer;
}

function pass(gl: Gl, vertex: string, fragment: string): Pass {
  const program = gl.createProgram();
  for (const [kind, source] of [
    [gl.VERTEX_SHADER, vertex],
    [gl.FRAGMENT_SHADER, fragment],
  ] as const) {
    const shader = gl.createShader(kind);
    if (!shader) throw new Error("no shader");
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS))
      throw new Error(gl.getShaderInfoLog(shader) ?? "shader");
    gl.attachShader(program, shader);
    gl.deleteShader(shader);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS))
    throw new Error(gl.getProgramInfoLog(program) ?? "program");
  const known = new Map<string, WebGLUniformLocation | null>();
  return {
    program,
    at: (name) => {
      if (!known.has(name)) known.set(name, gl.getUniformLocation(program, name));
      return known.get(name) ?? null;
    },
  };
}

// biome-ignore lint/correctness/useHookAtTopLevel: WebGL call, not a hook
const engage = (gl: Gl, p: Pass) => gl.useProgram(p.program);

const CELL = 1.9;
const MOST = 72_000;
const SPARK = 0.1;
const DOT = 1.35;
const WORDS_MS = 2_100;
const PULL_MS = 620;
const FORM_MS = 1_750;
const RING_MS = 1_150;

const toward = (from: number, to: number, pace: number, dt: number) =>
  to + (from - to) * Math.exp(-pace * dt);

export function lines(text: string, most: number): string[] {
  const out: string[] = [];
  for (const word of text.split(/\s+/).filter(Boolean)) {
    const last = out[out.length - 1];
    if (last !== undefined && last.length + word.length + 1 <= most)
      out[out.length - 1] += ` ${word}`;
    else out.push(word);
  }
  return out;
}

export function headline(text: string, room = 72): string {
  const clean = text.replace(/\s+/g, " ").trim();
  if (clean.length <= room) return clean;
  const cut = clean.slice(0, room);
  return `${cut.slice(0, Math.max(cut.lastIndexOf(" "), room / 2)).replace(/[,.;:]$/, "")}…`;
}

function wordSpots(text: string, aspect: number, count: number): Float32Array {
  const h = 260;
  const w = Math.round(h * aspect);
  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const side = Math.ceil(Math.sqrt(count));
  const out = new Float32Array(side * side * 2);
  const pen = canvas.getContext("2d", { willReadFrequently: true });
  if (!pen) return out;
  const face = getComputedStyle(document.body).fontFamily;
  const said = headline(text);
  let best = { size: 0, rows: [said] };
  for (let most = 6; most <= 40; most += 2) {
    const rows = lines(said, most);
    pen.font = `650 100px ${face}`;
    const widest = Math.max(...rows.map((r) => pen.measureText(r).width));
    const size = Math.min((w * 0.84 * 100) / widest, (h * 0.66) / (rows.length * 1.14), h * 0.26);
    if (size > best.size) best = { size, rows };
  }
  pen.font = `650 ${best.size}px ${face}`;
  pen.textAlign = "center";
  pen.textBaseline = "middle";
  pen.fillStyle = "#fff";
  const step = best.size * 1.14;
  best.rows.forEach((row, i) => {
    pen.fillText(row, w / 2, h * 0.47 + (i - (best.rows.length - 1) / 2) * step);
  });
  const { data } = pen.getImageData(0, 0, w, h);
  const lit: number[] = [];
  for (let i = 3; i < data.length; i += 4) if (data[i] > 110) lit.push((i - 3) / 4);
  for (let i = 0; i < side * side; i++) {
    const at = lit.length ? lit[Math.floor(Math.random() * lit.length)] : 0;
    const x = (at % w) + Math.random();
    const y = Math.floor(at / w) + Math.random();
    out[i * 2] = ((x / w) * 2 - 1) * aspect;
    out[i * 2 + 1] = 1 - (y / h) * 2;
  }
  return out;
}

export interface ForgeColors {
  c1: Rgb;
  c2: Rgb;
  c3: Rgb;
}

export class Forge {
  readonly canvas = document.createElement("canvas");
  readonly halo = document.createElement("canvas");
  private gl: Gl;
  private cloth: Pass;
  private fade: Pass;
  private glow: Pass;
  private finish: Pass;
  private none: WebGLVertexArrayObject;
  private spots: WebGLTexture;
  private sketch: WebGLTexture;
  private image: WebGLTexture;
  private sheets: Sheet[] = [];
  private bloom: Sheet | null = null;
  private deep = false;
  private grid: [number, number] = [1, 1];
  private view: [number, number] = [0, 0];
  private box: [number, number] = [0, 0];
  private sharp = 1;
  private raf = 0;
  private last = 0;
  private frame = 0;
  private slow = 0;
  private time = Math.random() * 60;
  private born = 0;
  private words = 0;
  private order = 0;
  private share = 0;
  private known = false;
  private writing = false;
  private hasSketch = false;
  private seen = 0;
  private hand: [number, number] = [0, 0];
  private push = 0;
  private touching = false;
  private colors: ForgeColors;
  private text: string;
  private ending: { at: number; image: boolean; done: () => void } | null = null;
  private watch: IntersectionObserver;
  private measure: ResizeObserver;
  private inView = true;
  private away: ReturnType<typeof setTimeout> | undefined;
  private resize: ReturnType<typeof setTimeout> | undefined;
  private over = false;
  private shown: TexImageSource | null = null;

  constructor(text: string, colors: ForgeColors) {
    const gl = this.canvas.getContext("webgl2", {
      alpha: true,
      antialias: false,
      depth: false,
      powerPreference: "low-power",
    });
    if (!gl) throw new Error("no WebGL");
    this.gl = gl;
    this.text = text;
    this.colors = colors;
    this.deep = !!gl.getExtension("EXT_color_buffer_float");
    this.cloth = pass(gl, CLOTH, LIGHT);
    this.fade = pass(gl, SHEET, FADE);
    this.glow = pass(gl, SHEET, GLOW);
    this.finish = pass(gl, SHEET, FINISH);
    this.none = gl.createVertexArray();
    this.spots = gl.createTexture();
    this.sketch = this.blank();
    this.image = this.blank();
    this.canvas.className = "absolute inset-0 size-full";
    this.halo.className = "absolute inset-0 size-full";
    this.halo.width = 32;
    this.halo.height = 32;
    this.watch = new IntersectionObserver((list) => {
      clearTimeout(this.away);
      if (list[list.length - 1].isIntersecting) {
        this.inView = true;
        this.wake();
      } else {
        this.away = setTimeout(() => {
          this.inView = false;
        }, 400);
      }
    });
    this.measure = new ResizeObserver(() => {
      clearTimeout(this.resize);
      if (this.sheets.length === 0) this.fit();
      else
        this.resize = setTimeout(() => {
          this.fit();
          if (this.born && !this.over) this.draw(performance.now(), this.last - this.born, 0);
        }, 80);
    });
    this.watch.observe(this.canvas);
    this.measure.observe(this.canvas);
    document.addEventListener("visibilitychange", this.wake);
    this.canvas.addEventListener("pointermove", this.touch);
    this.canvas.addEventListener("pointerleave", this.leave);
  }

  private touch = (e: PointerEvent) => {
    const r = this.canvas.getBoundingClientRect();
    const a = r.width / r.height;
    this.hand = [
      (((e.clientX - r.left) / r.width) * 2 - 1) * a,
      1 - ((e.clientY - r.top) / r.height) * 2,
    ];
    this.touching = true;
  };

  private leave = () => {
    this.touching = false;
  };

  private wake = () => {
    if (this.over || this.raf || !this.inView || document.hidden) return;
    this.last = 0;
    this.raf = requestAnimationFrame(this.tick);
  };

  private blank(): WebGLTexture {
    const { gl } = this;
    const t = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, t);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(4));
    this.edges(gl.LINEAR);
    return t;
  }

  private edges(filter: number, small = filter) {
    const { gl } = this;
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, small);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  }

  private load(texture: WebGLTexture, source: TexImageSource) {
    const { gl } = this;
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, source);
  }

  private fit() {
    const { gl, canvas } = this;
    const w = canvas.clientWidth;
    const h = canvas.clientHeight;
    if (this.over || w < 8 || h < 8) return;
    const scale = Math.min(window.devicePixelRatio || 1, 2) * this.sharp;
    const view: [number, number] = [Math.round(w * scale), Math.round(h * scale)];
    if (view[0] === this.view[0] && view[1] === this.view[1]) return;
    const shape = Math.abs(w / h - this.box[0] / (this.box[1] || 1)) > 0.02;
    const [oldW, oldH] = this.view;
    this.view = view;
    this.box = [w, h];
    canvas.width = view[0];
    canvas.height = view[1];
    const cell = Math.max(CELL, Math.sqrt((w * h) / MOST));
    this.grid = [Math.round(w / cell), Math.round(h / cell)];
    if (shape || !this.born) this.placeWords(w / h);
    if (shape && this.shown) this.load(this.image, this.fitted(this.shown));
    const old = [...this.sheets, this.bloom];
    const format = this.deep ? gl.RGBA16F : gl.RGBA8;
    this.sheets = [this.sheet(view, format), this.sheet(view, format)];
    const latest = (this.frame + 1) % 2;
    const trail = old[latest];
    if (trail) {
      const half = (oldW * view[1]) / oldH / 2;
      const [left, right] = [Math.round(view[0] / 2 - half), Math.round(view[0] / 2 + half)];
      gl.bindFramebuffer(gl.READ_FRAMEBUFFER, trail.frame);
      gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, this.sheets[latest].frame);
      gl.blitFramebuffer(
        ...([0, 0, oldW, oldH, left, 0, right, view[1]] as const),
        gl.COLOR_BUFFER_BIT,
        gl.LINEAR,
      );
    }
    for (const s of old) {
      if (!s) continue;
      gl.deleteTexture(s.texture);
      gl.deleteFramebuffer(s.frame);
    }
    this.bloom = this.sheet([Math.ceil(view[0] / 4), Math.ceil(view[1] / 4)], gl.RGBA8);
    this.wake();
  }

  private sheet([w, h]: [number, number], format: number): Sheet {
    const { gl } = this;
    const texture = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.texStorage2D(gl.TEXTURE_2D, Math.floor(Math.log2(Math.max(w, h))) + 1, format, w, h);
    this.edges(gl.LINEAR, gl.LINEAR_MIPMAP_LINEAR);
    const frame = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, frame);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, texture, 0);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    return { texture, frame };
  }

  private placeWords(aspect: number) {
    const { gl } = this;
    const count = this.grid[0] * this.grid[1];
    const side = Math.ceil(Math.sqrt(count));
    gl.bindTexture(gl.TEXTURE_2D, this.spots);
    gl.texImage2D(
      gl.TEXTURE_2D,
      0,
      gl.RG32F,
      side,
      side,
      0,
      gl.RG,
      gl.FLOAT,
      wordSpots(this.text, aspect, count),
    );
    this.edges(gl.NEAREST);
  }

  progress(share: number | undefined, writing: boolean) {
    this.writing = writing;
    this.known = share !== undefined;
    this.share = share ?? 0;
  }

  async show(preview: string) {
    const picture = new Image();
    picture.src = preview;
    try {
      await picture.decode();
    } catch {
      return;
    }
    if (this.over || this.ending) return;
    this.load(this.sketch, picture);
    this.hasSketch = true;
  }

  private fitted(source: TexImageSource): HTMLCanvasElement {
    const canvas = document.createElement("canvas");
    [canvas.width, canvas.height] = this.view;
    const [w, h] =
      source instanceof HTMLVideoElement
        ? [source.videoWidth, source.videoHeight]
        : source instanceof HTMLImageElement
          ? [source.naturalWidth, source.naturalHeight]
          : this.view;
    const grow = Math.max(canvas.width / w, canvas.height / h);
    canvas
      .getContext("2d")
      ?.drawImage(
        source as CanvasImageSource,
        (canvas.width - w * grow) / 2,
        (canvas.height - h * grow) / 2,
        w * grow,
        h * grow,
      );
    return canvas;
  }

  reveal(source: TexImageSource | null): Promise<void> {
    if (source && !this.over) {
      try {
        this.load(this.image, this.fitted(source));
        this.shown = source;
      } catch {
        source = null;
      }
    }
    return new Promise((resolve) => {
      if (this.over || !this.inView || document.hidden) {
        resolve();
        return;
      }
      this.ending = { at: performance.now(), image: !!source, done: resolve };
      setTimeout(resolve, PULL_MS + FORM_MS + 1_500);
      this.wake();
    });
  }

  private tick = (now: number) => {
    this.raf = 0;
    if (this.over || !this.inView || document.hidden) return;
    const dt = this.last ? Math.min((now - this.last) / 1000, 0.06) : 1 / 60;
    this.pace(this.last ? now - this.last : 16);
    this.last = now;
    if (!this.born) this.born = now;
    const age = now - this.born;
    this.draw(now, age, dt);
    if (!this.over) this.raf = requestAnimationFrame(this.tick);
  };

  private pace(ms: number) {
    this.slow = this.slow * 0.94 + ms * 0.06;
    if (this.slow > 30 && this.sharp > 0.5 && !this.ending && this.frame % 45 === 44) {
      this.sharp = Math.max(0.5, this.sharp * 0.75);
      this.slow = 16;
      this.fit();
    }
  }

  private draw(now: number, age: number, dt: number) {
    const { gl, ending, bloom } = this;
    if (!bloom) return;
    this.frame += 1;
    const speaking = !ending && (this.writing || age < WORDS_MS);
    this.words = toward(this.words, speaking ? 1 : 0, speaking ? 2.6 : 1.7, dt);
    const order = speaking || !this.known ? 0 : this.share * (this.hasSketch ? 0.96 : 0.5);
    this.order = toward(this.order, order, 1.9, dt);
    this.seen = toward(this.seen, this.hasSketch ? 1 : 0, 2.4, dt);
    this.push = toward(this.push, this.touching ? 1 : 0, 5, dt);
    const since = ending ? now - ending.at : 0;
    const pull = ending ? Math.min(since / PULL_MS, 1) : 0;
    const form = ending ? Math.min(Math.max(since - PULL_MS, 0) / FORM_MS, 1) : 0;
    const ring = ending ? Math.min(Math.max(since - PULL_MS + 40, 0) / RING_MS, 1) : 0;
    this.time += dt * (0.55 + pull * 2.2 + (this.known ? 0.12 : 0));

    const [from, to] = [this.sheets[this.frame % 2], this.sheets[(this.frame + 1) % 2]];
    const [w, h] = this.view;
    gl.bindVertexArray(this.none);
    gl.viewport(0, 0, w, h);
    gl.bindFramebuffer(gl.FRAMEBUFFER, to.frame);
    gl.disable(gl.BLEND);
    engage(gl, this.fade);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, from.texture);
    gl.uniform1i(this.fade.at("uTrail"), 0);
    const keep = (0.9 - 0.2 * this.words) * (1 - Math.min(form * 1.6, 1));
    gl.uniform1f(this.fade.at("uKeep"), keep ** (dt * 60));
    gl.drawArrays(gl.TRIANGLES, 0, 3);

    const c = this.cloth;
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    engage(gl, c);
    for (const [i, t, name] of [
      [0, this.spots, "uSpots"],
      [1, this.sketch, "uSketch"],
      [2, this.image, "uImage"],
    ] as const) {
      gl.activeTexture(gl.TEXTURE0 + i);
      gl.bindTexture(gl.TEXTURE_2D, t);
      gl.uniform1i(c.at(name), i);
    }
    const scale = w / this.box[0];
    gl.uniform2f(c.at("uGrid"), ...this.grid);
    gl.uniform2f(c.at("uView"), w, h);
    gl.uniform1f(c.at("uTime"), this.time);
    gl.uniform1f(c.at("uWords"), this.words);
    gl.uniform1f(c.at("uOrder"), this.order);
    gl.uniform1f(c.at("uPull"), pull);
    gl.uniform1f(c.at("uForm"), form);
    gl.uniform1f(c.at("uSeen"), this.seen);
    gl.uniform1f(c.at("uHas"), ending?.image ? 1 : 0);
    gl.uniform1f(c.at("uSpark"), SPARK);
    gl.uniform1f(c.at("uDot"), DOT * scale);
    gl.uniform2f(c.at("uHand"), ...this.hand);
    gl.uniform1f(c.at("uPush"), this.push);
    gl.uniform3f(c.at("uC1"), ...this.colors.c1);
    gl.uniform3f(c.at("uC2"), ...this.colors.c2);
    gl.uniform3f(c.at("uC3"), ...this.colors.c3);
    gl.drawArrays(gl.POINTS, 0, this.grid[0] * this.grid[1]);

    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, to.texture);
    gl.generateMipmap(gl.TEXTURE_2D);
    gl.disable(gl.BLEND);
    gl.bindFramebuffer(gl.FRAMEBUFFER, bloom.frame);
    gl.viewport(0, 0, Math.ceil(w / 4), Math.ceil(h / 4));
    engage(gl, this.glow);
    gl.uniform1i(this.glow.at("uTrail"), 0);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, bloom.texture);
    gl.generateMipmap(gl.TEXTURE_2D);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, w, h);
    const f = this.finish;
    engage(gl, f);
    gl.uniform1i(f.at("uTrail"), 0);
    gl.uniform1i(f.at("uGlow"), 1);
    gl.uniform2f(f.at("uView"), w, h);
    gl.uniform3f(f.at("uC1"), ...this.colors.c1);
    gl.uniform3f(f.at("uC2"), ...this.colors.c2);
    gl.uniform1f(f.at("uForm"), form);
    gl.uniform1f(f.at("uRing"), ring < 1 ? ring : 0);
    gl.uniform1f(f.at("uBloom"), 0.9 - 0.45 * this.words + pull * 0.4);
    gl.drawArrays(gl.TRIANGLES, 0, 3);

    if (this.frame % 3 === 0) {
      const pen = this.halo.getContext("2d");
      pen?.clearRect(0, 0, 32, 32);
      pen?.drawImage(this.canvas, 0, 0, 32, 32);
    }
    if (ending && form >= 1) ending.done();
  }

  end() {
    if (this.over) return;
    this.over = true;
    this.shown = null;
    cancelAnimationFrame(this.raf);
    clearTimeout(this.away);
    clearTimeout(this.resize);
    this.watch.disconnect();
    this.measure.disconnect();
    document.removeEventListener("visibilitychange", this.wake);
    this.ending?.done();
    this.canvas.remove();
    this.halo.remove();
    this.gl.getExtension("WEBGL_lose_context")?.loseContext();
  }
}

const forges = new Map<string, { forge: Forge; users: number }>();

export const hasForge = (id: string) => forges.has(id);

export function takeForge(id: string, make?: () => Forge): Forge | null {
  let held = forges.get(id);
  if (!held && make) {
    try {
      held = { forge: make(), users: 0 };
      forges.set(id, held);
    } catch (e) {
      console.warn("the image effect can't run here", e);
    }
  }
  if (!held) return null;
  held.users += 1;
  return held.forge;
}

export function leaveForge(id: string) {
  const held = forges.get(id);
  if (!held) return;
  held.users -= 1;
  setTimeout(() => {
    if (held.users > 0 || forges.get(id) !== held) return;
    forges.delete(id);
    held.forge.end();
  }, 400);
}
