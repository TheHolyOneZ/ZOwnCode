import { useEffect } from "react";
import { create } from "zustand";
import { ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { OwnCommand } from "@/lib/types";

const NONE: OwnCommand[] = [];

const useStore = create<{ found: Record<string, OwnCommand[]> }>()(() => ({ found: {} }));

export function useOwnCommands(
  providerId: string | undefined,
  projectIds: string[],
  open: boolean,
): OwnCommand[] {
  const key = `${providerId ?? ""} ${projectIds.join(",")}`;
  const list = useStore((s) => s.found[key]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: key stands in for projectIds
  useEffect(() => {
    if (!inTauri || !providerId || (!open && useStore.getState().found[key])) return;
    ipc
      .ownCommands(providerId, projectIds)
      .then((found) => useStore.setState((s) => ({ found: { ...s.found, [key]: found } })))
      .catch(() => {});
  }, [key, open]);
  return list ?? NONE;
}
