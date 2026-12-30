import {
  Archive,
  ArrowRightFromLine,
  FolderMinus,
  FolderPlus,
  ListChecks,
  Loader2,
  MoreHorizontal,
  Pin,
  PinOff,
  Plus,
  X,
} from "lucide-react";
import { HoverCard } from "radix-ui";
import { memo, useEffect, useMemo, useRef, useState } from "react";
import { ContextActions, DropdownActions } from "@/components/ui/actions";
import { Button } from "@/components/ui/button";
import { Menu, MenuContent, MenuTrigger } from "@/components/ui/menu";
import { Segmented } from "@/components/ui/segmented";
import { StatusDot } from "@/features/sidebar/StatusDot";
import { useMinute } from "@/hooks/useSeconds";
import { timeAgo } from "@/lib/clock";
import { cn } from "@/lib/cn";
import {
  type Arranged,
  type ByProject,
  chatsByProject,
  fits,
  type Level,
  lastUsed,
  levelOf,
  shelves,
  weightOf,
} from "@/lib/desk";
import { relativeTime } from "@/lib/format";
import type { Project } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { useSelection } from "@/stores/selection";
import { useUi } from "@/stores/ui";
import { chatIn, projectActions } from "./actions";
import { addFolders, useAdding } from "./adding";
import { ProjectIcon } from "./ProjectIcon";

const SIZE: Record<Level, number> = { 0: 16.5, 1: 20, 2: 25, 3: 33 };
const WEIGHT: Record<Level, number> = { 0: 430, 1: 480, 2: 560, 3: 640 };
const TONE: Record<Level, string> = {
  0: "text-fg-3",
  1: "text-fg-2",
  2: "text-fg",
  3: "text-ink",
};
const HOW: { value: Arranged; label: string }[] = [
  { value: "name", label: "A to Z" },
  { value: "folder", label: "Folder" },
  { value: "used", label: "Last used" },
];
const HOME = /^(\/home\/[^/]+|\/Users\/[^/]+|[A-Z]:\\Users\\[^\\]+)/i;
export const shortPath = (path: string) => path.replace(HOME, "~");

const leave = () => useUi.getState().setView("chat");
const enter = (id: string) => useUi.getState().openProject(id);

