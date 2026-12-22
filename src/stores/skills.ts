import { toast } from "sonner";
import { create } from "zustand";
import { errorMessage, ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { Skill, SkillSource } from "@/lib/types";

interface SkillsState {
  loaded: boolean;
  skills: Skill[];
  load: () => Promise<void>;
  setEnabled: (id: string, enabled: boolean) => Promise<void>;
  remove: (skill: Skill) => Promise<void>;
  install: (source: SkillSource, dirs: string[]) => Promise<Skill[]>;
}

const byName = (a: Skill, b: Skill) => a.name.localeCompare(b.name);

export const useSkills = create<SkillsState>()((set, get) => ({
  loaded: false,
  skills: [],

  load: async () => {
    if (!inTauri) {
      set({ loaded: true });
      return;
    }
    try {
      set({ loaded: true, skills: await ipc.listSkills() });
    } catch (e) {
      toast.error(errorMessage(e));
    }
  },

  setEnabled: async (id, enabled) => {
    const before = get().skills;
    set({ skills: before.map((s) => (s.id === id ? { ...s, enabled } : s)) });
    if (!inTauri) return;
    try {
      await ipc.setSkillEnabled(id, enabled);
    } catch (e) {
      set({ skills: before });
      toast.error(errorMessage(e));
    }
  },

  remove: async (skill) => {
    const before = get().skills;
    set({ skills: before.filter((s) => s.id !== skill.id) });
    if (!inTauri) return;
    try {
      await ipc.deleteSkill(skill.id);
      toast(`Removed /${skill.name}`);
    } catch (e) {
      set({ skills: before });
      toast.error(errorMessage(e));
    }
  },

  install: async (source, dirs) => {
    if (!inTauri) return [];
    try {
      const added = await ipc.installSkills(source, dirs);
      set((s) => ({
        skills: [...s.skills.filter((x) => !added.some((a) => a.id === x.id)), ...added].sort(
          byName,
        ),
      }));
      toast.success(
        added.length === 1 ? `Installed /${added[0].name}` : `Installed ${added.length} skills`,
      );
      return added;
    } catch (e) {
      toast.error(errorMessage(e));
      return [];
    }
  },
}));
