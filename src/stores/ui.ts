import { useEffect, useMemo, useState } from "react";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import {
  type Arrangement,
  cleaned,
  EMPTY,
  type Fit,
  fitted,
  isOwn,
  isVisible,
  isWide,
  type OwnId,
  type PanelId,
  PRESETS,
  removed,
  SIDES,
  type Side,
  shown,
  sized,
  toggled,
} from "@/lib/arrange";
import type { Arranged, KeepDays } from "@/lib/desk";
import { type Theme, type ThemeKind, themeOf, withAccent } from "@/lib/themes";
import type { ApprovalMode, ChatMode } from "@/lib/types";
import { keptByMain } from "@/lib/windows";
import type { Compare } from "./compare";

export type EffectsLevel = "full" | "reduced" | "off";
export type ThemeChoice = "system" | "nocturne" | "dawn";
export type BackgroundKind =
  | "aurora"
  | "veil"
  | "grainient"
  | "mesh"
  | "waves"
  | "stars"
  | "horizon"
  | "rain"
  | "none";
export type Corners = "sharp" | "soft" | "round";
export type SidebarState = "auto" | "open" | "closed";

export interface OwnLayout {
  id: string;
  label: string;
}

export type OwnKind = "note" | "command" | "page";

export interface OwnWidget {
  id: OwnId;
  kind: OwnKind;
  name: string;
  text?: string;
  command?: string;
  every?: number;
  url?: string;
}

export interface Building {
  id?: string;
  label: string;
  draft: Arrangement;
  made: OwnId[];
}

export type SettingsSection =
  | "providers"
  | "models"
  | "ollama"
  | "agents"
  | "limits"
  | "agent"
  | "tools"
  | "workflows"
  | "desktop"
  | "phone"
  | "appearance"
  | "terminal"
  | "shortcuts"
  | "data"
  | "about";
export type MainView =
  | "chat"
  | "memories"
  | "skills"
  | "models"
  | "stats"
  | "project"
  | "projects"
  | "compare"
  | "news"
  | "planned";
export type ModelsTab = "store" | "media" | "installed";
export type ProjectTab = "overview" | "files" | "instructions" | "tools";

interface UiState {
  sidebar: SidebarState;
  sidebarWidth: number;
  settingsNav: number;
  setSidebarWidth: (width: number) => void;
  setSettingsNav: (width: number) => void;
  layoutId: string;
  layouts: Record<string, Arrangement>;
  ownLayouts: OwnLayout[];
  ownWidgets: Record<string, OwnWidget>;
  building: Building | null;
  startBuilding: (from: "empty" | "current" | { id: string }) => void;
  nameBuilding: (label: string) => void;
  finishBuilding: () => void;
  cancelBuilding: () => void;
  saveWidget: (w: Omit<OwnWidget, "id"> & { id?: OwnId }) => OwnId;
  deleteWidget: (id: OwnId) => void;
  awayDocks: Side[];
  bigPanel: PanelId | null;
  reading: Partial<Record<PanelId, boolean>>;
  setLayout: (id: string) => void;
  arrange: (change: (a: Arrangement) => Arrangement) => void;
  resetLayout: () => void;
  saveLayout: (label: string) => void;
  renameLayout: (id: string, label: string) => void;
  deleteLayout: (id: string) => void;
  showPanel: (id: PanelId) => void;
  togglePanel: (id: PanelId) => void;
  toggleDocks: () => void;
  setDockSize: (side: Side, size: number, wide: boolean) => void;
  setBigPanel: (id: PanelId | null) => void;
  setReading: (id: PanelId, on: boolean) => void;
  paletteOpen: boolean;
  settingsOpen: boolean;
  hiddenLogins: string[];
  hideLogins: (keys: string[]) => void;
  settingsSection: SettingsSection;
  view: MainView;
  modelsTab: ModelsTab;
  memoriesFilter: string;
  openMemories: (filter?: string) => void;
  setMemoriesFilter: (filter: string) => void;
  projectId: string | null;
  projectTab: ProjectTab;
  openProject: (id: string, tab?: ProjectTab) => void;
  setProjectTab: (tab: ProjectTab) => void;
  showEdits: boolean;
  setShowEdits: (on: boolean) => void;
  effects: EffectsLevel;
  background: BackgroundKind;
  stillPages: boolean;
  roomy: boolean;
  expandedProjects: Record<string, boolean>;
  keepProjects: KeepDays;
  setKeepProjects: (days: KeepDays) => void;
  projectsBy: Arranged;
  setProjectsBy: (how: Arranged) => void;
  compares: Compare[];
  compareId: string | null;
  newsSeen: number;
  pages: Record<string, string>;
  setPage: (key: string, address: string) => void;
  defaultApproval: ApprovalMode;
  defaultMode: ChatMode;
  setDefaultMode: (mode: ChatMode) => void;
  ownCopies: boolean;
  setOwnCopies: (on: boolean) => void;
  theme: ThemeChoice;
  setTheme: (t: ThemeChoice) => void;
  darkTheme: string;
  lightTheme: string;
  accent: string | null;
  glow: number;
  corners: Corners;
  zoom: number;
  chatText: number;
  uiFont: string;
  codeFont: string;
  pickTheme: (t: Theme) => void;
  setLook: (patch: Partial<Look>) => void;
  setDefaultApproval: (m: ApprovalMode) => void;

