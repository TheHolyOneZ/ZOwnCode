export type Rgb = [number, number, number];

export function rgbOf(hex: string): Rgb {
  const h = hex.replace("#", "");
  const full = h.length === 3 ? [...h].map((c) => c + c).join("") : h;
  const n = Number.parseInt(full.slice(0, 6), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

export const hexOf = (c: Rgb) =>
  `#${c
    .map((v) =>
      Math.max(0, Math.min(255, Math.round(v)))
        .toString(16)
        .padStart(2, "0"),
    )
    .join("")}`;

export const isHex = (s: unknown): s is string =>
  typeof s === "string" && /^#[0-9a-f]{6}$/i.test(s);

const linear = (v: number) => {
  const s = v / 255;
  return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
};
const gamma = (v: number) =>
  255 * (v <= 0.0031308 ? 12.92 * v : 1.055 * Math.max(0, v) ** (1 / 2.4) - 0.055);

function lab(hex: string): Rgb {
  const [r, g, b] = rgbOf(hex).map(linear);
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  ];
}

function fromLab([L, a, b]: Rgb): string {
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return hexOf([
    gamma(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s),
    gamma(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
    gamma(-0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s),
  ]);
}

export function mix(a: string, b: string, share: number): string {
  const [x, y] = [lab(a), lab(b)];
  return fromLab(x.map((v, i) => v + (y[i] - v) * share) as Rgb);
}

export function luminance(hex: string): number {
  const [r, g, b] = rgbOf(hex).map(linear);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

export function contrast(a: string, b: string): number {
  const [x, y] = [luminance(a), luminance(b)];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

export function readable(color: string, on: string, least: number): string {
  if (contrast(color, on) >= least) return color;
  const to = luminance(on) > 0.18 ? "#000000" : "#ffffff";
  for (let share = 0.04; share < 1; share += 0.04) {
    const next = mix(color, to, share);
    if (contrast(next, on) >= least) return next;
  }
  return to;
}

export type Hsv = [hue: number, saturation: number, value: number];

export function hsvOf(hex: string): Hsv {
  const [r, g, b] = rgbOf(hex).map((v) => v / 255);
  const top = Math.max(r, g, b);
  const span = top - Math.min(r, g, b);
  const turn =
    span === 0
      ? 0
      : top === r
        ? ((g - b) / span + 6) % 6
        : top === g
          ? (b - r) / span + 2
          : (r - g) / span + 4;
  return [turn * 60, top === 0 ? 0 : span / top, top];
}

export function fromHsv([h, s, v]: Hsv): string {
  const at = (n: number) => {
    const k = (n + h / 60) % 6;
    return 255 * (v - v * s * Math.max(0, Math.min(k, 4 - k, 1)));
  };
  return hexOf([at(5), at(3), at(1)]);
}
