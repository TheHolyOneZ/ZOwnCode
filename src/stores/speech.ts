import { Channel } from "@tauri-apps/api/core";
import { toast } from "sonner";
import { create } from "zustand";
import { errorMessage, speechIpc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import { placeWords } from "@/lib/spoken";
import type { SpeechEvent, SpeechStatus } from "@/lib/types";
import { useDrafts } from "./drafts";

type Phase = "off" | "starting" | "on" | "ending";

interface SpeechState {
  status: SpeechStatus | null;
  progress: [done: number, whole: number] | null;
  setup: boolean;
  phase: Phase;
  key: string | null;
  head: string;
  level: number;
  left: number;
  since: number;
  load: () => Promise<SpeechStatus | null>;
  install: () => Promise<void>;
  stopInstall: () => void;
  remove: () => Promise<void>;
  showSetup: (setup: boolean) => void;
  start: (key: string, caret: number) => Promise<void>;
  finish: (then?: () => void) => void;
  cancel: () => void;
}

let session = 0;
let after: (() => void) | undefined;

export const useSpeech = create<SpeechState>()((set, get) => {
  const over = () => {
    const then = after;
    after = undefined;
    set({ phase: "off", key: null, head: "", level: 0, left: 0 });
    then?.();
  };

  const hear = (mine: number) => (e: SpeechEvent) => {
    if (mine !== session) return;
    if (e.kind === "level") set({ level: e.value });
    else if (e.kind === "working") set({ left: e.left });
    else if (e.kind === "text") {
      const { key, head } = get();
      if (!key) return;
      const drafts = useDrafts.getState();
      const next = placeWords(drafts.text[key] ?? "", head, e.text);
      drafts.setText(key, next.text);
      set({ head: next.head });
    } else if (e.kind === "failed") {
      after = undefined;
      toast.error(e.message);
    } else over();
  };

  return {
    status: null,
    progress: null,
    setup: false,
    phase: "off",
    key: null,
    head: "",
    level: 0,
    left: 0,
    since: 0,

    load: async () => {
      if (!inTauri) return null;
      try {
        const status = await speechIpc.status();
        set({ status });
        return status;
      } catch (e) {
        toast.error(errorMessage(e));
        return null;
      }
    },

    install: async () => {
      if (get().progress) return;
      const progress = new Channel<[number, number]>();
      progress.onmessage = (p) => {
        if (get().progress) set({ progress: p });
      };
      set({ progress: [get().status?.have ?? 0, get().status?.size ?? 1] });
      try {
        await speechIpc.install(progress);
        if (!get().setup) toast.success("Voice input is ready");
      } catch (e) {
        if ((e as { kind?: string }).kind !== "cancelled") toast.error(errorMessage(e));
      }
      set({ progress: null });
      await get().load();
    },

    stopInstall: () => void speechIpc.stopInstall(),

    remove: async () => {
      await speechIpc.remove().catch((e) => toast.error(errorMessage(e)));
      await get().load();
    },

    showSetup: (setup) => set({ setup }),

    start: async (key, caret) => {
      if (!inTauri || get().phase !== "off") return;
      const status = get().status?.ready ? get().status : await get().load();
      if (!status) return;
      if (!status.ready) {
        set({ setup: true });
        return;
      }
      const mine = ++session;
      const events = new Channel<SpeechEvent>();
      events.onmessage = hear(mine);
      const head = (useDrafts.getState().text[key] ?? "").slice(0, caret);
      set({ phase: "starting", key, head, level: 0, left: 0, since: Date.now(), setup: false });
      try {
        await speechIpc.start(events);
        if (mine === session && get().phase === "starting") set({ phase: "on", since: Date.now() });
      } catch (e) {
        if (mine !== session) return;
        toast.error(errorMessage(e));
        after = undefined;
        over();
      }
    },

    finish: (then) => {
      const { phase } = get();
      if (phase === "off") {
        then?.();
        return;
      }
      if (then) after = then;
      if (phase === "ending") return;
      set({ phase: "ending", level: 0 });
      void speechIpc.finish();
    },

    cancel: () => {
      if (get().phase === "off") return;
      session += 1;
      after = undefined;
      void speechIpc.cancel();
      over();
    },
  };
});
