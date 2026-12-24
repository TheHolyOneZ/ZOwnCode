import {
  ArrowUp,
  ChevronDown,
  Clock,
  Folder,
  FolderGit2,
  FolderSearch,
  House,
  type LucideIcon,
  Monitor,
  Sparkles,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Tip } from "@/components/ui/tooltip";
import { cn } from "@/lib/cn";
import { fileIpc } from "@/lib/ipc";
import { join, nameOf, parentOf, shortened } from "@/lib/paths";
import { inTauri } from "@/lib/platform";
import type { FilePlace } from "@/lib/types";
import { useFiles } from "@/stores/files";

const ICON: Record<FilePlace["kind"], LucideIcon> = {
  project: FolderGit2,
  used: Sparkles,
  other: FolderGit2,
  home: House,
  computer: Monitor,
};

interface Row {
  path: string;
  name: string;
  icon: LucideIcon;
  detail?: string;
}

interface Section {
  title: string;
  rows: Row[];
}

export const useHome = () => useFiles((s) => s.places.find((p) => p.kind === "home")?.path);

const typesPath = (q: string) => /^(~|\/|[A-Za-z]:[\\/])/.test(q);

function useFoldersAt(query: string, home: string | undefined): Row[] {
  const [rows, setRows] = useState<Row[]>([]);
  useEffect(() => {
    if (!typesPath(query) || !inTauri) {
      setRows([]);
      return;
    }
    let gone = false;
    const whole = home ? query.replace(/^~/, home) : query;
    const ends = /[\\/]$/.test(whole);
    const dir = ends ? whole : (parentOf(whole) ?? whole);
    const start = ends ? "" : nameOf(whole).toLowerCase();
    const timer = setTimeout(() => {
      fileIpc
        .folder(dir)
        .then((f) => {
          if (gone) return;
          const inner = f.entries
            .filter((e) => e.dir && e.name.toLowerCase().startsWith(start))
            .slice(0, 40)
            .map((e) => ({ path: e.path, name: e.name, icon: Folder }));
          setRows(ends ? [{ path: f.path, name: nameOf(f.path), icon: Folder }, ...inner] : inner);
        })
        .catch(() => !gone && setRows([]));
    }, 70);
    return () => {
      gone = true;
      clearTimeout(timer);
    };
  }, [query, home]);
  return rows;
}

