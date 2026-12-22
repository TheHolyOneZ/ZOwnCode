import { toast } from "sonner";
import { create } from "zustand";
import { errorMessage, ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { Kit, McpServer } from "@/lib/types";

interface KitsState {
  kits: Kit[];
  servers: McpServer[];
  load: () => Promise<void>;
  save: (kit: Kit) => Promise<Kit | undefined>;
  remove: (id: string) => Promise<void>;
}

export const emptyKit = (): Kit => ({
  id: "",
  name: "",
  description: "",
  skills: [],
  mcp: [],
  instructions: "",
  createdAt: 0,
});

export const useKits = create<KitsState>()((set, get) => ({
  kits: [],
  servers: [],

  load: async () => {
    if (!inTauri) return;
    try {
      const [kits, servers] = await Promise.all([ipc.listKits(), ipc.listMcpServers()]);
      set({ kits, servers });
    } catch (e) {
      toast.error(errorMessage(e));
    }
  },

  save: async (kit) => {
    try {
      const saved = await ipc.saveKit(kit);
      const rest = get().kits.filter((k) => k.id !== saved.id);
      set({ kits: [...rest, saved].sort((a, b) => a.name.localeCompare(b.name)) });
      return saved;
    } catch (e) {
      toast.error(errorMessage(e));
      return undefined;
    }
  },

  remove: async (id) => {
    try {
      await ipc.deleteKit(id);
      set({ kits: get().kits.filter((k) => k.id !== id) });
    } catch (e) {
      toast.error(errorMessage(e));
    }
  },
}));
