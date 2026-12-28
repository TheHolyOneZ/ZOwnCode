import { cn } from "@/lib/cn";
import type { StatsRange } from "@/lib/days";

export function Frame({ className, children }: { className?: string; children: React.ReactNode }) {
  return <div className={cn("h-full overflow-y-auto px-3.5 pt-1 pb-3", className)}>{children}</div>;
}

export function Quiet({ children }: { children: React.ReactNode }) {
  return <p className="py-2 text-ui leading-relaxed text-fg-3">{children}</p>;
}

export function Choice<T extends string>({
  value,
  options,
  onChange,
}: {
  value: T;
  options: { value: T; label: string }[];
  onChange: (value: T) => void;
}) {
  return (
    <div className="-ml-1.5 flex h-7 items-center gap-0.5">
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          aria-pressed={value === o.value}
          onClick={() => onChange(o.value)}
          className={cn(
            "h-6 rounded-[5px] px-1.5 text-2xs whitespace-nowrap transition-colors",
            value === o.value ? "bg-glass-2 text-fg" : "text-fg-3 hover:text-fg",
          )}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}

export const RANGES: { value: StatsRange; label: string }[] = [
  { value: "1", label: "Today" },
  { value: "7", label: "7 days" },
  { value: "30", label: "30 days" },
  { value: "all", label: "All" },
];

export function Headline({ children, note }: { children: React.ReactNode; note: React.ReactNode }) {
  return (
    <>
      <span className="block text-[28px] leading-8 font-semibold tracking-[-0.02em] text-ink tabular-nums">
        {children}
      </span>
      <span className="block text-2xs text-fg-3 tabular-nums">{note}</span>
    </>
  );
}

export function Bars({
  bars,
  top,
  height = 36,
  picked,
  onPick,
  label,
}: {
  bars: { key: string | number; value: number; title?: string; tone?: string }[];
  top?: number;
  height?: number;
  picked?: number | null;
  onPick?: (index: number | null) => void;
  label: string;
}) {
  const most = top ?? Math.max(...bars.map((b) => b.value), 1e-9);
  return (
    <div
      role="img"
      aria-label={label}
      className="flex items-end border-b border-line-2"
      style={{ height }}
      onMouseLeave={onPick && (() => onPick(null))}
    >
      {bars.map((b, i) => (
        <span
          key={b.key}
          title={b.title}
          onMouseEnter={onPick && (() => onPick(i))}
          className="flex h-full min-w-0 flex-1 items-end justify-center px-px"
        >
          <span
            className={cn(
              "block w-full max-w-6 rounded-t-[2px] transition-opacity",
              picked != null && picked !== i && "opacity-45",
            )}
            style={{
              height: b.value > 0 ? `max(2px, ${Math.min(1, b.value / most) * 100}%)` : 0,
              background: b.tone ?? "var(--iris-strong)",
            }}
          />
        </span>
      ))}
    </div>
  );
}
