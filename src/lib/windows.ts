import { emit, listen, type UnlistenFn } from "@tauri-apps/api/event";
import { createJSONStorage, type StateStorage } from "zustand/middleware";
import type { PanelId, Side } from "./arrange";
import { inTauri } from "./platform";
import type { FoundLogin, OpenFile, PlanAccount } from "./types";

export interface PanelSpot {
  side: Side;
  group: number;
  alone: boolean;
}

export interface WindowSpec {
  id: string;
  kind: "app" | "panel";
  from: string;
  chatId?: string;
  projectId?: string;
  scoped?: boolean;
  panel?: PanelId;
  spot?: PanelSpot;
  path?: string;
}

declare global {
  interface Window {
    __zown?: WindowSpec;
  }
}

export const SPEC: WindowSpec | undefined =
  typeof window === "undefined" ? undefined : window.__zown;
export const LABEL = SPEC?.id ?? "main";
export const IS_MAIN = !SPEC;
export const IS_PANEL = SPEC?.kind === "panel";
export const SCOPE = SPEC?.scoped ? SPEC.projectId : undefined;

export interface Here {
  chatId: string | null;
  projectIds: string[];
}

export interface PointedFile {
  name: string;
  content: string;
}

export type Call =
  | { do: "chat"; id: string | null }
  | { do: "new"; projectId?: string }
  | { do: "view"; view: string }
  | { do: "project"; id: string; tab?: string }
  | { do: "settings"; section?: string }
  | { do: "panel"; id: PanelId }
  | { do: "mention"; paths: string[]; lines?: string }
  | { do: "open"; path: string; line?: number; column?: number }
  | { do: "insert"; text: string }
  | { do: "pointed"; text: string; files: PointedFile[]; now: boolean }
  | { do: "page"; address: string }
  | { do: "back"; panel: PanelId; spot?: PanelSpot };

export type Told =
  | { kind: "hello"; spec: WindowSpec }
  | { kind: "iam"; spec: WindowSpec }
  | { kind: "who" }
  | { kind: "lists" }
  | { kind: "look"; store: "ui" | "terminal"; patch: Record<string, unknown> }
  | { kind: "queue"; queue: Record<string, unknown[]>; held: string[] }
  | { kind: "seen"; chatId: string }
  | { kind: "here"; here: Here }
  | { kind: "plans"; accounts: PlanAccount[]; found: FoundLogin[] }
  | { kind: "words"; text: Record<string, string | null> }
  | { kind: "later"; at: Record<string, number> }
  | { kind: "opened"; paths: string[] }
  | { kind: "closed"; paths: string[] }
  | { kind: "typed"; path: string; text: string | null; hash: string }
  | { kind: "saved"; path: string; file: OpenFile }
  | { kind: "room"; id: string; paths: string[]; active: string | null; at: number }
  | { kind: "call"; call: Call };

type Letter = Told & { from: string; to?: string };

const EVENT = "window://told";
export const GONE = "window://gone";

export function tell(what: Told, to?: string) {
  if (!inTauri) return;
  void emit(EVENT, { ...what, from: LABEL, to } satisfies Letter).catch(() => {});
}

export function onTold(run: (what: Told, from: string) => void): Promise<UnlistenFn> {
  return listen<Letter>(EVENT, ({ payload }) => {
    if (payload.from === LABEL || (payload.to && payload.to !== LABEL)) return;
    run(payload, payload.from);
  });
}

export const onGone = (run: (label: string) => void): Promise<UnlistenFn> =>
  listen<string>(GONE, (e) => run(e.payload));

export const call = (to: string, what: Call) => tell({ kind: "call", call: what }, to);

export function onlyMainSaves(store: () => StateStorage): StateStorage {
  if (IS_MAIN) return store();
  return { getItem: (name) => store().getItem(name), setItem: () => {}, removeItem: () => {} };
}

export const keptByMain = <T>() => createJSONStorage<T>(() => onlyMainSaves(() => localStorage));
