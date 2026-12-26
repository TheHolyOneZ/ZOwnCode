import type { AgentEvent } from "@/lib/types";

type Delta = Extract<
  AgentEvent,
  { type: "text_delta" | "thinking_delta" | "tool_output_delta" | "tool_input_delta" }
>;

const isDelta = (e: AgentEvent): e is Delta =>
  e.type === "text_delta" ||
  e.type === "thinking_delta" ||
  e.type === "tool_output_delta" ||
  e.type === "tool_input_delta";

function merge(a: Delta, b: Delta): Delta | null {
  if (a.type !== b.type || a.chatId !== b.chatId || a.messageId !== b.messageId) return null;
  if ("callId" in a && "callId" in b && a.callId !== b.callId) return null;
  if (a.type === "tool_input_delta" && b.type === "tool_input_delta")
    return { ...a, json: a.json + b.json };
  if ("text" in a && "text" in b) return { ...a, text: a.text + b.text };
  return null;
}

export function pushMerged(queue: AgentEvent[], e: AgentEvent) {
  const last = queue[queue.length - 1];
  const joined = last && isDelta(last) && isDelta(e) ? merge(last, e) : null;
  if (joined) queue[queue.length - 1] = joined;
  else queue.push(e);
}

export function createEventQueue(
  apply: (events: AgentEvent[]) => void,
  schedule: (run: () => void) => () => void = calmFrame(),
) {
  let queue: AgentEvent[] = [];
  let cancel: (() => void) | null = null;
  const flush = () => {
    cancel?.();
    cancel = null;
    if (queue.length === 0) return;
    const batch = queue;
    queue = [];
    apply(batch);
  };
  return {
    push(e: AgentEvent) {
      pushMerged(queue, e);
      cancel ??= schedule(flush);
    },
    flush,
  };
}

const GAP_MS = 32;
const MAX_WAIT_MS = 120;

function calmFrame() {
  let last = Number.NEGATIVE_INFINITY;
  return (run: () => void): (() => void) => {
    let frame = 0;
    let late: ReturnType<typeof setTimeout> | undefined;
    const go = () => {
      last = performance.now();
      run();
    };
    const soon = setTimeout(
      () => {
        frame = requestAnimationFrame(go);
        late = setTimeout(go, MAX_WAIT_MS);
      },
      Math.max(0, GAP_MS - (performance.now() - last)),
    );
    return () => {
      clearTimeout(soon);
      clearTimeout(late);
      cancelAnimationFrame(frame);
    };
  };
}
