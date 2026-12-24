import { describe, expect, it } from "vitest";
import {
  type Arrangement,
  cleaned,
  dockOpen,
  fitted,
  isVisible,
  MIN_CHAT,
  MIN_SIDE,
  mirrored,
  moved,
  PANELS,
  PRESETS,
  placeOf,
  removed,
  SIDES,
  shared,
  shown,
  toggled,
} from "./arrange";

const preset = (id: string): Arrangement => {
  const p = PRESETS.find((x) => x.id === id);
  if (!p) throw new Error(id);
  return p.make();
};
const tabs = (a: Arrangement, side: (typeof SIDES)[number]) => a[side].groups.map((g) => g.tabs);
const room = (width: number, height = 900) => ({ width, height });

describe("arrangements", () => {
  it("never has a panel twice, whatever is done to it", () => {
    for (const p of PRESETS) {
      let a = p.make();
      expect(cleaned(JSON.parse(JSON.stringify(a)), a)).toEqual(a);
      for (const id of PANELS)
        for (const side of SIDES) {
          a = moved(a, id, { side, after: 0 });
          a = shown(a, id);
          expect(isVisible(a, id), `${p.id} ${id} ${side}`).toBe(true);
          const all = SIDES.flatMap((s) => tabs(a, s).flat());
          expect(new Set(all).size).toBe(all.length);
          expect(SIDES.every((s) => a[s].groups.every((g) => g.tabs.includes(g.active)))).toBe(
            true,
          );
        }
    }
  });

  it("moves a panel into another group, or gives it its own", () => {
    const a = preset("editor");
    const joined = moved(a, "files", { side: "right", group: 0 });
    expect(tabs(joined, "right")).toEqual([["editor", "changes", "terminal", "plan", "files"]]);
    expect(joined.right.groups[0].active).toBe("files");
    expect(joined.left).toMatchObject({ open: false, groups: [] });
    const below = moved(a, "terminal", { side: "right", after: 0 });
    expect(tabs(below, "right")).toEqual([["editor", "changes", "plan"], ["terminal"]]);
    expect(tabs(moved(below, "terminal", { side: "bottom", after: -1 }), "bottom")).toEqual([
      ["terminal"],
    ]);
    expect(tabs(moved(below, "terminal", { side: "right", after: -1 }), "right")).toEqual([
      ["terminal"],
      ["editor", "changes", "plan"],
    ]);
    expect(moved(a, "changes", { side: "right", group: 0 })).toBe(a);
  });

  it("opens a panel where it is, or in a sensible place", () => {
    const a = preset("focused");
    expect(isVisible(shown(a, "files"), "files")).toBe(true);
    expect(placeOf(shown(a, "run"), "run")?.side).toBe("right");
    expect(isVisible(shown(a, "editor"), "files")).toBe(true);
    expect(placeOf(shown(preset("code"), "run"), "run")?.side).toBe("left");
    const open = toggled(a, "terminal");
    expect(isVisible(open, "terminal")).toBe(true);
    expect(toggled(open, "terminal").right.open).toBe(false);
    expect(toggled(open, "plan").right.groups[0].active).toBe("plan");
  });

  it("closes a group with its last panel and stays closed when empty", () => {
    let a = preset("terminal");
    a = removed(a, "terminal");
    expect(a.bottom).toMatchObject({ open: false, groups: [] });
    expect(dockOpen(a, "bottom", true).bottom.open).toBe(false);
    const b = removed(preset("editor"), "editor");
    expect(b.right.groups[0].active).toBe("changes");
  });

  it("always leaves room for the chat", () => {
    for (const p of PRESETS)
      for (const width of [640, 800, 960, 1200, 1500, 2200]) {
        const f = fitted(p.make(), room(width));
        expect(width - f.left - f.right, `${p.id} at ${width}`).toBeGreaterThanOrEqual(
          Math.min(width, MIN_CHAT),
        );
        for (const n of [f.left, f.right]) expect(n === 0 || n >= MIN_SIDE).toBe(true);
      }
    expect(fitted(preset("flight"), room(1500))).toMatchObject({ left: 256, right: 560 });
    expect(fitted(preset("control"), room(1500, 360)).bottom).toBe(0);
  });

  it("shares the height between two groups", () => {
    const a = shared(preset("flight"), "left", 0, 0.5);
    expect(a.left.groups[0].share).toBeCloseTo(a.left.groups[1].share);
    const far = shared(a, "left", 0, 0).left.groups[0].share;
    expect(far).toBeGreaterThan(0);
  });

  it("mirrors everything and back", () => {
    const a = preset("flight");
    expect(mirrored(a)).toMatchObject({ sidebar: "right", left: a.right, right: a.left });
    expect(mirrored(mirrored(a))).toEqual(a);
  });

  it("repairs a broken saved arrangement", () => {
    const a = preset("focused");
    expect(cleaned(null, a)).toBe(a);
    const fixed = cleaned(
      {
        stage: "huge",
        right: {
          open: true,
          size: "x",
          groups: [{ tabs: ["files", "files", "gone"], active: "gone" }, { tabs: [] }, null],
        },
        left: { open: true, groups: [{ tabs: ["files"], active: "files" }] },
      },
      a,
    );
    expect(fixed.stage).toBe("focused");
    expect(tabs(fixed, "left")).toEqual([["files"]]);
    expect(fixed.right).toMatchObject({ open: false, size: 340, groups: [] });
  });
});
