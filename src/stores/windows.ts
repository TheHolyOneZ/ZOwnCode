import { toast } from "sonner";
import { create } from "zustand";
import { metaOf } from "@/features/panels/meta";
import { type PanelId, placeOf, removed } from "@/lib/arrange";
import { errorMessage, ipc } from "@/lib/ipc";
import { nameOf } from "@/lib/paths";
import { inTauri } from "@/lib/platform";
import { call, IS_PANEL, LABEL, type PanelSpot, SPEC, type WindowSpec } from "@/lib/windows";
import { useChats } from "./chats";
import { arrangementOf, useUi } from "./ui";

export interface At {
  x: number;
  y: number;
}

interface WindowsState {
  list: WindowSpec[];
}

export const useWindows = create<WindowsState>()(() => ({ list: SPEC ? [SPEC] : [] }));

export const learn = (spec: WindowSpec) =>
  useWindows.setState((s) =>
    s.list.some((w) => w.id === spec.id) ? {} : { list: [...s.list, spec] },
  );

type Fresh = Omit<WindowSpec, "id" | "from">;

async function open(spec: Fresh, title: string, size: [number, number], at?: At) {
  if (!inTauri) return undefined;
  const whole = { ...spec, from: LABEL };
  try {
    const id = await ipc.openWindow({
      spec: whole,
      title,
      width: size[0],
      height: size[1],
      leastWidth: spec.kind === "panel" ? 260 : 720,
      leastHeight: spec.kind === "panel" ? 180 : 480,
      ...(at && { x: Math.round(at.x - 120), y: Math.round(at.y - 18) }),
    });
    learn({ ...whole, id });
    return id;
  } catch (e) {
    toast.error(errorMessage(e));
    return undefined;
  }
}

export async function reopenWindow(spec: WindowSpec) {
  const { id: _, from: __, ...rest } = spec;
  const { chats, projects } = useChats.getState();
  if (rest.chatId && !chats.some((c) => c.id === rest.chatId)) rest.chatId = undefined;
  if (rest.scoped && !projects.some((p) => p.id === rest.projectId)) return;
  if (rest.kind === "panel" && rest.panel && !rest.path) {
    const { label } = metaOf(rest.panel, useUi.getState().ownWidgets);
    await open(rest, label, PANEL_SIZE[rest.panel] ?? [360, 480]);
    return;
  }
  const title = rest.path ? nameOf(rest.path) : "ZOwnCode";
  await open(rest, title, rest.path ? [860, 720] : appSize());
}

const appSize = (): [number, number] => [
  Math.max(900, Math.min(1380, Math.round(window.innerWidth * 0.86))),
  Math.max(620, Math.min(900, Math.round(window.innerHeight * 0.92))),
];

export function openChat(chatId: string, at?: At) {
  const chat = useChats.getState().chats.find((c) => c.id === chatId);
  return open({ kind: "app", chatId }, chat?.title ?? "ZOwnCode", appSize(), at);
}

export function openProjectWindow(projectId: string, at?: At) {
  const p = useChats.getState().projects.find((x) => x.id === projectId);
  return open({ kind: "app", projectId, scoped: true }, p?.name ?? "ZOwnCode", appSize(), at);
}

export const openEmpty = () => open({ kind: "app" }, "ZOwnCode", appSize());

export function openHere() {
  const { activeChatId } = useChats.getState();
  return activeChatId ? openChat(activeChatId) : openEmpty();
}

const PANEL_SIZE: Partial<Record<PanelId, [number, number]>> = {
  editor: [860, 720],
  "project-editor": [860, 720],
  page: [1100, 820],
  terminal: [820, 520],
  files: [420, 720],
  changes: [680, 760],
  clock: [340, 220],
};

export async function eject(panel: PanelId, at?: At) {
  const ui = useUi.getState();
  const a = arrangementOf(ui);
  const place = placeOf(a, panel);
  const spot: PanelSpot | undefined = place
    ? {
        side: place.side,
        group: place.group,
        alone: a[place.side].groups[place.group].tabs.length === 1,
      }
    : undefined;
  const { label } = metaOf(panel, ui.ownWidgets);
  const { activeChatId, draft } = useChats.getState();
  const made = await open(
    {
      kind: "panel",
      panel,
      spot,
      chatId: activeChatId ?? undefined,
      projectId: draft.projectIds[0],
    },
    label,
    PANEL_SIZE[panel] ?? [360, 480],
    at,
  );
  if (!made) return;
  if (ui.bigPanel === panel) ui.setBigPanel(null);
  if (place) useUi.getState().arrange((x) => removed(x, panel));
}

export const openFileWindow = (path: string, at?: At) =>
  open({ kind: "panel", panel: "editor", path }, nameOf(path), [860, 720], at);

let homeLabel = SPEC?.from ?? LABEL;
export const home = () => (IS_PANEL ? homeLabel : LABEL);
export const moveHome = (label: string) => {
  homeLabel = label;
};

const EDITORS: PanelId[] = ["editor", "project-editor"];
const holds = (w: WindowSpec, panel: PanelId) => w.panel === panel && !w.path;

export function windowOf(panel: PanelId): WindowSpec | undefined {
  return useWindows
    .getState()
    .list.find((w) => w.id !== LABEL && w.from === home() && holds(w, panel));
}

export const editorWindow = () => EDITORS.map(windowOf).find(Boolean);

export const useEjected = (panel: PanelId) =>
  useWindows((s) => s.list.some((w) => w.from === LABEL && holds(w, panel)));

export function sendTo(label: string, what: Parameters<typeof call>[1]) {
  call(label, what);
  void ipc.focusWindow(label).catch(() => {});
}
