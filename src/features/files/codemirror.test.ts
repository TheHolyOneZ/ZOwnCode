import { SearchQuery, setSearchQuery } from "@codemirror/search";
import { describe, expect, it } from "vitest";
import type { DiffLine } from "@/lib/types";
import { indentOf, marksFrom, newState, smallestChange } from "./codemirror";
import { countOf } from "./SearchBar";

const line = (kind: DiffLine["kind"], newNo?: number): DiffLine => ({ kind, text: "x", newNo });

describe("editor helpers", () => {
  it("replaces only what changed on disk", () => {
    const apply = (a: string, b: string) => {
      const c = smallestChange(a, b) as { from: number; to: number; insert: string } | null;
      return c ? a.slice(0, c.from) + c.insert + a.slice(c.to) : a;
    };
    for (const [a, b] of [
      ["one two three", "one 2 three"],
      ["aaa", "aaaa"],
      ["aaaa", "aa"],
      ["", "x"],
      ["x", ""],
      ["abab", "abxab"],
    ])
      expect(apply(a, b)).toBe(b);
    expect(smallestChange("same", "same")).toBeNull();
    expect(smallestChange("one two three", "one 2 three")).toEqual({ from: 4, to: 7, insert: "2" });
  });

  it("marks what was added, edited and cut", () => {
    const marks = marksFrom([
      line("hunk"),
      line("ctx", 1),
      line("add", 2),
      line("ctx", 3),
      line("del"),
      line("add", 4),
      line("ctx", 5),
      line("del"),
      line("ctx", 6),
    ]);
    expect([...marks]).toEqual([
      [2, "add"],
      [4, "edit"],
      [5, "cut"],
    ]);
  });

  it("counts matches and knows which one is chosen", () => {
    const start = newState("one two one\nONE", { wrap: false, readOnly: false, extra: [] });
    const ask = (search: string, more = {}) =>
      start.update({
        effects: setSearchQuery.of(new SearchQuery({ search, ...more })),
        selection: { anchor: 8, head: 11 },
      }).state;
    expect(countOf(start)).toEqual({ at: 0, all: 0 });
    expect(countOf(ask("one"))).toEqual({ at: 2, all: 3 });
    expect(countOf(ask("one", { caseSensitive: true }))).toEqual({ at: 2, all: 2 });
    expect(countOf(ask("(", { regexp: true }))).toEqual({ at: 0, all: 0 });
  });

  it("follows the indentation of the file", () => {
    expect(indentOf("a\n  b\n    c\nd\n  e\n")).toBe("  ");
    expect(indentOf("a\n    b\n        c\n")).toBe("    ");
    expect(indentOf("a\n\tb\n\t\tc\n")).toBe("\t");
    expect(indentOf("plain")).toBe("  ");
  });
});
