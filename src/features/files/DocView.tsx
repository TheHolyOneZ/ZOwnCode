import { save as askWhere } from "@tauri-apps/plugin-dialog";
import {
  AppWindow,
  ArrowLeft,
  AtSign,
  ChevronDown,
  Code,
  Columns2,
  Copy,
  Download,
  Ellipsis,
  Eye,
  FileQuestion,
  FileText,
  FolderOpen,
  Globe,
  Pencil,
  Plus,
  RotateCw,
  Save,
  SquareArrowOutUpRight,
  TriangleAlert,
  WrapText,
  X,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { type Actions, DropdownActions } from "@/components/ui/actions";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { Between } from "@/components/ui/handle";
import { Menu, MenuContent, MenuItem, MenuTrigger } from "@/components/ui/menu";
import { Strip } from "@/components/ui/strip";
import { Tip } from "@/components/ui/tooltip";
import { Markdown } from "@/features/chat/parts/Markdown";
import { copy } from "@/lib/clipboard";
import { cn } from "@/lib/cn";
import { errorMessage, fileIpc } from "@/lib/ipc";
import { nameOf, parentOf, shortened, within } from "@/lib/paths";
import { modKey } from "@/lib/platform";
import { isPage } from "@/lib/preview";
import { closeTab, type Doc, type Tabs as Open, showTab, textOf, useFiles } from "@/stores/files";
import { openFileWindow } from "@/stores/windows";
import { startPull } from "../panels/dragging";
import { describe } from "./codemirror";
import { type Caret, Editor, selectedLines } from "./Editor";
import { FileGlyph } from "./FileGlyph";
import { newNote } from "./notes";
import { useHome } from "./PlacePicker";
import { Player } from "./Player";
import { Preview } from "./Preview";

const size = (n: number) =>
  n < 1024
    ? `${n} B`
    : n < 1048576
      ? `${Math.round(n / 1024)} KB`
      : `${(n / 1048576).toFixed(1)} MB`;

const looksGood = (name: string) =>
  /\.(md|mdx|markdown)$/i.test(name) ? "text" : /\.svg$/i.test(name) ? "picture" : null;

export async function saveCopyAs(path: string) {
  try {
    const to = await askWhere({ defaultPath: path, title: "Save a copy" });
    if (to) await useFiles.getState().saveCopy(path, to);
  } catch (e) {
    toast.error(errorMessage(e));
  }
}

function Tabs({ tabs }: { tabs: Open }) {
  const { docs, active } = tabs;
  const dirty = useFiles((s) => s.dirty);
  return (
    <Strip
      active={active}
      role="tablist"
      aria-label="Open files"
      className="items-stretch"
      more={<AllOpen tabs={tabs} />}
    >
      {docs.map((d) => {
        const on = d.path === active;
        const name = nameOf(d.path);
        const twin = docs.some((x) => x !== d && nameOf(x.path) === name);
        return (
          <div
            key={d.path}
            className={cn(
              "group/tab relative flex max-w-[220px] shrink-0 items-center",
              on
                ? "after:absolute after:inset-x-2 after:bottom-0 after:h-[1.5px] after:bg-iris"
                : "",
            )}
          >
            <button
              type="button"
              role="tab"
              aria-selected={on}
              title={d.path}
              onPointerDown={(e) =>
                startPull(
                  e,
                  { label: name, icon: FileText },
                  { out: (at) => void openFileWindow(d.path, at) },
                )
              }
              onClick={() => showTab(tabs, d.path)}
              onAuxClick={(e) => e.button === 1 && closeTab(tabs, d.path)}
              className={cn(
                "flex h-full min-w-0 items-center gap-1.5 pr-6 pl-2.5 text-[12.5px] transition-colors",
                on ? "text-fg" : "text-fg-3 hover:text-fg",
                d.gone && "line-through",
              )}
            >
              <FileGlyph name={name} />
              <span className="truncate">{name}</span>
              {twin && (
                <span className="truncate text-2xs text-fg-4">
                  {nameOf(d.path.slice(0, -name.length - 1))}
                </span>
              )}
            </button>
            <button
              type="button"
              aria-label={dirty[d.path] ? `Close ${name}, not saved` : `Close ${name}`}
              onClick={() => closeTab(tabs, d.path)}
              className="group/x absolute right-1 grid size-[18px] place-items-center rounded-[4px] text-fg-4 hover:bg-glass-2 hover:text-fg"
            >
              {dirty[d.path] && (
                <span className="size-[7px] rounded-full bg-amber group-hover/x:hidden" />
              )}
              <X
                className={cn(
                  "size-3",
                  dirty[d.path]
                    ? "hidden group-hover/x:block"
                    : "opacity-0 group-hover/tab:opacity-100 group-focus-within/tab:opacity-100",
                  on && !dirty[d.path] && "opacity-100",
                )}
                strokeWidth={2}
              />
            </button>
          </div>
        );
      })}
    </Strip>
  );
}

function AllOpen({ tabs }: { tabs: Open }) {
  const { docs, active } = tabs;
  const dirty = useFiles((s) => s.dirty);
  return (
    <Menu>
      <Tip label="All open files">
        <MenuTrigger asChild>
          <Button size="icon-sm" aria-label="All open files" className="my-auto">
            <ChevronDown />
          </Button>
        </MenuTrigger>
      </Tip>
      <MenuContent align="end" className="max-h-[60vh] max-w-[340px] overflow-y-auto">
        {docs.map((d) => (
          <MenuItem key={d.path} onSelect={() => showTab(tabs, d.path)}>
            <FileGlyph name={nameOf(d.path)} />
            <span className={cn("truncate", d.path === active && "text-fg")}>{nameOf(d.path)}</span>
            {dirty[d.path] && <span className="size-[7px] shrink-0 rounded-full bg-amber" />}
            <span className="ml-auto max-w-[150px] truncate pl-3 text-2xs text-fg-4">
              {nameOf(parentOf(d.path) ?? "")}
            </span>
          </MenuItem>
        ))}
      </MenuContent>
    </Menu>
  );
}

export function DocView({
  doc,
  tabs,
  chatId,
  touched,
  narrow,
  back,
  onMention,
}: {
  doc: Doc;
  tabs: Open;
  chatId?: string;
  touched: boolean;
  narrow: boolean;
  back?: boolean;
  onMention?: (path: string, dir: boolean, lines?: string) => void;
}) {
  const { path, file } = doc;
  const { root, wrap, saving, places } = useFiles();
  const dirty = useFiles((s) => !!s.dirty[path]);
  const { save, reload, showTree, setWrap } = useFiles.getState();
  const home = useHome();
  const name = nameOf(path);
  const looks = file.kind === "text" ? looksGood(name) : null;
  const [reading, setReading] = useState<Record<string, boolean>>({});
  const pretty = !!looks && (reading[path] ?? false);
  const [caret, setCaret] = useState<Caret | null>(null);
  const inProject = places.some((p) => p.kind === "project" && p.path === root);
  const page = file.kind === "text" && isPage(name);
  const pageView = useFiles((s) => s.pageView);
  const shown = page ? pageView : "code";
  const where = root && inProject ? within(path, root) : path;
  const [chosen, setChosen] = useState("");
  const more: Actions = [
    onMention && {
      label: chosen ? "Mention these lines" : "Mention in message",
      icon: AtSign,
      onSelect: () => onMention(path, false, chosen),
    },
    file.kind === "text" && {
      label: "Copy everything",
      icon: Copy,
      onSelect: () => copy(textOf(doc, useFiles.getState().drafts), "Copied"),
    },
    { label: "Copy full path", icon: Copy, onSelect: () => copy(path, "Path copied") },
    {
      label: "Open in its own window",
      icon: AppWindow,
      onSelect: () => void openFileWindow(path),
    },
    "-",
    {
      label: "Save a copy",
      icon: Download,
      onSelect: () => void saveCopyAs(path),
    },
    {
      label: "Show in file manager",
      icon: FolderOpen,
      onSelect: () => fileIpc.show(path, false).catch((e) => toast.error(errorMessage(e))),
    },
    {
      label: "Open with another app",
      icon: SquareArrowOutUpRight,
      onSelect: () => fileIpc.show(path, true).catch((e) => toast.error(errorMessage(e))),
    },
    "-",
    file.kind === "text" && {
      label: wrap ? "Don't wrap long lines" : "Wrap long lines",
      icon: WrapText,
      onSelect: () => setWrap(!wrap),
    },
    {
      label: dirty ? "Undo all unsaved changes" : "Read again from disk",
      icon: RotateCw,
      onSelect: () => void reload(path),
    },
  ];

  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col">
      <div className="flex h-9 shrink-0 items-stretch border-b border-line pr-1.5">
        {back && (
          <Tip label="Back to the folder">
            <button
              type="button"
              aria-label="Back to the folder"
              onClick={showTree}
              className="my-auto ml-1.5 grid size-6 shrink-0 place-items-center rounded-[5px] text-fg-3 transition-colors hover:bg-glass-2 hover:text-fg"
            >
              <ArrowLeft className="size-3.5" strokeWidth={1.9} />
            </button>
          </Tip>
        )}
        <Tabs tabs={tabs} />
        {!tabs.room && !back && (
          <Tip label="New note">
            <Button
              size="icon-sm"
              aria-label="New note"
              className="my-auto"
              onClick={() => void newNote()}
            >
              <Plus />
            </Button>
          </Tip>
        )}
        <div className="flex shrink-0 items-center gap-0.5 pl-1">
          {dirty && !doc.newer && (
            <Tip label="Save" keys={[modKey, "S"]}>
              <Button
                size="icon-sm"
                aria-label="Save"
                disabled={saving === path}
                onClick={() => void save(path)}
                className="text-iris"
              >
                <Save />
              </Button>
            </Tip>
          )}
          {page && <PageViews />}
          {looks && (
            <Tip label={pretty ? "Edit" : "Preview"}>
              <Button
                size="icon-sm"
                aria-label={pretty ? "Edit" : "Preview"}
                onClick={() => setReading((r) => ({ ...r, [path]: !pretty }))}
              >
                {pretty ? <Pencil /> : <Eye />}
              </Button>
            </Tip>
          )}
          <Menu onOpenChange={(open) => open && setChosen(selectedLines(path))}>
            <MenuTrigger asChild>
              <Button size="icon-sm" aria-label="More for this file">
                <Ellipsis />
              </Button>
            </MenuTrigger>
            <MenuContent align="end" className="min-w-[210px]">
              <DropdownActions actions={more} />
            </MenuContent>
          </Menu>
        </div>
      </div>

      {(doc.newer || doc.gone) && (
        <div
          role="alert"
          className="flex shrink-0 flex-wrap items-center gap-x-2 gap-y-1.5 border-b border-line bg-amber/10 px-3 py-2 text-ui"
        >
          <TriangleAlert className="size-3.5 shrink-0 text-amber" strokeWidth={2} />
          <span className="min-w-0 flex-1 text-fg-2">
            {doc.gone
              ? "This file was deleted or moved. What you see is only here."
              : "This file changed on disk while you were editing it."}
          </span>
          {!doc.gone && (
            <Button size="xs" onClick={() => void reload(path)}>
              Load the new version
            </Button>
          )}
          <Button size="xs" variant="secondary" onClick={() => void save(path, true)}>
            {doc.gone ? "Save it again" : "Keep mine and save"}
          </Button>
        </div>
      )}

      {file.kind === "text" && !pretty ? (
        <Halves view={shown} path={path} root={root}>
          <Editor key={path} doc={doc} chatId={chatId} touched={touched} onCaret={setCaret} />
        </Halves>
      ) : (
        <Look doc={doc} looks={looks} />
      )}

      <div className="flex h-6 shrink-0 items-center gap-3 border-t border-line px-3 text-2xs text-fg-4">
        <button
          type="button"
          title={`${path}\nClick to copy`}
          onClick={() => copy(path, "Path copied")}
          className="min-w-0 truncate text-left transition-colors hover:text-fg-2 [direction:rtl]"
        >
          <bdi>{where === path ? shortened(path, home) : where}</bdi>
        </button>
        <span className="ml-auto flex shrink-0 items-center gap-3 tabular-nums">
          {file.garbled && <span className="text-amber">Not UTF-8, so only for reading</span>}
          {file.readOnly && !file.garbled && <span>Only for reading</span>}
          {file.kind !== "text" && <span>{size(file.size)}</span>}
          {file.kind === "text" && !pretty && caret && (
            <span>
              {caret.chosen > 0
                ? `${caret.chosen} selected`
                : `Line ${caret.line}, column ${caret.column}`}
            </span>
          )}
          {file.kind === "text" && !narrow && <span>{describe(name)?.name ?? "Plain text"}</span>}
          {file.crlf && !narrow && <span>CRLF</span>}
          <span className={dirty ? "text-amber" : undefined}>
            {saving === path ? "Saving" : dirty ? "Not saved" : "Saved"}
          </span>
        </span>
      </div>
    </div>
  );
}

