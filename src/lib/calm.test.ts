import { expect, it } from "vitest";
import { createBeat, gapAt, strainAfter } from "./calm";

it("draws the background less often while the mouse moves", () => {
  expect(gapAt(1000, 990)).toBeGreaterThan(gapAt(1000, 500));
});

it("draws less often while the app is busy, and recovers", () => {
  let strain = strainAfter(0, 80);
  expect(gapAt(1000, 0, strain)).toBeGreaterThan(gapAt(1000, 0));
  for (let i = 0; i < 60; i++) strain = strainAfter(strain, 1);
  expect(strain).toBe(0);
  for (let i = 0; i < 60; i++) strain = strainAfter(strain, 500);
  expect(gapAt(1000, 0, strain)).toBeLessThanOrEqual(125);
});

it("draws everything decorative in one frame and only when it is due", () => {
  let now = 1000;
  const waits: { run: () => void; ms: number }[] = [];
  const frames: ((now: number) => void)[] = [];
  const beat = createBeat(
    () => now,
    (run, ms) => waits.push({ run, ms }),
    (run) => frames.push(run),
  );
  const drawn: string[] = [];
  beat.ask(() => drawn.push("waves"));
  beat.ask(() => drawn.push("grain"));
  const gone = beat.ask(() => drawn.push("gone"));
  beat.drop(gone);
  expect(waits).toHaveLength(1);
  waits[0].run();
  expect(frames).toHaveLength(1);
  frames[0](now);
  expect(drawn).toEqual(["waves", "grain"]);

  now += 5;
  beat.ask(() => drawn.push("again"));
  expect(waits).toHaveLength(2);
  expect(waits[1].ms).toBeGreaterThan(20);
});
