import type { Message, TodoItem, ToolCall } from "./types";

export function lastTodos(messages: Message[] | undefined): TodoItem[] | undefined {
  for (let i = (messages?.length ?? 0) - 1; i >= 0; i--) {
    const parts = messages?.[i].parts ?? [];
    for (let j = parts.length - 1; j >= 0; j--) {
      const p = parts[j];
      if (p.type === "todo") return p.items;
      if (p.type === "tool" && p.call.name === "todo_write" && Array.isArray(p.call.input.todos))
        return p.call.input.todos as TodoItem[];
    }
  }
  return undefined;
}

export interface SubmittedPlan {
  summary: string;
  steps: string[];
}

const isPlan = (c: ToolCall) =>
  (c.name === "submit_plan" && c.status === "done") ||
  (c.name === "native_plan" && !!c.input.plan && c.status !== "streaming");

export function lastPlan(messages: Message[] | undefined): ToolCall | undefined {
  for (let i = (messages?.length ?? 0) - 1; i >= 0; i--) {
    const found = messages?.[i].parts.findLast((p) => p.type === "tool" && isPlan(p.call));
    if (found?.type === "tool") return found.call;
  }
  return undefined;
}

export function readPlan(input: Record<string, unknown> | undefined): SubmittedPlan | undefined {
  if (!input || !Array.isArray(input.steps)) return undefined;
  return {
    summary: typeof input.summary === "string" ? input.summary : "",
    steps: input.steps.filter((s): s is string => typeof s === "string"),
  };
}
