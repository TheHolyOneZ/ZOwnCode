import { toast } from "sonner";
import { create } from "zustand";
import { errorMessage, ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { Memory, MemoryInput } from "@/lib/types";

interface MemoriesState {
  loaded: boolean;
  memories: Memory[];
  suggest: boolean;

  load: () => Promise<void>;
  create: (input: MemoryInput) => Promise<Memory | undefined>;
  update: (memory: Memory) => Promise<void>;
  remove: (id: string) => Promise<void>;
  removeWithUndo: (memory: Memory) => Promise<void>;
  keep: (memory: Memory) => Promise<void>;
  setSuggest: (on: boolean) => Promise<void>;
}

const byRank = (a: Memory, b: Memory) =>
  Number(b.pinned) - Number(a.pinned) || b.updatedAt - a.updatedAt;

export const useMemories = create<MemoriesState>()((set, get) => ({
  loaded: false,
  memories: [],
  suggest: false,

  load: async () => {
    if (!inTauri) {
      set({ loaded: true });
      return;
    }
    try {
      const [memories, suggest] = await Promise.all([ipc.listMemories(), ipc.getMemorySuggest()]);
      set({ loaded: true, memories, suggest });
    } catch (e) {
      toast.error(errorMessage(e));
    }
  },

  create: async (input) => {
    if (!inTauri) {
      const now = Date.now();
      const m: Memory = {
        id: `local-${now}`,
        scope: input.scope,
        projectId: input.projectId,
        content: input.content,
        pinned: false,
        status: "active",
        createdAt: now,
        updatedAt: now,
      };
      set((s) => ({ memories: [m, ...s.memories].sort(byRank) }));
      return m;
    }
    try {
      const m = await ipc.createMemory(input);
      set((s) => ({ memories: [m, ...s.memories.filter((x) => x.id !== m.id)].sort(byRank) }));
      return m;
    } catch (e) {
      toast.error(errorMessage(e));
      return undefined;
    }
  },

  update: async (memory) => {
    const before = get().memories;
    const optimistic = { ...memory, updatedAt: Date.now() };
    set({ memories: before.map((m) => (m.id === memory.id ? optimistic : m)).sort(byRank) });
    if (!inTauri) return;
    try {
      const saved = await ipc.updateMemory(memory);
      set((s) => ({
        memories: s.memories.map((m) => (m.id === saved.id ? saved : m)).sort(byRank),
      }));
    } catch (e) {
      set({ memories: before });
      toast.error(errorMessage(e));
    }
  },

  remove: async (id) => {
    const before = get().memories;
    set({ memories: before.filter((m) => m.id !== id) });
    if (!inTauri) return;
    try {
      await ipc.deleteMemory(id);
    } catch (e) {
      set({ memories: before });
      toast.error(errorMessage(e));
    }
  },

  removeWithUndo: async (memory) => {
    await get().remove(memory.id);
    toast("Memory forgotten", {
      description: memory.content.length > 80 ? `${memory.content.slice(0, 80)}…` : memory.content,
      action: {
        label: "Undo",
        onClick: () => {
          void get().create({
            content: memory.content,
            scope: memory.scope,
            projectId: memory.projectId,
          });
        },
      },
    });
  },

  keep: (memory) => get().update({ ...memory, status: "active" }),

  setSuggest: async (on) => {
    set({ suggest: on });
    if (!inTauri) return;
    try {
      await ipc.setMemorySuggest(on);
    } catch (e) {
      set({ suggest: !on });
      toast.error(errorMessage(e));
    }
  },
}));

export const useSuggestedCount = () =>
  useMemories((s) => s.memories.filter((m) => m.status === "suggested").length);
