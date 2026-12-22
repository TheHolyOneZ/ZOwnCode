import { CircleX, ShieldQuestion } from "lucide-react";
import { useEffect } from "react";
import { Button } from "@/components/ui/button";
import type { CodeCheck } from "@/lib/types";
import { useChecks } from "@/stores/checks";

const errors = (n: number) => `${n} ${n === 1 ? "error" : "errors"}`;

export function CheckCount({ check }: { check: CodeCheck | undefined }) {
  if (!check || check.total === 0) return null;
  return <span className="shrink-0 text-2xs text-rose">{errors(check.total)}</span>;
}

export function CheckList({ check }: { check: CodeCheck }) {
  if (check.problems.length === 0) return null;
  const many = new Set(check.problems.map((p) => p.path)).size > 1;
  const more = check.total - check.problems.length;
  return (
    <div className="selectable overflow-hidden rounded-card bg-well shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--rose)_35%,transparent)]">
      <div className="flex h-8 items-center gap-2 border-b border-line px-3 text-2xs text-fg-3">
        <CircleX className="size-3.5 text-rose" strokeWidth={1.8} />
        <span className="text-fg-2">{errors(check.total)} after this edit</span>
        <span className="ml-auto truncate text-fg-4">{check.checker}</span>
      </div>
      <ul className="max-h-[220px] overflow-auto py-1.5 text-[12px] leading-[1.6]">
        {check.problems.map((p) => (
          <li
            key={`${p.path}:${p.line}:${p.column}:${p.code ?? ""}:${p.message}`}
            className="flex gap-3 px-3 py-0.5"
          >
            <span className="shrink-0 font-mono text-fg-4 tabular-nums">
              {many && `${p.path}:`}
              {p.line}:{p.column}
            </span>
            <span className="min-w-0 whitespace-pre-wrap text-fg-2">
              {p.message}
              {p.code && <span className="ml-1.5 font-mono text-2xs text-fg-4">{p.code}</span>}
            </span>
          </li>
        ))}
        {more > 0 && <li className="px-3 py-0.5 text-fg-4">and {more} more</li>}
      </ul>
      {check.older > 0 && (
        <p className="border-t border-line px-3 py-1.5 text-2xs text-fg-4">
          {errors(check.older)} from before this edit {check.older === 1 ? "is" : "are"} not listed.
        </p>
      )}
    </div>
  );
}

export function CheckOffer({ check }: { check: CodeCheck }) {
  const settings = useChecks((s) => s.settings);
  const id = check.projectId;
  useEffect(() => {
    if (!settings) void useChecks.getState().load();
  }, [settings]);
  if (!id || !settings?.enabled) return null;
  if (settings.allowed.includes(id) || settings.declined.includes(id)) return null;
  const answer = (allow: boolean) => void useChecks.getState().answer(id, allow);
  return (
    <div className="well -mx-3.5 mt-1 mb-2 flex flex-wrap items-center gap-x-3 gap-y-2 rounded-card px-3.5 py-2.5">
      <ShieldQuestion className="size-4 shrink-0 text-iris" strokeWidth={1.8} />
      <div className="min-w-[220px] flex-1">
        <p className="text-ui text-fg">Check edits in this project for errors?</p>
        <p className="mt-0.5 text-2xs leading-relaxed text-fg-3">
          Runs the {check.checker} tools on this computer after each edit. They can run code from
          the project, so only allow projects you trust.
        </p>
      </div>
      <div className="flex gap-1.5">
        <Button variant="ghost" size="sm" onClick={() => answer(false)}>
          No
        </Button>
        <Button variant="secondary" size="sm" onClick={() => answer(true)}>
          Check edits
        </Button>
      </div>
    </div>
  );
}
