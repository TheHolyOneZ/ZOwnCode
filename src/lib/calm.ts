const RESTING = 1000 / 30;
const POINTING = 1000 / 15;
const SLOWEST = 1000 / 8;
const SETTLES = 180;

let moved = Number.NEGATIVE_INFINITY;

if (typeof window !== "undefined") {
  const note = () => {
    moved = performance.now();
  };
  for (const name of ["pointermove", "wheel", "keydown"] as const)
    window.addEventListener(name, note, { passive: true, capture: true });
}

export const isPointing = () => performance.now() - moved < SETTLES;

export function gapAt(now: number, lastMove: number, strain = 0) {
  const usual = now - lastMove < SETTLES ? POINTING : RESTING;
  return Math.min(SLOWEST, usual * (1 + strain));
}

export function strainAfter(strain: number, late: number) {
  const next = late > 20 ? strain + Math.min(1, late / 60) : strain * 0.92;
  return next < 0.05 ? 0 : Math.min(3, next);
}

type Draw = (now: number) => void;

export function createBeat(
  clock: () => number,
  wait: (run: () => void, ms: number) => void,
  frame: (run: Draw) => void,
) {
  const due = new Map<number, Draw>();
  let ids = 0;
  let planned = false;
  let last = Number.NEGATIVE_INFINITY;
  let strain = 0;

  const run: Draw = (now) => {
    planned = false;
    last = clock();
    const list = [...due.values()];
    due.clear();
    for (const draw of list) draw(now);
  };
  const plan = () => {
    if (planned) return;
    planned = true;
    const now = clock();
    const ms = Math.max(0, gapAt(now, moved, strain) - (now - last));
    const expected = now + ms;
    wait(() => {
      strain = strainAfter(strain, clock() - expected);
      frame(run);
    }, ms);
  };
  return {
    ask(draw: Draw) {
      const id = ++ids;
      due.set(id, draw);
      plan();
      return id;
    },
    drop(id: number) {
      due.delete(id);
    },
  };
}

const beat = createBeat(
  () => performance.now(),
  (run, ms) => setTimeout(run, ms),
  (run) => requestAnimationFrame(run),
);

export const requestBeat = beat.ask;
export const cancelBeat = beat.drop;