export function ProjectsView() {
  const projects = useChats((s) => s.projects);
  const chats = useChats((s) => s.chats);
  const how = useUi((s) => s.projectsBy);
  const selecting = useSelection((s) => s.on);
  const picked = useSelection((s) => s.projects);
  const busy = useAdding((s) => s.busy);
  const now = useMinute();
  const [query, setQuery] = useState("");
  const [at, setAt] = useState(0);
  const field = useRef<HTMLInputElement>(null);
  const wall = useRef<HTMLDivElement>(null);
  const by = useMemo(() => chatsByProject(chats), [chats]);
  const home = projects.map((p) => HOME.exec(p.path)?.[0]).find(Boolean) ?? "";
  const list = useMemo(() => shelves(projects, how, by, now, home), [projects, how, by, now, home]);
  const use = useMemo(
    () => new Map(projects.map((p) => [p.id, weightOf(p, by, now)])),
    [projects, by, now],
  );
  const found = useMemo(
    () =>
      projects
        .map((p) => ({ id: p.id, fit: fits(p, query), use: use.get(p.id) ?? 0 }))
        .filter((x) => x.fit > 0)
        .sort((a, b) => b.fit - a.fit || b.use - a.use)
        .map((x) => x.id),
    [projects, query, use],
  );
  const best = query.trim() ? found[Math.min(at, found.length - 1)] : undefined;
  const lit = useMemo(() => new Set(found), [found]);
  const searching = !!query.trim();
  const scale = projects.length <= 14 ? 1.3 : projects.length <= 32 ? 1.14 : 1;

  useEffect(() => field.current?.focus(), []);
  useEffect(() => {
    if (best)
      wall.current
        ?.querySelector(`[data-project="${best}"]`)
        ?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  }, [best]);

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      if (query) setQuery("");
      else if (selecting) useSelection.getState().stop();
      else leave();
      return;
    }
    if (e.target !== field.current) return;
    const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[e.key];
    if (step && searching && found.length > 0 && !(e.key.length > 7 && atEdge(e, step))) {
      e.preventDefault();
      setAt((i) => (Math.min(i, found.length - 1) + step + found.length) % found.length);
    }
    if (e.key === "Enter" && best) {
      e.preventDefault();
      if (selecting) useSelection.getState().toggleProject(best);
      else if (e.ctrlKey || e.metaKey) chatIn(best);
      else enter(best);
    }
  };

  if (projects.length === 0)
    return (
      <div className="grid h-full place-items-center px-8" data-drop-projects>
        <div className="max-w-[46ch] text-center">
          <h1 className="text-[26px] font-semibold tracking-[-0.015em] text-ink">
            No projects yet
          </h1>
          <p className="mt-2 text-ui leading-relaxed text-fg-3">
            Pick one folder, several, or the folder all your projects are in. You can also drop them
            here.
          </p>
          <Button size="lg" variant="primary" className="mt-5" onClick={() => void addFolders()}>
            <FolderPlus /> Add folders
          </Button>
        </div>
      </div>
    );

  return (
    <search
      aria-label="All projects"
      data-drop-projects
      onKeyDown={onKeyDown}
      className="relative flex h-full flex-col"
    >
      <header className="flex shrink-0 flex-wrap items-center gap-x-5 gap-y-3 px-10 pt-8 pb-5">
        <input
          ref={field}
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            setAt(0);
          }}
          spellCheck={false}
          aria-label="Find a project"
          placeholder={`Find one of ${projects.length} projects`}
          className="h-11 min-w-[240px] flex-1 bg-transparent text-[30px] font-semibold tracking-[-0.02em] text-ink caret-iris outline-none placeholder:font-medium placeholder:text-fg-4"
        />
        <div className="flex items-center gap-2">
          <Segmented value={how} onChange={useUi.getState().setProjectsBy} options={HOW} />
          <Button
            size="sm"
            aria-pressed={selecting}
            onClick={() =>
              selecting ? useSelection.getState().stop() : useSelection.getState().start()
            }
          >
            <ListChecks /> {selecting ? "Done" : "Select"}
          </Button>
          <Button size="sm" variant="secondary" disabled={busy} onClick={() => void addFolders()}>
            {busy ? <Loader2 className="animate-spin" /> : <FolderPlus />} Add folders
          </Button>
        </div>
      </header>
      <Lasso>
        <div
          ref={wall}
          data-searching={searching || undefined}
          className={cn(
            "group/wall px-10 pb-28",
            how === "name" && "flex flex-wrap items-baseline gap-x-7 gap-y-1.5",
            how !== "name" && "flex flex-col gap-7",
            !searching &&
              !selecting &&
              "[&:has([data-project]:hover)_[data-project]:not(:hover)]:opacity-45",
          )}
        >
          {list.map((shelf) => {
            const names = shelf.projects.map((p, i) => (
              <Name
                key={p.id}
                project={p}
                by={by}
                now={now}
                level={levelOf(use.get(p.id) ?? 0)}
                scale={scale}
                mark={how === "name" && i === 0 ? shelf.label : undefined}
                faded={searching && !lit.has(p.id)}
                best={best === p.id}
                selecting={selecting}
                picked={picked.includes(p.id)}
              />
            ));
            if (how === "name") return names;
            return (
              <section key={shelf.key}>
                <h2 className="mb-1.5 flex items-baseline gap-2 text-ui text-fg-3">
                  <span className="truncate" title={shelf.key}>
                    {shelf.label}
                  </span>
                  <span className="text-2xs text-fg-4 tabular-nums">{shelf.projects.length}</span>
                  {selecting && (
                    <button
                      type="button"
                      onClick={() => pickAll(shelf.projects.map((p) => p.id))}
                      className="text-2xs text-iris hover:underline"
                    >
                      Select these
                    </button>
                  )}
                </h2>
                <div className="flex flex-wrap items-baseline gap-x-7 gap-y-1.5">{names}</div>
              </section>
            );
          })}
        </div>
      </Lasso>
      {searching && found.length === 0 && (
        <p className="absolute inset-x-0 top-[104px] text-center text-ui text-fg-2">
          No project is called that.{" "}
          <button
            type="button"
            onClick={() => void addFolders()}
            className="text-iris hover:underline"
          >
            Add a folder
          </button>
        </p>
      )}
      {selecting && <Bulk ids={picked} by={by} all={projects.map((p) => p.id)} />}
    </search>
  );
}

function atEdge(e: React.KeyboardEvent, step: number) {
  const el = e.target as HTMLInputElement;
  const sideways = e.key === "ArrowLeft" || e.key === "ArrowRight";
  return (
    sideways && (step > 0 ? el.selectionStart !== el.value.length : (el.selectionStart ?? 0) > 0)
  );
}

const pickAll = (ids: string[]) =>
  useSelection.setState((s) => ({ on: true, projects: [...new Set([...s.projects, ...ids])] }));

