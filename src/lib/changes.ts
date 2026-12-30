import { useCalm } from "@/hooks/useCalm";
import { ipc } from "@/lib/ipc";
import type { ChangedFile } from "@/lib/types";
import { useChats } from "@/stores/chats";

const PAUSE_MS = 1500;

export function useChangeCount(chatId: string | undefined): string {
  const n = useChats((s) => (chatId ? (s.changes[chatId] ?? 0) : 0));
  const calm = useCalm(n, PAUSE_MS);
  const live = useChats((s) => s.chats.find((c) => c.id === chatId)?.status === "running");
  const turns = useChats((s) => (chatId ? (s.messages[chatId]?.length ?? 0) : 0));
  return `${chatId} ${calm} ${turns} ${live}`;
}

const MOST = 8;
const known = new Map<string, Promise<ChangedFile[]>>();

export function changedFiles(chatId: string, key: string): Promise<ChangedFile[]> {
  const old = known.get(key);
  if (old) return old;
  const list = ipc.listChanges(chatId);
  known.set(key, list);
  if (known.size > MOST) known.delete(known.keys().next().value as string);
  list.catch(() => known.delete(key));
  return list;
}

export const forgetChangedFiles = () => known.clear();
