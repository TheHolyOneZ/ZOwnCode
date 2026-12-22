import {
  ArrowLeft,
  ChevronRight,
  FileCode2,
  FilePlus2,
  FolderGit2,
  FolderTree,
  GitCompareArrows,
  ListChecks,
  RotateCcw,
  Undo2,
} from "lucide-react";
import { Suspense, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Tip } from "@/components/ui/tooltip";
import { cn } from "@/lib/cn";
import { basename, dirname } from "@/lib/format";
import { errorMessage, ipc } from "@/lib/ipc";
import { lazyView } from "@/lib/lazyView";
import { inTauri, modKey } from "@/lib/platform";
import { lastPlan, lastTodos, readPlan } from "@/lib/todos";
import type { ChangedFile, Chat, DiffLine, Project } from "@/lib/types";
import { useActiveChat, useChats } from "@/stores/chats";
import { useChatCopies, useCopies } from "@/stores/copies";
import { type RightTab, useRightPanelMax, useUi } from "@/stores/ui";
import { DiffView } from "../chat/parts/DiffView";
import { Markdown } from "../chat/parts/Markdown";
import { TodoList } from "../chat/parts/TodoCard";
import { Delta } from "../chat/parts/ToolCalls";
import { requestMention } from "../composer/Mentions";
import { fileActions } from "../projects/actions";
import { FileTree } from "../projects/FileTree";
import { ProjectIcon } from "../projects/ProjectIcon";
import { CommitCard, useCommits } from "./CommitCard";
import { CopyCard } from "./CopyCard";

const TerminalTab = lazyView(() => import("./TerminalTab"), "TerminalTab");

const TABS: { value: RightTab; label: string }[] = [
  { value: "changes", label: "Changes" },
  { value: "terminal", label: "Terminal" },
  { value: "files", label: "Files" },
  { value: "plan", label: "Plan" },
];
const MIN_WIDTH = 300;

export function RightPanel() {
  const tab = useUi((s) => s.rightTab);
  const chat = useActiveChat();
  const [shown, setShown] = useState<{ chatId: string; file: ChangedFile } | null>(null);
  const diffOf = shown && shown.chatId === chat?.id ? shown.file : null;

  // biome-ignore lint/correctness/useExhaustiveDependencies: reset on chat/tab change
  useEffect(() => setShown(null), [chat?.id, tab]);

  const wide = tab === "terminal" || (tab === "changes" && diffOf !== null);
  const maxWidth = useRightPanelMax();
  const chosen = useUi((s) => (wide ? s.panelWide : s.panelWidth));
  const width = Math.max(MIN_WIDTH, Math.min(chosen, maxWidth));
  const aside = useRef<HTMLElement>(null);

  return (
    <aside
      ref={aside}
      aria-label="Side panel"
      className="relative z-10 flex shrink-0 flex-col border-l border-line bg-(--panel)"
      style={{ width }}
    >
      <Grip
        width={width}
        max={maxWidth}
        onMove={(w) => {
          if (aside.current) aside.current.style.width = `${w}px`;
        }}
        onDone={(w) => useUi.getState().setPanelWidth(w, wide)}
      />
      <Tabs />
      {tab === "terminal" && (
        <div className="min-h-0 flex-1">
          <Suspense fallback={<LoadingRows />}>
            <TerminalTab />
          </Suspense>
        </div>
      )}
      <div
        role="tabpanel"
        aria-label={TABS.find((t) => t.value === tab)?.label}
        className={cn("min-h-0 flex-1 overflow-y-auto p-2", tab === "terminal" && "hidden")}
      >
        {tab === "changes" &&
          (chat ? (
            diffOf ? (
              <DiffDetail chatId={chat.id} file={diffOf} onBack={() => setShown(null)} />
            ) : (
              <ChangesTab chat={chat} onOpen={(file) => setShown({ chatId: chat.id, file })} />
            )
          ) : (
            <Placeholder
              icon={GitCompareArrows}
              text="Files the agent changes in this chat appear here."
            />
          ))}
        {tab === "files" && <FilesTab />}
        {tab === "plan" && <PlanTab />}
      </div>
    </aside>
  );
}