const VIEWS = [
  { id: "code", label: "Code", hint: "Only the code", icon: Code },
  { id: "split", label: "Split", hint: "Code and page next to each other", icon: Columns2 },
  { id: "page", label: "Page", hint: "The page, like in a browser", icon: Globe },
] as const;

function PageViews() {
  const view = useFiles((s) => s.pageView);
  const { setPageView } = useFiles.getState();
  return (
    <div role="radiogroup" aria-label="View" className="mr-0.5 flex items-center">
      {VIEWS.map(({ id, label, hint, icon: Icon }) => {
        const on = view === id;
        return (
          <Tip key={id} label={hint}>
            {/* biome-ignore lint/a11y/useSemanticElements: buttons styled as a radio group */}
            <button
              type="button"
              role="radio"
              aria-checked={on}
              aria-label={label}
              onClick={() => setPageView(id)}
              className={cn(
                "flex h-6 items-center gap-1.5 rounded-[5px] px-1.5 text-2xs transition-colors",
                on ? "bg-glass-2 text-fg" : "text-fg-3 hover:text-fg",
              )}
            >
              <Icon className="size-3.5" strokeWidth={1.8} />
              {on && label}
            </button>
          </Tip>
        );
      })}
    </div>
  );
}

function Halves({
  view,
  path,
  root,
  children,
}: {
  view: "code" | "split" | "page";
  path: string;
  root: string | null;
  children: React.ReactNode;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [across, setAcross] = useState(true);
  const [share, setShare] = useState(0.5);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setAcross(el.clientWidth > 620));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  const half = "flex min-h-0 min-w-0 flex-col overflow-hidden";
  return (
    <div ref={box} className={cn("flex min-h-0 min-w-0 flex-1", !across && "flex-col")}>
      {view !== "page" && (
        <div className={half} style={{ flex: `${view === "split" ? share : 1} 1 0` }}>
          {children}
        </div>
      )}
      {view === "split" && (
        <Between
          flat={!across}
          label="Border between code and page"
          onShare={setShare}
          onReset={() => setShare(0.5)}
        />
      )}
      {view !== "code" && (
        <div className={half} style={{ flex: `${view === "split" ? 1 - share : 1} 1 0` }}>
          <Preview path={path} root={root} />
        </div>
      )}
    </div>
  );
}

