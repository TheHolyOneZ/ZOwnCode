import {
  AppWindow,
  CircleDollarSign,
  Clock,
  FileCode2,
  FolderCode,
  FolderTree,
  Fuel,
  Gauge,
  GitCompareArrows,
  Globe,
  Hourglass,
  ListChecks,
  type LucideIcon,
  MessagesSquare,
  Plug,
  SquareChevronRight,
  SquareTerminal,
  StickyNote,
  Timer,
  UsersRound,
} from "lucide-react";
import { isOwn, type PanelId, type PanelKind, type Side, type WidgetKind } from "@/lib/arrange";
import { type OwnKind, type OwnWidget, useUi } from "@/stores/ui";

export interface PanelMeta {
  label: string;
  hint: string;
  icon: LucideIcon;
}

const PANEL: Record<PanelKind | WidgetKind, PanelMeta> = {
  changes: { label: "Changes", hint: "What the agent changed", icon: GitCompareArrows },
  terminal: { label: "Terminal", hint: "Your shells and running commands", icon: SquareTerminal },
  files: { label: "Files", hint: "The folder tree", icon: FolderTree },
  editor: { label: "Editor", hint: "All open files, from anywhere", icon: FileCode2 },
  "project-editor": {
    label: "Project editor",
    hint: "Only the files you opened in this chat",
    icon: FolderCode,
  },
  page: { label: "Page", hint: "Your running app. Click what should change", icon: AppWindow },
  plan: { label: "Plan", hint: "The agent's steps", icon: ListChecks },
  limits: { label: "Limits", hint: "What is left of your plans", icon: Gauge },
  run: { label: "Run", hint: "What the agent does right now", icon: Timer },
  tools: { label: "Tools", hint: "Which MCP servers are active and up to date", icon: Plug },
  cost: {
    label: "Usage",
    hint: "Tokens, and what they'd cost with an API key",
    icon: CircleDollarSign,
  },
  drain: {
    label: "Chat usage",
    hint: "What this chat uses, and which chats use most",
    icon: Fuel,
  },
  time: { label: "Work time", hint: "How long your agents worked", icon: Hourglass },
  accounts: { label: "Accounts", hint: "All your plans at a glance", icon: UsersRound },
  chats: { label: "Chats", hint: "What works, and what needs you", icon: MessagesSquare },
  clock: { label: "Clock", hint: "Time and date", icon: Clock },
};

export const OWN_KIND: Record<OwnKind, PanelMeta> = {
  note: { label: "Note", hint: "Text you write yourself", icon: StickyNote },
  command: { label: "Command", hint: "Shows what a command prints", icon: SquareChevronRight },
  page: { label: "Local page", hint: "A page from this computer", icon: Globe },
};

export function metaOf(id: PanelId, own: Record<string, OwnWidget>): PanelMeta {
  if (!isOwn(id)) return PANEL[id];
  const w = own[id];
  if (!w) return { ...OWN_KIND.note, label: "Deleted widget" };
  return { ...OWN_KIND[w.kind], label: w.name || OWN_KIND[w.kind].label };
}

export function useMeta(): (id: PanelId) => PanelMeta {
  const own = useUi((s) => s.ownWidgets);
  return (id) => metaOf(id, own);
}

export const SIDE_NAME: Record<Side, string> = {
  left: "Left",
  right: "Right",
  bottom: "Bottom",
};