function Tabs() {
  const tab = useUi((s) => s.rightTab);
  const setRight = useUi((s) => s.setRightPanel);
  const list = useRef<HTMLDivElement>(null);
  const walk = (e: React.KeyboardEvent) => {
    const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
    if (!step) return;
    e.preventDefault();
    const at = (TABS.findIndex((t) => t.value === tab) + step + TABS.length) % TABS.length;
    setRight(true, TABS[at].value);
    list.current?.querySelectorAll<HTMLElement>("[role=tab]")[at]?.focus();
  };
  return (
    <div
      ref={list}
      role="tablist"
      aria-label="Side panel"
      onKeyDown={walk}
      className="flex h-10 shrink-0 items-stretch gap-4 border-b border-line px-3.5"
    >
      {TABS.map((t, i) => {
        const on = t.value === tab;
        return (
          <Tip key={t.value} label={t.label} keys={[modKey, String(i + 1)]}>
            <button
              type="button"
              role="tab"
              aria-selected={on}
              tabIndex={on ? 0 : -1}
              onClick={() => setRight(true, t.value)}
              className={cn(
                "relative text-ui transition-colors",
                on
                  ? "text-fg after:absolute after:inset-x-0 after:-bottom-px after:h-[1.5px] after:bg-iris"
                  : "text-fg-3 hover:text-fg",
              )}
            >
              {t.label}
            </button>
          </Tip>
        );
      })}
    </div>
  );
}

function Grip({
  width,
  max,
  onMove,
  onDone,
}: {
  width: number;
  max: number;
  onMove: (width: number) => void;
  onDone: (width: number) => void;
}) {
  const from = useRef<{ x: number; width: number } | null>(null);
  const clamp = (w: number) => Math.round(Math.max(MIN_WIDTH, Math.min(max, w)));
  const at = (e: React.PointerEvent) =>
    from.current ? clamp(from.current.width + from.current.x - e.clientX) : width;
  return (
    // biome-ignore lint/a11y/useSemanticElements: a splitter that can be dragged and moved with the arrow keys
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label="Side panel width"
      aria-valuenow={width}
      aria-valuemin={MIN_WIDTH}
      aria-valuemax={max}
      tabIndex={0}
      onPointerDown={(e) => {
        from.current = { x: e.clientX, width };
        e.currentTarget.setPointerCapture(e.pointerId);
      }}
      onPointerMove={(e) => {
        if (from.current) onMove(at(e));
      }}
      onPointerUp={(e) => {
        const next = at(e);
        from.current = null;
        if (next !== width) onDone(next);
      }}
      onKeyDown={(e) => {
        const step = { ArrowLeft: 24, ArrowRight: -24 }[e.key];
        if (!step) return;
        e.preventDefault();
        onDone(clamp(width + step));
      }}
      className="group/grip absolute inset-y-0 -left-[3px] z-20 w-[6px] cursor-col-resize outline-none"
    >
      <span className="absolute inset-y-0 left-[2px] w-px bg-iris opacity-0 transition-opacity group-hover/grip:opacity-100 group-focus-visible/grip:opacity-100 group-active/grip:opacity-100" />
    </div>
  );
}

