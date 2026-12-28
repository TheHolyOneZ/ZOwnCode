import { dayStart, nextDay, rangeStart, type StatsRange } from "./days";
import type { WorkSpan } from "./types";

export interface WorkTime {
  ms: number;
  onClock: number;
  runs: number;
  longest: number;
  projects: { name: string; ms: number }[];
}

export function byDay(spans: WorkSpan[], from = 0): Map<number, number> {
  const days = new Map<number, number>();
  for (const s of spans) {
    const end = s.at + s.ms;
    let at = Math.max(s.at, from);
    while (at < end) {
      const day = dayStart(at);
      const until = Math.min(end, nextDay(day));
      days.set(day, (days.get(day) ?? 0) + until - at);
      at = until;
    }
  }
  return days;
}

export function workTime(spans: WorkSpan[], range: StatsRange, now = Date.now()): WorkTime {
  const from = rangeStart(range, now);
  const out: WorkTime = { ms: 0, onClock: 0, runs: 0, longest: 0, projects: [] };
  const projects = new Map<string, number>();
  let covered = from;
  for (const s of [...spans].sort((a, b) => a.at - b.at)) {
    const start = Math.max(s.at, from);
    const end = s.at + s.ms;
    if (end <= start) continue;
    out.ms += end - start;
    out.runs += 1;
    out.longest = Math.max(out.longest, s.ms);
    projects.set(s.project, (projects.get(s.project) ?? 0) + end - start);
    if (end > covered) {
      out.onClock += end - Math.max(start, covered);
      covered = end;
    }
  }
  out.projects = [...projects].map(([name, ms]) => ({ name, ms })).sort((a, b) => b.ms - a.ms);
  return out;
}

export function lastDays(days: Map<number, number>, count: number, now = Date.now()) {
  const today = dayStart(now);
  return Array.from({ length: count }, (_, i) => {
    const start = nextDay(today, i + 1 - count);
    return { start, ms: days.get(start) ?? 0 };
  });
}

export function hours(ms: number): string {
  const mins = Math.round(ms / 60_000);
  if (mins < 1) return ms > 0 ? "<1m" : "0m";
  if (mins < 60) return `${mins}m`;
  const h = Math.floor(mins / 60);
  return mins % 60 && h < 100 ? `${h}h ${mins % 60}m` : `${h.toLocaleString("en-US")}h`;
}
