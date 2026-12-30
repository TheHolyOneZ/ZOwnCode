import {
  Bot,
  Brain,
  ChevronRight,
  Compass,
  FilePen,
  FilePlus2,
  FileText,
  FolderTree,
  GitBranch,
  Globe,
  ImageIcon,
  ListChecks,
  Loader2,
  type LucideIcon,
  MessageCircleQuestion,
  MessageSquareText,
  MessagesSquare,
  Plug,
  Regex,
  ScanSearch,
  Search,
  ShieldAlert,
  Sparkles,
  SquareTerminal,
  Users,
  Wrench,
} from "lucide-react";
import { memo, useContext, useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Kbd } from "@/components/ui/kbd";
import { Tip } from "@/components/ui/tooltip";
import { MediaCard } from "@/features/media/MediaCard";
import { cn } from "@/lib/cn";
import { editsOf } from "@/lib/edits";
import { basename, dirname, formatDuration } from "@/lib/format";
import { errorMessage, ipc } from "@/lib/ipc";
import type { FileDiff, TodoItem, ToolCall } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { useMedia } from "@/stores/media";
import { useTerminals } from "@/stores/terminals";
import { useUi } from "@/stores/ui";
import { CheckCount, CheckList, CheckOffer } from "./CodeCheck";
import { DiffView } from "./DiffView";
import { Edits } from "./Edits";
import { HelpersCard } from "./HelpersCard";
import { MemoryChip } from "./MemoryChip";
import { NativePlan } from "./NativePlan";
import { MessageCtx, PlanCard } from "./PlanCard";
import { QuestionCard } from "./QuestionCard";
import { ROW } from "./row";
import { hostOf, SearchResults } from "./SearchResults";
import { TodoCard } from "./TodoCard";
import { useWhole } from "./useWhole";

interface ToolLook {
  icon: LucideIcon;
  verb: string;
  activeVerb: string;
  explore?: boolean;
}

const LOOK: Record<string, ToolLook> = {
  list_dir: { icon: FolderTree, verb: "Listed", activeVerb: "Listing", explore: true },
  read_file: { icon: FileText, verb: "Read", activeVerb: "Reading", explore: true },
  grep: { icon: Regex, verb: "Searched", activeVerb: "Searching", explore: true },
  glob: { icon: ScanSearch, verb: "Found files", activeVerb: "Finding files", explore: true },
  memory_search: { icon: Brain, verb: "Recalled", activeVerb: "Recalling", explore: true },
  web_fetch: { icon: Globe, verb: "Fetched", activeVerb: "Fetching", explore: true },
  web_search: {
    icon: Search,
    verb: "Searched the web",
    activeVerb: "Searching the web",
    explore: true,
  },
  git: { icon: GitBranch, verb: "Checked git", activeVerb: "Checking git", explore: true },
  project_chats: {
    icon: MessagesSquare,
    verb: "Looked through",
    activeVerb: "Looking through",
    explore: true,
  },
  read_chat: {
    icon: MessageSquareText,
    verb: "Read chat",
    activeVerb: "Reading chat",
    explore: true,
  },
  tool_search: { icon: Wrench, verb: "Looked up", activeVerb: "Looking up", explore: true },
  write_file: { icon: FilePlus2, verb: "Wrote", activeVerb: "Writing" },
  edit_file: { icon: FilePen, verb: "Edited", activeVerb: "Editing" },
  apply_patch: { icon: FilePen, verb: "Edited", activeVerb: "Editing" },
  create_image: { icon: ImageIcon, verb: "Made", activeVerb: "Making" },
  run_command: { icon: SquareTerminal, verb: "Ran", activeVerb: "Running" },
  terminal: { icon: SquareTerminal, verb: "Checked", activeVerb: "Watching" },
  todo_write: { icon: ListChecks, verb: "Updated plan", activeVerb: "Planning" },
  submit_plan: { icon: Compass, verb: "Proposed a plan", activeVerb: "Writing the plan" },
  skill: { icon: Sparkles, verb: "Used skill", activeVerb: "Loading skill" },
  memory_save: { icon: Brain, verb: "Remembered", activeVerb: "Remembering" },
  memory_update: { icon: Brain, verb: "Updated memory", activeVerb: "Updating memory" },
  memory_delete: { icon: Brain, verb: "Forgot", activeVerb: "Forgetting" },
  ask_user: { icon: MessageCircleQuestion, verb: "Asked", activeVerb: "Asking" },
  AskUserQuestion: { icon: MessageCircleQuestion, verb: "Asked", activeVerb: "Asking" },
  native_plan: { icon: Compass, verb: "Proposed a plan", activeVerb: "Writing the plan" },
  ExitPlanMode: { icon: Compass, verb: "Proposed a plan", activeVerb: "Writing the plan" },
  enter_plan: { icon: Compass, verb: "Started planning", activeVerb: "Starting to plan" },
  EnterPlanMode: { icon: Compass, verb: "Started planning", activeVerb: "Starting to plan" },
  agent: { icon: Bot, verb: "Ran a subagent", activeVerb: "Running a subagent" },
  research: { icon: Users, verb: "Sent helpers", activeVerb: "Sending helpers" },
  agent_tool: { icon: Wrench, verb: "", activeVerb: "" },
};

