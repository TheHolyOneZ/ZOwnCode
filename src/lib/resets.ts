import type { PlanUsage } from "./types";

const HOUR = 3600_000;

export function resetTime(at: number, now = Date.now()): string {
  const date = new Date(at);
  const time = date.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
  if (at - now < 20 * HOUR) return `at ${time}`;
  if (at - now < 6 * 24 * HOUR)
    return `${date.toLocaleDateString([], { weekday: "long" })} at ${time}`;
  return `${date.toLocaleDateString([], { month: "short", day: "numeric" })} at ${time}`;
}

export function freeAgain(usage: PlanUsage | undefined, now = Date.now()): number | null {
  if (!usage) return null;
  const full = usage.windows.filter((w) => w.used >= 1);
  const held = full.length > 0 ? full : usage.status === "rejected" ? [fullest(usage)] : [];
  const times = held.flatMap((w) => (w?.resetsAt ? [w.resetsAt * 1000] : []));
  if (times.length === 0) return null;
  const at = Math.max(...times) + 60_000;
  return at > now ? at : null;
}

const fullest = (usage: PlanUsage) =>
  usage.windows.reduce<PlanUsage["windows"][number] | undefined>(
    (top, w) => (!top || w.used > top.used ? w : top),
    undefined,
  );
