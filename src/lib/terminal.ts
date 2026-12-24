import { looksLikeFile } from "./paths";

export interface Found {
  text: string;
  at: number;
}

const WORD = /[^\s"'`<>|()[\]{},;*]+/g;

export function filesIn(line: string): Found[] {
  const out: Found[] = [];
  for (const m of line.matchAll(WORD)) {
    if (m[0].includes("://")) continue;
    const text = m[0].replace(/[.:]+$/, "");
    if (looksLikeFile(text)) out.push({ text, at: m.index });
    if (out.length === 8) break;
  }
  return out;
}

export function folderFrom(osc: string): string | null {
  const m = /^file:\/\/[^/]*(\/.*)$/.exec(osc);
  if (!m) return null;
  try {
    const path = decodeURIComponent(m[1]);
    return /^\/[A-Za-z]:/.test(path) ? path.slice(1).replaceAll("/", "\\") : path;
  } catch {
    return null;
  }
}

export const cellsIn = (width: number, height: number, size: number, spacing: number) => ({
  cols: Math.max(20, Math.min(500, Math.floor(width / (size * 0.6)))),
  rows: Math.max(5, Math.min(300, Math.floor(height / (size * spacing * 1.1)))),
});
