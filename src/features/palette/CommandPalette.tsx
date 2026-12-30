import { Command } from "cmdk";
import {
  AppWindow,
  Brain,
  CalendarClock,
  ChartNoAxesColumn,
  Download,
  FolderPlus,
  Gauge,
  HardDriveDownload,
  Image,
  ImagePlus,
  LayoutDashboard,
  MessageSquare,
  Newspaper,
  PanelLeft,
  PanelRight,
  Plus,
  Search,
  Settings,
  Shrink,
  Sparkles,
  SquareTerminal,
  SunMoon,
  TextSearch,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Dialog, DialogContent, DialogTitle } from "@/components/ui/dialog";
import { Kbd, Shortcut } from "@/components/ui/kbd";
import { showTerminalChats } from "@/features/chat/fromTerminal";
import { useMeta } from "@/features/panels/meta";
import { addFolders } from "@/features/projects/adding";
import { ProjectIcon } from "@/features/projects/ProjectIcon";
import { PANELS, PRESETS, WIDGETS } from "@/lib/arrange";
import { exportChat } from "@/lib/exportChat";
import { ipc } from "@/lib/ipc";
import { inTauri, modKey } from "@/lib/platform";
import { THEMES } from "@/lib/themes";
import type { SearchHit } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { openStudio } from "@/stores/media";
import { planTask } from "@/stores/planned";
import { useUi } from "@/stores/ui";
import { openEmpty, openHere } from "@/stores/windows";
import { requestFind } from "../chat/FindBar";
import { compactNow, requestOpen } from "../composer/commands";
import { ProviderMark } from "../composer/ProviderMark";

function Highlight({ text, query }: { text: string; query: string }) {
  const i = query ? text.toLowerCase().indexOf(query.toLowerCase()) : -1;
  if (i < 0) return <>{text}</>;
  return (
    <>
      {text.slice(0, i)}
      <mark className="rounded-[3px] bg-iris/25 px-0.5 text-fg">
        {text.slice(i, i + query.length)}
      </mark>
      {text.slice(i + query.length)}
    </>
  );
}

const itemCls =
  "flex h-9 cursor-default items-center gap-2.5 rounded-ctl px-2.5 text-ui text-fg-2 data-[selected=true]:bg-glass-2 data-[selected=true]:text-fg [&_svg]:size-4 [&_svg]:text-fg-3 [&_svg]:transition-colors data-[selected=true]:[&_svg]:text-fg";

export function CommandPalette() {
  const open = useUi((s) => s.paletteOpen);
  const setOpen = useUi((s) => s.setPalette);
  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogContent
        className="top-[15%] w-[min(640px,92vw)] translate-y-0 overflow-hidden p-0"
        aria-describedby={undefined}
      >
        <DialogTitle className="sr-only">Command palette</DialogTitle>
        <Palette close={() => setOpen(false)} />
      </DialogContent>
    </Dialog>
  );
}

