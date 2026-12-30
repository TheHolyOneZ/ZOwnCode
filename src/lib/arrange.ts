export type ChatLayout = "focused" | "wide" | "cockpit";
export type PanelKind =
  | "changes"
  | "terminal"
  | "files"
  | "editor"
  | "plan"
  | "limits"
  | "run"
  | "project-editor"
  | "page";
export type WidgetKind = "tools" | "cost" | "drain" | "time" | "accounts" | "chats" | "clock";
export type OwnId = `own:${string}`;
export type PanelId = PanelKind | WidgetKind | OwnId;
export type Side = "left" | "right" | "bottom";

export interface Group {
  tabs: PanelId[];
  active: PanelId;
  share: number;
}

export interface Dock {
  open: boolean;
  size: number;
  wide: number;
  groups: Group[];
}

export interface Arrangement {
  stage: ChatLayout;
  sidebar: "left" | "right";
  left: Dock;
  right: Dock;
  bottom: Dock;
}

export const PANELS: PanelKind[] = [
  "changes",
  "terminal",
  "files",
  "editor",
  "plan",
  "limits",
  "run",
  "project-editor",
  "page",
];
export const WIDGETS: WidgetKind[] = [
  "tools",
  "cost",
  "drain",
  "time",
  "accounts",
  "chats",
  "clock",
];
export const isOwn = (id: PanelId): id is OwnId => id.startsWith("own:");
export const isWidget = (id: PanelId): boolean => isOwn(id) || WIDGETS.includes(id as WidgetKind);
export const SIDES: Side[] = ["left", "right", "bottom"];
export const MIN_SIDE = 220;
export const MIN_BOTTOM = 130;
export const MIN_CHAT = 420;
const MIN_STAGE_HEIGHT = 260;

const group = (tabs: PanelId[], share = 1): Group => ({ tabs, active: tabs[0], share });

const dock = (
  size: number,
  groups: (PanelId[] | [PanelId[], number])[] = [],
  { open = true, wide = size }: { open?: boolean; wide?: number } = {},
): Dock => ({
  open: open && groups.length > 0,
  size,
  wide,
  groups: groups.map((g) =>
    Array.isArray(g[0]) ? group(g[0] as PanelId[], g[1] as number) : group(g as PanelId[]),
  ),
});

const usual = (open: boolean) =>
  dock(340, [["changes", "terminal", "files", "plan"]], { open, wide: 560 });
const none = (size = 280) => dock(size);

export interface Preset {
  id: string;
  label: string;
  hint: string;
  make: () => Arrangement;
}

const base = (stage: ChatLayout, rest: Partial<Arrangement> = {}): Arrangement => ({
  stage,
  sidebar: "left",
  left: none(),
  right: usual(false),
  bottom: none(260),
  ...rest,
});

export const PRESETS: Preset[] = [
  {
    id: "focused",
    label: "Focused",
    hint: "Only the chat, in a column that's easy to read",
    make: () => base("focused"),
  },
  {
    id: "wide",
    label: "Wide",
    hint: "More room for the chat and the message box",
    make: () => base("wide"),
  },
  {
    id: "cockpit",
    label: "Cockpit",
    hint: "Limits and the run float beside the chat",
    make: () => base("cockpit"),
  },
  {
    id: "editor",
    label: "Editor",
    hint: "File tree, chat, and an open file on the right",
    make: () =>
      base("focused", {
        left: dock(240, [["files"]]),
        right: dock(580, [["editor", "changes", "terminal", "plan"]]),
      }),
  },
  {
    id: "code",
    label: "Code first",
    hint: "A big editor on the left, the chat beside it",
    make: () =>
      base("wide", {
        left: dock(820, [
          [["files", "changes"], 2.4],
          [["terminal", "plan"], 1],
        ]),
        right: none(340),
      }),
  },
  {
    id: "flight",
    label: "Flight deck",
    hint: "Gauges, file tree, editor and terminal at once",
    make: () =>
      base("focused", {
        left: dock(256, [
          [["limits", "run"], 1.1],
          [["files"], 1.4],
        ]),
        right: dock(560, [
          [["editor", "changes", "plan"], 1.8],
          [["terminal"], 1],
        ]),
      }),
  },
  {
    id: "review",
    label: "Review",
    hint: "Changes stay open, with the plan below",
    make: () =>
      base("focused", {
        right: dock(
          560,
          [
            [["changes", "files"], 2],
            [["plan", "run"], 1],
          ],
          { wide: 620 },
        ),
      }),
  },
  {
    id: "terminal",
    label: "Terminal",
    hint: "The chat above, a wide terminal below",
    make: () =>
      base("wide", {
        right: dock(340, [["changes", "files", "plan"]], { open: false, wide: 560 }),
        bottom: dock(280, [["terminal"]]),
      }),
  },
  {
    id: "left",
    label: "Left side",
    hint: "Panels on the left, right next to your chats",
    make: () => base("focused", { left: usual(true), right: none(340) }),
  },
  {
    id: "half",
    label: "Half and half",
    hint: "The chat and your files share the window",
    make: () =>
      base("wide", {
        right: dock(640, [["files", "changes", "terminal", "plan"]]),
      }),
  },
  {
    id: "mirror",
    label: "Mirrored",
    hint: "Panels on the left, your chats on the right",
    make: () => base("focused", { sidebar: "right", left: usual(true), right: none(340) }),
  },
  {
    id: "control",
    label: "Control room",
    hint: "Everything at once, for a big screen",
    make: () =>
      base("focused", {
        left: dock(260, [
          [["files"], 1.5],
          [["limits"], 1],
        ]),
        right: dock(560, [
          [["editor", "plan"], 1.5],
          [["changes"], 1],
        ]),
        bottom: dock(240, [
          [["terminal"], 2.2],
          [["run"], 1],
        ]),
      }),
  },
];

