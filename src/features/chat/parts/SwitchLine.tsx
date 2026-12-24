import { ArrowRightLeft } from "lucide-react";
import type { Part } from "@/lib/types";

type SwitchPart = Extract<Part, { type: "switch" }>;

const WHY: Record<SwitchPart["why"], string> = {
  limit: "reached its limit",
  reserve: "is almost at its limit",
  down: "didn't answer",
  picked: "handed over",
};

export function SwitchLine({ from, to, why }: Omit<SwitchPart, "type">) {
  return (
    <div role="note" className="flex min-h-7 items-center gap-3 py-0.5 text-2xs text-fg-3">
      <span className="-ml-7 grid size-5 shrink-0 place-items-center">
        <ArrowRightLeft className="size-3.5" strokeWidth={1.8} />
      </span>
      <span className="-ml-1 min-w-0">
        {from} {WHY[why]}. <span className="text-fg">{to}</span> carries on.
      </span>
      <span aria-hidden className="h-px min-w-4 flex-1 bg-line" />
    </div>
  );
}
