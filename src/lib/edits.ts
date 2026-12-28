import type { DiffLine, FileDiff, ToolCall } from "./types";

export interface Edit {
  path: string;
  note?: "new" | "deleted";
  added: number;
  removed: number;
  lines: DiffLine[];
  outside?: boolean;
}

const NOTE: Record<FileDiff["change"], Edit["note"]> = {
  created: "new",
  deleted: "deleted",
  modified: undefined,
};

export function editsOf(call: ToolCall): Edit[] {
  const m = call.meta;
  if (m?.kind === "diff") {
    const { path, added, removed, lines, created, outside } = m;
    if (lines.length === 0) return [];
    return [{ path, added, removed, lines, outside, note: created ? "new" : undefined }];
  }
  const files = m?.kind === "patch" ? m.files : m?.kind === "command" ? m.files : undefined;
  return (files ?? []).map(({ change, ...f }) => ({ ...f, note: NOTE[change] }));
}

const CLIP = 14;
const LEAD = 2;

export function clipped(lines: DiffLine[], most = CLIP): DiffLine[] {
  if (lines.length <= most + 4) return lines;
  const first = lines.findIndex((l) => l.kind === "add" || l.kind === "del");
  const start = Math.max(0, first - LEAD);
  return lines.slice(start > 1 ? start : 0, (start > 1 ? start : 0) + most);
}

export const isCutShort = (e: Edit) =>
  e.lines.filter((l) => l.kind === "add" || l.kind === "del").length < e.added + e.removed;
