import { ArrowUpRight, FolderGit2, FolderPlus, SquareTerminal } from "lucide-react";
import { Suspense, useMemo } from "react";
import { toast } from "sonner";
import { Tip } from "@/components/ui/tooltip";
import { ProjectIcon } from "@/features/projects/ProjectIcon";
import { StatusDot } from "@/features/sidebar/StatusDot";
import { cn } from "@/lib/cn";
import { relativeTime } from "@/lib/format";
import { ipc } from "@/lib/ipc";
import { lazyView } from "@/lib/lazyView";
import { inTauri } from "@/lib/platform";
import { useChats } from "@/stores/chats";
import { useCopies } from "@/stores/copies";
import { NEW_CHAT, useDrafts } from "@/stores/drafts";
import { Composer } from "../composer/Composer";
import { LoginHint } from "../settings/FoundLogins";
import { showTerminalChats } from "./fromTerminal";

const FirstRun = lazyView(() => import("./FirstRun"), "FirstRun");

const WITH_PROJECT = [
  "Explain how this project is structured",
  "Find and fix the failing tests",
  "Review my uncommitted changes for bugs",
];
const WITHOUT_PROJECT = [
  "Compare two ways to solve a problem",
  "Draft a plan for a new feature",
  "Review a snippet I'll paste",
];

export function EmptyState() {
  const attached = useChats((s) => s.draft.projectIds);
  const projects = useChats((s) => s.projects);
  const firstRun = useChats((s) => s.ready && s.models.length === 0);
  const only = attached.length === 1 ? projects.find((p) => p.id === attached[0]) : undefined;

  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto flex min-h-full w-full max-w-(--col) flex-col justify-center px-[26px] pt-6 pb-[14vh]">
        <h1 className="px-3.5 pb-5 text-[26px] leading-8 font-semibold tracking-[-0.015em] text-ink">
          {firstRun
            ? "Connect a model to start"
            : only
              ? `What's next in ${only.name}?`
              : "What should we work on?"}
        </h1>
        {firstRun ? (
          <Suspense fallback={null}>
            <FirstRun />
          </Suspense>
        ) : (
          <>
            <Composer variant="hero" top={<Where />} />
            <SharedNote />
            <LoginHint />
            <Below attached={attached} />
          </>
        )}
      </div>
    </div>
  );
}

const chip = "flex h-[26px] items-center gap-1.5 rounded-[5px] px-2 text-ui transition-colors";

function Where() {
  const attached = useChats((s) => s.draft.projectIds);
  const projects = useChats((s) => s.projects);
  const { setDraft, addProject } = useChats.getState();
  const flip = (id: string) =>
    setDraft({
      projectIds: attached.includes(id) ? attached.filter((p) => p !== id) : [...attached, id],
    });
  const shown = useMemo(() => {
    const first = projects.slice(0, 5);
    const extra = projects.filter((p) => attached.includes(p.id) && !first.includes(p));
    return [...first, ...extra];
  }, [projects, attached]);
  return (
    <div className="flex flex-wrap items-center gap-0.5 border-b border-line p-1.5">
      {shown.map((p) => {
        const on = attached.includes(p.id);
        return (
          <button
            key={p.id}
            type="button"
            onClick={() => flip(p.id)}
            aria-pressed={on}
            title={p.path}
            className={cn(
              chip,
              on ? "bg-glass-2 text-fg" : "text-fg-3 hover:bg-glass hover:text-fg",
            )}
          >
            <ProjectIcon project={p} size={14} className={cn(!on && "opacity-60")} />
            <span className="max-w-[160px] truncate">{p.name}</span>
          </button>
        );
      })}
      <button
        type="button"
        onClick={async () => {
          const p = await addProject();
          if (p && !attached.includes(p.id)) setDraft({ projectIds: [...attached, p.id] });
        }}
        className={cn(chip, "text-fg-3 hover:bg-glass hover:text-fg")}
      >
        <FolderPlus className="size-3.5" strokeWidth={1.8} />
        {projects.length > 0 ? "Add folder" : "Add a folder to work in"}
      </button>
      {attached.length > 0 && <CopyToggle />}
    </div>
  );
}