function Palette({ close }: { close: () => void }) {
  const ui = useUi.getState();
  const meta = useMeta();
  const chats = useChats((s) => s.chats);
  const projects = useChats((s) => s.projects);
  const models = useChats((s) => s.models);
  const activeChatId = useChats((s) => s.activeChatId);
  const { selectChat, newChat, setDefaultModel } = useChats.getState();

  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<SearchHit[]>([]);
  const seq = useRef(0);
  useEffect(() => {
    const q = query.trim();
    if (q.length < 2 || !inTauri) {
      setHits([]);
      return;
    }
    const id = ++seq.current;
    const t = setTimeout(() => {
      ipc
        .searchMessages(q)
        .then((r) => id === seq.current && setHits(r))
        .catch(() => {});
    }, 140);
    return () => clearTimeout(t);
  }, [query]);

  const exportActive = (chatId: string) =>
    exportChat(chatId, chats.find((c) => c.id === chatId)?.title ?? "chat");

  const run = (fn: () => void) => () => {
    fn();
    close();
  };

  return (
    <Command loop className="flex flex-col">
      <div className="flex h-[52px] items-center gap-3 border-b border-line px-4">
        <Search className="size-4 shrink-0 text-fg-4" strokeWidth={1.9} />
        <Command.Input
          autoFocus
          value={query}
          onValueChange={setQuery}
          placeholder="Search chats, projects and commands"
          className="h-full min-w-0 flex-1 bg-transparent text-[15px] text-fg outline-none placeholder:text-fg-4"
        />
        <Kbd>Esc</Kbd>
      </div>
      <Command.List className="max-h-[min(440px,60vh)] overflow-y-auto p-1.5">
        <Command.Empty className="py-10 text-center text-ui text-fg-3">
          Nothing matches that.
        </Command.Empty>
        <Command.Group heading="Actions" className="palette-group">
          <Command.Item
            className={itemCls}
            onSelect={run(() => {
              newChat();
              ui.setView("chat");
            })}
          >
            <Plus /> New chat <Shortcut keys={[modKey, "N"]} className="ml-auto" />
          </Command.Item>
          <Command.Item
            value="new image or video picture photo clip generate"
            className={itemCls}
            onSelect={run(openStudio)}
          >
            <ImagePlus /> New image or video{" "}
            <Shortcut keys={[modKey, "Shift", "N"]} className="ml-auto" />
          </Command.Item>
          <Command.Item className={itemCls} onSelect={run(ui.toggleSidebar)}>
            <PanelLeft /> Toggle sidebar <Shortcut keys={[modKey, "B"]} className="ml-auto" />
          </Command.Item>
          <Command.Item className={itemCls} onSelect={run(ui.toggleDocks)}>
            <PanelRight /> Show or hide the panels{" "}
            <Shortcut keys={[modKey, "J"]} className="ml-auto" />
          </Command.Item>
          <Command.Item className={itemCls} onSelect={run(() => void openEmpty())}>
            <AppWindow /> New window
          </Command.Item>
          <Command.Item className={itemCls} onSelect={run(() => void openHere())}>
            <AppWindow /> Open this chat in a new window
            <Shortcut keys={[modKey, "Shift", "O"]} className="ml-auto" />
          </Command.Item>
          <Command.Item className={itemCls} onSelect={run(() => ui.setView("projects"))}>
            <LayoutDashboard /> All projects
            <Shortcut keys={[modKey, "O"]} className="ml-auto" />
          </Command.Item>
          <Command.Item
            value="what happened news finished overview all agents"
            className={itemCls}
            onSelect={run(() => ui.setView("news"))}
          >
            <Newspaper /> What happened in all projects
            <Shortcut keys={[modKey, "H"]} className="ml-auto" />
          </Command.Item>
          <Command.Item
            value="planned tasks schedule later night cron automatic"
            className={itemCls}
            onSelect={run(() => ui.setView("planned"))}
          >
            <CalendarClock /> Planned tasks
          </Command.Item>
          <Command.Item
            value="plan a task schedule for later"
            className={itemCls}
            onSelect={run(() => planTask())}
          >
            <CalendarClock /> Plan a task for later
          </Command.Item>
          <Command.Item className={itemCls} onSelect={run(() => void addFolders())}>
            <FolderPlus /> Add projects, one or many folders
          </Command.Item>
          <Command.Item
            value="go on with a chat from the terminal claude code codex import resume continue"
            className={itemCls}
            onSelect={run(showTerminalChats)}
          >
            <SquareTerminal /> Go on with a chat from the terminal
          </Command.Item>
          <Command.Item className={itemCls} onSelect={run(() => ui.openMemories("all"))}>
            <Brain /> Memories
          </Command.Item>
          <Command.Item className={itemCls} onSelect={run(() => ui.setView("skills"))}>
            <Sparkles /> Skills
          </Command.Item>
          <Command.Item className={itemCls} onSelect={run(() => ui.setView("models"))}>
            <HardDriveDownload /> Models
          </Command.Item>
          <Command.Item className={itemCls} onSelect={run(() => ui.setView("stats"))}>
            <ChartNoAxesColumn /> Usage: tokens, cost and work time
          </Command.Item>
          <Command.Item className={itemCls} onSelect={run(() => ui.openSettings("appearance"))}>
            <SunMoon /> Appearance settings
          </Command.Item>
          <Command.Item className={itemCls} onSelect={run(() => ui.openSettings())}>
            <Settings /> Settings <Shortcut keys={[modKey, ","]} className="ml-auto" />
          </Command.Item>
        </Command.Group>
        {query.trim() && (
          <Command.Group heading="Panels, layouts and themes" className="palette-group">
            {[...PANELS, ...WIDGETS, ...Object.values(ui.ownWidgets).map((w) => w.id)].map((id) => {
              const { label, icon: Icon } = meta(id);
              return (
                <Command.Item
                  key={id}
                  value={`panel ${label} show open`}
                  className={itemCls}
                  onSelect={run(() => {
                    ui.setView("chat");
                    ui.showPanel(id);
                  })}
                >
                  <Icon /> Show {label.toLowerCase()}
                </Command.Item>
              );
            })}
            <Command.Item
              value="build your own layout customize widgets design cockpit"
              className={itemCls}
              onSelect={run(() => ui.startBuilding("current"))}
            >
              <LayoutDashboard /> Build your own layout
            </Command.Item>
            {[...PRESETS, ...ui.ownLayouts].map((l) => (
              <Command.Item
                key={l.id}
                value={`layout ${l.label} view mode ${l.id}`}
                className={itemCls}
                onSelect={run(() => {
                  ui.setLayout(l.id);
                  ui.setView("chat");
                })}
              >
                <LayoutDashboard /> {l.label} layout
              </Command.Item>
            ))}
            {THEMES.map((t) => (
              <Command.Item
                key={t.id}
                value={`theme ${t.label} ${t.kind === "dawn" ? "light" : "dark"} colors ${t.id}`}
                className={itemCls}
                onSelect={run(() => ui.pickTheme(t))}
              >
                <span
                  aria-hidden
                  className="size-4 shrink-0 rounded-[4px] shadow-[inset_0_0_0_1px_var(--line-3)]"
                  style={{ background: `linear-gradient(135deg, ${t.bg} 52%, ${t.accent} 52%)` }}
                />
                {t.label} theme
              </Command.Item>
            ))}
          </Command.Group>
        )}
        {activeChatId && (
          <Command.Group heading="This chat" className="palette-group">
            <Command.Item
              className={itemCls}
              onSelect={run(() => {
                ui.setView("chat");
                setTimeout(() => requestFind(), 60);
              })}
            >
              <Search /> Find in this chat <Shortcut keys={[modKey, "F"]} className="ml-auto" />
            </Command.Item>
            <Command.Item
              className={itemCls}
              onSelect={run(() => {
                compactNow(activeChatId);
              })}
            >
              <Shrink /> Summarize earlier messages
            </Command.Item>
            <Command.Item
              className={itemCls}
              onSelect={run(() => {
                ui.setView("chat");
                setTimeout(() => requestOpen("context"), 60);
              })}
            >
              <Gauge /> Context
            </Command.Item>
            <Command.Item className={itemCls} onSelect={run(() => void exportActive(activeChatId))}>
              <Download /> Export as Markdown
            </Command.Item>
          </Command.Group>
        )}
        {projects.length > 0 && (
          <Command.Group heading="Projects" className="palette-group">
            {projects.map((p) => (
              <Command.Item
                key={p.id}
                value={`project ${p.name} ${p.path}`}
                className={itemCls}
                onSelect={run(() => ui.openProject(p.id))}
              >
                <ProjectIcon project={p} size={16} />
                <span className="truncate">{p.name}</span>
                <span className="ml-auto min-w-0 truncate pl-4 font-mono text-[11px] text-fg-4">
                  {p.path}
                </span>
              </Command.Item>
            ))}
          </Command.Group>
        )}
        <Command.Group heading="Chats" className="palette-group">
          {chats.map((c) => {
            const p = projects.find((x) => x.id === c.projectIds[0]);
            return (
              <Command.Item
                key={c.id}
                value={`${c.title} ${p?.name ?? ""}`}
                className={itemCls}
                onSelect={run(() => {
                  selectChat(c.id);
                  ui.setView("chat");
                })}
              >
                {c.media ? <Image /> : <MessageSquare />}
                <span className="truncate">{c.title}</span>
                {p && <span className="ml-auto shrink-0 text-2xs text-fg-4">{p.name}</span>}
              </Command.Item>
            );
          })}
        </Command.Group>
        {hits.length > 0 && (
          <Command.Group heading="In conversations" className="palette-group">
            {hits.map((h) => (
              <Command.Item
                key={h.messageId}
                value={`${h.messageId} ${query} ${h.snippet}`}
                className={`${itemCls} h-auto items-start py-2`}
                onSelect={run(() => {
                  selectChat(h.chatId);
                  ui.setView("chat");
                  setTimeout(() => requestFind(query.trim()), 200);
                })}
              >
                <TextSearch className="mt-0.5 shrink-0" />
                <span className="min-w-0 flex-1">
                  <span className="block truncate text-fg">{h.chatTitle}</span>
                  <span className="mt-0.5 line-clamp-2 text-2xs leading-relaxed text-fg-3">
                    <Highlight text={h.snippet} query={query.trim()} />
                  </span>
                </span>
              </Command.Item>
            ))}
          </Command.Group>
        )}
        <Command.Group heading="Models" className="palette-group">
          {models.map((m) => (
            <Command.Item
              key={`${m.providerId}/${m.modelId}`}
              value={`model ${m.label} ${m.modelId}`}
              className={itemCls}
              onSelect={run(() =>
                setDefaultModel({ providerId: m.providerId, modelId: m.modelId }),
              )}
            >
              <ProviderMark kind={m.providerKind} providerId={m.providerId} modelId={m.modelId} />{" "}
              Use {m.label} for new chats
            </Command.Item>
          ))}
        </Command.Group>
      </Command.List>
      <div className="flex h-9 items-center gap-4 border-t border-line bg-well px-3.5 text-2xs text-fg-4">
        <span className="flex items-center gap-1.5">
          <Kbd>↑</Kbd>
          <Kbd>↓</Kbd>
          Move
        </span>
        <span className="flex items-center gap-1.5">
          <Kbd>↵</Kbd>
          Open
        </span>
        <span className="ml-auto">Type to search inside conversations too</span>
      </div>
    </Command>
  );
}
