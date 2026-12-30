import { useMemo } from "react";
import { toast } from "sonner";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { type Arrangement, isVisible, type PanelId, placeOf } from "@/lib/arrange";
import { errorMessage, fileIpc } from "@/lib/ipc";
import { between, isInside, moved, nameOf, parentOf, stripLine } from "@/lib/paths";
import { inTauri } from "@/lib/platform";
import type { FilePlace, OpenFile } from "@/lib/types";
import { IS_PANEL, keptByMain, SPEC } from "@/lib/windows";
import { useChats } from "./chats";
import { arrangementOf, fitNow, useUi } from "./ui";
import { editorWindow, home, sendTo } from "./windows";

export interface Doc {
  path: string;
  file: OpenFile;
  newer?: boolean;
  gone?: boolean;
  seen?: string;
  quiet?: boolean;
}

export interface Room {
  paths: string[];
  active: string | null;
  at: number;
}

export type Scope = "all" | "chat";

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
  column?: number;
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
  rooms: Record<string, Room>;

  load: (path: string, quiet?: boolean) => Promise<boolean>;
  enterRoom: (id: string) => Promise<void>;
  moveRoom: (from: string, to: string) => void;
  pickIn: (id: string, path: string) => void;
  leaveRoom: (id: string, path: string, force?: boolean) => void;
  setRoot: (path: string, remember?: boolean) => void;
  loadPlaces: () => Promise<void>;
  restore: () => Promise<void>;
  toggle: (path: string, open?: boolean) => void;
  open: (path: string, line?: number, column?: number) => Promise<boolean>;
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
const MAX_ROOMS = 60;
const MAX_IN_ROOM = 12;
let jumps = 0;
let restored = false;

export const textOf = (d: Doc, drafts: Record<string, Draft>) =>
  drafts[d.path]?.text ?? d.file.text ?? "";

const here = () => {
  const { chats, activeChatId, draft } = useChats.getState();
  const chat = chats.find((c) => c.id === activeChatId);
  return { chatId: chat?.id, projectIds: chat?.projectIds ?? draft.projectIds };
};

export const roomIn = (s: { activeChatId: string | null; draft: { projectIds: string[] } }) =>
  s.activeChatId ?? `new:${s.draft.projectIds[0] ?? ""}`;

const put = (rooms: Record<string, Room>, id: string, path: string): Record<string, Room> => {
  const before = rooms[id]?.paths ?? [];
  const paths = before.includes(path) ? before : [...before, path].slice(-MAX_IN_ROOM);
  return { ...rooms, [id]: { paths, active: path, at: Date.now() } };
};

const taken = (room: Room, path: string): Room => {
  const at = room.paths.indexOf(path);
  const paths = room.paths.filter((p) => p !== path);
  const next = room.active === path ? paths[Math.min(at, paths.length - 1)] : room.active;
  return { ...room, paths, active: next ?? null };
};

