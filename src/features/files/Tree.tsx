import {
  AppWindow,
  AtSign,
  Copy,
  FilePlus2,
  FolderInput,
  FolderOpen,
  FolderPlus,
  Loader2,
  Pencil,
  SquareArrowOutUpRight,
  Trash2,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { type Actions, ContextActions } from "@/components/ui/actions";
import { copy } from "@/lib/clipboard";
import { cn } from "@/lib/cn";
import { errorMessage, fileIpc } from "@/lib/ipc";
import { isInside, join, nameOf, parentOf, within } from "@/lib/paths";
import { inTauri } from "@/lib/platform";
import type { FolderEntry } from "@/lib/types";
import { openAndShow, useFiles } from "@/stores/files";
import { carryFrom, lift, useCarry, wasCarried } from "./carry";
import { FileGlyph, FolderGlyph } from "./FileGlyph";
import type { Touched } from "./useTouched";

export type Naming = { at: string; kind: "file" | "folder" | "rename" } | null;

const STEP = 400;
const TONE: Record<string, string> = {
  created: "text-mint",
  modified: "text-amber",
  deleted: "text-rose",
};

interface TreeProps {
  root: string;
  touched: Touched;
  version: string;
  naming: Naming;
  setNaming: (n: Naming) => void;
  onMention?: (path: string, dir: boolean) => void;
}

export async function moveToTrash(path: string) {
  try {
    await fileIpc.trash(path);
    useFiles.getState().removed(path);
    toast.success(`Moved ${nameOf(path)} to the trash`);
  } catch (e) {
    toast.error(errorMessage(e));
  }
}

export function Tree(props: TreeProps) {
  const box = useRef<HTMLDivElement>(null);
  const rows = () => [...(box.current?.querySelectorAll<HTMLElement>("[data-entry]") ?? [])];
  const onKeyDown = (e: React.KeyboardEvent) => {
    const row = (e.target as HTMLElement).closest<HTMLElement>("[data-entry]");
    if (!row || (e.target as HTMLElement).tagName === "INPUT") return;
    const { entry = "", dir } = row.dataset;
    const { expanded, toggle } = useFiles.getState();
    const list = rows();
    const at = list.indexOf(row);
    const go = (el: HTMLElement | undefined) => el?.focus();
    switch (e.key) {
      case "ArrowDown":
        go(list[at + 1]);
        break;
      case "ArrowUp":
        go(list[at - 1]);
        break;
      case "ArrowRight":
        if (dir && !expanded[entry]) toggle(entry, true);
        else if (dir) go(list[at + 1]);
        break;
      case "ArrowLeft":
        if (dir && expanded[entry]) toggle(entry, false);
        else go(list.find((r) => r.dataset.entry === parentOf(entry)));
        break;
      case "F2":
        props.setNaming({ at: entry, kind: "rename" });
        break;
      case "Delete":
        void moveToTrash(entry);
        break;
      default:
        return;
    }
    e.preventDefault();
  };
  return (
    <div ref={box} onKeyDown={onKeyDown}>
      <Level {...props} path={props.root} depth={0} />
    </div>
  );
}

function Level(props: TreeProps & { path: string; depth: number }) {
  const { path, depth, version, naming, touched, root, setNaming, onMention } = props;
  const [entries, setEntries] = useState<FolderEntry[] | null>(null);
  const [error, setError] = useState("");
  const [left, setLeft] = useState(0);
  const [most, setMost] = useState(STEP);
  const expanded = useFiles((s) => s.expanded);
  const active = useFiles((s) => (s.pane === "doc" ? s.active : null));
  const activeRow = useRef<HTMLButtonElement>(null);
  const activeIn = active && parentOf(active) === path;
  const target = useCarry((s) => (s.over?.kind === "folder" ? s.over.path : null));
  const carried = useCarry((s) => s.inside?.[0]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: version asks for a fresh look
  useEffect(() => {
    if (!inTauri) {
      setEntries([]);
      return;
    }
    let gone = false;
    fileIpc
      .folder(path)
      .then((f) => {
        if (gone) return;
        setEntries(f.entries);
        setLeft(f.leftOut);
        setError("");
      })
      .catch((e) => {
        if (gone) return;
        setEntries([]);
        setError(errorMessage(e));
      });
    return () => {
      gone = true;
    };
  }, [path, version]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: show the open file once its folder is listed
  useEffect(() => {
    if (activeIn) activeRow.current?.scrollIntoView({ block: "nearest" });
  }, [activeIn, active, entries === null]);

  const pad = { paddingLeft: depth * 12 + 8 };
  const line = "flex h-[26px] items-center gap-1.5 text-[12.5px]";
  if (entries === null)
    return (
      <div className={cn(line, "text-fg-4")} style={pad}>
        <Loader2 className="size-3.5 animate-spin" />
      </div>
    );
  const adding = naming && naming.kind !== "rename" && naming.at === path;
  return (
    <div>
      {adding && (
        <NameRow
          pad={pad}
          kind={naming.kind}
          initial=""
          taken={entries.map((e) => e.name)}
          onDone={async (name) => {
            setNaming(null);
            if (!name) return;
            try {
              const made = await fileIpc.make(join(path, name), naming.kind === "folder");
              useFiles.getState().touch();
              if (naming.kind === "folder") useFiles.getState().toggle(made, true);
              else await openAndShow(made);
            } catch (e) {
              toast.error(errorMessage(e));
            }
          }}
        />
      )}
      {error && (
        <p className="py-1.5 pr-2 text-2xs leading-relaxed text-fg-3" style={pad}>
          {error}
        </p>
      )}
      {!error && entries.length === 0 && !adding && (
        <p className={cn(line, "text-2xs text-fg-4")} style={pad}>
          {depth === 0 ? "This folder is empty." : "Empty"}
        </p>
      )}
      {entries.slice(0, most).map((e) => {
        const open = e.dir && !!expanded[e.path];
        if (naming?.kind === "rename" && naming.at === e.path)
          return (
            <NameRow
              key={e.path}
              pad={pad}
              kind={e.dir ? "folder" : "file"}
              initial={e.name}
              taken={entries.map((x) => x.name).filter((n) => n !== e.name)}
              onDone={async (name) => {
                setNaming(null);
                if (!name || name === e.name) return;
                try {
                  const to = await fileIpc.move(e.path, join(path, name));
                  useFiles.getState().renamed(e.path, to);
                } catch (err) {
                  toast.error(errorMessage(err));
                }
              }}
            />
          );
        const on = active === e.path;
        const status = e.dir
          ? !open && [...touched.keys()].some((p) => isInside(p, e.path))
            ? "modified"
            : undefined
          : touched.get(e.path);
        return (
          <div key={e.path}>
            <ContextActions actions={() => entryActions(e, root, setNaming, onMention)}>
              <button
                ref={on ? activeRow : undefined}
                type="button"
                data-entry={e.path}
                data-dir={e.dir || undefined}
                data-drop-folder={e.dir ? e.path : path}
                onMouseDown={(ev) => carryFrom(ev, e.path, e.dir)}
                aria-expanded={e.dir ? open : undefined}
                aria-current={on || undefined}
                title={e.name}
                onClick={() => {
                  if (wasCarried()) return;
                  const files = useFiles.getState();
                  if (e.dir) files.toggle(e.path);
                  else void openAndShow(e.path);
                }}
                className={cn(
                  line,
                  "w-full rounded-[5px] pr-2 text-left outline-none transition-colors focus-visible:shadow-[inset_0_0_0_1px_var(--iris)] data-[state=open]:bg-glass-2",
                  on ? "bg-glass-2 text-fg" : "text-fg-2 hover:bg-glass",
                  e.ignored && !on && "opacity-55",
                  carried === e.path && "opacity-45",
                  e.dir &&
                    target === e.path &&
                    "bg-[color-mix(in_oklab,var(--iris)_16%,transparent)] text-fg shadow-[inset_0_0_0_1px_var(--iris)]",
                )}
                style={pad}
              >
                {e.dir ? <FolderGlyph open={open} /> : <FileGlyph name={e.name} />}
                <span className={cn("min-w-0 flex-1 truncate", !e.dir && status && TONE[status])}>
                  {e.name}
                </span>
                {status && (
                  <span
                    aria-hidden
                    className={cn("size-1.5 shrink-0 rounded-full bg-current", TONE[status])}
                  />
                )}
              </button>
            </ContextActions>
            {open && <Level {...props} path={e.path} depth={depth + 1} />}
          </div>
        );
      })}
      {entries.length > most ? (
        <button
          type="button"
          onClick={() => setMost((n) => n + STEP * 4)}
          className={cn(line, "text-2xs text-iris hover:underline")}
          style={pad}
        >
          Show {entries.length - most} more
        </button>
      ) : (
        left > 0 && (
          <p className={cn(line, "text-2xs text-fg-4")} style={pad}>
            {left} more are not listed. Search finds them.
          </p>
        )
      )}
    </div>
  );
}

function NameRow({
  pad,
  kind,
  initial,
  taken,
  onDone,
}: {
  pad: React.CSSProperties;
  kind: "file" | "folder" | "rename";
  initial: string;
  taken: string[];
  onDone: (name: string) => void;
}) {
  const [name, setName] = useState(initial);
  const box = useRef<HTMLInputElement>(null);
  const done = useRef(false);
  const bad = taken.includes(name.trim());
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    el.focus();
    const dot = initial.lastIndexOf(".");
    el.setSelectionRange(0, dot > 0 && kind === "file" ? dot : initial.length);
  }, [initial, kind]);
  const finish = (value: string) => {
    if (done.current) return;
    done.current = true;
    onDone(value);
  };
  return (
    <div className="flex h-[26px] items-center gap-1.5 pr-1" style={pad}>
      {kind === "folder" ? <FolderGlyph open={false} /> : <FileGlyph name={name || "file"} />}
      <input
        ref={box}
        value={name}
        spellCheck={false}
        aria-label={kind === "folder" ? "Folder name" : "File name"}
        aria-invalid={bad}
        onChange={(e) => setName(e.target.value)}
        onBlur={() => finish(bad ? "" : name.trim())}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === "Enter" && !bad) finish(name.trim());
          else if (e.key === "Escape") finish("");
        }}
        className={cn(
          "h-[22px] min-w-0 flex-1 rounded-[4px] bg-well px-1.5 text-[12.5px] text-fg outline-none",
          bad ? "shadow-[inset_0_0_0_1px_var(--rose)]" : "shadow-[inset_0_0_0_1px_var(--iris)]",
        )}
      />
    </div>
  );
}

