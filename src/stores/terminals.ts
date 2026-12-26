import { toast } from "sonner";
import { create } from "zustand";
import { errorMessage, ipc, onTerminalEvent } from "@/lib/ipc";
import { nameOf } from "@/lib/paths";
import { inTauri } from "@/lib/platform";
import type { TerminalEvent, TerminalInfo } from "@/lib/types";
import { useUi } from "./ui";

type Told = "titles" | "folders" | "names";

export interface Cells {
  cols: number;
  rows: number;
}

export interface OpenAt {
  shell?: string;
  beside?: string;
}

interface TerminalsState {
  list: TerminalInfo[];
  shown: Record<string, string>;
  groups: string[][];
  titles: Record<string, string>;
  folders: Record<string, string>;
  names: Record<string, string>;
  shares: Record<string, number>;
  share: (one: string, two: string, ratio: number) => void;
  start: () => Promise<void>;
  open: (
    chatId: string | undefined,
    projectId: string | undefined,
    cells: Cells,
    at?: OpenAt,
  ) => Promise<void>;
  show: (terminal: TerminalInfo) => void;
  reveal: (id: string) => void;
  tell: (what: Told, id: string, value: string) => void;
  rerun: (id: string, cells: Cells) => Promise<void>;
  stop: (id: string) => void;
  close: (id: string) => void;
}

export const scopeOf = (chatId: string | undefined) => chatId ?? "draft";

const fail = (e: unknown) => {
  toast.error(errorMessage(e));
};

let started = false;

const ASKED_FOR_MS = 2500;
let asked = Number.NEGATIVE_INFINITY;

export const wantTerminal = () => {
  asked = performance.now();
};

export function mayFocus(): boolean {
  if (performance.now() - asked < ASKED_FOR_MS) return true;
  const el = document.activeElement as HTMLElement | null;
  if (!el || el.closest(".xterm")) return true;
  return !el.matches("input, textarea, [contenteditable='true']");
}

export const useTerminals = create<TerminalsState>()((set, get) => ({
  list: [],
  shown: {},
  groups: [],
  titles: {},
  folders: {},
  names: {},
  shares: {},

  start: async () => {
    if (started || !inTauri) return;
    started = true;
    await onTerminalEvent((e) => set((s) => applyTerminalEvent(s, e)));
    const list = await ipc.listTerminals();
    set((s) => ({
      list: [...list, ...s.list.filter((t) => !list.some((x) => x.id === t.id))],
    }));
  },

  open: async (chatId, projectId, cells, { shell, beside } = {}) => {
    try {
      const cwd = beside
        ? (get().folders[beside] ?? get().list.find((t) => t.id === beside)?.cwd)
        : undefined;
      const t = await ipc.openTerminal({ chatId, projectId, cwd, shell, ...cells });
      wantTerminal();
      if (beside) set((s) => ({ groups: joined(s.groups, beside, t.id) }));
      get().show(t);
    } catch (e) {
      fail(e);
    }
  },

  share: (one, two, ratio) =>
    set((s) => {
      const sum = (s.shares[one] ?? 1) + (s.shares[two] ?? 1);
      return { shares: { ...s.shares, [one]: sum * ratio, [two]: sum * (1 - ratio) } };
    }),

  tell: (what, id, value) =>
    set((s) => (s[what][id] === value ? {} : { [what]: { ...s[what], [id]: value } })),

  show: (t) =>
    set((s) => ({
      shown: { ...s.shown, [scopeOf(t.chatId)]: t.id },
      list: s.list.some((x) => x.id === t.id) ? s.list : [...s.list, t],
    })),

  reveal: (id) => {
    const t = get().list.find((x) => x.id === id);
    if (!t) {
      toast.info("That terminal is closed.");
      return;
    }
    get().show(t);
    wantTerminal();
    useUi.getState().showPanel("terminal");
  },

  rerun: async (id, { cols, rows }) => {
    const { groups, names } = get();
    try {
      const next = await ipc.rerunTerminal(id, cols, rows);
      if (names[id]) get().tell("names", next.id, names[id]);
      set({ groups: groups.map((g) => g.map((x) => (x === id ? next.id : x))) });
      get().show(next);
    } catch (e) {
      fail(e);
    }
  },

  stop: (id) => void ipc.stopTerminal(id).catch(fail),
  close: (id) => void ipc.closeTerminal(id).catch(fail),
}));

export const MAX_SPLIT = 4;

export function joined(groups: string[][], beside: string, id: string): string[][] {
  const at = groups.findIndex((g) => g.includes(beside));
  if (at < 0) return [...groups, [beside, id]];
  return groups.map((g, i) => {
    if (i !== at) return g;
    const next = [...g];
    next.splice(g.indexOf(beside) + 1, 0, id);
    return next;
  });
}

export const groupOf = (groups: string[][], id: string): string[] =>
  groups.find((g) => g.includes(id)) ?? [id];

export function nameOfTerminal(
  s: Pick<TerminalsState, "titles" | "names">,
  t: TerminalInfo,
): string {
  if (s.names[t.id]) return s.names[t.id];
  if (t.command) return t.title;
  return shortTitle(s.titles[t.id] ?? "") || t.title;
}

export function shortTitle(title: string): string {
  const own = title.trim().replace(/ [-–—] (fish|bash|zsh|sh|pwsh|nu)$/, "");
  return /^(~|\/|[A-Za-z]:\\)\S*$/.test(own) ? nameOf(own) : own;
}

const drop = (map: Record<string, string>, id: string) => {
  if (!(id in map)) return map;
  const { [id]: _, ...rest } = map;
  return rest;
};

type Live = Pick<TerminalsState, "list" | "shown"> &
  Partial<Pick<TerminalsState, "groups" | "titles" | "folders" | "names">>;

export function applyTerminalEvent(s: Live, e: TerminalEvent): Live {
  if (e.type === "closed") {
    const { groups = [], titles = {}, folders = {}, names = {} } = s;
    const next = groups.find((g) => g.includes(e.id))?.find((x) => x !== e.id);
    const shown = Object.fromEntries(
      Object.entries(s.shown).flatMap(([k, id]) =>
        id !== e.id ? [[k, id]] : next ? [[k, next]] : [],
      ),
    );
    return {
      list: s.list.filter((t) => t.id !== e.id),
      shown,
      groups: groups.map((g) => g.filter((x) => x !== e.id)).filter((g) => g.length > 1),
      titles: drop(titles, e.id),
      folders: drop(folders, e.id),
      names: drop(names, e.id),
    };
  }
  const known = s.list.some((t) => t.id === e.terminal.id);
  return {
    shown: s.shown,
    list: known
      ? s.list.map((t) => (t.id === e.terminal.id ? e.terminal : t))
      : [...s.list, e.terminal],
  };
}
