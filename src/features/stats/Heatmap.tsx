import { useLayoutEffect, useMemo, useRef, useState } from "react";
import { dayStart, nextDay } from "@/lib/days";
import { compactNumber, formatMoney } from "@/lib/format";
import type { Habits } from "@/lib/stats";

const WEEKS = 53;
const CELL = 11;
const GAP = 3;
const SHADES = [0, 0.28, 0.5, 0.74, 1];

function levels(values: number[]): (n: number) => number {
  const sorted = values.filter((v) => v > 0).sort((a, b) => a - b);
  const at = (share: number) => sorted[Math.floor((sorted.length - 1) * share)] ?? 0;
  const [low, mid, high] = [at(0.25), at(0.5), at(0.8)];
  return (n) => (n <= 0 ? 0 : n <= low ? 1 : n <= mid ? 2 : n <= high ? 3 : 4);
}

const shade = (level: number) =>
  level === 0
    ? "var(--glass-2)"
    : `color-mix(in oklab, var(--iris-strong) ${SHADES[level] * 100}%, var(--surface-2))`;

export function Heatmap({ habits }: { habits: Habits }) {
  const [at, setAt] = useState<number | null>(null);
  const scroller = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = scroller.current;
    if (el) el.scrollLeft = el.scrollWidth;
  }, []);
  const weeks = useMemo(() => {
    const today = dayStart(Date.now());
    const weekday = (new Date(today).getDay() + 6) % 7;
    const start = nextDay(today, -weekday - (WEEKS - 1) * 7);
    return Array.from({ length: WEEKS }, (_, w) =>
      Array.from({ length: 7 }, (_, d) => nextDay(start, w * 7 + d)).filter((x) => x <= today),
    );
  }, []);
  const level = useMemo(
    () => levels([...habits.days.values()].map((d) => d.tokens)),
    [habits.days],
  );
  const shown = at === null ? undefined : habits.days.get(at);
  const month = (t: number) => new Date(t).toLocaleDateString([], { month: "short" });
  return (
    <div>
      <div ref={scroller} className="overflow-x-auto pb-1">
        <svg
          role="img"
          aria-label={`Used on ${habits.days.size} days`}
          width={WEEKS * (CELL + GAP)}
          height={7 * (CELL + GAP) + 16}
          onMouseLeave={() => setAt(null)}
          className="block"
        >
          {weeks.map((days, w) => (
            <g key={days[0]} transform={`translate(${w * (CELL + GAP)} 0)`}>
              {new Date(days[0]).getDate() <= 7 && w < WEEKS - 2 && (
                <text y={10} className="fill-fg-4 text-[10.5px]">
                  {month(days[0])}
                </text>
              )}
              {days.map((day, d) => (
                <rect
                  key={day}
                  y={16 + d * (CELL + GAP)}
                  width={CELL}
                  height={CELL}
                  rx={2.5}
                  fill={shade(level(habits.days.get(day)?.tokens ?? 0))}
                  stroke={at === day ? "var(--fg)" : "none"}
                  onMouseEnter={() => setAt(day)}
                />
              ))}
            </g>
          ))}
        </svg>
      </div>
      <div className="mt-1.5 flex h-5 items-center text-2xs text-fg-4">
        {at !== null ? (
          <span className="text-fg-2 tabular-nums">
            {new Date(at).toLocaleDateString([], {
              weekday: "long",
              day: "numeric",
              month: "long",
              year: "numeric",
            })}
            {": "}
            {shown
              ? `${compactNumber(shown.tokens)} tokens, ${formatMoney(shown.cost)} at API prices`
              : "nothing used"}
          </span>
        ) : (
          <span className="ml-auto flex items-center gap-1">
            Less
            {SHADES.map((s, i) => (
              <span
                key={s}
                className="size-[11px] rounded-[2.5px]"
                style={{ background: shade(i) }}
              />
            ))}
            More
          </span>
        )}
      </div>
    </div>
  );
}
