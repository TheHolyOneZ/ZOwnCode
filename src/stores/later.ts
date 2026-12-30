import { create } from "zustand";
import { persist } from "zustand/middleware";
import { ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import { resetTime } from "@/lib/resets";
import type { Chat } from "@/lib/types";
import { IS_MAIN, keptByMain } from "@/lib/windows";
import { useChats } from "./chats";

const LOOK_EVERY = 10_000;
const TOO_LATE = 24 * 3600_000;

interface LaterState {
  at: Record<string, number>;
  set: (chatId: string, at: number) => void;
  cancel: (chatId: string) => void;
}

export const useLater = create<LaterState>()(
  persist(
    (set) => ({
      at: {},
      set: (chatId, at) => set((s) => ({ at: { ...s.at, [chatId]: at } })),
      cancel: (chatId) =>
        set((s) => {
          const { [chatId]: _, ...at } = s.at;
          return { at };
        }),
    }),
    { name: "zowncode-later", storage: keptByMain() },
  ),
);

export async function goOn(chatId: string) {
  useLater.getState().cancel(chatId);
  await useChats.getState().resume(chatId);
}

const busy = (c: Chat) => c.status === "running" || c.status === "waiting";

function look() {
  const { at, cancel } = useLater.getState();
  const { chats, ready } = useChats.getState();
  if (!ready) return;
  const now = Date.now();
  for (const [id, when] of Object.entries(at)) {
    const chat = chats.find((c) => c.id === id);
    if (!chat || busy(chat) || now - when > TOO_LATE) cancel(id);
    else if (now >= when) void goOn(id);
  }
}

let started = false;

export function startLater() {
  if (started || !inTauri || !IS_MAIN) return;
  started = true;
  let told = -1;
  const tell = () => {
    const n = Object.keys(useLater.getState().at).length;
    if (n === told) return;
    told = n;
    void ipc.setLater(n).catch(() => {});
  };
  tell();
  useLater.subscribe(tell);
  useChats.subscribe((s, before) => {
    if (s.chats !== before.chats && Object.keys(useLater.getState().at).length > 0) look();
  });
  setInterval(look, LOOK_EVERY);
}

export const laterLabel = (at: number) => resetTime(at);
