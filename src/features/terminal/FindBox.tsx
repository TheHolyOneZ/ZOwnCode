import type { ISearchDecorationOptions, SearchAddon } from "@xterm/addon-search";
import { ArrowDown, ArrowUp, CaseSensitive, Regex, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { cn } from "@/lib/cn";

const button =
  "grid size-6 shrink-0 place-items-center rounded-[4px] text-fg-4 transition-colors hover:bg-glass-2 hover:text-fg [&_svg]:size-3.5";

export function FindBox({
  start,
  search,
  colours,
  onClose,
}: {
  start: string;
  search: () => SearchAddon | undefined;
  colours: ISearchDecorationOptions;
  onClose: () => void;
}) {
  const [query, setQuery] = useState(start);
  const [exact, setExact] = useState(false);
  const [pattern, setPattern] = useState(false);
  const [found, setFound] = useState<{ at: number; of: number } | null>(null);
  const input = useRef<HTMLInputElement>(null);

  // biome-ignore lint/correctness/useExhaustiveDependencies: the terminal stays the same while this is open
  useEffect(() => {
    input.current?.focus();
    input.current?.select();
    const on = search()?.onDidChangeResults((r) =>
      setFound({ at: r.resultIndex + 1, of: r.resultCount }),
    );
    return () => on?.dispose();
  }, []);

  const go = (way: 1 | -1, incremental = false) => {
    const s = search();
    if (!s || !query) return;
    const options = { caseSensitive: exact, regex: pattern, decorations: colours, incremental };
    try {
      if (way > 0) s.findNext(query, options);
      else s.findPrevious(query, options);
    } catch {
      setFound({ at: 0, of: 0 });
    }
  };

  // biome-ignore lint/correctness/useExhaustiveDependencies: search again whenever the question changes
  useEffect(() => {
    if (query) go(-1, true);
    else {
      search()?.clearDecorations();
      setFound(null);
    }
  }, [query, exact, pattern]);

  return (
    <search className="absolute top-2 right-3 z-20 flex h-9 w-[min(340px,calc(100%-24px))] items-center gap-0.5 rounded-card bg-float pr-1.5 pl-2.5 shadow-pop">
      <input
        ref={input}
        value={query}
        spellCheck={false}
        aria-label="Find in this terminal"
        placeholder="Find"
        onChange={(e) => setQuery(e.target.value)}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === "Enter") go(e.shiftKey ? 1 : -1);
          if (e.key === "Escape") {
            e.preventDefault();
            onClose();
          }
        }}
        className="min-w-0 flex-1 bg-transparent text-[12.5px] text-fg outline-none placeholder:text-fg-4"
      />
      {query && found && (
        <span
          className={cn(
            "shrink-0 px-1 text-2xs tabular-nums",
            found.of > 0 ? "text-fg-3" : "text-rose",
          )}
        >
          {found.of > 0 ? (found.at > 0 ? `${found.at} of ${found.of}` : found.of) : "Nothing"}
        </span>
      )}
      <button
        type="button"
        aria-label="Match case"
        aria-pressed={exact}
        title="Match case"
        onClick={() => setExact(!exact)}
        className={cn(button, exact && "bg-glass-2 text-iris")}
      >
        <CaseSensitive />
      </button>
      <button
        type="button"
        aria-label="Regular expression"
        aria-pressed={pattern}
        title="Regular expression"
        onClick={() => setPattern(!pattern)}
        className={cn(button, pattern && "bg-glass-2 text-iris")}
      >
        <Regex />
      </button>
      <button
        type="button"
        aria-label="Older match"
        title="Older (Enter)"
        onClick={() => go(-1)}
        className={button}
      >
        <ArrowUp />
      </button>
      <button
        type="button"
        aria-label="Newer match"
        title="Newer (Shift+Enter)"
        onClick={() => go(1)}
        className={button}
      >
        <ArrowDown />
      </button>
      <button type="button" aria-label="Close" onClick={onClose} className={button}>
        <X />
      </button>
    </search>
  );
}
