import type { ChatMode, ProviderKind } from "./types";

export const MODES: ChatMode[] = ["agent", "plan", "ask", "architect", "native"];

export const MODE_NAME: Record<ChatMode, string> = {
  agent: "Agent",
  plan: "Plan",
  ask: "Ask",
  architect: "Architect",
  native: "Native",
};

export const runsNative = (kind?: ProviderKind) => kind === "claude_code" || kind === "codex";

export const modesFor = (kind?: ProviderKind) =>
  MODES.filter((m) => m !== "native" || runsNative(kind));

export const nextMode = (m: ChatMode, kind?: ProviderKind): ChatMode => {
  const list = modesFor(kind);
  return list[(list.indexOf(m) + 1) % list.length];
};

export const fitting = (mode: ChatMode, kind?: ProviderKind): ChatMode =>
  kind === "acp" || (kind && mode === "native" && !runsNative(kind)) ? "agent" : mode;

export const modeAfter = (
  mode: ChatMode,
  usual: ChatMode,
  before?: ProviderKind,
  now?: ProviderKind,
): ChatMode => {
  const dropped = mode === "agent" && fitting(usual, before) !== usual;
  return fitting(dropped ? usual : mode, now);
};
