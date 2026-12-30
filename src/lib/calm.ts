const RESTING = 1000 / 30;
const POINTING = 1000 / 15;
const SLOWEST = 1000 / 8;
const SETTLES = 180;
const SCROLLS = 170;
const STOPS_IN = 240;
const STARTS_IN = 700;
const ASLEEP = 70;

let moved = Number.NEGATIVE_INFINITY;
let scrolled = Number.NEGATIVE_INFINITY;

if (typeof window !== "undefined") {
  let held = false;
  const on = (names: string[], note: (e: Event) => void) => {
    for (const name of names) window.addEventListener(name, note, { passive: true, capture: true });
  };
  on(["pointermove", "wheel", "keydown"], () => {
    moved = performance.now();
  });
  on(["wheel", "touchmove"], () => {
    scrolled = performance.now();
  });
  on(["pointerdown"], () => {
    held = true;
  });
  on(["pointerup", "pointercancel", "blur"], () => {
    held = false;
  });
  on(["scroll"], () => {
    if (held) scrolled = performance.now();
  });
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

export function paceAfter(pace: number, scrolling: boolean, strain: number, ms: number) {
  const wanted = scrolling ? 0 : 1 / (1 + strain);
  return wanted < pace
    ? Math.max(wanted, pace - ms / STOPS_IN)
    : Math.min(wanted, pace + ms / STARTS_IN);
}

type Draw = (now: number) => void;

export function createBeat(
  clock: () => number,
  wait: (run: () => void, ms: number) => void,
  frame: (run: Draw) => void,
  scrolling: () => boolean = () => false,
) {
  const due = new Map<number, Draw>();
  let ids = 0;
  let planned = false;
  let last = Number.NEGATIVE_INFINITY;
  let strain = 0;
  let pace = 1;
  let seen = clock();
  let time = seen;

  const move = () => {
    const now = clock();
    const ms = Math.min(150, Math.max(0, now - seen));
    seen = now;
    pace = paceAfter(pace, scrolling(), strain, ms);
    time += ms * pace;
  };
  const run: Draw = () => {
    planned = false;
    last = clock();
    move();
    const list = [...due.values()];
    due.clear();
    for (const draw of list) draw(time);
  };
  const plan = () => {
    if (planned) return;
    planned = true;
    const now = clock();
    const gap = pace < 1 && strain === 0 ? RESTING : gapAt(now, moved, strain);
    const ms = pace === 0 ? ASLEEP : Math.max(0, gap - (now - last));
    const expected = now + ms;
    wait(() => {
      strain = strainAfter(strain, clock() - expected);
      if (pace === 0 && scrolling()) {
        seen = clock();
        planned = false;
        if (due.size > 0) plan();
        return;
      }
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
    time: () => time,
  };
}

const beat = createBeat(
  () => performance.now(),
  (run, ms) => setTimeout(run, ms),
  (run) => requestAnimationFrame(run),
  () => performance.now() - scrolled < SCROLLS,
);

export const requestBeat = beat.ask;
export const cancelBeat = beat.drop;
export const beatTime = beat.time;
