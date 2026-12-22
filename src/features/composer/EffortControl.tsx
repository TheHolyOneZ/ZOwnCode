import { useState } from "react";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { cn } from "@/lib/cn";
import { EFFORTS, type Effort } from "@/lib/types";

export const EFFORT_LABEL: Record<Effort, string> = {
  off: "Off",
  low: "Low",
  medium: "Medium",
  high: "High",
  xhigh: "Extra high",
  max: "Max",
};
const HINT: Record<Effort, string> = {
  off: "Answers right away",
  low: "Fast and cheap",
  medium: "Good for most coding",
  high: "Thinks carefully first",
  xhigh: "For hard problems",
  max: "Slowest and most expensive",
};

function Bars({ value, on = true }: { value: Effort; on?: boolean }) {
  const strength = EFFORTS.indexOf(value);
  return (
    <span aria-hidden className="flex h-3 shrink-0 items-end gap-[2px]">
      {[1, 2, 3, 4, 5].map((n) => (
        <span
          key={n}
          className={cn(
            "w-[3px] rounded-[1px]",
            n > strength ? "bg-fg-4/45" : on ? "bg-fg-2" : "bg-fg-4",
          )}
          style={{ height: 3 + n * 1.8 }}
        />
      ))}
    </span>
  );
}

export function EffortControl({
  value,
  allowed,
  onChange,
}: {
  value: Effort;
  allowed: Effort[];
  onChange: (e: Effort) => void;
}) {
  const [open, setOpen] = useState(false);
  const steps = EFFORTS.filter((e) => allowed.includes(e));
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <button
          type="button"
          title={`Thinking: ${EFFORT_LABEL[value]}`}
          aria-label={`Thinking: ${EFFORT_LABEL[value]}`}
          className="flex h-7 items-center rounded-ctl px-2 transition-colors hover:bg-glass-2 data-[state=open]:bg-glass-2"
        >
          <Bars value={value} />
        </button>
      </PopoverTrigger>
      <PopoverContent className="w-[300px]">
        <p className="px-2.5 pt-1 pb-1.5 text-2xs text-fg-4">How long it thinks before it acts</p>
        {steps.length > 1 ? (
          <div role="radiogroup" aria-label="Thinking" className="flex flex-col gap-px">
            {steps.map((e) => {
              const on = e === value;
              return (
                // biome-ignore lint/a11y/useSemanticElements: rich rows styled as a radio list
                <button
                  key={e}
                  type="button"
                  role="radio"
                  aria-checked={on}
                  onClick={() => {
                    onChange(e);
                    setOpen(false);
                  }}
                  className={cn(
                    "flex h-8 items-center gap-3 rounded-ctl px-2.5 text-left transition-colors",
                    on ? "bg-glass-2 text-fg" : "text-fg-2 hover:bg-glass",
                  )}
                >
                  <Bars value={e} on={on} />
                  <span className="w-[70px] shrink-0 text-ui">{EFFORT_LABEL[e]}</span>
                  <span className="min-w-0 truncate text-2xs text-fg-3">{HINT[e]}</span>
                </button>
              );
            })}
          </div>
        ) : (
          <p className="px-2.5 pb-1.5 text-ui text-fg-2">
            {steps[0] === "off"
              ? "This model answers without a thinking phase."
              : "This model decides by itself how long to think."}
          </p>
        )}
      </PopoverContent>
    </Popover>
  );
}
