import { useEffect, useMemo, useState } from "react";
import { ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { ChangedFile } from "@/lib/types";
import { useChats } from "@/stores/chats";

export type Touched = Map<string, ChangedFile["status"]>;

export function useTouched(chatId: string | undefined): Touched {
  const bump = useChats((s) => (chatId ? (s.changes[chatId] ?? 0) : 0));
  const [files, setFiles] = useState<ChangedFile[]>([]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: look again when files change
  useEffect(() => {
    if (!chatId || !inTauri) {
      setFiles([]);
      return;
    }
    let gone = false;
    const timer = setTimeout(() => {
      ipc
        .listChanges(chatId)
        .then((list) => !gone && setFiles(list))
        .catch(() => {});
    }, 250);
    return () => {
      gone = true;
      clearTimeout(timer);
    };
  }, [chatId, bump]);
  return useMemo(() => new Map(files.map((f) => [f.path, f.status])), [files]);
}
