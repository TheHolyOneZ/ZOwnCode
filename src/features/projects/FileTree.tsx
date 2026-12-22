import { FileCode2, FileImage, FileText, Folder, FolderOpen, Loader2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { type Actions, ContextActions } from "@/components/ui/actions";
import { cn } from "@/lib/cn";
import { ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { Project, TreeEntry } from "@/lib/types";
import { useChats } from "@/stores/chats";

const IMAGE = /\.(png|jpe?g|gif|webp|svg|ico|bmp)$/i;
const PROSE = /\.(md|mdx|txt|rst)$/i;

function FileGlyph({ name }: { name: string }) {
  const Icon = IMAGE.test(name) ? FileImage : PROSE.test(name) ? FileText : FileCode2;
  return <Icon className="size-3.5 shrink-0 text-fg-4" strokeWidth={1.7} />;
}

interface TreeProps {
  project: Project;
  chatId?: string;
  onPick: (entry: TreeEntry) => void;
  selected?: string;
  menu?: (entry: TreeEntry) => Actions;
  onRoot?: (entries: TreeEntry[]) => void;
  dense?: boolean;
}

export function FileTree(props: TreeProps) {
  const changed = useChats((s) => Object.values(s.changes).reduce((sum, n) => sum + n, 0));
  const [looked, setLooked] = useState(0);
  useEffect(() => {
    const again = () => setLooked((n) => n + 1);
    window.addEventListener("focus", again);
    return () => window.removeEventListener("focus", again);
  }, []);
  return <Level {...props} path="" depth={0} version={`${changed} ${looked}`} />;
}

function Level({
  project,
  chatId,
  path,
  depth,
  onPick,
  selected,
  menu,
  onRoot,
  dense,
  version,
}: TreeProps & { path: string; depth: number; version: string }) {
  const [entries, setEntries] = useState<TreeEntry[] | null>(null);
  const [open, setOpen] = useState<Record<string, boolean>>({});
  const announced = useRef("");

  // biome-ignore lint/correctness/useExhaustiveDependencies: onRoot is a callback; version asks for a fresh look
  useEffect(() => {
    let gone = false;
    const done = (list: TreeEntry[]) => {
      if (gone) return;
      setEntries(list);
      if (depth === 0 && announced.current !== project.id) {
        announced.current = project.id;
        onRoot?.(list);
      }
    };
    if (!inTauri) {
      done([]);
      return;
    }
    ipc
      .listTree(project.id, path || ".", chatId)
      .then(done)
      .catch(() => done([]));
    return () => {
      gone = true;
    };
  }, [project.id, chatId, path, depth, version]);

  const pad = { paddingLeft: depth * 14 + 8 };
  const row = cn(
    "flex w-full items-center gap-1.5 rounded-[7px] pr-2 text-left transition-colors data-[state=open]:bg-glass-2",
    dense ? "h-7 text-[12.5px]" : "h-[30px] text-[13px]",
  );

  if (entries === null) {
    return (
      <div className={cn("flex items-center text-fg-4", dense ? "h-7" : "h-[30px]")} style={pad}>
        <Loader2 className="size-3.5 animate-spin" />
      </div>
    );
  }
  if (entries.length === 0) {
    return (
      <div className="flex h-7 items-center text-2xs text-fg-4" style={pad}>
        {depth === 0 ? "This folder is empty." : "Empty"}
      </div>
    );
  }
  return (
    <div>
      {entries.map((e) => {
        const actions = menu ? () => menu(e) : () => [];
        if (e.dir) {
          const isOpen = !!open[e.path];
          return (
            <div key={e.path}>
              <ContextActions actions={actions} disabled={!menu}>
                <button
                  type="button"
                  aria-expanded={isOpen}
                  onClick={() => setOpen((o) => ({ ...o, [e.path]: !o[e.path] }))}
                  className={cn(row, "text-fg-2 hover:bg-glass-2")}
                  style={pad}
                >
                  {isOpen ? (
                    <FolderOpen className="size-3.5 shrink-0 text-iris/70" strokeWidth={1.7} />
                  ) : (
                    <Folder className="size-3.5 shrink-0 text-fg-4" strokeWidth={1.7} />
                  )}
                  <span className="truncate">{e.name}</span>
                </button>
              </ContextActions>
              {isOpen && (
                <Level
                  project={project}
                  chatId={chatId}
                  version={version}
                  path={e.path}
                  depth={depth + 1}
                  onPick={onPick}
                  selected={selected}
                  menu={menu}
                  dense={dense}
                />
              )}
            </div>
          );
        }
        const active = selected === e.path;
        return (
          <ContextActions key={e.path} actions={actions} disabled={!menu}>
            <button
              type="button"
              onClick={() => onPick(e)}
              aria-current={active || undefined}
              className={cn(
                row,
                active
                  ? "bg-glass-2 text-fg shadow-[inset_0_0_0_1px_var(--line-2)]"
                  : "text-fg-3 hover:bg-glass-2 hover:text-fg",
              )}
              style={pad}
            >
              <FileGlyph name={e.name} />
              <span className="truncate">{e.name}</span>
            </button>
          </ContextActions>
        );
      })}
    </div>
  );
}
