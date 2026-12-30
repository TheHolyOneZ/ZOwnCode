export function eased(from: number, to: number, share: number) {
  const left = 1 - Math.min(1, Math.max(0, share));
  return from + (to - from) * (1 - left ** 3);
}

export const FIRST = 40;
const LAST = 50_000;
const FADES_IN = 1.5;

export interface Drift {
  time: number;
  shown: number;
}

export function drifted({ time, shown }: Drift, seconds: number, speed: number): Drift {
  const next = time + seconds * speed;
  const lost = !(next <= LAST);
  const step = seconds / FADES_IN;
  const light = lost ? Math.max(0, shown - step) : Math.min(1, shown + step);
  return lost && light === 0 ? { time: FIRST, shown: 0 } : { time: next, shown: light };
}
