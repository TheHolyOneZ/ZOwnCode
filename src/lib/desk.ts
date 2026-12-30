import type { Chat, Project } from "./types";

const DAY = 86_400_000;
export const DESK_MOST = 8;

export type KeepDays = 1 | 3 | 7 | 30 | 0;

export interface DeskState {
  projects: Project[];
  chats: Chat[];
  unseen: Record<string, unknown>;
  here: string[];
  keepDays: KeepDays;
  now: number;
}

export type ByProject = Map<string, Chat[]>;

export function chatsByProject(chats: Chat[]): ByProject {
  const out: ByProject = new Map();
  for (const c of chats) {
    const id = c.projectIds[0];
    if (!id || c.media) continue;
    const list = out.get(id);
    if (list) list.push(c);
    else out.set(id, [c]);
  }
  for (const list of out.values()) list.sort((a, b) => b.updatedAt - a.updatedAt);
  return out;
}

export const lastUsed = (p: Project, by: ByProject) =>
  Math.max(p.lastOpened ?? 0, by.get(p.id)?.[0]?.updatedAt ?? 0);

export function onDesk(s: DeskState): Project[] {
  const by = chatsByProject(s.chats);
  const needed = (p: Project) =>
    s.here.includes(p.id) ||
    !!by.get(p.id)?.some((c) => c.status === "running" || c.status === "waiting" || s.unseen[c.id]);
  const must: Project[] = [];
  const may: { p: Project; at: number }[] = [];
  for (const p of s.projects) {
    if (p.pinned || needed(p)) {
      must.push(p);
      continue;
    }
    const at = lastUsed(p, by);
    if (at === 0 || at <= (p.awayAt ?? 0)) continue;
    if (s.keepDays === 0 || s.now - at < s.keepDays * DAY) may.push({ p, at });
  }
  may.sort((a, b) => b.at - a.at);
  const room = s.keepDays === 0 ? may.length : Math.max(0, DESK_MOST - must.length);
  return [...must, ...may.slice(0, room).map((x) => x.p)];
}

export function keptOrder(before: string[], desk: Project[], by: ByProject): string[] {
  const ids = new Set(desk.map((p) => p.id));
  const kept = before.filter((id) => ids.has(id));
  const known = new Set(kept);
  const fresh = desk
    .filter((p) => !known.has(p.id))
    .sort((a, b) => lastUsed(b, by) - lastUsed(a, by))
    .map((p) => p.id);
  const pinned = new Set(desk.filter((p) => p.pinned).map((p) => p.id));
  const order = [...fresh, ...kept];
  return [...order.filter((id) => pinned.has(id)), ...order.filter((id) => !pinned.has(id))];
}

const HALF_LIFE = 10 * DAY;
const fade = (at: number, now: number) => (at > 0 ? 0.5 ** (Math.max(0, now - at) / HALF_LIFE) : 0);

export function weightOf(p: Project, by: ByProject, now: number): number {
  const chats = (by.get(p.id) ?? []).reduce((sum, c) => sum + fade(c.updatedAt, now), 0);
  return chats + 0.7 * fade(p.lastOpened ?? 0, now) + (p.pinned ? 0.8 : 0);
}

export type Level = 0 | 1 | 2 | 3;
export const levelOf = (use: number): Level =>
  use >= 2 ? 3 : use >= 0.75 ? 2 : use >= 0.12 ? 1 : 0;

const plain = (s: string) => s.toLowerCase().normalize("NFD").replace(/\p{M}/gu, "");

export function fits(p: Pick<Project, "name" | "path">, query: string): number {
  const q = plain(query.trim());
  if (!q) return 0;
  const name = plain(p.name);
  if (name === q) return 5;
  if (name.startsWith(q)) return 4;
  if (name.split(/[^\p{L}\p{N}]+/u).some((w) => w.startsWith(q))) return 3;
  if (name.includes(q)) return 2;
  return q.split(/\s+/).every((w) => plain(`${p.path} ${p.name}`).includes(w)) ? 1 : 0;
}

export type Arranged = "name" | "folder" | "used";

export interface Shelf {
  key: string;
  label: string;
  projects: Project[];
}

const parentOf = (path: string) => path.replace(/[\\/]+$/, "").replace(/[\\/][^\\/]*$/, "");
const byName = (a: Project, b: Project) =>
  a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: "base" });

const TIMES: [string, number][] = [
  ["Today", 1],
  ["This week", 7],
  ["This month", 31],
  ["This year", 366],
];

export function shelves(
  projects: Project[],
  how: Arranged,
  by: ByProject,
  now: number,
  home = "",
): Shelf[] {
  const out = new Map<string, Shelf>();
  const put = (key: string, label: string, p: Project) => {
    const shelf = out.get(key) ?? { key, label, projects: [] };
    shelf.projects.push(p);
    out.set(key, shelf);
  };
  if (how === "used") {
    const list = [...projects].sort((a, b) => lastUsed(b, by) - lastUsed(a, by) || byName(a, b));
    for (const p of list) {
      const at = lastUsed(p, by);
      const label =
        at === 0 ? "Not opened yet" : (TIMES.find(([, d]) => now - at < d * DAY)?.[0] ?? "Before");
      put(label, label, p);
    }
    return [...out.values()];
  }
  for (const p of [...projects].sort(byName)) {
    if (how === "folder") {
      const at = parentOf(p.path);
      put(at, home && at.startsWith(home) ? `~${at.slice(home.length)}` : at, p);
    } else {
      const first = plain(p.name.trim())[0] ?? "#";
      const letter = /\p{L}/u.test(first) ? first.toUpperCase() : "#";
      put(letter, letter, p);
    }
  }
  const list = [...out.values()];
  return how === "folder" ? list.sort((a, b) => b.projects.length - a.projects.length) : list;
}
