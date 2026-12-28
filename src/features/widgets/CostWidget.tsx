import { useMemo, useState } from "react";
import { ProviderMark } from "@/features/composer/ProviderMark";
import type { StatsRange } from "@/lib/days";
import { compactNumber, formatMoney } from "@/lib/format";
import { summarize } from "@/lib/stats";
import { useUi } from "@/stores/ui";
import { useUsage, useUsageReport } from "@/stores/usage";
import { Bars, Choice, Frame, Headline, Quiet, RANGES } from "./bits";

const BARS = 21;

export function CostWidget() {
  const report = useUsageReport();
  const failed = useUsage((s) => s.failed);
  const [range, setRange] = useState<StatsRange>("1");
  const stats = useMemo(
    () => report && summarize(report.slots, report.sources, range),
    [report, range],
  );
  const days = useMemo(
    () => (report ? summarize(report.slots, report.sources, "30").days.slice(-BARS) : []),
    [report],
  );
  if (!stats)
    return (
      <Frame>
        <Quiet>{failed ? "The logs couldn't be read." : "Reading the logs"}</Quiet>
      </Frame>
    );
  const { total } = stats;
  return (
    <Frame>
      <Choice value={range} options={RANGES} onChange={setRange} />
      <button
        type="button"
        title="Open Usage"
        onClick={() => useUi.getState().setView("stats")}
        className="mt-1.5 block text-left"
      >
        <Headline note={`at API prices, ${compactNumber(total.tokens)} tokens`}>
          {formatMoney(total.cost)}
        </Headline>
      </button>
      <div className="mt-3">
        <Bars
          label={`Usage of the last ${BARS} days`}
          bars={days.map((d) => ({
            key: d.start,
            value: d.cost || d.tokens,
            title: `${new Date(d.start).toLocaleDateString([], { day: "numeric", month: "short" })}: ${formatMoney(d.cost)}`,
          }))}
        />
      </div>
      {total.tokens + total.cached === 0 ? (
        <Quiet>Nothing used yet.</Quiet>
      ) : (
        <ul className="mt-3 flex flex-col gap-1">
          {stats.sources.slice(0, 5).map(({ source, cost, tokens }) => (
            <li key={source.id} className="flex items-center gap-2 text-ui">
              <ProviderMark
                kind={
                  { claude: "claude_code", codex: "codex", gemini: "gemini", app: "openai_compat" }[
                    source.tool
                  ] as "codex"
                }
                providerId={source.providerId ?? source.id}
                className="size-3.5 shrink-0"
              />
              <span className="min-w-0 truncate text-fg-2" title={source.place}>
                {source.name}
              </span>
              <span className="ml-auto shrink-0 text-fg tabular-nums">
                {cost > 0 ? formatMoney(cost) : compactNumber(tokens)}
              </span>
            </li>
          ))}
        </ul>
      )}
    </Frame>
  );
}
