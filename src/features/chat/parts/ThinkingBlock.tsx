import { ChevronRight } from "lucide-react";
import { useState } from "react";
import { Shimmer } from "@/components/effects/Shimmer";
import { cn } from "@/lib/cn";
import { formatDuration } from "@/lib/format";

export function ThinkingBlock({
  text,
  durationMs,
  streaming,
}: {
  text: string;
  durationMs?: number;
  streaming?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const empty = !text.trim();
  const expanded = (open || streaming) && !empty;

  return (
    <div className="group/think">
      <button
        type="button"
        disabled={empty}
        onClick={() => setOpen((o) => !o)}
        aria-expanded={empty ? undefined : expanded}
        className="-ml-1.5 flex h-[26px] items-center gap-1.5 rounded-ctl px-1.5 text-ui text-fg-3 transition-colors enabled:hover:bg-glass enabled:hover:text-fg-2"
      >
        {streaming ? (
          <Shimmer text="Thinking" speed={2.2} />
        ) : (
          <span>
            {durationMs && durationMs >= 1000
              ? `Thought for ${formatDuration(durationMs)}`
              : "Thought briefly"}
          </span>
        )}
        {!empty && (
          <ChevronRight
            className={cn(
              "size-3.5 text-fg-4 opacity-0 transition-transform duration-150 group-hover/think:opacity-100",
              expanded && "rotate-90 opacity-100",
            )}
            strokeWidth={2}
          />
        )}
      </button>
      {expanded && (
        <div className="selectable my-1 max-h-72 overflow-y-auto border-l border-line-2 pl-3.5 text-ui leading-relaxed whitespace-pre-wrap text-fg-3">
          {text}
        </div>
      )}
    </div>
  );
}
