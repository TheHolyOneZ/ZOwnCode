import { Loader2 } from "lucide-react";
import { cn } from "@/lib/cn";
import type { RunStatus } from "@/lib/types";

export function StatusDot({
  status,
  className,
}: {
  status: RunStatus | "done" | undefined;
  className?: string;
}) {
  if (!status || status === "idle") return null;
  if (status === "running")
    return (
      <span className={cn("grid size-4 shrink-0 place-items-center", className)} title="Working">
        <Loader2 className="size-3.5 animate-spin text-iris" strokeWidth={2.2} />
      </span>
    );
  const look = {
    waiting: { tone: "bg-amber", title: "Needs your answer" },
    error: { tone: "bg-rose", title: "Stopped with an error" },
    done: { tone: "bg-mint", title: "Finished" },
  }[status];
  return (
    <span className={cn("grid size-4 shrink-0 place-items-center", className)} title={look.title}>
      <span className={cn("size-[7px] rounded-full", look.tone)} />
    </span>
  );
}
