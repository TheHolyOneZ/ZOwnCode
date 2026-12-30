import {
  ArrowDown,
  ArrowUp,
  GitBranch,
  GitCommitHorizontal,
  Loader2,
  Pin,
  Plus,
  RefreshCw,
} from "lucide-react";
import { useEffect, useState } from "react";
import { ContextActions } from "@/components/ui/actions";
import { Button } from "@/components/ui/button";
import { LIST, ROW, SectionHead } from "@/components/ui/page";
import { Tip } from "@/components/ui/tooltip";
import { StatusDot } from "@/features/sidebar/StatusDot";
import { cn } from "@/lib/cn";
import { relativeTime } from "@/lib/format";
import { join } from "@/lib/paths";
import type { Chat, GitChange, GitSummary, Memory, Project, ProjectOverview } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { useFiles } from "@/stores/files";
import { useMemories } from "@/stores/memories";
import { useUi } from "@/stores/ui";
import { chatActions, chatIn } from "./actions";

function ago(ts: number) {
  const r = relativeTime(ts);
  if (r === "now") return "just now";
  if (/^\d+[mhdw]$/.test(r)) return `${r} ago`;
  return new Date(ts).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

const MODE_LABEL: Record<string, string> = { plan: "Plan", ask: "Ask", architect: "Architect" };

function ChatRow({ chat }: { chat: Chat }) {
  const open = () => {
    useChats.getState().selectChat(chat.id);
    useUi.getState().setView("chat");
  };
  const live = chat.status === "running" || chat.status === "waiting";
  return (
    <ContextActions actions={() => chatActions(chat)}>
      <button
        type="button"
        onClick={open}
        className={cn(
          ROW,
          "group flex h-9 w-full items-center gap-3 px-3.5 text-left transition-colors hover:bg-glass-2 data-[state=open]:bg-glass-2",
        )}
      >
        {(live || chat.status === "error") && <StatusDot status={chat.status} />}
        <span className="min-w-0 flex-1 truncate text-ui text-fg-2 group-hover:text-fg">
          {chat.title}
        </span>
        {MODE_LABEL[chat.mode] && (
          <span className="text-2xs text-fg-4">{MODE_LABEL[chat.mode]}</span>
        )}
        {chat.pinned && <Pin className="size-3 text-fg-4" strokeWidth={2} />}
        <span className="w-8 shrink-0 text-right text-2xs text-fg-4 tabular-nums">
          {relativeTime(chat.updatedAt)}
        </span>
      </button>
    </ContextActions>
  );
}

function Chats({ project }: { project: Project }) {
  const chats = useChats((s) => s.chats);
  const mine = chats
    .filter((c) => c.projectIds.includes(project.id))
    .sort((a, b) => b.updatedAt - a.updatedAt);
  const [all, setAll] = useState(false);
  const shown = all ? mine : mine.slice(0, 7);
  const running = mine.filter((c) => c.status === "running" || c.status === "waiting").length;
  return (
    <section>
      <SectionHead
        title="Chats"
        note={
          mine.length === 0
            ? undefined
            : running
              ? `${mine.length}, ${running} working now`
              : String(mine.length)
        }
        action={
          <Button size="xs" variant="ghost" onClick={() => chatIn(project.id)}>
            <Plus /> New chat
          </Button>
        }
      />
      {mine.length === 0 ? (
        <p className="max-w-[60ch] text-ui leading-relaxed text-fg-3">
          No chats here yet. A new chat in this project can read and change its files.
        </p>
      ) : (
        <div className={LIST}>
          {shown.map((c) => (
            <ChatRow key={c.id} chat={c} />
          ))}
          {mine.length > 7 && (
            <button
              type="button"
              onClick={() => setAll((a) => !a)}
              className="h-8 w-full px-3.5 text-left text-2xs text-fg-3 transition-colors hover:bg-glass hover:text-fg"
            >
              {all ? "Show fewer" : `Show all ${mine.length}`}
            </button>
          )}
        </div>
      )}
    </section>
  );
}

function AddMemory({ project }: { project: Project }) {
  const create = useMemories((s) => s.create);
  const [value, setValue] = useState("");
  const [saving, setSaving] = useState(false);
  const save = async () => {
    const content = value.trim();
    if (!content || saving) return;
    setSaving(true);
    const m = await create({ content, scope: "project", projectId: project.id });
    setSaving(false);
    if (m) setValue("");
  };
  return (
    <form
      className="flex items-center gap-2 pr-1.5"
      onSubmit={(e) => {
        e.preventDefault();
        void save();
      }}
    >
      <input
        value={value}
        onChange={(e) => setValue(e.target.value)}
        aria-label={`Something to remember for ${project.name}`}
        placeholder="Add something the agent should remember here"
        className="h-9 min-w-0 flex-1 bg-transparent px-3.5 text-ui text-fg outline-none placeholder:text-fg-4"
      />
      {value.trim() && (
        <Button type="submit" size="xs" variant="secondary" disabled={saving}>
          Remember
        </Button>
      )}
    </form>
  );
}

function Memories({ project }: { project: Project }) {
  const { memories, loaded, load } = useMemories();
  useEffect(() => {
    if (!loaded) void load();
  }, [loaded, load]);
  const mine = memories.filter(
    (m: Memory) => m.status === "active" && m.scope === "project" && m.projectId === project.id,
  );
  return (
    <section>
      <SectionHead
        title="Memories"
        note="Known in every chat here"
        action={
          <Button
            size="xs"
            variant="ghost"
            onClick={() => useUi.getState().openMemories(project.id)}
          >
            Manage
          </Button>
        }
      />
      <div className={LIST}>
        {mine.slice(0, 6).map((m) => (
          <div key={m.id} className={cn(ROW, "flex items-start gap-3 px-3.5 py-2")}>
            <p className="selectable line-clamp-3 min-w-0 flex-1 text-ui leading-5 text-fg-2">
              {m.content}
            </p>
            {m.pinned && <Pin className="mt-1 size-3 shrink-0 text-fg-4" strokeWidth={2} />}
          </div>
        ))}
        {mine.length > 6 && (
          <button
            type="button"
            onClick={() => useUi.getState().openMemories(project.id)}
            className={cn(
              ROW,
              "h-8 w-full px-3.5 text-left text-2xs text-fg-3 transition-colors hover:bg-glass hover:text-fg",
            )}
          >
            {mine.length - 6} more in Memories
          </button>
        )}
        <AddMemory project={project} />
      </div>
    </section>
  );
}

const STATUS: Record<string, { letter: string; cls: string; label: string }> = {
  modified: { letter: "M", cls: "text-amber bg-amber/12", label: "Modified" },
  added: { letter: "A", cls: "text-mint bg-mint/12", label: "Added" },
  deleted: { letter: "D", cls: "text-rose bg-rose/12", label: "Deleted" },
  renamed: { letter: "R", cls: "text-iris bg-iris/12", label: "Renamed" },
  untracked: { letter: "U", cls: "text-fg-3 bg-glass-2", label: "New, not tracked yet" },
  conflict: { letter: "!", cls: "text-rose bg-rose/20", label: "Merge conflict" },
};

function ChangeRow({ change, onOpen }: { change: GitChange; onOpen?: () => void }) {
  const s = STATUS[change.status] ?? STATUS.modified;
  const cut = change.path.lastIndexOf("/");
  const dir = cut >= 0 ? change.path.slice(0, cut + 1) : "";
  const name = cut >= 0 ? change.path.slice(cut + 1) : change.path;
  return (
    <button
      type="button"
      onClick={onOpen}
      disabled={!onOpen}
      className="flex h-7 w-full items-center gap-2.5 rounded-ctl px-2 text-left transition-colors enabled:hover:bg-glass-2"
    >
      <Tip label={`${s.label}${change.staged ? ", staged" : ""}`}>
        <span
          className={cn(
            "grid size-[18px] shrink-0 place-items-center rounded-[5px] font-mono text-[10.5px] font-semibold",
            s.cls,
          )}
        >
          {s.letter}
        </span>
      </Tip>
      <span className="min-w-0 truncate font-mono text-[12px]">
        <span className="text-fg-4">{dir}</span>
        <span className={change.status === "deleted" ? "text-fg-3 line-through" : "text-fg-2"}>
          {name}
        </span>
      </span>
    </button>
  );
}

function Git({
  project,
  git,
  loading,
  onRefresh,
}: {
  project: Project;
  git: GitSummary | null | undefined;
  loading: boolean;
  onRefresh: () => void;
}) {
  const openFile = (path: string) => {
    useUi.getState().openProject(project.id, "files");
    void useFiles.getState().open(join(project.path, path));
  };
  return (
    <aside className={cn(LIST, "p-4")}>
      <div className="flex items-center justify-between gap-2">
        <h2 className="flex min-w-0 items-center gap-2 text-ui font-medium text-fg">
          <GitBranch className="size-4 shrink-0 text-fg-3" strokeWidth={1.8} />
          {git === undefined ? (
            "Git"
          ) : git === null ? (
            "No repository"
          ) : (
            <span className="truncate font-mono text-[12.5px]">
              {git.branch ?? "Detached HEAD"}
            </span>
          )}
        </h2>
        <Tip label="Refresh">
          <Button
            size="icon-sm"
            variant="subtle"
            aria-label="Refresh git status"
            onClick={onRefresh}
          >
            <RefreshCw className={cn(loading && "animate-spin")} />
          </Button>
        </Tip>
      </div>

      {git === undefined && (
        <div className="flex h-24 items-center justify-center text-fg-4">
          <Loader2 className="size-4 animate-spin" />
        </div>
      )}

      {git === null && (
        <p className="mt-2 text-ui leading-relaxed text-fg-3">
          This folder isn't a git repository, or git isn't installed. Changes the agent makes can
          still be reviewed and reverted from a chat's Changes panel.
        </p>
      )}

      {git && (
        <>
          <p className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-2xs text-fg-4">
            {git.upstream ? (
              <span>
                Tracking <span className="font-mono text-fg-3">{git.upstream}</span>
              </span>
            ) : (
              <span>No upstream branch</span>
            )}
            {git.ahead > 0 && (
              <Tip label={`${git.ahead} ${git.ahead === 1 ? "commit" : "commits"} not pushed`}>
                <span className="flex items-center gap-0.5 text-fg-3 tabular-nums">
                  <ArrowUp className="size-3" strokeWidth={2.2} />
                  {git.ahead}
                </span>
              </Tip>
            )}
            {git.behind > 0 && (
              <Tip label={`${git.behind} ${git.behind === 1 ? "commit" : "commits"} to pull`}>
                <span className="flex items-center gap-0.5 text-fg-3 tabular-nums">
                  <ArrowDown className="size-3" strokeWidth={2.2} />
                  {git.behind}
                </span>
              </Tip>
            )}
          </p>

          <div className="mt-4">
            <h3 className="text-2xs text-fg-3">
              {git.changeCount === 0
                ? "Nothing uncommitted"
                : `${git.changeCount} uncommitted ${git.changeCount === 1 ? "change" : "changes"}`}
            </h3>
            {git.changes.length > 0 && (
              <div className="-mx-2 mt-1.5 max-h-[232px] overflow-y-auto">
                {git.changes.map((c) => (
                  <ChangeRow
                    key={c.path}
                    change={c}
                    onOpen={c.status === "deleted" ? undefined : () => openFile(c.path)}
                  />
                ))}
                {git.changeCount > git.changes.length && (
                  <p className="px-2 pt-1 text-2xs text-fg-4">
                    And {git.changeCount - git.changes.length} more
                  </p>
                )}
              </div>
            )}
          </div>

          {git.commits.length > 0 && (
            <div className="mt-5">
              <h3 className="text-2xs text-fg-3">Recent commits</h3>
              <ol className="mt-1">
                {git.commits.map((c) => (
                  <li key={c.hash} className="py-1.5">
                    <p className="selectable truncate text-ui text-fg-2">{c.subject}</p>
                    <p className="flex items-center gap-2 text-2xs text-fg-4">
                      <span className="selectable font-mono">{c.hash}</span>
                      <span className="truncate">
                        {c.author}, {ago(c.at)}
                      </span>
                    </p>
                  </li>
                ))}
              </ol>
            </div>
          )}
          {git.commits.length === 0 && (
            <p className="mt-5 flex items-center gap-2 text-2xs text-fg-4">
              <GitCommitHorizontal className="size-3.5" /> No commits yet.
            </p>
          )}
        </>
      )}
    </aside>
  );
}

export function Overview({
  project,
  overview,
  loading,
  onRefresh,
}: {
  project: Project;
  overview: ProjectOverview | null;
  loading: boolean;
  onRefresh: () => void;
}) {
  return (
    <div className="grid grid-cols-1 items-start gap-6 lg:grid-cols-[minmax(0,1.6fr)_minmax(280px,1fr)]">
      <div className="flex min-w-0 flex-col gap-7">
        <Chats project={project} />
        <Memories project={project} />
      </div>
      <Git
        project={project}
        git={overview === null ? undefined : (overview.git ?? null)}
        loading={loading}
        onRefresh={onRefresh}
      />
    </div>
  );
}
