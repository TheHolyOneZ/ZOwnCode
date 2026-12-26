import { current, isDraft, original, produce, setAutoFreeze } from "immer";
import { keepUnchanged } from "@/lib/keep";
import type { AgentEvent, Chat, Message, Part } from "@/lib/types";

export interface LiveState {
  chats: Chat[];
  messages: Record<string, Message[]>;
  context: Record<string, number>;
  errors: Record<string, string | undefined>;
  partials?: Record<string, string>;
  changes?: Record<string, number>;
  notices?: Record<string, string | undefined>;
  watching?: Record<string, string[]>;
}

setAutoFreeze(false);

const plain = <T extends object>(v: T): T =>
  isDraft(v) ? ((original(v as object) as T | undefined) ?? v) : v;

function placeOf(list: Message[], id: string): number {
  const before = plain(list);
  const at = before.findLastIndex((m) => m.id === id);
  return at >= 0 && list[at]?.id === id ? at : list.findLastIndex((m) => m.id === id);
}

function lastMessage(state: LiveState, chatId: string, messageId: string): Message | undefined {
  const list = state.messages[chatId];
  return list?.[placeOf(list, messageId)];
}

function toolIn(parts: Part[], callId: string): Extract<Part, { type: "tool" }> | undefined {
  const is = (p: Part | undefined) => p?.type === "tool" && p.call.id === callId;
  const known = plain(parts).findLastIndex(is);
  const at = known >= 0 && is(parts[known]) ? known : parts.findLastIndex(is);
  const part = parts[at];
  return part?.type === "tool" ? part : undefined;
}

function closeThinking(parts: Part[], durationMs?: number) {
  const before = plain(parts);
  for (let i = parts.length - 1; i >= 0; i--) {
    const old = before[i];
    if (old && !(old.type === "thinking" && old.streaming)) continue;
    const p = parts[i];
    if (p.type === "thinking" && p.streaming) {
      p.streaming = undefined;
      if (durationMs !== undefined) p.durationMs = durationMs;
      return;
    }
  }
}

const CLEARS_NOTICE = new Set<AgentEvent["type"]>([
  "text_delta",
  "thinking_delta",
  "tool_started",
  "run_started",
  "run_continued",
  "run_finished",
]);

export function applyAgentEvent(state: LiveState, e: AgentEvent): LiveState {
  return applyAgentEvents(state, [e]);
}

export function applyAgentEvents(state: LiveState, events: AgentEvent[]): LiveState {
  return produce(state, (s) => {
    for (const e of events) {
      if (s.notices && "chatId" in e && e.chatId && CLEARS_NOTICE.has(e.type))
        delete s.notices[e.chatId];
      applyOne(s, e);
    }
  });
}

function nowRunning(s: LiveState, chatId: string) {
  const i = s.chats.findIndex((c) => c.id === chatId);
  if (i >= 0) {
    const [chat] = s.chats.splice(i, 1);
    chat.status = "running";
    chat.updatedAt = Date.now();
    s.chats.unshift(chat);
  }
  s.errors[chatId] = undefined;
}

function applyOne(s: LiveState, e: AgentEvent) {
  switch (e.type) {
    case "run_started": {
      const list = s.messages[e.chatId];
      if (list) {
        const at = list.findIndex((m) => m.id === e.userMessage.id);
        if (at >= 0) list.splice(at);
        list.push(e.userMessage);
        if (e.assistantMessage) list.push(e.assistantMessage);
      }
      nowRunning(s, e.chatId);
      break;
    }
    case "run_continued": {
      const list = s.messages[e.chatId];
      if (list) {
        const last = list.at(-1);
        if (last?.role === "assistant" && last.parts.length === 0) list.pop();
        list.push(...e.userMessages, e.assistantMessage);
      }
      nowRunning(s, e.chatId);
      break;
    }
    case "watching":
      if (!s.watching) s.watching = {};
      if (e.tasks.length > 0) s.watching[e.chatId] = e.tasks;
      else delete s.watching[e.chatId];
      break;
    case "text_delta": {
      const m = lastMessage(s, e.chatId, e.messageId);
      if (!m) break;
      closeThinking(m.parts);
      const last = m.parts[m.parts.length - 1];
      if (last?.type === "text") last.text += e.text;
      else m.parts.push({ type: "text", text: e.text });
      break;
    }
    case "thinking_delta": {
      const m = lastMessage(s, e.chatId, e.messageId);
      if (!m) break;
      const last = m.parts[m.parts.length - 1];
      if (last?.type === "thinking" && last.streaming) last.text += e.text;
      else m.parts.push({ type: "thinking", text: e.text, streaming: true });
      break;
    }
    case "thinking_done": {
      const m = lastMessage(s, e.chatId, e.messageId);
      if (m) closeThinking(m.parts, e.durationMs);
      break;
    }
    case "tool_started": {
      const m = lastMessage(s, e.chatId, e.messageId);
      if (!m) break;
      closeThinking(m.parts);
      m.parts.push({ type: "tool", call: e.call });
      break;
    }
    case "tool_updated": {
      const m = lastMessage(s, e.chatId, e.messageId);
      if (!m) break;
      const part = toolIn(m.parts, e.call.id);
      if (part) {
        const live = part.call.output;
        part.call = { ...e.call, output: e.call.output ?? live };
      } else m.parts.push({ type: "tool", call: e.call });
      if (e.call.status !== "streaming" && s.partials) delete s.partials[e.call.id];
      break;
    }
    case "tool_output_delta": {
      const m = lastMessage(s, e.chatId, e.messageId);
      const part = m && toolIn(m.parts, e.callId);
      if (part) part.call.output = (part.call.output ?? "") + e.text;
      break;
    }
    case "tool_input_delta": {
      if (!s.partials) s.partials = {};
      s.partials[e.callId] = (s.partials[e.callId] ?? "") + e.json;
      break;
    }
    case "status_changed": {
      const chat = s.chats.find((c) => c.id === e.chatId);
      if (chat) chat.status = e.status;
      break;
    }
    case "files_changed": {
      if (!s.changes) s.changes = {};
      s.changes[e.chatId] = (s.changes[e.chatId] ?? 0) + 1;
      break;
    }
    case "message_saved": {
      const list = s.messages[e.chatId];
      if (!list) break;
      const i = placeOf(list, e.message.id);
      if (i >= 0) {
        const now = list[i];
        list[i] = keepUnchanged(isDraft(now) ? current(now) : now, e.message);
      } else list.push(e.message);
      break;
    }
    case "notice":
      if (!s.notices) s.notices = {};
      if (e.text) s.notices[e.chatId] = e.text;
      else delete s.notices[e.chatId];
      break;
    case "usage":
      s.context[e.chatId] = e.contextTokens;
      break;
    case "run_finished": {
      const chat = s.chats.find((c) => c.id === e.chatId);
      if (chat) chat.status = e.status === "error" ? "error" : "idle";
      if (e.error) s.errors[e.chatId] = e.error;
      break;
    }
    case "chat_updated": {
      const i = s.chats.findIndex((c) => c.id === e.chat.id);
      if (i >= 0) s.chats[i] = { ...e.chat, status: s.chats[i].status };
      else s.chats.unshift(e.chat);
      break;
    }
  }
}
