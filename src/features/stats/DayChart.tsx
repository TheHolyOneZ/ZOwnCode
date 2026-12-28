import { useRef, useState } from "react";
import { cn } from "@/lib/cn";
import { compactNumber, formatMoney } from "@/lib/format";
import { type DayUse, ticks } from "@/lib/stats";
import { hours } from "@/lib/worktime";

export type Measure = "tokens" | "cost" | "ms";

const HOUR = 3_600_000;
const NAME: Record<Measure, string> = { cost: "Cost", tokens: "Tokens", ms: "Work time" };

const HEIGHT = 190;
const AXIS_W = "w-12";

export const shown = (measure: Measure, n: number) =>
  measure === "cost" ? formatMoney(n) : measure === "ms" ? hours(n) : compactNumber(n);

const mark = (measure: Measure, v: number) =>
  measure === "cost"
    ? `$${Number(v.toFixed(4)).toLocaleString("en-US")}`
    : measure === "ms"
      ? `${Number((v / HOUR).toFixed(2))}h`
      : compactNumber(v);

export function dayName(d: DayUse, step: number, long = false): string {
  const date = new Date(d.start);
  const format: Intl.DateTimeFormatOptions = {
    ...(long && step === 1 ? { weekday: "long" } : {}),
    day: "numeric",
    month: "short",
  };
  const text = date.toLocaleDateString([], format);
  return long && step > 1 ? `Week from ${text}` : text;
}

export function DayChart({
  days,
  step,
  measure,
}: {
  days: DayUse[];
  step: number;
  measure: Measure;
}) {
  const [at, setAt] = useState<number | null>(null);
  const box = useRef<HTMLDivElement>(null);
  const unit = measure === "ms" ? HOUR : 1;
  const axis = ticks(Math.max(...days.map((d) => d[measure])) / unit).map((v) => v * unit);
  const top = axis.at(-1) || 1;
  const every = Math.max(1, Math.ceil(days.length / 8));
  const hovered = at === null ? undefined : days[at];

  return (
    <div className="flex gap-2.5">
      <div
        aria-hidden="true"
        className={cn(AXIS_W, "relative shrink-0 text-right text-2xs text-fg-4 tabular-nums")}
        style={{ height: HEIGHT }}
      >
        {axis.map((v) => (
          <span
            key={v}
            className="absolute right-0 translate-y-1/2 leading-none"
            style={{ bottom: `${(v / top) * 100}%` }}
          >
            {mark(measure, v)}
          </span>
        ))}
      </div>
      <div className="min-w-0 flex-1">
        {/* biome-ignore lint/a11y/useSemanticElements: the bars are read with the arrow keys */}
        <div
          ref={box}
          role="group"
          // biome-ignore lint/a11y/noNoninteractiveTabindex: arrow keys move through the bars
          tabIndex={0}
          aria-label={
            hovered
              ? `${dayName(hovered, step, true)}: ${shown(measure, hovered[measure])}`
              : `${NAME[measure]} by ${step > 1 ? "week" : "day"}`
          }
          onKeyDown={(e) => {
            const move = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
            if (!move) return;
            e.preventDefault();
            setAt((i) => Math.max(0, Math.min(days.length - 1, (i ?? days.length) + move)));
          }}
          onBlur={() => setAt(null)}
          onMouseLeave={() => setAt(null)}
          className="relative flex rounded-[5px] outline-offset-4"
          style={{ height: HEIGHT }}
        >
          {axis.map((v) => (
            <span
              key={v}
              className={cn("absolute inset-x-0 h-px", v === 0 ? "bg-line-3" : "bg-line")}
              style={{ bottom: `${(v / top) * 100}%` }}
            />
          ))}
          {days.map((d, i) => (
            <div
              key={d.start}
              onMouseEnter={() => setAt(i)}
              className="relative flex h-full min-w-0 flex-1 items-end justify-center px-px"
            >
              <span
                className={cn(
                  "block w-full max-w-6 rounded-t-[4px] transition-[height,opacity] duration-300 ease-out",
                  at === null || at === i ? "opacity-100" : "opacity-55",
                )}
                style={{
                  height: d[measure] > 0 ? `max(2px, ${(d[measure] / top) * 100}%)` : 0,
                  background: "var(--iris-strong)",
                }}
              />
            </div>
          ))}
          {hovered && at !== null && (
            <Readout day={hovered} step={step} at={(at + 0.5) / days.length} />
          )}
        </div>
        <div aria-hidden="true" className="mt-2 flex text-2xs text-fg-4">
          {days.map((d, i) => (
            <span key={d.start} className="relative h-4 min-w-0 flex-1">
              {(days.length - 1 - i) % every === 0 && (
                <span className="absolute left-1/2 -translate-x-1/2 whitespace-nowrap">
                  {dayName(d, step)}
                </span>
              )}
            </span>
          ))}
        </div>
      </div>
    </div>
  );
}

function Readout({ day, step, at }: { day: DayUse; step: number; at: number }) {
  const lines: [string, string][] = [
    [compactNumber(day.tokens), "tokens"],
    [compactNumber(day.read), "read"],
    [compactNumber(day.written), "written"],
    [compactNumber(day.cached), "from cache"],
  ];
  if (day.replies > 0)
    lines.push([day.replies.toLocaleString(), day.replies === 1 ? "reply" : "replies"]);
  if (day.ms > 0) lines.push([hours(day.ms), "of work"]);
  if (day.cost > 0) lines.push([formatMoney(day.cost), "at API prices"]);
  return (
    <div
      className="glass-strong pointer-events-none absolute top-0 z-10 w-44 rounded-card px-3 py-2.5 text-ui"
      style={at > 0.5 ? { right: `${(1 - at) * 100 + 2}%` } : { left: `${at * 100 + 2}%` }}
    >
      <p className="pb-1.5 text-fg-3">{dayName(day, step, true)}</p>
      {day.tokens + day.cached + day.ms === 0 ? (
        <p className="text-fg-2">Nothing used</p>
      ) : (
        <dl className="grid grid-cols-[auto_1fr] gap-x-2 gap-y-0.5">
          {lines.map(([value, name]) => (
            <div key={name} className="contents">
              <dd className="order-1 text-right font-medium text-fg tabular-nums">{value}</dd>
              <dt className="order-2 text-fg-3">{name}</dt>
            </div>
          ))}
        </dl>
      )}
    </div>
  );
}
