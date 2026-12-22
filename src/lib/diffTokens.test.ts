import { describe, expect, it } from "vitest";
import { isNewFile, sideOf, worthColours } from "./diffTokens";
import type { DiffLine } from "./types";

const lines: DiffLine[] = [
  { kind: "hunk", text: "@@ -1,3 +1,3 @@" },
  { kind: "ctx", text: "a", oldNo: 1, newNo: 1 },
  { kind: "del", text: "b", oldNo: 2 },
  { kind: "add", text: "c", newNo: 2 },
  { kind: "ctx", text: "d", oldNo: 3, newNo: 3 },
];

describe("diff sides", () => {
  it("rebuilds the old and the new text and remembers where each line came from", () => {
    expect(sideOf(lines, "del")).toEqual({ code: "a\nc\nd", at: [1, 3, 4] });
    expect(sideOf(lines, "add")).toEqual({ code: "a\nb\nd", at: [1, 2, 4] });
  });

  it("knows a new file from a changed one", () => {
    expect(isNewFile(lines)).toBe(false);
    expect(isNewFile([lines[0], lines[3]])).toBe(true);
    expect(isNewFile([])).toBe(false);
  });

  it("leaves very long lines alone", () => {
    expect(worthColours(lines)).toBe(true);
    expect(worthColours([{ kind: "add", text: "x".repeat(3000), newNo: 1 }])).toBe(false);
  });
});