const ASK_VERB: Record<string, string> = {
  run_command: "Run",
  create_image: "Make",
  apply_patch: "Edit",
  terminal: "Type",
  edit_file: "Edit",
  write_file: "Write",
  web_search: "Search the web",
  web_fetch: "Fetch",
};

const TRIED_VERB: Record<string, string> = {
  ...ASK_VERB,
  list_dir: "List",
  grep: "Search",
  glob: "Find files",
  memory_search: "Recall",
  agent: "Run a subagent",
  research: "Send helpers",
  todo_write: "Update plan",
  submit_plan: "Propose a plan",
  native_plan: "Propose a plan",
  skill: "Use skill",
  memory_save: "Remember",
  memory_update: "Update memory",
  memory_delete: "Forget",
  ask_user: "Ask",
  git: "Check git",
  project_chats: "Look through",
  read_chat: "Read chat",
  tool_search: "Look up",
};

const ASKS: Record<string, string> = {
  ask_user: "Waits for your answer",
  native_plan: "Has a plan for you",
};

const TERMINAL_VERB: Record<string, string> = {
  write: "Typed",
  stop: "Stopped",
  list: "Listed",
  ended: "Ended",
};

function mcpParts(name: string): [string, string] | null {
  if (!name.startsWith("mcp__")) return null;
  const rest = name.slice(5);
  const i = rest.indexOf("__");
  return i < 0 ? [rest, ""] : [rest.slice(0, i), rest.slice(i + 2)];
}

const look = (name: string): ToolLook =>
  LOOK[mcpParts(name)?.[1] === "use_skill" ? "skill" : name] ??
  (mcpParts(name)
    ? { icon: Plug, verb: "Used", activeVerb: "Using" }
    : { icon: Wrench, verb: name, activeVerb: name });

export function describeCall(call: ToolCall): { verb: string; on: string } {
  if (call.status === "pending_approval" && ASKS[call.name])
    return { verb: ASKS[call.name], on: "" };
  const verb =
    call.status === "pending_approval"
      ? `Wants to ${(ASK_VERB[call.name] ?? "use").toLowerCase()}`
      : look(call.name).activeVerb;
  const on = subject(call);
  return verb ? { verb, on } : { verb: on || "Using a tool", on: "" };
}

const wasStopped = (c: ToolCall) =>
  c.status === "error" && /^(Stopped|The run was stopped)/.test(c.error ?? "");

export const isExploreTool = (c: ToolCall) =>
  !!look(c.name).explore && (c.status === "done" || (c.status === "error" && !wasStopped(c)));

const took = (ms: number | undefined) => (ms && ms >= 100 ? formatDuration(ms) : "");

export function Delta({
  added,
  removed,
  className,
}: {
  added: number;
  removed: number;
  className?: string;
}) {
  return (
    <span className={cn("shrink-0 text-2xs tabular-nums", className)}>
      {(added > 0 || removed === 0) && <span className="text-mint">+{added}</span>}
      {removed > 0 && <span className={cn("text-rose", added > 0 && "ml-1")}>−{removed}</span>}
    </span>
  );
}

