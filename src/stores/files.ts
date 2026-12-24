import { toast } from "sonner";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { isVisible, placeOf } from "@/lib/arrange";
import { errorMessage, fileIpc } from "@/lib/ipc";
import { between, isInside, moved, nameOf, parentOf, stripLine } from "@/lib/paths";
import { inTauri } from "@/lib/platform";
import type { FilePlace, OpenFile } from "@/lib/types";
import { useChats } from "./chats";
import { arrangementOf, fitNow, useUi } from "./ui";

export interface Doc {
  path: string;
  file: OpenFile;
  newer?: boolean;
  gone?: boolean;
  seen?: string;
}

export type PageView = "code" | "split" | "page";

export const TREE_W = 252;
export const MIN_TREE = 150;
export const MAX_TREE = 620;

interface Draft {
  text: string;
  hash: string;
}

export interface Jump {
  path: string;
  line: number;
  n: number;
}

interface FilesState {
  root: string | null;
  recent: string[];
  places: FilePlace[];
  expanded: Record<string, boolean>;
  docs: Doc[];
  active: string | null;
  drafts: Record<string, Draft>;
  dirty: Record<string, boolean>;
  saving: string | null;
  closing: string | null;
  jump: Jump | null;
  pane: "tree" | "doc";
  last: { paths: string[]; active: string | null; pane: "tree" | "doc" } | null;
  wrap: boolean;
  treeWidth: number;
  pageView: PageView;
  version: number;

  setRoot: (path: string, remember?: boolean) => void;
  loadPlaces: () => Promise<void>;
  restore: () => Promise<void>;
  toggle: (path: string, open?: boolean) => void;
  open: (path: string, line?: number) => Promise<boolean>;
  activate: (path: string) => void;
  showTree: () => void;
  changed: (path: string, text: string) => void;
  save: (path: string, force?: boolean) => Promise<boolean>;
  saveCopy: (path: string, to: string) => Promise<void>;
  reload: (path: string) => Promise<void>;
  close: (path: string, force?: boolean) => void;
  keepOpen: () => void;
  check: () => Promise<void>;
  setWrap: (wrap: boolean) => void;
  setTreeWidth: (width: number) => void;
  setPageView: (view: PageView) => void;
  renamed: (from: string, to: string) => void;
  removed: (path: string) => void;
  touch: () => void;
}

const MAX_RECENT = 6;
const MAX_REOPENED = 10;
const MAX_DRAFT = 400_000;
let jumps = 0;
let restored = false;

export const textOf = (d: Doc, drafts: Record<string, Draft>) =>
  drafts[d.path]?.text ?? d.file.text ?? "";

const here = () => {
  const { chats, activeChatId, draft } = useChats.getState();
  const chat = chats.find((c) => c.id === activeChatId);
  return { chatId: chat?.id, projectIds: chat?.projectIds ?? draft.projectIds };
};

const without = <T>(map: Record<string, T>, key: string) => {
  const { [key]: _, ...rest } = map;
  return rest;
};

