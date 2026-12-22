import { Check, CircleAlert, Info, TriangleAlert } from "lucide-react";
import { LazyMotion, MotionConfig } from "motion/react";
import { Suspense, useEffect, useLayoutEffect, useRef } from "react";
import { Toaster } from "sonner";
import { CrashGuard } from "@/components/CrashGuard";
import { BackgroundFx } from "@/components/effects/BackgroundFx";
import { Signal } from "@/components/effects/Signal";
import { TooltipProvider } from "@/components/ui/tooltip";
import { ChatStage } from "@/features/chat/ChatStage";
import { Sidebar } from "@/features/sidebar/Sidebar";
import { Titlebar } from "@/features/titlebar/Titlebar";
import { lazyView, preloadViews } from "@/lib/lazyView";
import { applyPalette, PALETTES } from "@/lib/palettes";
import { useChats } from "@/stores/chats";
import { followDesktop } from "@/stores/desktop";
import { startLater } from "@/stores/later";
import { useLimits } from "@/stores/limits";
import { useLocal } from "@/stores/local";
import { useMedia } from "@/stores/media";
import { usePlan } from "@/stores/plan";
import { useResolvedTheme, useUi } from "@/stores/ui";
import { startAutoUpdates } from "@/stores/update";
import { useGlobalShortcuts } from "./shortcuts";

const MemoriesView = lazyView(() => import("@/features/memories/MemoriesView"), "MemoriesView");
const SkillsView = lazyView(() => import("@/features/skills/SkillsView"), "SkillsView");
const ModelsView = lazyView(() => import("@/features/models/ModelsView"), "ModelsView");
const StatsView = lazyView(() => import("@/features/stats/StatsView"), "StatsView");
const ProjectView = lazyView(() => import("@/features/projects/ProjectView"), "ProjectView");
const RightPanel = lazyView(() => import("@/features/panels/RightPanel"), "RightPanel");
const CommandPalette = lazyView(
  () => import("@/features/palette/CommandPalette"),
  "CommandPalette",
);
const SettingsDialog = lazyView(
  () => import("@/features/settings/SettingsDialog"),
  "SettingsDialog",
);

const TOAST_ICONS = {
  success: <Check className="size-4 text-mint" strokeWidth={2.2} />,
  error: <CircleAlert className="size-4 text-rose" strokeWidth={2} />,
  warning: <TriangleAlert className="size-4 text-amber" strokeWidth={2} />,
  info: <Info className="size-4 text-fg-3" strokeWidth={2} />,
};

const motionFeatures = () => import("@/lib/motionFeatures").then((m) => m.default);

function OnceOpened({ open, children }: { open: boolean; children: React.ReactNode }) {
  const seen = useRef(false);
  if (open) seen.current = true;
  return seen.current ? <Suspense fallback={null}>{children}</Suspense> : null;
}

export function App() {
  const view = useUi((s) => s.view);
  const rightOpen = useUi((s) => s.rightPanelOpen);
  const effects = useUi((s) => s.effects);
  const paletteOpen = useUi((s) => s.paletteOpen);
  const settingsOpen = useUi((s) => s.settingsOpen);
  const blank = useChats((s) => s.activeChatId === null) && view === "chat";
  const still = useUi((s) => s.stillPages) && !blank;
  useGlobalShortcuts();
  useEffect(() => preloadViews(), []);

  const theme = useResolvedTheme();
  useEffect(() => {
    document.documentElement.dataset.effects = effects;
  }, [effects]);
  const colors = useUi((s) => s.colors);
  useLayoutEffect(() => {
    document.documentElement.dataset.theme = theme;
    applyPalette(PALETTES[colors] ?? PALETTES.iris, theme);
  }, [theme, colors]);

  useEffect(() => {
    const onMenu = (e: MouseEvent) => {
      if (e.defaultPrevented || (import.meta.env.DEV && e.shiftKey)) return;
      const t = e.target as HTMLElement | null;
      if (t?.closest("input, textarea, [contenteditable='true']")) return;
      if (window.getSelection()?.toString().trim()) return;
      e.preventDefault();
    };
    window.addEventListener("contextmenu", onMenu);
    return () => window.removeEventListener("contextmenu", onMenu);
  }, []);

  useEffect(() => {
    useChats
      .getState()
      .hydrate()
      .then(followDesktop)
      .catch((e) => console.error("hydrate failed", e));
    void startAutoUpdates();
    void useLocal.getState().start();
    useMedia.getState().start();
    startLater();
  }, []);

  useEffect(() => {
    void usePlan.getState().load();
    void useLimits.getState().load();
    let last = Date.now();
    const check = () => {
      if (document.visibilityState !== "visible" || Date.now() - last < 4 * 60_000) return;
      last = Date.now();
      void usePlan.getState().refreshUsage();
    };
    const timer = setInterval(check, 60_000);
    window.addEventListener("focus", check);
    return () => {
      clearInterval(timer);
      window.removeEventListener("focus", check);
    };
  }, []);

  return (
    <LazyMotion features={motionFeatures} strict>
      <MotionConfig reducedMotion={effects === "off" ? "always" : "user"}>
        <TooltipProvider>
          <BackgroundFx />
          <div className="relative z-10 flex h-full flex-col bg-desk/35">
            <Titlebar />
            <div className="flex min-h-0 flex-1 gap-1 px-1.5 pb-1.5">
              <CrashGuard scope="sidebar">
                <Sidebar />
              </CrashGuard>
              <div
                data-page={still ? "still" : blank ? "start" : "open"}
                className="sheet relative flex min-w-0 flex-1 overflow-hidden rounded-panel"
              >
                <main className="page-dim relative min-w-0 flex-1">
                  <CrashGuard key={view} scope={view}>
                    <Suspense fallback={null}>
                      {view === "chat" && <ChatStage />}
                      {view === "memories" && <MemoriesView />}
                      {view === "skills" && <SkillsView />}
                      {view === "models" && <ModelsView />}
                      {view === "stats" && <StatsView />}
                      {view === "project" && <ProjectView />}
                    </Suspense>
                  </CrashGuard>
                </main>
                <CrashGuard scope="panel">
                  {rightOpen && view === "chat" && (
                    <Suspense fallback={null}>
                      <RightPanel />
                    </Suspense>
                  )}
                </CrashGuard>
                <Signal />
              </div>
            </div>
          </div>
          <OnceOpened open={paletteOpen}>
            <CommandPalette />
          </OnceOpened>
          <OnceOpened open={settingsOpen}>
            <SettingsDialog />
          </OnceOpened>
          <Toaster
            theme={theme === "dawn" ? "light" : "dark"}
            position="bottom-right"
            icons={TOAST_ICONS}
            toastOptions={{
              className:
                "!bg-float !border-0 !text-fg !rounded-card !shadow-pop !font-sans !text-ui",
              actionButtonStyle: {
                background: "var(--glass-2)",
                color: "var(--fg)",
                fontWeight: 500,
              },
            }}
          />
        </TooltipProvider>
      </MotionConfig>
    </LazyMotion>
  );
}
