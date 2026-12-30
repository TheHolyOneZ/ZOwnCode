import { create } from "zustand";
import { createJSONStorage, persist } from "zustand/middleware";
import { slowStorage } from "@/lib/slowStorage";
import type { FileInput, ImageInput, MediaBase, MediaRequest } from "@/lib/types";
import { IS_MAIN, onlyMainSaves } from "@/lib/windows";

export interface Queued {
  id: string;
  text: string;
  images: ImageInput[];
  files: FileInput[];
  create?: MediaRequest;
  base?: MediaBase;
  late?: boolean;
}

export interface DraftsState {
  text: Record<string, string>;
  queue: Record<string, Queued[]>;
  held: Record<string, boolean>;
  setText: (key: string, text: string) => void;
  add: (chatId: string, item: Omit<Queued, "id">) => Queued;
  setLate: (chatId: string, id: string, late: boolean) => void;
  putBack: (chatId: string, item: Queued) => void;
  take: (chatId: string, id?: string) => Queued | undefined;
  first: (chatId: string, id: string) => void;
  hold: (chatId: string, on: boolean) => void;
  replace: (queue: Record<string, Queued[]>, held: string[]) => void;
  forget: (chatIds: string[]) => void;
}

export const NEW_CHAT = "new";
export const NEW_MEDIA = "new-media";

const without = <T>(map: Record<string, T>, keys: string[]) =>
  Object.fromEntries(Object.entries(map).filter(([k]) => !keys.includes(k)));

const withQueue = (s: DraftsState, chatId: string, list: Queued[]): Partial<DraftsState> =>
  list.length > 0
    ? { queue: { ...s.queue, [chatId]: list } }
    : { queue: without(s.queue, [chatId]), held: without(s.held, [chatId]) };

export const useDrafts = create<DraftsState>()(
  persist(
    (set, get) => ({
      text: {},
      queue: {},
      held: {},
      setText: (key, text) =>
        set((s) => ({ text: text ? { ...s.text, [key]: text } : without(s.text, [key]) })),
      add: (chatId, item) => {
        const queued = { ...item, id: `${Date.now()}-${Math.random().toString(36).slice(2, 8)}` };
        set((s) => withQueue(s, chatId, [...(s.queue[chatId] ?? []), queued]));
        return queued;
      },
      setLate: (chatId, id, late) =>
        set((s) =>
          withQueue(
            s,
            chatId,
            (s.queue[chatId] ?? []).map((q) => (q.id === id ? { ...q, late } : q)),
          ),
        ),
      putBack: (chatId, item) =>
        set((s) => withQueue(s, chatId, [item, ...(s.queue[chatId] ?? [])])),
      take: (chatId, id) => {
        const list = get().queue[chatId] ?? [];
        const item = id ? list.find((q) => q.id === id) : list[0];
        if (!item) return undefined;
        set((s) =>
          withQueue(
            s,
            chatId,
            list.filter((q) => q !== item),
          ),
        );
        return item;
      },
      first: (chatId, id) =>
        set((s) => {
          const list = s.queue[chatId] ?? [];
          const item = list.find((q) => q.id === id);
          return item ? withQueue(s, chatId, [item, ...list.filter((q) => q !== item)]) : {};
        }),
      hold: (chatId, on) =>
        set((s) => ({
          held: on && s.queue[chatId] ? { ...s.held, [chatId]: true } : without(s.held, [chatId]),
        })),
      replace: (queue, held) =>
        set((s) => {
          const ids = Object.keys(queue);
          const full = ids.filter((id) => queue[id].length > 0);
          return {
            queue: {
              ...without(s.queue, ids),
              ...Object.fromEntries(full.map((id) => [id, queue[id]])),
            },
            held: {
              ...without(s.held, ids),
              ...Object.fromEntries(full.filter((id) => held.includes(id)).map((id) => [id, true])),
            },
          };
        }),
      forget: (chatIds) =>
        set((s) => ({
          text: without(s.text, chatIds),
          queue: without(s.queue, chatIds),
          held: without(s.held, chatIds),
        })),
    }),
    {
      name: "zowncode.drafts",
      version: 1,
      storage: createJSONStorage(() => onlyMainSaves(() => slowStorage(() => window.localStorage))),
      merge: (saved, now) => ({
        ...now,
        ...(saved as Partial<DraftsState>),
        ...(!IS_MAIN && { queue: {}, held: {} }),
      }),
      partialize: (s) => {
        const queue: Record<string, Queued[]> = {};
        for (const [id, list] of Object.entries(s.queue)) {
          const kept = list.filter((q) => q.images.length === 0 && q.files.length === 0);
          if (kept.length > 0) queue[id] = kept;
        }
        return {
          text: s.text,
          queue,
          held: Object.fromEntries(Object.keys(queue).map((id) => [id, true])),
        };
      },
    },
  ),
);
