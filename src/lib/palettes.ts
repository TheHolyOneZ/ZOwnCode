export type PaletteId = "iris" | "ocean" | "borealis" | "rose" | "ember" | "graphite";

type Rgb = [number, number, number];

export interface Palette {
  label: string;
  hue: number;
  sat: number;
  dark: [string, string, string];
  dawn: [string, string, string];
  aurora: [Rgb, Rgb];
  alert: [Rgb, Rgb];
  orb: [string, string, string];
}

export const PALETTES: Record<PaletteId, Palette> = {
  iris: {
    label: "Iris",
    hue: 290,
    sat: 1.0,
    dark: ["#a585ff", "#8b63ff", "#62e3e8"],
    dawn: ["#6a45e6", "#5b36d8", "#0b8f9c"],
    orb: ["#9c43fe", "#4cc2e9", "#101499"],
    aurora: [
      [124, 92, 255],
      [56, 205, 214],
    ],
    alert: [
      [226, 120, 70],
      [244, 190, 100],
    ],
  },
  ocean: {
    label: "Ocean",
    hue: 252,
    sat: 1.0,
    dark: ["#57a8ff", "#3082f6", "#6ae6d3"],
    dawn: ["#005ccc", "#0045be", "#00847e"],
    orb: ["#0c84fa", "#3adfd7", "#002277"],
    aurora: [
      [50, 110, 255],
      [30, 205, 195],
    ],
    alert: [
      [226, 120, 70],
      [244, 190, 100],
    ],
  },
  borealis: {
    label: "Borealis",
    hue: 165,
    sat: 0.85,
    dark: ["#58da98", "#00bc7b", "#63d6f1"],
    dawn: ["#007f4e", "#006d41", "#007494"],
    orb: ["#33cc7d", "#43cae7", "#00403d"],
    aurora: [
      [40, 205, 130],
      [60, 160, 245],
    ],
    alert: [
      [226, 120, 70],
      [244, 190, 100],
    ],
  },
  rose: {
    label: "Rose",
    hue: 352,
    sat: 0.9,
    dark: ["#fa7fb3", "#ec468f", "#c3a5f9"],
    dawn: ["#c1216e", "#b00059", "#724aab"],
    orb: ["#fa3392", "#b48df4", "#50004e"],
    aurora: [
      [235, 80, 160],
      [140, 110, 255],
    ],
    alert: [
      [240, 140, 70],
      [250, 200, 110],
    ],
  },
  ember: {
    label: "Ember",
    hue: 48,
    sat: 0.8,
    dark: ["#fda258", "#f27636", "#f5d073"],
    dawn: ["#b14c00", "#a33200", "#996b00"],
    orb: ["#fb6c2b", "#f8c655", "#620b05"],
    aurora: [
      [240, 110, 60],
      [250, 190, 90],
    ],
    alert: [
      [220, 60, 130],
      [250, 110, 170],
    ],
  },
  graphite: {
    label: "Graphite",
    hue: 265,
    sat: 0.25,
    dark: ["#bec8dc", "#9aa5bb", "#d1e1e9"],
    dawn: ["#404858", "#2e3545", "#4d616b"],
    orb: ["#a2aec8", "#cbdae2", "#222938"],
    aurora: [
      [125, 130, 160],
      [95, 112, 138],
    ],
    alert: [
      [226, 120, 70],
      [244, 190, 100],
    ],
  },
};

export const PALETTE_IDS = Object.keys(PALETTES) as PaletteId[];

export const accents = (p: Palette, theme: "nocturne" | "dawn") =>
  theme === "dawn" ? p.dawn : p.dark;

export function applyPalette(p: Palette, theme: "nocturne" | "dawn") {
  const root = document.documentElement.style;
  const [iris, strong] = accents(p, theme);
  root.setProperty("--hue", String(p.hue));
  root.setProperty("--sat", String(p.sat));
  root.setProperty("--iris", iris);
  root.setProperty("--iris-strong", strong);
}
