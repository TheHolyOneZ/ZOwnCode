import type { DiffLine } from "./types";

export interface ChangePart {
  id: string;
  from: number;
  to: number;
  at: number;
  old: string[];
  new: string[];
}

const mark = (text: string) => {
  let h = 5381;
  for (let i = 0; i < text.length; i++) h = ((h << 5) + h + text.charCodeAt(i)) | 0;
  return (h >>> 0).toString(36);
};

export function partsOf(lines: DiffLine[]): ChangePart[] {
  const out: ChangePart[] = [];
  let at = 1;
  let part: ChangePart | null = null;
  const close = () => {
    if (part) out.push({ ...part, id: mark(`${part.old.join("\n")}\u0000${part.new.join("\n")}`) });
    part = null;
  };
  lines.forEach((l, i) => {
    if (l.kind === "hunk" || l.kind === "ctx") {
      close();
      if (l.newNo) at = l.newNo + 1;
      return;
    }
    part ??= { id: "", from: i, to: i, at, old: [], new: [] };
    part.to = i;
    part[l.kind === "del" ? "old" : "new"].push(l.text);
  });
  close();
  const seen = new Map<string, number>();
  return out.map((p) => {
    const n = seen.get(p.id) ?? 0;
    seen.set(p.id, n + 1);
    return n > 0 ? { ...p, id: `${p.id}-${n}` } : p;
  });
}
