import { toast } from "sonner";
import { create } from "zustand";
import { errorMessage, ipc, onLocalJobs } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { Backend, Job, LocalOverview, LocalPlaces } from "@/lib/types";
import { useChats } from "./chats";
import { createWith, useMedia } from "./media";
import { useUi } from "./ui";

export const LOCAL_ID = "local";

interface LocalState {
  overview: LocalOverview | null;
  jobs: Job[];
  places: LocalPlaces | null;
  working: string | null;
  start: () => Promise<void>;
  refresh: () => Promise<void>;
  loadPlaces: () => Promise<void>;
  install: (repo: string, variant: string, folder: string, eyes: boolean) => Promise<boolean>;
  pause: (id: string) => void;
  resume: (id: string) => void;
  cancel: (id: string) => void;
  remove: (id: string) => Promise<void>;
  addFile: () => Promise<void>;
  find: (folder: string) => Promise<void>;
  unload: () => Promise<void>;
  setBackend: (backend: Backend) => Promise<void>;
  updateEngine: () => Promise<void>;
}

let started = false;

export function chatWithLocal(id: string) {
  const { newChat, setDraft } = useChats.getState();
  newChat();
  setDraft({ model: { providerId: LOCAL_ID, modelId: id } });
  useUi.getState().setView("chat");
}

async function mediaReady(gone: Job[]) {
  await useMedia.getState().load();
  for (const g of gone) {
    const model = useMedia
      .getState()
      .overview?.models.find((m) => m.local && `media:${m.modelId}` === g.id);
    if (!model) continue;
    toast.success(`${g.label} is ready`, {
      action: { label: "Try it", onClick: () => createWith(model) },
      duration: 12_000,
    });
  }
}

async function syncLists() {
  const b = await ipc.bootstrap();
  useChats.getState().setProviders(b.providers);
  useChats.getState().setModels(b.models);
}

export const useLocal = create<LocalState>()((set, get) => {
  const run = async (name: string, what: () => Promise<LocalOverview | null>) => {
    set({ working: name });
    try {
      const overview = await what();
      if (overview) {
        set({ overview, jobs: overview.jobs });
        await syncLists();
      }
      return overview !== null;
    } catch (e) {
      toast.error(errorMessage(e));
      return false;
    } finally {
      set({ working: null });
    }
  };

  const onJobs = async (jobs: Job[]) => {
    const before = get().jobs;
    set({ jobs });
    for (const j of jobs) {
      if (j.state === "failed" && before.find((b) => b.id === j.id)?.state !== "failed") {
        toast.error(`${j.label} wasn't installed`, { description: j.error });
      }
    }
    const gone = before.filter((b) => b.state !== "paused" && !jobs.some((j) => j.id === b.id));
    if (gone.length === 0) return;
    if (gone.some((g) => g.media)) await mediaReady(gone);
    await get().refresh();
    const ready = get().overview?.models ?? [];
    const done = gone.filter((g) => ready.some((m) => m.model.id === g.id));
    if (done.length === 0) return;
    await syncLists().catch(() => {});
    for (const g of done) {
      toast.success(`${g.label} is ready`, {
        action: { label: "Use it", onClick: () => chatWithLocal(g.id) },
        duration: 12_000,
      });
    }
  };

  return {
    overview: null,
    jobs: [],
    places: null,
    working: null,

    start: async () => {
      if (started || !inTauri) return;
      started = true;
      await onLocalJobs((jobs) => void onJobs(jobs));
    },

    refresh: async () => {
      if (!inTauri) return;
      try {
        const overview = await ipc.localOverview();
        set({ overview, jobs: overview.jobs });
      } catch (e) {
        console.warn(errorMessage(e));
      }
    },

    loadPlaces: async () => {
      if (!inTauri) return;
      try {
        set({ places: await ipc.localPlaces() });
      } catch (e) {
        toast.error(errorMessage(e));
      }
    },

    install: async (repo, variant, folder, eyes) => {
      try {
        await ipc.localInstall(repo, variant, folder, eyes);
        set((s) => ({ places: s.places && { ...s.places, chosen: folder } }));
        return true;
      } catch (e) {
        toast.error(errorMessage(e));
        return false;
      }
    },

    pause: (id) => void ipc.localPause(id).catch((e) => toast.error(errorMessage(e))),
    resume: (id) => void ipc.localResume(id).catch((e) => toast.error(errorMessage(e))),
    cancel: (id) => void ipc.localCancel(id).catch((e) => toast.error(errorMessage(e))),

    remove: async (id) => {
      const label = get().overview?.models.find((m) => m.model.id === id)?.model.label;
      if (await run("remove", () => ipc.localRemove(id))) toast.success(`Removed ${label ?? id}`);
    },
    addFile: async () => {
      await run("add", ipc.localAddFile);
    },
    find: async (folder) => {
      const count = () =>
        (get().overview?.models.length ?? 0) +
        (useMedia.getState().overview?.installed.length ?? 0);
      const before = count();
      if (!(await run("find", () => ipc.localFind(folder)))) return;
      await useMedia.getState().load();
      const found = count() - before;
      if (found > 0) toast.success(`Found ${found} ${found === 1 ? "model" : "models"}`);
      else toast.info("No models from ZOwnCode in that folder");
    },
    unload: async () => {
      await run("unload", ipc.localUnload);
    },
    setBackend: async (backend) => {
      await run("engine", () => ipc.localBackend(backend));
    },
    updateEngine: async () => {
      const before = get().overview?.engine;
      if (!(await run("engine", ipc.localUpdateEngine))) return;
      const now = get().overview?.engine;
      toast.success(now === before ? "The engine is up to date" : `Engine updated to ${now}`);
    },
  };
});
