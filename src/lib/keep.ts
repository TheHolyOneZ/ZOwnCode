import type { Message, Part } from "./types";

function same(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true;
  if (typeof a !== "object" || typeof b !== "object" || !a || !b) return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  if (Array.isArray(a) && Array.isArray(b))
    return a.length === b.length && a.every((v, i) => same(v, b[i]));
  const x = a as Record<string, unknown>;
  const y = b as Record<string, unknown>;
  for (const k in x) if (!same(x[k], y[k])) return false;
  for (const k in y) if (y[k] !== undefined && !(k in x)) return false;
  return true;
}

function keepParts(old: Part[], next: Part[]): Part[] {
  const parts = next.map((p, i) => (same(old[i], p) ? old[i] : p));
  return parts.length === old.length && parts.every((p, i) => p === old[i]) ? old : parts;
}

export function keepUnchanged(old: Message | undefined, next: Message): Message {
  if (!old || old.id !== next.id) return next;
  const kept = { ...next, parts: keepParts(old.parts, next.parts) };
  return same(old, kept) ? old : kept;
}

export function keepList(old: Message[] | undefined, next: Message[]): Message[] {
  if (!old) return next;
  const known = new Map(old.map((m) => [m.id, m]));
  const list = next.map((m) => keepUnchanged(known.get(m.id), m));
  return list.length === old.length && list.every((m, i) => m === old[i]) ? old : list;
}
