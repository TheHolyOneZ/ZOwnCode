import { contrast, isHex, mix, type Rgb, readable, rgbOf } from "./colorMath";

export type ThemeKind = "nocturne" | "dawn";

export interface Ansi {
  black: string;
  red: string;
  green: string;
  yellow: string;
  blue: string;
  magenta: string;
  cyan: string;
  white: string;
  bright: [string, string, string, string, string, string, string, string];
}

export interface Theme {
  id: string;
  label: string;
  kind: ThemeKind;
  bg: string;
  fg: string;
  accent: string;
  strong: string;
  second: string;
  aurora: [Rgb, Rgb];
  alert: [Rgb, Rgb];
  orb: [string, string, string];
  ansi: Ansi;
  hue?: number;
  sat?: number;
  tokens: Record<string, string>;
}

interface Own {
  id: string;
  label: string;
  hue: number;
  sat: number;
  dark: [string, string, string];
  dawn: [string, string, string];
  aurora: [Rgb, Rgb];
  alert?: [Rgb, Rgb];
  orb: [string, string, string];
  grounds: [string, string];
}

const ALERT: [Rgb, Rgb] = [
  [226, 120, 70],
  [244, 190, 100],
];

const OWN: Own[] = [
  {
    id: "iris",
    label: "Iris",
    hue: 290,
    sat: 1,
    dark: ["#a585ff", "#8b63ff", "#62e3e8"],
    dawn: ["#6a45e6", "#5b36d8", "#0b8f9c"],
    orb: ["#9c43fe", "#4cc2e9", "#101499"],
    aurora: [
      [124, 92, 255],
      [56, 205, 214],
    ],
    grounds: ["#141318", "#fcfcfd"],
  },
  {
    id: "ocean",
    label: "Ocean",
    hue: 252,
    sat: 1,
    dark: ["#57a8ff", "#3082f6", "#6ae6d3"],
    dawn: ["#005ccc", "#0045be", "#00847e"],
    orb: ["#0c84fa", "#3adfd7", "#002277"],
    aurora: [
      [50, 110, 255],
      [30, 205, 195],
    ],
    grounds: ["#111419", "#fcfcfd"],
  },
  {
    id: "borealis",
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
    grounds: ["#111513", "#fbfdfc"],
  },
  {
    id: "rose",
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
    grounds: ["#171315", "#fdfbfc"],
  },
  {
    id: "ember",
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
    grounds: ["#161311", "#fdfcfb"],
  },
  {
    id: "graphite",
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
    grounds: ["#131416", "#fcfcfc"],
  },
];

const NIGHT: Ansi = {
  black: "#1d1a2b",
  red: "#ff7a90",
  green: "#5ee8a9",
  yellow: "#f4c56a",
  blue: "#7aa7ff",
  magenta: "#c79bff",
  cyan: "#62e3e8",
  white: "#d9d5ef",
  bright: ["#6f6a8c", "#ff9dad", "#8df3c6", "#ffd98f", "#a3c2ff", "#dcbfff", "#97f0f3", "#ffffff"],
};

const DAY: Ansi = {
  black: "#2a2540",
  red: "#c22d49",
  green: "#0b7d55",
  yellow: "#8f5a0c",
  blue: "#2a58c9",
  magenta: "#7a3bd0",
  cyan: "#0a7f8b",
  white: "#6d6886",
  bright: ["#7b769a", "#d64560", "#12976a", "#a86a12", "#3f6fe0", "#8f52e4", "#0f97a5", "#1b1730"],
};

function own(o: Own, kind: ThemeKind): Theme {
  const dark = kind === "nocturne";
  const [accent, strong, second] = dark ? o.dark : o.dawn;
  return {
    id: dark ? o.id : `${o.id}-light`,
    label: dark ? o.label : `${o.label} Light`,
    kind,
    bg: o.grounds[dark ? 0 : 1],
    fg: dark ? "#f0eff4" : "#211f2b",
    accent,
    strong,
    second,
    aurora: o.aurora,
    alert: o.alert ?? ALERT,
    orb: o.orb,
    ansi: dark ? NIGHT : DAY,
    hue: o.hue,
    sat: o.sat,
    tokens: {},
  };
}

type Colours = [
  red: string,
  green: string,
  yellow: string,
  blue: string,
  magenta: string,
  cyan: string,
];

const triplet = (hex: string) => rgbOf(hex).join(" ");
const alpha = (hex: string, a: number) => `rgb(${triplet(hex)} / ${a})`;

