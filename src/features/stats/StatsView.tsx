import { useEffect, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Segmented } from "@/components/ui/segmented";
import { ProviderMark } from "@/features/composer/ProviderMark";
import { cn } from "@/lib/cn";
import { compactNumber, formatMoney } from "@/lib/format";
import { errorMessage, ipc } from "@/lib/ipc";
import { plainName } from "@/lib/models";
import { inTauri } from "@/lib/platform";
import { type ModelUse, rangeStart, type Stats, type StatsRange, summarize } from "@/lib/stats";
import type { UsageSlot } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { DayChart, dayName, type Measure } from "./DayChart";

const RANGES: { value: StatsRange; label: string }[] = [
  { value: "7", label: "7 days" },
  { value: "30", label: "30 days" },
  { value: "90", label: "90 days" },
  { value: "all", label: "All" },
];

export function StatsView() {
  const [range, setRange] = useState<StatsRange>("30");
  const [data, setData] = useState<{ range: StatsRange; slots: UsageSlot[] } | null>(null);
  const [measure, setMeasure] = useState<Measure>("tokens");
  const [table, setTable] = useState(false);
  const models = useChats((s) => s.models);

  useEffect(() => {
    if (!inTauri) return setData({ range, slots: [] });
    let gone = false;
    ipc
      .usageSlots(rangeStart(range))
      .then((slots) => !gone && setData({ range, slots }))
      .catch((e) => toast.error(errorMessage(e)));
    return () => {
      gone = true;
    };
  }, [range]);

  const stats = data && summarize(data.slots, models, data.range);
  const paid = !!stats && stats.total.cost > 0;
  const by = paid ? measure : "tokens";
  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto w-full max-w-[880px] px-8 pt-9 pb-20">
        <h1 className="text-[26px] leading-8 font-semibold tracking-[-0.015em] text-ink">Usage</h1>
        <p className="mt-1 max-w-[62ch] text-ui text-fg-3">
          What the chats in this app used. Deleted chats, and what you use outside ZOwnCode, are not
          part of it.
        </p>
        <Segmented className="mt-6" value={range} onChange={setRange} options={RANGES} />
        {stats && stats.total.tokens === 0 && (
          <p className="mt-10 text-ui text-fg-3">
            {range === "all" ? "Nothing used yet." : "Nothing used in this time."}
          </p>
        )}
        {stats && stats.total.tokens > 0 && (
          <div className={cn("transition-opacity", data.range !== range && "opacity-50")}>
            <Figures stats={stats} />
            <div className="mt-10 mb-5 flex items-center gap-2">
              <h2 className="mr-auto text-[15px] font-semibold text-fg">
                {table ? "By" : by === "cost" ? "Cost by" : "Tokens by"}{" "}
                {stats.step > 1 ? "week" : "day"}
              </h2>
              {paid && !table && (
                <Segmented<Measure>
                  value={measure}
                  onChange={setMeasure}
                  options={[
                    { value: "tokens", label: "Tokens" },
                    { value: "cost", label: "Cost" },
                  ]}
                />
              )}
              <Button size="sm" onClick={() => setTable((t) => !t)}>
                {table ? "Show chart" : "Show table"}
              </Button>
            </div>
            {table ? (
              <DayTable stats={stats} paid={paid} />
            ) : (
              <DayChart days={stats.days} step={stats.step} measure={by} />
            )}
            <h2 className="mt-11 mb-2 text-[15px] font-semibold text-fg">By model</h2>
            <ul>
              {stats.models.map((m) => (
                <ModelRow
                  key={`${m.providerId} ${m.modelId}`}
                  use={m}
                  most={stats.models[0].tokens}
                />
              ))}
            </ul>
          </div>
        )}
      </div>
    </div>
  );
}

