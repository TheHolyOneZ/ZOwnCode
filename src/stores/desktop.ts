import { toast } from "sonner";
import { create } from "zustand";
import { errorMessage, ipc, onDesktopChanged, onDesktopRequest } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { DesktopSettings, DesktopState, GoTo } from "@/lib/types";
import { useChats } from "./chats";
import { NEW_CHAT, useDrafts } from "./drafts";
import { useUi } from "./ui";

interface DesktopStore {
  state: DesktopState | null;
  load: () => Promise<void>;
  save: (patch: Partial<DesktopSettings>) => Promise<void>;
  setCommand: (on: boolean) => Promise<void>;
  setFolderMenu: (on: boolean) => Promise<void>;
}

const run = async (job: () => Promise<DesktopState>) => {
  try {
    useDesktop.setState({ state: await job() });
  } catch (e) {
    toast.error(errorMessage(e));
    await useDesktop.getState().load();
  }
};

export const useDesktop = create<DesktopStore>()((set, get) => ({
  state: null,

  load: async () => {
    if (!inTauri) return;
    try {
      set({ state: await ipc.desktopState() });
    } catch (e) {
      toast.error(errorMessage(e));
    }
  },

  save: async (patch) => {
    const before = get().state;
    if (!before) return;
    const settings = { ...before.settings, ...patch };
    set({ state: { ...before, settings } });
    await run(() => ipc.saveDesktopSettings(settings));
  },

  setCommand: (on) => run(() => ipc.setTerminalCommand(on)),
  setFolderMenu: (on) => run(() => ipc.setFolderMenu(on)),
}));

export function focusComposer() {
  requestAnimationFrame(() => {
    const box = document.querySelector<HTMLTextAreaElement>("[data-composer]");
    box?.focus();
    box?.setSelectionRange(box.value.length, box.value.length);
  });
}

function fillIn(text: string | undefined) {
  if (!text) return;
  const { text: drafts, setText } = useDrafts.getState();
  const kept = drafts[NEW_CHAT]?.trim();
  setText(NEW_CHAT, kept ? `${kept}\n${text}` : text);
}

export function go(to: GoTo) {
  const ui = useUi.getState();
  const chats = useChats.getState();
  switch (to.kind) {
    case "failed":
      toast.error(to.message);
      return;
    case "settings":
      ui.openSettings();
      return;
    case "chat":
      if (!chats.chats.some((c) => c.id === to.chatId)) return;
      ui.closeSettings();
      chats.selectChat(to.chatId);
      break;
    case "project":
      ui.closeSettings();
      useChats.setState((s) => ({
        projects: [to.project, ...s.projects.filter((p) => p.id !== to.project.id)],
      }));
      chats.newChat(to.project.id);
      fillIn(to.text);
      break;
    case "new_chat":
      ui.closeSettings();
      chats.newChat();
      fillIn(to.text);
      break;
  }
  if (ui.view !== "chat") ui.setView("chat");
  focusComposer();
}

const page = globalThis as { __zowncodeDesktop?: () => void };

export async function followDesktop() {
  if (!inTauri) return;
  const take = async () => {
    for (const to of await ipc.takeRequests()) go(to);
  };
  const stops = await Promise.all([
    onDesktopRequest(() => void take()),
    onDesktopChanged(() => {
      if (useDesktop.getState().state) void useDesktop.getState().load();
    }),
  ]);
  page.__zowncodeDesktop?.();
  page.__zowncodeDesktop = () => {
    for (const stop of stops) stop();
  };
  await take();
}
