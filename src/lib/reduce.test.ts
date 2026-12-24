import { describe, expect, it } from "vitest";
import type { Chat, Message } from "@/lib/types";
import { applyAgentEvent, type LiveState } from "./reduce";

const chat: Chat = {
  id: "c1",
  title: "New chat",
  projectIds: [],
  model: { providerId: "ollama", modelId: "qwen3.5:9b" },
  effort: "medium",
  approvalMode: "auto_edit",
  mode: "agent",
  pinned: false,
  media: false,
  updatedAt: 0,
  status: "idle",
};

const msg = (id: string, role: "user" | "assistant"): Message => ({
  id,
  chatId: "c1",
  role,
  parts: role === "user" ? [{ type: "text", text: "hi" }] : [],
  createdAt: 0,
});

const base = (): LiveState => ({ chats: [chat], messages: { c1: [] }, context: {}, errors: {} });

describe("applyAgentEvent", () => {
  it("streams thinking then text into the live message", () => {
    let s = applyAgentEvent(base(), {
      type: "run_started",
      chatId: "c1",
      userMessage: msg("u", "user"),
      assistantMessage: msg("a", "assistant"),
    });
    expect(s.chats[0].status).toBe("running");
    s = applyAgentEvent(s, { type: "thinking_delta", chatId: "c1", messageId: "a", text: "plan " });
    s = applyAgentEvent(s, { type: "thinking_delta", chatId: "c1", messageId: "a", text: "more" });
    s = applyAgentEvent(s, { type: "text_delta", chatId: "c1", messageId: "a", text: "Hel" });
    s = applyAgentEvent(s, { type: "text_delta", chatId: "c1", messageId: "a", text: "lo" });
    const parts = s.messages.c1[1].parts;
    expect(parts).toHaveLength(2);
    expect(parts[0]).toMatchObject({ type: "thinking", text: "plan more" });
    expect(parts[0]).not.toHaveProperty("streaming", true);
    expect(parts[1]).toEqual({ type: "text", text: "Hello" });
  });

  it("updates tool calls in place and records run errors", () => {
    let s = applyAgentEvent(base(), {
      type: "run_started",
      chatId: "c1",
      userMessage: msg("u", "user"),
      assistantMessage: msg("a", "assistant"),
    });
    const call = { id: "t1", name: "read_file", input: {}, status: "streaming" as const };
    s = applyAgentEvent(s, { type: "tool_started", chatId: "c1", messageId: "a", call });
    s = applyAgentEvent(s, {
      type: "tool_updated",
      chatId: "c1",
      messageId: "a",
      call: { ...call, status: "done", output: "ok" },
    });
    expect(s.messages.c1[1].parts).toHaveLength(1);
    expect(s.messages.c1[1].parts[0]).toMatchObject({ call: { status: "done", output: "ok" } });
    s = applyAgentEvent(s, { type: "run_finished", chatId: "c1", status: "error", error: "boom" });
    expect(s.chats[0].status).toBe("error");
    expect(s.errors.c1).toBe("boom");
  });

  it("ignores message events for chats that aren't loaded", () => {
    const s = applyAgentEvent(
      { ...base(), messages: {} },
      { type: "text_delta", chatId: "c1", messageId: "a", text: "x" },
    );
    expect(s.messages.c1).toBeUndefined();
  });

  it("replaces a resent message and everything after it", () => {
    const start: LiveState = {
      ...base(),
      messages: {
        c1: [msg("u1", "user"), msg("a1", "assistant"), msg("u2", "user"), msg("a2", "assistant")],
      },
    };
    const edited = { ...msg("u1", "user"), parts: [{ type: "text" as const, text: "edited" }] };
    const s = applyAgentEvent(start, {
      type: "run_started",
      chatId: "c1",
      userMessage: edited,
      assistantMessage: msg("a3", "assistant"),
    });
    expect(s.messages.c1.map((m) => m.id)).toEqual(["u1", "a3"]);
    expect(s.messages.c1[0].parts[0]).toEqual({ type: "text", text: "edited" });
  });

  it("shows a notice until the reply moves on", () => {
    const note = (text?: string) => ({ type: "notice", chatId: "c1", text }) as const;
    let s = applyAgentEvent({ ...base(), notices: {} }, note("Trying again"));
    expect(s.notices?.c1).toBe("Trying again");
    s = applyAgentEvent(s, { type: "text_delta", chatId: "c1", messageId: "a", text: "x" });
    expect(s.notices?.c1).toBeUndefined();
    s = applyAgentEvent(applyAgentEvent(s, note("Summarizing")), note());
    expect(s.notices?.c1).toBeUndefined();
  });

  it("puts a message sent while working between two steps", () => {
    let s = applyAgentEvent(base(), {
      type: "run_started",
      chatId: "c1",
      userMessage: msg("u", "user"),
      assistantMessage: msg("a", "assistant"),
    });
    s = applyAgentEvent(s, { type: "text_delta", chatId: "c1", messageId: "a", text: "Step one" });
    const more = (user: string, reply: string) =>
      applyAgentEvent(s, {
        type: "run_continued",
        chatId: "c1",
        userMessages: [msg(user, "user")],
        assistantMessage: msg(reply, "assistant"),
        taken: [user],
      });
    s = more("u2", "b");
    s = more("u3", "c");
    expect(s.messages.c1.map((m) => m.id)).toEqual(["u", "a", "u2", "u3", "c"]);
    expect(s.chats[0].status).toBe("running");
  });

  it("carries on without touching what is there and forgets the error", () => {
    let s = applyAgentEvent(base(), {
      type: "message_saved",
      chatId: "c1",
      message: { ...msg("a", "assistant"), parts: [{ type: "text", text: "half done" }] },
    });
    s = applyAgentEvent(s, {
      type: "run_finished",
      chatId: "c1",
      status: "error",
      error: "You've hit your usage limit.",
    });
    s = applyAgentEvent(s, {
      type: "run_continued",
      chatId: "c1",
      userMessages: [],
      assistantMessage: msg("b", "assistant"),
      taken: [],
    });
    expect(s.messages.c1.map((m) => m.id)).toEqual(["a", "b"]);
    expect(s.errors.c1).toBeUndefined();
  });

  it("knows what a chat is watching until nothing is left", () => {
    let s = applyAgentEvent(base(), { type: "watching", chatId: "c1", tasks: ["npm test"] });
    expect(s.watching).toEqual({ c1: ["npm test"] });
    s = applyAgentEvent(s, { type: "watching", chatId: "c1", tasks: [] });
    expect(s.watching).toEqual({});
  });
});