const Name = memo(function Name({
  project: p,
  by,
  now,
  level,
  scale,
  mark,
  faded,
  best,
  selecting,
  picked,
}: {
  project: Project;
  by: ByProject;
  now: number;
  level: Level;
  scale: number;
  mark?: string;
  faded: boolean;
  best: boolean;
  selecting: boolean;
  picked: boolean;
}) {
  const size = SIZE[level] * scale;
  const live = by.get(p.id)?.find((c) => c.status === "running" || c.status === "waiting");
  const letters = [...p.name];
  const button = (
    <button
      type="button"
      data-project={p.id}
      aria-pressed={selecting ? picked : undefined}
      onClick={(e) => {
        if (selecting || e.ctrlKey || e.metaKey) useSelection.getState().toggleProject(p.id);
        else enter(p.id);
      }}
      onAuxClick={(e) => e.button === 1 && chatIn(p.id)}
      className={cn(
        "relative inline-flex max-w-full items-baseline gap-[0.32em] rounded-[4px] py-0.5 leading-[1.22] tracking-[-0.018em] transition-[opacity,color] duration-150 hover:text-ink",
        "after:absolute after:inset-x-0 after:bottom-0 after:h-[2px] after:origin-left after:scale-x-0 after:rounded-full after:bg-iris after:transition-transform after:duration-200 after:ease-[var(--ease-out-quint)] hover:after:scale-x-100 focus-visible:after:scale-x-100",
        TONE[level],
        faded && "opacity-15",
        best && "text-ink after:scale-x-100",
        picked && "text-iris after:scale-x-100",
      )}
      style={{ fontSize: size, fontWeight: WEIGHT[level] }}
    >
      {p.icon && (
        <ProjectIcon
          project={p}
          size={Math.round(size * 0.86)}
          className="translate-y-[0.1em] self-center"
        />
      )}
      <span className="truncate">
        {p.icon || picked ? (
          p.name
        ) : (
          <>
            <span style={{ color: `oklch(var(--tag-l) 0.13 ${p.hue})` }}>{letters[0]}</span>
            {letters.slice(1).join("")}
          </>
        )}
      </span>
      {live && <StatusDot status={live.status} className="self-center" />}
      {p.pinned && !live && (
        <Pin className="size-[0.5em] shrink-0 self-start text-fg-4" strokeWidth={2.2} />
      )}
    </button>
  );
  const item = (
    <ContextActions actions={() => projectActions(p)}>
      <span className="inline-flex min-w-0 max-w-full">
        {selecting ? (
          button
        ) : (
          <HoverCard.Root openDelay={320} closeDelay={140}>
            <HoverCard.Trigger asChild>{button}</HoverCard.Trigger>
            <HoverCard.Portal>
              <HoverCard.Content
                side="bottom"
                align="start"
                sideOffset={8}
                collisionPadding={16}
                className="glass-strong z-50 w-[310px] rounded-card p-3 text-ui origin-(--radix-hover-card-content-transform-origin) data-[state=open]:animate-[pop-in_130ms_var(--ease-out-quint)]"
              >
                <Peek project={p} by={by} now={now} />
              </HoverCard.Content>
            </HoverCard.Portal>
          </HoverCard.Root>
        )}
      </span>
    </ContextActions>
  );
  if (!mark) return item;
  return (
    <span className="inline-flex min-w-0 max-w-full items-baseline gap-3">
      <span
        aria-hidden
        className="w-3 shrink-0 text-ui font-medium text-iris/70 transition-opacity select-none group-data-[searching]/wall:opacity-25"
      >
        {mark}
      </span>
      {item}
    </span>
  );
});

