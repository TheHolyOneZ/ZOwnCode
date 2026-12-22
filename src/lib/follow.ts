export interface Place {
  top: number;
  height: number;
}

const NEAR = 48;

export function follows(was: boolean, before: Place, now: Place, view: number): boolean {
  if (now.height - now.top - view < NEAR) return true;
  const movedUp = now.top < before.top - 1;
  return movedUp && now.height === before.height ? false : was;
}
