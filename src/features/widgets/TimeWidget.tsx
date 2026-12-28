import { useMemo, useState } from "react";
import type { StatsRange } from "@/lib/days";
import { byDay, hours, lastDays, workTime } from "@/lib/worktime";
import { useChats } from "@/stores/chats";
import { useUi } from "@/stores/ui";
import { useUsage, useUsageReport } from "@/stores/usage";
import { Bars, Choice, Frame, Headline, Quiet, RANGES } from "./bits";

const BARS = 21;
const MOST = 6;

export function TimeWidget() {
  const report = useUsageReport();
  const failed = useUsage((s) => s.failed);
  const busy = useChats((s) => s.chats.filter((c) => c.status === "running").length);
  const [range, setRange] = useState<StatsRange>("1");
  const time = useMemo(() => report && workTime(report.work, range), [report, range]);
  const days = useMemo(() => (report ? lastDays(byDay(report.work), BARS) : []), [report]);
  if (!time)
    return (
      <Frame>
        <Quiet>{failed ? "The logs couldn't be read." : "Reading the logs"}</Quiet>
      </Frame>
    );
  const sideBySide = time.ms - time.onClock > 60_000;
  const most = time.projects[0]?.ms ?? 1;
  return (
    <Frame>
      <Choice value={range} options={RANGES} onChange={setRange} />
      <button
        type="button"
        title="Open Usage"
        onClick={() => useUi.getState().setView("stats")}
        className="mt-1.5 block text-left"
      >
        <Headline
          note={
            time.runs === 0
              ? "Nothing finished yet"
              : `${time.runs.toLocaleString("en-US")} ${time.runs === 1 ? "run" : "runs"}, the longest ${hours(time.longest)}`
          }
        >
          {hours(time.ms)}
        </Headline>
        {sideBySide && (
          <span className="block text-2xs text-fg-3 tabular-nums">
            {hours(time.onClock)} on the clock, because chats ran side by side
          </span>
        )}
      </button>
      {busy > 0 && (
        <p className="mt-1 flex items-center gap-2 text-2xs text-fg-2">
          <span className="size-2 animate-breathe rounded-[2px] bg-iris" />
          {busy} working now, counted when {busy === 1 ? "it's" : "they're"} done
        </p>
      )}
      <div className="mt-3">
        <Bars
          label={`Work time of the last ${BARS} days`}
          bars={days.map((d) => ({
            key: d.start,
            value: d.ms,
            title: `${new Date(d.start).toLocaleDateString([], { weekday: "short", day: "numeric", month: "short" })}: ${hours(d.ms)}`,
          }))}
        />
      </div>
      {time.projects.length > 0 && (
        <ul className="mt-3 flex flex-col gap-1.5">
          {time.projects.slice(0, MOST).map((p) => (
            <li key={p.name}>
              <span className="flex items-baseline gap-2 text-ui">
                <span className="min-w-0 truncate text-fg-2">{p.name || "No project"}</span>
                <span className="ml-auto shrink-0 text-fg tabular-nums">{hours(p.ms)}</span>
              </span>
              <span className="mt-1 block h-1 rounded-full bg-glass-2">
                <span
                  className="block h-full min-w-0.5 rounded-full"
                  style={{ width: `${(p.ms / most) * 100}%`, background: "var(--iris-strong)" }}
                />
              </span>
            </li>
          ))}
        </ul>
      )}
    </Frame>
  );
}
