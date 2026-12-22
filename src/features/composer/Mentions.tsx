import type { LucideIcon } from "lucide-react";
import { AnimatePresence } from "motion/react";
import * as mo from "motion/react-m";
import { useEffect, useRef, useState } from "react";
import { cn } from "@/lib/cn";
import { ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";

const MENTION_AT_CARET = /(?:^|\s)@([\w./\\-]*)$/;

export interface MentionQuery {
  query: string;
  start: number;
  end: number;
}

export function mentionAt(text: string, caret: number): MentionQuery | null {
  const m = MENTION_AT_CARET.exec(text.slice(0, caret));
  if (!m) return null;
  return { query: m[1], start: caret - m[1].length - 1, end: caret };
}

export function insertMention(text: string, q: MentionQuery, path: string) {
  const before = text.slice(0, q.start);
  const after = text.slice(q.end).replace(/^\S*/, "");
  const token = `@${path} `;
  return { text: before + token + after.replace(/^ /, ""), caret: before.length + token.length };
}

export function useFileSearch(projectIds: string[], q: MentionQuery | null, chatId?: string) {
  const [results, setResults] = useState<string[]>([]);
  const seq = useRef(0);
  const query = q?.query;
  const key = projectIds.join(",");

  // biome-ignore lint/correctness/useExhaustiveDependencies: key stands in for projectIds
  useEffect(() => {
    if (query === undefined || projectIds.length === 0) {
      setResults([]);
      return;
    }
    if (!inTauri) return;
    const id = ++seq.current;
    const t = setTimeout(() => {
      ipc
        .searchFiles(projectIds, query, chatId)
        .then((r) => id === seq.current && setResults(r))
        .catch(() => id === seq.current && setResults([]));
    }, 60);
    return () => clearTimeout(t);
  }, [query, key, chatId]);

  return results;
}

export interface SuggestItem {
  value: string;
  label: string;
  detail?: string;
  icon?: LucideIcon;
}

export function slashAt(text: string, caret: number): MentionQuery | null {
  if (!text.startsWith("/")) return null;
  const head = text.slice(0, caret);
  if (/\s/.test(head)) return null;
  return { query: head.slice(1), start: 0, end: caret };
}

export function insertSlash(text: string, name: string) {
  const rest = text.replace(/^\/\S*\s?/, "");
  const token = `/${name} `;
  return { text: token + rest, caret: token.length };
}

export function SuggestMenu({
  open,
  items,
  active,
  icon: Icon,
  empty,
  below,
  onHover,
  onPick,
}: {
  below?: boolean;
  open: boolean;
  items: SuggestItem[];
  active: number;
  icon: LucideIcon;
  empty: string;
  onHover: (i: number) => void;
  onPick: (value: string) => void;
}) {
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    list.current?.querySelector(`[data-index="${active}"]`)?.scrollIntoView({ block: "nearest" });
  }, [active]);

  return (
    <AnimatePresence>
      {open && (
        <mo.div
          initial={{ opacity: 0, y: below ? -4 : 4, scale: 0.99 }}
          animate={{ opacity: 1, y: 0, scale: 1 }}
          exit={{ opacity: 0, y: below ? -4 : 4, scale: 0.99 }}
          transition={{ duration: 0.14, ease: [0.22, 1, 0.36, 1] }}
          className={cn(
            "glass-strong absolute inset-x-0 z-30 overflow-hidden rounded-card",
            below ? "top-full mt-2" : "bottom-full mb-2",
          )}
        >
          {items.length === 0 ? (
            <p className="px-3.5 py-3 text-ui text-fg-3">{empty}</p>
          ) : (
            <div ref={list} role="listbox" className="max-h-[264px] overflow-y-auto p-1">
              {items.map((it, i) => {
                const Mark = it.icon ?? Icon;
                return (
                  <button
                    key={it.value}
                    type="button"
                    role="option"
                    aria-selected={i === active}
                    data-index={i}
                    onMouseMove={() => onHover(i)}
                    onMouseDown={(e) => {
                      e.preventDefault();
                      onPick(it.value);
                    }}
                    className={cn(
                      "flex h-8 w-full items-center gap-2.5 rounded-[5px] px-2.5 text-left",
                      i === active ? "bg-glass-2 text-fg" : "text-fg-2",
                    )}
                  >
                    <Mark className="size-3.5 shrink-0 text-fg-4" strokeWidth={1.8} />
                    <span className="shrink-0 font-mono text-[12.5px]">{it.label}</span>
                    {it.detail && (
                      <span className="min-w-0 truncate text-[12px] text-fg-4">{it.detail}</span>
                    )}
                  </button>
                );
              })}
            </div>
          )}
        </mo.div>
      )}
    </AnimatePresence>
  );
}

export function requestInsert(text: string) {
  window.dispatchEvent(new CustomEvent("zown:insert", { detail: text }));
}

export function requestMention(path: string) {
  window.dispatchEvent(new CustomEvent("zown:mention", { detail: path }));
}
