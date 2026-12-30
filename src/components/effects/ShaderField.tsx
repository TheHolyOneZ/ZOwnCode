import { useEffect, useRef, useState } from "react";
import { beatTime, cancelBeat, requestBeat } from "@/lib/calm";
import type { Rgb } from "@/lib/colorMath";
import { type Drift, drifted, FIRST } from "@/lib/ease";

export type FieldKind = "stars" | "waves" | "mesh" | "horizon" | "rain";

const VERTEX = `#version 300 es
const vec2 corners[3] = vec2[3](vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
void main() { gl_Position = vec4(corners[gl_VertexID], 0.0, 1.0); }`;

const HEAD = `#version 300 es
precision highp float;
uniform vec2 uSize;
uniform float uTime;
uniform float uGlow;
uniform vec3 uA;
uniform vec3 uB;
out vec4 outColor;

float hash(vec2 p) {
  p = fract(p * vec2(123.34, 456.21));
  p += dot(p, p + 45.32);
  return fract(p.x * p.y);
}
float noise(vec2 p) {
  vec2 i = floor(p);
  vec2 f = fract(p);
  vec2 u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
  return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x),
             mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x), u.y);
}
float fbm(vec2 p) {
  float v = 0.0;
  float a = 0.5;
  for (int i = 0; i < 4; i++) {
    v += a * noise(p);
    p = mat2(0.8, 0.6, -0.6, 0.8) * p * 2.03 + 17.1;
    a *= 0.5;
  }
  return v;
}
void give(vec3 color, float a) {
  a = clamp(a * uGlow, 0.0, 1.0);
  outColor = vec4(color * a, a);
}
`;

