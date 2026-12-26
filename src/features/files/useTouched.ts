import { useEffect, useMemo, useState } from "react";
import { changedFiles, useChangeCount } from "@/lib/changes";
import { inTauri } from "@/lib/platform";
import type { ChangedFile } from "@/lib/types";

export type Touched = Map<string, ChangedFile["status"]>;

export function useTouched(chatId: string | undefined): Touched {
  const bump = useChangeCount(chatId);
  const [files, setFiles] = useState<ChangedFile[]>([]);
  useEffect(() => {
    if (!chatId || !inTauri) {
      setFiles([]);
      return;
    }
    let gone = false;
    const timer = setTimeout(() => {
      changedFiles(chatId, bump)
        .then((list) => !gone && setFiles(list))
        .catch(() => {});
    }, 60);
    return () => {
      gone = true;
      clearTimeout(timer);
    };
  }, [chatId, bump]);
  return useMemo(() => new Map(files.map((f) => [f.path, f.status])), [files]);
}
