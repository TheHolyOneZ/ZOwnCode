import type { CodeHighlighterPlugin } from "@streamdown/code";
import { whenIdle } from "./idle";
import { codeThemes } from "./shikiTheme";
import type { Options, Result } from "./tokens";

export { codeThemes };

export type Job = Omit<Options, "themes"> & { id: number };
export interface Answer {
  id: number;
  result?: Result;
}

type Done = (result: Result) => void;

const MOST_ROWS = 60_000;
const HANGS_MS = 10_000;

export function createShelf(most = MOST_ROWS) {
  const kept = new Map<string, Result>();
  let rows = 0;
  return {
    get(key: string) {
      const found = kept.get(key);
      if (found) {
        kept.delete(key);
        kept.set(key, found);
      }
      return found;
    },
    put(key: string, result: Result) {
      if (kept.has(key)) return;
      kept.set(key, result);
      rows += result.tokens.length;
      for (const [old, r] of kept) {
        if (rows <= most || kept.size === 1) break;
        kept.delete(old);
        rows -= r.tokens.length;
      }
    },
  };
}

interface Waiting {
  options: Options;
  done: Done[];
}

const shelf = createShelf();
const keyOf = (o: Options) => `${o.language}\n${o.code}`;

function createQueue() {
  const waiting = new Map<string, Waiting>();
  let worker: Worker | undefined;
  let broken = typeof Worker === "undefined";
  let at: { id: number; key: string; job: Waiting } | undefined;
  let ids = 0;
  let answered = false;
  let watch: ReturnType<typeof setTimeout> | undefined;

  const finish = (job: Waiting, key: string, result: Result | undefined) => {
    if (!result) return;
    if (!job.options.isIncomplete) shelf.put(key, result);
    for (const done of job.done) done(result);
  };
  const alone = (key: string, job: Waiting) => {
    const { code, language, isIncomplete } = job.options;
    const run = () =>
      import("./highlighter")
        .then((m) => m.colour({ code, language, isIncomplete }))
        .then((r) => finish(job, key, r))
        .catch((e) => console.warn("code stays without colours", e));
    whenIdle(() => void run());
  };
  const giveUp = () => {
    broken = true;
    clearTimeout(watch);
    worker?.terminate();
    worker = undefined;
    if (at) alone(at.key, at.job);
    at = undefined;
    for (const [key, job] of waiting) alone(key, job);
    waiting.clear();
  };
  const skip = () => {
    if (!answered) return giveUp();
    worker?.terminate();
    worker = undefined;
    at = undefined;
    next();
  };
  const start = () => {
    const w = new Worker(new URL("./highlight.worker.ts", import.meta.url), { type: "module" });
    w.onmessage = ({ data }: MessageEvent<Answer>) => {
      if (at?.id !== data.id) return;
      answered = true;
      const { key, job } = at;
      clearTimeout(watch);
      at = undefined;
      next();
      finish(job, key, data.result);
    };
    w.onerror = giveUp;
    return w;
  };
  const next = () => {
    if (at) return;
    const [first] = waiting;
    if (!first) return;
    const [key, job] = first;
    waiting.delete(key);
    if (broken) return alone(key, job);
    try {
      worker ??= start();
      at = { id: ++ids, key, job };
      const { code, language, isIncomplete } = job.options;
      worker.postMessage({ id: at.id, code, language, isIncomplete } satisfies Job);
      watch = setTimeout(skip, HANGS_MS);
    } catch {
      giveUp();
    }
  };
  return (options: Options, done: Done) => {
    const key = keyOf(options);
    if (options.isIncomplete)
      for (const [old, job] of waiting)
        if (job.options.isIncomplete && key.startsWith(old)) waiting.delete(old);
    const same = waiting.get(key) ?? (at?.key === key ? at.job : undefined);
    if (same) same.done.push(done);
    else waiting.set(key, { options, done: [done] });
    next();
  };
}

const ask = createQueue();

export const codePlugin: CodeHighlighterPlugin = {
  name: "shiki",
  type: "code-highlighter",
  supportsLanguage: () => true,
  getSupportedLanguages: () => [],
  getThemes: () => codeThemes,
  highlight(options, callback) {
    const found = shelf.get(keyOf(options));
    if (found) return found;
    ask(options, (result) => callback?.(result));
    return null;
  },
};