const BODY: Record<FieldKind, string> = {
  stars: `
vec2 star(vec2 uv, float scale, float seed) {
  vec2 p = uv * scale;
  vec2 cell = floor(p);
  float h = hash(cell + seed);
  if (h < 0.72) return vec2(0.0);
  vec2 at = 0.25 + 0.5 * vec2(hash(cell + seed + 3.1), hash(cell + seed + 7.7));
  float d = length(fract(p) - at);
  float size = mix(0.018, 0.055, hash(cell + seed + 11.0));
  float beat = 0.6 + 0.4 * sin(uTime * (0.8 + 2.4 * h) + h * 60.0);
  float light = smoothstep(size, 0.0, d) + 0.22 * smoothstep(size * 5.0, 0.0, d);
  return vec2(light * beat, hash(cell + seed + 19.0));
}
void main() {
  vec2 uv = (gl_FragCoord.xy - 0.5 * uSize) / uSize.y;
  vec2 drift = vec2(uTime * 0.012, uTime * 0.004);
  float cloud = fbm(uv * 1.5 + drift * 2.0 + fbm(uv * 2.2 - drift));
  float veil = smoothstep(0.42, 0.95, cloud);
  vec3 color = mix(uA, uB, smoothstep(0.3, 0.75, fbm(uv * 1.1 - drift + 9.0)));
  float a = veil * 0.34;
  vec3 sum = color * a;
  for (int i = 0; i < 3; i++) {
    float n = float(i);
    vec2 s = star(uv + drift * (1.0 + n * 1.3), 9.0 + n * 8.0, n * 31.0);
    float light = min(1.0, s.x * (1.25 - n * 0.3));
    sum += mix(mix(uA, vec3(1.0), 0.72), mix(uB, vec3(1.0), 0.6), s.y) * light;
    a += light;
  }
  give(sum / max(a, 0.001), a);
}`,
  waves: `
void main() {
  vec2 uv = gl_FragCoord.xy / uSize.y;
  float t = uTime * 0.035;
  float h = fbm(uv * 1.35 + vec2(t, -t * 0.6) + 0.55 * fbm(uv * 1.1 - t));
  float rows = h * 17.0;
  float w = fwidth(rows);
  float line = 1.0 - smoothstep(w * 0.5, w * 1.7, abs(fract(rows) - 0.5));
  float strong = step(0.5, fract(floor(rows) / 4.0 + 0.01)) * 0.4 + 0.45;
  float fade = smoothstep(0.0, 0.5, uv.y) * 0.65 + 0.35;
  vec3 color = mix(uA, uB, smoothstep(0.32, 0.68, h));
  give(color, line * strong * fade * 0.62 + smoothstep(0.45, 0.8, h) * 0.13);
}`,
  mesh: `
float blob(vec2 uv, vec2 at, float r) {
  float d = length(uv - at) / r;
  return exp(-d * d * 2.4);
}
void main() {
  vec2 uv = gl_FragCoord.xy / uSize.y;
  float wide = uSize.x / uSize.y;
  float t = uTime * 0.16;
  uv += 0.09 * vec2(fbm(uv * 1.6 + t * 0.35), fbm(uv * 1.6 - t * 0.3 + 5.0));
  float a = blob(uv, vec2(wide * (0.18 + 0.12 * sin(t)), 0.86 + 0.12 * cos(t * 0.8)), 0.62);
  float b = blob(uv, vec2(wide * (0.82 + 0.1 * cos(t * 0.7)), 0.7 + 0.18 * sin(t * 0.9)), 0.58);
  float c = blob(uv, vec2(wide * (0.5 + 0.22 * sin(t * 0.6 + 2.0)), 0.12 + 0.12 * sin(t)), 0.6);
  float d = blob(uv, vec2(wide * (0.3 + 0.2 * cos(t * 0.5 + 4.0)), 0.38 + 0.2 * sin(t * 0.7)), 0.42);
  vec3 mid = mix(uA, uB, 0.5);
  float sum = a + b + c + d;
  vec3 color = (uA * a + uB * b + mid * c + mix(uA, uB, 0.8) * d) / max(sum, 0.001);
  give(color, min(sum, 1.2) * 0.42);
}`,
  horizon: `
void main() {
  vec2 uv = gl_FragCoord.xy / uSize;
  float wide = uSize.x / uSize.y;
  float line = 0.44;
  float t = uTime * 0.26;
  float y = uv.y - line;
  float glow = exp(-abs(y) * 9.0);
  vec3 color = mix(uA, uB, smoothstep(-0.25, 0.4, y));
  float a = glow * 0.46;
  if (y < 0.0) {
    float depth = 0.16 / (-y + 0.012);
    vec2 grid = vec2((uv.x - 0.5) * wide * depth * 7.0, depth * 5.0 + t * 2.0);
    vec2 w = fwidth(grid);
    vec2 cell = abs(fract(grid) - 0.5);
    vec2 on = 1.0 - smoothstep(w * 0.6, w * 1.9, 0.5 - cell);
    float fade = smoothstep(0.0, 0.16, -y);
    float lines = max(on.x, on.y) * fade;
    a += lines * 0.5;
    color = mix(color, uA, lines * 0.6);
  } else {
    vec2 sun = vec2((uv.x - 0.5) * wide, y - 0.13);
    float disc = smoothstep(0.215, 0.205, length(sun));
    float cut = step(0.5, fract((y - 0.03) * 26.0 - t * 0.35)) * step(y, 0.15);
    float body = disc * (1.0 - cut);
    color = mix(color, mix(uA, uB, smoothstep(-0.02, 0.32, y)), body);
    a += body * 0.5;
    vec2 p = vec2(uv.x * wide, uv.y) * 34.0;
    float h = hash(floor(p));
    float s = step(0.965, h) * smoothstep(0.16, 0.0, length(fract(p) - 0.5));
    a += s * (0.4 + 0.4 * sin(uTime * 2.0 * h + h * 90.0)) * (1.0 - disc);
  }
  give(color, a);
}`,
  rain: `
void main() {
  vec2 uv = gl_FragCoord.xy / uSize.y;
  vec3 color = vec3(0.0);
  float a = 0.0;
  for (int i = 0; i < 3; i++) {
    float n = float(i);
    float cols = 26.0 + n * 21.0;
    float x = uv.x * cols + n * 13.7;
    float col = floor(x);
    float h = hash(vec2(col, n * 7.0));
    float len = 0.22 + 0.4 * hash(vec2(col, n + 40.0));
    float y = fract(uv.y * (0.62 + 0.3 * h) + uTime * (0.09 + 0.16 * h) + h * 11.0);
    float tail = smoothstep(len, 0.0, y) * smoothstep(0.0, 0.012, y);
    float width = smoothstep(0.5, 0.06, abs(fract(x) - 0.5) * (2.4 + n * 1.4));
    float light = tail * width * step(0.42, h) * (0.62 - n * 0.15);
    color += mix(uA, uB, hash(vec2(col, 3.0 + n))) * light;
    a += light;
  }
  float haze = smoothstep(0.2, 1.1, uv.y) * 0.16 * (0.7 + 0.3 * noise(vec2(uv.x * 1.6 + uTime * 0.05, 1.0)));
  color += uA * haze;
  a += haze;
  give(color / max(a, 0.001), a * 0.8);
}`,
};