function made(
  id: string,
  label: string,
  kind: ThemeKind,
  [bg, fg]: [string, string],
  [accentIn, second]: [string, string],
  [red, green, yellow, blue, magenta, cyan]: Colours,
): Theme {
  const dark = kind === "nocturne";
  const away = dark ? "#000000" : "#ffffff";
  const up = (share: number) => mix(bg, fg, share);
  const text = (c: string, least = 4.6) => readable(c, up(dark ? 0.05 : 0.035), least);
  const accent = text(accentIn);
  const strong = mix(accent, dark ? bg : "#000000", dark ? 0.16 : 0.14);
  const onAccent =
    contrast("#ffffff", accent) >= contrast("#0b0a10", accent)
      ? "#ffffff"
      : mix(bg, "#000000", 0.6);
  const under = dark ? mix(bg, "#000000", 0.3) : up(0.09);
  const soft = [0.16, 0.34, 0.46].map((s) => mix(fg, bg, s));
  const tokens: Record<string, string> = {
    "--bg": under,
    "--desk": bg,
    "--surface-1": bg,
    "--surface-2": up(dark ? 0.05 : 0.035),
    "--surface-3": up(dark ? 0.09 : 0.07),
    "--surface-4": up(dark ? 0.14 : 0.11),
    "--float": dark ? up(0.065) : mix(bg, "#ffffff", 0.6),
    "--well": dark ? mix(bg, "#000000", 0.18) : up(0.03),
    "--glass": alpha(fg, dark ? 0.045 : 0.05),
    "--glass-2": alpha(fg, dark ? 0.085 : 0.085),
    "--fg": fg,
    "--fg-2": text(soft[0], 7),
    "--fg-3": text(soft[1], 5.4),
    "--fg-4": text(soft[2], 4.5),
    "--line": alpha(fg, dark ? 0.085 : 0.11),
    "--line-2": alpha(fg, dark ? 0.14 : 0.17),
    "--line-3": alpha(fg, dark ? 0.22 : 0.27),
    "--mint": text(green),
    "--amber": text(yellow),
    "--rose": text(red),
    "--on-accent": onAccent,
    "--scrim-rgb": triplet(dark ? mix(bg, "#000000", 0.62) : under),
    "--shade-rgb": triplet(mix(bg, away, dark ? 0.7 : 0.55)),
    "--ink-strong": mix(fg, dark ? "#ffffff" : "#000000", 0.5),
    "--code-comment": text(soft[2], 4.2),
    "--code-keyword": text(magenta),
    "--code-quiet": text(soft[1], 5),
    "--code-string": text(green),
    "--code-value": text(yellow),
    "--code-call": text(blue),
    "--code-type": text(cyan),
  };
  const lift = (c: string) => mix(c, dark ? "#ffffff" : "#000000", dark ? 0.22 : 0.16);
  return {
    id,
    label,
    kind,
    bg,
    fg,
    accent,
    strong,
    second,
    aurora: [rgbOf(accentIn), rgbOf(second)],
    alert: [rgbOf(mix(red, yellow, 0.4)), rgbOf(yellow)],
    orb: [accentIn, second, mix(accentIn, "#000000", 0.62)],
    ansi: {
      black: dark ? up(0.1) : fg,
      red,
      green,
      yellow,
      blue,
      magenta,
      cyan,
      white: dark ? soft[0] : mix(fg, bg, 0.42),
      bright: [
        soft[2],
        lift(red),
        lift(green),
        lift(yellow),
        lift(blue),
        lift(magenta),
        lift(cyan),
        dark ? mix(fg, "#ffffff", 0.6) : mix(fg, "#000000", 0.4),
      ],
    },
    tokens,
  };
}

const night = (
  id: string,
  label: string,
  ground: [string, string],
  accents: [string, string],
  colours: Colours,
) => made(id, label, "nocturne", ground, accents, colours);

const day = (
  id: string,
  label: string,
  ground: [string, string],
  accents: [string, string],
  colours: Colours,
) => made(id, label, "dawn", ground, accents, colours);

