export interface Place {
  top: number;
  height: number;
}

const NEAR = 48;
const AT_END = 2;

export const gapBelow = (at: Place, view: number) => at.height - at.top - view;

export function follows(
  was: boolean,
  before: Place,
  now: Place,
  view: number,
  byHand = true,
): boolean {
  const gap = gapBelow(now, view);
  if (gap <= AT_END) return true;
  if (now.height !== before.height || !byHand) return was;
  if (now.top < before.top - 1) return false;
  return gap < NEAR && now.top > before.top + 1 ? true : was;
}

interface Row {
  unit: number;
  top: number;
}

export function firstToKeep(rows: Row[], edge: number): number | null {
  let found: number | null = null;
  for (const r of rows) {
    if (r.top > edge) break;
    found = r.unit;
  }
  return found;
}
