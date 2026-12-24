import {
  closeSearchPanel,
  findNext,
  findPrevious,
  getSearchQuery,
  replaceAll,
  replaceNext,
  SearchQuery,
  setSearchQuery,
} from "@codemirror/search";
import type { EditorState } from "@codemirror/state";
import type { EditorView, Panel, ViewUpdate } from "@codemirror/view";
import {
  ArrowDown,
  ArrowUp,
  CaseSensitive,
  type LucideIcon,
  Regex,
  WholeWord,
  X,
} from "lucide-react";
import { createRoot } from "react-dom/client";
import { cn } from "@/lib/cn";

const MOST = 1000;

export function countOf(state: EditorState): { at: number; all: number } {
  const query = getSearchQuery(state);
  if (!query.search || !query.valid) return { at: 0, all: 0 };
  const { from, to } = state.selection.main;
  let at = 0;
  let all = 0;
  const cursor = query.getCursor(state);
  for (let m = cursor.next(); !m.done && all < MOST; m = cursor.next()) {
    all += 1;
    if (m.value.from === from && m.value.to === to) at = all;
  }
  return { at, all };
}

function Small({
  icon: Icon,
  label,
  on,
  onClick,
}: {
  icon: LucideIcon;
  label: string;
  on?: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      title={label}
      aria-label={label}
      aria-pressed={on}
      onClick={onClick}
      className={cn(
        "grid size-6 shrink-0 place-items-center rounded-[5px] transition-colors",
        on ? "bg-iris/18 text-iris" : "text-fg-3 hover:bg-glass-2 hover:text-fg",
      )}
    >
      <Icon className="size-3.5" strokeWidth={1.9} />
    </button>
  );
}

const FIELD =
  "well flex h-7 min-w-0 flex-1 items-center rounded-ctl pl-2.5 focus-within:shadow-[inset_0_0_0_1px_var(--iris)]";
const INPUT =
  "min-w-0 flex-1 bg-transparent font-mono text-[12px] text-fg outline-none placeholder:font-sans placeholder:text-fg-4";

function SearchBar({ view, state }: { view: EditorView; state: EditorState }) {
  const query = getSearchQuery(state);
  const { at, all } = countOf(state);
  const change = (patch: Partial<SearchQuery>) => {
    const { search, replace, caseSensitive, regexp, wholeWord } = query;
    const next = { search, replace, caseSensitive, regexp, wholeWord, ...patch };
    view.dispatch({ effects: setSearchQuery.of(new SearchQuery(next)) });
  };
  const close = () => {
    closeSearchPanel(view);
    view.focus();
  };
  const onEscape = (e: React.KeyboardEvent) => {
    if (e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    close();
  };
  return (
    <search
      onKeyDown={onEscape}
      className="flex flex-col gap-1.5 border-b border-line bg-surface-2/70 px-2 py-1.5 font-sans"
    >
      <div className="flex items-center gap-1">
        <div className={cn(FIELD, query.search && !query.valid && "text-rose")}>
          <input
            main-field="true"
            value={query.search}
            spellCheck={false}
            aria-label="Find in this file"
            placeholder="Find in this file"
            onChange={(e) => change({ search: e.target.value })}
            onKeyDown={(e) => {
              if (e.key !== "Enter") return;
              e.preventDefault();
              (e.shiftKey ? findPrevious : findNext)(view);
            }}
            className={INPUT}
          />
          <span
            aria-live="polite"
            className="shrink-0 px-2 text-2xs whitespace-nowrap text-fg-4 tabular-nums"
          >
            {!query.search
              ? ""
              : !query.valid
                ? "Not finished"
                : all === 0
                  ? "None"
                  : `${at > 0 ? `${at} of ` : ""}${all}${all === MOST ? "+" : ""}`}
          </span>
          <Small
            icon={CaseSensitive}
            label="Match upper and lower case"
            on={query.caseSensitive}
            onClick={() => change({ caseSensitive: !query.caseSensitive })}
          />
          <Small
            icon={WholeWord}
            label="Whole words only"
            on={query.wholeWord}
            onClick={() => change({ wholeWord: !query.wholeWord })}
          />
          <Small
            icon={Regex}
            label="Search for a pattern"
            on={query.regexp}
            onClick={() => change({ regexp: !query.regexp })}
          />
        </div>
        <Small icon={ArrowUp} label="Previous match" onClick={() => findPrevious(view)} />
        <Small icon={ArrowDown} label="Next match" onClick={() => findNext(view)} />
        <Small icon={X} label="Close search" onClick={close} />
      </div>
      {!state.readOnly && (
        <div className="flex items-center gap-1">
          <div className={cn(FIELD, "pr-2")}>
            <input
              value={query.replace}
              spellCheck={false}
              aria-label="Replace with"
              placeholder="Replace with"
              onChange={(e) => change({ replace: e.target.value })}
              onKeyDown={(e) => {
                if (e.key !== "Enter") return;
                e.preventDefault();
                (e.ctrlKey || e.metaKey ? replaceAll : replaceNext)(view);
              }}
              className={INPUT}
            />
          </div>
          {(
            [
              ["Replace", replaceNext],
              ["Replace all", replaceAll],
            ] as const
          ).map(([label, run]) => (
            <button
              key={label}
              type="button"
              disabled={all === 0}
              onClick={() => run(view)}
              className="h-7 shrink-0 rounded-ctl px-2.5 text-[12px] font-medium text-fg-2 transition-colors hover:bg-glass-2 hover:text-fg disabled:pointer-events-none disabled:opacity-40"
            >
              {label}
            </button>
          ))}
        </div>
      )}
    </search>
  );
}

export function searchPanel(view: EditorView): Panel {
  const dom = document.createElement("div");
  const root = createRoot(dom);
  const draw = (state: EditorState) => root.render(<SearchBar view={view} state={state} />);
  draw(view.state);
  return {
    dom,
    top: true,
    mount: () =>
      requestAnimationFrame(() => {
        const field = dom.querySelector<HTMLInputElement>("[main-field]");
        field?.focus();
        field?.select();
      }),
    update: (u: ViewUpdate) => {
      const asked = !getSearchQuery(u.state).eq(getSearchQuery(u.startState));
      if (asked || u.docChanged || u.selectionSet) draw(u.state);
    },
    destroy: () => setTimeout(() => root.unmount(), 0),
  };
}
