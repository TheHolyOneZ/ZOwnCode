import type { ThemeRegistrationAny } from "shiki";

const comment = "var(--code-comment)";
const keyword = "var(--code-keyword)";
const quiet = "var(--code-quiet)";
const string = "var(--code-string)";
const value = "var(--code-value)";
const call = "var(--code-call)";
const type = "var(--code-type)";
const plain = "var(--fg)";

const tokenColors: ThemeRegistrationAny["tokenColors"] = [
  {
    scope: ["comment", "punctuation.definition.comment"],
    settings: { foreground: comment, fontStyle: "italic" },
  },
  {
    scope: [
      "keyword",
      "storage",
      "storage.type",
      "storage.modifier",
      "keyword.control",
      "entity.name.tag",
    ],
    settings: { foreground: keyword },
  },
  { scope: ["keyword.operator", "punctuation"], settings: { foreground: quiet } },
  {
    scope: ["string", "string.quoted", "punctuation.definition.string", "markup.inserted"],
    settings: { foreground: string },
  },
  {
    scope: ["constant.numeric", "constant.language", "constant.character", "variable.parameter"],
    settings: { foreground: value },
  },
  {
    scope: [
      "entity.name.function",
      "support.function",
      "meta.function-call",
      "entity.other.attribute-name",
    ],
    settings: { foreground: call },
  },
  {
    scope: [
      "entity.name.type",
      "entity.name.class",
      "support.type",
      "support.class",
      "entity.name.struct",
      "entity.name.enum",
    ],
    settings: { foreground: type },
  },
  {
    scope: ["variable", "meta.definition.variable", "entity.name.namespace", "entity.name.module"],
    settings: { foreground: plain },
  },
  {
    scope: ["meta.attribute", "meta.annotation", "entity.name.function.macro"],
    settings: { foreground: call },
  },
  { scope: ["markup.deleted"], settings: { foreground: "var(--rose)" } },
  { scope: ["markup.heading"], settings: { foreground: keyword, fontStyle: "bold" } },
];

const themed = (name: string, kind: "dark" | "light"): ThemeRegistrationAny => ({
  name,
  type: kind,
  colors: { "editor.background": "var(--well)", "editor.foreground": plain },
  tokenColors,
});

export const nocturneTheme = themed("nocturne", "dark");
export const dawnTheme = themed("dawn", "light");

export const codeThemes: [typeof dawnTheme, typeof nocturneTheme] = [dawnTheme, nocturneTheme];