function useChanges(chatId: string) {
  const bump = useChats((s) => s.changes[chatId] ?? 0);
  const [files, setFiles] = useState<ChangedFile[] | null>(null);
  const reload = useCallback(() => {
    if (!inTauri) {
      setFiles([]);
      return;
    }
    ipc
      .listChanges(chatId)
      .then(setFiles)
      .catch((e) => {
        setFiles([]);
        toast.error(errorMessage(e));
      });
  }, [chatId]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: refetch when the agent touches files
  useEffect(reload, [reload, bump]);
  return { files, reload };
}

function ChangesTab({ chat, onOpen }: { chat: Chat; onOpen: (f: ChangedFile) => void }) {
  const chatId = chat.id;
  const { files, reload } = useChanges(chatId);
  const copies = useChatCopies(chatId);
  const [confirmAll, setConfirmAll] = useState(false);
  const repos = useCommits(chatId);
  const committed = useMemo(() => new Set(repos.flatMap((r) => r.committed)), [repos]);

  useEffect(() => {
    if (!confirmAll) return;
    const t = setTimeout(() => setConfirmAll(false), 3500);
    return () => clearTimeout(t);
  }, [confirmAll]);

  if (files === null) return <LoadingRows />;
  const card =
    copies.length > 0 ? (
      <CopyCard chat={chat} copies={copies} waiting={files.length} />
    ) : (
      <OfferCopy chat={chat} />
    );
  if (files.length === 0)
    return (
      <div>
        {copies.length > 0 && card}
        <Placeholder
          icon={GitCompareArrows}
          text={
            copies.length > 0
              ? "Nothing here that the project doesn't have yet."
              : "No changes yet. Edits the agent makes in this chat show up here."
          }
        >
          {copies.length === 0 && card}
        </Placeholder>
      </div>
    );

  const added = files.reduce((n, c) => n + c.added, 0);
  const removed = files.reduce((n, c) => n + c.removed, 0);

  const revertAll = async () => {
    if (!confirmAll) return setConfirmAll(true);
    setConfirmAll(false);
    try {
      const n = await ipc.revertAll(chatId);
      toast.success(`Reverted ${n} ${n === 1 ? "file" : "files"}`);
    } catch (e) {
      toast.error(errorMessage(e));
    }
    reload();
  };

  const revertFile = async (f: ChangedFile) => {
    try {
      await ipc.revertFile(chatId, f.path);
      toast.success(`Reverted ${basename(f.display)}`);
    } catch (e) {
      toast.error(errorMessage(e));
    }
    reload();
  };

  return (
    <div>
      {copies.length > 0 && card}
      <div className="flex h-9 items-center justify-between pr-0.5 pl-1.5">
        <span className="text-ui text-fg-2">
          {files.length} {files.length === 1 ? "file" : "files"}{" "}
          <Delta added={added} removed={removed} className="ml-1" />
        </span>
        <Button
          variant="ghost"
          size="xs"
          onClick={revertAll}
          className={cn(confirmAll && "bg-rose/10 text-rose hover:bg-rose/15 hover:text-rose")}
        >
          <RotateCcw /> {confirmAll ? "Click again to revert all" : "Revert all"}
        </Button>
      </div>
      <div className="flex flex-col gap-px">
        {files.map((c) => (
          <div
            key={c.path}
            className="group relative flex h-8 items-center rounded-ctl px-1.5 transition-colors hover:bg-glass"
          >
            <button
              type="button"
              onClick={() => onOpen(c)}
              title={c.display}
              className="flex min-w-0 flex-1 items-center gap-2 text-left"
            >
              {c.status === "created" ? (
                <FilePlus2 className="size-4 shrink-0 text-mint" strokeWidth={1.7} />
              ) : (
                <FileCode2 className="size-4 shrink-0 text-fg-4" strokeWidth={1.7} />
              )}
              <span className="min-w-0 flex-1 truncate text-ui">
                <span className="text-fg">{basename(c.display)}</span>
                <span className="ml-1.5 text-2xs text-fg-4">{dirname(c.display)}</span>
              </span>
              {committed.has(c.path) && (
                <span className="shrink-0 text-2xs text-fg-4 group-focus-within:invisible group-hover:invisible">
                  Committed
                </span>
              )}
              <Delta
                added={c.added}
                removed={c.removed}
                className="group-focus-within:invisible group-hover:invisible"
              />
            </button>
            <Tip label={c.status === "created" ? "Delete this new file" : "Revert file"}>
              <button
                type="button"
                aria-label="Revert file"
                onClick={() => revertFile(c)}
                className="absolute top-1 right-1 grid size-6 place-items-center rounded-[4px] text-fg-4 opacity-0 group-focus-within:opacity-100 group-hover:opacity-100 hover:bg-glass-2 hover:text-fg focus-visible:opacity-100"
              >
                <Undo2 className="size-3.5" />
              </button>
            </Tip>
          </div>
        ))}
      </div>
      {repos.some((r) => r.open.length > 0) && !["running", "waiting"].includes(chat.status) && (
        <div className="mt-3 flex flex-col gap-2">
          {repos.map((r) => (
            <CommitCard key={r.root} chatId={chatId} repo={r} several={repos.length > 1} />
          ))}
        </div>
      )}
      {copies.length === 0 && <div className="mt-3 pl-0.5">{card}</div>}
    </div>
  );
}

function OfferCopy({ chat }: { chat: Chat }) {
  const [busy, setBusy] = useState(false);
  if (chat.projectIds.length === 0 || !inTauri) return null;
  return (
    <Tip label="The chat goes on in a separate copy of the project. Your files stay as they are until you bring its changes over.">
      <Button
        variant="ghost"
        size="xs"
        disabled={busy || chat.status !== "idle"}
        className="-ml-2 text-fg-3"
        onClick={async () => {
          setBusy(true);
          await useCopies.getState().start(chat.id);
          setBusy(false);
        }}
      >
        <FolderGit2 /> Give this chat its own copy
      </Button>
    </Tip>
  );
}

function DiffDetail({
  chatId,
  file,
  onBack,
}: {
  chatId: string;
  file: ChangedFile;
  onBack: () => void;
}) {
  const bump = useChats((s) => s.changes[chatId] ?? 0);
  const [lines, setLines] = useState<DiffLine[] | null>(null);

  // biome-ignore lint/correctness/useExhaustiveDependencies: refetch when the file changes again
  useEffect(() => {
    if (!inTauri) {
      setLines([
        { kind: "hunk", text: "@@ -1,3 +1,4 @@" },
        { kind: "ctx", text: "use std::path::Path;", oldNo: 1, newNo: 1 },
        { kind: "add", text: "use globset::Glob;", newNo: 2 },
        { kind: "ctx", text: "", oldNo: 2, newNo: 3 },
      ] as DiffLine[]);
      return;
    }
    ipc
      .fileDiff(chatId, file.path)
      .then(setLines)
      .catch((e) => {
        setLines([]);
        toast.error(errorMessage(e));
      });
  }, [chatId, file.path, bump]);

  return (
    <div>
      <div className="flex h-9 items-center gap-1.5">
        <Button variant="ghost" size="xs" onClick={onBack} aria-label="Back to changes">
          <ArrowLeft />
        </Button>
        <span className="min-w-0 flex-1 truncate font-mono text-[12px]">
          <span className="text-fg-4">{dirname(file.display) && `${dirname(file.display)}/`}</span>
          <span className="text-fg">{basename(file.display)}</span>
        </span>
        <Delta added={file.added} removed={file.removed} className="pr-1" />
      </div>
      <div className="pt-1">
        {lines === null ? (
          <LoadingRows />
        ) : lines.length === 0 ? (
          <p className="px-2 py-6 text-center text-ui text-fg-3">
            This file is back to how it was.
          </p>
        ) : (
          <DiffView lines={lines} name={file.path} tall />
        )}
      </div>
    </div>
  );
}

function FilesTab() {
  const chat = useActiveChat();
  const draftIds = useChats((s) => s.draft.projectIds);
  const projects = useChats((s) => s.projects);
  const ids = chat?.projectIds ?? draftIds;
  const copies = useChatCopies(chat?.id);
  const attached = useMemo(() => projects.filter((p) => ids.includes(p.id)), [projects, ids]);

  if (attached.length === 0) {
    return (
      <Placeholder icon={FolderTree} text="Attach a project to this chat to browse its files." />
    );
  }
  return (
    <div className="flex flex-col gap-2">
      {attached.map((p) => (
        <ProjectTree
          key={p.id}
          project={p}
          chatId={copies.some((c) => c.projectId === p.id) ? chat?.id : undefined}
          defaultOpen={attached.length === 1}
        />
      ))}
      <p className="px-2 pt-1 text-2xs text-fg-4">Click a file to mention it in your message.</p>
    </div>
  );
}

function ProjectTree({
  project,
  chatId,
  defaultOpen,
}: {
  project: Project;
  chatId?: string;
  defaultOpen: boolean;
}) {
  const [open, setOpen] = useState(defaultOpen);
  return (
    <div>
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        className="flex h-8 w-full items-center gap-2 rounded-ctl px-1.5 text-left text-ui text-fg-2 transition-colors hover:bg-glass"
      >
        <ChevronRight
          className={cn("size-3.5 text-fg-4 transition-transform", open && "rotate-90")}
        />
        <ProjectIcon project={project} size={16} />
        <span className="truncate font-medium">{project.name}</span>
      </button>
      {open && (
        <div className="pl-3">
          <FileTree
            project={project}
            chatId={chatId}
            dense
            onPick={(e) => requestMention(e.path)}
            menu={(e) =>
              fileActions(project, e, {
                onMention: e.dir ? undefined : () => requestMention(e.path),
                onPreview: chatId
                  ? undefined
                  : () => useUi.getState().openProject(project.id, "files"),
                chatId,
              })
            }
          />
        </div>
      )}
    </div>
  );
}

function PlanTab() {
  const chat = useActiveChat();
  const items = useChats((s) => lastTodos(chat ? s.messages[chat.id] : undefined));
  const input = useChats((s) => lastPlan(chat ? s.messages[chat.id] : undefined));
  const plan = useMemo(() => readPlan(input), [input]);

  if (!items || items.length === 0) {
    if (plan)
      return (
        <div className="selectable flex flex-col gap-3 p-1.5 text-ui">
          {plan.summary && (
            <div className="text-fg-2 [&_.prose-chat]:text-ui">
              <Markdown text={plan.summary} />
            </div>
          )}
          <ol className="flex flex-col gap-2">
            {plan.steps.map((step, i) => (
              <li key={i} className="flex gap-2.5">
                <span className="w-4 shrink-0 text-right text-fg-4 tabular-nums">{i + 1}</span>
                <div className="min-w-0 flex-1 text-fg [&_.prose-chat]:text-ui">
                  <Markdown text={step} />
                </div>
              </li>
            ))}
          </ol>
        </div>
      );
    return (
      <Placeholder
        icon={ListChecks}
        text="When the agent works through several steps, its plan shows up here."
      />
    );
  }
  return (
    <div className="p-1.5">
      <TodoList items={items} working={chat?.status === "running" || chat?.status === "waiting"} />
    </div>
  );
}

function LoadingRows() {
  return (
    <div className="flex flex-col gap-2 p-2">
      {[70, 55, 80].map((w) => (
        <div
          key={w}
          className="h-3.5 animate-pulse rounded-[4px] bg-glass-2"
          style={{ width: `${w}%` }}
        />
      ))}
    </div>
  );
}

function Placeholder({
  icon: Icon,
  text,
  children,
}: {
  icon: typeof FolderTree;
  text: string;
  children?: React.ReactNode;
}) {
  return (
    <div className="flex flex-col items-start gap-2.5 px-2 pt-2">
      <Icon className="size-4 text-fg-4" strokeWidth={1.7} />
      <p className="max-w-[300px] text-ui text-fg-3">{text}</p>
      {children}
    </div>
  );
}
