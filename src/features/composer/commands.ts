import {
  Brain,
  CalendarClock,
  ChartNoAxesColumn,
  Clapperboard,
  Download,
  FileText,
  Gauge,
  HardDriveDownload,
  ImageIcon,
  Layers,
  type LucideIcon,
  Plus,
  ScanSearch,
  Settings,
  Shrink,
  TrendingUp,
  Undo2,
} from "lucide-react";
import { useEffect, useRef } from "react";
import { toast } from "sonner";
import { exportChat } from "@/lib/exportChat";
import { errorMessage, ipc } from "@/lib/ipc";
import type { Chat, ChatMode, MediaKind } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { planTask } from "@/stores/planned";
import { useUi } from "@/stores/ui";
import { requestRewind } from "../chat/RewindDialog";

export interface CommandContext {
  chat?: Chat;
  projectIds: string[];
  mode: ChatMode;
}

export interface AppCommand {
  name: string;
  detail: string;
  icon: LucideIcon;
  takes?: string;
  create?: MediaKind;
  leaveToCli?: boolean;
  when?: (c: CommandContext) => boolean;
  unless?: string;
  run?: (c: CommandContext, rest: string) => void;
  prompt?: (rest: string) => string;
}

export type OpenTarget = "context" | "model";

export function requestOpen(target: OpenTarget) {
  window.dispatchEvent(new CustomEvent("zown:open", { detail: target }));
}

export function useOpenRequest(target: OpenTarget, open: () => void) {
  const latest = useRef(open);
  latest.current = open;
  useEffect(() => {
    const on = (e: Event) => {
      if ((e as CustomEvent<OpenTarget>).detail === target) latest.current();
    };
    window.addEventListener("zown:open", on);
    return () => window.removeEventListener("zown:open", on);
  }, [target]);
}

export function compactNow(chatId: string, focus?: string) {
  toast.promise(ipc.compactChat(chatId, focus), {
    loading: "Summarizing earlier messages…",
    success: (done) =>
      done ? "Done. The model now reads a summary" : "Too short to summarize yet",
    error: (e) => errorMessage(e),
  });
}

const INIT = `Look through this project and write an AGENTS.md in its root, so any coding agent can start working here quickly. If there already is an AGENTS.md or CLAUDE.md, improve that file and keep what is still true.

Put in only what someone can't see at a glance:
- how to install, run, test, lint and build it, with the exact commands
- how the parts fit together and where the important code lives
- conventions the code follows, and mistakes that are easy to make here

Check the commands against the project's own files, don't guess. Keep it under 80 lines.`;

const REVIEW = `Review the changes in this project that aren't committed yet. Read the diff and enough of the code around it to judge it.

Look for things that would really go wrong: bugs, unhandled cases, broken callers, security problems, missing tests for risky parts. Skip matters of taste.

List what you found, worst first, each with the file and line, what goes wrong and how to fix it. If nothing is wrong, say so. Don't change any files.`;

export const COMMANDS: AppCommand[] = [
  {
    name: "image",
    detail: "Make an image from a description",
    icon: ImageIcon,
    takes: "what it should show",
    create: "image",
  },
  {
    name: "video",
    detail: "Make a short video from a description",
    icon: Clapperboard,
    takes: "what should happen",
    create: "video",
  },
  {
    name: "context",
    detail: "See what the model is reading, and change how much it may read",
    icon: Gauge,
    run: () => requestOpen("context"),
  },
  {
    name: "compact",
    detail: "Summarize earlier messages to make room. Add what to keep if you like",
    icon: Shrink,
    takes: "what to keep",
    leaveToCli: true,
    when: (c) => !!c.chat,
    unless: "This chat has no messages yet.",
    run: (c, rest) => c.chat && compactNow(c.chat.id, rest || undefined),
  },
  {
    name: "rewind",
    detail: "Take back your last request, with the file changes it led to",
    icon: Undo2,
    when: (c) => !!c.chat,
    unless: "This chat has no messages yet.",
    run: (c) => {
      const chatId = c.chat?.id ?? "";
      const last = useChats.getState().messages[chatId]?.findLast((m) => m.role === "user");
      if (last) requestRewind({ chatId, messageId: last.id });
    },
  },
  {
    name: "model",
    detail: "Switch to another model",
    icon: Layers,
    run: () => requestOpen("model"),
  },
  {
    name: "new",
    detail: "Start an empty chat in the same project",
    icon: Plus,
    run: (c) => {
      useChats.getState().newChat(c.projectIds[0]);
      useUi.getState().setView("chat");
    },
  },
  {
    name: "later",
    detail: "Let this start by itself, at a time you choose or again and again",
    icon: CalendarClock,
    takes: "what should be done",
    run: (_, rest) => planTask(rest ? { text: rest } : {}),
  },
  {
    name: "review",
    detail: "Check your uncommitted changes for mistakes",
    icon: ScanSearch,
    takes: "what to look at",
    leaveToCli: true,
    when: (c) => c.projectIds.length > 0,
    unless: "Choose a project folder first.",
    prompt: (rest) => (rest ? `${REVIEW}\n\nPay special attention to: ${rest}` : REVIEW),
  },
  {
    name: "init",
    detail: "Write an AGENTS.md that explains this project to agents",
    icon: FileText,
    leaveToCli: true,
    when: (c) => c.projectIds.length > 0,
    unless: "Choose a project folder first.",
    prompt: () => INIT,
  },
  {
    name: "usage",
    detail: "See how much of your plans is left",
    icon: TrendingUp,
    run: () => useUi.getState().openSettings("providers"),
  },
  {
    name: "stats",
    detail: "See your tokens and cost by day and by model",
    icon: ChartNoAxesColumn,
    run: () => useUi.getState().setView("stats"),
  },
  {
    name: "memories",
    detail: "See and edit what is remembered across chats",
    icon: Brain,
    run: () => useUi.getState().openMemories("all"),
  },
  {
    name: "models",
    detail: "Find and install models that run on this computer",
    icon: HardDriveDownload,
    run: () => useUi.getState().setView("models"),
  },
  {
    name: "export",
    detail: "Save this chat as a Markdown file",
    icon: Download,
    when: (c) => !!c.chat,
    unless: "This chat has no messages yet.",
    run: (c) => c.chat && void exportChat(c.chat.id, c.chat.title),
  },
  {
    name: "settings",
    detail: "Open the settings",
    icon: Settings,
    run: () => useUi.getState().openSettings(),
  },
];

export function commandsFor(c: CommandContext): AppCommand[] {
  return COMMANDS.filter((x) => !(x.leaveToCli && c.mode === "native") && (!x.when || x.when(c)));
}

export function notNow(text: string, c: CommandContext): string | undefined {
  const name = /^\/([a-z]+)\s*$/.exec(text)?.[1];
  const command = COMMANDS.find((x) => x.name === name);
  if (!command?.when || (command.leaveToCli && c.mode === "native")) return undefined;
  return command.when(c) ? undefined : command.unless;
}

export function typedCommand(text: string, list: AppCommand[]) {
  const m = /^\/([a-z]+)(?:\s+([\s\S]*))?$/.exec(text.trim());
  const command = m && list.find((c) => c.name === m[1]);
  return command ? { command, rest: m[2]?.trim() ?? "" } : null;
}
