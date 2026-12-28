import { Check, CircleAlert, Info, TriangleAlert } from "lucide-react";
import { LazyMotion, MotionConfig } from "motion/react";
import { Suspense, useEffect, useRef } from "react";
import { Toaster } from "sonner";
import { CrashGuard } from "@/components/CrashGuard";
import { BackgroundFx } from "@/components/effects/BackgroundFx";
import { Signal } from "@/components/effects/Signal";
import { TooltipProvider } from "@/components/ui/tooltip";
import { ChatStage } from "@/features/chat/ChatStage";
import { startCarry } from "@/features/files/carry";
import { Sidebar, SidebarLine } from "@/features/sidebar/Sidebar";
import { Titlebar } from "@/features/titlebar/Titlebar";
import { useEditing } from "@/features/widgets/editing";
import { MIN_CHAT } from "@/lib/arrange";
import { cn } from "@/lib/cn";
import { lazyView, preloadViews } from "@/lib/lazyView";
import { useChats } from "@/stores/chats";
import { followDesktop } from "@/stores/desktop";
import { startLater } from "@/stores/later";
import { useLimits } from "@/stores/limits";
import { useLocal } from "@/stores/local";
import { useMedia } from "@/stores/media";
import { usePlan } from "@/stores/plan";
import { useArrangement, useFit, useUi } from "@/stores/ui";
import { useUsage } from "@/stores/usage";
import { useGlobalShortcuts } from "./shortcuts";
import { useLook } from "./useLook";

const MemoriesView = lazyView(() => import("@/features/memories/MemoriesView"), "MemoriesView");
const Builder = lazyView(() => import("@/features/build/Builder"), "Builder");
const WidgetDialog = lazyView(() => import("@/features/widgets/WidgetDialog"), "WidgetDialog");
const SkillsView = lazyView(() => import("@/features/skills/SkillsView"), "SkillsView");
const ModelsView = lazyView(() => import("@/features/models/ModelsView"), "ModelsView");
const StatsView = lazyView(() => import("@/features/stats/StatsView"), "StatsView");
const ProjectView = lazyView(() => import("@/features/projects/ProjectView"), "ProjectView");
const Dock = lazyView(() => import("@/features/panels/Dock"), "Dock");
const BigPanel = lazyView(() => import("@/features/panels/Dock"), "BigPanel");
const DragLayer = lazyView(() => import("@/features/panels/dragging"), "DragLayer");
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
  const { room, fit } = useFit();
  const mirrored = useArrangement().sidebar === "right";
  const chatting = view === "chat";
  const bigPanel = useUi((s) => s.bigPanel);
  const big = chatting ? bigPanel : null;
  const docks = chatting && !big;
  const effects = useUi((s) => s.effects);
  const paletteOpen = useUi((s) => s.paletteOpen);
  const building = useUi((x) => !!x.building);
  const editing = useEditing((x) => x.open);
  const settingsOpen = useUi((s) => s.settingsOpen);
  const blank = useChats((s) => s.activeChatId === null) && view === "chat";
  const still = useUi((s) => s.stillPages) && !blank;
  useGlobalShortcuts();
  useEffect(() => preloadViews(), []);

  const theme = useLook();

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
    void useLocal.getState().start();
    useMedia.getState().start();
    startLater();
    startCarry();
    void useUsage.getState().loadPrices();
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
            <div
              className={cn(
                "flex min-h-0 flex-1 gap-1 px-1.5 pb-1.5",
                mirrored && "flex-row-reverse",
              )}
            >
              <CrashGuard scope="sidebar">
                <Sidebar />
                <SidebarLine right={mirrored} />
              </CrashGuard>
              <div
                data-page={still ? "still" : blank ? "start" : "open"}
                className="sheet relative flex min-w-0 flex-1 flex-col overflow-hidden rounded-panel"
              >
                <div className="flex min-h-0 flex-1">
                  {docks && fit.left > 0 && (
                    <CrashGuard scope="panel">
                      <Suspense fallback={null}>
                        <Dock side="left" size={fit.left} max={room.width - MIN_CHAT - fit.right} />
                      </Suspense>
                    </CrashGuard>
                  )}
                  <main
                    data-stage
                    className={cn("page-dim relative min-w-0 flex-1", big && "hidden")}
                  >
                    <CrashGuard key={view} scope={view}>
                      <Suspense fallback={null}>
                        {view === "chat" && (
                          <div className={cn("contents", building && "invisible")}>
                            <ChatStage />
                          </div>
                        )}
                        {view === "chat" && building && <Builder />}
                        {view === "memories" && <MemoriesView />}
                        {view === "skills" && <SkillsView />}
                        {view === "models" && <ModelsView />}
                        {view === "stats" && <StatsView />}
                        {view === "project" && <ProjectView />}
                      </Suspense>
                    </CrashGuard>
                  </main>
                  {(big || (docks && fit.right > 0)) && (
                    <CrashGuard scope="panel">
                      <Suspense fallback={null}>
                        {big ? (
                          <BigPanel id={big} />
                        ) : (
                          <Dock
                            side="right"
                            size={fit.right}
                            max={room.width - MIN_CHAT - fit.left}
                          />
                        )}
                      </Suspense>
                    </CrashGuard>
                  )}
                </div>
                {docks && fit.bottom > 0 && (
                  <CrashGuard scope="panel">
                    <Suspense fallback={null}>
                      <Dock side="bottom" size={fit.bottom} max={room.height - 260} />
                    </Suspense>
                  </CrashGuard>
                )}
                <Signal />
              </div>
            </div>
          </div>
          <Suspense fallback={null}>
            <DragLayer />
          </Suspense>
          <OnceOpened open={editing}>
            <WidgetDialog />
          </OnceOpened>
          <OnceOpened open={paletteOpen}>
            <CommandPalette />
          </OnceOpened>
          <OnceOpened open={settingsOpen}>
            <SettingsDialog />
          </OnceOpened>
          <Toaster
            theme={theme.kind === "dawn" ? "light" : "dark"}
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
