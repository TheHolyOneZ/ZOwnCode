import { toast } from "sonner";
import { create } from "zustand";
import { errorMessage, ipc } from "@/lib/ipc";
import { requestFor, sameMedia, slotFor, WORD, withModel } from "@/lib/media";
import { inTauri } from "@/lib/platform";
import type {
  Creation,
  MediaBase,
  MediaHelper,
  MediaKind,
  MediaModel,
  MediaOverview,
  MediaRequest,
} from "@/lib/types";
import { useChats } from "./chats";
import { NEW_MEDIA } from "./drafts";
import { useUi } from "./ui";

interface Making {
  text: string;
  share?: number;
  preview?: string;
}

interface MediaState {
  overview: MediaOverview | null;
  orders: Record<string, MediaRequest | undefined>;
  bases: Record<string, MediaBase | undefined>;
  recent: Creation[] | null;
  making: Record<string, Making | undefined>;
  start: () => void;
  load: () => Promise<void>;
  request: (kind: MediaKind, fromPicture: boolean) => Promise<MediaRequest | null>;
  begin: (key: string, kind: MediaKind, fromPicture?: boolean) => Promise<boolean>;
  change: (key: string, patch: Partial<MediaRequest>) => void;
  pick: (key: string, model: MediaModel) => void;
  end: (key: string) => void;
  settle: (key: string, last?: MediaRequest) => Promise<void>;
  continueFrom: (key: string, base: MediaBase | undefined) => void;
  loadRecent: () => Promise<void>;
  setHelper: (helper: MediaHelper) => Promise<void>;
  sent: (request: MediaRequest, fromPicture: boolean) => void;
  install: (id: string, version: string, folder: string) => Promise<boolean>;
  remove: (id: string, label: string) => Promise<void>;
}

let started = false;

function toStore(kind: MediaKind, fromPicture: boolean) {
  useUi.setState({ view: "models", modelsTab: "media" });
  toast.info(
    fromPicture
      ? `None of your models can work from an image yet`
      : `Choose a model for ${WORD[kind]}s first`,
    { description: "Install one here, or add a Gemini or OpenAI key." },
  );
}

export async function openStudio() {
  if (!useMedia.getState().overview) await useMedia.getState().load();
  const models = useMedia.getState().overview?.models ?? [];
  if (models.length === 0 && inTauri) {
    useUi.setState({ view: "models", modelsTab: "media" });
    toast.info("Choose a model for images or videos first", {
      description: "Install one here, or add a Gemini or OpenAI key.",
    });
    return;
  }
  useChats.getState().newChat(undefined, true);
  useUi.getState().setView("chat");
}

export function createWith(model: MediaModel) {
  useChats.getState().newChat(undefined, true);
  useUi.getState().setView("chat");
  const { request, orders } = useMedia.getState();
  void request(model.kind, false).then((r) => {
    if (r) useMedia.setState({ orders: { ...orders, [NEW_MEDIA]: withModel(r, model) } });
  });
}

export const useMedia = create<MediaState>()((set, get) => ({
  overview: null,
  orders: {},
  bases: {},
  recent: null,
  making: {},

  start: () => {
    if (started || !inTauri) return;
    started = true;
    void get().load();
    useChats.subscribe((s, before) => {
      if (s.providers !== before.providers || s.models !== before.models) void get().load();
    });
  },

  load: async () => {
    if (!inTauri) return;
    try {
      set({ overview: await ipc.mediaOverview() });
    } catch (e) {
      console.warn(errorMessage(e));
    }
  },

  request: async (kind, fromPicture) => {
    if (!get().overview) await get().load();
    const o = get().overview;
    return requestFor(kind, o?.models ?? [], o?.choice, fromPicture);
  },

  begin: async (key, kind, fromPicture = false) => {
    const request = await get().request(kind, fromPicture);
    if (!request) {
      toStore(kind, fromPicture);
      return false;
    }
    set((s) => ({ orders: { ...s.orders, [key]: request } }));
    return true;
  },

  change: (key, patch) =>
    set((s) => {
      const now = s.orders[key];
      return now ? { orders: { ...s.orders, [key]: { ...now, ...patch } } } : {};
    }),

  pick: (key, model) =>
    set((s) => {
      const now = s.orders[key];
      return now ? { orders: { ...s.orders, [key]: withModel(now, model) } } : {};
    }),

  end: (key) => set((s) => ({ orders: { ...s.orders, [key]: undefined } })),

  settle: async (key, last) => {
    const known = last && get().overview?.models.some((m) => sameMedia(m, last));
    const request =
      (known ? last : null) ??
      (await get().request(last?.kind ?? "image", false)) ??
      (await get().request("video", false));
    if (request && !get().orders[key]) set((s) => ({ orders: { ...s.orders, [key]: request } }));
  },

  continueFrom: (key, base) => set((s) => ({ bases: { ...s.bases, [key]: base } })),

  loadRecent: async () => {
    if (!inTauri) return;
    try {
      set({ recent: await ipc.mediaRecent() });
    } catch (e) {
      console.warn(errorMessage(e));
    }
  },

  setHelper: async (helper) => {
    try {
      await ipc.mediaSetHelper(helper);
    } catch (e) {
      toast.error(errorMessage(e));
    }
    await get().load();
  },

  sent: (request, fromPicture) =>
    set((s) =>
      s.overview
        ? {
            overview: {
              ...s.overview,
              choice: { ...s.overview.choice, [slotFor(request.kind, fromPicture)]: request },
            },
          }
        : {},
    ),

  install: async (id, version, folder) => {
    try {
      await ipc.mediaInstall(id, version, folder);
      return true;
    } catch (e) {
      toast.error(errorMessage(e));
      return false;
    }
  },

  remove: async (id, label) => {
    try {
      await ipc.mediaRemove(id);
      toast.success(`Removed ${label}`);
    } catch (e) {
      toast.error(errorMessage(e));
    }
    await get().load();
  },
}));

export const useMediaModel = (r: Pick<MediaRequest, "providerId" | "modelId"> | undefined) =>
  useMedia((s) => s.overview?.models.find((m) => sameMedia(m, r)));
