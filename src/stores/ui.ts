import { useEffect, useState } from "react";
import { create } from "zustand";
import { createJSONStorage, persist } from "zustand/middleware";
import type { PaletteId } from "@/lib/palettes";
import type { ApprovalMode } from "@/lib/types";

export type EffectsLevel = "full" | "reduced" | "off";
export type ThemeChoice = "system" | "nocturne" | "dawn";
export type BackgroundKind = "aurora" | "veil" | "grainient" | "none";
export type ChatLayout = "focused" | "wide" | "cockpit";
export type RightTab = "changes" | "terminal" | "files" | "plan";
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
  | "appearance"
  | "shortcuts"
  | "data"
  | "about";
export type MainView = "chat" | "memories" | "skills" | "models" | "stats" | "project";
export type ModelsTab = "store" | "media" | "installed";
export type ProjectTab = "overview" | "files" | "instructions" | "tools";

interface UiState {
  sidebarCollapsed: boolean;
  rightPanelOpen: boolean;
  rightTab: RightTab;
  panelWidth: number;
  panelWide: number;
  setPanelWidth: (width: number, wide: boolean) => void;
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
  projectFile: string | null;
  setProjectFile: (path: string | null) => void;
  effects: EffectsLevel;
  background: BackgroundKind;
  stillPages: boolean;
  layout: ChatLayout;
  setLayout: (layout: ChatLayout) => void;
  roomy: boolean;
  expandedProjects: Record<string, boolean>;
  defaultApproval: ApprovalMode;
  ownCopies: boolean;
  setOwnCopies: (on: boolean) => void;
  theme: ThemeChoice;
  setTheme: (t: ThemeChoice) => void;
  colors: PaletteId;
  setColors: (p: PaletteId) => void;
  setDefaultApproval: (m: ApprovalMode) => void;

  toggleSidebar: () => void;
  setRightPanel: (open: boolean, tab?: RightTab) => void;
  toggleRightPanel: () => void;
  setPalette: (open: boolean) => void;
  openSettings: (section?: SettingsSection) => void;
  closeSettings: () => void;
  setView: (view: MainView) => void;
  setEffects: (effects: EffectsLevel) => void;
  setBackground: (background: BackgroundKind) => void;
  setStillPages: (stillPages: boolean) => void;
  toggleProject: (id: string) => void;
}

export const useUi = create<UiState>()(
  persist(
    (set) => ({
      sidebarCollapsed: false,
      rightPanelOpen: false,
      rightTab: "changes",
      panelWidth: 340,
      panelWide: 560,
      setPanelWidth: (width, wide) => set(wide ? { panelWide: width } : { panelWidth: width }),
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
          projectFile: s.projectId === projectId ? s.projectFile : null,
        })),
      setProjectTab: (projectTab) => set({ projectTab }),
      projectFile: null,
      setProjectFile: (projectFile) => set({ projectFile }),
      effects: "full",
      background: "aurora",
      stillPages: false,
      layout: "cockpit",
      setLayout: (layout) => set({ layout }),
      roomy: false,
      expandedProjects: {},
      defaultApproval: "auto_edit",
      ownCopies: false,
      setOwnCopies: (ownCopies) => set({ ownCopies }),
      theme: "nocturne",
      setTheme: (theme) => set({ theme }),
      colors: "iris",
      setColors: (colors) => set({ colors }),
      setDefaultApproval: (defaultApproval) => set({ defaultApproval }),

      toggleSidebar: () =>
        set((s) => {
          const squeezed = isSqueezed(s.rightPanelOpen && s.view === "chat", window.innerWidth);
          return s.sidebarCollapsed || squeezed
            ? { sidebarCollapsed: false, rightPanelOpen: squeezed ? false : s.rightPanelOpen }
            : { sidebarCollapsed: true };
        }),
      setRightPanel: (open, tab) =>
        set((s) => ({ rightPanelOpen: open, rightTab: tab ?? s.rightTab })),
      toggleRightPanel: () => set((s) => ({ rightPanelOpen: !s.rightPanelOpen })),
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
      version: 1,
      storage: createJSONStorage(() => {
        try {
          return localStorage;
        } catch {
          return sessionStorage;
        }
      }),
      partialize: (s) => ({
        sidebarCollapsed: s.sidebarCollapsed,
        rightPanelOpen: s.rightPanelOpen,
        rightTab: s.rightTab,
        panelWidth: s.panelWidth,
        panelWide: s.panelWide,
        effects: s.effects,
        background: s.background,
        stillPages: s.stillPages,
        layout: s.layout,
        expandedProjects: s.expandedProjects,
        defaultApproval: s.defaultApproval,
        ownCopies: s.ownCopies,
        theme: s.theme,
        colors: s.colors,
        hiddenLogins: s.hiddenLogins,
      }),
    },
  ),
);

export const SIDEBAR_W = 264;
export const RAIL_W = 52;
const FRAME_W = 16;
const PANEL_W = 300;
const MIN_CHAT_W = 500;

const isSqueezed = (panelOpen: boolean, width: number) =>
  panelOpen && width - SIDEBAR_W - FRAME_W - PANEL_W < MIN_CHAT_W;

export function useViewportWidth(): number {
  const [width, setWidth] = useState(() => window.innerWidth);
  useEffect(() => {
    const on = () => setWidth(window.innerWidth);
    window.addEventListener("resize", on);
    return () => window.removeEventListener("resize", on);
  }, []);
  return width;
}

export function useSidebarCollapsed(): boolean {
  const chosen = useUi((s) => s.sidebarCollapsed);
  const panelOpen = useUi((s) => s.rightPanelOpen && s.view === "chat");
  const width = useViewportWidth();
  return chosen || isSqueezed(panelOpen, width);
}

export function useRightPanelMax(): number {
  const collapsed = useSidebarCollapsed();
  const width = useViewportWidth();
  return Math.max(PANEL_W, width - (collapsed ? RAIL_W : SIDEBAR_W) - FRAME_W - MIN_CHAT_W);
}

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
