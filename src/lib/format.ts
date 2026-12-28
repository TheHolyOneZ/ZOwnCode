import type { ModelPrice, Usage } from "./types";

const MIN = 60_000;
const HOUR = 60 * MIN;
const DAY = 24 * HOUR;

export function relativeTime(ts: number, now = Date.now()): string {
  const d = now - ts;
  if (d < MIN) return "now";
  if (d < HOUR) return `${Math.floor(d / MIN)}m`;
  if (d < DAY) return `${Math.floor(d / HOUR)}h`;
  if (d < 7 * DAY) return `${Math.floor(d / DAY)}d`;
  if (d < 30 * DAY) return `${Math.floor(d / (7 * DAY))}w`;
  return new Date(ts).toLocaleDateString(undefined, { month: "short" });
}

export type DateGroup = "Today" | "Yesterday" | "Previous 7 days" | "Previous 30 days" | "Older";

export function dateGroup(ts: number, now = new Date()): DateGroup {
  const startOfToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  if (ts >= startOfToday) return "Today";
  if (ts >= startOfToday - DAY) return "Yesterday";
  if (ts >= startOfToday - 7 * DAY) return "Previous 7 days";
  if (ts >= startOfToday - 30 * DAY) return "Previous 30 days";
  return "Older";
}

export function groupByDate<T extends { updatedAt: number }>(items: T[]): [DateGroup, T[]][] {
  const order: DateGroup[] = ["Today", "Yesterday", "Previous 7 days", "Previous 30 days", "Older"];
  const map = new Map<DateGroup, T[]>();
  for (const it of [...items].sort((a, b) => b.updatedAt - a.updatedAt)) {
    const g = dateGroup(it.updatedAt);
    map.set(g, [...(map.get(g) ?? []), it]);
  }
  return order.filter((g) => map.has(g)).map((g) => [g, map.get(g)!]);
}

export function compactNumber(n: number): string {
  if (n < 1000) return String(n);
  if (n < 1_000_000) return `${(n / 1000).toFixed(n < 10_000 ? 1 : 0).replace(/\.0$/, "")}k`;
  if (n < 1_000_000_000) return `${(n / 1_000_000).toFixed(1).replace(/\.0$/, "")}M`;
  return `${(n / 1_000_000_000).toFixed(1).replace(/\.0$/, "")}B`;
}

export function formatContext(n: number): string {
  if (n <= 0) return "";
  return n % 1024 === 0 && n < 1_000_000 ? `${n / 1024}k` : compactNumber(n);
}

export function formatDuration(ms: number): string {
  if (ms < 1000) return `${ms}ms`;
  const s = Math.round(ms / 1000);
  if (ms < 9950) return `${(ms / 1000).toFixed(1).replace(/\.0$/, "")}s`;
  if (s < 60) return `${s}s`;
  const m = Math.floor(s / 60);
  if (m < 60) return s % 60 ? `${m}m ${s % 60}s` : `${m}m`;
  return m % 60 ? `${Math.floor(m / 60)}h ${m % 60}m` : `${Math.floor(m / 60)}h`;
}

export function basename(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

export function dirname(path: string): string {
  const i = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return i > 0 ? path.slice(0, i) : "";
}

export function formatMoney(usd: number): string {
  if (usd === 0) return "$0";
  if (usd < 0.01) return "<$0.01";
  if (usd >= 1000) return `$${Math.round(usd).toLocaleString("en-US")}`;
  return `$${usd.toFixed(2)}`;
}

export function formatPrice(perMillion: number): string {
  return `$${Number(perMillion.toFixed(perMillion < 1 ? 3 : 2))}`;
}

export function usageCost(u: Usage, p: ModelPrice): number {
  return (
    (u.inputTokens * p.input +
      u.outputTokens * p.output +
      u.cacheReadTokens * (p.cacheRead ?? p.input) +
      u.cacheWriteTokens * (p.cacheWrite ?? p.input)) /
    1_000_000
  );
}
