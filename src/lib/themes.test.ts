import { describe, expect, it } from "vitest";
import { contrast, fromHsv, hexOf, hsvOf, mix, readable, rgbOf } from "./colorMath";
import { ACCENTS, THEMES, themeOf, withAccent } from "./themes";

describe("colour maths", () => {
  it("reads and writes hex", () => {
    expect(rgbOf("#a585ff")).toEqual([165, 133, 255]);
    expect(hexOf([165, 133, 255])).toBe("#a585ff");
    expect(mix("#000000", "#ffffff", 0)).toBe("#000000");
    expect(mix("#123456", "#ffffff", 1)).toBe("#ffffff");
    expect(contrast("#000000", "#ffffff")).toBeCloseTo(21, 1);
  });
  it("goes to hue, saturation and brightness and back", () => {
    expect(fromHsv([0, 1, 1])).toBe("#ff0000");
    expect(hsvOf("#00ff00")).toEqual([120, 1, 1]);
    for (const c of ["#a585ff", "#0b8f9c", "#fda258", "#777777", "#000000", "#ffffff"])
      expect(fromHsv(hsvOf(c))).toBe(c);
  });
  it("changes a colour only as far as it has to", () => {
    expect(readable("#ffffff", "#000000", 4.5)).toBe("#ffffff");
    expect(contrast(readable("#333344", "#1a1b26", 4.5), "#1a1b26")).toBeGreaterThanOrEqual(4.5);
  });
});

describe("themes", () => {
  it("have their own ids and names", () => {
    expect(new Set(THEMES.map((t) => t.id)).size).toBe(THEMES.length);
    expect(new Set(THEMES.map((t) => t.label)).size).toBe(THEMES.length);
  });

  for (const t of THEMES) {
    it(`${t.label} can be read`, () => {
      const ground = t.tokens["--surface-2"] ?? t.bg;
      expect(contrast(t.fg, ground)).toBeGreaterThan(6);
      expect(contrast(t.accent, t.bg)).toBeGreaterThan(4.4);
      const on = t.tokens["--on-accent"] ?? (t.kind === "dawn" ? "#ffffff" : "#0f0b1a");
      expect(contrast(on, t.accent)).toBeGreaterThan(4.4);
      for (const [name, value] of Object.entries(t.tokens))
        if (/^--(fg|code|mint|amber|rose)/.test(name))
          expect(contrast(value, ground), name).toBeGreaterThanOrEqual(4.1);
    });
  }

  it("stay readable with any accent", () => {
    for (const t of THEMES)
      for (const a of [...ACCENTS, "#000000", "#ffffff", "#777777"]) {
        const own = withAccent(t, a);
        expect(contrast(own.accent, t.bg), `${t.id} ${a}`).toBeGreaterThan(4.4);
        expect(contrast(own.tokens["--on-accent"], own.accent), `${t.id} ${a}`).toBeGreaterThan(
          4.4,
        );
      }
  });

  it("fall back to the usual one of the right kind", () => {
    expect(themeOf("gone", "nocturne").id).toBe("iris");
    expect(themeOf("tokyo", "dawn").id).toBe("iris-light");
    expect(themeOf("paper", "dawn").id).toBe("paper");
  });
});
