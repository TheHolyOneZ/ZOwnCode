import { FilePen } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { cn } from "@/lib/cn";
import { codePlugin, codeThemes } from "@/lib/codePlugin";
import { isNewFile, sideOf, worthColours } from "@/lib/diffTokens";
import { basename } from "@/lib/format";
import { languageOf } from "@/lib/highlight";
import type { DiffLine } from "@/lib/types";
import { useResolvedTheme } from "@/stores/ui";

type Highlight = Parameters<typeof codePlugin.highlight>[0];
type Token =
  ReturnType<typeof codePlugin.highlight> extends infer R
    ? NonNullable<R> extends { tokens: (infer T)[][] }
      ? T
      : never
    : never;

function useTokens(lines: DiffLine[], name: string | undefined) {
  const [tokens, setTokens] = useState<Record<number, Token[]>>({});
  useEffect(() => {
    const language = name && languageOf(basename(name));
    setTokens({});
    if (!language || !worthColours(lines)) return;
    let live = true;
    const drops = lines.some((l) => l.kind === "del")
      ? (["add", "del"] as const)
      : ["del" as const];
    for (const drop of drops) {
      const side = sideOf(lines, drop);
      const place = (rows: Token[][]) => {
        if (!live) return;
        const found: Record<number, Token[]> = {};
        rows.forEach((row, i) => {
          const line = side.at[i];
          if (line === undefined) return;
          if (drop === "del" || lines[line].kind === "del") found[line] = row;
        });
        setTokens((now) => ({ ...now, ...found }));
      };
      const ready = codePlugin.highlight(
        { code: side.code, language: language as Highlight["language"], themes: codeThemes },
        (r) => place(r.tokens),
      );
      if (ready) place(ready.tokens);
    }
    return () => {
      live = false;
    };
  }, [lines, name]);
  return tokens;
}

export function DiffView({
  lines,
  name,
  title,
  note,
  tall,
}: {
  lines: DiffLine[];
  name?: string;
  title?: string;
  note?: string;
  tall?: boolean;
}) {
  const tokens = useTokens(lines, name ?? title);
  const dark = useResolvedTheme() !== "dawn";
  const fresh = useMemo(() => isNewFile(lines), [lines]);
  const colour = (t: Token) =>
    dark ? (t.htmlStyle?.["--shiki-dark"] ?? t.color) : (t.htmlStyle?.color ?? t.color);
  return (
    <div className="well selectable overflow-hidden rounded-card">
      {title && (
        <div className="flex h-7 items-center gap-2 border-b border-line px-3 text-2xs text-fg-3">
          <FilePen className="size-3.5" />
          <span className="min-w-0 truncate font-mono">{title}</span>
          {note && (
            <span className={cn("ml-auto", note === "deleted" ? "text-rose" : "text-mint")}>
              {note}
            </span>
          )}
        </div>
      )}
      <div
        className={cn(
          "overflow-auto py-1.5 font-mono text-[12px] leading-[1.65]",
          !tall && "max-h-[360px]",
        )}
      >
        <div className="w-max min-w-full">
          {lines.map((l, i) =>
            l.kind === "hunk" ? (
              i > 0 && <div key={i} title={l.text} className="my-1.5 h-px bg-line-3" />
            ) : (
              <div
                key={i}
                className={cn(
                  "flex",
                  !fresh && l.kind === "add" && "bg-mint/12",
                  l.kind === "del" && "bg-rose/12",
                )}
              >
                <span className="w-11 shrink-0 pr-2.5 text-right text-fg-4 tabular-nums select-none">
                  {l.newNo ?? l.oldNo}
                </span>
                {!fresh && (
                  <span
                    className={cn(
                      "w-4 shrink-0 select-none",
                      l.kind === "add" ? "text-mint" : "text-rose",
                    )}
                  >
                    {l.kind === "add" ? "+" : l.kind === "del" ? "−" : ""}
                  </span>
                )}
                <span className="pr-4 whitespace-pre text-fg">
                  {tokens[i]?.map((t, k) => (
                    <span key={k} style={{ color: colour(t) }}>
                      {t.content}
                    </span>
                  )) ??
                    (l.text || " ")}
                </span>
              </div>
            ),
          )}
        </div>
      </div>
    </div>
  );
}
