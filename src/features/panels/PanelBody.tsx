import { memo, Suspense, useEffect } from "react";
import { Limits } from "@/features/cockpit/Limits";
import { Idle, Run } from "@/features/cockpit/Run";
import { type PanelId, placeOf } from "@/lib/arrange";
import { lazyView } from "@/lib/lazyView";
import { isInside, within } from "@/lib/paths";
import { useActiveChat, useChats, useModel } from "@/stores/chats";
import { useFiles } from "@/stores/files";
import { arrangementOf, useUi } from "@/stores/ui";
import { requestMention } from "../composer/Mentions";
import { LoadingRows } from "./bits";
import { ChangesPanel } from "./ChangesPanel";
import { PlanPanel } from "./PlanPanel";

const Workspace = lazyView(() => import("../files/Workspace"), "Workspace");
const TerminalTab = lazyView(() => import("../terminal/TerminalTab"), "TerminalTab");

export const PanelBody = memo(function PanelBody({ id }: { id: PanelId }) {
  return <Suspense fallback={<LoadingRows />}>{bodyOf(id)}</Suspense>;
});

function bodyOf(id: PanelId) {
  switch (id) {
    case "changes":
      return <ChangesPanel />;
    case "plan":
      return <PlanPanel />;
    case "terminal":
      return <TerminalTab />;
    case "files":
      return <FilesPanel />;
    case "editor":
      return <EditorPanel />;
    case "limits":
      return <LimitsPanel />;
    case "run":
      return <RunPanel />;
  }
}

function mention(path: string, _dir: boolean, lines?: string) {
  useUi.getState().setBigPanel(null);
  const { places } = useFiles.getState();
  const home = places.find((p) => p.kind === "project" && isInside(path, p.path));
  const name = home ? within(path, home.path).replaceAll("\\", "/") : path;
  requestAnimationFrame(() => requestMention(`${name || path}${lines ?? ""}`));
}

function FilesPanel() {
  const chat = useActiveChat();
  const split = useUi((s) => !!placeOf(arrangementOf(s), "editor"));
  const reading = useFiles((s) => s.pane === "doc" && s.docs.length > 0) && !split;
  const setReading = useUi((s) => s.setReading);
  useEffect(() => setReading("files", reading), [reading, setReading]);
  useEffect(() => () => setReading("files", false), [setReading]);
  return (
    <Workspace
      chatId={chat?.id}
      part={split ? "tree" : "both"}
      onMention={mention}
      className="h-full"
    />
  );
}

function EditorPanel() {
  const chat = useActiveChat();
  return <Workspace chatId={chat?.id} part="doc" onMention={mention} className="h-full" />;
}

function useShownModel() {
  const chat = useActiveChat();
  const draft = useChats((s) => s.draft.model);
  return useModel(chat?.model ?? draft);
}

function Instrument({ children }: { children: React.ReactNode }) {
  return (
    <div className="h-full overflow-y-auto px-4 py-4">
      <div className="mx-auto w-full max-w-[290px] [&_[role=img]]:mx-auto [&_[role=img]]:max-w-[230px]">
        {children}
      </div>
    </div>
  );
}

function LimitsPanel() {
  const model = useShownModel();
  return (
    <Instrument>
      <Limits model={model} />
    </Instrument>
  );
}

function RunPanel() {
  const chat = useActiveChat();
  const model = useShownModel();
  return (
    <Instrument>{chat ? <Run key={chat.id} chat={chat} model={model} /> : <Idle />}</Instrument>
  );
}