export interface Place {
  side: Side;
  group: number;
  index: number;
}

export function placeOf(a: Arrangement, id: PanelId): Place | null {
  for (const side of SIDES)
    for (const [i, g] of a[side].groups.entries()) {
      const index = g.tabs.indexOf(id);
      if (index >= 0) return { side, group: i, index };
    }
  return null;
}

export function isVisible(a: Arrangement, id: PanelId): boolean {
  const at = placeOf(a, id);
  return !!at && a[at.side].open && a[at.side].groups[at.group].active === id;
}

export const visiblePanels = (a: Arrangement): PanelId[] =>
  SIDES.flatMap((s) => (a[s].open ? a[s].groups.map((g) => g.active) : []));

const withDock = (a: Arrangement, side: Side, patch: Partial<Dock>): Arrangement => ({
  ...a,
  [side]: { ...a[side], ...patch },
});

const withGroup = (a: Arrangement, at: Place, patch: Partial<Group>): Arrangement =>
  withDock(a, at.side, {
    groups: a[at.side].groups.map((g, i) => (i === at.group ? { ...g, ...patch } : g)),
  });

export function removed(a: Arrangement, id: PanelId): Arrangement {
  const at = placeOf(a, id);
  if (!at) return a;
  const g = a[at.side].groups[at.group];
  const tabs = g.tabs.filter((t) => t !== id);
  if (tabs.length > 0)
    return withGroup(a, at, {
      tabs,
      active: g.active === id ? tabs[Math.min(at.index, tabs.length - 1)] : g.active,
    });
  const groups = a[at.side].groups.filter((_, i) => i !== at.group);
  return withDock(a, at.side, { groups, open: groups.length > 0 && a[at.side].open });
}

export type Target = { side: Side; group: number } | { side: Side; after: number };

export function moved(a: Arrangement, id: PanelId, to: Target): Arrangement {
  const goal = "group" in to ? a[to.side].groups[to.group]?.tabs.find((t) => t !== id) : undefined;
  const from = placeOf(a, id);
  if ("group" in to && from?.side === to.side && from.group === to.group) return a;
  const next = removed(a, id);
  if ("group" in to && goal) {
    const at = placeOf(next, goal);
    if (at) {
      const g = next[at.side].groups[at.group];
      return withDock(withGroup(next, at, { tabs: [...g.tabs, id], active: id }), at.side, {
        open: true,
      });
    }
  }
  const gone = from?.side === to.side && a[to.side].groups.length > next[to.side].groups.length;
  const wanted = "after" in to ? to.after + 1 : next[to.side].groups.length;
  const at = gone && from && from.group < wanted ? wanted - 1 : wanted;
  const groups = [...next[to.side].groups];
  groups.splice(at, 0, group([id]));
  return withDock(next, to.side, { groups, open: true });
}

export function shown(a: Arrangement, id: PanelId): Arrangement {
  const at = placeOf(a, id);
  if (!at) {
    if (id === "editor" && placeOf(a, "files")) return shown(a, "files");
    const side = a.right.groups.length > 0 || a.left.groups.length === 0 ? "right" : "left";
    const has = a[side].groups.length > 0;
    return moved(a, id, has ? { side, group: 0 } : { side, after: -1 });
  }
  return withDock(withGroup(a, at, { active: id }), at.side, { open: true });
}

export function toggled(a: Arrangement, id: PanelId): Arrangement {
  const at = placeOf(a, id);
  return at && isVisible(a, id) ? withDock(a, at.side, { open: false }) : shown(a, id);
}

export const dockOpen = (a: Arrangement, side: Side, open: boolean): Arrangement =>
  withDock(a, side, { open: open && a[side].groups.length > 0 });

export function sized(a: Arrangement, side: Side, size: number, wide: boolean): Arrangement {
  return withDock(a, side, wide ? { wide: size } : { size });
}

export function shared(a: Arrangement, side: Side, first: number, ratio: number): Arrangement {
  const { groups } = a[side];
  const [one, two] = [groups[first], groups[first + 1]];
  if (!one || !two) return a;
  const sum = one.share + two.share;
  const part = Math.max(0.12, Math.min(0.88, ratio)) * sum;
  return withDock(a, side, {
    groups: groups.map((g, i) =>
      i === first ? { ...g, share: part } : i === first + 1 ? { ...g, share: sum - part } : g,
    ),
  });
}