const takenFromAll = (rooms: Record<string, Room>, path: string) =>
  Object.fromEntries(
    Object.entries(rooms).map(([id, r]) => [id, r.paths.includes(path) ? taken(r, path) : r]),
  );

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
        rooms: {},

        load: async (path, quiet = false) => {
          const show = () =>
            set((s) => ({
              docs: s.docs.map((d) => (d.path === path && !quiet ? { ...d, quiet: false } : d)),
            }));
          const there = () => get().docs.some((d) => d.path === path);
          if (there()) {
            show();
            return true;
          }
          const file = await fileIpc.open(path).catch(() => null);
          if (there()) {
            show();
            return true;
          }
          if (!file) return false;
          set((s) => {
            const draft = s.drafts[path];
            const doc: Doc = { path, file, quiet, newer: !!draft && draft.hash !== file.hash };
            return {
              docs: [...s.docs, doc],
              dirty: draft ? { ...s.dirty, [path]: true } : s.dirty,
            };
          });
          return true;
        },

        enterRoom: async (id) => {
          const room = get().rooms[id];
          if (!room || !inTauri) return;
          for (const path of room.paths) {
            if (get().docs.some((d) => d.path === path)) continue;
            if (!(await get().load(path, true)))
              set((s) => ({ rooms: takenFromAll(s.rooms, path) }));
          }
        },

        moveRoom: (from, to) =>
          set((s) => {
            const room = s.rooms[from];
            return room ? { rooms: { ...without(s.rooms, from), [to]: room } } : {};
          }),

        pickIn: (id, path) => set((s) => ({ rooms: put(s.rooms, id, path) })),

        leaveRoom: (id, path, force = false) => {
          const doc = get().docs.find((d) => d.path === path);
          if (doc?.quiet && get().dirty[path] && !force) {
            set({ closing: path });
            return;
          }
          set((s) => {
            const room = s.rooms[id];
            if (!room) return {};
            const rooms = { ...s.rooms, [id]: taken(room, path) };
            const used = Object.values(rooms).some((r) => r.paths.includes(path));
            const drop = doc?.quiet && !used;
            return {
              rooms,
              closing: null,
              ...(drop && {
                docs: s.docs.filter((d) => d.path !== path),
                dirty: without(s.dirty, path),
                drafts: without(s.drafts, path),
              }),
            };
          });
        },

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
          if (SPEC?.path) return;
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

        open: async (path, line, column) => {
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
            const room = roomIn(useChats.getState());
            const expanded = { ...s.expanded };
            if (root && isInside(path, root))
              for (const p of between(path, root)) expanded[p] = true;
            return {
              active: path,
              pane: "doc",
              docs: known?.quiet
                ? s.docs.map((d) => (d.path === path ? { ...d, quiet: false } : d))
                : s.docs,
              rooms: put(s.rooms, room, path),
              expanded,
              jump: line ? { path, line, column, n: ++jumps } : s.jump,
            };
          });
          return true;
        },

        activate: (path) => set({ active: path, pane: "doc" }),
        showTree: () => set({ pane: "tree" }),

        changed: (path, text) =>
          set((s) => {
            const doc = s.docs.find((d) => d.path === path);
            if (!doc || text === textOf(doc, s.drafts)) return {};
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
            const tabs = s.docs.filter((d) => !d.quiet || d.path === path);
            const at = tabs.findIndex((d) => d.path === path);
            const rest = tabs.filter((d) => d.path !== path);
            const docs = s.docs.filter((d) => d.path !== path);
            const next = s.active === path ? rest[Math.min(at, rest.length - 1)]?.path : s.active;
            return {
              docs,
              rooms: takenFromAll(s.rooms, path),
              active: next ?? null,
              pane: rest.length > 0 ? s.pane : "tree",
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
              rooms: Object.fromEntries(
                Object.entries(s.rooms).map(([id, r]) => [
                  id,
                  { ...r, paths: r.paths.map(at), active: r.active && at(r.active) },
                ]),
              ),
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
      storage: keptByMain(),
      version: 1,
      partialize: (s) => ({
        recent: s.recent,
        last: restored
          ? {
              paths: s.docs
                .filter((d) => !d.quiet)
                .map((d) => d.path)
                .slice(-MAX_REOPENED),
              active: s.active,
              pane: s.pane,
            }
          : s.last,
        wrap: s.wrap,
        treeWidth: s.treeWidth,
        rooms: Object.fromEntries(
          Object.entries(s.rooms)
            .filter(([, r]) => r.paths.length > 0)
            .sort(([, a], [, b]) => b.at - a.at)
            .slice(0, MAX_ROOMS),
        ),
        drafts: Object.fromEntries(
          Object.entries(s.drafts).filter(([, d]) => d.text.length <= MAX_DRAFT),
        ),
      }),
    },
  ),
);