function entryActions(
  e: FolderEntry,
  root: string,
  setNaming: (n: Naming) => void,
  onMention?: (path: string, dir: boolean) => void,
): Actions {
  const files = useFiles.getState();
  const dir = e.dir ? e.path : (parentOf(e.path) ?? root);
  const name = (kind: "file" | "folder") => () => {
    if (dir !== root) files.toggle(dir, true);
    setTimeout(() => setNaming({ at: dir, kind }), 0);
  };
  return [
    onMention && {
      label: "Mention in message",
      icon: AtSign,
      onSelect: () => onMention(e.path, e.dir),
    },
    e.dir && {
      label: "Show only this folder",
      icon: FolderInput,
      onSelect: () => files.setRoot(e.path),
    },
    inTauri && {
      label: e.dir ? "Open as a project in a new window" : "Open in a new window",
      icon: AppWindow,
      onSelect: () => void lift(e.path, e.dir),
    },
    "-",
    { label: "New file", icon: FilePlus2, onSelect: name("file") },
    { label: "New folder", icon: FolderPlus, onSelect: name("folder") },
    {
      label: "Rename",
      icon: Pencil,
      hint: "F2",
      onSelect: () => setTimeout(() => setNaming({ at: e.path, kind: "rename" }), 0),
    },
    "-",
    {
      label: "Copy path",
      icon: Copy,
      onSelect: () => copy(within(e.path, root), "Path copied"),
    },
    { label: "Copy full path", icon: Copy, onSelect: () => copy(e.path, "Path copied") },
    {
      label: "Show in file manager",
      icon: FolderOpen,
      onSelect: () => fileIpc.show(e.path, false).catch((err) => toast.error(errorMessage(err))),
    },
    !e.dir && {
      label: "Open with another app",
      icon: SquareArrowOutUpRight,
      onSelect: () => fileIpc.show(e.path, true).catch((err) => toast.error(errorMessage(err))),
    },
    "-",
    {
      label: "Move to trash",
      icon: Trash2,
      danger: true,
      onSelect: () => void moveToTrash(e.path),
    },
  ];
}
