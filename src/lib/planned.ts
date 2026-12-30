import type { When } from "./types";

const HOUR = 3600_000;
const DAY = 24 * HOUR;

export const DAY_LETTERS = ["M", "T", "W", "T", "F", "S", "S"];
export const DAY_NAMES = [
  "Monday",
  "Tuesday",
  "Wednesday",
  "Thursday",
  "Friday",
  "Saturday",
  "Sunday",
];
export const EVERY_DAY = [0, 1, 2, 3, 4, 5, 6];
export const WORKDAYS = [0, 1, 2, 3, 4];
export const GAPS = [30, 60, 120, 180, 240, 360, 480, 720, 1440, 2880, 10_080];

const same = (a: number[], b: number[]) => a.length === b.length && a.every((x, i) => x === b[i]);

export const clock = (at: Date) =>
  at.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });

export function clockOf(minute: number): string {
  const d = new Date(2026, 0, 5);
  d.setHours(Math.floor(minute / 60), minute % 60);
  return clock(d);
}

export function readClock(text: string): number | null {
  const m = text
    .trim()
    .toLowerCase()
    .match(/^(\d{1,2})(?:\s*[:.h]\s*(\d{2})|(\d{2}))?\s*(a|p|am|pm|a\.m\.|p\.m\.|uhr)?$/);
  if (!m) return null;
  let hour = Number(m[1]);
  const minute = Number(m[2] ?? m[3] ?? 0);
  const half = m[4]?.[0];
  if (half === "a" || half === "p") {
    if (hour < 1 || hour > 12) return null;
    hour = (hour % 12) + (half === "p" ? 12 : 0);
  }
  if (hour === 24 && minute === 0) hour = 0;
  return hour > 23 || minute > 59 ? null : hour * 60 + minute;
}

export function gapName(minutes: number): string {
  const [n, unit] =
    minutes % 10_080 === 0
      ? [minutes / 10_080, "week"]
      : minutes % 1440 === 0
        ? [minutes / 1440, "day"]
        : minutes % 60 === 0
          ? [minutes / 60, "hour"]
          : [minutes, "minute"];
  return n === 1 ? `${unit}` : `${n} ${unit}s`;
}

function daysName(days: number[]): string {
  if (same(days, EVERY_DAY)) return "Every day";
  if (same(days, WORKDAYS)) return "Monday to Friday";
  const names = days.map((d) =>
    days.length > 2 ? DAY_NAMES[d].slice(0, 3) : `${DAY_NAMES[d]}${days.length === 1 ? "s" : ""}`,
  );
  return names.length < 2
    ? (names[0] ?? "")
    : `${names.slice(0, -1).join(", ")} and ${names.at(-1)}`;
}

const dayOf = (at: number) => new Date(at).setHours(0, 0, 0, 0);

export function dayName(at: number, now = Date.now()): string {
  const days = Math.round((dayOf(at) - dayOf(now)) / DAY);
  if (days === 0) return "today";
  if (days === 1) return "tomorrow";
  const d = new Date(at);
  if (days > 1 && days < 7) return d.toLocaleDateString("en", { weekday: "long" });
  return d.toLocaleDateString("en", { weekday: "short", month: "short", day: "numeric" });
}

export function whenName(when: When, now = Date.now()): string {
  switch (when.kind) {
    case "once":
      return `Once, ${dayName(when.at, now)}`;
    case "weekly":
      return daysName(when.days);
    case "every":
      return `Every ${gapName(when.minutes)}`;
    case "reset":
      return "Once the limit resets";
  }
}

export function fromNow(at: number, now = Date.now()): string {
  const ms = at - now;
  if (ms < 60_000) return "any moment now";
  if (ms < HOUR) return `in ${Math.round(ms / 60_000)} min`;
  if (ms < 10 * HOUR) {
    const h = Math.round(ms / HOUR);
    return `in ${h} ${h === 1 ? "hour" : "hours"}`;
  }
  const day = dayName(at, now);
  const time = clock(new Date(at));
  return day === "today" || day === "tomorrow" ? `${day} at ${time}` : `on ${day} at ${time}`;
}

export function atClock(day: number, minute: number): number {
  const d = new Date(day);
  d.setHours(Math.floor(minute / 60), minute % 60, 0, 0);
  return d.getTime();
}

export const nextDays = (now = Date.now(), many = 31) =>
  Array.from({ length: many }, (_, i) => {
    const d = new Date(now);
    d.setHours(0, 0, 0, 0);
    d.setDate(d.getDate() + i);
    return d.getTime();
  });

export const minuteOf = (at: number) => {
  const d = new Date(at);
  return d.getHours() * 60 + d.getMinutes();
};
