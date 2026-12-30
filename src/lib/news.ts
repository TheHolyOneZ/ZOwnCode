import type { Chat, Project, WorkNote } from "./types";

export type Range = "new" | "today" | "week";

const DAY = 24 * 3600_000;

export function since(range: Range, seen: number, now = Date.now()): number {
  if (range === "week") return now - 7 * DAY;
  if (range === "new" && seen > 0) return Math.max(seen, now - 14 * DAY);
  const start = new Date(now);
  start.setHours(0, 0, 0, 0);
  return start.getTime();
}

export interface Entry {
  chat: Chat;
  note: WorkNote;
}

export interface NewsGroup {
  project: Project | undefined;
  entries: Entry[];
}

export function sorted(notes: WorkNote[], chats: Chat[], projects: Project[]) {
  const by = new Map(chats.map((c) => [c.id, c]));
  const groups = new Map<string, NewsGroup>();
  let finished = 0;
  for (const note of notes) {
    const chat = by.get(note.chatId);
    if (!chat || chat.status === "running" || chat.status === "waiting") continue;
    finished++;
    const project = projects.find((p) => p.id === chat.projectIds[0]);
    const key = project?.id ?? "";
    const group = groups.get(key) ?? { project, entries: [] };
    group.entries.push({ chat, note });
    groups.set(key, group);
  }
  return {
    waiting: chats.filter((c) => c.status === "waiting"),
    working: chats.filter((c) => c.status === "running"),
    groups: [...groups.values()],
    finished,
  };
}

const many = (n: number, one: string, more: string) => `${n} ${n === 1 ? one : more}`;

export function headline(finished: number, waiting: number, working: number): string {
  const said = [
    waiting > 0 && many(waiting, "chat needs you", "chats need you"),
    finished > 0 && many(finished, "chat got work done", "chats got work done"),
    working > 0 && `${working} still working`,
  ].filter(Boolean) as string[];
  if (said.length === 0) return "All quiet";
  return said.length === 1 ? said[0] : `${said.slice(0, -1).join(", ")} and ${said.at(-1)}`;
}