function link(gl: WebGL2RenderingContext, kind: FieldKind): WebGLProgram | null {
  const program = gl.createProgram();
  for (const [type, source] of [
    [gl.VERTEX_SHADER, VERTEX],
    [gl.FRAGMENT_SHADER, HEAD + BODY[kind]],
  ] as const) {
    const shader = gl.createShader(type);
    if (!shader) return null;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
      console.error(`background ${kind}: ${gl.getShaderInfoLog(shader)}`);
      return null;
    }
    gl.attachShader(program, shader);
    gl.deleteShader(shader);
  }
  gl.linkProgram(program);
  return gl.getProgramParameter(program, gl.LINK_STATUS) ? program : null;
}

const SHARP: Record<FieldKind, number> = {
  stars: 1,
  waves: 1,
  horizon: 1,
  rain: 0.75,
  mesh: 0.3,
};

export function ShaderField({
  kind,
  a,
  b,
  speed,
  glow,
}: {
  kind: FieldKind;
  a: Rgb;
  b: Rgb;
  speed: number;
  glow: number;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const now = useRef({ a, b, speed, glow });
  now.current = { a, b, speed, glow };
  const wake = useRef<() => void>(() => {});
  const [round, setRound] = useState(0);

  useEffect(() => wake.current());

  // biome-ignore lint/correctness/useExhaustiveDependencies: a lost picture is set up again
  useEffect(() => {
    const el = canvas.current;
    const gl = el?.getContext("webgl2", {
      alpha: true,
      premultipliedAlpha: true,
      antialias: false,
      depth: false,
      stencil: false,
    });
    const program = gl && link(gl, kind);
    if (!el || !gl || !program) return;
    const at = (name: string) => gl.getUniformLocation(program, name);
    const u = {
      size: at("uSize"),
      time: at("uTime"),
      glow: at("uGlow"),
      a: at("uA"),
      b: at("uB"),
    };
    const vao = gl.createVertexArray();
    let raf = 0;
    let last = 0;
    let drift: Drift = { time: FIRST, shown: 1 };
    let gone = false;

    const draw = (stamp: number) => {
      raf = 0;
      if (gone) return;
      const s = now.current;
      const dt = Math.min(0.15, Math.max(0, (stamp - last) / 1000));
      last = stamp;
      drift = drifted(drift, dt, s.speed * 2);
      gl.viewport(0, 0, el.width, el.height);
      // biome-ignore lint/correctness/useHookAtTopLevel: a WebGL call, not a hook
      gl.useProgram(program);
      gl.bindVertexArray(vao);
      gl.uniform2f(u.size, el.width, el.height);
      gl.uniform1f(u.time, drift.time);
      gl.uniform1f(u.glow, s.glow * drift.shown);
      gl.uniform3f(u.a, s.a[0] / 255, s.a[1] / 255, s.a[2] / 255);
      gl.uniform3f(u.b, s.b[0] / 255, s.b[1] / 255, s.b[2] / 255);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      if (s.speed > 0 && document.visibilityState === "visible") raf = requestBeat(draw);
    };
    const start = () => {
      if (raf || gone) return;
      last = beatTime();
      raf = requestBeat(draw);
    };
    const resize = () => {
      const scale = Math.min(window.devicePixelRatio || 1, 1.5) * SHARP[kind];
      el.width = Math.max(1, Math.round(el.clientWidth * scale));
      el.height = Math.max(1, Math.round(el.clientHeight * scale));
      start();
    };
    const onLost = (e: Event) => {
      e.preventDefault();
      gone = true;
    };
    const onBack = () => setRound((n) => n + 1);
    const sizes = new ResizeObserver(resize);
    sizes.observe(el);
    el.addEventListener("webglcontextlost", onLost);
    el.addEventListener("webglcontextrestored", onBack);
    document.addEventListener("visibilitychange", start);
    wake.current = start;
    resize();
    return () => {
      gone = true;
      cancelBeat(raf);
      sizes.disconnect();
      el.removeEventListener("webglcontextlost", onLost);
      el.removeEventListener("webglcontextrestored", onBack);
      document.removeEventListener("visibilitychange", start);
      wake.current = () => {};
      gl.deleteProgram(program);
      gl.deleteVertexArray(vao);
    };
  }, [kind, round]);

  return <canvas key={kind} ref={canvas} className="absolute inset-0 size-full" />;
}