export const THEMES: Theme[] = [
  ...OWN.map((o) => own(o, "nocturne")),
  night(
    "midnight",
    "Midnight",
    ["#000000", "#e6e7ee"],
    ["#8fb4ff", "#a98bff"],
    ["#ff6b7d", "#5fe3a1", "#f2c46d", "#7fb0ff", "#c79bff", "#6adbe6"],
  ),
  night(
    "tokyo",
    "Tokyo Night",
    ["#1a1b26", "#c8d1f5"],
    ["#7aa2f7", "#bb9af7"],
    ["#f7768e", "#9ece6a", "#e0af68", "#7aa2f7", "#bb9af7", "#7dcfff"],
  ),
  night(
    "mocha",
    "Catppuccin Mocha",
    ["#1e1e2e", "#cdd6f4"],
    ["#cba6f7", "#89b4fa"],
    ["#f38ba8", "#a6e3a1", "#f9e2af", "#89b4fa", "#f5c2e7", "#94e2d5"],
  ),
  night(
    "dracula",
    "Dracula",
    ["#282a36", "#f8f8f2"],
    ["#bd93f9", "#ff79c6"],
    ["#ff6e6e", "#50fa7b", "#f1fa8c", "#8be9fd", "#ff79c6", "#8be9fd"],
  ),
  night(
    "nord",
    "Nord",
    ["#2e3440", "#e5e9f0"],
    ["#88c0d0", "#81a1c1"],
    ["#d08088", "#a3be8c", "#ebcb8b", "#81a1c1", "#b48ead", "#8fbcbb"],
  ),
  night(
    "onedark",
    "One Dark",
    ["#282c34", "#d3d7de"],
    ["#61afef", "#c678dd"],
    ["#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd", "#56b6c2"],
  ),
  night(
    "gruvbox",
    "Gruvbox",
    ["#282828", "#ebdbb2"],
    ["#fe8019", "#fabd2f"],
    ["#fb4934", "#b8bb26", "#fabd2f", "#83a598", "#d3869b", "#8ec07c"],
  ),
  night(
    "monokai",
    "Monokai",
    ["#272822", "#f8f8f2"],
    ["#a6e22e", "#66d9ef"],
    ["#f92672", "#a6e22e", "#e6db74", "#66d9ef", "#f92672", "#66d9ef"],
  ),
  night(
    "rosepine",
    "Rosé Pine",
    ["#191724", "#e0def4"],
    ["#ebbcba", "#c4a7e7"],
    ["#eb6f92", "#95c5a5", "#f6c177", "#9ccfd8", "#c4a7e7", "#ebbcba"],
  ),
  night(
    "everforest",
    "Everforest",
    ["#272e33", "#dccfb4"],
    ["#a7c080", "#7fbbb3"],
    ["#e67e80", "#a7c080", "#dbbc7f", "#7fbbb3", "#d699b6", "#83c092"],
  ),
  night(
    "kanagawa",
    "Kanagawa",
    ["#1f1f28", "#dcd7ba"],
    ["#7e9cd8", "#e6c384"],
    ["#e46876", "#98bb6c", "#e6c384", "#7e9cd8", "#957fb8", "#7fb4ca"],
  ),
  night(
    "solarized",
    "Solarized",
    ["#002b36", "#c4d0cf"],
    ["#2aa198", "#268bd2"],
    ["#dc322f", "#859900", "#b58900", "#268bd2", "#d33682", "#2aa198"],
  ),
  night(
    "synthwave",
    "Synthwave",
    ["#241b2f", "#f4eeff"],
    ["#ff7edb", "#36f9f6"],
    ["#fe5c67", "#72f1b8", "#fede5d", "#36c6f9", "#ff7edb", "#36f9f6"],
  ),
  night(
    "deepsea",
    "Deep Sea",
    ["#07161c", "#d2e8ea"],
    ["#3fd0c9", "#4f8cff"],
    ["#ff7b7b", "#5fdca0", "#f0c674", "#6fb1ff", "#b79cff", "#3fd0c9"],
  ),
  night(
    "crimson",
    "Crimson",
    ["#180d10", "#f3e4e6"],
    ["#ff6474", "#ff9d5c"],
    ["#ff6474", "#8fd19e", "#ffb869", "#8fb3e8", "#f08ab4", "#8fd0c8"],
  ),
  night(
    "espresso",
    "Espresso",
    ["#1f1814", "#eaddd0"],
    ["#dfa268", "#c97b63"],
    ["#e5736b", "#a3b86c", "#e6b566", "#8fb0c4", "#c79ab8", "#8fc0ae"],
  ),
  night(
    "phosphor",
    "Phosphor",
    ["#080d09", "#c4f5bd"],
    ["#4dff88", "#b6ff5c"],
    ["#ff7b6b", "#4dff88", "#e4ff6b", "#6fe0c0", "#a5f0a0", "#7dffd0"],
  ),
  ...OWN.map((o) => own(o, "dawn")),
  day(
    "snow",
    "Snow",
    ["#ffffff", "#1f2328"],
    ["#0969da", "#8250df"],
    ["#cf222e", "#1a7f37", "#9a6700", "#0969da", "#8250df", "#1b7c83"],
  ),
  day(
    "paper",
    "Paper",
    ["#f7f2e8", "#3a332a"],
    ["#a4552a", "#5e7f4e"],
    ["#b03a2e", "#4f7a3a", "#94690f", "#2f6690", "#8a4a7d", "#2f7d78"],
  ),
  day(
    "latte",
    "Catppuccin Latte",
    ["#eff1f5", "#444760"],
    ["#8839ef", "#1e66f5"],
    ["#d20f39", "#40a02b", "#df8e1d", "#1e66f5", "#ea76cb", "#179299"],
  ),
  day(
    "rosedawn",
    "Rosé Pine Dawn",
    ["#faf4ed", "#4b4669"],
    ["#b4637a", "#907aa9"],
    ["#b4637a", "#5b8a72", "#ea9d34", "#286983", "#907aa9", "#56949f"],
  ),
  day(
    "gruvlight",
    "Gruvbox Light",
    ["#fbf1c7", "#3c3836"],
    ["#af3a03", "#b57614"],
    ["#9d0006", "#79740e", "#b57614", "#076678", "#8f3f71", "#427b58"],
  ),
  day(
    "sollight",
    "Solarized Light",
    ["#fdf6e3", "#435a62"],
    ["#268bd2", "#2aa198"],
    ["#dc322f", "#859900", "#b58900", "#268bd2", "#d33682", "#2aa198"],
  ),
  day(
    "meadow",
    "Meadow",
    ["#f2f7f2", "#22352b"],
    ["#17815a", "#2f7fa8"],
    ["#b8433f", "#1f7a45", "#8f6a10", "#2a6a9c", "#85509a", "#1c7f7a"],
  ),
  day(
    "blossom",
    "Blossom",
    ["#fdf3f6", "#43272f"],
    ["#c93b70", "#8f5bc4"],
    ["#c4314b", "#3f7d52", "#a0660f", "#3b66b5", "#a33d8f", "#2d7f8a"],
  ),
];

