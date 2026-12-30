import { create } from "zustand";
import { persist } from "zustand/middleware";
import type { ChangedFile } from "@/lib/types";
import { keptByMain } from "@/lib/windows";

interface Seen {
  parts: string[];
  whole?: string;
}

interface Reviewed {
  byChat: Record<string, Record<string, Seen>>;
  keep: (chatId: string, path: string, parts: string[], whole?: string) => void;
  again: (chatId: string, path: string, part: string) => void;
}

const MOST_CHATS = 60;
export const stampOf = (f: Pick<ChangedFile, "added" | "removed" | "status">) =>
  `${f.status} ${f.added} ${f.removed}`;

export const useReviewed = create<Reviewed>()(
  persist(
    (set) => ({
      byChat: {},
      keep: (chatId, path, parts, whole) =>
        set((s) => {
          const mine = s.byChat[chatId] ?? {};
          const { [chatId]: _, ...rest } = s.byChat;
          const others = Object.entries(rest).slice(-(MOST_CHATS - 1));
          return {
            byChat: {
              ...Object.fromEntries(others),
              [chatId]: { ...mine, [path]: { parts: [...new Set(parts)], whole } },
            },
          };
        }),
      again: (chatId, path, part) =>
        set((s) => {
          const mine = s.byChat[chatId] ?? {};
          const parts = (mine[path]?.parts ?? []).filter((p) => p !== part);
          return { byChat: { ...s.byChat, [chatId]: { ...mine, [path]: { parts } } } };
        }),
    }),
    { name: "zowncode.reviewed", storage: keptByMain() },
  ),
);

export const isKept = (seen: Seen | undefined, f: ChangedFile) => seen?.whole === stampOf(f);
