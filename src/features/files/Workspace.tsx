import { FileCode2, FilePlus2, FolderPlus, FolderTree } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { Handle } from "@/components/ui/handle";
import { Tip } from "@/components/ui/tooltip";
import { useChangeCount } from "@/lib/changes";
import { cn } from "@/lib/cn";
import { modKey } from "@/lib/platform";
import { useChats } from "@/stores/chats";
import { MAX_TREE, MIN_TREE, type Scope, TREE_W, useFiles, useTabs } from "@/stores/files";
import { useCarry } from "./carry";
import { DocView } from "./DocView";
import { FinderBox, Found } from "./Finder";
import { newNote } from "./notes";
import { PlacePicker } from "./PlacePicker";
import { type Naming, Tree } from "./Tree";
import { useTouched } from "./useTouched";

const BESIDE = 560;
const LOOK_EVERY = 2500;

export function Workspace({
  chatId,
  start,
  onMention,
  part = "both",
  scope = "all",
  className,
}: {
  chatId?: string;
  start?: string;
  onMention?: (path: string, dir: boolean, lines?: string) => void;
  part?: "both" | "tree" | "doc";
  scope?: Scope;
  className?: string;
}) {
  const box = useRef<HTMLDivElement>(null);
  const finder = useRef<HTMLInputElement>(null);
  const [width, setWidth] = useState(0);
  const [query, setQuery] = useState("");
  const [naming, setNaming] = useState<Naming>(null);
  const root = useFiles((s) => s.root);
  const pane = useFiles((s) => s.pane);
  const tabs = useTabs(scope);
  const doc = tabs.docs.find((d) => d.path === tabs.active);
  const { room } = tabs;
  useEffect(() => {
    if (room) void useFiles.getState().enterRoom(room);
  }, [room]);
  const version = useFiles((s) => s.version);
  const bump = useChangeCount(chatId);
  const projectKey = useChats((s) =>
    (s.chats.find((c) => c.id === chatId)?.projectIds ?? s.draft.projectIds).join(),
  );
  const [looked, setLooked] = useState(0);
  const touched = useTouched(chatId);
  const { loadPlaces, restore, check, setRoot, save, setTreeWidth } = useFiles.getState();
  const beside = part === "both" && width >= BESIDE;
  const chosen = useFiles((s) => s.treeWidth);
  const side = useRef<HTMLDivElement>(null);
  const most = Math.max(MIN_TREE, Math.min(MAX_TREE, width - 280));
  const clamp = (w: number) => Math.max(MIN_TREE, Math.min(most, w));
  const tree = clamp(chosen);
  const fresh = `${version} ${bump} ${looked}`;

  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setWidth(el.clientWidth));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    if (start) setRoot(start, false);
  }, [start, setRoot]);

  const before = useRef(projectKey);
  // biome-ignore lint/correctness/useExhaustiveDependencies: another chat or project offers other places
  useEffect(() => {
    const other = before.current !== projectKey;
    before.current = projectKey;
    void loadPlaces().then(() => {
      const { places } = useFiles.getState();
      if (!start && other && places[0]?.kind === "project") setRoot(places[0].path, false);
      return restore();
    });
  }, [projectKey, chatId, start]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: a changed file is looked at right away
  useEffect(() => {
    void check();
    const timer = setInterval(() => {
      if (document.visibilityState === "visible") void check();
    }, LOOK_EVERY);
    const again = () => {
      void check();
      setLooked((n) => n + 1);
    };
    window.addEventListener("focus", again);
    return () => {
      clearInterval(timer);
      window.removeEventListener("focus", again);
    };
  }, [bump]);

  const toFinder = useCallback(() => {
    useFiles.getState().showTree();
    requestAnimationFrame(() => {
      finder.current?.focus();
      finder.current?.select();
    });
  }, []);
  useEffect(() => {
    if (part === "doc") return;
    window.addEventListener("zown:files", toFinder);
    return () => window.removeEventListener("zown:files", toFinder);
  }, [toFinder, part]);

  const onKeyDown = (e: React.KeyboardEvent) => {
    const mod = (e.ctrlKey || e.metaKey) && !e.altKey;
    const key = e.key.toLowerCase();
    if (mod && key === "s" && doc) {
      e.preventDefault();
      void save(doc.path);
    } else if (
      mod &&
      key === "f" &&
      part !== "doc" &&
      !(e.target as HTMLElement).closest("[data-editor]")
    ) {
      e.preventDefault();
      e.stopPropagation();
      toFinder();
    }
  };

  const dropHere = useCarry((s) => s.over?.kind === "folder" && s.over.path === root);
  const showTree = part !== "doc" && (part === "tree" || beside || pane === "tree" || !doc);
  const Empty = part === "doc" ? FileCode2 : FolderTree;
  const showDoc = part !== "tree" && !!doc && (part === "doc" || beside || pane === "doc");

  return (
    <div ref={box} onKeyDown={onKeyDown} className={cn("flex min-h-0 min-w-0", className)}>
      {showTree && (
        <div
          ref={side}
          className={cn(
            "relative flex min-h-0 flex-col",
            beside ? "shrink-0 border-r border-line" : "min-w-0 flex-1",
          )}
          style={beside ? { width: tree } : undefined}
        >
          {beside && (
            <Handle
              label="Width of the file tree"
              now={tree}
              min={MIN_TREE}
              max={most}
              className="-right-[4.5px]"
              onDrag={(moved) => {
                if (side.current) side.current.style.width = `${clamp(tree + moved)}px`;
              }}
              onEnd={(moved) => setTreeWidth(clamp(tree + moved))}
              onReset={() => setTreeWidth(TREE_W)}
            />
          )}
          <div className="flex h-9 shrink-0 items-center gap-0.5 pr-1.5 pl-1">
            <PlacePicker />
            {root && (
              <>
                <Tip label="New file">
                  <Button
                    size="icon-sm"
                    aria-label="New file"
                    onClick={() => {
                      setQuery("");
                      setNaming({ at: root, kind: "file" });
                    }}
                  >
                    <FilePlus2 />
                  </Button>
                </Tip>
                <Tip label="New folder">
                  <Button
                    size="icon-sm"
                    aria-label="New folder"
                    onClick={() => {
                      setQuery("");
                      setNaming({ at: root, kind: "folder" });
                    }}
                  >
                    <FolderPlus />
                  </Button>
                </Tip>
              </>
            )}
          </div>
          <FinderBox box={finder} query={query} onQuery={setQuery} />
          <div
            data-tree-scroll
            data-drop-folder={root ?? undefined}
            className={cn(
              "min-h-0 flex-1 overflow-y-auto px-1.5 pb-2",
              dropHere && "shadow-[inset_0_0_0_1px_var(--iris)]",
            )}
          >
            {root &&
              (query.trim() ? (
                <Found root={root} query={query} version={fresh} />
              ) : (
                <Tree
                  key={root}
                  root={root}
                  touched={touched}
                  version={fresh}
                  naming={naming}
                  setNaming={setNaming}
                  onMention={onMention}
                />
              ))}
          </div>
        </div>
      )}
      {showDoc && doc ? (
        <DocView
          doc={doc}
          tabs={tabs}
          chatId={chatId}
          touched={touched.has(doc.path)}
          back={part === "both" && !beside}
          narrow={(beside ? width - tree : width) < 390}
          onMention={onMention}
        />
      ) : (
        (beside || part === "doc") && (
          <div className="flex min-w-0 flex-1 flex-col items-center justify-center gap-3 px-8 text-center">
            <Empty className="size-6 text-fg-4" strokeWidth={1.5} />
            <p className="max-w-[34ch] text-ui text-fg-3">
              {room
                ? `Files you open in this chat show up here. Other chats keep their own. ${modKey}+P finds one by name.`
                : `Pick a file to read or edit it. ${modKey}+P finds one by name.`}
            </p>
            {part === "doc" && !room && (
              <Button size="sm" variant="secondary" onClick={() => void newNote()}>
                <FilePlus2 /> New note
              </Button>
            )}
          </div>
        )
      )}
    </div>
  );
}
