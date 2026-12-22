import { FIELD, LIST, ROW } from "@/components/ui/page";
import { cn } from "@/lib/cn";

export function Header({ title, sub }: { title: string; sub?: string }) {
  return (
    <div className="mb-6 pr-8">
      <h2 className="text-[20px] leading-7 font-semibold tracking-[-0.015em] text-ink">{title}</h2>
      {sub && <p className="mt-1 max-w-[64ch] text-ui leading-relaxed text-fg-3">{sub}</p>}
    </div>
  );
}

export function Group({
  title,
  hint,
  action,
  list,
  children,
}: {
  title: string;
  hint?: string;
  action?: React.ReactNode;
  list?: boolean;
  children: React.ReactNode;
}) {
  return (
    <section className="mt-7 first:mt-0">
      <div className="mb-2 flex min-h-6 items-center justify-between gap-4">
        <div className="min-w-0">
          <h3 className="text-ui font-medium text-fg">{title}</h3>
          {hint && <p className="mt-0.5 max-w-[72ch] text-2xs text-fg-3">{hint}</p>}
        </div>
        {action}
      </div>
      <div className={list ? LIST : "flex flex-col gap-2.5"}>{children}</div>
    </section>
  );
}

export function Rows({ children }: { children: React.ReactNode }) {
  return <div className={LIST}>{children}</div>;
}

export function Row({
  label,
  hint,
  children,
}: {
  label: string;
  hint?: string;
  children: React.ReactNode;
}) {
  return (
    <div className={cn(ROW, "flex min-h-12 items-center justify-between gap-6 px-4 py-2.5")}>
      <div className="min-w-0">
        <div className="text-ui text-fg">{label}</div>
        {hint && <div className="mt-0.5 max-w-[56ch] text-2xs text-fg-3">{hint}</div>}
      </div>
      {children}
    </div>
  );
}

export function TextField({ className, ...props }: React.InputHTMLAttributes<HTMLInputElement>) {
  return (
    <input
      spellCheck={false}
      autoComplete="off"
      className={cn(FIELD, "h-8 w-full", className)}
      {...props}
    />
  );
}

export const AREA = `${FIELD} w-full resize-none py-1.5 font-mono text-[12px]`;

export function Tag({
  tone = "muted",
  children,
}: {
  tone?: "muted" | "ok" | "warn" | "bad";
  children: React.ReactNode;
}) {
  return (
    <span
      className={cn(
        "inline-flex shrink-0 items-center gap-1 text-2xs font-normal",
        tone === "muted" && "text-fg-3",
        tone === "ok" && "text-mint",
        tone === "warn" && "text-amber",
        tone === "bad" && "text-rose",
      )}
    >
      {children}
    </span>
  );
}

export function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v.toFixed(v < 10 ? 1 : 0)} ${units[i]}`;
}