function partialField(json: string | undefined, key: string): string | undefined {
  if (!json) return undefined;
  const m = new RegExp(`"${key}"\\s*:\\s*"((?:[^"\\\\]|\\\\.)*)`).exec(json);
  return m?.[1].replace(/\\n/g, "\n").replace(/\\"/g, '"').replace(/\\\\/g, "\\");
}

function subject(call: ToolCall, partial?: string): string {
  const m = call.meta;
  if (m?.kind === "diff" || m?.kind === "read" || m?.kind === "listing" || m?.kind === "picture")
    return m.path;
  if (m?.kind === "command") return m.command;
  if (m?.kind === "patch")
    return m.files.length === 1 ? m.files[0].path : `${m.files.length} files`;
  if (m?.kind === "fetch") return m.url.replace(/^https?:\/\//, "");
  if (m?.kind === "search") return m.query;
  if (m?.kind === "helpers") return "";
  if (m?.kind === "mcp") return m.tool === "use_skill" ? String(call.input?.name ?? "") : m.tool;
  const mp = mcpParts(call.name);
  if (mp) return mp[1] || mp[0];
  const i = call.input;
  if (call.name === "terminal")
    return i.action === "list" ? "background commands" : String(i.text ?? i.id ?? "");
  if (call.name === "agent_tool") return typeof i.title === "string" ? i.title : "Used a tool";
  if (call.name === "git") return [i.action, i.ref, i.path].filter(Boolean).join(" ");
  if (call.name === "read_chat") {
    const titled = call.output?.match(/^Chat "(.+?)" \(/);
    return titled ? titled[1] : typeof i.chat === "string" ? i.chat : "";
  }
  if (call.name === "project_chats")
    return typeof i.query === "string" && i.query
      ? `project chats for “${i.query}”`
      : "project chats";
  if (call.name === "tool_search")
    return Array.isArray(i.load) && i.load.length
      ? i.load.join(", ")
      : typeof i.query === "string" && i.query
        ? `tools for “${i.query}”`
        : "the tool index";
  const v = i.path ?? i.pattern ?? i.command ?? i.query ?? i.name ?? i.url;
  if (typeof v === "string") return v;
  return (
    partialField(partial, "path") ??
    partialField(partial, "command") ??
    (call.name === "list_dir" ? "." : "")
  );
}

function detail(call: ToolCall, partial?: string): React.ReactNode {
  const m = call.meta;
  if (
    call.status === "streaming" &&
    partial &&
    (call.name === "write_file" || call.name === "edit_file")
  ) {
    const content =
      partialField(partial, call.name === "write_file" ? "content" : "new_string") ?? "";
    const lines = content ? content.split("\n").length : 0;
    return lines > 0 ? `${lines} lines` : null;
  }
  if (!m) {
    const from = mcpParts(call.name);
    return from?.[1] ? `from ${from[0]}` : null;
  }
  switch (m.kind) {
    case "diff":
      return <Delta added={m.added} removed={m.removed} />;
    case "patch": {
      const added = m.files.reduce((n, f) => n + f.added, 0);
      const removed = m.files.reduce((n, f) => n + f.removed, 0);
      return <Delta added={added} removed={removed} />;
    }
    case "matches":
      if (call.name === "memory_search")
        return `${m.count} ${m.count === 1 ? "memory" : "memories"}`;
      return call.name === "glob"
        ? `${m.count} ${m.count === 1 ? "file" : "files"}`
        : `${m.count} ${m.count === 1 ? "match" : "matches"} in ${m.files} ${m.files === 1 ? "file" : "files"}`;
    case "fetch":
      return m.status && m.status >= 400 ? (
        <span className="text-rose">HTTP {m.status}</span>
      ) : (
        (m.title ?? null)
      );
    case "search":
      return call.status === "done"
        ? `${m.results.length} ${m.results.length === 1 ? "result" : "results"}${m.site ? ` from ${m.site}` : ""}`
        : null;
    case "mcp":
      return m.tool === "use_skill" ? null : `from ${m.server}`;
    case "picture":
      return `with ${m.model}`;
    case "read":
      return `${m.lines} ${m.lines === 1 ? "line" : "lines"}`;
    case "listing":
      return `${m.entries} ${m.entries === 1 ? "entry" : "entries"}`;
    case "command":
      return (
        <>
          {m.exitCode == null ? (
            m.terminal && call.status === "done" && call.input.action !== "write" ? (
              "in the background"
            ) : null
          ) : m.exitCode === 0 ? (
            call.input.action === "ended" ? (
              "without errors"
            ) : (
              took(call.durationMs)
            )
          ) : (
            <span className="text-rose">exit {m.exitCode}</span>
          )}
          {!!m.changed && (
            <span>
              {(m.exitCode || (m.exitCode === 0 && took(call.durationMs))) && ", "}
              {m.changed} {m.changed === 1 ? "file" : "files"} changed
            </span>
          )}
        </>
      );
  }
}

function shortPath(path: string) {
  const m = /[\\/]com\.zowncode\.app[\\/]skills[\\/](.+)$/.exec(path);
  return m ? `skills/${m[1].replace(/\\/g, "/")}` : path;
}

function PathLabel({ path }: { path: string }) {
  const shown = shortPath(path);
  const dir = dirname(shown);
  return (
    <span className="min-w-0 truncate font-mono text-[12px]" title={path}>
      {dir && <span className="text-fg-4">{dir}/</span>}
      <span className="text-fg-2">{basename(shown)}</span>
    </span>
  );
}

function Subject({ call, partial }: { call: ToolCall; partial?: string }) {
  const s = subject(call, partial);
  if (call.name === "memory_search") {
    return <span className="min-w-0 truncate text-fg-2">“{s}”</span>;
  }
  if (call.name.startsWith("mcp__")) {
    return <span className="min-w-0 truncate font-mono text-[12px] text-fg-2">{s}</span>;
  }
  if (call.name === "web_fetch") {
    return (
      <span className="min-w-0 truncate font-mono text-[12px] text-fg-2">
        {s.replace(/^https?:\/\//, "")}
      </span>
    );
  }
  if (call.name === "list_dir" && (s === "." || s === "")) {
    return <span className="min-w-0 truncate text-fg-2">the project folder</span>;
  }
  if (call.name === "read_chat") {
    return <span className="min-w-0 truncate text-fg-2">“{s}”</span>;
  }
  if (["project_chats", "tool_search", "web_search", "agent_tool"].includes(call.name)) {
    return <span className="min-w-0 truncate text-fg-2">{s}</span>;
  }
  if (
    call.name === "grep" ||
    call.name === "glob" ||
    call.name === "run_command" ||
    call.name === "terminal" ||
    call.name === "git"
  ) {
    return <code className="min-w-0 truncate font-mono text-[12px] text-fg-2">{s}</code>;
  }
  return <PathLabel path={s} />;
}

export function ToolRow({
  call: shown,
  children,
  defaultOpen,
}: {
  call: ToolCall;
  children?: React.ReactNode | ((whole: ToolCall) => React.ReactNode);
  defaultOpen?: boolean;
}) {
  const l = look(shown.name);
  const Icon = l.icon;
  const partial = useChats((s) => s.partials[shown.id]);
  const active =
    shown.status === "running" ||
    shown.status === "streaming" ||
    shown.status === "pending_approval";
  const [open, setOpen] = useState(defaultOpen ?? false);
  const failed = shown.status === "error" || shown.status === "denied";
  const call = useWhole(shown, open && (failed || typeof children === "function"));
  const expandable = !!children || failed;

  return (
    <div>
      <button
        type="button"
        disabled={!expandable}
        aria-expanded={expandable ? open : undefined}
        onClick={() => setOpen((o) => !o)}
        className={ROW}
      >
        <span className="grid size-5 shrink-0 place-items-center text-fg-4">
          {active && call.status !== "pending_approval" ? (
            <Loader2 className="size-3.5 animate-spin text-iris" />
          ) : (
            <Icon
              className={cn("size-3.5", call.status === "pending_approval" && "text-amber")}
              strokeWidth={1.8}
            />
          )}
        </span>
        <span className={cn("shrink-0 empty:hidden", active ? "text-fg-2" : "text-fg-3")}>
          {call.name === "terminal" && !failed && call.status !== "pending_approval" && !active
            ? (TERMINAL_VERB[String(call.input.action)] ?? l.verb)
            : call.status === "pending_approval" || failed
              ? ((failed ? TRIED_VERB : ASK_VERB)[call.name] ??
                (mcpParts(call.name) ? "Use" : l.verb))
              : active
                ? l.activeVerb
                : call.meta?.kind === "diff" && call.meta.created
                  ? "Created"
                  : l.verb}
        </span>
        <Subject call={call} partial={partial} />
        <span className="shrink-0 text-2xs text-fg-4 empty:hidden">{detail(call, partial)}</span>
        <CheckCount check={call.checks} />
        {call.status === "error" &&
          (wasStopped(call) ? (
            <span className="shrink-0 text-2xs text-fg-4">stopped</span>
          ) : (
            <span className="shrink-0 text-2xs text-rose">failed</span>
          ))}
        {call.status === "denied" && <span className="shrink-0 text-2xs text-amber">denied</span>}
        {expandable && (
          <ChevronRight
            className={cn(
              "size-3.5 shrink-0 text-fg-4 opacity-0 transition-transform duration-150 group-hover/row:opacity-100 group-focus-visible/row:opacity-100",
              open && "rotate-90 opacity-100",
            )}
          />
        )}
      </button>
      <Collapse open={open && expandable}>
        <div className="flex flex-col gap-2 pt-1 pb-2">
          {failed && call.error && (
            <p className="selectable text-2xs leading-relaxed whitespace-pre-wrap text-fg-3">
              {call.error}
            </p>
          )}
          {typeof children === "function" ? open && children(call) : children}
          {call.checks && <CheckList check={call.checks} />}
        </div>
      </Collapse>
      {call.checks?.offer && <CheckOffer check={call.checks} />}
    </div>
  );
}

function Collapse({ open, children }: { open: boolean; children: React.ReactNode }) {
  return open ? children : null;
}

const sameCalls = (a: { calls: ToolCall[] }, b: { calls: ToolCall[] }) =>
  a.calls.length === b.calls.length && a.calls.every((c, i) => c === b.calls[i]);

export const ExploreGroup = memo(function ExploreGroup({ calls }: { calls: ToolCall[] }) {
  const [open, setOpen] = useState(false);
  const files = new Set(
    calls.filter((c) => c.name === "read_file" || c.name === "list_dir").map((c) => subject(c)),
  ).size;
  const searches = calls.filter((c) => c.name === "grep" || c.name === "glob").length;
  const recalls = calls.filter((c) => c.name === "memory_search").length;
  const chats = calls.filter((c) => c.name === "read_chat" || c.name === "project_chats").length;
  const web = calls.filter((c) => c.name === "web_search" || c.name === "web_fetch").length;
  const gits = calls.filter((c) => c.name === "git").length;
  const counted = [
    "git",
    "read_file",
    "list_dir",
    "grep",
    "glob",
    "memory_search",
    "read_chat",
    "project_chats",
    "web_search",
    "web_fetch",
  ];
  const failed = calls.filter((c) => c.status === "error").length;
  const other = calls.length - calls.filter((c) => counted.includes(c.name)).length;
  const bits = [
    files > 0 && `${files} ${files === 1 ? "file" : "files"}`,
    searches > 0 && `${searches} ${searches === 1 ? "search" : "searches"}`,
    recalls > 0 && `${recalls} memory ${recalls === 1 ? "lookup" : "lookups"}`,
    chats > 0 && `${chats} ${chats === 1 ? "chat" : "chats"}`,
    web > 0 && `${web} web ${web === 1 ? "lookup" : "lookups"}`,
    gits > 0 && `${gits} git ${gits === 1 ? "check" : "checks"}`,
    other > 0 && `${other} more`,
  ].filter(Boolean);
  const total = calls.reduce((n, c) => n + (c.durationMs ?? 0), 0);

  return (
    <div>
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        className={cn(ROW, "text-fg-3")}
      >
        <span className="grid size-5 shrink-0 place-items-center text-fg-4">
          <ScanSearch className="size-3.5" strokeWidth={1.8} />
        </span>
        <span className="min-w-0 truncate">Explored {bits.join(", ")}</span>
        <span className="shrink-0 text-2xs text-fg-4 empty:hidden">{took(total)}</span>
        {failed > 0 && <span className="shrink-0 text-2xs text-rose">{failed} failed</span>}
        <ChevronRight
          className={cn(
            "size-3.5 shrink-0 text-fg-4 opacity-0 transition-transform duration-150 group-hover/row:opacity-100 group-focus-visible/row:opacity-100",
            open && "rotate-90 opacity-100",
          )}
        />
      </button>
      <Collapse open={open}>
        <div className="pb-1 pl-7">
          {calls.map((c) => (
            <ToolCallView key={c.id} call={c} />
          ))}
        </div>
      </Collapse>
    </div>
  );
}, sameCalls);

export function TerminalBlock({
  command,
  output,
  running,
  terminal,
}: {
  command: string;
  output?: string;
  running?: boolean;
  terminal?: string;
}) {
  const open = useTerminals((s) => !!terminal && s.list.some((t) => t.id === terminal));
  const pre = useRef<HTMLPreElement>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: scroll when output grows
  useEffect(() => {
    if (running && pre.current) pre.current.scrollTop = pre.current.scrollHeight;
  }, [output, running]);
  return (
    <div className="well selectable overflow-hidden rounded-card">
      <div
        className={cn(
          "flex items-start gap-2 px-3 py-1.5 font-mono text-[12px] leading-[1.6]",
          output && "border-b border-line",
        )}
      >
        <span className="text-fg-4">$</span>
        <span className="max-h-[116px] min-w-0 flex-1 overflow-y-auto break-words whitespace-pre-wrap text-fg">
          {command}
        </span>
        {open && terminal && (
          <button
            type="button"
            onClick={() => useTerminals.getState().reveal(terminal)}
            className="-my-1 flex h-6 shrink-0 items-center gap-1 rounded-[4px] px-1.5 font-sans text-2xs text-fg-3 transition-colors hover:bg-glass-2 hover:text-fg"
          >
            <SquareTerminal className="size-3.5" /> Open terminal
          </button>
        )}
      </div>
      {output && (
        <pre
          ref={pre}
          className="max-h-[280px] overflow-auto px-3 py-2 font-mono text-[12px] leading-[1.6] whitespace-pre-wrap text-fg-2"
        >
          {output}
        </pre>
      )}
    </div>
  );
}

export function PatchView({ files }: { files: FileDiff[] }) {
  return (
    <div className="flex flex-col gap-2">
      {files.map((f) => (
        <DiffView
          key={f.path}
          lines={f.lines}
          title={f.path}
          note={f.change === "modified" ? undefined : f.change === "created" ? "new" : "deleted"}
        />
      ))}
    </div>
  );
}

export function ApprovalCard({ call }: { call: ToolCall }) {
  const isCommand = call.name === "run_command";
  const typing = call.name === "terminal";
  const patch = call.meta?.kind === "patch" ? call.meta : undefined;
  const cmd = call.meta?.kind === "command" ? call.meta : undefined;
  const fetchMeta = call.meta?.kind === "fetch" ? call.meta : undefined;
  const host = fetchMeta ? hostOf(fetchMeta.url) : undefined;
  const search = call.meta?.kind === "search" ? call.meta : undefined;
  const mcpMeta = call.meta?.kind === "mcp" ? call.meta : undefined;
  const step = call.meta?.kind === "step" ? call.meta : undefined;
  const picture = call.meta?.kind === "picture" ? call.meta : undefined;
  const prefix = typing
    ? undefined
    : cmd
      ? commandPrefix(cmd.command)
      : mcpMeta
        ? `${mcpMeta.server}/${mcpMeta.tool}`
        : search
          ? "web search"
          : (picture?.model ?? host);
  const [busy, setBusy] = useState(false);

  const decide = async (decision: Parameters<typeof ipc.resolveApproval>[1]) => {
    if (busy) return;
    setBusy(true);
    try {
      await ipc.resolveApproval(call.id, decision);
    } catch (e) {
      toast.error(errorMessage(e));
      setBusy(false);
    }
  };

  // biome-ignore lint/correctness/useExhaustiveDependencies: decide is stable enough for a key handler
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement | null;
      const typing = t?.tagName === "TEXTAREA" || t?.tagName === "INPUT";
      if (typing && (t as HTMLTextAreaElement).value?.trim()) return;
      if (e.key === "Enter" && !e.shiftKey && !e.ctrlKey && !e.metaKey) {
        e.preventDefault();
        e.stopPropagation();
        void decide({ kind: "approve" });
      } else if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        void decide({ kind: "deny" });
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [call.id]);

  return (
    <section
      aria-label="Needs your approval"
      className="relative -mx-3.5 my-1.5 overflow-hidden rounded-card bg-surface-2 shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--amber)_55%,transparent)]"
    >
      <div className="flex items-center gap-2 px-3.5 pt-3 text-ui">
        <ShieldAlert className="size-4 text-amber" strokeWidth={1.8} />
        <span className="shrink-0 font-medium whitespace-nowrap text-fg">
          {typing
            ? "Type this into the terminal?"
            : isCommand
              ? call.input.background === true
                ? "Run this in the background?"
                : "Run this command?"
              : fetchMeta
                ? "Fetch this page?"
                : search
                  ? "Search the web?"
                  : mcpMeta
                    ? `Use ${mcpMeta.tool} from ${mcpMeta.server}?`
                    : picture
                      ? `Make an image with ${picture.model}?`
                      : step
                        ? "Allow this step?"
                        : call.meta?.kind === "diff" && call.meta.created
                          ? "Create this file?"
                          : patch && patch.files.length > 1
                            ? `Change these ${patch.files.length} files?`
                            : "Apply this change?"}
        </span>
        {cmd?.cwd && (
          <Tip label={cmd.cwd}>
            <span className="ml-auto min-w-0 truncate font-mono text-2xs text-fg-4">
              in {basename(cmd.cwd) || cmd.cwd}
            </span>
          </Tip>
        )}
      </div>
      <div className="px-3.5 pt-2.5">
        {cmd ? (
          <TerminalBlock command={cmd.command} />
        ) : mcpMeta ? (
          <pre className="max-h-48 overflow-auto well rounded-card px-3 py-2.5 font-mono text-[12px] leading-[1.6] whitespace-pre-wrap text-fg-2">
            {JSON.stringify(call.input, null, 2)}
          </pre>
        ) : fetchMeta ? (
          <div className="well rounded-card px-3 py-2.5">
            <p className="font-mono text-[12px] break-all text-fg">{fetchMeta.url}</p>
            <p className="mt-1.5 text-2xs text-fg-4">
              Approving sends one request to {host}. The address itself can carry data, so allow
              domains you trust.
            </p>
          </div>
        ) : search ? (
          <div className="well rounded-card px-3 py-2.5">
            <p className="text-ui break-words text-fg">{search.query}</p>
            <p className="mt-1.5 text-2xs text-fg-4">
              {search.engine ? `Sent to ${search.engine}` : "Sent to a search engine"}
              {search.site && `, only results from ${search.site}`}.
            </p>
          </div>
        ) : picture ? (
          <div className="well rounded-card px-3 py-2.5">
            <p className="selectable max-h-40 overflow-y-auto text-ui break-words text-fg">
              {String(call.input.prompt ?? "")}
            </p>
            <p className="mt-1.5 text-2xs text-fg-4">
              Saved as {picture.path}.
              {picture.cloud &&
                " The description is sent to the provider, which may charge for it."}
            </p>
          </div>
        ) : call.meta?.kind === "diff" ? (
          <DiffView lines={call.meta.lines} title={call.meta.path} />
        ) : patch ? (
          <div className="max-h-[46vh] overflow-y-auto rounded-card">
            <PatchView files={patch.files} />
          </div>
        ) : step ? (
          <div className="well rounded-card px-3 py-2.5">
            <p className="text-ui text-fg">{step.title}</p>
            {step.details && (
              <pre className="mt-1.5 max-h-48 overflow-auto font-mono text-[12px] leading-[1.6] break-all whitespace-pre-wrap text-fg-2">
                {step.details}
              </pre>
            )}
          </div>
        ) : null}
      </div>
      <div className="flex items-center gap-1.5 px-3.5 pt-3 pb-3">
        <Button
          variant="primary"
          size="sm"
          disabled={busy}
          onClick={() => decide({ kind: "approve" })}
        >
          {typing
            ? "Type"
            : isCommand
              ? "Run"
              : fetchMeta
                ? "Fetch"
                : search
                  ? "Search"
                  : picture
                    ? "Make it"
                    : mcpMeta || step
                      ? "Allow"
                      : "Apply"}{" "}
          <Kbd className="bg-on-accent/15 text-on-accent">↵</Kbd>
        </Button>
        {step?.always && (
          <Button
            variant="secondary"
            size="sm"
            disabled={busy}
            onClick={() => decide({ kind: "always_allow" })}
          >
            {step.always}
          </Button>
        )}
        {prefix && (
          <Button
            variant="secondary"
            size="sm"
            disabled={busy}
            onClick={() => decide({ kind: "always_allow" })}
          >
            Always allow{" "}
            {search || picture ? (
              prefix
            ) : (
              <code className="font-mono text-[11.5px] text-fg-2">{prefix}</code>
            )}
          </Button>
        )}
        <Button
          variant="ghost"
          size="sm"
          className="ml-auto"
          disabled={busy}
          onClick={() => decide({ kind: "deny" })}
        >
          Deny <Kbd>Esc</Kbd>
        </Button>
      </div>
    </section>
  );
}

function commandPrefix(command: string): string {
  if (/&&|\|\||;|\||&|`|\$\(|>|<|\n/.test(command)) return "";
  const [a, b] = command.trim().split(/\s+/);
  if (!a) return "";
  if (b && !b.startsWith("-") && !b.includes("/") && !b.includes(".")) return `${a} ${b}`;
  return a;
}

function PictureStep({ call }: { call: ToolCall }) {
  const chatId = useContext(MessageCtx)?.chatId ?? "";
  const now = useMedia((s) => s.making[chatId]);
  return (
    <div>
      <ToolRow call={call} />
      {now && (
        <div className="flex h-6 items-center gap-2.5 pl-7 text-2xs text-fg-3">
          <span className="h-1 w-28 overflow-hidden rounded-full bg-glass-2">
            <span
              className="block h-full rounded-full bg-iris transition-[width] duration-300"
              style={{ width: `${(now.share ?? 0) * 100}%` }}
            />
          </span>
          {now.text}
        </div>
      )}
    </div>
  );
}

function EditCall({ call }: { call: ToolCall }) {
  const show = useUi((s) => s.showEdits);
  const edits = useMemo(() => editsOf(call), [call]);
  return (
    <ToolRow key={String(show)} call={call} defaultOpen={show}>
      {edits.length > 0 && <Edits call={call} edits={edits} named={edits.length > 1} />}
    </ToolRow>
  );
}

function CommandCall({ call, children }: { call: ToolCall; children: React.ReactNode }) {
  const show = useUi((s) => s.showEdits);
  const edits = useMemo(() => editsOf(call), [call]);
  const count = call.meta?.kind === "command" ? call.meta.changed : undefined;
  return (
    <div>
      {children}
      {show && edits.length > 0 && <Edits call={call} edits={edits} count={count} named />}
    </div>
  );
}

export const ToolCallView = memo(function ToolCallView({ call }: { call: ToolCall }) {
  if (call.meta?.kind === "question" || call.meta?.kind === "questions") {
    return <QuestionCard call={call} />;
  }
  if (call.name === "native_plan" && call.meta?.kind === "plan") {
    return <NativePlan call={call} />;
  }
  if (call.status === "pending_approval") {
    return (
      <div>
        <ToolRow call={call} />
        <ApprovalCard call={call} />
      </div>
    );
  }
  if (call.name === "submit_plan" && call.status === "done") {
    return <PlanCard call={call} />;
  }
  if (call.name === "todo_write" && Array.isArray(call.input.todos)) {
    return <TodoCard items={call.input.todos as TodoItem[]} />;
  }
  const m = call.meta;
  if (m?.kind === "memory") {
    return (
      <MemoryChip
        id={m.id}
        content={m.content}
        scope={m.scope}
        projectId={m.projectId}
        action={m.action}
      />
    );
  }
  if (m?.kind === "diff" || m?.kind === "patch") return <EditCall call={call} />;
  if (m?.kind === "picture" && m.file) {
    return (
      <ToolRow call={call} defaultOpen>
        <MediaCard
          kind="image"
          file={m.file}
          shape={m.shape}
          prompt={String(call.input.prompt ?? m.path)}
        />
      </ToolRow>
    );
  }
  if (m?.kind === "picture" && call.status === "running") return <PictureStep call={call} />;
  if (m?.kind === "helpers") return <HelpersCard call={call} helpers={m.helpers} />;
  if (m?.kind === "search" && m.results.length > 0) {
    return (
      <ToolRow call={call}>
        <SearchResults results={m.results} />
      </ToolRow>
    );
  }
  if (call.name === "run_command" || (call.name === "terminal" && m?.kind === "command")) {
    const command = m?.kind === "command" ? m.command : String(call.input.command ?? "");
    return (
      <CommandCall call={call}>
        <ToolRow
          call={call}
          defaultOpen={
            call.status === "running" ||
            (call.name === "run_command" && m?.kind === "command" && !!m.terminal)
              ? true
              : undefined
          }
          key={`${call.id}-${call.status === "running"}`}
        >
          {(whole) => (
            <TerminalBlock
              command={whole.meta?.kind === "command" ? whole.meta.command : command}
              output={whole.output}
              running={call.status === "running"}
              terminal={m?.kind === "command" ? m.terminal : undefined}
            />
          )}
        </ToolRow>
      </CommandCall>
    );
  }
  if (call.output && !isExploreTool(call)) {
    return (
      <ToolRow call={call}>
        {(whole) => (
          <pre className="well selectable max-h-60 overflow-auto rounded-card p-3 font-mono text-[12px] leading-[1.6] whitespace-pre-wrap text-fg-2">
            {whole.output}
          </pre>
        )}
      </ToolRow>
    );
  }
  if (call.output) {
    return (
      <ToolRow call={call}>
        {(whole) => (
          <pre className="well selectable max-h-60 overflow-auto rounded-card p-3 font-mono text-[11.5px] leading-[1.6] whitespace-pre-wrap text-fg-3">
            {whole.output}
          </pre>
        )}
      </ToolRow>
    );
  }
  return <ToolRow call={call} />;
});
