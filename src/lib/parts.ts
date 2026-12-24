import type { Message, Part } from "./types";

const NO_WORK: Part["type"][] = ["error", "thinking", "switch"];

export const hasWork = (parts: Part[]) => parts.some((p) => !NO_WORK.includes(p.type));

export const isWake = (m: Message) =>
  m.role === "user" &&
  m.parts.length > 0 &&
  m.parts.every((p) => p.type === "tool" && p.call.name === "terminal");
