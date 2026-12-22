import { describe, expect, it } from "vitest";
import { follows } from "./follow";

const view = 620;

describe("following a reply to its end", () => {
  it("keeps following when the text gets shorter for a moment", () => {
    expect(follows(true, { top: 76, height: 696 }, { top: 30, height: 724 }, view)).toBe(true);
  });

  it("stops when someone scrolls up", () => {
    expect(follows(true, { top: 400, height: 1200 }, { top: 300, height: 1200 }, view)).toBe(false);
  });

  it("does not start again while new text arrives above the end", () => {
    expect(follows(false, { top: 300, height: 1200 }, { top: 300, height: 1500 }, view)).toBe(
      false,
    );
    expect(follows(false, { top: 300, height: 1200 }, { top: 400, height: 1200 }, view)).toBe(
      false,
    );
  });

  it("starts again at the end", () => {
    expect(follows(false, { top: 300, height: 1200 }, { top: 560, height: 1200 }, view)).toBe(true);
  });
});
