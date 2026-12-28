import { dayStart, nextDay, rangeStart, type StatsRange } from "./days";
import type { Costs, UsageSlot, UsageSource, WorkSpan } from "./types";
import { byDay as workByDay, workTime } from "./worktime";

export interface Sum {
  tokens: number;
  cached: number;
  read: number;
  written: number;
  cost: number;
  paid: number;
  unpriced: number;
  replies: number;
  ms: number;
}

export interface DayUse extends Sum {
  start: number;
}

export interface ModelUse extends Sum {
  model: string;
  label: string;
  priced: boolean;
}

export interface SourceUse extends Sum {
  source: UsageSource;
}

export const nothing = (): Sum => ({
  tokens: 0,
  cached: 0,
  read: 0,
  written: 0,
  cost: 0,
  paid: 0,
  unpriced: 0,
  replies: 0,
  ms: 0,
});

export const costOf = (c: Costs) => c.input + c.output + c.cacheRead + c.cacheWrite + c.search;

function put(to: Sum, s: UsageSlot) {
  const read = s.usage.inputTokens + s.usage.cacheWriteTokens;
  const tokens = read + s.usage.outputTokens;
  const cost = costOf(s.cost);
  to.read += read;
  to.written += s.usage.outputTokens;
  to.tokens += tokens;
  to.cached += s.usage.cacheReadTokens;
  to.cost += cost;
  if (s.paid) to.paid += cost;
  if (!s.priced) to.unpriced += tokens;
  to.replies += s.replies;
}

export interface Stats {
  total: Sum;
  parts: Costs;
  days: DayUse[];
  step: number;
  models: ModelUse[];
  sources: SourceUse[];
  activeDays: number;
}

const MOST_BARS = 92;
const bySize = (a: Sum, b: Sum) => b.cost - a.cost || b.tokens - a.tokens;

export function summarize(
  slots: UsageSlot[],
  sources: UsageSource[],
  range: StatsRange,
  now = Date.now(),
  work: WorkSpan[] = [],
): Stats {
  const from = rangeStart(range, now);
  const total = nothing();
  const parts: Costs = { input: 0, output: 0, cacheRead: 0, cacheWrite: 0, search: 0 };
  const byDay = new Map<number, Sum>();
  const byModel = new Map<string, ModelUse>();
  const bySource = new Map<string, SourceUse>();
  for (const s of slots) {
    if (s.at < from) continue;
    const day = dayStart(s.at);
    const dayUse = byDay.get(day) ?? nothing();
    const modelUse = byModel.get(s.model) ?? {
      ...nothing(),
      model: s.model,
      label: s.label,
      priced: s.priced,
    };
    const source = sources.find((x) => x.id === s.source);
    const sourceUse = bySource.get(s.source) ?? (source && { ...nothing(), source });
    for (const sum of [total, dayUse, modelUse, sourceUse]) if (sum) put(sum, s);
    for (const k of Object.keys(parts) as (keyof Costs)[]) parts[k] += s.cost[k];
    byDay.set(day, dayUse);
    byModel.set(s.model, modelUse);
    if (sourceUse) bySource.set(s.source, sourceUse);
  }

  const activeDays = byDay.size;
  total.ms = workTime(work, range, now).ms;
  for (const [day, ms] of workByDay(work, from)) {
    const use = byDay.get(day) ?? nothing();
    use.ms = ms;
    byDay.set(day, use);
  }

  const today = dayStart(now);
  const first = range === "all" ? Math.min(today, ...byDay.keys()) : from;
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
    parts,
    days,
    step,
    models: [...byModel.values()].sort(bySize),
    sources: [...bySource.values()].sort(bySize),
    activeDays,
  };
}

export interface Habits {
  streak: number;
  longest: number;
  hour?: number;
  days: Map<number, Sum>;
}

export function habitsOf(slots: UsageSlot[], now = Date.now()): Habits {
  const days = new Map<number, Sum>();
  const hours = Array<number>(24).fill(0);
  for (const s of slots) {
    const day = dayStart(s.at);
    const sum = days.get(day) ?? nothing();
    put(sum, s);
    days.set(day, sum);
    if (!s.wholeDay) hours[new Date(s.at).getHours()] += s.replies;
  }
  let longest = 0;
  let run = 0;
  let last = 0;
  for (const day of [...days.keys()].sort((a, b) => a - b)) {
    run = day === nextDay(last) ? run + 1 : 1;
    longest = Math.max(longest, run);
    last = day;
  }
  const today = dayStart(now);
  const goesOn = last === today || last === nextDay(today, -1);
  const most = Math.max(...hours);
  return {
    streak: goesOn ? run : 0,
    longest,
    hour: most > 0 ? hours.indexOf(most) : undefined,
    days,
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
