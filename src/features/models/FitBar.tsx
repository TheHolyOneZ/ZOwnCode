import { cn } from "@/lib/cn";
import type { Fit, Hardware } from "@/lib/types";

const COLOR: Record<Fit, string> = { fast: "bg-mint", slow: "bg-amber", too_big: "bg-fg-4" };
const CARD = 0.68;

export const FIT_LABEL: Record<Fit, string> = {
  fast: "Fast",
  slow: "Slower",
  too_big: "Too big",
};

export function FitBar({
  needs,
  fit,
  hw,
  className,
}: {
  needs: number;
  fit: Fit;
  hw: Hardware;
  className?: string;
}) {
  const own = hw.gpu ? hw.gpu.memory : hw.memory;
  const spill = hw.gpu && !hw.gpu.shared ? hw.memory * 0.6 : 0;
  const card = spill ? CARD : 1;
  const inCard = Math.min(1, needs / own) * card;
  const over = spill ? Math.min(1, Math.max(0, needs - own) / spill) * (1 - card) : 0;
  return (
    <span className={cn("relative block h-1.5 rounded-full bg-glass-2", className)} aria-hidden>
      <span
        className={cn("absolute inset-y-0 left-0 rounded-full", COLOR[fit])}
        style={{ width: `${Math.max(3, (inCard + over) * 100)}%` }}
      />
      {spill > 0 && (
        <span className="absolute -inset-y-[3px] w-px bg-fg-3" style={{ left: `${card * 100}%` }} />
      )}
    </span>
  );
}
