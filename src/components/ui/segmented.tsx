import * as m from "motion/react-m";
import { useId } from "react";
import { cn } from "@/lib/cn";

interface SegmentedProps<T extends string> {
  value: T;
  onChange: (v: T) => void;
  options: { value: T; label: React.ReactNode }[];
  className?: string;
}

export function Segmented<T extends string>({
  value,
  onChange,
  options,
  className,
}: SegmentedProps<T>) {
  const id = useId();
  return (
    <div className={cn("well inline-flex shrink-0 rounded-card p-0.5", className)}>
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          onClick={() => onChange(o.value)}
          className={cn(
            "relative h-[26px] whitespace-nowrap rounded-ctl px-3 text-ui transition-colors",
            value === o.value ? "text-fg" : "text-fg-3 hover:text-fg-2",
          )}
        >
          {value === o.value && (
            <m.span
              layoutId={`seg-${id}`}
              className="absolute inset-0 rounded-ctl bg-surface-3 shadow-[0_0_0_1px_var(--line-2)]"
              transition={{ type: "spring", stiffness: 500, damping: 38 }}
            />
          )}
          <span className="relative">{o.label}</span>
        </button>
      ))}
    </div>
  );
}
