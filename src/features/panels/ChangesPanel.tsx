import {
  ArrowLeft,
  Check,
  FileCode2,
  FilePlus2,
  FolderGit2,
  GitCompareArrows,
  RotateCcw,
  Search,
  SquareArrowOutUpRight,
  Undo2,
  X,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Portions } from "@/components/ui/portions";
import { Tip } from "@/components/ui/tooltip";
import { type ChangePart, partsOf } from "@/lib/changeParts";
import { changedFiles, forgetChangedFiles, useChangeCount } from "@/lib/changes";
import { cn } from "@/lib/cn";
import { basename, dirname } from "@/lib/format";
import { errorMessage, ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { ChangedFile, ChangeHits, Chat, DiffLine } from "@/lib/types";
import { useActiveChat, useChats } from "@/stores/chats";
import { useChatCopies, useCopies } from "@/stores/copies";
import { openInPanel } from "@/stores/files";
import { isKept, stampOf, useReviewed } from "@/stores/reviewed";
import { useUi } from "@/stores/ui";
import { DiffView } from "../chat/parts/DiffView";
import { Delta } from "../chat/parts/ToolCalls";
import { LoadingRows, Placeholder } from "./bits";
import { CommitCard, useCommits } from "./CommitCard";
import { CopyCard } from "./CopyCard";
import { ShareCard, useSharing } from "./ShareCard";

export function ChangesPanel() {
  const chat = useActiveChat();
  const [reading, setReading] = useState(false);
  const tell = useUi((s) => s.setReading);
  useEffect(() => tell("changes", reading), [reading, tell]);
  useEffect(() => () => tell("changes", false), [tell]);
  return <ChangesOf chat={chat} onReading={setReading} />;
}

export function ChangesOf({
  chat,
  onReading,
}: {
  chat: Chat | undefined;
  onReading?: (on: boolean) => void;
}) {
  const [shown, setShown] = useState<{ chatId: string; file: ChangedFile } | null>(null);
  const diffOf = shown && shown.chatId === chat?.id ? shown.file : null;
  const [query, setQuery] = useState("");

  // biome-ignore lint/correctness/useExhaustiveDependencies: another chat starts with its list
  useEffect(() => {
    setShown(null);
    setQuery("");
  }, [chat?.id]);
  const reading = diffOf !== null;
  useEffect(() => onReading?.(reading), [reading, onReading]);

  if (!chat)
    return (
      <Placeholder
        icon={GitCompareArrows}
        text="Files the agent changes in this chat appear here."
      />
    );
  if (diffOf)
    return <DiffDetail chatId={chat.id} file={diffOf} find={query} onBack={() => setShown(null)} />;
  return (
    <ChangesTab
      chat={chat}
      query={query}
      onQuery={setQuery}
      onOpen={(file) => setShown({ chatId: chat.id, file })}
    />
  );
}

function useChanges(chatId: string) {
  const bump = useChangeCount(chatId);
  const [files, setFiles] = useState<ChangedFile[] | null>(null);
  const load = useCallback(() => {
    if (!inTauri) {
      setFiles([]);
      return;
    }
    changedFiles(chatId, bump)
      .then(setFiles)
      .catch((e) => {
        setFiles([]);
        toast.error(errorMessage(e));
      });
  }, [chatId, bump]);
  useEffect(load, [load]);
  const reload = () => {
    forgetChangedFiles();
    load();
  };
  return { files, reload };
}

function useHits(chatId: string, query: string): Map<string, ChangeHits> | null {
  const bump = useChangeCount(chatId);
  const [found, setFound] = useState<Map<string, ChangeHits> | null>(null);
  const q = query.trim();
  // biome-ignore lint/correctness/useExhaustiveDependencies: search again when files change
  useEffect(() => {
    if (q.length < 2 || !inTauri) {
      setFound(null);
      return;
    }
    let gone = false;
    const timer = setTimeout(() => {
      ipc
        .searchChanges(chatId, q)
        .then((list) => !gone && setFound(new Map(list.map((h) => [h.path, h]))))
        .catch(() => !gone && setFound(new Map()));
    }, 140);
    return () => {
      gone = true;
      clearTimeout(timer);
    };
  }, [chatId, q, bump]);
  return found;
}

function ChangesTab({
  chat,
  query,
  onQuery,
  onOpen,
}: {
  chat: Chat;
  query: string;
  onQuery: (q: string) => void;
  onOpen: (f: ChangedFile) => void;
}) {
  const chatId = chat.id;
  const { files, reload } = useChanges(chatId);
  const hits = useHits(chatId, query);
  const copies = useChatCopies(chatId);
  const [confirmAll, setConfirmAll] = useState(false);
  const repos = useCommits(chatId);
  const reviewed = useReviewed((s) => s.byChat[chatId]);
  const { repos: sharing, look } = useSharing(
    chatId,
    repos.reduce((n, r) => n + r.committed.length, 0),
  );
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
  const q = query.trim();
  const low = q.toLowerCase();
  const matching = q
    ? files.filter((c) => c.display.toLowerCase().includes(low) || hits?.has(c.path))
    : files;
  const seen = (c: ChangedFile) => Number(isKept(reviewed?.[c.path], c));
  const listed = [...matching].sort((a, b) => seen(a) - seen(b));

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
      <div className="well mb-1.5 flex h-7 items-center gap-1.5 rounded-ctl pr-1 pl-2 focus-within:shadow-[inset_0_0_0_1px_var(--iris)]">
        <Search className="size-3.5 shrink-0 text-fg-4" strokeWidth={1.8} />
        <input
          value={query}
          spellCheck={false}
          aria-label="Search the changes"
          placeholder="Search file names and changed code"
          onChange={(e) => onQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.key !== "Escape" || !query) return;
            e.stopPropagation();
            onQuery("");
          }}
          className="min-w-0 flex-1 bg-transparent text-[12.5px] text-fg outline-none placeholder:text-fg-4"
        />
        {query && (
          <button
            type="button"
            aria-label="Clear the search"
            onClick={() => onQuery("")}
            className="grid size-5 place-items-center rounded-[4px] text-fg-4 hover:text-fg"
          >
            <X className="size-3" strokeWidth={2} />
          </button>
        )}
      </div>
      {q && listed.length === 0 && (
        <p className="px-1.5 py-3 text-ui text-fg-3">No changed file or line has “{q}” in it.</p>
      )}
      <div className="flex flex-col gap-px">
        <Portions key={`${chatId} ${q}`} items={listed}>
          {(c) => (
            <div key={c.path}>
              <div className="group relative flex h-8 items-center rounded-ctl px-1.5 transition-colors hover:bg-glass">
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
                  {isKept(reviewed?.[c.path], c) && (
                    <Check
                      aria-label="Looked at and kept"
                      className="size-3.5 shrink-0 text-mint group-focus-within:invisible group-hover:invisible"
                      strokeWidth={2.4}
                    />
                  )}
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
              <HitLines hits={hits?.get(c.path)} query={q} onOpen={() => onOpen(c)} />
            </div>
          )}
        </Portions>
      </div>
      {repos.some((r) => r.open.length > 0) && !["running", "waiting"].includes(chat.status) && (
        <div className="mt-3 flex flex-col gap-2">
          {repos.map((r) => (
            <CommitCard key={r.root} chatId={chatId} repo={r} several={repos.length > 1} />
          ))}
        </div>
      )}
      {sharing.length > 0 && !["running", "waiting"].includes(chat.status) && (
        <div className="mt-2 flex flex-col gap-2">
          {sharing.map((r) => (
            <ShareCard
              key={r.root}
              chatId={chatId}
              repo={r}
              several={sharing.length > 1}
              onDone={look}
            />
          ))}
        </div>
      )}
      {copies.length === 0 && <div className="mt-3 pl-0.5">{card}</div>}
    </div>
  );
}

