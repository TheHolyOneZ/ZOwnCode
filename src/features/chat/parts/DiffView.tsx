import { FilePen } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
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

type Rows = Record<number, Token[]>;
const NO_ROWS: Rows = {};

function useTokens(lines: DiffLine[], name: string | undefined): Rows {
  const [found, setFound] = useState<{ lines: DiffLine[]; rows: Rows }>();
  useEffect(() => {
    const language = name && languageOf(basename(name));
    if (!language || !worthColours(lines)) return;
    let live = true;
    const drops = lines.some((l) => l.kind === "del")
      ? (["add", "del"] as const)
      : ["del" as const];
    for (const drop of drops) {
      const side = sideOf(lines, drop);
      const place = (rows: Token[][]) => {
        if (!live) return;
        const mine: Rows = {};
        rows.forEach((row, i) => {
          const line = side.at[i];
          if (line === undefined) return;
          if (drop === "del" || lines[line].kind === "del") mine[line] = row;
        });
        setFound((now) => ({
          lines,
          rows: now?.lines === lines ? { ...now.rows, ...mine } : mine,
        }));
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
  return found?.lines === lines ? found.rows : NO_ROWS;
}

function Found({ text, find }: { text: string; find: string }) {
  const parts: React.ReactNode[] = [];
  const low = text.toLowerCase();
  let at = 0;
  for (let i = low.indexOf(find); i >= 0; i = low.indexOf(find, i + find.length)) {
    parts.push(
      text.slice(at, i),
      <mark key={i} className="rounded-[2px] bg-iris/35 text-fg">
        {text.slice(i, i + find.length)}
      </mark>,
    );
    at = i + find.length;
  }
  return (
    <>
      {parts}
      {text.slice(at)}
    </>
  );
}

export function DiffLines({
  lines,
  name,
  find: wanted = "",
  className,
}: {
  lines: DiffLine[];
  name?: string;
  find?: string;
  className?: string;
}) {
  const tokens = useTokens(lines, name);
  const dark = useResolvedTheme() !== "dawn";
  const fresh = useMemo(() => isNewFile(lines), [lines]);
  const box = useRef<HTMLDivElement>(null);
  const find = wanted.trim().toLowerCase();
  const hit = (l: DiffLine) =>
    !!find && l.kind !== "ctx" && l.kind !== "hunk" && l.text.toLowerCase().includes(find);
  const colour = (t: Token) =>
    dark ? (t.htmlStyle?.["--shiki-dark"] ?? t.color) : (t.htmlStyle?.color ?? t.color);
  // biome-ignore lint/correctness/useExhaustiveDependencies: go to the first match of a new diff
  useEffect(() => {
    if (find) box.current?.querySelector("mark")?.scrollIntoView({ block: "center" });
  }, [lines, find]);
  return (
    <div
      ref={box}
      className={cn("overflow-auto py-1.5 font-mono text-[12px] leading-[1.65]", className)}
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
                {hit(l) ? (
                  <Found text={l.text} find={find} />
                ) : (
                  (tokens[i]?.map((t, k) => (
                    <span key={k} style={{ color: colour(t) }}>
                      {t.content}
                    </span>
                  )) ??
                  (l.text || " "))
                )}
              </span>
            </div>
          ),
        )}
      </div>
    </div>
  );
}

export function DiffView({
  lines,
  name,
  title,
  note,
  tall,
  find,
}: {
  lines: DiffLine[];
  name?: string;
  title?: string;
  note?: string;
  tall?: boolean;
  find?: string;
}) {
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
      <DiffLines
        lines={lines}
        name={name ?? title}
        find={find}
        className={tall ? undefined : "max-h-[360px]"}
      />
    </div>
  );
}
