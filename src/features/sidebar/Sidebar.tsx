import {
  Archive,
  Brain,
  CalendarClock,
  ChartNoAxesColumn,
  Check,
  ChevronRight,
  Folder,
  FolderMinus,
  FolderPlus,
  HardDriveDownload,
  ImageIcon,
  ImagePlus,
  LayoutDashboard,
  ListChecks,
  Loader2,
  MessageSquare,
  MessageSquareDashed,
  MoreHorizontal,
  Newspaper,
  Plus,
  Settings,
  Sparkles,
  Trash2,
  X,
} from "lucide-react";
import { memo, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { type Actions, ContextActions, DropdownActions } from "@/components/ui/actions";
import { Button } from "@/components/ui/button";
import { Handle } from "@/components/ui/handle";
import { Menu, MenuContent, MenuTrigger } from "@/components/ui/menu";
import { Meter, meterTone } from "@/components/ui/meter";
import { Tip } from "@/components/ui/tooltip";
import { RunClock } from "@/features/chat/RunClock";
import { useCarry } from "@/features/files/carry";
import { startPull, useDragging } from "@/features/panels/dragging";
import { chatActions, projectActions } from "@/features/projects/actions";
import { addFolders, useAdding } from "@/features/projects/adding";
import { ProjectIcon } from "@/features/projects/ProjectIcon";
import { useDesk } from "@/features/projects/useDesk";
import { useMinute } from "@/hooks/useMinute";
import { cn } from "@/lib/cn";
import { compactNumber, formatMoney, groupByDate, relativeTime } from "@/lib/format";
import { ipc } from "@/lib/ipc";
import { fromNow } from "@/lib/planned";
import { modKey } from "@/lib/platform";
import type { Chat, Project } from "@/lib/types";
import { leftLine, percentLeft } from "@/lib/usage";
import { SCOPE } from "@/lib/windows";
import { hours } from "@/lib/worktime";
import { useChats } from "@/stores/chats";
import { useLocal } from "@/stores/local";
import { openStudio } from "@/stores/media";
import { useSuggestedCount } from "@/stores/memories";
import { useOllama } from "@/stores/ollama";
import { planName, tightest, usageBlocked, usePlan } from "@/stores/plan";
import { usePlanned } from "@/stores/planned";
import { useSelection } from "@/stores/selection";
import {
  MAX_SIDEBAR,
  MIN_SIDEBAR,
  RAIL_W,
  SIDEBAR_W,
  useSidebarCollapsed,
  useUi,
} from "@/stores/ui";
import { useToday } from "@/stores/usage";
import { openChat, openProjectWindow } from "@/stores/windows";
import { StatusDot } from "./StatusDot";

export const Sidebar = memo(function Sidebar() {
  const collapsed = useSidebarCollapsed();
  return (
    <aside
      aria-label="Chats and projects"
      onKeyDown={walkRows}
      data-sidebar
      className="relative z-10 flex shrink-0 flex-col overflow-hidden transition-[width] duration-200 ease-[var(--ease-out-quint)]"
      style={{ width: collapsed ? RAIL_W : "var(--sidebar-w)" }}
    >
      {collapsed ? <Rail /> : <Expanded />}
    </aside>
  );
});

const setWidth = (px: number) =>
  document.documentElement.style.setProperty("--sidebar-w", `${px}px`);

export const SidebarLine = memo(function SidebarLine({ right }: { right: boolean }) {
  const width = useUi((s) => s.sidebarWidth);
  const collapsed = useSidebarCollapsed();
  const { setSidebarWidth } = useUi.getState();
  const way = right ? -1 : 1;
  const start = collapsed ? RAIL_W : width;
  useLayoutEffect(() => setWidth(width), [width]);
  return (
    <div className="relative -mx-0.5 w-0 shrink-0">
      <Handle
        label="Width of the chat list"
        now={start}
        min={MIN_SIDEBAR}
        max={MAX_SIDEBAR}
        className="-left-[4.5px]"
        onDrag={(moved) => {
          if (!collapsed)
            setWidth(Math.max(MIN_SIDEBAR, Math.min(MAX_SIDEBAR, start + moved * way)));
        }}
        onEnd={(moved) => {
          setSidebarWidth(start + moved * way);
          setWidth(useUi.getState().sidebarWidth);
        }}
        onReset={() => setSidebarWidth(SIDEBAR_W)}
      />
    </div>
  );
});

function walkRows(e: React.KeyboardEvent<HTMLElement>) {
  const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
  const from = (e.target as HTMLElement).closest("[data-row]");
  if (!step || !from) return;
  const rows = [...e.currentTarget.querySelectorAll<HTMLElement>("[data-row]")];
  const next = rows[rows.indexOf(from as HTMLElement) + step];
  if (!next) return;
  e.preventDefault();
  next.focus();
}

const SHOWN = 4;
const LOOSE = 5;
const toggleWall = () => {
  const { view, setView } = useUi.getState();
  setView(view === "projects" ? "chat" : "projects");
};

const isLive = (c: Chat) => c.status === "running" || c.status === "waiting";

function few(list: Chat[], active: string | null, unseen: Record<string, unknown>): Chat[] {
  if (list.length <= SHOWN) return list;
  const must = list.filter((c, i) => i >= SHOWN && (c.id === active || isLive(c) || unseen[c.id]));
  return [...list.slice(0, SHOWN), ...must];
}

function Expanded() {
  const chats = useChats((s) => s.chats);
  const unseen = useChats((s) => s.unseen);
  const activeChatId = useChats((s) => s.activeChatId);
  const { selectChat, newChat } = useChats.getState();
  const { desk, all } = useDesk();
  const adding = useAdding((s) => s.busy);
  const setView = useUi((s) => s.setView);
  const startChat = useCallback(
    (projectId?: string) => {
      newChat(projectId);
      setView("chat");
    },
    [newChat, setView],
  );

  const { pinned, studio, groups, byProject } = useMemo(() => {
    const byProject = new Map<string, Chat[]>();
    const pinned: Chat[] = [];
    const loose: Chat[] = [];
    const studio: Chat[] = [];
    for (const c of chats) {
      if (SCOPE && c.projectIds[0] !== SCOPE) continue;
      if (c.pinned) pinned.push(c);
      else if (c.media) studio.push(c);
      else if (c.projectIds.length === 0) loose.push(c);
      else {
        const list = byProject.get(c.projectIds[0]);
        if (list) list.push(c);
        else byProject.set(c.projectIds[0], [c]);
      }
    }
    for (const list of byProject.values()) list.sort((a, b) => b.updatedAt - a.updatedAt);
    studio.sort((a, b) => b.updatedAt - a.updatedAt);
    return { pinned, studio, groups: groupByDate(loose), byProject };
  }, [chats]);
  const wall = useUi((s) => s.view === "projects");
  const selecting = useSelection((s) => s.on);
  const startSelecting = useSelection((s) => s.start);
  const stopSelecting = useSelection((s) => s.stop);
  const expanded = useUi((s) => s.expandedProjects);
  const [full, setFull] = useState<ReadonlySet<string>>(new Set());
  const showAll = useCallback(
    (id: string) =>
      setFull((s) => {
        const next = new Set(s);
        if (!next.delete(id)) next.add(id);
        return next;
      }),
    [],
  );
  useEffect(() => {
    const order = [
      ...pinned,
      ...(full.has(STUDIO) ? studio : studio.slice(0, FEW)),
      ...desk.flatMap((p) => {
        if (expanded[p.id] === false) return [];
        const list = byProject.get(p.id) ?? [];
        return full.has(p.id) ? list : few(list, activeChatId, unseen);
      }),
      ...groups.flatMap(([label, items]) => (full.has(label) ? items : items.slice(0, LOOSE))),
    ];
    useSelection.getState().setOrder(order.map((c) => c.id));
  }, [pinned, studio, desk, expanded, byProject, groups, full, activeChatId, unseen]);
  useEffect(() => {
    if (!selecting) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") stopSelecting();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [selecting, stopSelecting]);

  return (
    <div className="flex min-h-0 flex-1 flex-col" style={{ width: "var(--sidebar-w)" }}>
      <div className="px-1.5 pb-1.5">
        <div className="grid grid-cols-[auto_1fr_auto] gap-1">
          <Tip label="Talk to a model or let it work on your files" keys={[modKey, "N"]}>
            <button type="button" onClick={() => startChat()} className={startBtn}>
              <Plus className="size-4 text-iris" strokeWidth={2.2} />
              New chat
            </button>
          </Tip>
          <Tip label="Make images and videos" keys={[modKey, "Shift", "N"]}>
            <button type="button" onClick={() => void openStudio()} className={startBtn}>
              <ImagePlus className="size-4 shrink-0 text-iris" strokeWidth={1.9} />
              <span className="truncate">Image / video</span>
            </button>
          </Tip>
          <Tip label="All projects" keys={[modKey, "O"]}>
            <button
              type="button"
              aria-label="All projects"
              aria-pressed={wall}
              onClick={toggleWall}
              className={cn(startBtn, "w-7 justify-center px-0", wall && "text-iris")}
            >
              <LayoutDashboard className="size-4" strokeWidth={1.8} />
            </button>
          </Tip>
        </div>
      </div>
      {selecting && !wall && <SelectBar />}

      <nav className="min-h-0 flex-1 overflow-y-auto px-1.5 pb-3">
        <ActiveNow onSelect={selectChat} />
        {pinned.length > 0 && (
          <Section label="Pinned">
            {pinned.map((c) => (
              <ChatRow key={c.id} chat={c} active={c.id === activeChatId} onSelect={selectChat} />
            ))}
          </Section>
        )}

        {studio.length > 0 && (
          <Section label="Images and videos">
            {(full.has(STUDIO) ? studio : studio.slice(0, FEW)).map((c) => (
              <ChatRow key={c.id} chat={c} active={c.id === activeChatId} onSelect={selectChat} />
            ))}
            {studio.length > FEW && (
              <button
                type="button"
                onClick={() => showAll(STUDIO)}
                className="flex h-[26px] items-center rounded-ctl pl-[30px] text-2xs text-fg-4 transition-colors hover:text-fg-2"
              >
                {full.has(STUDIO) ? "Show fewer" : `Show ${studio.length - FEW} more`}
              </button>
            )}
          </Section>
        )}

        <Section
          label="Projects"
          dropsProjects
          action={
            <span className="flex">
              <Tip label={selecting ? "Done selecting" : "Select chats and projects"}>
                <Button
                  size="icon-sm"
                  variant="subtle"
                  aria-label="Select chats"
                  aria-pressed={selecting}
                  onClick={() => (selecting ? stopSelecting() : startSelecting())}
                  className={cn(selecting && "bg-glass-2 text-fg")}
                >
                  <ListChecks />
                </Button>
              </Tip>
              <Tip label="Add one or many folders">
                <Button
                  size="icon-sm"
                  variant="subtle"
                  aria-label="Add projects"
                  disabled={adding}
                  onClick={() => void addFolders()}
                >
                  {adding ? <Loader2 className="animate-spin" /> : <FolderPlus />}
                </Button>
              </Tip>
            </span>
          }
        >
          {all === 0 && (
            <button
              type="button"
              data-row
              onClick={() => void addFolders()}
              className="flex h-[30px] w-full items-center gap-2 rounded-ctl px-2 text-ui text-fg-3 transition-colors hover:bg-glass hover:text-fg-2"
            >
              <FolderPlus className="size-4" strokeWidth={1.7} />
              Add your projects
            </button>
          )}
          {desk.map((p) => (
            <ProjectFolder
              key={p.id}
              project={p}
              chats={byProject.get(p.id) ?? NO_CHATS}
              activeChatId={activeChatId}
              full={full.has(p.id)}
              onShowAll={showAll}
              onSelect={selectChat}
              onNewChat={startChat}
            />
          ))}
          {all > desk.length && (
            <button
              type="button"
              data-row
              onClick={() => setView("projects")}
              className="flex h-[30px] w-full items-center gap-2 rounded-ctl px-2 text-left text-ui text-fg-4 transition-colors hover:bg-glass hover:text-fg-2"
            >
              <LayoutDashboard className="size-4 shrink-0" strokeWidth={1.6} />
              {desk.length === 0 ? `All ${all} projects` : `${all - desk.length} more projects`}
            </button>
          )}
        </Section>

        {groups.map(([label, items]) => (
          <Section key={label} label={label}>
            {(full.has(label) ? items : items.slice(0, LOOSE)).map((c) => (
              <ChatRow key={c.id} chat={c} active={c.id === activeChatId} onSelect={selectChat} />
            ))}
            {items.length > LOOSE && (
              <button
                type="button"
                data-row
                onClick={() => showAll(label)}
                className="flex h-[26px] items-center rounded-ctl px-2 text-2xs text-fg-4 transition-colors hover:text-fg-2"
              >
                {full.has(label) ? "Show fewer" : `Show ${items.length - LOOSE} more`}
              </button>
            )}
          </Section>
        ))}
      </nav>

      <Footer />
    </div>
  );
}

const STATE: Record<string, { text: string; tone: string }> = {
  waiting: { text: "Needs your answer", tone: "text-amber" },
  running: { text: "Working", tone: "text-fg-3" },
  error: { text: "Stopped with an error", tone: "text-rose" },
  done: { text: "Finished", tone: "text-mint" },
};
const RANK = ["waiting", "error", "done", "running"];

function ActiveNow({ onSelect }: { onSelect: (id: string) => void }) {
  const chats = useChats((s) => s.chats);
  const unseen = useChats((s) => s.unseen);
  const activeChatId = useChats((s) => s.activeChatId);
  const projects = useChats((s) => s.projects);
  const setView = useUi((s) => s.setView);
  const rows = useMemo(
    () =>
      chats
        .flatMap((c) => {
          if (SCOPE && c.projectIds[0] !== SCOPE) return [];
          const state = isLive(c) ? c.status : unseen[c.id];
          return state ? [{ chat: c, state }] : [];
        })
        .sort((a, b) => RANK.indexOf(a.state) - RANK.indexOf(b.state)),
    [chats, unseen],
  );
  if (!rows.some((r) => r.chat.id !== activeChatId)) return null;
  return (
    <Section label="Active">
      {rows.map(({ chat, state }) => {
        const project = projects.find((p) => p.id === chat.projectIds[0]);
        return (
          <button
            key={chat.id}
            type="button"
            data-row
            onClick={() => {
              onSelect(chat.id);
              setView("chat");
            }}
            className={cn(
              "flex h-11 w-full items-center gap-2 rounded-ctl px-2 text-left transition-colors hover:bg-glass",
              chat.id === activeChatId && "bg-glass",
            )}
          >
            <StatusDot status={state} />
            <span className="min-w-0 flex-1">
              <span className="block truncate text-ui text-fg">{chat.title}</span>
              <span className="flex items-center gap-1.5 text-2xs">
                <span className={cn("shrink-0", STATE[state].tone)}>{STATE[state].text}</span>
                <RunClock chatId={chat.id} className="shrink-0 text-fg-3" />
                {project && <span className="min-w-0 truncate text-fg-4">{project.name}</span>}
              </span>
            </span>
          </button>
        );
      })}
    </Section>
  );
}

function Section({
  label,
  action,
  dropsProjects,
  children,
}: {
  label: string;
  action?: React.ReactNode;
  dropsProjects?: boolean;
  children: React.ReactNode;
}) {
  const over = useCarry((s) => !!dropsProjects && s.over?.kind === "projects");
  return (
    <section
      data-drop-projects={dropsProjects || undefined}
      className={cn(
        "mt-3 rounded-ctl first:mt-1",
        over && "bg-iris/8 shadow-[inset_0_0_0_1px_var(--iris)]",
      )}
    >
      <div className="flex h-6 items-center justify-between pl-2">
        <h3 className="text-2xs text-fg-3">{label}</h3>
        {action}
      </div>
      <div className="mt-0.5 flex flex-col gap-px">{children}</div>
    </section>
  );
}

const STUDIO = "studio";
const FEW = 3;
const NO_CHATS: Chat[] = [];

const ProjectFolder = memo(function ProjectFolder({
  project,
  chats: sorted,
  activeChatId,
  full,
  onShowAll,
  onSelect,
  onNewChat,
}: {
  project: Project;
  chats: Chat[];
  activeChatId: string | null;
  full: boolean;
  onShowAll: (id: string) => void;
  onSelect: (id: string) => void;
  onNewChat: (projectId: string) => void;
}) {
  const open = useUi((s) => s.expandedProjects[project.id] ?? true);
  const toggle = useUi((s) => s.toggleProject);
  const openProject = useUi((s) => s.openProject);
  const showing = useUi((s) => s.view === "project" && s.projectId === project.id);
  const live = sorted.find(isLive);
  const selecting = useSelection((s) => s.on);
  const picked = useSelection((s) => s.projects.includes(project.id));
  const unseen = useChats((s) => s.unseen);
  const shown = full ? sorted : few(sorted, activeChatId, unseen);

  const over = useDragging((s) => s.pulled?.over === project.id);
  return (
    <div
      data-onto-project={project.id}
      className={cn("rounded-ctl", over && "bg-iris/10 shadow-[inset_0_0_0_1px_var(--iris)]")}
    >
      <ContextActions actions={() => projectActions(project)}>
        <div
          className={cn(
            "group/proj relative flex h-[30px] items-center gap-2 rounded-ctl pr-14 pl-2 text-ui transition-colors data-[state=open]:bg-glass",
            picked
              ? "bg-iris/15 text-fg"
              : showing
                ? "bg-glass-2 text-fg"
                : "text-fg-2 hover:bg-glass hover:text-fg",
          )}
        >
          <button
            type="button"
            onClick={(e) => {
              if (selecting || e.ctrlKey || e.metaKey)
                return useSelection.getState().toggleProject(project.id);
              openProject(project.id);
              if (!open) toggle(project.id);
            }}
            onPointerDown={(e) =>
              startPull(
                e,
                { label: project.name, icon: Folder },
                { out: (at) => void openProjectWindow(project.id, at) },
              )
            }
            onAuxClick={(e) => e.button === 1 && useChats.getState().putAway([project.id])}
            data-row
            title={project.path}
            aria-label={`Open ${project.name}`}
            className="absolute inset-0 rounded-ctl"
          />
          <button
            type="button"
            onClick={() => toggle(project.id)}
            aria-label={open ? "Collapse" : "Expand"}
            aria-expanded={open}
            className="group/fold relative -mx-0.5 grid size-5 place-items-center rounded-[4px] text-fg-3 hover:bg-glass-2 hover:text-fg"
          >
            <ProjectIcon
              project={project}
              size={16}
              className="group-hover/proj:invisible group-focus-visible/fold:invisible"
            />
            <ChevronRight
              className={cn(
                "absolute size-3.5 opacity-0 transition-transform duration-150 group-hover/proj:opacity-100 group-focus-visible/fold:opacity-100",
                open && "rotate-90",
              )}
              strokeWidth={2}
            />
          </button>
          {selecting && <Tick on={picked} />}
          <span className="pointer-events-none relative truncate font-medium">{project.name}</span>
          {!open && live && (
            <StatusDot status={live.status} className="pointer-events-none relative ml-auto" />
          )}
          {!open && !live && sorted.length > 0 && (
            <span className="pointer-events-none relative ml-auto text-2xs text-fg-4 tabular-nums group-hover/proj:opacity-0">
              {sorted.length}
            </span>
          )}
          <div className="absolute top-[3px] right-[3px] flex opacity-0 group-hover/proj:opacity-100 focus-within:opacity-100 has-[[data-state=open]]:opacity-100">
            <Tip label={`New chat in ${project.name}`}>
              <button
                type="button"
                onClick={() => onNewChat(project.id)}
                className="grid size-6 place-items-center rounded-[4px] text-fg-3 hover:bg-glass-2 hover:text-fg"
                aria-label={`New chat in ${project.name}`}
              >
                <Plus className="size-3.5" />
              </button>
            </Tip>
            <Menu>
              <MenuTrigger asChild>
                <button
                  type="button"
                  aria-label="Project actions"
                  className="grid size-6 place-items-center rounded-[4px] text-fg-3 hover:bg-glass-2 hover:text-fg"
                >
                  <MoreHorizontal className="size-3.5" />
                </button>
              </MenuTrigger>
              <MenuContent align="end" className="min-w-[210px]">
                <DropdownActions actions={projectActions(project)} />
              </MenuContent>
            </Menu>
          </div>
        </div>
      </ContextActions>
      {open && sorted.length > 0 && (
        <div className="flex flex-col gap-px py-px">
          {shown.map((c) => (
            <ChatRow
              key={c.id}
              chat={c}
              active={c.id === activeChatId}
              onSelect={onSelect}
              compact
            />
          ))}
          {sorted.length > (full ? SHOWN : shown.length) && (
            <button
              type="button"
              data-row
              onClick={() => onShowAll(project.id)}
              className="flex h-7 items-center rounded-ctl pl-8 text-2xs text-fg-4 transition-colors hover:text-fg-2"
            >
              {full ? "Show fewer" : `Show ${sorted.length - shown.length} more`}
            </button>
          )}
        </div>
      )}
    </div>
  );
});

const startBtn =
  "flex h-8 min-w-0 items-center gap-1.5 rounded-ctl bg-glass-2 px-2 text-ui font-medium whitespace-nowrap text-fg transition-colors hover:bg-[var(--line-2)]";

const ChatRow = memo(function ChatRow({
  chat,
  active,
  onSelect,
  compact,
}: {
  chat: Chat;
  active: boolean;
  onSelect: (id: string) => void;
  compact?: boolean;
}) {
  const setView = useUi((s) => s.setView);
  const patchChat = useChats((s) => s.patchChat);
  const selecting = useSelection((s) => s.on);
  const picked = useSelection((s) => s.chats.includes(chat.id));
  const unseen = useChats((s) => s.unseen[chat.id]);
  useMinute();
  const [editing, setEditing] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (editing) input.current?.select();
  }, [editing]);
  const commit = (value: string) => {
    setEditing(false);
    const title = value.trim();
    if (title && title !== chat.title) void patchChat(chat.id, { title });
  };
  if (editing) {
    return (
      <input
        ref={input}
        defaultValue={chat.title}
        onBlur={(e) => commit(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter") commit(e.currentTarget.value);
          if (e.key === "Escape") setEditing(false);
        }}
        className={cn(
          "h-[30px] w-full rounded-ctl bg-surface-2 pr-2 text-ui text-fg shadow-[inset_0_0_0_1px_var(--iris)] outline-none",
          compact ? "pl-8" : "pl-2",
        )}
      />
    );
  }
  return (
    <ContextActions actions={() => chatActions(chat, { onRename: () => setEditing(true) })}>
      <div
        className={cn(
          "group relative flex h-[30px] items-center rounded-ctl pr-1.5 transition-colors data-[state=open]:bg-glass",
          compact ? "pl-8" : "pl-2",
          picked
            ? "bg-iris/15 text-fg"
            : active
              ? "bg-[var(--line-2)] text-fg"
              : "text-fg-2 hover:bg-glass hover:text-fg",
        )}
      >
        <button
          type="button"
          onPointerDown={(e) =>
            startPull(
              e,
              { label: chat.title, icon: MessageSquare },
              {
                out: (at) => void openChat(chat.id, at),
                onto: (id) =>
                  id !== chat.projectIds[0] &&
                  void patchChat(chat.id, {
                    projectIds: [id, ...chat.projectIds.filter((x) => x !== id)],
                  }),
              },
            )
          }
          onClick={(e) => {
            const sel = useSelection.getState();
            if (e.shiftKey) return sel.rangeTo(chat.id);
            if (e.ctrlKey || e.metaKey || sel.on) return sel.toggleChat(chat.id);
            onSelect(chat.id);
            setView("chat");
          }}
          data-row
          aria-current={active ? "page" : undefined}
          className="absolute inset-0 rounded-ctl"
          aria-label={chat.title}
        />
        {selecting && <Tick on={picked} className="mr-2" />}
        {chat.media && (
          <ImageIcon
            className="pointer-events-none relative mr-1.5 size-3.5 shrink-0 text-fg-4"
            strokeWidth={1.8}
          />
        )}
        <span className="pointer-events-none relative min-w-0 flex-1 truncate text-ui">
          {chat.title}
        </span>
        <span className="relative ml-2 flex min-w-7 shrink-0 items-center justify-end whitespace-nowrap">
          {isLive(chat) || unseen ? (
            <StatusDot
              status={isLive(chat) ? chat.status : unseen}
              className="-mr-1 group-hover:opacity-0"
            />
          ) : (
            <span className="pointer-events-none text-2xs text-fg-4 tabular-nums group-hover:opacity-0">
              {relativeTime(chat.updatedAt)}
            </span>
          )}
          <ChatMenu chat={chat} onRename={() => setEditing(true)} />
        </span>
      </div>
    </ContextActions>
  );
});

function Tick({ on, className }: { on: boolean; className?: string }) {
  return (
    <span
      aria-hidden
      className={cn(
        "pointer-events-none relative grid size-4 shrink-0 place-items-center rounded-[4px] transition-colors",
        on ? "bg-iris text-on-accent" : "shadow-[inset_0_0_0_1.5px_var(--line-3)]",
        className,
      )}
    >
      {on && <Check className="size-3" strokeWidth={3} />}
    </span>
  );
}

function SelectBar() {
  const picked = useSelection((s) => s.chats);
  const pickedProjects = useSelection((s) => s.projects);
  const { addChats, stop } = useSelection.getState();
  const chats = useChats((s) => s.chats);
  const { deleteChats, archiveChats, removeProjects } = useChats.getState();
  const [confirm, setConfirm] = useState(false);
  useEffect(() => {
    if (!confirm) return;
    const t = setTimeout(() => setConfirm(false), 3500);
    return () => clearTimeout(t);
  }, [confirm]);
  const live = new Set(chats.map((c) => c.id));
  const ids = picked.filter((id) => live.has(id));
  const month = 30 * 24 * 60 * 60 * 1000;
  const quick: Actions = [
    {
      label: "Chats with no reply",
      icon: MessageSquareDashed,
      onSelect: () =>
        void ipc
          .emptyChatIds()
          .then(addChats)
          .catch(() => {}),
    },
    {
      label: "Older than 30 days",
      icon: CalendarClock,
      onSelect: () =>
        addChats(
          chats.filter((c) => !c.pinned && Date.now() - c.updatedAt > month).map((c) => c.id),
        ),
    },
    { label: "All chats", icon: ListChecks, onSelect: () => addChats(chats.map((c) => c.id)) },
    "-",
    {
      label: "Clear selection",
      icon: X,
      onSelect: () => useSelection.setState({ chats: [], projects: [] }),
    },
  ];
  const count = ids.length + pickedProjects.length;
  return (
    <div className="mx-1.5 mb-1.5 flex flex-col gap-2 rounded-card bg-glass-2 p-2">
      <div className="flex items-center gap-1.5">
        <span className="flex-1 truncate pl-1 text-ui text-fg-2 tabular-nums">
          {count === 0 ? "Pick chats or projects" : `${count} selected`}
        </span>
        <Menu>
          <MenuTrigger asChild>
            <Button size="xs" variant="ghost">
              Quick select
            </Button>
          </MenuTrigger>
          <MenuContent align="end" className="min-w-[200px]">
            <DropdownActions actions={quick} />
          </MenuContent>
        </Menu>
        <Tip label="Done" keys={["Esc"]}>
          <Button size="icon-sm" variant="subtle" aria-label="Done selecting" onClick={stop}>
            <X />
          </Button>
        </Tip>
      </div>
      {count > 0 && (
        <div className="flex flex-wrap gap-1.5">
          {ids.length > 0 && (
            <>
              <Button
                size="xs"
                variant="secondary"
                onClick={() => {
                  void archiveChats(ids);
                  useSelection.setState({ chats: [] });
                }}
              >
                <Archive />
                Archive
              </Button>
              <Button
                size="xs"
                variant="danger"
                onClick={() => {
                  void deleteChats(ids);
                  useSelection.setState({ chats: [] });
                }}
              >
                <Trash2 />
                Delete {ids.length}
              </Button>
            </>
          )}
          {pickedProjects.length > 0 && (
            <Button
              size="xs"
              variant={confirm ? "danger" : "secondary"}
              onClick={() => {
                if (!confirm) return setConfirm(true);
                setConfirm(false);
                void removeProjects(pickedProjects);
                useSelection.setState({ projects: [] });
              }}
            >
              <FolderMinus />
              {confirm
                ? "Click again to remove"
                : `Remove ${pickedProjects.length} ${pickedProjects.length === 1 ? "project" : "projects"}`}
            </Button>
          )}
        </div>
      )}
      {pickedProjects.length > 0 && (
        <p className="px-1 text-2xs leading-relaxed text-fg-4">
          Removing a project only takes it out of ZOwnCode. Its files stay where they are and its
          chats move to the list below.
        </p>
      )}
    </div>
  );
}

function ChatMenu({ chat, onRename }: { chat: Chat; onRename: () => void }) {
  return (
    <Menu>
      <MenuTrigger asChild>
        <button
          type="button"
          aria-label="Chat actions"
          className="absolute -right-0.5 grid size-6 place-items-center rounded-[4px] text-fg-3 opacity-0 hover:bg-glass-2 hover:text-fg group-hover:opacity-100 data-[state=open]:opacity-100"
        >
          <MoreHorizontal className="size-4" />
        </button>
      </MenuTrigger>
      <MenuContent align="end" className="min-w-[190px]">
        <DropdownActions actions={chatActions(chat, { onRename })} />
      </MenuContent>
    </Menu>
  );
}

function Footer() {
  const view = useUi((s) => s.view);
  const suggested = useSuggestedCount();
  const setView = useUi((s) => s.setView);
  const openSettings = useUi((s) => s.openSettings);

  const item = (active: boolean) =>
    cn(
      "flex h-[30px] items-center gap-1.5 rounded-ctl px-2 text-ui transition-colors",
      active ? "bg-glass-2 text-fg" : "text-fg-3 hover:bg-glass hover:text-fg",
    );

  return (
    <div className="px-1.5 pt-1.5">
      <div className="flex flex-col">
        <DownloadStatus />
        <PlanStatus />
        <OllamaStatus />
        <NewsStatus />
        <PlannedStatus />
        <UsageStatus />
      </div>
      <div className="mt-1 flex items-center gap-0.5 border-t border-line pt-1.5">
        <button
          type="button"
          className={item(view === "memories")}
          onClick={() => useUi.getState().openMemories("all")}
        >
          Memories
          {suggested > 0 && (
            <span
              title={`${suggested} suggested`}
              className="grid h-4 min-w-4 place-items-center rounded-[4px] bg-iris/20 px-1 text-[10.5px] font-medium text-iris tabular-nums"
            >
              {suggested}
            </span>
          )}
        </button>
        <button type="button" className={item(view === "skills")} onClick={() => setView("skills")}>
          Skills
        </button>
        <button type="button" className={item(view === "models")} onClick={() => setView("models")}>
          Models
        </button>
        <Tip label="Settings" keys={[modKey, ","]} side="top">
          <button
            type="button"
            className="ml-auto grid size-[30px] shrink-0 place-items-center rounded-ctl text-fg-3 transition-colors hover:bg-glass hover:text-fg"
            onClick={() => openSettings()}
            aria-label="Settings"
          >
            <Settings className="size-4" strokeWidth={1.7} />
          </button>
        </Tip>
      </div>
    </div>
  );
}

const statusRow =
  "flex h-[26px] w-full items-center gap-2 rounded-ctl px-2 text-2xs text-fg-3 transition-colors hover:bg-glass hover:text-fg-2";

function DownloadStatus() {
  const job = useLocal((s) =>
    s.jobs.find((j) => j.state === "downloading" || j.state === "engine"),
  );
  if (!job) return null;
  const share = job.total > 0 ? job.done / job.total : 0;
  return (
    <button type="button" onClick={() => useUi.getState().setView("models")} className={statusRow}>
      <span className="min-w-0 truncate">Installing {job.label}</span>
      <span className="ml-auto flex shrink-0 items-center gap-1.5 text-fg-4 tabular-nums">
        <Meter value={share} className="w-10" />
        {Math.floor(share * 100)}%
      </span>
    </button>
  );
}

function PlanStatus() {
  const openSettings = useUi((s) => s.openSettings);
  const all = usePlan((s) => s.accounts);
  const accounts = all.filter((a) => a.status.connected && a.status.signedIn);
  if (accounts.length === 0) return null;
  const shown = accounts.slice(0, 3);
  return (
    <>
      {shown.map((a) => {
        const top = tightest(a.status.usage);
        const blocked = usageBlocked(a.status.usage) || a.mismatch;
        return (
          <button
            key={a.id}
            type="button"
            title={[
              `${planName(a.kind, a.status)}, ${a.name}`,
              ...(a.status.usage?.windows ?? []).map(leftLine),
            ].join("\n")}
            onClick={() => openSettings("providers")}
            className={statusRow}
          >
            <span
              className={cn("size-1.5 shrink-0 rounded-full", blocked ? "bg-rose" : "bg-mint")}
            />
            <span className="min-w-0 truncate">
              {accounts.length > 1 ? a.name : planName(a.kind, a.status)}
            </span>
            {top && (
              <span className="ml-auto flex shrink-0 items-center gap-1.5 text-fg-4 tabular-nums">
                <Meter value={1 - top.used} tone={meterTone(top.used, blocked)} className="w-8" />
                {percentLeft(top)}% left
              </span>
            )}
          </button>
        );
      })}
      {accounts.length > shown.length && (
        <button type="button" onClick={() => openSettings("providers")} className={statusRow}>
          {accounts.length - shown.length} more{" "}
          {accounts.length - shown.length === 1 ? "account" : "accounts"}
        </button>
      )}
    </>
  );
}

function useFresh() {
  const unseen = useChats((s) => Object.keys(s.unseen).length);
  const waiting = useChats((s) => s.chats.filter((c) => c.status === "waiting").length);
  return { unseen, waiting };
}

function NewsStatus() {
  const on = useUi((s) => s.view === "news");
  const { unseen, waiting } = useFresh();
  return (
    <button
      type="button"
      aria-current={on ? "page" : undefined}
      title="What your agents did in every project"
      onClick={() => useUi.getState().setView("news")}
      className={cn(statusRow, "h-[30px] text-ui", on ? "bg-glass-2 text-fg" : "text-fg-2")}
    >
      <Newspaper className="-ml-px size-3.5 shrink-0" strokeWidth={1.9} />
      What happened
      {(waiting > 0 || unseen > 0) && (
        <span className={cn("ml-auto text-2xs", waiting > 0 ? "text-amber" : "text-mint")}>
          {waiting > 0 ? `${waiting} waiting` : `${unseen} new`}
        </span>
      )}
    </button>
  );
}

function PlannedStatus() {
  const on = useUi((s) => s.view === "planned");
  const any = usePlanned((s) => s.list.length > 0);
  const next = usePlanned((s) =>
    s.list.reduce((at, t) => (t.on && t.nextAt && t.nextAt < at ? t.nextAt : at), Number.MAX_VALUE),
  );
  useMinute();
  if (!any) return null;
  return (
    <button
      type="button"
      aria-current={on ? "page" : undefined}
      title="Tasks that agents start by themselves"
      onClick={() => useUi.getState().setView("planned")}
      className={cn(statusRow, "h-[30px] text-ui", on ? "bg-glass-2 text-fg" : "text-fg-2")}
    >
      <CalendarClock className="-ml-px size-3.5 shrink-0" strokeWidth={1.9} />
      Planned
      {next < Number.MAX_VALUE && (
        <span className="ml-auto truncate pl-2 text-2xs text-fg-3">{fromNow(next)}</span>
      )}
    </button>
  );
}

function UsageStatus() {
  const on = useUi((s) => s.view === "stats");
  const today = useToday()?.total;
  const used = today && today.tokens + today.cached > 0;
  return (
    <button
      type="button"
      aria-current={on ? "page" : undefined}
      title={
        used
          ? [
              `Today: ${compactNumber(today.tokens)} tokens and ${compactNumber(today.cached)} from cache`,
              today.cost >= 0.005 && `${formatMoney(today.cost)} at API prices`,
              today.ms > 0 && `${hours(today.ms)} of work`,
            ]
              .filter(Boolean)
              .join("\n")
          : "Tokens, API prices and work time"
      }
      onClick={() => useUi.getState().setView("stats")}
      className={cn(statusRow, "h-[30px] text-ui", on ? "bg-glass-2 text-fg" : "text-fg-2")}
    >
      <ChartNoAxesColumn className="-ml-px size-3.5 shrink-0" strokeWidth={1.9} />
      Usage
      {used && (
        <span className="ml-auto text-2xs text-fg-3 tabular-nums">
          {compactNumber(today.tokens)} today
          {today.cost >= 0.005 && `, ${formatMoney(today.cost)}`}
        </span>
      )}
    </button>
  );
}

function OllamaStatus() {
  const openSettings = useUi((s) => s.openSettings);
  const status = useOllama((s) => s.status);
  const refresh = useOllama((s) => s.refresh);
  useEffect(() => {
    void refresh();
    const t = setInterval(() => void refresh(), 60_000);
    return () => clearInterval(t);
  }, [refresh]);
  const used = useChats((s) => s.models.some((x) => x.providerKind === "ollama"));
  const running = status?.running;
  const count = status?.models.length ?? 0;
  if (!running && !used) return null;
  return (
    <button type="button" onClick={() => openSettings("ollama")} className={statusRow}>
      <span className={cn("size-1.5 shrink-0 rounded-full", running ? "bg-mint" : "bg-fg-4")} />
      {status === null ? "Checking Ollama" : running ? "Ollama running" : "Ollama not running"}
      {running && (
        <span className="ml-auto text-fg-4">
          {count} {count === 1 ? "model" : "models"}
        </span>
      )}
    </button>
  );
}

function Rail() {
  const { desk, all } = useDesk();
  const wall = useUi((s) => s.view === "projects");
  const planned = usePlanned((s) => s.list.length > 0);
  const chats = useChats((s) => s.chats);
  const { newChat } = useChats.getState();
  const openProject = useUi((s) => s.openProject);
  const showing = useUi((s) => (s.view === "project" ? s.projectId : null));
  const setView = useUi((s) => s.setView);
  const openSettings = useUi((s) => s.openSettings);
  const railBtn =
    "relative grid size-9 shrink-0 place-items-center rounded-ctl text-fg-3 transition-colors hover:bg-glass-2 hover:text-fg [&_svg]:size-[17px]";

  return (
    <div className="flex h-full flex-col items-center gap-0.5 pb-1">
      <Tip label="New chat" keys={[modKey, "N"]} side="right">
        <button
          type="button"
          aria-label="New chat"
          onClick={() => {
            newChat();
            setView("chat");
          }}
          className={cn(railBtn, "bg-glass-2")}
        >
          <Plus className="text-iris" strokeWidth={2.2} />
        </button>
      </Tip>
      <Tip label="New image or video" keys={[modKey, "Shift", "N"]} side="right">
        <button
          type="button"
          aria-label="New image or video"
          onClick={() => void openStudio()}
          className={cn(railBtn, "mt-1 bg-glass-2")}
        >
          <ImagePlus className="text-iris" strokeWidth={1.9} />
        </button>
      </Tip>
      <div className="my-1.5 h-px w-6 shrink-0 bg-line" />
      {desk.map((p) => (
        <ContextActions key={p.id} actions={() => projectActions(p)}>
          <span className="contents">
            <Tip label={p.name} side="right">
              <button
                type="button"
                aria-label={`Open ${p.name}`}
                className={cn(
                  railBtn,
                  "data-[state=open]:bg-glass-2",
                  showing === p.id && "bg-glass-2",
                )}
                onClick={() => openProject(p.id)}
              >
                <ProjectIcon project={p} size={22} />
                {chats.some((c) => c.projectIds[0] === p.id && c.status === "waiting") && (
                  <span className="absolute top-1 right-1 size-[7px] rounded-full bg-amber" />
                )}
              </button>
            </Tip>
          </span>
        </ContextActions>
      ))}
      {all > 0 && (
        <Tip label="All projects" keys={[modKey, "O"]} side="right">
          <button
            type="button"
            aria-label="All projects"
            aria-pressed={wall}
            onClick={toggleWall}
            className={cn(railBtn, wall && "bg-glass-2 text-fg")}
          >
            <LayoutDashboard strokeWidth={1.7} />
          </button>
        </Tip>
      )}
      <div className="flex-1" />
      <Tip label="What happened" keys={[modKey, "H"]} side="right">
        <button
          type="button"
          aria-label="What happened"
          className={railBtn}
          onClick={() => setView("news")}
        >
          <Newspaper strokeWidth={1.7} />
        </button>
      </Tip>
      {planned && (
        <Tip label="Planned tasks" side="right">
          <button
            type="button"
            aria-label="Planned tasks"
            className={railBtn}
            onClick={() => setView("planned")}
          >
            <CalendarClock strokeWidth={1.7} />
          </button>
        </Tip>
      )}
      <Tip label="Usage" side="right">
        <button
          type="button"
          aria-label="Usage"
          className={railBtn}
          onClick={() => setView("stats")}
        >
          <ChartNoAxesColumn strokeWidth={1.7} />
        </button>
      </Tip>
      <Tip label="Memories" side="right">
        <button
          type="button"
          className={railBtn}
          onClick={() => useUi.getState().openMemories("all")}
        >
          <Brain strokeWidth={1.7} />
        </button>
      </Tip>
      <Tip label="Skills" side="right">
        <button type="button" className={railBtn} onClick={() => setView("skills")}>
          <Sparkles strokeWidth={1.7} />
        </button>
      </Tip>
      <Tip label="Models" side="right">
        <button type="button" className={railBtn} onClick={() => setView("models")}>
          <HardDriveDownload strokeWidth={1.7} />
        </button>
      </Tip>
      <Tip label="Settings" keys={[modKey, ","]} side="right">
        <button type="button" className={railBtn} onClick={() => openSettings()}>
          <Settings strokeWidth={1.7} />
        </button>
      </Tip>
    </div>
  );
}