function HitLines({
  hits,
  query,
  onOpen,
}: {
  hits: ChangeHits | undefined;
  query: string;
  onOpen: () => void;
}) {
  if (!hits || !query) return null;
  return (
    <div className="pb-1.5">
      {hits.lines.map((l) => {
        const at = l.text.toLowerCase().indexOf(query.toLowerCase());
        const from = at > 40 ? at - 24 : l.text.length - l.text.trimStart().length;
        return (
          <button
            key={`${l.kind}${l.newNo ?? l.oldNo}`}
            type="button"
            onClick={onOpen}
            className="flex h-[22px] w-full items-center gap-2 rounded-[5px] pr-2 pl-7 text-left font-mono text-[11.5px] text-fg-3 hover:bg-glass hover:text-fg-2"
          >
            <span className={cn("w-2 shrink-0", l.kind === "add" ? "text-mint" : "text-rose")}>
              {l.kind === "add" ? "+" : "−"}
            </span>
            <span className="truncate whitespace-pre">
              {l.text.slice(Math.min(from, at), at)}
              <mark className="rounded-[2px] bg-iris/28 text-fg">
                {l.text.slice(at, at + query.length)}
              </mark>
              {l.text.slice(at + query.length)}
            </span>
          </button>
        );
      })}
      {hits.more > 0 && (
        <button type="button" onClick={onOpen} className="pl-11 text-2xs text-fg-4 hover:text-fg-2">
          {hits.more} more {hits.more === 1 ? "line" : "lines"}
        </button>
      )}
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
  find,
  onBack,
}: {
  chatId: string;
  file: ChangedFile;
  find: string;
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

  const { keep, again } = useReviewed.getState();
  const seen = useReviewed((s) => s.byChat[chatId]?.[file.path]);
  const list = useMemo(() => partsOf(lines ?? []), [lines]);
  const kept = useMemo(() => new Set(seen?.parts), [seen]);
  const all = file.added + file.removed;
  const whole = (parts: string[]) =>
    list.length > 0 &&
    list.reduce((n, p) => n + p.old.length + p.new.length, 0) >= all &&
    list.every((p) => parts.includes(p.id))
      ? stampOf(file)
      : undefined;
  const mark = (ids: string[]) => {
    const parts = [...(seen?.parts ?? []), ...ids];
    keep(chatId, file.path, parts, whole(parts));
  };
  const actions =
    file.status === "modified"
      ? {
          list,
          kept,
          onKeep: (p: ChangePart) => mark([p.id]),
          onAgain: (p: ChangePart) => again(chatId, file.path, p.id),
          onUndo: (p: ChangePart) =>
            void ipc
              .undoChange(chatId, file.path, p.at, p.old, p.new)
              .then(() => toast.success("Undone"))
              .catch((e) => toast.error(errorMessage(e))),
        }
      : undefined;
  const isDone = isKept(seen, file);
  const keepFile = () => {
    keep(
      chatId,
      file.path,
      list.map((p) => p.id),
      stampOf(file),
    );
    onBack();
  };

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
        {!isDone && (
          <Tip label="These changes are fine. Marks the file and goes back to the list">
            <Button size="xs" onClick={keepFile}>
              <Check /> Keep all
            </Button>
          </Tip>
        )}
        {file.status !== "deleted" && (
          <Tip label="Open this file">
            <Button
              size="icon-sm"
              aria-label="Open this file"
              onClick={() =>
                void openInPanel(file.path, lines?.find((l) => l.kind === "add")?.newNo)
              }
            >
              <SquareArrowOutUpRight />
            </Button>
          </Tip>
        )}
      </div>
      <div className="pt-1">
        {lines === null ? (
          <LoadingRows />
        ) : lines.length === 0 ? (
          <p className="px-2 py-6 text-center text-ui text-fg-3">
            This file is back to how it was.
          </p>
        ) : (
          <DiffView lines={lines} name={file.path} find={find} tall parts={actions} />
        )}
      </div>
    </div>
  );
}
