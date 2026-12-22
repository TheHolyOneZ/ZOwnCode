import { toast } from "sonner";
import { create } from "zustand";
import { errorMessage, ipc, onTerminalEvent } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { TerminalEvent, TerminalInfo } from "@/lib/types";
import { useUi } from "./ui";

interface TerminalsState {
  list: TerminalInfo[];
  shown: Record<string, string>;
  start: () => Promise<void>;
  open: (chatId: string | undefined, projectId: string | undefined) => Promise<void>;
  show: (terminal: TerminalInfo) => void;
  reveal: (id: string) => void;
  rerun: (id: string) => Promise<void>;
  stop: (id: string) => void;
  close: (id: string) => void;
}

export const scopeOf = (chatId: string | undefined) => chatId ?? "draft";

const fail = (e: unknown) => {
  toast.error(errorMessage(e));
};

let started = false;

export const useTerminals = create<TerminalsState>()((set, get) => ({
  list: [],
  shown: {},

  start: async () => {
    if (started || !inTauri) return;
    started = true;
    await onTerminalEvent((e) => set((s) => applyTerminalEvent(s, e)));
    const list = await ipc.listTerminals();
    set((s) => ({
      list: [...list, ...s.list.filter((t) => !list.some((x) => x.id === t.id))],
    }));
  },

  open: async (chatId, projectId) => {
    try {
      const t = await ipc.openTerminal(chatId, projectId, 80, 24);
      get().show(t);
    } catch (e) {
      fail(e);
    }
  },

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
    useUi.getState().setRightPanel(true, "terminal");
  },

  rerun: async (id) => {
    try {
      get().show(await ipc.rerunTerminal(id, 80, 24));
    } catch (e) {
      fail(e);
    }
  },

  stop: (id) => void ipc.stopTerminal(id).catch(fail),
  close: (id) => void ipc.closeTerminal(id).catch(fail),
}));

export function applyTerminalEvent(
  s: Pick<TerminalsState, "list" | "shown">,
  e: TerminalEvent,
): Pick<TerminalsState, "list" | "shown"> {
  if (e.type === "closed") {
    const shown = Object.fromEntries(Object.entries(s.shown).filter(([, id]) => id !== e.id));
    return { list: s.list.filter((t) => t.id !== e.id), shown };
  }
  const known = s.list.some((t) => t.id === e.terminal.id);
  return {
    shown: s.shown,
    list: known
      ? s.list.map((t) => (t.id === e.terminal.id ? e.terminal : t))
      : [...s.list, e.terminal],
  };
}