export const useFiles = create<FilesState>()(
  persist(
    (set, get) => {
      const patch = (path: string, next: Partial<Doc>) =>
        set((s) => ({ docs: s.docs.map((d) => (d.path === path ? { ...d, ...next } : d)) }));

      return {
        root: null,
        recent: [],
        places: [],
        expanded: {},
        docs: [],
        active: null,
        drafts: {},
        dirty: {},
        saving: null,
        closing: null,
        jump: null,
        pane: "tree",
        last: null,
        wrap: false,
        treeWidth: TREE_W,
        pageView: "code",
        version: 0,

        setRoot: (root, remember = true) =>
          set((s) => ({
            root,
            recent: remember
              ? [root, ...s.recent.filter((p) => p !== root)].slice(0, MAX_RECENT)
              : s.recent,
          })),

        loadPlaces: async () => {
          if (!inTauri) return;
          const { chatId, projectIds } = here();
          try {
            const places = await fileIpc.places(projectIds, chatId);
            set((s) => ({ places, root: s.root ?? places[0]?.path ?? null }));
          } catch (e) {
            toast.error(errorMessage(e));
          }
        },

        restore: async () => {
          if (restored || !inTauri) return;
          restored = true;
          const { drafts, last, docs } = get();
          const wanted = [...new Set([...(last?.paths ?? []), ...Object.keys(drafts)])];
          const stamps = await fileIpc.stamps(wanted).catch(() => []);
          const there = wanted.filter((p, i) => stamps[i] || drafts[p]);
          const before = { active: get().active, pane: get().pane };
          for (const path of there) if (stamps[wanted.indexOf(path)]) await get().open(path);
          const open = (p: string | null | undefined) => get().docs.some((d) => d.path === p);
          if (docs.length > 0 || !last) set(before);
          else if (open(last.active)) set({ active: last.active, pane: last.pane });
          else set({ pane: "tree" });
        },

        toggle: (path, open) =>
          set((s) => ({ expanded: { ...s.expanded, [path]: open ?? !s.expanded[path] } })),

        open: async (path, line) => {
          const known = get().docs.find((d) => d.path === path && !d.gone);
          if (!known) {
            try {
              const file = await fileIpc.open(path);
              set((s) => {
                const draft = s.drafts[path];
                const doc: Doc = { path, file, newer: !!draft && draft.hash !== file.hash };
                return {
                  docs: s.docs.some((d) => d.path === path)
                    ? s.docs.map((d) => (d.path === path ? doc : d))
                    : [...s.docs, doc],
                  dirty: draft ? { ...s.dirty, [path]: true } : s.dirty,
                };
              });
            } catch (e) {
              toast.error(errorMessage(e));
              return false;
            }
          }
          set((s) => {
            const { root } = s;
            const expanded = { ...s.expanded };
            if (root && isInside(path, root))
              for (const p of between(path, root)) expanded[p] = true;
            return {
              active: path,
              pane: "doc",
              expanded,
              jump: line ? { path, line, n: ++jumps } : s.jump,
            };
          });
          return true;
        },

        activate: (path) => set({ active: path, pane: "doc" }),
        showTree: () => set({ pane: "tree" }),

        changed: (path, text) =>
          set((s) => {
            const doc = s.docs.find((d) => d.path === path);
            if (!doc) return {};
            if (text === doc.file.text && !doc.newer && !doc.gone)
              return { dirty: without(s.dirty, path), drafts: without(s.drafts, path) };
            return {
              dirty: s.dirty[path] ? s.dirty : { ...s.dirty, [path]: true },
              drafts: { ...s.drafts, [path]: { text, hash: doc.file.hash } },
            };
          }),

        save: async (path, force = false) => {
          const doc = get().docs.find((d) => d.path === path);
          if (doc?.file.kind !== "text" || doc.file.readOnly) return false;
          if (!force && !get().dirty[path] && !doc.gone) return true;
          const text = textOf(doc, get().drafts);
          const { crlf, bom, stamp, hash } = doc.file;
          set({ saving: path });
          try {
            const done = await fileIpc.save(
              { path, text, crlf, bom, known: force ? undefined : { stamp, hash } },
              here().chatId,
            );
            if (done.conflict) {
              patch(path, { newer: true });
              return false;
            }
            const file = { ...doc.file, text, stamp: done.stamp, hash: done.hash };
            patch(path, { file, newer: false, gone: false, seen: undefined });
            set((s) => {
              const typed = s.drafts[path];
              if (typed && typed.text !== text)
                return { drafts: { ...s.drafts, [path]: { ...typed, hash: done.hash } } };
              return { dirty: without(s.dirty, path), drafts: without(s.drafts, path) };
            });
            return true;
          } catch (e) {
            toast.error(errorMessage(e));
            return false;
          } finally {
            set({ saving: null });
          }
        },

        saveCopy: async (path, to) => {
          const doc = get().docs.find((d) => d.path === path);
          if (!doc) return;
          try {
            if (doc.file.kind === "text" && !doc.file.garbled) {
              const { crlf, bom } = doc.file;
              await fileIpc.save({ path: to, text: textOf(doc, get().drafts), crlf, bom });
            } else {
              await fileIpc.copy(path, to);
            }
            get().touch();
            toast.success(`Saved a copy as ${nameOf(to)}`, {
              action: { label: "Open", onClick: () => void get().open(to) },
            });
          } catch (e) {
            toast.error(errorMessage(e));
          }
        },

        reload: async (path) => {
          try {
            const file = await fileIpc.open(path);
            set((s) => ({ dirty: without(s.dirty, path), drafts: without(s.drafts, path) }));
            patch(path, { file, newer: false, gone: false, seen: undefined });
          } catch (e) {
            toast.error(errorMessage(e));
          }
        },

        close: (path, force = false) => {
          if (get().dirty[path] && !force) {
            set({ closing: path, active: path });
            return;
          }
          set((s) => {
            const at = s.docs.findIndex((d) => d.path === path);
            const docs = s.docs.filter((d) => d.path !== path);
            const next = s.active === path ? docs[Math.min(at, docs.length - 1)]?.path : s.active;
            return {
              docs,
              active: next ?? null,
              pane: docs.length > 0 ? s.pane : "tree",
              closing: null,
              dirty: without(s.dirty, path),
              drafts: without(s.drafts, path),
            };
          });
        },

        keepOpen: () => set({ closing: null }),

        check: async () => {
          const { docs } = get();
          if (docs.length === 0 || !inTauri) return;
          let stamps: (string | null)[];
          try {
            stamps = await fileIpc.stamps(docs.map((d) => d.path));
          } catch {
            return;
          }
          for (const [i, d] of docs.entries()) {
            const now = stamps[i];
            const doc = get().docs.find((x) => x.path === d.path);
            if (!doc || get().saving === d.path || doc.file.stamp !== d.file.stamp) continue;
            if (now === null) {
              if (!doc.gone) patch(d.path, { gone: true });
              continue;
            }
            if (now === (doc.seen ?? doc.file.stamp) && !doc.gone) continue;
            const file = await fileIpc.open(d.path).catch(() => null);
            if (!file) continue;
            const same = file.hash === doc.file.hash;
            if (get().dirty[d.path] && !same)
              patch(d.path, { newer: true, gone: false, seen: file.stamp });
            else patch(d.path, { gone: false, file, seen: undefined });
          }
        },

        setWrap: (wrap) => set({ wrap }),
        setTreeWidth: (width) =>
          set({ treeWidth: Math.round(Math.max(MIN_TREE, Math.min(MAX_TREE, width))) }),
        setPageView: (pageView) => set({ pageView }),

        renamed: (from, to) =>
          set((s) => {
            const at = (p: string) => moved(p, from, to);
            const keys = <T>(map: Record<string, T>) =>
              Object.fromEntries(Object.entries(map).map(([k, v]) => [at(k), v]));
            return {
              docs: s.docs.map((d) => ({
                ...d,
                path: at(d.path),
                file: { ...d.file, path: at(d.file.path) },
              })),
              active: s.active && at(s.active),
              dirty: keys(s.dirty),
              drafts: keys(s.drafts),
              expanded: keys(s.expanded),
              version: s.version + 1,
            };
          }),

        removed: (path) => {
          for (const d of get().docs)
            if (isInside(d.path, path) && !get().dirty[d.path]) get().close(d.path, true);
          get().touch();
        },

        touch: () => set((s) => ({ version: s.version + 1 })),
      };
    },
    {
      name: "zowncode.files",
      version: 1,
      partialize: (s) => ({
        recent: s.recent,
        last: restored
          ? {
              paths: s.docs.map((d) => d.path).slice(-MAX_REOPENED),
              active: s.active,
              pane: s.pane,
            }
          : s.last,
        wrap: s.wrap,
        treeWidth: s.treeWidth,
        drafts: Object.fromEntries(
          Object.entries(s.drafts).filter(([, d]) => d.text.length <= MAX_DRAFT),
        ),
      }),
    },
  ),
);

