import { expect, it } from "vitest";
import { gapAt, tooSoon } from "./calm";

it("draws the background less often while the mouse moves", () => {
  expect(gapAt(1000, 990)).toBeGreaterThan(gapAt(1000, 500));
});

it("waits between two pictures, but not after a pause", () => {
  expect(tooSoon(1010, 1000)).toBe(true);
  expect(tooSoon(1025, 1000)).toBe(false);
  expect(tooSoon(1000, 1010)).toBe(false);
});