function Peek({ project: p, by, now }: { project: Project; by: ByProject; now: number }) {
  const chats = by.get(p.id) ?? [];
  const used = lastUsed(p, by);
  const { selectChat, pinProjects } = useChats.getState();
  return (
    <>
      <p className="truncate text-2xs text-fg-3" title={p.path}>
        {shortPath(p.path)}
      </p>
      <p className="mt-0.5 text-2xs text-fg-4">
        {used > 0 ? `Used ${timeAgo(used, now)}` : "Not opened yet"}
        {chats.length > 0 && `, ${chats.length} ${chats.length === 1 ? "chat" : "chats"}`}
      </p>
      {chats.length > 0 && (
        <ul className="-mx-1.5 mt-2">
          {chats.slice(0, 4).map((c) => (
            <li key={c.id}>
              <button
                type="button"
                onClick={() => {
                  selectChat(c.id);
                  useUi.getState().setView("chat");
                }}
                className="flex h-7 w-full items-center gap-2 rounded-[5px] px-1.5 text-left text-fg-2 transition-colors hover:bg-glass-2 hover:text-fg"
              >
                <span className="min-w-0 flex-1 truncate">{c.title}</span>
                <span className="shrink-0 text-2xs text-fg-4 tabular-nums">
                  {relativeTime(c.updatedAt)}
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
      <div className="mt-2.5 flex items-center gap-1.5">
        <Button size="xs" variant="primary" onClick={() => chatIn(p.id)}>
          <Plus /> New chat
        </Button>
        <Button size="xs" variant="secondary" onClick={() => pinProjects([p.id], !p.pinned)}>
          {p.pinned ? <PinOff /> : <Pin />} {p.pinned ? "Unpin" : "Pin"}
        </Button>
        <Menu>
          <MenuTrigger asChild>
            <Button size="icon-sm" className="ml-auto" aria-label="More">
              <MoreHorizontal />
            </Button>
          </MenuTrigger>
          <MenuContent align="end" className="min-w-[210px]">
            <DropdownActions actions={projectActions(p)} />
          </MenuContent>
        </Menu>
      </div>
    </>
  );
}

interface Box {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

function Lasso({ children }: { children: React.ReactNode }) {
  const [box, setBox] = useState<Box | null>(null);
  const area = useRef<HTMLDivElement>(null);
  const start = (e: React.PointerEvent) => {
    if (e.button !== 0 || (e.target as HTMLElement).closest("button, input, a")) return;
    const from = { x: e.clientX, y: e.clientY };
    const before = useSelection.getState().projects;
    let on = false;
    const move = (m: PointerEvent) => {
      if (!on && Math.hypot(m.clientX - from.x, m.clientY - from.y) < 8) return;
      on = true;
      const b = {
        left: Math.min(from.x, m.clientX),
        right: Math.max(from.x, m.clientX),
        top: Math.min(from.y, m.clientY),
        bottom: Math.max(from.y, m.clientY),
      };
      setBox(b);
      const hit = [...(area.current?.querySelectorAll<HTMLElement>("[data-project]") ?? [])]
        .filter((el) => {
          const r = el.getBoundingClientRect();
          return r.left < b.right && r.right > b.left && r.top < b.bottom && r.bottom > b.top;
        })
        .map((el) => el.dataset.project as string);
      useSelection.setState({ on: true, projects: [...new Set([...before, ...hit])] });
    };
    const end = () => {
      setBox(null);
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", end);
      if (on && useSelection.getState().projects.length === 0) useSelection.getState().stop();
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", end);
  };
  return (
    <div
      ref={area}
      onPointerDown={start}
      className={cn("min-h-0 flex-1 overflow-y-auto", box && "select-none")}
    >
      {children}
      {box && (
        <div
          aria-hidden
          className="pointer-events-none fixed z-40 rounded-[3px] bg-iris/12 shadow-[inset_0_0_0_1px_var(--iris)]"
          style={{
            left: box.left,
            top: box.top,
            width: box.right - box.left,
            height: box.bottom - box.top,
          }}
        />
      )}
    </div>
  );
}

function Bulk({ ids, by, all }: { ids: string[]; by: ByProject; all: string[] }) {
  const [sure, setSure] = useState(false);
  useEffect(() => {
    if (!sure) return;
    const t = setTimeout(() => setSure(false), 3500);
    return () => clearTimeout(t);
  }, [sure]);
  const { pinProjects, putAway, archiveChats, removeProjects } = useChats.getState();
  const chats = ids.flatMap((id) => (by.get(id) ?? []).map((c) => c.id));
  const { stop } = useSelection.getState();
  const then = (run: () => void) => () => {
    run();
    stop();
  };
  return (
    <div className="glass-strong absolute bottom-6 left-1/2 z-30 flex max-w-[calc(100%-40px)] -translate-x-1/2 flex-wrap items-center gap-1.5 rounded-panel py-2 pr-2 pl-4">
      <span className="mr-2 text-ui text-fg tabular-nums">
        {ids.length === 0 ? "Click names, or drag a frame around them" : `${ids.length} selected`}
      </span>
      {ids.length === 0 ? (
        <Button size="sm" onClick={() => pickAll(all)}>
          Select all
        </Button>
      ) : (
        <>
          <Button size="sm" variant="secondary" onClick={then(() => pinProjects(ids, true))}>
            <Pin /> Pin
          </Button>
          <Button size="sm" variant="secondary" onClick={then(() => putAway(ids))}>
            <ArrowRightFromLine /> Put away
          </Button>
          {chats.length > 0 && (
            <Button size="sm" variant="secondary" onClick={then(() => void archiveChats(chats))}>
              <Archive /> Archive {chats.length} {chats.length === 1 ? "chat" : "chats"}
            </Button>
          )}
          <Button
            size="sm"
            variant={sure ? "danger" : "secondary"}
            title="Only takes them out of ZOwnCode. The folders stay where they are."
            onClick={sure ? then(() => void removeProjects(ids)) : () => setSure(true)}
          >
            <FolderMinus /> {sure ? "Click again to remove" : "Remove"}
          </Button>
        </>
      )}
      <Button size="icon-sm" aria-label="Done selecting" onClick={stop}>
        <X />
      </Button>
    </div>
  );
}
