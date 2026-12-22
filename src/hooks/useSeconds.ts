import { useCallback, useSyncExternalStore } from "react";

const listeners = new Set<() => void>();
let timer: ReturnType<typeof setInterval> | undefined;

function subscribe(fn: () => void) {
  listeners.add(fn);
  timer ??= setInterval(() => {
    if (document.visibilityState === "visible") for (const l of listeners) l();
  }, 250);
  return () => {
    listeners.delete(fn);
    if (listeners.size > 0) return;
    clearInterval(timer);
    timer = undefined;
  };
}

const never = () => () => {};

export function useSeconds(since: number | undefined, every = 1): number {
  const read = useCallback(
    () => (since === undefined ? 0 : Math.floor((Date.now() - since) / (every * 1000)) * every),
    [since, every],
  );
  return useSyncExternalStore(since === undefined ? never : subscribe, read);
}

export function useMinute(): number {
  return useSeconds(0, 60) * 1000;
}
