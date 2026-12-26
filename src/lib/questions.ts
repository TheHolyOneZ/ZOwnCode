import type { AskedQuestion, Decision, Message, ToolCall } from "./types";

export interface Picked {
  labels: string[];
  text: string;
}

export const NOTHING_PICKED: Picked = { labels: [], text: "" };

export function questionsOf(call: ToolCall): AskedQuestion[] {
  const m = call.meta;
  if (m?.kind === "questions") return m.list;
  if (m?.kind !== "question") return [];
  const { question, options, multiple, answer } = m;
  return [{ question, options, multiple, answer }];
}

export function answerOf(q: AskedQuestion, { labels, text }: Picked): string {
  const own = text.trim();
  if (q.multiple) return [...labels, own].filter(Boolean).join(", ");
  return own || (labels[0] ?? "");
}

export function waitingFor(messages: Message[] | undefined): ToolCall | undefined {
  const part = messages
    ?.at(-1)
    ?.parts.findLast(
      (p) =>
        p.type === "tool" &&
        p.call.status === "pending_approval" &&
        (p.call.name === "native_plan" || questionsOf(p.call).length > 0),
    );
  return part?.type === "tool" ? part.call : undefined;
}

export function replyTo(call: ToolCall, text: string): Decision {
  if (call.meta?.kind === "question") return { kind: "answer", text };
  if (call.meta?.kind === "questions" && call.meta.list.length === 1)
    return { kind: "answers", list: [text] };
  return { kind: "deny", note: text };
}
