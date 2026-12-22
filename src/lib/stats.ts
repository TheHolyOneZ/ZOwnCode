import { usageCost } from "./format";
import type { ModelInfo, Usage, UsageSlot } from "./types";

export type StatsRange = "7" | "30" | "90" | "all";

export interface Sum {
  tokens: number;
  cached: number;
  read: number;
  written: number;
  cost: number;
  replies: number;
}

export interface DayUse extends Sum {
  start: number;
}

export interface ModelUse extends Sum {
  providerId: string;
  modelId: string;
  priced: boolean;
}

const nothing = (): Sum => ({ tokens: 0, cached: 0, read: 0, written: 0, cost: 0, replies: 0 });

function put(to: Sum, usage: Usage, replies: number, cost: number) {
  const read = usage.inputTokens + usage.cacheWriteTokens;
  to.read += read;
  to.written += usage.outputTokens;
  to.tokens += read + usage.outputTokens;
  to.cached += usage.cacheReadTokens;
  to.cost += cost;
  to.replies += replies;
}

function dayStart(at: number): number {
  const d = new Date(at);
  return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
}

const nextDay = (start: number, days = 1) => {
  const d = new Date(start);
  return new Date(d.getFullYear(), d.getMonth(), d.getDate() + days).getTime();
};

export function rangeStart(range: StatsRange, now = Date.now()): number {
  return range === "all" ? 0 : nextDay(dayStart(now), 1 - Number(range));
}

export interface Stats {
  total: Sum;
  days: DayUse[];
  step: number;
  models: ModelUse[];
  activeDays: number;
}

const MOST_BARS = 92;

export function summarize(
  slots: UsageSlot[],
  models: ModelInfo[],
  range: StatsRange,
  now = Date.now(),
): Stats {
  const total = nothing();
  const byDay = new Map<number, Sum>();
  const byModel = new Map<string, ModelUse>();
  for (const s of slots) {
    const model = models.find((m) => m.providerId === s.providerId && m.modelId === s.modelId);
    const price =
      model && model.providerKind !== "claude_code" && model.providerKind !== "codex"
        ? model.price
        : undefined;
    const cost = price ? usageCost(s.usage, price) : 0;
    const day = dayStart(s.at);
    const key = `${s.providerId} ${s.modelId}`;
    const dayUse = byDay.get(day) ?? nothing();
    const modelUse = byModel.get(key) ?? {
      ...nothing(),
      providerId: s.providerId,
      modelId: s.modelId,
      priced: !!price,
    };
    for (const sum of [total, dayUse, modelUse]) put(sum, s.usage, s.replies, cost);
    byDay.set(day, dayUse);
    byModel.set(key, modelUse);
  }

  const today = dayStart(now);
  const first = range === "all" ? Math.min(today, ...byDay.keys()) : rangeStart(range, now);
  const span = Math.round((today - first) / 86_400_000) + 1;
  const step = span > MOST_BARS ? 7 : 1;
  const days: DayUse[] = [];
  const count = Math.max(range === "all" ? 7 : 1, Math.ceil(span / step) * step);
  for (let i = count - step; i >= 0; i -= step) {
    const bar: DayUse = { start: nextDay(today, -i - (step - 1)), ...nothing() };
    for (let d = 0; d < step; d++) {
      const use = byDay.get(nextDay(bar.start, d));
      if (!use) continue;
      for (const k of Object.keys(use) as (keyof Sum)[]) bar[k] += use[k];
    }
    days.push(bar);
  }
  return {
    total,
    days,
    step,
    models: [...byModel.values()].sort((a, b) => b.tokens - a.tokens),
    activeDays: byDay.size,
  };
}

export function ticks(max: number): number[] {
  if (max <= 0) return [0];
  const rough = max / 3;
  const power = 10 ** Math.floor(Math.log10(rough));
  const step = [1, 2, 2.5, 5, 10].map((m) => m * power).find((s) => s >= rough) ?? rough;
  const out = [];
  for (let v = 0; v < max + step; v += step) out.push(v);
  return out;
}