export function PlacePicker() {
  const { root, places, recent } = useFiles();
  const { setRoot, loadPlaces } = useFiles.getState();
  const home = useHome();
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [at, setAt] = useState(0);
  const list = useRef<HTMLDivElement>(null);
  const typed = useFoldersAt(query, home);
  const here = places.find((p) => p.path === root);
  const up = root ? parentOf(root) : null;

  const sections = useMemo<Section[]>(() => {
    if (typesPath(query)) return typed.length > 0 ? [{ title: "Folders", rows: typed }] : [];
    const row = (p: FilePlace): Row => ({
      path: p.path,
      name: p.name,
      icon: ICON[p.kind],
      detail: p.kind === "used" ? p.files.join(", ") : undefined,
    });
    const of = (...kinds: FilePlace["kind"][]) =>
      places.filter((p) => kinds.includes(p.kind)).map(row);
    const listed = new Set(places.map((p) => p.path));
    const all = [
      { title: "This chat", rows: of("project") },
      { title: "Also used in this chat", rows: of("used") },
      {
        title: "Opened before",
        rows: recent
          .filter((p) => !listed.has(p))
          .map((p) => ({ path: p, name: nameOf(p), icon: Clock })),
      },
      { title: "Other projects", rows: of("other") },
      { title: "This computer", rows: of("home", "computer") },
    ];
    const q = query.trim().toLowerCase();
    const fits = (r: Row) =>
      !q || `${r.name} ${r.path} ${r.detail ?? ""}`.toLowerCase().includes(q);
    return all.map((s) => ({ ...s, rows: s.rows.filter(fits) })).filter((s) => s.rows.length > 0);
  }, [places, recent, query, typed]);
  const rows = sections.flatMap((s) => s.rows);
  const active = rows[Math.min(at, rows.length - 1)];

  const pick = (path: string) => {
    setRoot(path);
    setOpen(false);
  };

  // biome-ignore lint/correctness/useExhaustiveDependencies: keep the highlighted row in view
  useEffect(() => {
    list.current?.querySelector("[data-on=true]")?.scrollIntoView({ block: "nearest" });
  }, [active?.path]);

  return (
    <div className="flex min-w-0 flex-1 items-center gap-0.5">
      <Popover
        open={open}
        onOpenChange={(next) => {
          setOpen(next);
          setQuery("");
          setAt(0);
          if (next) void loadPlaces();
        }}
      >
        <PopoverTrigger asChild>
          <button
            type="button"
            title={root ?? undefined}
            aria-label={`Folder ${here?.name ?? root ?? ""}. Choose another`}
            className="flex h-7 min-w-0 items-center gap-1.5 rounded-ctl px-2 text-ui text-fg transition-colors hover:bg-glass-2 data-[state=open]:bg-glass-2"
          >
            <span className="truncate font-medium">
              {here?.name ?? (root ? shortened(root, home) : "Choose a folder")}
            </span>
            <ChevronDown className="size-3 shrink-0 text-fg-4" strokeWidth={2.2} />
          </button>
        </PopoverTrigger>
        <PopoverContent side="bottom" sideOffset={4} className="w-[360px] p-0">
          <input
            autoFocus
            value={query}
            spellCheck={false}
            aria-label="Find a folder or type a path"
            placeholder="Find a folder, or type a path like ~/Downloads"
            onChange={(e) => {
              setQuery(e.target.value);
              setAt(0);
            }}
            onKeyDown={(e) => {
              const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
              if (step && rows.length > 0) {
                e.preventDefault();
                setAt((i) => (Math.min(i, rows.length - 1) + step + rows.length) % rows.length);
              } else if (e.key === "Tab" && !e.shiftKey && active) {
                e.preventDefault();
                setQuery(join(shortened(active.path, home), "").replace(/([\\/])+$/, "$1"));
                setAt(0);
              } else if (e.key === "Enter") {
                e.preventDefault();
                if (active) pick(active.path);
              }
            }}
            className="h-10 w-full shrink-0 border-b border-line bg-transparent px-3.5 text-ui text-fg outline-none placeholder:text-fg-4"
          />
          <div ref={list} className="max-h-[380px] overflow-y-auto p-1.5">
            {sections.map((s) => (
              <div key={s.title}>
                <p className="px-2 pt-2 pb-1 text-2xs text-fg-4 first:pt-1">{s.title}</p>
                {s.rows.map((r) => {
                  const on = r === active;
                  return (
                    <button
                      key={r.path}
                      type="button"
                      data-on={on}
                      onPointerMove={() => setAt(rows.indexOf(r))}
                      onClick={() => pick(r.path)}
                      className={cn(
                        "flex w-full items-center gap-2.5 rounded-ctl px-2 py-1.5 text-left",
                        on && "bg-glass-2",
                      )}
                    >
                      <r.icon className="size-4 shrink-0 text-fg-4" strokeWidth={1.7} />
                      <span className="min-w-0 flex-1">
                        <span className="block truncate text-ui text-fg">{r.name}</span>
                        <span className="block truncate text-2xs text-fg-4">
                          {r.detail ?? shortened(r.path, home)}
                        </span>
                      </span>
                      {r.path === root && <span className="text-2xs text-fg-4">Open</span>}
                    </button>
                  );
                })}
              </div>
            ))}
            {rows.length === 0 && (
              <p className="flex items-center gap-2 px-2 py-3 text-ui text-fg-3">
                <FolderSearch className="size-4 text-fg-4" strokeWidth={1.7} />
                {typesPath(query) ? "No folder starts like this." : "No folder matches."}
              </p>
            )}
          </div>
        </PopoverContent>
      </Popover>
      {up && (
        <Tip label={`Up to ${nameOf(up) === up ? up : nameOf(up)}`}>
          <button
            type="button"
            aria-label="Go up one folder"
            onClick={() => setRoot(up, false)}
            className="grid size-6 shrink-0 place-items-center rounded-[5px] text-fg-4 transition-colors hover:bg-glass-2 hover:text-fg"
          >
            <ArrowUp className="size-3.5" strokeWidth={1.8} />
          </button>
        </Tip>
      )}
    </div>
  );
}
