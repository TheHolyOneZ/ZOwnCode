import { ChevronRight, Settings2, Workflow as WorkflowIcon, X } from "lucide-react";
import { useState } from "react";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Tip } from "@/components/ui/tooltip";
import { cn } from "@/lib/cn";
import type { Workflow } from "@/lib/types";
import { type SavedKind, STEP_KINDS } from "@/lib/workflows";
import { useUi } from "@/stores/ui";
import { useWorkflows } from "@/stores/workflows";

export function StepTrail({ workflow }: { workflow: Workflow }) {
  return (
    <span className="mt-1.5 flex flex-wrap items-center gap-x-1 gap-y-0.5 text-2xs text-fg-4">
      {workflow.steps.map((s, i) => {
        const Icon = STEP_KINDS[s.kind as SavedKind].icon;
        return (
          <span key={s.id} className="flex items-center gap-1">
            {i > 0 && <ChevronRight className="size-2.5" />}
            <Icon className="size-3" strokeWidth={1.8} />
            {s.title}
          </span>
        );
      })}
    </span>
  );
}

export function WorkflowPicker() {
  const list = useWorkflows((s) => s.list);
  const picked = useWorkflows((s) => s.picked);
  const pick = useWorkflows((s) => s.pick);
  const openSettings = useUi((s) => s.openSettings);
  const [open, setOpen] = useState(false);
  const current = list.find((w) => w.id === picked);
  if (list.length === 0) return null;
  return (
    <div
      className={cn(
        "flex h-7 min-w-0 items-center rounded-ctl text-ui",
        current && "bg-glass-2 text-fg",
      )}
    >
      <Popover open={open} onOpenChange={setOpen}>
        <Tip label="Run a workflow" side="top">
          <PopoverTrigger asChild>
            <button
              type="button"
              aria-label={current ? `Workflow: ${current.name}` : "Run a workflow"}
              className={cn(
                "flex h-7 min-w-0 items-center gap-1.5 rounded-ctl px-2 transition-colors",
                !current && "text-fg-3 hover:bg-glass-2 hover:text-fg data-[state=open]:bg-glass-2",
              )}
            >
              <WorkflowIcon className="size-3.5 shrink-0" strokeWidth={1.8} />
              {current && <span className="max-w-[180px] truncate">{current.name}</span>}
            </button>
          </PopoverTrigger>
        </Tip>
        <PopoverContent side="top" align="start" className="w-[350px] overflow-hidden">
          <div role="radiogroup" aria-label="Workflow" className="min-h-0 overflow-y-auto">
            <div className="flex flex-col gap-px">
              {list.map((w) => {
                const on = w.id === picked;
                return (
                  // biome-ignore lint/a11y/useSemanticElements: rich rows styled as a radio list
                  <button
                    key={w.id}
                    type="button"
                    role="radio"
                    aria-checked={on}
                    onClick={() => {
                      pick(on ? null : w.id);
                      setOpen(false);
                    }}
                    className={cn(
                      "block w-full rounded-ctl px-2.5 py-2 text-left transition-colors",
                      on ? "bg-glass-2" : "hover:bg-glass",
                    )}
                  >
                    <span className={cn("block text-ui", on ? "text-fg" : "text-fg-2")}>
                      {w.name}
                    </span>
                    {w.description && (
                      <span className="mt-0.5 block text-2xs leading-relaxed text-fg-3">
                        {w.description}
                      </span>
                    )}
                    <StepTrail workflow={w} />
                  </button>
                );
              })}
            </div>
          </div>
          <button
            type="button"
            onClick={() => {
              setOpen(false);
              openSettings("workflows");
            }}
            className="mt-1.5 flex h-8 w-full shrink-0 items-center gap-2 border-t border-line px-2.5 text-2xs text-fg-3 transition-colors hover:bg-glass hover:text-fg"
          >
            <Settings2 className="size-3.5" strokeWidth={1.8} />
            Change or add workflows
          </button>
        </PopoverContent>
      </Popover>
      {current && (
        <button
          type="button"
          aria-label="Don't use a workflow"
          onClick={() => pick(null)}
          className="grid h-7 w-6 place-items-center rounded-ctl opacity-70 transition-opacity hover:opacity-100"
        >
          <X className="size-3" strokeWidth={2.2} />
        </button>
      )}
    </div>
  );
}
