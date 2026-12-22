import { toast } from "sonner";
import { create } from "zustand";
import { errorMessage, ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { Moved, OwnCopy } from "@/lib/types";

const NONE: OwnCopy[] = [];

interface CopiesState {
  byChat: Record<string, OwnCopy[]>;
  load: () => Promise<void>;
  start: (chatId: string) => Promise<void>;
  leave: (chatId: string) => Promise<void>;
  bring: (chatId: string) => Promise<Moved | undefined>;
  undo: (chatId: string) => Promise<void>;
  update: (chatId: string) => Promise<Moved | undefined>;
}

const fail = (e: unknown) => {
  toast.error(errorMessage(e));
  return undefined;
};

export function tellKept(branches: string[]) {
  if (branches.length === 0) return;
  toast.info(
    branches.length === 1
      ? `Unfinished work was kept on the branch ${branches[0]}`
      : `Unfinished work was kept on the branches ${branches.join(", ")}`,
    { duration: 10000 },
  );
}

export async function patiently<T>(text: string, work: Promise<T>): Promise<T> {
  let shown: string | number | undefined;
  const slow = setTimeout(() => {
    shown = toast.loading(text);
  }, 600);
  try {
    return await work;
  } finally {
    clearTimeout(slow);
    if (shown !== undefined) toast.dismiss(shown);
  }
}

export const useCopies = create<CopiesState>()((set) => ({
  byChat: {},

  load: async () => {
    if (!inTauri) return;
    try {
      const list = await ipc.listOwnCopies();
      const byChat: Record<string, OwnCopy[]> = {};
      for (const c of list) byChat[c.chatId] = [...(byChat[c.chatId] ?? []), c];
      set({ byChat });
    } catch (e) {
      fail(e);
    }
  },

  start: async (chatId) => {
    try {
      const list = await patiently("Copying the project for this chat", ipc.startOwnCopy(chatId));
      set((s) => ({ byChat: { ...s.byChat, [chatId]: list } }));
      toast.success("This chat now works in its own copy");
    } catch (e) {
      fail(e);
    }
  },

  leave: async (chatId) => {
    try {
      const kept = await ipc.leaveOwnCopy(chatId);
      set((s) => ({ byChat: { ...s.byChat, [chatId]: NONE } }));
      if (kept.length > 0) tellKept(kept);
      else toast.success("This chat works in the project itself again");
    } catch (e) {
      fail(e);
    }
  },

  bring: (chatId) => ipc.bringChanges(chatId).catch(fail),
  undo: (chatId) =>
    ipc
      .undoBringChanges(chatId)
      .then(() => void toast.success("Undone"))
      .catch(fail),
  update: (chatId) => ipc.updateOwnCopy(chatId).catch(fail),
}));

export const useChatCopies = (chatId: string | undefined): OwnCopy[] =>
  useCopies((s) => (chatId ? s.byChat[chatId] : undefined) ?? NONE);
