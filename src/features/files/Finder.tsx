import { CaseSensitive, Regex, Search, X } from "lucide-react";
import { type RefObject, useEffect, useState } from "react";
import { Tip } from "@/components/ui/tooltip";
import { cn } from "@/lib/cn";
import { errorMessage, fileIpc } from "@/lib/ipc";
import { join, nameOf } from "@/lib/paths";
import { inTauri } from "@/lib/platform";
import type { FileHits, TextSearch } from "@/lib/types";
import { openAndShow } from "@/stores/files";
import { FileGlyph } from "./FileGlyph";

export function FinderBox({
  box,
  query,
  onQuery,
}: {
  box: RefObject<HTMLInputElement | null>;
  query: string;
  onQuery: (q: string) => void;
}) {
  return (
    <div className="well mx-2 mb-1.5 flex h-7 shrink-0 items-center gap-1.5 rounded-ctl pr-1 pl-2 focus-within:shadow-[inset_0_0_0_1px_var(--iris)]">
      <Search className="size-3.5 shrink-0 text-fg-4" strokeWidth={1.8} />
      <input
        ref={box}
        value={query}
        spellCheck={false}
        aria-label="Search names and text in this folder"
        placeholder="Search names and text"
        onChange={(e) => onQuery(e.target.value)}
        onKeyDown={(e) => {
          if (e.key !== "Escape") return;
          e.stopPropagation();
          if (query) onQuery("");
          else e.currentTarget.blur();
        }}
        className="min-w-0 flex-1 bg-transparent text-[12.5px] text-fg outline-none placeholder:text-fg-4"
      />
      {query && (
        <button
          type="button"
          aria-label="Clear the search"
          onClick={() => onQuery("")}
          className="grid size-5 place-items-center rounded-[4px] text-fg-4 hover:text-fg"
        >
          <X className="size-3" strokeWidth={2} />
        </button>
      )}
    </div>
  );
}

const NOTHING: TextSearch = { files: [], total: 0, cut: false };

export function Found({ root, query, version }: { root: string; query: string; version: string }) {
  const [names, setNames] = useState<string[]>([]);
  const [found, setFound] = useState<TextSearch>(NOTHING);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(true);
  const [match, setMatch] = useState(false);
  const [pattern, setPattern] = useState(false);
  const q = query.trim();

  // biome-ignore lint/correctness/useExhaustiveDependencies: version asks for a fresh look
  useEffect(() => {
    if (!inTauri) return setBusy(false);
    let gone = false;
    setBusy(true);
    const timer = setTimeout(async () => {
      const text = q.length >= 2 ? fileIpc.search(root, q, { case: match, pattern }) : NOTHING;
      const [files, hits] = await Promise.allSettled([fileIpc.find(root, q), text]);
      if (gone) return;
      setNames(files.status === "fulfilled" ? files.value.slice(0, 12) : []);
      setFound(hits.status === "fulfilled" ? hits.value : NOTHING);
      setError(hits.status === "rejected" ? errorMessage(hits.reason) : "");
      setBusy(false);
    }, 160);
    return () => {
      gone = true;
      clearTimeout(timer);
    };
  }, [root, q, match, pattern, version]);

  const open = (path: string, line?: number) => void openAndShow(path, line);
  const none = !busy && names.length === 0 && found.files.length === 0 && !error;
  return (
    <div className="pb-2 text-[12.5px]">
      {names.length > 0 && (
        <>
          <p className="px-2 pt-1 pb-0.5 text-2xs text-fg-4">Files</p>
          {names.map((n) => (
            <button
              key={n}
              type="button"
              onClick={() => open(join(root, n))}
              title={n}
              className="flex h-[26px] w-full items-center gap-1.5 rounded-[5px] px-2 text-left text-fg-2 hover:bg-glass"
            >
              <FileGlyph name={nameOf(n)} />
              <span className="shrink-0 text-fg">{nameOf(n)}</span>
              <span className="min-w-0 truncate text-2xs text-fg-4">
                {n.slice(0, -nameOf(n).length - 1)}
              </span>
            </button>
          ))}
        </>
      )}
      <div className="flex h-7 items-center gap-0.5 pt-1 pr-1 pl-2 text-2xs text-fg-4">
        <span className="min-w-0 flex-1 truncate">
          {error ||
            (busy
              ? "Searching"
              : q.length < 2
                ? "Type one more letter to search the text"
                : found.total > 0
                  ? `${found.total}${found.cut ? "+" : ""} in ${found.files.length} ${found.files.length === 1 ? "file" : "files"}`
                  : none
                    ? "Nothing found"
                    : "Not found in any text")}
        </span>
        <Option on={match} label="Match upper and lower case" onClick={() => setMatch((v) => !v)}>
          <CaseSensitive />
        </Option>
        <Option on={pattern} label="Search for a pattern" onClick={() => setPattern((v) => !v)}>
          <Regex />
        </Option>
      </div>
      {found.files.map((f) => (
        <Hits key={f.path} file={f} onOpen={open} />
      ))}
    </div>
  );
}

function Option({
  on,
  label,
  onClick,
  children,
}: {
  on: boolean;
  label: string;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <Tip label={label}>
      <button
        type="button"
        aria-label={label}
        aria-pressed={on}
        onClick={onClick}
        className={cn(
          "grid size-5 place-items-center rounded-[4px] transition-colors [&_svg]:size-3.5",
          on ? "bg-iris/18 text-iris" : "text-fg-4 hover:bg-glass-2 hover:text-fg",
        )}
      >
        {children}
      </button>
    </Tip>
  );
}

function Hits({ file, onOpen }: { file: FileHits; onOpen: (p: string, line?: number) => void }) {
  return (
    <div className="pt-1">
      <button
        type="button"
        onClick={() => onOpen(file.path)}
        title={file.name}
        className="flex h-6 w-full items-center gap-1.5 rounded-[5px] px-2 text-left hover:bg-glass"
      >
        <FileGlyph name={nameOf(file.name)} />
        <span className="min-w-0 truncate text-fg-2">{file.name}</span>
        <span className="ml-auto shrink-0 text-2xs text-fg-4 tabular-nums">{file.hits.length}</span>
      </button>
      {file.hits.map((h) => (
        <button
          key={h.line}
          type="button"
          onClick={() => onOpen(file.path, h.line)}
          className="flex h-[22px] w-full items-center gap-2 rounded-[5px] pr-2 pl-[18px] text-left font-mono text-[11.5px] text-fg-3 hover:bg-glass hover:text-fg-2"
        >
          <span className="w-7 shrink-0 text-right text-fg-4 tabular-nums">{h.line}</span>
          <span className="truncate whitespace-pre">
            {h.text.slice(0, h.from)}
            <mark className="rounded-[2px] bg-iris/28 text-fg">{h.text.slice(h.from, h.to)}</mark>
            {h.text.slice(h.to)}
          </span>
        </button>
      ))}
    </div>
  );
}
