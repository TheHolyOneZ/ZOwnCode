import type { Message } from "./types";

const two = (n: number) => String(n).padStart(2, "0");

export function clock(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  const h = Math.floor(s / 3600);
  const m = Math.floor(s / 60) % 60;
  return h > 0 ? `${h}:${two(m)}:${two(s % 60)}` : `${m}:${two(s % 60)}`;
}

export function timeUntil(ms: number): string {
  const mins = Math.ceil(ms / 60_000);
  if (mins <= 1) return "under a minute";
  if (mins < 60) return `${mins}m`;
  const hours = Math.floor(mins / 60);
  if (hours < 24) return mins % 60 ? `${hours}h ${mins % 60}m` : `${hours}h`;
  const days = Math.floor(hours / 24);
  return hours % 24 ? `${days}d ${hours % 24}h` : `${days}d`;
}

export interface Turn {
  doneMs: number;
  since?: number;
}

export function turnOf(messages: Message[] | undefined, running: boolean): Turn {
  const turn: Turn = { doneMs: 0 };
  const last = (messages?.length ?? 0) - 1;
  for (let i = last; i >= 0; i--) {
    const m = messages![i];
    const open = running && i === last && m.durationMs == null;
    if (open) turn.since = m.createdAt;
    if (m.role === "user") break;
    turn.doneMs += m.durationMs ?? 0;
  }
  return turn;
}
