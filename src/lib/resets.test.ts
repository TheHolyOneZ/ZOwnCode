import { describe, expect, it } from "vitest";
import { freeAgain, resetTime } from "./resets";
import type { PlanUsage } from "./types";

const now = Date.UTC(2026, 11, 22, 12);
const at = (hours: number) => (now + hours * 3600_000) / 1000;
const usage = (status: string, ...windows: [string, number, number?][]): PlanUsage => ({
  status,
  checkedAt: now,
  windows: windows.map(([label, used, resetsAt]) => ({ label, used, resetsAt })),
});

describe("when a plan is free again", () => {
  it("waits for the last of the full limits, plus a minute", () => {
    const u = usage("rejected", ["Session", 1, at(2)], ["Week", 1, at(30)], ["Other", 0.4, at(90)]);
    expect(freeAgain(u, now)).toBe(at(30) * 1000 + 60_000);
  });

  it("takes the fullest one when the plan only says no", () => {
    const u = usage("rejected", ["Session", 0.97, at(1)], ["Week", 0.5, at(40)]);
    expect(freeAgain(u, now)).toBe(at(1) * 1000 + 60_000);
  });

  it("knows nothing without a time, or when it has passed", () => {
    expect(freeAgain(undefined, now)).toBeNull();
    expect(freeAgain(usage("rejected", ["Session", 1]), now)).toBeNull();
    expect(freeAgain(usage("rejected", ["Session", 1, at(-1)]), now)).toBeNull();
    expect(freeAgain(usage("allowed", ["Session", 0.2, at(1)]), now)).toBeNull();
  });

  it("names the day when it is further away", () => {
    expect(resetTime(at(2) * 1000, now)).toMatch(/^at \d/);
    expect(resetTime(at(40) * 1000, now)).toMatch(/^[^\d]+ at \d/);
  });
});
