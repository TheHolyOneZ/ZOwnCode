import { expect, it, vi } from "vitest";
import { codePlugin, codeThemes } from "./codePlugin";

type Result = NonNullable<ReturnType<typeof codePlugin.highlight>>;

it("colours code with the theme's own variables, so it follows every theme", async () => {
  vi.spyOn(Date, "now").mockReturnValue(0);
  const { tokens } = await new Promise<Result>((done) => {
    const code = {
      code: 'const a = "b"; // c',
      language: "typescript" as const,
      themes: codeThemes,
    };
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
});
