import type { Message, TodoItem } from "./types";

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

export function lastPlan(messages: Message[] | undefined): Record<string, unknown> | undefined {
  for (let i = (messages?.length ?? 0) - 1; i >= 0; i--) {
    const found = messages?.[i].parts.findLast(
      (p) => p.type === "tool" && p.call.name === "submit_plan" && p.call.status === "done",
    );
    if (found?.type === "tool") return found.call.input;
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
