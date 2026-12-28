import type { Message, Part, ToolCall } from "./types";

export interface Changed {
  files: number;
  added: number;
  removed: number;
}

export function changedIn(parts: Part[]): Changed {
  const files = new Set<string>();
  const sum: Changed = { files: 0, added: 0, removed: 0 };
  const count = (path: string, added: number, removed: number) => {
    files.add(path);
    sum.added += added;
    sum.removed += removed;
  };
  for (const p of parts) {
    if (p.type !== "tool" || p.call.status !== "done") continue;
    const m = p.call.meta;
    if (m?.kind === "diff" && !m.outside) count(m.path, m.added, m.removed);
    if (m?.kind === "patch" || m?.kind === "command")
      for (const f of m.files ?? []) if (!f.outside) count(f.path, f.added, f.removed);
  }
  return { ...sum, files: files.size };
}

export type Doing = { kind: "tool"; call: ToolCall } | { kind: "thinking" } | { kind: "writing" };

export interface Work {
  steps: number;
  changed: Changed;
  written: number;
  doing?: Doing;
}

const OPEN = new Set(["streaming", "running", "pending_approval"]);

export function workOf(messages: Message[] | undefined, running: boolean): Work {
  const from = (messages?.findLastIndex((m) => m.role === "user") ?? -1) + 1;
  const replies = messages?.slice(from) ?? [];
  const parts = replies.flatMap((m) => m.parts);
  return {
    steps: parts.filter((p) => p.type === "tool").length,
    changed: changedIn(parts),
    written: replies.reduce((n, m) => n + (m.usage?.outputTokens ?? 0), 0),
    doing: running ? doing(parts) : undefined,
  };
}

function doing(parts: Part[]): Doing | undefined {
  const open = parts.findLast((p) => p.type === "tool" && OPEN.has(p.call.status));
  if (open?.type === "tool") return { kind: "tool", call: open.call };
  const last = parts.at(-1);
  if (last?.type === "thinking" && last.streaming) return { kind: "thinking" };
  return last?.type === "text" ? { kind: "writing" } : undefined;
}
