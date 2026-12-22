import type { UsageWindow } from "./types";

export const percentLeft = (w: UsageWindow) =>
  w.used >= 1 ? 0 : Math.max(1, Math.round((1 - w.used) * 100));

export function windowName(label: string): string {
  if (label === "This session") return "5 hours";
  return label.replace(/^This (week|month)/, (_, span) => (span === "week" ? "Week" : "Month"));
}

export const isShortWindow = (w: UsageWindow) => w.label === "This session" || w.label === "Today";

export function leftOf(label: string): string {
  if (label === "This session") return "left of 5 hours";
  if (!/^(This|Today)/.test(label)) return "left";
  return `left ${label.charAt(0).toLowerCase()}${label.slice(1)}`;
}

export function dialWindows(windows: UsageWindow[]): {
  first?: UsageWindow;
  second?: UsageWindow;
} {
  const first = windows.find((w) => w.used >= 1) ?? windows.find(isShortWindow) ?? windows[0];
  return { first, second: windows.find((w) => w !== first) };
}

export function resetLabel(w: UsageWindow): string | null {
  if (w.resets) return `resets ${w.resets}`;
  if (!w.resetsAt) return null;
  const date = new Date(w.resetsAt * 1000);
  const ms = date.getTime() - Date.now();
  if (ms <= 0) return null;
  const time = date.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
  if (ms < 20 * 3600_000) return `resets at ${time}`;
  if (ms < 6 * 24 * 3600_000)
    return `resets ${date.toLocaleDateString([], { weekday: "long" })} at ${time}`;
  return `resets ${date.toLocaleDateString([], { month: "short", day: "numeric" })}`;
}

export function leftLine(w: UsageWindow): string {
  const reset = resetLabel(w);
  return `${windowName(w.label)}: ${percentLeft(w)}% left${reset ? `, ${reset}` : ""}`;
}