  toggleSidebar: () => void;
  setPalette: (open: boolean) => void;
  openSettings: (section?: SettingsSection) => void;
  closeSettings: () => void;
  setView: (view: MainView) => void;
  setEffects: (effects: EffectsLevel) => void;
  setBackground: (background: BackgroundKind) => void;
  setStillPages: (stillPages: boolean) => void;
  toggleProject: (id: string) => void;
}

export type Look = Pick<
  UiState,
  "accent" | "glow" | "corners" | "zoom" | "chatText" | "uiFont" | "codeFont"
>;

export const LOOK: Look = {
  accent: null,
  glow: 1,
  corners: "soft",
  zoom: 1,
  chatText: 14.5,
  uiFont: "",
  codeFont: "",
};

export const SIDEBAR_W = 264;
export const MIN_SIDEBAR = 200;
export const MAX_SIDEBAR = 480;
const CLOSE_SIDEBAR = 130;
export const SETTINGS_NAV_W = 206;
export const RAIL_W = 52;
export const FRAME_W = 16;
const TITLEBAR_H = 40;
const FRAME_H = 6;

export const DEFAULT_LAYOUT = "cockpit";
const MADE = new Map(PRESETS.map((p) => [p.id, p.make()]));
const plain = MADE.get(DEFAULT_LAYOUT) as Arrangement;

type Placed = Pick<UiState, "layoutId" | "layouts"> & { building?: Building | null };
export const arrangementOf = (s: Placed): Arrangement =>
  s.building?.draft ?? s.layouts[s.layoutId] ?? MADE.get(s.layoutId) ?? plain;

export function usualSize(side: Side, wide: boolean): number {
  const own = MADE.get(useUi.getState().layoutId) ?? plain;
  const dock = own[side].groups.length > 0 ? own[side] : plain[side];
  return wide ? dock.wide : dock.size;
}

const placed = (s: UiState, a: Arrangement): Partial<UiState> => {
  if (a === arrangementOf(s)) return {};
  if (s.building) return { building: { ...s.building, draft: a } };
  return { layouts: { ...s.layouts, [s.layoutId]: a } };
};

const freshName = (s: Pick<UiState, "ownLayouts">, wanted: string) => {
  const taken = new Set([...s.ownLayouts, ...PRESETS].map((l) => l.label));
  if (!taken.has(wanted)) return wanted;
  let n = 2;
  while (taken.has(`${wanted} ${n}`)) n += 1;
  return `${wanted} ${n}`;
};

const labelOf = (s: Pick<UiState, "ownLayouts">, id: string) =>
  s.ownLayouts.find((l) => l.id === id)?.label ?? PRESETS.find((p) => p.id === id)?.label ?? "";

