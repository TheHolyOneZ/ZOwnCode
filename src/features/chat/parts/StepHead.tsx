import { ChevronDown, Wrench } from "lucide-react";
import { memo, useState } from "react";
import { cn } from "@/lib/cn";
import type { Message, Part } from "@/lib/types";
import { type SavedKind, STEP_KINDS } from "@/lib/workflows";
import { useChats } from "@/stores/chats";
import { ToolCallView } from "./ToolCalls";

type StepPart = Extract<Part, { type: "step" }>;

export const stepOf = (m: Message): StepPart | undefined =>
  m.parts.find((p): p is StepPart => p.type === "step");

function name(step: StepPart): string {
  if (step.kind === "fix") return `Fixing after ${step.title}`;
  if (step.round && step.kind !== "plan") return `${step.title} again`;
  return step.title;
}

export const StepHead = memo(function StepHead({
  message,
  model,
  provider,
}: {
  message: Message;
  model?: string;
  provider?: string;
}) {
  const [open, setOpen] = useState(false);
  const label = useChats(
    (s) => s.models.find((m) => m.providerId === provider && m.modelId === model)?.label ?? model,
  );
  const step = stepOf(message);
  if (!step) return null;
  const Icon = step.kind === "fix" ? Wrench : STEP_KINDS[step.kind as SavedKind].icon;
  const calls = message.parts.flatMap((p) => (p.type === "tool" ? [p.call] : []));
  const errors = message.parts.flatMap((p) => (p.type === "error" ? [p.message] : []));
  return (
    <div>
      <div className="flex items-center gap-3">
        <button
          type="button"
          aria-expanded={step.text ? open : undefined}
          disabled={!step.text}
          onClick={() => setOpen((v) => !v)}
          className="group/step -ml-7 flex h-7 shrink-0 items-center gap-2 rounded-ctl pr-1.5 text-ui text-fg enabled:hover:bg-glass"
        >
          <span className="grid size-5 place-items-center text-fg-3">
            <Icon className="size-3.5" strokeWidth={1.8} />
          </span>
          <span className="font-semibold">{name(step)}</span>
          {step.text && (
            <ChevronDown
              className={cn(
                "size-3 text-fg-4 transition-transform group-hover/step:text-fg-2",
                !open && "-rotate-90",
              )}
            />
          )}
        </button>
        <span aria-hidden className="h-px min-w-4 flex-1 bg-line" />
        <span className="flex shrink-0 items-center gap-2 text-2xs text-fg-4">
          {label && <span className="max-w-[200px] truncate">{label}</span>}
          <span className="tabular-nums">
            {step.round
              ? `Round ${step.round}${step.rounds ? ` of ${step.rounds}` : ""}`
              : `Step ${step.index + 1} of ${step.total}`}
          </span>
        </span>
      </div>
      {open && step.text && (
        <p className="selectable mt-2.5 max-h-72 overflow-y-auto -mx-3.5 rounded-card bg-surface-2 px-3.5 py-2.5 text-ui leading-relaxed whitespace-pre-wrap text-fg-3">
          {step.text}
        </p>
      )}
      {calls.length > 0 && (
        <div className="mt-0.5">
          {calls.map((c) => (
            <ToolCallView key={c.id} call={c} />
          ))}
        </div>
      )}
      {errors.map((e) => (
        <p key={e} className="mt-2 text-ui text-rose">
          {e}
        </p>
      ))}
    </div>
  );
});