function Below({ attached }: { attached: string[] }) {
  const chats = useChats((s) => s.chats);
  const unseen = useChats((s) => s.unseen);
  const recent = useMemo(
    () =>
      chats
        .filter((c) =>
          attached.length > 0
            ? c.projectIds.some((p) => attached.includes(p))
            : c.projectIds.length === 0,
        )
        .sort((a, b) => b.updatedAt - a.updatedAt)
        .slice(0, 2),
    [chats, attached],
  );
  const starts = attached.length > 0 ? WITH_PROJECT : WITHOUT_PROJECT;
  const row =
    "flex h-[30px] w-full min-w-0 items-center gap-2 rounded-ctl px-2 text-left text-ui text-fg-2 transition-colors hover:bg-glass-2 hover:text-fg";
  return (
    <div className="mt-5 grid gap-x-4 gap-y-4 px-1.5 sm:grid-cols-2">
      <section>
        <h2 className="px-2 pb-1 text-2xs text-fg-3">Start with</h2>
        {starts.map((text) => (
          <button
            key={text}
            type="button"
            onClick={() => {
              useDrafts.getState().setText(NEW_CHAT, text);
              document.querySelector<HTMLTextAreaElement>("[data-composer]")?.focus();
            }}
            className={row}
          >
            <ArrowUpRight className="size-3.5 shrink-0 text-fg-4" strokeWidth={1.8} />
            <span className="truncate">{text}</span>
          </button>
        ))}
      </section>
      <section>
        <h2 className="px-2 pb-1 text-2xs text-fg-3">Go on with</h2>
        {recent.map((c) => (
          <button
            key={c.id}
            type="button"
            onClick={() => useChats.getState().selectChat(c.id)}
            className={row}
          >
            <span className="min-w-0 flex-1 truncate">{c.title}</span>
            {c.status === "running" || c.status === "waiting" || unseen[c.id] ? (
              <StatusDot status={unseen[c.id] ?? c.status} />
            ) : (
              <span className="shrink-0 text-2xs text-fg-4 tabular-nums">
                {relativeTime(c.updatedAt)}
              </span>
            )}
          </button>
        ))}
        <button type="button" onClick={showTerminalChats} className={row}>
          <SquareTerminal className="size-3.5 shrink-0 text-fg-4" strokeWidth={1.8} />
          <span className="truncate">A chat from the terminal</span>
        </button>
      </section>
    </div>
  );
}

function CopyToggle() {
  const on = useChats((s) => s.draft.ownCopy);
  const { setDraft } = useChats.getState();
  const flip = async () => {
    setDraft({ ownCopy: !on });
    if (on || !inTauri) return;
    const problem = await ipc
      .ownCopyProblem(useChats.getState().draft.projectIds)
      .catch(() => null);
    if (!problem) return;
    setDraft({ ownCopy: false });
    toast.error(problem);
  };
  return (
    <Tip label="The chat works in a separate copy of the project. Your files stay as they are until you bring its changes over.">
      <button
        type="button"
        aria-pressed={on}
        onClick={() => void flip()}
        className={cn(
          chip,
          "ml-auto",
          on ? "bg-glass-2 text-fg" : "text-fg-3 hover:bg-glass hover:text-fg",
        )}
      >
        <FolderGit2 className={cn("size-3.5", on && "text-iris")} strokeWidth={1.8} />
        Own copy
      </button>
    </Tip>
  );
}

function SharedNote() {
  const ids = useChats((s) => s.draft.projectIds);
  const apart = useChats((s) => s.draft.ownCopy);
  const copies = useCopies((s) => s.byChat);
  const other = useChats((s) =>
    s.chats.find(
      (c) =>
        c.status !== "idle" && !copies[c.id]?.length && c.projectIds.some((p) => ids.includes(p)),
    ),
  );
  if (!other || apart) return null;
  return (
    <p className="mt-3 max-w-[600px] px-3.5 text-2xs leading-relaxed text-fg-3">
      “{other.title}” is changing files in the same project right now. With its own copy, this chat
      stays out of its way.
    </p>
  );
}
