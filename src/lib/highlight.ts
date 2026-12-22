import { dawnTheme, nocturneTheme } from "./shikiTheme";

export function languageOf(name: string): string | null {
  const lower = name.toLowerCase();
  if (lower === "dockerfile") return "docker";
  if (lower === "makefile") return "make";
  const ext = lower.includes(".") ? lower.slice(lower.lastIndexOf(".") + 1) : "";
  const map: Record<string, string> = {
    rs: "rust",
    ts: "ts",
    mts: "ts",
    cts: "ts",
    tsx: "tsx",
    js: "js",
    mjs: "js",
    cjs: "js",
    jsx: "jsx",
    py: "python",
    go: "go",
    java: "java",
    kt: "kotlin",
    kts: "kotlin",
    swift: "swift",
    c: "c",
    h: "c",
    cc: "cpp",
    cpp: "cpp",
    cxx: "cpp",
    hpp: "cpp",
    cs: "csharp",
    rb: "ruby",
    php: "php",
    html: "html",
    htm: "html",
    css: "css",
    scss: "scss",
    sass: "sass",
    less: "less",
    vue: "vue",
    svelte: "svelte",
    astro: "astro",
    sh: "bash",
    bash: "bash",
    zsh: "bash",
    fish: "fish",
    ps1: "powershell",
    sql: "sql",
    lua: "lua",
    dart: "dart",
    zig: "zig",
    ex: "elixir",
    exs: "elixir",
    hs: "haskell",
    scala: "scala",
    clj: "clojure",
    r: "r",
    jl: "julia",
    json: "json",
    jsonc: "jsonc",
    json5: "json5",
    toml: "toml",
    yml: "yaml",
    yaml: "yaml",
    xml: "xml",
    svg: "xml",
    md: "markdown",
    mdx: "mdx",
    graphql: "graphql",
    gql: "graphql",
    proto: "proto",
    tf: "hcl",
    ini: "ini",
    env: "dotenv",
    glsl: "glsl",
    wgsl: "wgsl",
    nix: "nix",
  };
  return map[ext] ?? null;
}

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

export function plainHtml(code: string): string {
  const lines = code.split("\n").map((l) => `<span class="line">${esc(l)}</span>`);
  return `<pre><code>${lines.join("\n")}</code></pre>`;
}

export async function highlight(code: string, name: string, dark: boolean): Promise<string> {
  const lang = languageOf(name);
  if (!lang || code.length > 150_000) return plainHtml(code);
  try {
    const { codeToHtml } = await import("shiki");
    return await codeToHtml(code, { lang, theme: dark ? nocturneTheme : dawnTheme });
  } catch {
    return plainHtml(code);
  }
}
