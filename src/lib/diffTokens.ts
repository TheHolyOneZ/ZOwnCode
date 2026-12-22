import type { DiffLine } from "./types";

const MAX_CHARS = 80_000;
const MAX_LINE = 2_000;

export interface DiffSide {
  code: string;
  at: number[];
}

export const isNewFile = (lines: DiffLine[]) =>
  lines.some((l) => l.kind === "add") && lines.every((l) => l.kind === "add" || l.kind === "hunk");

export function sideOf(lines: DiffLine[], drop: "add" | "del"): DiffSide {
  const at: number[] = [];
  const text: string[] = [];
  lines.forEach((l, i) => {
    if (l.kind === drop || l.kind === "hunk") return;
    at.push(i);
    text.push(l.text);
  });
  return { code: text.join("\n"), at };
}

export function worthColours(lines: DiffLine[]): boolean {
  let total = 0;
  for (const l of lines) {
    if (l.text.length > MAX_LINE) return false;
    total += l.text.length;
  }
  return total <= MAX_CHARS;
}