function Figures({ stats }: { stats: Stats }) {
  const { total, activeDays } = stats;
  const span = stats.days.length * stats.step;
  const list: { value: string; name: string; note?: string }[] = [
    {
      value: compactNumber(total.tokens),
      name: "Tokens",
      note: total.cached > 0 ? `and ${compactNumber(total.cached)} from cache` : undefined,
    },
    {
      value: total.cost > 0 ? formatMoney(total.cost) : "$0",
      name: "Cost with API keys",
      note: total.cost > 0 ? "at list prices" : "plans and local models cost nothing extra",
    },
    { value: total.replies.toLocaleString(), name: total.replies === 1 ? "Reply" : "Replies" },
    { value: String(activeDays), name: "Days used", note: `of ${span}` },
  ];
  return (
    <dl className="mt-8 grid grid-cols-[repeat(auto-fit,minmax(150px,1fr))] gap-x-6 gap-y-6">
      {list.map((f) => (
        <div key={f.name} className="flex flex-col">
          <dt className="text-ui text-fg-3">{f.name}</dt>
          <dd className="mt-0.5 text-[24px] leading-8 font-semibold tracking-[-0.01em] text-ink">
            {f.value}
          </dd>
          {f.note && <dd className="text-2xs text-fg-4">{f.note}</dd>}
        </div>
      ))}
    </dl>
  );
}

function ModelRow({ use, most }: { use: ModelUse; most: number }) {
  const label = useChats(
    (s) =>
      (
        s.models.find((m) => m.providerId === use.providerId && m.modelId === use.modelId) ??
        s.models.find((m) => m.modelId === use.modelId)
      )?.label,
  );
  const provider = useChats((s) => s.providers.find((p) => p.id === use.providerId));
  const plan = provider?.kind === "claude_code" || provider?.kind === "codex";
  return (
    <li
      className="grid grid-cols-[minmax(0,1fr)_minmax(80px,220px)_64px_84px] items-center gap-4 border-b border-line py-2.5 text-ui last:border-0"
      title={`${use.read.toLocaleString()} read, ${use.written.toLocaleString()} written, ${use.cached.toLocaleString()} from cache`}
    >
      <span className="flex min-w-0 items-center gap-2.5">
        <ProviderMark
          kind={provider?.kind ?? "openai_compat"}
          providerId={use.providerId}
          modelId={use.modelId}
          className="size-4 shrink-0"
        />
        <span className="truncate text-fg">{label ?? (plainName(use.modelId) || "Unknown")}</span>
        <span className="truncate text-2xs text-fg-4">{provider?.name ?? "Removed account"}</span>
      </span>
      <span className="h-2">
        <span
          className="block h-full min-w-0.5 rounded-r-[4px]"
          style={{ width: `${(use.tokens / most) * 100}%`, background: "var(--iris-strong)" }}
        />
      </span>
      <span className="text-right text-fg tabular-nums">{compactNumber(use.tokens)}</span>
      <span className="text-right text-fg-3 tabular-nums">
        {use.priced ? formatMoney(use.cost) : plan ? "In the plan" : ""}
      </span>
    </li>
  );
}

function DayTable({ stats, paid }: { stats: Stats; paid: boolean }) {
  const days = stats.days.filter((d) => d.tokens > 0 || d.replies > 0).reverse();
  const cell = "py-1.5 pl-4 text-right tabular-nums";
  return (
    <table className="w-full text-ui">
      <thead className="text-2xs text-fg-4">
        <tr className="border-b border-line">
          <th className="py-1.5 text-left font-normal">{stats.step > 1 ? "Week from" : "Day"}</th>
          <th className={cn(cell, "font-normal")}>Read</th>
          <th className={cn(cell, "font-normal")}>Written</th>
          <th className={cn(cell, "font-normal")}>From cache</th>
          <th className={cn(cell, "font-normal")}>Replies</th>
          {paid && <th className={cn(cell, "font-normal")}>Cost</th>}
        </tr>
      </thead>
      <tbody>
        {days.map((d) => (
          <tr key={d.start} className="border-b border-line text-fg-2 last:border-0">
            <td className="py-1.5">{dayName(d, stats.step, stats.step === 1)}</td>
            <td className={cell}>{d.read.toLocaleString()}</td>
            <td className={cell}>{d.written.toLocaleString()}</td>
            <td className={cell}>{d.cached.toLocaleString()}</td>
            <td className={cell}>{d.replies}</td>
            {paid && <td className={cell}>{d.cost > 0 ? formatMoney(d.cost) : ""}</td>}
          </tr>
        ))}
      </tbody>
    </table>
  );
}
