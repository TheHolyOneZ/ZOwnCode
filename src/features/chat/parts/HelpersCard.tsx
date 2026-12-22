import { Check, ChevronRight, Circle, CircleX, Loader2, Users } from "lucide-react";
import { useState } from "react";
import { cn } from "@/lib/cn";
import { compactNumber, formatDuration } from "@/lib/format";
import { findModel } from "@/lib/models";
import type { Helper, ToolCall } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { Markdown } from "./Markdown";

const ICON = {
  waiting: <Circle className="size-3.5 text-fg-4" strokeWidth={1.8} />,
  running: <Loader2 className="size-3.5 animate-spin text-iris" />,
  done: <Check className="size-3.5 text-mint" strokeWidth={2} />,
  failed: <CircleX className="size-3.5 text-rose" strokeWidth={1.8} />,
};

export function HelpersCard({ call, helpers }: { call: ToolCall; helpers: Helper[] }) {
  const done = helpers.filter((h) => h.status === "done" || h.status === "failed").length;
  const busy = call.status === "running";
  const model = useChats((s) => findModel(s.models, helpers[0]?.model)?.label);
  return (
    <div className="well -mx-3.5 my-1.5 overflow-hidden rounded-card">
      <div className="flex h-9 items-center gap-2 border-b border-line px-3.5 text-ui">
        <Users className={cn("size-3.5", busy ? "text-iris" : "text-fg-4")} strokeWidth={1.8} />
        <span className="text-fg-2">
          {helpers.length === 1 ? "A helper" : `${helpers.length} helpers`}
          {busy ? " looking into it" : " looked into it"}
        </span>
        <span className="ml-auto flex min-w-0 items-center gap-2 text-2xs text-fg-4 tabular-nums">
          {model && <span className="truncate">{model}</span>}
          {busy && helpers.length > 1 && (
            <span className="shrink-0">
              {done} of {helpers.length} done
            </span>
          )}
        </span>
      </div>
      {helpers.map((h, i) => (
        <HelperRow key={i} helper={h} />
      ))}
    </div>
  );
}

function HelperRow({ helper: h }: { helper: Helper }) {
  const [open, setOpen] = useState(false);
  const now = h.steps[h.steps.length - 1];
  const read = h.usage.inputTokens + h.usage.cacheReadTokens + h.usage.cacheWriteTokens;
  const expandable = h.steps.length > 0 || !!h.report;
  return (
    <div className="border-b border-line last:border-0">
      <button
        type="button"
        disabled={!expandable}
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
        className="flex w-full min-w-0 items-center gap-2 px-3.5 py-2 text-left text-ui transition-colors enabled:hover:bg-glass"
      >
        <span className="grid size-4 shrink-0 place-items-center">{ICON[h.status]}</span>
        <span className="min-w-0 shrink-0 max-w-[50%] truncate text-fg-2">{h.title}</span>
        <span className="min-w-0 flex-1 truncate text-2xs text-fg-4">
          {h.status === "running" ? (now ?? "Starting") : h.status === "waiting" ? "Waiting" : ""}
        </span>
        <span className="shrink-0 text-2xs text-fg-4 tabular-nums">
          {h.stepCount > 0 && `${h.stepCount} ${h.stepCount === 1 ? "step" : "steps"}`}
          {h.durationMs != null && `, ${formatDuration(h.durationMs)}`}
        </span>
        <ChevronRight
          className={cn(
            "size-3.5 shrink-0 text-fg-4 transition-transform",
            !expandable && "invisible",
            open && "rotate-90",
          )}
        />
      </button>
      {open && (
        <div className="pr-3.5 pb-3 pl-9.5">
          {h.steps.length > 0 && (
            <ul className="max-h-40 overflow-auto text-2xs leading-[1.75] text-fg-4">
              {h.stepCount > h.steps.length && (
                <li>{h.stepCount - h.steps.length} earlier steps</li>
              )}
              {h.steps.map((s, i) => (
                <li key={i} className="truncate" title={s}>
                  {s}
                </li>
              ))}
            </ul>
          )}
          {h.report &&
            (h.status === "failed" ? (
              <p className="mt-2 text-2xs leading-relaxed text-rose">{h.report}</p>
            ) : (
              <div className="mt-2 border-t border-line pt-2 text-ui">
                <Markdown text={h.report} />
              </div>
            ))}
          {read > 0 && (
            <p className="mt-2 text-2xs text-fg-4 tabular-nums">
              {compactNumber(read)} tokens read, {compactNumber(h.usage.outputTokens)} written
            </p>
          )}
        </div>
      )}
    </div>
  );
}
