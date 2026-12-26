import { describe, expect, it } from "vitest";
import type { AgentEvent } from "@/lib/types";
import { createEventQueue } from "./eventQueue";

const text = (t: string, messageId = "a"): AgentEvent => ({
  type: "text_delta",
  chatId: "c",
  messageId,
  text: t,
});
const output = (t: string, callId: string): AgentEvent => ({
  type: "tool_output_delta",
  chatId: "c",
  messageId: "a",
  callId,
  text: t,
});

function harness() {
  const batches: AgentEvent[][] = [];
  let pending: (() => void) | null = null;
  const queue = createEventQueue(
    (b) => batches.push(b),
    (run) => {
      pending = run;
      return () => {
        pending = null;
      };
    },
  );
  return { batches, queue, frame: () => pending?.(), waiting: () => pending !== null };
}

describe("createEventQueue", () => {
  it("joins neighbouring deltas into one update per frame", () => {
    const h = harness();
    for (const t of ["Hel", "lo ", "you"]) h.queue.push(text(t));
    expect(h.batches).toHaveLength(0);
    h.frame();
    expect(h.batches).toEqual([[text("Hello you")]]);
    expect(h.waiting()).toBe(false);
  });

  it("keeps different messages and tool calls apart", () => {
    const h = harness();
    h.queue.push(text("a"));
    h.queue.push(text("b", "other"));
    h.queue.push(output("x", "t1"));
    h.queue.push(output("y", "t2"));
    h.queue.push(output("z", "t2"));
    h.frame();
    expect(h.batches[0]).toEqual([
      text("a"),
      text("b", "other"),
      output("x", "t1"),
      output("yz", "t2"),
    ]);
  });

  it("applies status events in the same frame and after the text before them", () => {
    const h = harness();
    h.queue.push(text("done"));
    const finished: AgentEvent = { type: "run_finished", chatId: "c", status: "idle" };
    h.queue.push(finished);
    h.queue.push(text("next", "b"));
    expect(h.batches).toHaveLength(0);
    h.frame();
    expect(h.batches).toEqual([[text("done"), finished, text("next", "b")]]);
    expect(h.waiting()).toBe(false);
  });

  it("can be emptied at once", () => {
    const h = harness();
    h.queue.push(text("a"));
    h.queue.flush();
    expect(h.batches).toEqual([[text("a")]]);
    expect(h.waiting()).toBe(false);
  });
});
