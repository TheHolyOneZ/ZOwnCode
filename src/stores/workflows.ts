import { toast } from "sonner";
import { create } from "zustand";
import { errorMessage, ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { AgentEvent, GoOn, ModelRef, Workflow, WorkflowRun } from "@/lib/types";

interface WorkflowsState {
  list: Workflow[];
  runs: Record<string, WorkflowRun>;
  picked: string | null;
  load: () => Promise<void>;
  pick: (id: string | null) => void;
  changed: (e: Extract<AgentEvent, { type: "workflow_changed" }>) => void;
  save: (workflow: Workflow) => Promise<Workflow | undefined>;
  remove: (id: string) => Promise<boolean>;
  goOn: (chatId: string, how: GoOn, model?: ModelRef) => Promise<boolean>;
  dismiss: (chatId: string) => Promise<void>;
}

export const useWorkflows = create<WorkflowsState>()((set, get) => ({
  list: [],
  runs: {},
  picked: null,

  load: async () => {
    if (!inTauri) return;
    try {
      const [list, runs] = await Promise.all([ipc.listWorkflows(), ipc.listWorkflowRuns()]);
      set({ list, runs: Object.fromEntries(runs.map((r) => [r.chatId, r])) });
    } catch (e) {
      toast.error(errorMessage(e));
    }
  },

  pick: (picked) => set({ picked }),

  changed: (e) =>
    set((s) => {
      const runs = { ...s.runs };
      if (e.run) runs[e.chatId] = e.run;
      else delete runs[e.chatId];
      return { runs };
    }),

  save: async (workflow) => {
    try {
      const saved = await ipc.saveWorkflow(workflow);
      const known = get().list.some((w) => w.id === saved.id);
      set((s) => ({
        list: known ? s.list.map((w) => (w.id === saved.id ? saved : w)) : [...s.list, saved],
      }));
      return saved;
    } catch (e) {
      toast.error(errorMessage(e));
      return undefined;
    }
  },

  remove: async (id) => {
    try {
      const list = await ipc.deleteWorkflow(id);
      set((s) => ({ list, picked: list.some((w) => w.id === s.picked) ? s.picked : null }));
      return true;
    } catch (e) {
      toast.error(errorMessage(e));
      return false;
    }
  },

  goOn: async (chatId, how, model) => {
    try {
      await ipc.continueWorkflow(chatId, how, model ?? null);
      return true;
    } catch (e) {
      toast.error(errorMessage(e));
      return false;
    }
  },

  dismiss: async (chatId) => {
    await ipc.dismissWorkflow(chatId).catch((e) => toast.error(errorMessage(e)));
  },
}));

export const useRun = (chatId: string | undefined) =>
  useWorkflows((s) => (chatId ? s.runs[chatId] : undefined));

export const pausedRun = (chatId: string): WorkflowRun | undefined => {
  const run = useWorkflows.getState().runs[chatId];
  return run && (run.status === "stopped" || run.status === "failed") ? run : undefined;
};