export function placeFor(path: string, places: FilePlace[], root: string | null): string | null {
  if (root && isInside(path, root)) return root;
  const fits = places
    .filter((p) => (p.kind === "project" || p.kind === "used") && isInside(path, p.path))
    .sort((a, b) => b.path.length - a.path.length);
  return fits[0]?.path ?? parentOf(path);
}

export function showFiles(panel: "files" | "editor" = "files") {
  const ui = useUi.getState();
  if (ui.view !== "chat") ui.setView("chat");
  ui.showPanel(panel);
}

export function showEditor() {
  const ui = useUi.getState();
  if (ui.view !== "chat" || ui.bigPanel === "files") return;
  const before = arrangementOf(ui);
  if (!placeOf(before, "editor")) return;
  if (!isVisible(before, "editor")) ui.showPanel("editor");
  const at = placeOf(arrangementOf(useUi.getState()), "editor");
  if (at && fitNow()[at.side] === 0) ui.setBigPanel("editor");
}

export async function openAndShow(path: string, line?: number) {
  if (await useFiles.getState().open(path, line)) showEditor();
}

export async function openInPanel(path: string, line?: number) {
  showFiles("editor");
  const known = useFiles
    .getState()
    .places.some((p) => p.kind === "project" && isInside(path, p.path));
  if (!known) await useFiles.getState().loadPlaces();
  const files = useFiles.getState();
  const root = placeFor(path, files.places, files.root);
  if (root && root !== files.root) files.setRoot(root);
  await files.open(path, line);
}

export async function openNamed(name: string, line?: number): Promise<boolean> {
  if (!inTauri) return false;
  const at = stripLine(name);
  const { chatId, projectIds } = here();
  try {
    const [path] = await fileIpc.locate([name], projectIds, chatId);
    if (!path) {
      toast.error(`${nameOf(at.path)} isn't there anymore.`);
      return false;
    }
    await openInPanel(path, line ?? at.line);
    return true;
  } catch (e) {
    toast.error(errorMessage(e));
    return false;
  }
}
