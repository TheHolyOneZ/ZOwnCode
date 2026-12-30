import { type PointedAt, readPointed } from "./pointed";

export type PageMessage =
  | { kind: "start" }
  | { kind: "at"; path: string }
  | { kind: "open"; url: string }
  | { kind: "picked"; items: PointedAt[]; more: boolean }
  | { kind: "log"; level: "log" | "warn" | "error"; text: string };

export const isPage = (name: string) => /\.html?$/i.test(name);
export const isWebFile = (name: string) => /\.(html?|css|m?js|json|svg)$/i.test(name);

const isText = (x: unknown): x is string => typeof x === "string";

export function readMessage(data: unknown): PageMessage | null {
  const m = (data as { zown?: Record<string, unknown> } | null)?.zown;
  if (!m || typeof m !== "object") return null;
  if (m.kind === "start") return { kind: "start" };
  if (m.kind === "at" && isText(m.path) && m.path.startsWith("/"))
    return { kind: "at", path: m.path.slice(0, 2000) };
  if (m.kind === "open" && isText(m.url) && /^https?:\/\/[^/]/i.test(m.url) && URL.canParse(m.url))
    return { kind: "open", url: m.url };
  if (m.kind === "picked" && Array.isArray(m.items))
    return {
      kind: "picked",
      items: m.items.slice(0, 8).flatMap((x) => readPointed(x) ?? []),
      more: m.more === true,
    };
  if (m.kind === "log" && isText(m.text)) {
    const level = m.level === "error" || m.level === "warn" ? m.level : "log";
    return { kind: "log", level, text: m.text.slice(0, 4000) };
  }
  return null;
}

export function whereTo(text: string, origin: string): string | null {
  const t = text.trim();
  if (!t) return null;
  if (t.startsWith("/")) return origin + t;
  const full = /^https?:\/\//i.test(t) ? t : `http://${t}`;
  if (/^(https?:\/\/)?(localhost|127\.0\.0\.1)(:\d+)?([/?#]|$)/i.test(t) && URL.canParse(full))
    return new URL(full).href;
  return /^[a-z]+:|^[\w-]+(\.[\w-]+)+(:\d+)?(\/|$)/i.test(t) && !isWebFile(t)
    ? null
    : `${origin}/${t}`;
}
