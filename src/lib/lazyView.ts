import { type ComponentType, lazy } from "react";

const loaders: (() => Promise<unknown>)[] = [];

type View<T> = T extends (props: infer P) => unknown ? ComponentType<P> : never;

export function lazyView<M, K extends keyof M>(load: () => Promise<M>, name: K) {
  loaders.push(load);
  return lazy<View<M[K]>>(() => load().then((m) => ({ default: m[name] as View<M[K]> })));
}

export function preloadViews(delayMs = 1200) {
  const queue = [...loaders];
  const next = () => {
    const load = queue.shift();
    if (!load) return;
    load()
      .catch(() => {})
      .finally(() => setTimeout(next, 60));
  };
  const timer = setTimeout(next, delayMs);
  return () => {
    clearTimeout(timer);
    queue.length = 0;
  };
}
