import { ChevronDown, FolderGit2, PanelLeft, PanelRight, Search } from "lucide-react";
import { memo, useEffect, useRef, useState } from "react";
import { DropdownActions } from "@/components/ui/actions";
import { Shortcut } from "@/components/ui/kbd";
import { Menu, MenuContent, MenuTrigger } from "@/components/ui/menu";
import { Tip } from "@/components/ui/tooltip";
import { SIDE_NAME } from "@/features/panels/meta";
import { chatActions } from "@/features/projects/actions";
import { ProjectIcon } from "@/features/projects/ProjectIcon";
import { dockOpen, SIDES, type Side } from "@/lib/arrange";
import { cn } from "@/lib/cn";
import { isMac, modKey } from "@/lib/platform";
import type { Chat } from "@/lib/types";
import { useActiveChat, useChats } from "@/stores/chats";
import { useChatCopies } from "@/stores/copies";
import { arrangementOf, useArrangement, useSidebarCollapsed, useUi } from "@/stores/ui";
import { LayoutMenu } from "./LayoutMenu";
import { WindowControls } from "./WindowControls";

const iconButton =
  "grid size-7 place-items-center rounded-ctl text-fg-3 transition-colors hover:bg-glass-2 hover:text-fg";

export const Titlebar = memo(function Titlebar() {
  const toggleSidebar = useUi((s) => s.toggleSidebar);
  const collapsed = useSidebarCollapsed();
  const mirrored = useArrangement().sidebar === "right";
  const SideIcon = mirrored ? PanelRight : PanelLeft;
  const slim = collapsed || mirrored;
  const setPalette = useUi((s) => s.setPalette);
  const view = useUi((s) => s.view);

  return (
    <header className="relative z-20 flex h-10 shrink-0 items-center" data-tauri-drag-region>
      <div
        className={cn(
          "flex h-full shrink-0 items-center transition-[width] duration-200 ease-[var(--ease-out-quint)]",
          isMac ? "pl-[82px]" : "pl-3",
        )}
        data-sidebar
        style={{ width: slim ? (isMac ? 122 : 52) : "calc(var(--sidebar-w) + 10px)" }}
        data-tauri-drag-region
      >
        <Tip label={collapsed ? "Show sidebar" : "Hide sidebar"} keys={[modKey, "B"]}>
          <button
            type="button"
            onClick={toggleSidebar}
            aria-label="Sidebar"
            aria-expanded={!collapsed}
            className={iconButton}
          >
            <SideIcon className="size-4" strokeWidth={1.7} />
          </button>
        </Tip>
      </div>

      <Crumb />

      <div className={cn("flex h-full shrink-0 items-center gap-1 pr-1", isMac && "pr-2.5")}>
        <button
          type="button"
          onClick={() => setPalette(true)}
          className="flex h-7 w-[clamp(150px,20vw,230px)] items-center gap-2 rounded-ctl bg-glass px-2.5 text-ui whitespace-nowrap text-fg-3 transition-colors hover:bg-glass-2 hover:text-fg-2"
        >
          <Search className="size-3.5" strokeWidth={1.8} />
          <span className="flex-1 truncate text-left">Search or run</span>
          <Shortcut keys={[modKey, "K"]} />
        </button>
        {view === "chat" && <LayoutMenu />}
        {view === "chat" && <DockButtons />}
      </div>
      {!isMac && <WindowControls />}
    </header>
  );
});

const SHAPE: Record<Side, [number, number, number, number]> = {
  left: [2.5, 3.5, 4, 9],
  right: [9.5, 3.5, 4, 9],
  bottom: [2.5, 8.7, 11, 3.8],
};

function DockButtons() {
  const a = useArrangement();
  const { arrange, toggleDocks } = useUi.getState();
  const used = SIDES.filter((side) => a[side].groups.length > 0);
  const several = used.length > 1;
  return (
    <div className="flex">
      {(several ? used : used.length === 1 ? used : (["right"] as const)).map((side) => {
        const open = a[side].open;
        const [x, y, w, h] = SHAPE[side];
        const what = several ? `the ${SIDE_NAME[side].toLowerCase()} panels` : "the panels";
        return (
          <Tip
            key={side}
            label={`${open ? "Hide" : "Show"} ${what}`}
            keys={several ? undefined : [modKey, "J"]}
          >
            <button
              type="button"
              onClick={() =>
                several
                  ? arrange((x) => dockOpen(x, side, !arrangementOf(useUi.getState())[side].open))
                  : toggleDocks()
              }
              aria-label={`${SIDE_NAME[side]} panels`}
              aria-expanded={open}
              className={cn(iconButton, open && "text-fg")}
            >
              <svg aria-hidden viewBox="0 0 16 16" className="size-4">
                <rect
                  x={1.6}
                  y={2.6}
                  width={12.8}
                  height={10.8}
                  rx={2}
                  fill="none"
                  stroke="currentColor"
                  strokeWidth={1.15}
                />
                <rect
                  x={x}
                  y={y}
                  width={w}
                  height={h}
                  rx={1}
                  fill="currentColor"
                  className={cn("transition-opacity", open ? "opacity-90" : "opacity-30")}
                />
              </svg>
            </button>
          </Tip>
        );
      })}
    </div>
  );
}

