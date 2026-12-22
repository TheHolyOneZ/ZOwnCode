import type { Part } from "./types";

const NO_WORK: Part["type"][] = ["error", "thinking", "switch"];

export const hasWork = (parts: Part[]) => parts.some((p) => !NO_WORK.includes(p.type));