export const EMPTY: Arrangement = {
  stage: "focused",
  sidebar: "left",
  left: none(300),
  right: dock(340, [], { wide: 560 }),
  bottom: none(240),
};

export function emptied(a: Arrangement): Arrangement {
  const clear = (d: Dock): Dock => ({ ...d, open: false, groups: [] });
  return { ...a, left: clear(a.left), right: clear(a.right), bottom: clear(a.bottom) };
}

export const allPanels = (a: Arrangement): PanelId[] =>
  SIDES.flatMap((s) => a[s].groups.flatMap((g) => g.tabs));

export function swapped(a: Arrangement, side: Side, group: number, by: -1 | 1): Arrangement {
  const groups = [...a[side].groups];
  const to = group + by;
  if (!groups[group] || !groups[to]) return a;
  [groups[group], groups[to]] = [groups[to], groups[group]];
  return withDock(a, side, { groups });
}

export const mirrored = (a: Arrangement): Arrangement => ({
  ...a,
  sidebar: a.sidebar === "left" ? "right" : "left",
  left: a.right,
  right: a.left,
});

const readsWide = new Set<PanelId>(["terminal", "editor", "project-editor", "page"]);

export const isWide = (d: Dock, wantsMore: ReadonlySet<PanelId>): boolean =>
  d.groups.some((g) => readsWide.has(g.active) || wantsMore.has(g.active));

export interface Room {
  width: number;
  height: number;
}

export interface Fit {
  left: number;
  right: number;
  bottom: number;
}

export function fitted(
  a: Arrangement,
  room: Room,
  wantsMore: ReadonlySet<PanelId> = new Set(),
): Fit {
  const want = (side: "left" | "right") => {
    const d = a[side];
    if (!d.open || d.groups.length === 0) return 0;
    return Math.max(MIN_SIDE, isWide(d, wantsMore) ? d.wide : d.size);
  };
  let [left, right] = [want("left"), want("right")];
  const free = room.width - MIN_CHAT;
  if (left + right > free) {
    const least = (left ? MIN_SIDE : 0) + (right ? MIN_SIDE : 0);
    if (free < least) {
      if (left && right) {
        if (right >= left) left = 0;
        else right = 0;
      }
      if (left) left = Math.max(0, free) >= MIN_SIDE ? free : 0;
      if (right) right = Math.max(0, free) >= MIN_SIDE ? free : 0;
    } else {
      const over = left + right - free;
      const spare = left + right - least;
      const cut = (n: number) => (n ? n - ((n - MIN_SIDE) / spare) * over : 0);
      [left, right] = [cut(left), cut(right)];
    }
  }
  const b = a.bottom;
  const tall = room.height - MIN_STAGE_HEIGHT;
  const bottom =
    b.open && b.groups.length > 0 && tall >= MIN_BOTTOM
      ? Math.min(tall, Math.max(MIN_BOTTOM, b.size))
      : 0;
  return { left: Math.round(left), right: Math.round(right), bottom: Math.round(bottom) };
}

const isPanel = (x: unknown): x is PanelId =>
  typeof x === "string" &&
  (PANELS.includes(x as PanelKind) || WIDGETS.includes(x as WidgetKind) || /^own:[\w-]+$/.test(x));
const number = (x: unknown, fallback: number, min: number, max: number) =>
  typeof x === "number" && Number.isFinite(x) ? Math.max(min, Math.min(max, x)) : fallback;

export function cleaned(
  raw: unknown,
  fallback: Arrangement,
  known: (id: PanelId) => boolean = () => true,
): Arrangement {
  if (!raw || typeof raw !== "object") return fallback;
  const r = raw as Partial<Arrangement>;
  const seen = new Set<PanelId>();
  const clean = (side: Side): Dock => {
    const d = (r[side] ?? {}) as Partial<Dock>;
    const own = fallback[side];
    const groups = (Array.isArray(d.groups) ? d.groups : []).flatMap((g) => {
      const tabs = (Array.isArray(g?.tabs) ? g.tabs : []).filter((t) => {
        if (!isPanel(t) || seen.has(t) || !known(t)) return false;
        seen.add(t);
        return true;
      });
      if (tabs.length === 0) return [];
      const active = tabs.includes(g.active) ? g.active : tabs[0];
      return [{ tabs, active, share: number(g.share, 1, 0.05, 20) }];
    });
    return {
      open: !!d.open && groups.length > 0,
      size: number(d.size, own.size, MIN_BOTTOM, 4000),
      wide: number(d.wide, own.wide, MIN_BOTTOM, 4000),
      groups,
    };
  };
  const stages: ChatLayout[] = ["focused", "wide", "cockpit"];
  return {
    stage: stages.includes(r.stage as ChatLayout) ? (r.stage as ChatLayout) : fallback.stage,
    sidebar: r.sidebar === "right" ? "right" : "left",
    left: clean("left"),
    right: clean("right"),
    bottom: clean("bottom"),
  };
}
