import { beforeEach, describe, expect, it, vi } from "vitest";
import { isVisible, moved } from "@/lib/arrange";
import { arrangementOf, fitNow, fromFirst, useUi } from "./ui";

vi.hoisted(() => {
  const kept = new Map<string, string>();
  globalThis.localStorage = {
    getItem: (k: string) => kept.get(k) ?? null,
    setItem: (k: string, v: string) => void kept.set(k, v),
    removeItem: (k: string) => void kept.delete(k),
  } as Storage;
});

const now = () => arrangementOf(useUi.getState());

beforeEach(() =>
  useUi.setState({
    layoutId: "focused",
    layouts: {},
    ownLayouts: [],
    awayDocks: [],
    bigPanel: null,
  }),
);

describe("layouts", () => {
  it("keep what was changed about them, and go back to how they came", () => {
    const { showPanel, setLayout, resetLayout } = useUi.getState();
    showPanel("terminal");
    expect(isVisible(now(), "terminal")).toBe(true);
    setLayout("editor");
    expect(isVisible(now(), "files")).toBe(true);
    setLayout("focused");
    expect(isVisible(now(), "terminal")).toBe(true);
    resetLayout();
    expect(now().right.open).toBe(false);
  });

  it("hide and bring back the same panels", () => {
    const { setLayout, toggleDocks } = useUi.getState();
    setLayout("control");
    useUi.getState().arrange((a) => ({ ...a, bottom: { ...a.bottom, open: false } }));
    toggleDocks();
    expect([now().left.open, now().right.open, now().bottom.open]).toEqual([false, false, false]);
    toggleDocks();
    expect([now().left.open, now().right.open, now().bottom.open]).toEqual([true, true, false]);
  });

  it("can be saved under an own name and deleted again", () => {
    const { arrange, saveLayout } = useUi.getState();
    arrange((a) => moved(a, "terminal", { side: "bottom", after: -1 }));
    saveLayout("Mine");
    const { layoutId, ownLayouts, deleteLayout } = useUi.getState();
    expect(ownLayouts).toEqual([{ id: layoutId, label: "Mine" }]);
    expect(isVisible(now(), "terminal")).toBe(true);
    deleteLayout(layoutId);
    expect(useUi.getState().layoutId).toBe("cockpit");
    expect(useUi.getState().layouts[layoutId]).toBeUndefined();
  });
});

describe("settings from before", () => {
  it("carry over", () => {
    const next = fromFirst({
      sidebarCollapsed: true,
      rightPanelOpen: true,
      rightTab: "files",
      panelWidth: 402,
      panelWide: 700,
      layout: "wide",
      colors: "ember",
    });
    expect(next).toMatchObject({
      sidebar: "closed",
      layoutId: "wide",
      darkTheme: "ember",
      lightTheme: "ember-light",
    });
    const a = next.layouts?.wide;
    expect(a && isVisible(a, "files")).toBe(true);
    expect([a?.right.size, a?.right.wide]).toEqual([402, 700]);
    expect(next).not.toHaveProperty("rightTab");
  });
  it("start plain when there were none", () => {
    expect(fromFirst({}).layoutId).toBe("cockpit");
  });
});

describe("the chat list", () => {
  it("keeps to a useful width and closes when it's dragged away", () => {
    const { setSidebarWidth } = useUi.getState();
    useUi.setState({ sidebar: "auto" });
    setSidebarWidth(330);
    expect(useUi.getState()).toMatchObject({ sidebar: "auto", sidebarWidth: 330 });
    setSidebarWidth(5000);
    expect(useUi.getState().sidebarWidth).toBe(480);
    setSidebarWidth(90);
    expect(useUi.getState()).toMatchObject({ sidebar: "closed", sidebarWidth: 480 });
    setSidebarWidth(240);
    expect(useUi.getState()).toMatchObject({ sidebar: "open", sidebarWidth: 240 });
  });

  it("leaves out a side that has no room, so the editor can open big instead", () => {
    const size = (innerWidth: number) => {
      globalThis.window = { innerWidth, innerHeight: 900 } as Window & typeof globalThis;
    };
    useUi.setState({ layoutId: "editor", layouts: {}, sidebar: "closed", view: "chat" });
    size(1600);
    expect(fitNow().right).toBeGreaterThan(400);
    size(700);
    expect([fitNow().left, fitNow().right]).toEqual([0, 0]);
    // @ts-expect-error put back
    delete globalThis.window;
  });
});
