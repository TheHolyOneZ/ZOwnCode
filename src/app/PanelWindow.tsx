import { CornerUpLeft, Link2, Link2Off } from "lucide-react";
import { LazyMotion, MotionConfig } from "motion/react";
import { Suspense, useEffect, useState } from "react";
import { Toaster } from "sonner";
import { CrashGuard } from "@/components/CrashGuard";
import { BackgroundFx } from "@/components/effects/BackgroundFx";
import { Button } from "@/components/ui/button";
import { Tip, TooltipProvider } from "@/components/ui/tooltip";
import { useCarry } from "@/features/files/carry";
import { useMeta } from "@/features/panels/meta";
import { PanelBody } from "@/features/panels/PanelBody";
import { Controls } from "@/features/titlebar/WindowControls";
import { isWidget, type PanelId } from "@/lib/arrange";
import { cn } from "@/lib/cn";
import { ipc } from "@/lib/ipc";
import { lazyView } from "@/lib/lazyView";
import { nameOf } from "@/lib/paths";
import { isMac } from "@/lib/platform";
import { SPEC } from "@/lib/windows";
import { useActiveChat, useChats } from "@/stores/chats";
import { useFiles } from "@/stores/files";
import { useUi } from "@/stores/ui";
import { setFollows } from "./sync";
import { useBoot } from "./useBoot";
import { useLook } from "./useLook";

const CloseDialog = lazyView(() => import("@/features/files/DocView"), "CloseDialog");
const ClashDialog = lazyView(() => import("@/features/files/ClashDialog"), "ClashDialog");
const motionFeatures = () => import("@/lib/motionFeatures").then((m) => m.default);

const NO_CHAT = new Set<PanelId>(["accounts", "cost", "time", "tools", "chats", "clock", "editor"]);

export function PanelWindow() {
  const id = SPEC?.panel as PanelId;
  const effects = useUi((s) => s.effects);
  const closing = useFiles((s) => !!s.closing);
  const clash = useCarry((s) => !!s.clash);
  const chat = useActiveChat();
  const project = useChats((s) =>
    s.projects.find((p) => p.id === (chat?.projectIds ?? s.draft.projectIds)[0]),
  );
  const [follows, setOn] = useState(true);
  const { label, icon: Icon } = useMeta()(id);
  const name = SPEC?.path ? nameOf(SPEC.path) : label;
  const about = SPEC?.path || NO_CHAT.has(id) ? undefined : (chat?.title ?? project?.name);
  const theme = useLook();
  useBoot();
  useEffect(() => {
    void ipc.setWindowTitle(about ? `${name}, ${about}` : name).catch(() => {});
  }, [name, about]);
  return (
    <LazyMotion features={motionFeatures} strict>
      <MotionConfig reducedMotion={effects === "off" ? "always" : "user"}>
        <TooltipProvider>
          <BackgroundFx />
          <div className="relative z-10 flex h-full flex-col bg-desk/35">
            <header
              data-tauri-drag-region
              className={cn(
                "flex h-10 shrink-0 items-center gap-2 text-ui",
                isMac ? "pl-[86px]" : "pl-3.5",
              )}
            >
              <Icon className="pointer-events-none size-3.5 shrink-0 text-iris" strokeWidth={1.8} />
              <span className="pointer-events-none shrink-0 font-medium text-fg">{name}</span>
              {about && (
                <span className="pointer-events-none min-w-0 truncate text-fg-4">{about}</span>
              )}
              <div className="ml-auto flex h-full shrink-0 items-center">
                {about && (
                  <Tip
                    label={
                      follows
                        ? "Follows the chat in the main window. Click to stay with this one"
                        : "Stays with this chat. Click to follow again"
                    }
                  >
                    <Button
                      size="icon-sm"
                      aria-label="Follow the main window"
                      aria-pressed={follows}
                      className={cn(follows && "text-iris")}
                      onClick={() => {
                        setFollows(!follows);
                        setOn(!follows);
                      }}
                    >
                      {follows ? <Link2 /> : <Link2Off />}
                    </Button>
                  </Tip>
                )}
                {!SPEC?.path && (
                  <Tip label="Put it back">
                    <Button
                      size="icon-sm"
                      aria-label="Put it back"
                      className="mr-1.5"
                      onClick={() => void ipc.closeWindow()}
                    >
                      <CornerUpLeft />
                    </Button>
                  </Tip>
                )}
                <Controls />
              </div>
            </header>
            <main
              className={cn(
                "sheet mx-1.5 mb-1.5 min-h-0 flex-1 overflow-hidden rounded-panel bg-(--panel)",
                isWidget(id) && "pt-2",
                (id === "changes" || id === "plan") && "overflow-y-auto p-2",
              )}
            >
              <CrashGuard scope="panel">
                <Suspense fallback={null}>
                  <PanelBody id={id} />
                </Suspense>
              </CrashGuard>
            </main>
          </div>
          <Suspense fallback={null}>
            {closing && <CloseDialog />}
            {clash && <ClashDialog />}
          </Suspense>
          <Toaster
            theme={theme.kind === "dawn" ? "light" : "dark"}
            position="bottom-right"
            toastOptions={{
              className:
                "!bg-float !border-0 !text-fg !rounded-card !shadow-pop !font-sans !text-ui",
            }}
          />
        </TooltipProvider>
      </MotionConfig>
    </LazyMotion>
  );
}