function Crumb() {
  const view = useUi((s) => s.view);
  const studio = useChats((s) => s.draft.media);
  const projects = useChats((s) => s.projects);
  const shownId = useUi((s) => s.projectId);
  const chat = useActiveChat();
  const copies = useChatCopies(chat?.id);
  const openProject = useUi((s) => s.openProject);
  const project = chat ? projects.find((p) => p.id === chat.projectIds[0]) : undefined;
  const plain = {
    memories: "Memories",
    skills: "Skills",
    models: "Models",
    stats: "Usage",
    projects: "All projects",
    compare: "Side by side",
    news: "What happened",
    planned: "Planned tasks",
    project: projects.find((p) => p.id === shownId)?.name ?? "Project",
    chat: studio ? "New image or video" : "New chat",
  }[view];

  return (
    <div className="flex min-w-0 flex-1 items-center gap-1 pr-3 text-ui" data-tauri-drag-region>
      {view === "chat" && chat ? (
        <>
          {project && (
            <>
              <button
                type="button"
                onClick={() => openProject(project.id)}
                title={project.path}
                className="flex h-7 shrink-0 items-center gap-1.5 rounded-ctl px-1.5 text-fg-3 transition-colors hover:bg-glass-2 hover:text-fg"
              >
                <ProjectIcon project={project} size={14} />
                <span className="max-w-[160px] truncate">{project.name}</span>
              </button>
              {copies.length > 0 && (
                <Tip label={`Works in its own copy, on the branch ${copies[0].branch}`}>
                  <span className="grid size-5 shrink-0 place-items-center text-fg-3">
                    <FolderGit2 className="size-3.5" strokeWidth={1.8} aria-label="Own copy" />
                  </span>
                </Tip>
              )}
              <span aria-hidden className="shrink-0 text-fg-4">
                /
              </span>
            </>
          )}
          <ChatTitle key={chat.id} chat={chat} />
        </>
      ) : (
        <span className="pointer-events-none truncate px-1.5 font-medium text-fg-2">{plain}</span>
      )}
    </div>
  );
}

function ChatTitle({ chat }: { chat: Chat }) {
  const [editing, setEditing] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (!editing) return;
    const t = setTimeout(() => input.current?.select(), 0);
    return () => clearTimeout(t);
  }, [editing]);
  const commit = (value: string) => {
    setEditing(false);
    const title = value.trim();
    if (title && title !== chat.title) void useChats.getState().patchChat(chat.id, { title });
  };
  if (editing)
    return (
      <input
        ref={input}
        defaultValue={chat.title}
        aria-label="Chat name"
        onBlur={(e) => commit(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter") commit(e.currentTarget.value);
          if (e.key === "Escape") {
            e.stopPropagation();
            setEditing(false);
          }
        }}
        className="h-7 w-[min(420px,100%)] rounded-ctl bg-surface-2 px-1.5 text-fg shadow-[inset_0_0_0_1px_var(--iris)] outline-none"
      />
    );
  return (
    <Menu>
      <MenuTrigger asChild>
        <button
          type="button"
          onDoubleClick={() => setEditing(true)}
          className="group/title flex h-7 min-w-0 items-center gap-1 rounded-ctl px-1.5 font-medium text-fg-2 transition-colors hover:bg-glass-2 hover:text-fg data-[state=open]:bg-glass-2 data-[state=open]:text-fg"
        >
          <span className="truncate">{chat.title}</span>
          <ChevronDown
            className="size-3 shrink-0 text-fg-4 opacity-0 group-hover/title:opacity-100 group-focus-visible/title:opacity-100 group-data-[state=open]/title:opacity-100"
            strokeWidth={2.2}
          />
        </button>
      </MenuTrigger>
      <MenuContent className="min-w-[200px]">
        <DropdownActions actions={chatActions(chat, { onRename: () => setEditing(true) })} />
      </MenuContent>
    </Menu>
  );
}
