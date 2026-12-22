import { Check, Search, X } from "lucide-react";
import { cn } from "@/lib/cn";

export const LIST = "lit overflow-hidden rounded-card bg-glass";
export const ROW = "border-b border-line last:border-b-0";
export const FIELD =
  "well rounded-ctl px-2.5 text-ui text-fg outline-none transition-shadow placeholder:text-fg-4 focus:shadow-[inset_0_0_0_1px_var(--line-3)]";
export const CHIP =
  "flex h-7 items-center gap-1.5 rounded-ctl px-2.5 text-ui transition-colors [&_svg]:shrink-0";

export function Page({ wide, children }: { wide?: boolean; children: React.ReactNode }) {
  return (
    <div className="h-full overflow-y-auto">
      <div
        className={cn("mx-auto w-full px-8 pt-9 pb-20", wide ? "max-w-[1080px]" : "max-w-[880px]")}
      >
        {children}
      </div>
    </div>
  );
}

export function PageHead({
  title,
  actions,
  children,
}: {
  title: string;
  actions?: React.ReactNode;
  children?: React.ReactNode;
}) {
  return (
    <header className="flex items-start justify-between gap-6">
      <div className="min-w-0">
        <h1 className="text-[26px] leading-8 font-semibold tracking-[-0.015em] text-ink">
          {title}
        </h1>
        {children && (
          <p className="mt-2 max-w-[64ch] text-ui leading-relaxed text-fg-2">{children}</p>
        )}
      </div>
      {actions && <div className="flex shrink-0 items-center gap-1.5 pt-1">{actions}</div>}
    </header>
  );
}

export function SectionHead({
  title,
  note,
  icon,
  action,
  className,
}: {
  title: string;
  note?: React.ReactNode;
  icon?: React.ReactNode;
  action?: React.ReactNode;
  className?: string;
}) {
  return (
    <div className={cn("mb-2 flex min-h-6 items-center justify-between gap-4", className)}>
      <div className="flex min-w-0 items-center gap-2">
        {icon}
        <h2 className="shrink-0 text-ui font-medium text-fg">{title}</h2>
        {note && <span className="min-w-0 truncate text-2xs text-fg-3">{note}</span>}
      </div>
      {action}
    </div>
  );
}

export function SearchBox({
  value,
  onChange,
  label,
  className,
}: {
  value: string;
  onChange: (value: string) => void;
  label: string;
  className?: string;
}) {
  return (
    <label
      className={cn(
        "well flex h-7 items-center gap-2 rounded-ctl px-2.5 transition-shadow focus-within:shadow-[inset_0_0_0_1px_var(--line-3)]",
        className,
      )}
    >
      <Search className="size-3.5 shrink-0 text-fg-4" strokeWidth={1.8} />
      <input
        value={value}
        aria-label={label}
        placeholder={label}
        spellCheck={false}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={(e) => {
          if (e.key !== "Escape" || !value) return;
          e.stopPropagation();
          onChange("");
        }}
        className="min-w-0 flex-1 bg-transparent text-ui text-fg outline-none placeholder:text-fg-4"
      />
      {value && (
        <button
          type="button"
          aria-label="Clear search"
          onClick={() => onChange("")}
          className="-mr-1 grid size-5 shrink-0 place-items-center rounded-[4px] text-fg-4 hover:text-fg"
        >
          <X className="size-3.5" />
        </button>
      )}
    </label>
  );
}

export function Tick({ on, className }: { on: boolean; className?: string }) {
  return (
    <span
      aria-hidden
      className={cn(
        "grid size-4 shrink-0 place-items-center rounded-[4px] transition-colors",
        on ? "bg-iris text-on-accent" : "shadow-[inset_0_0_0_1px_var(--line-3)]",
        className,
      )}
    >
      {on && <Check className="size-3" strokeWidth={3} />}
    </span>
  );
}
