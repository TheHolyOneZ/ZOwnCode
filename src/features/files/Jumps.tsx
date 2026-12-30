import type { EditorView } from "@codemirror/view";
import { useEffect, useRef } from "react";
import { toast } from "sonner";
import { create } from "zustand";
import { cn } from "@/lib/cn";
import { errorMessage, fileIpc, ipc } from "@/lib/ipc";
import type { SymbolFound, SymbolPlace } from "@/lib/types";
import { openInPanel } from "@/stores/files";
import type { Asked } from "./jumping";

interface Spot {
  path: string;
  line: number;
}

interface Shown {
  path: string;
  found: SymbolFound;
  uses: boolean;
  left: number;
  top: number;
  at: number;
}

const useJumps = create<{ shown: Shown | null }>()(() => ({ shown: null }));
const trail: Spot[] = [];
const MOST_BACK = 50;
const offered = new Set<string>();

const close = () => useJumps.setState({ shown: null });

function go(from: Spot, to: SymbolPlace) {
  trail.push(from);
  if (trail.length > MOST_BACK) trail.shift();
  close();
  void openInPanel(to.path, to.line, to.column);
}

export function goBack(): boolean {
  const last = trail.pop();
  if (!last) return false;
  void openInPanel(last.path, last.line);
  return true;
}

function offer({ offer: tool, projectId }: SymbolFound) {
  if (!tool || !projectId || offered.has(projectId)) return;
  offered.add(projectId);
  toast(`${tool} can find this more exactly`, {
    description:
      "It's installed on this computer. It would read this project and also check edits.",
    duration: 12000,
    action: {
      label: "Let it",
      onClick: () =>
        void ipc
          .allowCodeChecks(projectId, true)
          .then(() => toast.success(`${tool} helps in this project from now on`))
          .catch((e) => toast.error(errorMessage(e))),
    },
  });
}

let asking = 0;

export async function askFor(path: string, view: EditorView, { pos, uses }: Asked) {
  const mine = ++asking;
  const { doc } = view.state;
  const line = doc.lineAt(pos);
  const from = { path, line: line.number };
  const find = (all: boolean) =>
    fileIpc.findSymbol(path, doc.toString(), line.number, pos - line.from + 1, all);
  try {
    let found = await find(uses);
    let all = uses;
    const here = (p: SymbolPlace) => p.path === path && p.line === line.number;
    if (!uses && found.places.length > 0 && found.places.every(here)) {
      found = await find(true);
      all = true;
    }
    if (mine !== asking) return;
    offer(found);
    const places = all ? found.places : found.places.filter((p) => !here(p));
    if (!found.word) return;
    if (places.length === 0)
      return void toast.info(
        all ? `“${found.word}” isn't used anywhere else` : `“${found.word}” isn't defined here`,
      );
    if (places.length === 1 && !all) return go(from, places[0]);
    const spot = view.coordsAtPos(pos);
    const box = view.dom.getBoundingClientRect();
    useJumps.setState({
      shown: {
        path,
        found: { ...found, places },
        uses: all,
        left: (spot?.left ?? box.left) - box.left,
        top: (spot?.bottom ?? box.top) - box.top + 4,
        at: line.number,
      },
    });
  } catch (e) {
    toast.error(errorMessage(e));
  }
}

const WIDE = 460;

export function Jumps({ path }: { path: string }) {
  const shown = useJumps((s) => (s.shown?.path === path ? s.shown : null));
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!shown) return;
    list.current?.querySelector("button")?.focus();
    const away = (e: Event) => {
      if (!list.current?.contains(e.target as Node)) close();
    };
    window.addEventListener("pointerdown", away, true);
    return () => window.removeEventListener("pointerdown", away, true);
  }, [shown]);
  useEffect(() => close, []);
  if (!shown) return null;
  const { places, word, by } = shown.found;
  return (
    <div
      ref={list}
      role="dialog"
      aria-label={shown.uses ? `Where ${word} is used` : `Where ${word} is defined`}
      className="glass-strong absolute z-20 flex max-h-72 flex-col overflow-hidden rounded-card p-1"
      style={{
        width: `min(${WIDE}px, calc(100% - 24px))`,
        left: `clamp(12px, ${shown.left}px, calc(100% - min(${WIDE}px, 100% - 24px) - 12px))`,
        top: `min(${shown.top}px, calc(100% - 200px))`,
      }}
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.preventDefault();
          e.stopPropagation();
          close();
        }
        const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
        if (!step) return;
        e.preventDefault();
        const all = [...(list.current?.querySelectorAll("button") ?? [])];
        const at = all.indexOf(document.activeElement as HTMLButtonElement);
        all[(at + step + all.length) % all.length]?.focus();
      }}
    >
      <p className="shrink-0 px-2 pt-1 pb-1.5 text-2xs text-fg-4">
        {shown.uses
          ? `${places.length} ${places.length === 1 ? "place" : "places"} with ${word}`
          : `${word} is defined in`}
        {!by && ", found by searching"}
      </p>
      <div className="min-h-0 overflow-y-auto">
        {places.map((p) => (
          <button
            key={`${p.path}:${p.line}:${p.column}`}
            type="button"
            onClick={() => go({ path, line: shown.at }, p)}
            className={cn(
              "flex w-full min-w-0 flex-col rounded-[5px] px-2 py-1 text-left outline-none hover:bg-glass-2 focus:bg-glass-2",
            )}
          >
            <span className="w-full truncate font-mono text-[12px] text-fg">{p.text}</span>
            <span className="w-full truncate text-2xs text-fg-4">
              {p.name}:{p.line}
            </span>
          </button>
        ))}
      </div>
    </div>
  );
}
