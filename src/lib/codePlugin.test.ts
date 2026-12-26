import { expect, it, vi } from "vitest";
import { codePlugin, codeThemes, createShelf } from "./codePlugin";
import { joinTokens, type Result } from "./tokens";

it("colours code with the theme's own variables, so it follows every theme", async () => {
  vi.spyOn(Date, "now").mockReturnValue(0);
  const code = {
    code: 'const a = "b"; // c',
    language: "typescript" as const,
    themes: codeThemes,
  };
  const { tokens } = await new Promise<Result>((done) => {
    const now = codePlugin.highlight(code, done);
    if (now) done(now);
  });
  const row = tokens[0];
  const at = (text: string) => {
    const t = row.find((x) => x.content.trim() === text);
    return [t?.color ?? t?.htmlStyle?.color, t?.htmlStyle?.["--shiki-dark"]];
  };
  expect(at("const")).toEqual(["var(--code-keyword)", "var(--code-keyword)"]);
  expect(at('"b"')).toEqual(["var(--code-string)", "var(--code-string)"]);
  expect(at("// c")).toEqual(["var(--code-comment)", "var(--code-comment)"]);
  expect(row.map((t) => t.content).join("")).toBe(code.code);

  const again = vi.fn();
  expect(codePlugin.highlight(code, again)?.tokens[0]).toBe(row);
  expect(again).not.toHaveBeenCalled();
});

it("puts neighbours of one colour into one element and keeps the text", () => {
  const t = (content: string, color: string, offset = 0) => ({ content, color, offset });
  const joined = joinTokens([t("a", "red"), t("b", "red"), t(" ", "blue"), t("c", "blue")]);
  expect(joined.map((x) => [x.content, x.color])).toEqual([
    ["ab ", "red"],
    ["c", "blue"],
  ]);
  expect(joinTokens([])).toEqual([]);
});

it("forgets the oldest code when there is too much", () => {
  const result = (rows: number) => ({ tokens: Array.from({ length: rows }, () => []) }) as Result;
  const shelf = createShelf(10);
  shelf.put("a", result(4));
  shelf.put("b", result(4));
  shelf.get("a");
  shelf.put("c", result(4));
  expect(shelf.get("a")).toBeDefined();
  expect(shelf.get("b")).toBeUndefined();
  shelf.put("huge", result(99));
  expect(shelf.get("huge")).toBeDefined();
});
