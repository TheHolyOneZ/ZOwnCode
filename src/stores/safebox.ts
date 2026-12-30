import { open } from "@tauri-apps/plugin-dialog";
import { toast } from "sonner";
import { create } from "zustand";
import { errorMessage, ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { SafeBoxSettings } from "@/lib/types";

interface SafeBoxStore extends SafeBoxSettings {
  possible: boolean;
  load: () => Promise<void>;
  change: (patch: Partial<SafeBoxSettings>) => Promise<void>;
  allow: () => Promise<void>;
}

export const useSafeBox = create<SafeBoxStore>()((set, get) => ({
  possible: false,
  on: false,
  folders: [],
  load: async () => {
    if (!inTauri) return;
    const s = await ipc.safeBox().catch(() => null);
    if (s) set({ possible: s.possible, ...s.settings });
  },
  change: async (patch) => {
    const { on, folders } = { ...get(), ...patch };
    const before = { on: get().on, folders: get().folders };
    set({ on, folders });
    try {
      await ipc.setSafeBox({ on, folders });
    } catch (e) {
      set(before);
      toast.error(errorMessage(e));
    }
  },
  allow: async () => {
    const picked = await open({ directory: true, multiple: true, title: "Folders to allow" });
    const list = typeof picked === "string" ? [picked] : (picked ?? []);
    const folders = [...new Set([...get().folders, ...list])];
    if (list.length > 0) await get().change({ folders });
  },
}));