useChats.subscribe((s, before) => {
  const id = s.activeChatId;
  if (!id || before.activeChatId || before.chats.some((c) => c.id === id)) return;
  useFiles.getState().moveRoom(roomIn(before), id);
});

export interface Tabs {
  docs: Doc[];
  active: string | null;
  room: string | null;
}

const NO_ROOM: Room = { paths: [], active: null, at: 0 };

export function useTabs(scope: Scope): Tabs {
  const room = useChats(roomIn);
  const all = useFiles((s) => s.docs);
  const active = useFiles((s) => s.active);
  const { paths, active: here } = useFiles((s) => s.rooms[room] ?? NO_ROOM);
  return useMemo(() => {
    if (scope === "all") return { docs: all.filter((d) => !d.quiet), active, room: null };
    const docs = paths.flatMap((p) => all.find((d) => d.path === p) ?? []);
    const shown = docs.some((d) => d.path === here) ? here : (docs.at(-1)?.path ?? null);
    return { docs, active: shown, room };
  }, [scope, all, active, paths, here, room]);
}

export const showTab = (tabs: Tabs, path: string) =>
  tabs.room ? useFiles.getState().pickIn(tabs.room, path) : useFiles.getState().activate(path);

export const closeTab = (tabs: Tabs, path: string) =>
  tabs.room ? useFiles.getState().leaveRoom(tabs.room, path) : useFiles.getState().close(path);

export function placeFor(path: string, places: FilePlace[], root: string | null): string | null {
  if (root && isInside(path, root)) return root;
  const fits = places
    .filter((p) => (p.kind === "project" || p.kind === "used") && isInside(path, p.path))
    .sort((a, b) => b.path.length - a.path.length);
  return fits[0]?.path ?? parentOf(path);
}

const EDITORS: PanelId[] = ["editor", "project-editor"];

function editorIn(a: Arrangement): PanelId {
  return (
    EDITORS.find((id) => isVisible(a, id)) ?? EDITORS.find((id) => !!placeOf(a, id)) ?? "editor"
  );
}

export function showFiles(panel: "files" | "editor" = "files") {
  const ui = useUi.getState();
  if (ui.view !== "chat") ui.setView("chat");
  ui.showPanel(panel === "editor" ? editorIn(arrangementOf(ui)) : panel);
}

export function showEditor() {
  const ui = useUi.getState();
  if (ui.view !== "chat" || ui.bigPanel === "files") return;
  const before = arrangementOf(ui);
  const panel = editorIn(before);
  if (!placeOf(before, panel)) return;
  if (!isVisible(before, panel)) ui.showPanel(panel);
  const at = placeOf(arrangementOf(useUi.getState()), panel);
  if (at && fitNow()[at.side] === 0) ui.setBigPanel(panel);
}

function elsewhere(): string | undefined {
  if (SPEC?.path) return undefined;
  const editor = editorWindow();
  if (editor) return editor.id;
  if (!IS_PANEL || SPEC?.panel === "editor" || SPEC?.panel === "project-editor") return undefined;
  const a = arrangementOf(useUi.getState());
  const alone = SPEC?.panel === "files" && !EDITORS.some((id) => placeOf(a, id));
  return alone ? undefined : home();
}

export async function openAndShow(path: string, line?: number) {
  const other = elsewhere();
  if (other) return sendTo(other, { do: "open", path, line });
  if ((await useFiles.getState().open(path, line)) && !IS_PANEL) showEditor();
}

export async function openInPanel(path: string, line?: number, column?: number) {
  const other = elsewhere();
  if (other) return sendTo(other, { do: "open", path, line, column });
  if (!IS_PANEL) showFiles("editor");
  const known = useFiles
    .getState()
    .places.some((p) => p.kind === "project" && isInside(path, p.path));
  if (!known) await useFiles.getState().loadPlaces();
  const files = useFiles.getState();
  const root = placeFor(path, files.places, files.root);
  if (root && root !== files.root) files.setRoot(root);
  await files.open(path, line, column);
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
