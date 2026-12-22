import { describe, expect, it } from "vitest";
import { headline, lines } from "./forge";

describe("words on the stage", () => {
  it("wraps at the last word that fits", () => {
    expect(lines("a paper boat on a lake", 9)).toEqual(["a paper", "boat on a", "lake"]);
    expect(lines("extraordinarily long", 6)).toEqual(["extraordinarily", "long"]);
  });
  it("keeps long requests short and ends them cleanly", () => {
    expect(headline("  two   words ")).toBe("two words");
    const cut = headline("a mountain lake, very calm, with a paper boat, and a hut, and more", 30);
    expect(cut).toBe("a mountain lake, very calm…");
  });
});