function Look({ doc, looks }: { doc: Doc; looks: "text" | "picture" | null }) {
  const { file, path } = doc;
  const text = useFiles((s) => textOf(doc, s.drafts));
  if (looks === "text")
    return (
      <div className="min-h-0 flex-1 overflow-auto px-7 py-5">
        <div className="mx-auto max-w-[74ch]">
          <Markdown text={text} />
        </div>
      </div>
    );
  if (file.kind === "sound" || file.kind === "video")
    return <Player key={`${path} ${file.stamp}`} path={path} video={file.kind === "video"} />;
  const src =
    looks === "picture" ? `data:image/svg+xml;utf8,${encodeURIComponent(text)}` : file.image;
  if (src)
    return (
      <div className="grid min-h-0 flex-1 place-items-center overflow-auto bg-[repeating-conic-gradient(var(--glass-2)_0_25%,transparent_0_50%)] bg-[length:18px_18px] p-6">
        <img src={src} alt={nameOf(path)} className="max-h-full max-w-full" />
      </div>
    );
  return (
    <div className="flex flex-1 flex-col items-center justify-center gap-3 px-8 text-center">
      <FileQuestion className="size-6 text-fg-4" strokeWidth={1.5} />
      <p className="max-w-[36ch] text-ui text-fg-3">
        {file.kind === "too_large"
          ? `This file is ${size(file.size)}, too large to open here.`
          : "This kind of file can't be shown here."}
      </p>
      <Button
        size="sm"
        variant="secondary"
        onClick={() => fileIpc.show(path, true).catch((e) => toast.error(errorMessage(e)))}
      >
        Open with another app
      </Button>
    </div>
  );
}

export function CloseDialog() {
  const path = useFiles((s) => s.closing);
  const { close, keepOpen, save } = useFiles.getState();
  return (
    <Dialog open={!!path} onOpenChange={(open) => !open && keepOpen()}>
      <DialogContent className="w-[400px] p-5">
        <DialogTitle className="text-chat font-medium text-fg">
          Save {path ? nameOf(path) : "this file"} before closing?
        </DialogTitle>
        <DialogDescription className="mt-1.5 text-ui text-fg-3">
          Without saving, your last changes to it are lost.
        </DialogDescription>
        <div className="mt-5 flex justify-end gap-1.5">
          <Button size="sm" onClick={keepOpen}>
            Cancel
          </Button>
          <Button size="sm" variant="danger" onClick={() => path && close(path, true)}>
            Don't save
          </Button>
          <Button
            size="sm"
            variant="primary"
            onClick={async () => {
              if (path && (await save(path))) close(path, true);
              else keepOpen();
            }}
          >
            Save
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
