import { cn } from "@/lib/cn";

export type MeterTone = "accent" | "warn" | "bad";

export function meterTone(value: number, blocked?: boolean): MeterTone {
  if (blocked || value >= 0.97) return "bad";
  return value >= 0.8 ? "warn" : "accent";
}

const FILL: Record<MeterTone, string> = {
  accent: "var(--fg-3)",
  warn: "var(--amber)",
  bad: "var(--rose)",
};

export function Meter({
  value,
  tone = "accent",
  live,
  className,
  label,
}: {
  value: number;
  tone?: MeterTone;
  live?: boolean;
  className?: string;
  label?: string;
}) {
  const pct = Math.round(Math.min(1, Math.max(0, value)) * 100);
  return (
    <span
      role="img"
      aria-label={label ? `${label}: ${pct}%` : `${pct}%`}
      className={cn("relative block h-1 overflow-hidden rounded-full bg-glass-2", className)}
    >
      <span
        className="absolute inset-y-0 left-0 overflow-hidden rounded-full transition-[width] duration-500 ease-[var(--ease-out-quint)]"
        style={{ width: `${Math.max(pct, pct > 0 ? 4 : 0)}%`, background: FILL[tone] }}
      >
        {live && (
          <span className="absolute inset-y-0 w-1/3 animate-[meter-sheen_2.2s_ease-in-out_infinite] bg-[linear-gradient(90deg,transparent,rgb(255_255_255/0.45),transparent)]" />
        )}
      </span>
    </span>
  );
}
