import { useCalm } from "@/hooks/useCalm";
import { ipc } from "@/lib/ipc";
import type { ChangedFile } from "@/lib/types";
import { useChats } from "@/stores/chats";

const PAUSE_MS = 1500;

export function useChangeCount(chatId: string | undefined): string {
  const n = useChats((s) => (chatId ? (s.changes[chatId] ?? 0) : 0));
  const calm = useCalm(n, PAUSE_MS);
  return `${chatId} ${calm}`;
}

let last: { key: string; list: Promise<ChangedFile[]> } | undefined;

export function changedFiles(chatId: string, key: string): Promise<ChangedFile[]> {
  if (last?.key === key) return last.list;
  const list = ipc.listChanges(chatId);
  const mine = { key, list };
  last = mine;
  list.catch(() => {
    if (last === mine) last = undefined;
  });
  return list;
}

export const forgetChangedFiles = () => {
  last = undefined;
};
