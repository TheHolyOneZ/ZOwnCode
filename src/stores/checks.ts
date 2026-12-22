import { toast } from "sonner";
import { create } from "zustand";
import { errorMessage, ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { CheckSettings } from "@/lib/types";

interface ChecksState {
  settings: CheckSettings | null;
  load: () => Promise<void>;
  setEnabled: (on: boolean) => Promise<void>;
  answer: (projectId: string, allow: boolean) => Promise<void>;
}

const NONE: CheckSettings = { enabled: true, allowed: [], declined: [] };

let loading: Promise<void> | null = null;

export const useChecks = create<ChecksState>()((set, get) => ({
  settings: null,

  load: () => {
    loading ??= (async () => {
      try {
        set({ settings: inTauri ? await ipc.codeChecks() : NONE });
      } catch (e) {
        toast.error(errorMessage(e));
      } finally {
        loading = null;
      }
    })();
    return loading;
  },

  setEnabled: async (on) => {
    const before = get().settings ?? NONE;
    set({ settings: { ...before, enabled: on, declined: on ? [] : before.declined } });
    try {
      await ipc.setCodeChecks(on);
    } catch (e) {
      set({ settings: before });
      toast.error(errorMessage(e));
    }
  },

  answer: async (projectId, allow) => {
    const before = get().settings ?? NONE;
    const without = (ids: string[]) => ids.filter((id) => id !== projectId);
    set({
      settings: {
        ...before,
        allowed: allow ? [...without(before.allowed), projectId] : without(before.allowed),
        declined: allow ? without(before.declined) : [...without(before.declined), projectId],
      },
    });
    try {
      await ipc.allowCodeChecks(projectId, allow);
    } catch (e) {
      set({ settings: before });
      toast.error(errorMessage(e));
    }
  },
}));
