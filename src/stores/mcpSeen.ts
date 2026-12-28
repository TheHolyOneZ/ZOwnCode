import { useEffect } from "react";
import { create } from "zustand";
import { ipc, onMcpSeen } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { McpSeen } from "@/lib/types";

const LOOK_EVERY = 60_000;

interface SeenState {
  list: McpSeen[] | null;
  load: (look?: boolean) => Promise<void>;
}

export const useMcpSeen = create<SeenState>()((set) => ({
  list: null,
  load: async (look = false) => {
    if (!inTauri) return set({ list: [] });
    const list = await ipc.mcpOverview(look).catch((e) => {
      console.error("tools not read", e);
      return null;
    });
    if (list) set({ list });
  },
}));

let users = 0;
let stop: (() => void) | undefined;

function follow() {
  const { load } = useMcpSeen.getState();
  void load(true);
  const timer = setInterval(() => {
    if (document.visibilityState === "visible") void load(true);
  }, LOOK_EVERY);
  let quiet: (() => void) | undefined;
  let gone = false;
  if (inTauri)
    void onMcpSeen(() => void load()).then((u) => {
      if (gone) u();
      else quiet = u;
    });
  return () => {
    gone = true;
    clearInterval(timer);
    quiet?.();
  };
}

export function useTools(): McpSeen[] | null {
  useEffect(() => {
    users += 1;
    stop ??= follow();
    return () => {
      users -= 1;
      if (users > 0) return;
      stop?.();
      stop = undefined;
    };
  }, []);
  return useMcpSeen((s) => s.list);
}
