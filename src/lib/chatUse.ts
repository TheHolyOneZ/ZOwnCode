import { rangeStart, type StatsRange } from "./days";
import { usageCost } from "./format";
import type { ChatUse, Message, ModelPrice, ModelRef, Usage } from "./types";

export interface Drain {
  fresh: number;
  cached: number;
  cost: number;
}

export interface ReplyDrain extends Drain {
  id: string;
  read: number;
  written: number;
  context: number;
  ms: number;
}

const drainOf = (u: Usage, cost: number): Drain => ({
  fresh: u.inputTokens + u.cacheWriteTokens + u.outputTokens,
  cached: u.cacheReadTokens,
  cost,
});

export function replyDrains(
  messages: Message[] | undefined,
  priceOf: (ref: ModelRef) => ModelPrice | undefined,
): ReplyDrain[] {
  const out: ReplyDrain[] = [];
  for (const m of messages ?? []) {
    if (m.role !== "assistant" || !m.usage) continue;
    const u = m.usage;
    const price =
      m.providerId && m.model ? priceOf({ providerId: m.providerId, modelId: m.model }) : undefined;
    out.push({
      ...drainOf(u, price ? usageCost(u, price) : 0),
      id: m.id,
      read: u.inputTokens + u.cacheWriteTokens,
      written: u.outputTokens,
      context: u.contextTokens ?? 0,
      ms: m.durationMs ?? 0,
    });
  }
  return out;
}

export function total(list: Drain[]): Drain {
  return list.reduce(
    (sum, d) => ({
      fresh: sum.fresh + d.fresh,
      cached: sum.cached + d.cached,
      cost: sum.cost + d.cost,
    }),
    { fresh: 0, cached: 0, cost: 0 },
  );
}

export interface ChatDrain extends Drain {
  chatId: string;
}

export function chatDrains(uses: ChatUse[], range: StatsRange, now = Date.now()): ChatDrain[] {
  const from = rangeStart(range, now);
  const chats = new Map<string, Drain[]>();
  for (const u of uses) {
    if (u.at < from) continue;
    const list = chats.get(u.chatId) ?? [];
    list.push(drainOf(u.usage, u.cost));
    chats.set(u.chatId, list);
  }
  return [...chats]
    .map(([chatId, list]) => ({ chatId, ...total(list) }))
    .filter((c) => c.fresh + c.cached > 0)
    .sort((a, b) => b.cost - a.cost || b.fresh - a.fresh);
}
