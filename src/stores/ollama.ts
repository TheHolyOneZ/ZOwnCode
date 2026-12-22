import { toast } from "sonner";
import { create } from "zustand";
import { errorMessage, ipc, onPullProgress } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { OllamaStatus, PullProgress } from "@/lib/types";
import { useChats } from "./chats";

interface OllamaState {
  status: OllamaStatus | null;
  loading: boolean;
  pulls: Record<string, PullProgress>;
  refresh: () => Promise<void>;
  start: () => Promise<void>;
  pull: (model: string) => Promise<void>;
  remove: (model: string) => Promise<void>;
}

let listening = false;

async function syncModels() {
  const models = await ipc.listModels();
  useChats.getState().setModels(models);
}

export const useOllama = create<OllamaState>()((set, get) => ({
  status: null,
  loading: false,
  pulls: {},

  refresh: async () => {
    if (!inTauri) return;
    set({ loading: true });
    try {
      const status = await ipc.ollamaStatus();
      set({ status });
      await syncModels();
    } catch (e) {
      console.warn(errorMessage(e));
    } finally {
      set({ loading: false });
    }
  },

  start: async () => {
    try {
      await ipc.ollamaStart();
      toast.success("Ollama is running");
      await get().refresh();
    } catch (e) {
      toast.error(errorMessage(e));
    }
  },

  pull: async (model) => {
    const name = model.trim();
    if (!name) return;
    if (!listening) {
      listening = true;
      await onPullProgress((p) => set((s) => ({ pulls: { ...s.pulls, [p.model]: p } })));
    }
    set((s) => ({
      pulls: {
        ...s.pulls,
        [name]: { model: name, status: "starting", completed: 0, total: 0, done: false },
      },
    }));
    try {
      await ipc.ollamaPull(name);
      toast.success(`Downloaded ${name}`);
      await get().refresh();
    } catch (e) {
      toast.error(errorMessage(e));
    } finally {
      set((s) => {
        const { [name]: _, ...rest } = s.pulls;
        return { pulls: rest };
      });
    }
  },

  remove: async (model) => {
    try {
      await ipc.ollamaDelete(model);
      toast.success(`Removed ${model}`);
      await get().refresh();
    } catch (e) {
      toast.error(errorMessage(e));
    }
  },
}));