const without = <T>(map: Record<string, T>, key: string) => {
  const { [key]: _, ...rest } = map;
  return rest;
};

const newId = () => `own-${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;

export const useUi = create<UiState>()(
  persist(
    (set) => ({
      sidebar: "auto",
      sidebarWidth: SIDEBAR_W,
      settingsNav: SETTINGS_NAV_W,
      setSidebarWidth: (width) =>
        set((s) =>
          width < CLOSE_SIDEBAR
            ? { sidebar: "closed" }
            : {
                sidebarWidth: Math.round(Math.max(MIN_SIDEBAR, Math.min(MAX_SIDEBAR, width))),
                sidebar: s.sidebar === "closed" ? "open" : s.sidebar,
              },
        ),
      setSettingsNav: (width) =>
        set({ settingsNav: Math.round(Math.max(150, Math.min(340, width))) }),
      layoutId: DEFAULT_LAYOUT,
      layouts: {},
      ownLayouts: [],
      ownWidgets: {},
      building: null,
      startBuilding: (from) =>
        set((s) => {
          const own = typeof from === "object" ? from.id : undefined;
          const draft =
            from === "empty"
              ? EMPTY
              : arrangementOf({ layoutId: own ?? s.layoutId, layouts: s.layouts });
          const label = own ? labelOf(s, own) : freshName(s, "My layout");
          return {
            building: { id: own, label, draft, made: [] },
            view: "chat",
            bigPanel: null,
            settingsOpen: false,
            paletteOpen: false,
          };
        }),
      nameBuilding: (label) =>
        set((s) => (s.building ? { building: { ...s.building, label } } : {})),
      finishBuilding: () =>
        set((s) => {
          if (!s.building) return {};
          const { draft, id: own } = s.building;
          const id = own ?? newId();
          const label = s.building.label.trim() || freshName(s, "My layout");
          return {
            building: null,
            layoutId: id,
            layouts: { ...s.layouts, [id]: draft },
            ownLayouts: own
              ? s.ownLayouts.map((l) => (l.id === own ? { ...l, label } : l))
              : [...s.ownLayouts, { id, label }],
            awayDocks: [],
          };
        }),
      cancelBuilding: () =>
        set((s) => {
          const ownWidgets = { ...s.ownWidgets };
          for (const id of s.building?.made ?? []) delete ownWidgets[id];
          return { building: null, ownWidgets };
        }),
      saveWidget: (w) => {
        const id = w.id ?? (`own:${newId()}` as OwnId);
        set((s) => ({
          ownWidgets: { ...s.ownWidgets, [id]: { ...w, id } },
          building:
            s.building && !w.id ? { ...s.building, made: [...s.building.made, id] } : s.building,
        }));
        return id;
      },
      deleteWidget: (id) =>
        set((s) => ({
          ownWidgets: without(s.ownWidgets, id),
          layouts: Object.fromEntries(
            Object.entries(s.layouts).map(([k, a]) => [k, removed(a, id)]),
          ),
          building: s.building && { ...s.building, draft: removed(s.building.draft, id) },
          bigPanel: s.bigPanel === id ? null : s.bigPanel,
        })),
      awayDocks: [],
      bigPanel: null,
      reading: {},
      setLayout: (layoutId) =>
        set((s) =>
          s.building
            ? {}
            : {
                layoutId,
                bigPanel: null,
                awayDocks: [],
                sidebar: s.sidebar === "open" ? "auto" : s.sidebar,
              },
        ),
      arrange: (change) => set((s) => placed(s, change(arrangementOf(s)))),
      resetLayout: () =>
        set((s) => ({ layouts: without(s.layouts, s.layoutId), awayDocks: [], bigPanel: null })),
      saveLayout: (label) =>
        set((s) => {
          const id = newId();
          return {
            layoutId: id,
            layouts: { ...s.layouts, [id]: arrangementOf(s) },
            ownLayouts: [...s.ownLayouts, { id, label }],
          };
        }),
      renameLayout: (id, label) =>
        set((s) => ({
          ownLayouts: s.ownLayouts.map((l) => (l.id === id ? { ...l, label } : l)),
        })),
      deleteLayout: (id) =>
        set((s) => ({
          layoutId: s.layoutId === id ? DEFAULT_LAYOUT : s.layoutId,
          layouts: without(s.layouts, id),
          ownLayouts: s.ownLayouts.filter((l) => l.id !== id),
        })),
      showPanel: (id) =>
        set((s) => ({
          ...placed(s, shown(arrangementOf(s), id)),
          bigPanel: s.bigPanel && s.bigPanel !== id ? null : s.bigPanel,
        })),
      togglePanel: (id) =>
        set((s) => ({
          ...placed(s, toggled(arrangementOf(s), id)),
          bigPanel: null,
        })),
      toggleDocks: () =>
        set((s) => {
          const a = arrangementOf(s);
          const open = SIDES.filter((side) => a[side].open);
          const full = SIDES.filter((side) => a[side].groups.length > 0);
          if (full.length === 0) return placed(s, shown(a, "changes"));
          const back = s.awayDocks.filter((side) => full.includes(side));
          const show = open.length > 0 ? [] : back.length > 0 ? back : full;
          const next = { ...a };
          for (const side of SIDES) next[side] = { ...a[side], open: show.includes(side) };
          return { ...placed(s, next), awayDocks: open, bigPanel: null };
        }),
      setDockSize: (side, size, wide) =>
        set((s) => placed(s, sized(arrangementOf(s), side, size, wide))),
      setBigPanel: (bigPanel) => set({ bigPanel }),
      setReading: (id, on) =>
        set((s) => (!!s.reading[id] === on ? {} : { reading: { ...s.reading, [id]: on } })),
      paletteOpen: false,
      settingsOpen: false,
      settingsSection: "providers",
      hiddenLogins: [],
      hideLogins: (keys) =>
        set((s) => ({ hiddenLogins: [...new Set([...s.hiddenLogins, ...keys])] })),
      view: "chat",
      modelsTab: "store",
      memoriesFilter: "all",
      openMemories: (filter) =>
        set((s) => ({ view: "memories", memoriesFilter: filter ?? s.memoriesFilter })),
      setMemoriesFilter: (memoriesFilter) => set({ memoriesFilter }),
      projectId: null,
      projectTab: "overview",
      openProject: (projectId, tab) =>
        set((s) => ({
          view: "project",
          projectId,
          projectTab: tab ?? (s.projectId === projectId ? s.projectTab : "overview"),
        })),
      setProjectTab: (projectTab) => set({ projectTab }),
      showEdits: true,
      setShowEdits: (showEdits) => set({ showEdits }),
      effects: "full",
      background: "aurora",
      stillPages: false,
      roomy: false,
      expandedProjects: {},
      keepProjects: 3,
      setKeepProjects: (keepProjects) => set({ keepProjects }),
      projectsBy: "name",
      setProjectsBy: (projectsBy) => set({ projectsBy }),
      compares: [],
      compareId: null,
      newsSeen: 0,
      pages: {},
      setPage: (key, address) =>
        set((s) => (s.pages[key] === address ? {} : { pages: { ...s.pages, [key]: address } })),
      defaultApproval: "auto_edit",
      defaultMode: "agent",
      setDefaultMode: (defaultMode) => set({ defaultMode }),
      ownCopies: false,
      setOwnCopies: (ownCopies) => set({ ownCopies }),
      theme: "nocturne",
      setTheme: (theme) => set({ theme }),
      darkTheme: "iris",
      lightTheme: "iris-light",
      ...LOOK,
      pickTheme: (t) =>
        set((s) => ({
          ...(t.kind === "dawn" ? { lightTheme: t.id } : { darkTheme: t.id }),
          theme: s.theme === "system" ? "system" : t.kind,
        })),
      setLook: (patch) => set(patch),
      setDefaultApproval: (defaultApproval) => set({ defaultApproval }),

      toggleSidebar: () =>
        set((s) => {
          const squeezed = isSqueezed(s, window.innerWidth);
          const closed = s.sidebar === "closed" || (s.sidebar === "auto" && squeezed);
          return { sidebar: closed ? (squeezed ? "open" : "auto") : "closed" };
        }),
      setPalette: (paletteOpen) => set({ paletteOpen }),
      openSettings: (section) =>
        set((s) => ({ settingsOpen: true, settingsSection: section ?? s.settingsSection })),
      closeSettings: () => set({ settingsOpen: false }),
      setView: (view) => set({ view }),
      setEffects: (effects) => set({ effects }),
      setBackground: (background) => set({ background }),
      setStillPages: (stillPages) => set({ stillPages }),
      toggleProject: (id) =>
        set((s) => ({
          expandedProjects: { ...s.expandedProjects, [id]: !(s.expandedProjects[id] ?? true) },
        })),
    }),
    {
      name: "zowncode.ui",
      version: 2,
      migrate: (old, version) => (version < 2 ? fromFirst(old as First) : (old as UiState)),
      merge: (saved, now) => {
        const kept = { ...now, ...(saved as Partial<UiState>) };
        const layouts = Object.fromEntries(
          Object.entries(kept.layouts ?? {}).map(([id, a]) => [
            id,
            cleaned(a, MADE.get(id) ?? plain, (p) => !isOwn(p) || !!kept.ownWidgets?.[p]),
          ]),
        );
        const known = MADE.has(kept.layoutId) || !!layouts[kept.layoutId];
        return {
          ...kept,
          building: null,
          layouts,
          layoutId: known ? kept.layoutId : DEFAULT_LAYOUT,
        };
      },
      storage: keptByMain(),
      partialize: (s) => ({
        sidebar: s.sidebar,
        sidebarWidth: s.sidebarWidth,
        settingsNav: s.settingsNav,
        layoutId: s.layoutId,
        layouts: s.layouts,
        ownLayouts: s.ownLayouts,
        ownWidgets: s.ownWidgets,
        awayDocks: s.awayDocks,
        effects: s.effects,
        background: s.background,
        stillPages: s.stillPages,
        showEdits: s.showEdits,
        expandedProjects: s.expandedProjects,
        keepProjects: s.keepProjects,
        projectsBy: s.projectsBy,
        compares: s.compares,
        newsSeen: s.newsSeen,
        pages: s.pages,
        defaultApproval: s.defaultApproval,
        defaultMode: s.defaultMode,
        ownCopies: s.ownCopies,
        theme: s.theme,
        darkTheme: s.darkTheme,
        lightTheme: s.lightTheme,
        accent: s.accent,
        glow: s.glow,
        corners: s.corners,
        zoom: s.zoom,
        chatText: s.chatText,
        uiFont: s.uiFont,
        codeFont: s.codeFont,
        hiddenLogins: s.hiddenLogins,
      }),
    },
  ),
);

const COMFORT = 460;
const GIVE = 0.92;

const NONE: ReadonlySet<PanelId> = new Set();
export const wantsMore = (reading: UiState["reading"]): ReadonlySet<PanelId> => {
  const on = (Object.keys(reading) as PanelId[]).filter((id) => reading[id]);
  return on.length > 0 ? new Set(on) : NONE;
};

function isSqueezed(
  s: Placed & Pick<UiState, "view" | "reading" | "sidebarWidth">,
  width: number,
): boolean {
  if (s.view !== "chat") return false;
  const a = arrangementOf(s);
  const more = wantsMore(s.reading);
  let need = COMFORT;
  for (const side of ["left", "right"] as const) {
    const d = a[side];
    if (!d.open || d.groups.length === 0) continue;
    need += (isWide(d, more) ? d.wide : d.size) * GIVE;
  }
  return need > COMFORT && width - s.sidebarWidth - FRAME_W < need;
}

export function useViewport(): { width: number; height: number } {
  const [size, setSize] = useState(() => ({
    width: window.innerWidth,
    height: window.innerHeight,
  }));
  useEffect(() => {
    const on = () => setSize({ width: window.innerWidth, height: window.innerHeight });
    window.addEventListener("resize", on);
    return () => window.removeEventListener("resize", on);
  }, []);
  return size;
}

const isCollapsed = (s: UiState, width: number) =>
  s.sidebar === "closed" || (s.sidebar === "auto" && isSqueezed(s, width));

const roomIn = (s: UiState, { width, height }: { width: number; height: number }) => ({
  width: width - (isCollapsed(s, width) ? RAIL_W : s.sidebarWidth) - FRAME_W,
  height: height - TITLEBAR_H - FRAME_H,
});

export function fitNow(): Fit {
  const s = useUi.getState();
  const size = { width: window.innerWidth, height: window.innerHeight };
  return fitted(arrangementOf(s), roomIn(s, size), wantsMore(s.reading));
}

export function useFit() {
  const size = useViewport();
  const a = useArrangement();
  const reading = useUi((s) => s.reading);
  const width = useUi((s) => roomIn(s, size).width);
  const room = { width, height: size.height - TITLEBAR_H - FRAME_H };
  return { room, fit: fitted(a, room, wantsMore(reading)) };
}

export function useSidebarCollapsed(): boolean {
  const { width } = useViewport();
  return useUi((s) => isCollapsed(s, width));
}

export const useArrangement = () => useUi(arrangementOf);
export const usePanelVisible = (id: PanelId) => useUi((s) => isVisible(arrangementOf(s), id));

export function useResolvedTheme(): "nocturne" | "dawn" {
  const choice = useUi((s) => s.theme);
  const [prefersLight, setPrefersLight] = useState(
    () =>
      typeof window !== "undefined" && window.matchMedia("(prefers-color-scheme: light)").matches,
  );
  useEffect(() => {
    const mq = window.matchMedia("(prefers-color-scheme: light)");
    const on = () => setPrefersLight(mq.matches);
    mq.addEventListener("change", on);
    return () => mq.removeEventListener("change", on);
  }, []);
  if (choice === "system") return prefersLight ? "dawn" : "nocturne";
  return choice;
}

const themeFrom = (
  s: Pick<UiState, "darkTheme" | "lightTheme" | "accent">,
  kind: ThemeKind,
): Theme => withAccent(themeOf(kind === "dawn" ? s.lightTheme : s.darkTheme, kind), s.accent);

export function useTheme(): Theme {
  const kind = useResolvedTheme();
  const id = useUi((s) => (kind === "dawn" ? s.lightTheme : s.darkTheme));
  const accent = useUi((s) => s.accent);
  return useMemo(() => withAccent(themeOf(id, kind), accent), [id, kind, accent]);
}

export const currentTheme = (): Theme =>
  themeFrom(
    useUi.getState(),
    document.documentElement.dataset.theme === "dawn" ? "dawn" : "nocturne",
  );

interface First {
  sidebarCollapsed?: boolean;
  rightPanelOpen?: boolean;
  rightTab?: PanelId;
  panelWidth?: number;
  panelWide?: number;
  layout?: string;
  colors?: string;
}

export function fromFirst(old: First): Partial<UiState> {
  const {
    sidebarCollapsed,
    rightPanelOpen,
    rightTab,
    panelWidth,
    panelWide,
    layout,
    colors,
    ...rest
  } = old;
  const layoutId = layout && MADE.has(layout) ? layout : DEFAULT_LAYOUT;
  let a = MADE.get(layoutId) as Arrangement;
  if (panelWidth) a = sized(a, "right", panelWidth, false);
  if (panelWide) a = sized(a, "right", panelWide, true);
  if (rightTab) a = shown(a, rightTab);
  a = { ...a, right: { ...a.right, open: !!rightPanelOpen } };
  return {
    ...rest,
    sidebar: sidebarCollapsed ? "closed" : "auto",
    layoutId,
    layouts: { [layoutId]: a },
    ...(colors ? { darkTheme: colors, lightTheme: `${colors}-light` } : {}),
  };
}
