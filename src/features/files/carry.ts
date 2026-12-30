import { Channel } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { toast } from "sonner";
import { create } from "zustand";
import { errorMessage, fileIpc } from "@/lib/ipc";
import { nameOf, parentOf } from "@/lib/paths";
import { inTauri } from "@/lib/platform";
import type { Clash, Placed } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { useFiles } from "@/stores/files";
import { useUi } from "@/stores/ui";
import { openFileWindow, openProjectWindow } from "@/stores/windows";
import { addFolders } from "../projects/adding";
import { mentionFiles } from "./mention";

export type Over = { kind: "folder"; path: string } | { kind: "projects" } | { kind: "chat" };

interface Waiting {
  paths: string[];
  folder: string;
  moves: boolean;
}

interface Carry {
  inside: string[] | null;
  over: Over | null;
  clash: Waiting | null;
}

export const DROPPED = "zown:dropped";
const START = 6;
const OPEN_AFTER = 650;
const EDGE = 30;

export const useCarry = create<Carry>()(() => ({ inside: null, over: null, clash: null }));

const windows = () => /Windows/i.test(navigator.userAgent);

function toPage(p: { x: number; y: number }) {
  const by = windows() ? window.devicePixelRatio : useUi.getState().zoom;
  return { x: p.x / by, y: p.y / by };
}

function under(x: number, y: number): { over: Over; el: HTMLElement | null } {
  const el = document.elementFromPoint(x, y);
  const folder = el?.closest<HTMLElement>("[data-drop-folder]");
  if (folder?.dataset.dropFolder)
    return { over: { kind: "folder", path: folder.dataset.dropFolder }, el: folder };
  if (el?.closest("[data-drop-projects]")) return { over: { kind: "projects" }, el: null };
  return { over: { kind: "chat" }, el: null };
}

const same = (a: Over | null, b: Over | null) =>
  a?.kind === b?.kind && (a?.kind !== "folder" || (b?.kind === "folder" && a.path === b.path));

let opener: ReturnType<typeof setTimeout> | undefined;
let roller: ReturnType<typeof setInterval> | undefined;

function calm() {
  clearTimeout(opener);
  clearInterval(roller);
  roller = undefined;
}

function moveOver(x: number, y: number) {
  const { over, el } = under(x, y);
  const before = useCarry.getState().over;
  if (!same(before, over)) {
    clearTimeout(opener);
    useCarry.setState({ over });
    if (over.kind === "folder" && !useFiles.getState().expanded[over.path])
      opener = setTimeout(() => useFiles.getState().toggle(over.path, true), OPEN_AFTER);
  }
  clearInterval(roller);
  const box = el?.closest<HTMLElement>("[data-tree-scroll]");
  if (!box) return;
  const r = box.getBoundingClientRect();
  const by = y < r.top + EDGE ? -7 : y > r.bottom - EDGE ? 7 : 0;
  if (by) roller = setInterval(() => box.scrollBy(0, by), 16);
}

const many = (n: number) => `${n} files`;
const titled = (list: Placed[]) => (list.length === 1 ? nameOf(list[0].to) : many(list.length));

async function takeBack(done: Placed[]) {
  try {
    for (const p of done.toReversed()) {
      const at = await fileIpc.move(p.to, p.from);
      useFiles.getState().renamed(p.to, at);
    }
  } catch (e) {
    toast.error(errorMessage(e));
  }
  useFiles.getState().touch();
}

export async function placeIn(want: Waiting, clash: Clash) {
  try {
    const { done, taken } = await fileIpc.place(want.paths, want.folder, want.moves, clash);
    const files = useFiles.getState();
    if (done.length > 0) {
      if (want.moves) for (const p of done) files.renamed(p.from, p.to);
      else files.touch();
      if (want.folder !== files.root) files.toggle(want.folder, true);
      toast.success(
        `${want.moves ? "Moved" : "Copied"} ${titled(done)} to ${nameOf(want.folder)}`,
        want.moves ? { action: { label: "Undo", onClick: () => void takeBack(done) } } : undefined,
      );
    }
    if (taken.length > 0) useCarry.setState({ clash: { ...want, paths: taken } });
  } catch (e) {
    useFiles.getState().touch();
    toast.error(errorMessage(e));
  }
}

function drop(paths: string[], x: number, y: number) {
  const { inside } = useCarry.getState();
  const { over } = under(x, y);
  calm();
  useCarry.setState({ inside: null, over: null });
  if (paths.length === 0) return;
  if (over.kind === "folder") {
    if (inside && paths.every((p) => parentOf(p) === over.path)) return;
    void placeIn({ paths, folder: over.path, moves: !!inside }, "ask");
  } else if (over.kind === "projects") void addFolders(paths);
  else if (inside) mentionFiles(inside);
  else window.dispatchEvent(new CustomEvent(DROPPED, { detail: paths }));
}

let started = false;

export function startCarry() {
  if (started || !inTauri) return;
  started = true;
  void getCurrentWebview().onDragDropEvent((e) => {
    const p = e.payload;
    if (p.type === "leave") {
      calm();
      useCarry.setState({ over: null });
      return;
    }
    const { x, y } = toPage(p.position);
    if (p.type === "drop") drop(p.paths, x, y);
    else moveOver(x, y);
  });
}

let carried = false;
export const wasCarried = () => carried;

export async function lift(path: string, dir: boolean) {
  if (!dir) return void openFileWindow(path);
  const project = await useChats.getState().addProject(path);
  if (project) await openProjectWindow(project.id);
}

export function carryFrom(e: React.MouseEvent, path: string, dir = false) {
  carried = false;
  if (e.button !== 0 || !inTauri) return;
  const from = { x: e.clientX, y: e.clientY };
  const end = () => {
    window.removeEventListener("mousemove", move);
    window.removeEventListener("mouseup", end);
  };
  const move = (m: MouseEvent) => {
    if (Math.hypot(m.clientX - from.x, m.clientY - from.y) < START) return;
    end();
    carried = true;
    useCarry.setState({ inside: [path] });
    const done = new Channel<boolean>();
    const over = () =>
      setTimeout(() => {
        calm();
        useCarry.setState({ inside: null, over: null });
        useFiles.getState().touch();
      }, 120);
    done.onmessage = (nowhere) => {
      over();
      if (nowhere) void lift(path, dir);
    };
    fileIpc.dragOut([path], done).catch((err) => {
      over();
      toast.error(errorMessage(err));
    });
  };
  window.addEventListener("mousemove", move);
  window.addEventListener("mouseup", end);
}
