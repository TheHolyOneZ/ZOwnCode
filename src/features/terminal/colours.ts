import type { ITheme } from "@xterm/xterm";
import { mix } from "@/lib/colorMath";
import { anyTheme, type Theme } from "@/lib/themes";

export const schemeOf = (scheme: string, app: Theme): Theme =>
  (scheme === "app" ? undefined : anyTheme(scheme)) ?? app;

export function coloursOf(t: Theme, seeThrough = false): ITheme {
  const { bright, ...ansi } = t.ansi;
  const [bBlack, bRed, bGreen, bYellow, bBlue, bMagenta, bCyan, bWhite] = bright;
  return {
    ...ansi,
    brightBlack: bBlack,
    brightRed: bRed,
    brightGreen: bGreen,
    brightYellow: bYellow,
    brightBlue: bBlue,
    brightMagenta: bMagenta,
    brightCyan: bCyan,
    brightWhite: bWhite,
    background: seeThrough ? `${t.bg}00` : t.bg,
    foreground: t.fg,
    cursor: t.accent,
    cursorAccent: t.bg,
    selectionBackground: mix(t.bg, t.accent, 0.42),
    selectionInactiveBackground: mix(t.bg, t.accent, 0.24),
    scrollbarSliderBackground: `${t.fg}22`,
    scrollbarSliderHoverBackground: `${t.fg}3a`,
    scrollbarSliderActiveBackground: `${t.fg}50`,
    overviewRulerBorder: "#00000000",
  };
}

export const matchesOf = (t: Theme) => ({
  matchBackground: mix(t.bg, t.ansi.yellow, 0.34),
  matchOverviewRuler: t.ansi.yellow,
  activeMatchBackground: mix(t.bg, t.ansi.yellow, 0.62),
  activeMatchColorOverviewRuler: t.accent,
});
