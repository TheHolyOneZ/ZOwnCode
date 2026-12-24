const RESTING = 1000 / 40;
const POINTING = 1000 / 20;
const SETTLES = 180;

let moved = Number.NEGATIVE_INFINITY;

if (typeof window !== "undefined") {
  const note = () => {
    moved = performance.now();
  };
  for (const name of ["pointermove", "wheel", "keydown"] as const)
    window.addEventListener(name, note, { passive: true, capture: true });
}

export const gapAt = (now: number, lastMove: number) =>
  now - lastMove < SETTLES ? POINTING : RESTING;

export const isPointing = () => performance.now() - moved < SETTLES;

export const tooSoon = (now: number, last: number) =>
  now >= last && now - last < gapAt(now, moved) - 2;
