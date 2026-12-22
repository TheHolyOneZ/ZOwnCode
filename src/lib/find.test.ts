import { describe, expect, it } from "vitest";
import { findIn, type Piece } from "./find";

const pieces = (...rows: [string, string][]): Piece[] =>
  rows.map(([block, text]) => ({ block, text }));
const words = (list: Piece[], query: string) =>
  findIn(list, query).map(({ from: [a, x], to: [b, y] }) =>
    a === b
      ? list[a].text.slice(x, y)
      : list[a].text.slice(x) +
        list
          .slice(a + 1, b)
          .map((p) => p.text)
          .join("") +
        list[b].text.slice(0, y),
  );

describe("find in chat", () => {
  it("finds every place, whatever the case", () => {
    expect(words(pieces(["p", "Tide tables, tide TIDE"]), "tide")).toEqual([
      "Tide",
      "tide",
      "TIDE",
    ]);
  });

  it("finds text that is split into coloured pieces", () => {
    const code = pieces(["pre", "const "], ["pre", "tides"], ["pre", " = "], ["pre", "[]"]);
    expect(words(code, "t tides =")).toEqual(["t tides ="]);
    expect(findIn(code, "tides")).toEqual([{ from: [1, 0], to: [1, 5] }]);
  });

  it("doesn't join two paragraphs", () => {
    expect(findIn(pieces(["a", "high"], ["b", "tide"]), "hightide")).toEqual([]);
  });

  it("handles nothing and letters that grow in lower case", () => {
    expect(findIn([], "x")).toEqual([]);
    expect(findIn(pieces(["p", "x"]), "")).toEqual([]);
    expect(words(pieces(["p", "İstanbul tide"]), "tide")).toEqual(["tide"]);
  });
});
