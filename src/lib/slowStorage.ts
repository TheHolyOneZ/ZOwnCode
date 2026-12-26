import type { StateStorage } from "zustand/middleware";

export function slowStorage(store: () => Storage, ms = 400): StateStorage & { flush: () => void } {
  const waiting = new Map<string, string>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  const flush = () => {
    clearTimeout(timer);
    timer = undefined;
    for (const [name, value] of waiting) store().setItem(name, value);
    waiting.clear();
  };
  if (typeof window !== "undefined" && typeof document !== "undefined") {
    window.addEventListener("pagehide", flush);
    window.addEventListener("beforeunload", flush);
    window.addEventListener("blur", flush);
    document.addEventListener("visibilitychange", flush);
  }
  return {
    getItem: (name) => waiting.get(name) ?? store().getItem(name),
    setItem: (name, value) => {
      waiting.set(name, value);
      timer ??= setTimeout(flush, ms);
    },
    removeItem: (name) => {
      waiting.delete(name);
      store().removeItem(name);
    },
    flush,
  };
}