const BY_ID = new Map(THEMES.map((t) => [t.id, t]));

export const themeOf = (id: string | undefined, kind: ThemeKind): Theme => {
  const t = id ? BY_ID.get(id) : undefined;
  if (t?.kind === kind) return t;
  return BY_ID.get(kind === "dawn" ? "iris-light" : "iris") as Theme;
};

export const anyTheme = (id: string | undefined): Theme | undefined =>
  id ? BY_ID.get(id) : undefined;

export const ACCENTS = [
  "#a585ff",
  "#57a8ff",
  "#3fd0c9",
  "#58da98",
  "#c5d94a",
  "#f5c542",
  "#fda258",
  "#ff6474",
  "#fa7fb3",
  "#d58bff",
];

export function withAccent(theme: Theme, accent: string | null | undefined): Theme {
  if (!isHex(accent)) return theme;
  const dark = theme.kind === "nocturne";
  const own = readable(accent, theme.bg, 4.6);
  const second = mix(accent, theme.second, 0.55);
  return {
    ...theme,
    accent: own,
    strong: mix(own, "#000000", dark ? 0.12 : 0.14),
    second,
    aurora: [rgbOf(accent), rgbOf(second)],
    orb: [accent, second, mix(accent, "#000000", 0.62)],
    tokens: {
      ...theme.tokens,
      "--on-accent": contrast("#ffffff", own) >= contrast("#0b0a10", own) ? "#ffffff" : "#0f0b1a",
    },
  };
}

const TOKENS = [...new Set(THEMES.flatMap((t) => Object.keys(t.tokens)))];

export function applyTheme(theme: Theme) {
  const el = document.documentElement;
  el.dataset.theme = theme.kind;
  const { style } = el;
  style.setProperty("--iris", theme.accent);
  style.setProperty("--iris-strong", theme.strong);
  style.setProperty("--hue", String(theme.hue ?? 0));
  style.setProperty("--sat", String(theme.sat ?? 0));
  for (const name of TOKENS) {
    const value = theme.tokens[name];
    if (value) style.setProperty(name, value);
    else style.removeProperty(name);
  }
}
