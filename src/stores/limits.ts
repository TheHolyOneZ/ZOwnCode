import { toast } from "sonner";
import { create } from "zustand";
import { errorMessage, ipc } from "@/lib/ipc";
import { NO_RULES } from "@/lib/limits";
import { inTauri } from "@/lib/platform";
import type { LimitRules } from "@/lib/types";

interface LimitsState {
  rules: LimitRules;
  load: () => Promise<void>;
  save: (patch: Partial<LimitRules>) => Promise<void>;
}

let latest = 0;

export const useLimits = create<LimitsState>()((set, get) => ({
  rules: NO_RULES,

  load: async () => {
    if (!inTauri) return;
    try {
      set({ rules: await ipc.limitRules() });
    } catch (e) {
      toast.error(errorMessage(e));
    }
  },

  save: async (patch) => {
    const before = get().rules;
    const rules = { ...before, ...patch };
    const mine = ++latest;
    set({ rules });
    if (!inTauri) return;
    try {
      const saved = await ipc.setLimitRules(rules);
      if (mine === latest) set({ rules: saved });
    } catch (e) {
      if (mine === latest) set({ rules: before });
      toast.error(errorMessage(e));
    }
  },
}));
