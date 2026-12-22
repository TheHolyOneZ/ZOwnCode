import { toast } from "sonner";
import { create } from "zustand";
import { errorMessage, ipc, onUpdateProgress } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { UpdateInfo } from "@/lib/types";
import { useChats } from "./chats";

export type UpdatePhase =
  | { phase: "idle" }
  | { phase: "checking" }
  | { phase: "current"; checkedAt: number }
  | { phase: "available"; info: UpdateInfo }
  | { phase: "downloading"; info: UpdateInfo; downloaded: number; total?: number }
  | { phase: "installing"; info: UpdateInfo }
  | { phase: "error"; message: string; info?: UpdateInfo };

interface UpdateState {
  status: UpdatePhase;
  auto: boolean;
  check: (opts?: { quiet?: boolean }) => Promise<void>;
  install: (opts?: { force?: boolean }) => Promise<void>;
  setAuto: (auto: boolean) => Promise<void>;
}

const FIRST_CHECK_MS = 10_000;
const EVERY_MS = 6 * 60 * 60 * 1000;

export const updateInfo = (s: UpdatePhase): UpdateInfo | undefined =>
  "info" in s ? s.info : undefined;

export const useUpdate = create<UpdateState>()((set, get) => ({
  status: { phase: "idle" },
  auto: true,

  check: async ({ quiet = false } = {}) => {
    const { status } = get();
    if (!inTauri || ["checking", "downloading", "installing"].includes(status.phase)) return;
    set({ status: { phase: "checking" } });
    try {
      const info = await ipc.checkUpdate();
      set({
        status: info ? { phase: "available", info } : { phase: "current", checkedAt: Date.now() },
      });
    } catch (e) {
      if (quiet) set({ status: "info" in status ? status : { phase: "idle" } });
      else set({ status: { phase: "error", message: errorMessage(e), info: updateInfo(status) } });
    }
  },

  install: async ({ force = false } = {}) => {
    const info = updateInfo(get().status);
    if (!info) return;
    const busy = useChats
      .getState()
      .chats.filter((c) => c.status === "running" || c.status === "waiting").length;
    if (busy > 0 && !force) {
      toast(`${busy === 1 ? "A chat is" : `${busy} chats are`} still working`, {
        description: "Updating restarts ZOwnCode, which stops them.",
        action: { label: "Update anyway", onClick: () => void get().install({ force: true }) },
      });
      return;
    }
    set({ status: { phase: "downloading", info, downloaded: 0 } });
    const unlisten = await onUpdateProgress((p) =>
      set({
        status: p.installing
          ? { phase: "installing", info }
          : { phase: "downloading", info, downloaded: p.downloaded, total: p.total },
      }),
    );
    try {
      await ipc.installUpdate();
    } catch (e) {
      set({ status: { phase: "error", message: errorMessage(e), info } });
    } finally {
      unlisten();
    }
  },

  setAuto: async (auto) => {
    set({ auto });
    try {
      await ipc.setAutoUpdate(auto);
    } catch (e) {
      toast.error(errorMessage(e));
    }
  },
}));

export async function startAutoUpdates() {
  if (!inTauri || import.meta.env.DEV) return;
  const page = globalThis as { __zowncodeUpdateTimers?: number[] };
  for (const t of page.__zowncodeUpdateTimers ?? []) clearTimeout(t);
  const auto = await ipc.getAutoUpdate().catch(() => true);
  useUpdate.setState({ auto });
  const tick = () => {
    if (useUpdate.getState().auto) void useUpdate.getState().check({ quiet: true });
  };
  page.__zowncodeUpdateTimers = [
    window.setTimeout(tick, FIRST_CHECK_MS),
    window.setInterval(tick, EVERY_MS),
  ];
}
