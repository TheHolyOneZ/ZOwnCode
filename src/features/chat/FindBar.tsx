import { ChevronDown, ChevronUp, X } from "lucide-react";
import { type RefObject, useCallback, useEffect, useRef, useState } from "react";
import { Tip } from "@/components/ui/tooltip";
import { findIn, type Piece } from "@/lib/find";
import { leaveEnd } from "./RequestBar";

const BLOCK = "p,li,pre,td,th,h1,h2,h3,h4,h5,h6,blockquote,button,figure,div";
const ALL = "zown-find";
const NOW = "zown-find-now";

export const wantsAll = (query: string | null) => (query ?? "").trim().length > 1;

export function requestFind(text = "") {
  window.dispatchEvent(new CustomEvent("zown:find", { detail: text }));
}

function rangesFor(root: HTMLElement, query: string): Range[] {
  const nodes: Text[] = [];
  const pieces: Piece[] = [];
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
    acceptNode: (n) => {
      const el = n.parentElement;
      if (!n.nodeValue || !el || el.closest("[aria-hidden=true],.sr-only,textarea"))
        return NodeFilter.FILTER_REJECT;
      return NodeFilter.FILTER_ACCEPT;
    },
  });
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    nodes.push(n as Text);
    pieces.push({ text: n.nodeValue ?? "", block: n.parentElement?.closest(BLOCK) });
  }
  return findIn(pieces, query).map(({ from, to }) => {
    const r = document.createRange();
    r.setStart(nodes[from[0]], from[1]);
    r.setEnd(nodes[to[0]], to[1]);
    return r;
  });
}

function paint(all: Range[], now: Range | undefined) {
  if (!("highlights" in CSS)) return;
  if (all.length === 0) {
    CSS.highlights.delete(ALL);
    CSS.highlights.delete(NOW);
    return;
  }
  CSS.highlights.set(ALL, new Highlight(...all));
  if (now) {
    const top = new Highlight(now);
    top.priority = 1;
    CSS.highlights.set(NOW, top);
  }
}

export function FindBar({
  query,
  onQuery,
  scroller,
  onClose,
}: {
  query: string;
  onQuery: (query: string) => void;
  scroller: RefObject<HTMLElement | null>;
  onClose: () => void;
}) {
  const [at, setAt] = useState(0);
  const [count, setCount] = useState(0);
  const ranges = useRef<Range[]>([]);
  const index = useRef(0);
  const input = useRef<HTMLInputElement>(null);

  const show = useCallback(
    (i: number) => {
      const list = ranges.current;
      const el = scroller.current;
      const range = list[i];
      index.current = i;
      setAt(i);
      paint(list, range);
      if (!range || !el) return;
      const box = range.getBoundingClientRect();
      const view = el.getBoundingClientRect();
      if (box.top < view.top + 60 || box.bottom > view.bottom - 40) leaveEnd();
      el.scrollTo({ top: el.scrollTop + box.top - view.top - view.height / 3 });
    },
    [scroller],
  );

  useEffect(() => {
    const el = scroller.current;
    if (!el) return;
    const q = query.trim();
    const look = (fresh: boolean) => {
      ranges.current = q ? rangesFor(el, q) : [];
      const list = ranges.current;
      setCount(list.length);
      if (!fresh) {
        const i = Math.min(index.current, Math.max(0, list.length - 1));
        index.current = i;
        setAt(i);
        paint(list, list[i]);
        return;
      }
      const top = el.getBoundingClientRect().top;
      const next = list.findIndex((r) => r.getBoundingClientRect().top >= top);
      show(next >= 0 ? next : Math.max(0, list.length - 1));
    };
    const first = setTimeout(() => look(true), 120);
    let later: ReturnType<typeof setTimeout> | undefined;
    const changes = new MutationObserver(() => {
      clearTimeout(later);
      later = setTimeout(() => look(false), 250);
    });
    changes.observe(el, { childList: true, subtree: true, characterData: true });
    return () => {
      clearTimeout(first);
      clearTimeout(later);
      changes.disconnect();
    };
  }, [query, scroller, show]);

  useEffect(() => {
    input.current?.select();
    const again = () => input.current?.select();
    window.addEventListener("zown:find", again);
    return () => {
      window.removeEventListener("zown:find", again);
      paint([], undefined);
    };
  }, []);

  const step = (by: number) => {
    const n = ranges.current.length;
    if (n) show((index.current + by + n) % n);
  };

  return (
    <search className="glass-strong absolute top-2 right-3 z-20 flex h-9 w-[min(340px,calc(100%-24px))] items-center gap-0.5 rounded-ctl pr-1 pl-3">
      <input
        ref={input}
        autoFocus
        value={query}
        onChange={(e) => onQuery(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            step(e.shiftKey ? -1 : 1);
          } else if (e.key === "Escape") {
            e.preventDefault();
            e.stopPropagation();
            onClose();
          }
        }}
        aria-label="Find in this chat"
        placeholder="Find in this chat"
        className="h-full min-w-0 flex-1 bg-transparent text-ui text-fg outline-none placeholder:text-fg-4"
      />
      <span role="status" className="shrink-0 px-1.5 text-2xs text-fg-3 tabular-nums">
        {query.trim() && (count > 0 ? `${at + 1} of ${count}` : "Not found")}
      </span>
      <Turn label="Previous" keys={["Shift", "↵"]} icon={ChevronUp} onClick={() => step(-1)} />
      <Turn label="Next" keys={["↵"]} icon={ChevronDown} onClick={() => step(1)} />
      <Turn label="Close" keys={["Esc"]} icon={X} onClick={onClose} />
    </search>
  );
}

function Turn({
  label,
  keys,
  icon: Icon,
  onClick,
}: {
  label: string;
  keys: string[];
  icon: typeof X;
  onClick: () => void;
}) {
  return (
    <Tip label={label} keys={keys}>
      <button
        type="button"
        aria-label={label}
        onClick={onClick}
        className="grid size-7 shrink-0 place-items-center rounded-[5px] text-fg-3 transition-colors hover:bg-glass-2 hover:text-fg"
      >
        <Icon className="size-4" strokeWidth={1.8} />
      </button>
    </Tip>
  );
}
