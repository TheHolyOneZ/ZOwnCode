import { create } from "zustand";
import { persist } from "zustand/middleware";
import { keptByMain } from "@/lib/windows";

export type CursorLook = "bar" | "block" | "underline";
export type RightClick = "menu" | "paste";

export interface TerminalLook {
  scheme: string;
  seeThrough: boolean;
  font: string;
  size: number;
  spacing: number;
  cursor: CursorLook;
  blink: boolean;
  copyOnSelect: boolean;
  easyKeys: boolean;
  rightClick: RightClick;
  scrollback: number;
  fast: boolean;
}

export const TERMINAL_LOOK: TerminalLook = {
  scheme: "app",
  seeThrough: false,
  font: "",
  size: 13,
  spacing: 1.25,
  cursor: "bar",
  blink: true,
  copyOnSelect: false,
  easyKeys: true,
  rightClick: "menu",
  scrollback: 10_000,
  fast: true,
};

export const MIN_SIZE = 8;
export const MAX_SIZE = 32;

interface State extends TerminalLook {
  change: (patch: Partial<TerminalLook>) => void;
  bigger: (step: number) => void;
}

export const useTerminalLook = create<State>()(
  persist(
    (set) => ({
      ...TERMINAL_LOOK,
      change: (patch) => set(patch),
      bigger: (step) =>
        set((s) => ({
          size:
            step === 0 ? TERMINAL_LOOK.size : Math.min(MAX_SIZE, Math.max(MIN_SIZE, s.size + step)),
        })),
    }),
    { name: "zowncode.terminal", version: 1, storage: keptByMain() },
  ),
);
