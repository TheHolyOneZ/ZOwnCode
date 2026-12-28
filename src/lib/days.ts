export type StatsRange = "1" | "7" | "30" | "90" | "all";

export function dayStart(at: number): number {
  const d = new Date(at);
  return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
}

export const nextDay = (start: number, days = 1) => {
  const d = new Date(start);
  return new Date(d.getFullYear(), d.getMonth(), d.getDate() + days).getTime();
};

export function rangeStart(range: StatsRange, now = Date.now()): number {
  return range === "all" ? 0 : nextDay(dayStart(now), 1 - Number(range));
}
