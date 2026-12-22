import { describe, expect, it } from "vitest";
import type { UsageWindow } from "./types";
import { dialWindows, leftOf, percentLeft, windowName } from "./usage";

const session = (used: number): UsageWindow => ({ label: "This session", used });
const week = (used: number): UsageWindow => ({ label: "This week", used });

describe("what is left of a plan", () => {
  it("only says nothing is left when nothing is left", () => {
    expect(percentLeft(session(0.42))).toBe(58);
    expect(percentLeft(session(0.998))).toBe(1);
    expect(percentLeft(session(1))).toBe(0);
    expect(percentLeft(session(1.2))).toBe(0);
  });

  it("uses names people know from their plan", () => {
    expect(windowName("This session")).toBe("5 hours");
    expect(windowName("This week, Opus")).toBe("Week, Opus");
    expect(windowName("Today")).toBe("Today");
    expect(leftOf("This session")).toBe("left of 5 hours");
    expect(leftOf("This week")).toBe("left this week");
    expect(leftOf("Today")).toBe("left today");
    expect(leftOf("Usage")).toBe("left");
  });

  it("puts the limit that stops you on the big dial", () => {
    expect(dialWindows([week(0.3), session(0.2)]).first?.label).toBe("This session");
    const full = dialWindows([session(0.2), week(1)]);
    expect(full.first?.label).toBe("This week");
    expect(full.second?.label).toBe("This session");
    expect(dialWindows([week(0.5)])).toEqual({ first: week(0.5), second: undefined });
    expect(dialWindows([])).toEqual({ first: undefined, second: undefined });
  });
});
