import { Check, CircleAlert, Info, TriangleAlert } from "lucide-react";
import { LazyMotion, MotionConfig } from "motion/react";
import { Suspense, useEffect, useRef } from "react";
import { Toaster } from "sonner";
import { CrashGuard } from "@/components/CrashGuard";
import { BackgroundFx } from "@/components/effects/BackgroundFx";
import { Signal } from "@/components/effects/Signal";
import { TooltipProvider } from "@/components/ui/tooltip";
import { ChatStage } from "@/features/chat/ChatStage";
import { useFromTerminal } from "@/features/chat/fromTerminal";
import { useCarry } from "@/features/files/carry";
import { useAdding } from "@/features/projects/adding";
import { Sidebar, SidebarLine } from "@/features/sidebar/Sidebar";
import { Titlebar } from "@/features/titlebar/Titlebar";
import { useEditing } from "@/features/widgets/editing";
import { MIN_CHAT } from "@/lib/arrange";
import { cn } from "@/lib/cn";
import { ipc } from "@/lib/ipc";
import { lazyView, preloadViews } from "@/lib/lazyView";
import { IS_MAIN } from "@/lib/windows";
import { useActiveChat, useChats } from "@/stores/chats";
import { useFiles } from "@/stores/files";
import { usePlanned } from "@/stores/planned";
import { useArrangement, useFit, useUi } from "@/stores/ui";
import { useGlobalShortcuts } from "./shortcuts";
import { useBoot } from "./useBoot";
import { useLook } from "./useLook";

const MemoriesView = lazyView(() => import("@/features/memories/MemoriesView"), "MemoriesView");
const Builder = lazyView(() => import("@/features/build/Builder"), "Builder");
const WidgetDialog = lazyView(() => import("@/features/widgets/WidgetDialog"), "WidgetDialog");
const SkillsView = lazyView(() => import("@/features/skills/SkillsView"), "SkillsView");
const ModelsView = lazyView(() => import("@/features/models/ModelsView"), "ModelsView");
const StatsView = lazyView(() => import("@/features/stats/StatsView"), "StatsView");
const ProjectsView = lazyView(() => import("@/features/projects/ProjectsView"), "ProjectsView");
const CloseDialog = lazyView(() => import("@/features/files/DocView"), "CloseDialog");
const ClashDialog = lazyView(() => import("@/features/files/ClashDialog"), "ClashDialog");
const AddFolders = lazyView(() => import("@/features/projects/AddFolders"), "AddFolders");
const CompareView = lazyView(() => import("@/features/compare/CompareView"), "CompareView");
const NewsView = lazyView(() => import("@/features/news/NewsView"), "NewsView");
const PlannedView = lazyView(() => import("@/features/planned/PlannedView"), "PlannedView");
const PlanForm = lazyView(() => import("@/features/planned/PlanForm"), "PlanForm");
const TerminalChats = lazyView(() => import("@/features/chat/TerminalChats"), "TerminalChats");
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
  const adding = useAdding((x) => !!x.looks);
  const fromTerminal = useFromTerminal((s) => s.open);
  const planning = usePlanned((s) => s.form !== null);
  const closing = useFiles((x) => !!x.closing);
  const clash = useCarry((x) => !!x.clash);
  const settingsOpen = useUi((s) => s.settingsOpen);
  const blank = useChats((s) => s.activeChatId === null) && view === "chat";
  const still = useUi((s) => s.stillPages) && !blank;
  useGlobalShortcuts();
  useBoot();
  const title = useActiveChat()?.title;
  useEffect(() => {
    if (!IS_MAIN) void ipc.setWindowTitle(title ?? "ZOwnCode").catch(() => {});
  }, [title]);
  useEffect(() => preloadViews(), []);

  const theme = useLook();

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
                        {view === "projects" && <ProjectsView />}
                        {view === "compare" && <CompareView />}
                        {view === "news" && <NewsView />}
                        {view === "planned" && <PlannedView />}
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
          <OnceOpened open={closing}>
            <CloseDialog />
          </OnceOpened>
          <OnceOpened open={clash}>
            <ClashDialog />
          </OnceOpened>
          <OnceOpened open={adding}>
            <AddFolders />
          </OnceOpened>
          <OnceOpened open={planning}>
            <PlanForm />
          </OnceOpened>
          <OnceOpened open={fromTerminal}>
            <TerminalChats />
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
