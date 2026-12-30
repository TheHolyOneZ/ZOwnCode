import { expect, it } from "vitest";
import { createBeat, gapAt, paceAfter, strainAfter } from "./calm";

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

it("glides to a stop while scrolling and drifts on afterwards", () => {
  let pace = 1;
  const seen: number[] = [];
  for (let i = 0; i < 12; i++) {
    pace = paceAfter(pace, true, 0, 33);
    seen.push(pace);
  }
  expect(seen[0]).toBeGreaterThan(0.8);
  expect(pace).toBe(0);
  for (let i = 0; i < 5; i++) pace = paceAfter(pace, false, 0, 33);
  expect(pace).toBeGreaterThan(0);
  expect(pace).toBeLessThan(0.5);
  for (let i = 0; i < 30; i++) pace = paceAfter(pace, false, 0, 33);
  expect(pace).toBe(1);
});

it("draws nothing while a long scroll goes on, without jumping ahead", () => {
  let now = 0;
  let scrolling = false;
  let waits: (() => void)[] = [];
  const beat = createBeat(
    () => now,
    (run) => waits.push(run),
    (run) => run(now),
    () => scrolling,
  );
  const stamps: number[] = [];
  const draw = (at: number) => {
    stamps.push(at);
    beat.ask(draw);
  };
  beat.ask(draw);
  const pass = (steps: number) => {
    for (let i = 0; i < steps; i++) {
      now += 40;
      const list = waits;
      waits = [];
      for (const run of list) run();
    }
  };
  pass(10);
  scrolling = true;
  pass(12);
  const during = stamps.length;
  pass(50);
  expect(stamps.length).toBe(during);
  scrolling = false;
  pass(3);
  expect(stamps.length).toBeGreaterThan(during);
  expect(stamps.at(-1)! - stamps[during - 1]).toBeLessThan(80);
});
