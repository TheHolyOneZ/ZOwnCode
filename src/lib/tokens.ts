import type { CodeHighlighterPlugin } from "@streamdown/code";

export type Options = Parameters<CodeHighlighterPlugin["highlight"]>[0];
export type Result = NonNullable<ReturnType<CodeHighlighterPlugin["highlight"]>>;

type Token = Result["tokens"][number][number];

const look = (t: Token) =>
  `${t.color ?? ""}|${t.fontStyle ?? ""}|${t.htmlStyle ? JSON.stringify(t.htmlStyle) : ""}`;

export function joinTokens(row: Token[]): Token[] {
  const out: Token[] = [];
  let before = "";
  for (const t of row) {
    const last = out[out.length - 1];
    const now = look(t);
    if (last && (now === before || !t.content.trim())) {
      out[out.length - 1] = { ...last, content: last.content + t.content };
      continue;
    }
    before = now;
    out.push(t);
  }
  return out;
}
