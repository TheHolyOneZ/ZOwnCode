import type { ThemeRegistrationAny } from "shiki";

export const nocturneTheme: ThemeRegistrationAny = {
  name: "nocturne",
  type: "dark",
  colors: { "editor.background": "#121116", "editor.foreground": "#dddbe6" },
  tokenColors: [
    {
      scope: ["comment", "punctuation.definition.comment"],
      settings: { foreground: "#7f7b8c", fontStyle: "italic" },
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
      settings: { foreground: "#b9a3f5" },
    },
    {
      scope: ["keyword.operator", "punctuation"],
      settings: { foreground: "#9793a5" },
    },
    {
      scope: ["string", "string.quoted", "punctuation.definition.string", "markup.inserted"],
      settings: { foreground: "#9ad6b0" },
    },
    {
      scope: ["constant.numeric", "constant.language", "constant.character", "variable.parameter"],
      settings: { foreground: "#e6bb84" },
    },
    {
      scope: [
        "entity.name.function",
        "support.function",
        "meta.function-call",
        "entity.other.attribute-name",
      ],
      settings: { foreground: "#8fc4ea" },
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
      settings: { foreground: "#e3a7c1" },
    },
    {
      scope: [
        "variable",
        "meta.definition.variable",
        "entity.name.namespace",
        "entity.name.module",
      ],
      settings: { foreground: "#dddbe6" },
    },
    {
      scope: ["meta.attribute", "meta.annotation", "entity.name.function.macro"],
      settings: { foreground: "#8fc4ea" },
    },
    {
      scope: ["markup.deleted"],
      settings: { foreground: "#f0848c" },
    },
    {
      scope: ["markup.heading"],
      settings: { foreground: "#b9a3f5", fontStyle: "bold" },
    },
  ],
};

export const dawnTheme: ThemeRegistrationAny = {
  name: "dawn",
  type: "light",
  colors: { "editor.background": "#f7f6f9", "editor.foreground": "#2b2836" },
  tokenColors: [
    {
      scope: ["comment", "punctuation.definition.comment"],
      settings: { foreground: "#7b778a", fontStyle: "italic" },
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
      settings: { foreground: "#6a3fd0" },
    },
    {
      scope: ["keyword.operator", "punctuation"],
      settings: { foreground: "#6a6679" },
    },
    {
      scope: ["string", "string.quoted", "punctuation.definition.string", "markup.inserted"],
      settings: { foreground: "#17734f" },
    },
    {
      scope: ["constant.numeric", "constant.language", "constant.character", "variable.parameter"],
      settings: { foreground: "#99540c" },
    },
    {
      scope: [
        "entity.name.function",
        "support.function",
        "meta.function-call",
        "entity.other.attribute-name",
      ],
      settings: { foreground: "#1a6495" },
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
      settings: { foreground: "#a02f68" },
    },
    {
      scope: [
        "variable",
        "meta.definition.variable",
        "entity.name.namespace",
        "entity.name.module",
      ],
      settings: { foreground: "#2b2836" },
    },
    {
      scope: ["meta.attribute", "meta.annotation", "entity.name.function.macro"],
      settings: { foreground: "#1a6495" },
    },
    {
      scope: ["markup.deleted"],
      settings: { foreground: "#b52c3d" },
    },
    {
      scope: ["markup.heading"],
      settings: { foreground: "#6a3fd0", fontStyle: "bold" },
    },
  ],
};
