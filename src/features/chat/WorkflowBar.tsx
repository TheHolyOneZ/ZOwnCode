import { Check, CircleAlert, Loader2, Minus, Pause, Play, SkipForward, X } from "lucide-react";
import { useState } from "react";
import { Button } from "@/components/ui/button";
import { Tip } from "@/components/ui/tooltip";
import { cn } from "@/lib/cn";
import type { GoOn, RunStep, WorkflowRun } from "@/lib/types";
import { headline, nextTitle, type SavedKind, STEP_KINDS } from "@/lib/workflows";
import { useWorkflows } from "@/stores/workflows";

function Mark({ item, run, here }: { item: RunStep; run: WorkflowRun; here: boolean }) {
  const box = "grid size-[18px] shrink-0 place-items-center rounded-[4px] [&_svg]:size-3";
  if (here && run.status === "running")
    return (
      <span className={cn(box, "text-iris")}>
        <Loader2 className="animate-spin" strokeWidth={2.4} />
      </span>
    );
  if (here && run.status === "waiting")
    return (
      <span className={cn(box, "bg-amber/14 text-amber")}>
        <Pause strokeWidth={2.4} />
      </span>
    );
  if (here && run.status === "stopped")
    return (
      <span className={cn(box, "bg-glass-2 text-fg-2")}>
        <Pause strokeWidth={2.4} />
      </span>
    );
  if (item.state === "done")
    return (
      <span className={cn(box, "bg-mint/12 text-mint")}>
        <Check strokeWidth={2.6} />
      </span>
    );
  if (item.state === "failed")
    return (
      <span className={cn(box, "bg-rose/12 text-rose")}>
        <CircleAlert strokeWidth={2.4} />
      </span>
    );
  if (item.state === "skipped")
    return (
      <span className={cn(box, "bg-glass-2 text-fg-4")}>
        <Minus strokeWidth={2.4} />
      </span>
    );
  const Icon = STEP_KINDS[item.step.kind as SavedKind].icon;
  return (
    <span className={cn(box, "text-fg-4")}>
      <Icon strokeWidth={1.8} />
    </span>
  );
}

export function WorkflowBar({ run }: { run: WorkflowRun }) {
  const [busy, setBusy] = useState(false);
  const { goOn, dismiss } = useWorkflows.getState();
  const act = async (how: GoOn) => {
    setBusy(true);
    window.dispatchEvent(new Event("zown:latest"));
    await goOn(run.chatId, how);
    setBusy(false);
  };
  const next = nextTitle(run);
  const settled = run.status !== "running";
  const planning = run.steps[run.position]?.step.kind === "plan";
  return (
    <section aria-label={`Workflow ${run.name}`} className="border-b border-line px-2 py-1.5">
      <ol className="flex min-w-0 items-center gap-1">
        {run.steps.map((s, i) => {
          const here = i === run.position && run.status !== "done";
          return (
            <li key={s.step.id} className="flex min-w-0 items-center gap-1">
              {i > 0 && <span aria-hidden className="h-px w-3 shrink-0 bg-line-2" />}
              <Tip label={s.note ?? STEP_KINDS[s.step.kind as SavedKind].hint} side="top">
                <span
                  aria-current={here ? "step" : undefined}
                  className={cn(
                    "flex h-6 min-w-0 items-center gap-1.5 rounded-[4px] px-1 text-ui",
                    here ? "text-fg" : s.state === "done" ? "text-fg-2" : "text-fg-4",
                  )}
                >
                  <Mark item={s} run={run} here={here} />
                  <span className="truncate">{s.step.title}</span>
                  {here && run.status === "running" && run.round > 0 && s.step.rounds > 0 && (
                    <span className="shrink-0 text-2xs text-fg-3 tabular-nums">
                      {run.round}/{s.step.rounds}
                    </span>
                  )}
                </span>
              </Tip>
            </li>
          );
        })}
        <li className="ml-auto shrink-0 pl-2">
          {settled && (
            <Tip label="Close this workflow" side="top">
              <button
                type="button"
                aria-label="Close this workflow"
                onClick={() => void dismiss(run.chatId)}
                className="grid size-6 place-items-center rounded-[4px] text-fg-4 transition-colors hover:bg-glass-2 hover:text-fg"
              >
                <X className="size-3.5" />
              </button>
            </Tip>
          )}
        </li>
      </ol>
      {settled && (
        <div className="mt-1 flex items-center gap-2 pb-0.5">
          <p
            role="status"
            className={cn(
              "selectable line-clamp-3 min-w-0 flex-1 px-1.5 text-ui",
              run.status === "failed" ? "text-rose" : "text-fg-3",
            )}
          >
            {headline(run)}
          </p>
          {run.status === "waiting" && (
            <Button
              variant={planning ? "secondary" : "primary"}
              size="xs"
              disabled={busy}
              onClick={() => void act("continue")}
            >
              <Play /> {next ? `Go on to ${next}` : "Go on"}
            </Button>
          )}
          {(run.status === "stopped" || run.status === "failed") && (
            <>
              {next && (
                <Button variant="ghost" size="xs" disabled={busy} onClick={() => void act("skip")}>
                  <SkipForward /> Skip to {next}
                </Button>
              )}
              <Button
                variant="secondary"
                size="xs"
                disabled={busy}
                onClick={() => void act("continue")}
              >
                <Play /> {run.status === "failed" ? "Try again" : "Continue"}
              </Button>
            </>
          )}
        </div>
      )}
    </section>
  );
}
