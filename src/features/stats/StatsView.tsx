import { useMemo, useState } from "react";
import { Button } from "@/components/ui/button";
import { Segmented } from "@/components/ui/segmented";
import { ProviderMark } from "@/features/composer/ProviderMark";
import { cn } from "@/lib/cn";
import type { StatsRange } from "@/lib/days";
import { compactNumber, formatMoney } from "@/lib/format";
import {
  type Habits,
  habitsOf,
  type ModelUse,
  type SourceUse,
  type Stats,
  type Sum,
  summarize,
} from "@/lib/stats";
import type { ProviderKind, UsageReport, UsageSource } from "@/lib/types";
import { hours, type WorkTime, workTime } from "@/lib/worktime";
import { useChats } from "@/stores/chats";
import { useUsage, useUsageReport } from "@/stores/usage";
import { DayChart, dayName, type Measure } from "./DayChart";
import { Heatmap } from "./Heatmap";

const RANGES: { value: StatsRange; label: string }[] = [
  { value: "1", label: "Today" },
  { value: "7", label: "7 days" },
  { value: "30", label: "30 days" },
  { value: "90", label: "90 days" },
  { value: "all", label: "All" },
];

const EVERYTHING = "";

const MEASURES: { value: Measure; label: string; title: string }[] = [
  { value: "cost", label: "Cost", title: "API cost by" },
  { value: "tokens", label: "Tokens", title: "Tokens by" },
  { value: "ms", label: "Time", title: "Work time by" },
];

const TOOL: Record<UsageSource["tool"], { name: string; kind: ProviderKind }> = {
  claude: { name: "Claude Code", kind: "claude_code" },
  codex: { name: "Codex", kind: "codex" },
  gemini: { name: "Gemini CLI", kind: "gemini" },
  app: { name: "ZOwnCode", kind: "openai_compat" },
};

const MARK: [RegExp, ProviderKind][] = [
  [/^claude/, "claude_code"],
  [/^(gpt|o\d|codex)/, "codex"],
  [/^gemini/, "gemini"],
];

export function StatsView() {
  const [range, setRange] = useState<StatsRange>("30");
  const [picked, setPicked] = useState(EVERYTHING);
  const [measure, setMeasure] = useState<Measure>("cost");
  const [table, setTable] = useState(false);
  const report = useUsageReport();
  const failed = useUsage((s) => s.failed);
  const only = report?.sources.some((s) => s.id === picked) ? picked : EVERYTHING;

  const slots = useMemo(
    () => (report?.slots ?? []).filter((s) => !only || s.source === only),
    [report, only],
  );
  const work = useMemo(
    () => (report?.work ?? []).filter((w) => !only || w.source === only),
    [report, only],
  );
  const stats = useMemo(
    () => report && summarize(slots, report.sources, range, undefined, work),
    [report, slots, range, work],
  );
  const time = useMemo(() => workTime(work, range), [work, range]);
  const habits = useMemo(() => habitsOf(slots), [slots]);
  const has: Record<Measure, boolean> = {
    cost: !!stats && stats.total.cost > 0,
    tokens: true,
    ms: !!stats && stats.total.ms > 0,
  };
  const by = has[measure] ? measure : "tokens";
  const measures = MEASURES.filter((m) => has[m.value]);

  return (
    <div className="h-full overflow-y-auto">
      <div className="@container mx-auto w-full max-w-[880px] px-8 pt-9 pb-20">
        <h1 className="text-[26px] leading-8 font-semibold tracking-[-0.015em] text-ink">Usage</h1>
        <p className="mt-1 max-w-[68ch] text-ui leading-relaxed text-fg-3">
          Read from the logs that Claude Code, Codex and Gemini CLI keep on this computer, so it
          also counts what you do in the terminal. Other models are counted by ZOwnCode itself.
        </p>
        {!report && (
          <p role="status" className="mt-10 text-ui text-fg-3">
            {failed ? "The logs couldn't be read." : "Reading the logs"}
          </p>
        )}
        {report && stats && (
          <>
            <div className="mt-6 flex flex-wrap items-center gap-x-4 gap-y-3">
              <Segmented value={range} onChange={setRange} options={RANGES} />
              {report.sources.length > 1 && (
                <Sources report={report} picked={only} onPick={setPicked} />
              )}
            </div>
            {stats.total.tokens + stats.total.cached === 0 ? (
              <p className="mt-10 text-ui text-fg-3">
                {range === "all" ? "Nothing used yet." : "Nothing used in this time."}
              </p>
            ) : (
              <>
                <Figures stats={stats} habits={habits} time={time} />
                <Title>Activity</Title>
                <Heatmap habits={habits} />
                <div className="mt-10 mb-5 flex items-center gap-2">
                  <h2 className="mr-auto text-[15px] font-semibold text-fg">
                    {table ? "By" : MEASURES.find((m) => m.value === by)?.title}{" "}
                    {stats.step > 1 ? "week" : "day"}
                  </h2>
                  {measures.length > 1 && !table && (
                    <Segmented<Measure> value={by} onChange={setMeasure} options={measures} />
                  )}
                  <Button size="sm" onClick={() => setTable((t) => !t)}>
                    {table ? "Show chart" : "Show table"}
                  </Button>
                </div>
                {table ? (
                  <DayTable stats={stats} />
                ) : (
                  <DayChart days={stats.days} step={stats.step} measure={by} />
                )}
                {stats.total.cost > 0 && <Parts stats={stats} />}
                <Title>By model</Title>
                <ul>
                  {stats.models.map((m) => (
                    <ModelRow key={m.model} use={m} most={stats.models[0]} />
                  ))}
                </ul>
                {!only && stats.sources.length > 1 && (
                  <>
                    <Title>By account</Title>
                    <ul>
                      {stats.sources.map((s) => (
                        <SourceRow
                          key={s.source.id}
                          use={s}
                          most={stats.sources[0]}
                          onPick={() => setPicked(s.source.id)}
                        />
                      ))}
                    </ul>
                  </>
                )}
                <Small stats={stats} />
              </>
            )}
          </>
        )}
      </div>
    </div>
  );
}

function Title({ children }: { children: React.ReactNode }) {
  return <h2 className="mt-10 mb-3 text-[15px] font-semibold text-fg">{children}</h2>;
}

function nameIn(sources: UsageSource[], s: UsageSource): string {
  const twin = sources.some((x) => x !== s && x.name === s.name);
  return twin && s.place ? `${s.name}, ${s.place}` : s.name;
}

function Sources({
  report,
  picked,
  onPick,
}: {
  report: UsageReport;
  picked: string;
  onPick: (id: string) => void;
}) {
  const chip = (on: boolean) =>
    cn(
      "flex h-7 items-center gap-1.5 rounded-ctl px-2.5 text-ui transition-colors",
      on ? "bg-glass-2 text-fg" : "text-fg-3 hover:bg-glass hover:text-fg",
    );
  return (
    <div className="flex flex-wrap items-center gap-0.5">
      <button
        type="button"
        aria-pressed={!picked}
        onClick={() => onPick(EVERYTHING)}
        className={chip(!picked)}
      >
        Everything
      </button>
      {report.sources.map((s) => (
        <button
          key={s.id}
          type="button"
          aria-pressed={picked === s.id}
          title={s.place ? `${TOOL[s.tool].name}, ${s.place}` : TOOL[s.tool].name}
          onClick={() => onPick(s.id)}
          className={chip(picked === s.id)}
        >
          <SourceMark source={s} />
          <span className="max-w-[240px] truncate">{nameIn(report.sources, s)}</span>
        </button>
      ))}
    </div>
  );
}

function SourceMark({ source }: { source: UsageSource }) {
  const provider = useChats((s) => s.providers.find((p) => p.id === source.providerId));
  return (
    <ProviderMark
      kind={provider?.kind ?? TOOL[source.tool].kind}
      providerId={source.providerId ?? source.id}
      className="size-3.5 shrink-0"
    />
  );
}

const times = (n: number, one: string, many: string) => (n === 1 ? one : many);

function Figures({ stats, habits, time }: { stats: Stats; habits: Habits; time: WorkTime }) {
  const { total, activeDays } = stats;
  const sessions = stats.sources.reduce((n, s) => n + s.source.sessions, 0);
  const span = stats.days.length * stats.step;
  const list: { value: string; name: string; note?: string }[] = [
    {
      value: formatMoney(total.cost),
      name: "At API prices",
      note:
        total.paid > 0
          ? `${formatMoney(total.paid)} of it paid with API keys`
          : "what an API key would have cost",
    },
    {
      value: compactNumber(total.tokens),
      name: "Tokens",
      note: total.cached > 0 ? `and ${compactNumber(total.cached)} from cache` : undefined,
    },
    {
      value: total.replies.toLocaleString(),
      name: times(total.replies, "Reply", "Replies"),
      note:
        sessions > 0 && stats.days.length > 90
          ? `in ${sessions.toLocaleString()} ${times(sessions, "session", "sessions")}`
          : undefined,
    },
    {
      value: hours(time.ms),
      name: "Work time",
      note:
        time.ms - time.onClock > 60_000
          ? `side by side, so ${hours(time.onClock)} on the clock`
          : "how long the agents worked",
    },
    { value: String(activeDays), name: "Days used", note: `of ${span}` },
    {
      value: `${habits.streak}`,
      name: "Days in a row",
      note: `${habits.longest} at most${
        habits.hour === undefined ? "" : `, busiest at ${habits.hour}:00`
      }`,
    },
  ];
  return (
    <dl className="mt-8 grid grid-cols-2 gap-x-5 gap-y-6 @[480px]:grid-cols-3">
      {list.map((f) => (
        <div key={f.name} className="flex flex-col">
          <dt className="text-ui text-fg-3">{f.name}</dt>
          <dd className="mt-0.5 text-[24px] leading-8 font-semibold tracking-[-0.01em] text-ink tabular-nums">
            {f.value}
          </dd>
          {f.note && <dd className="text-2xs text-fg-4">{f.note}</dd>}
        </div>
      ))}
    </dl>
  );
}

function Parts({ stats }: { stats: Stats }) {
  const { parts, total } = stats;
  const list = [
    { name: "Reading the cache", hint: "The chat so far, sent along again", cost: parts.cacheRead },
    { name: "Writing the cache", hint: "New text, kept for the next step", cost: parts.cacheWrite },
    { name: "Answers", hint: "Text, code and thinking", cost: parts.output },
    { name: "New input", hint: "Read without the cache", cost: parts.input },
    { name: "Web searches", hint: "", cost: parts.search },
  ]
    .filter((p) => p.cost >= 0.005)
    .sort((a, b) => b.cost - a.cost);
  if (list.length < 2) return null;
  return (
    <>
      <Title>Where the cost comes from</Title>
      <ul>
        {list.map((p) => (
          <Bar key={p.name} share={p.cost / list[0].cost} right={formatMoney(p.cost)}>
            <span className="truncate text-fg">{p.name}</span>
            <span className="truncate text-2xs text-fg-4">{p.hint}</span>
            <span className="ml-auto pr-1 text-2xs text-fg-4 tabular-nums">
              {Math.round((p.cost / total.cost) * 100)}%
            </span>
          </Bar>
        ))}
      </ul>
    </>
  );
}

function Bar({
  share,
  middle,
  right,
  title,
  children,
}: {
  share: number;
  middle?: string;
  right: string;
  title?: string;
  children: React.ReactNode;
}) {
  return (
    <li
      title={title}
      className={cn(
        "grid items-center gap-4 border-b border-line py-2.5 text-ui last:border-0",
        middle === undefined
          ? "grid-cols-[minmax(0,1fr)_minmax(80px,220px)_84px]"
          : "grid-cols-[minmax(0,1fr)_minmax(80px,220px)_64px_84px]",
      )}
    >
      <span className="flex min-w-0 items-center gap-2.5">{children}</span>
      <span className="h-2">
        <span
          className="block h-full min-w-0.5 rounded-r-[4px]"
          style={{ width: `${share * 100}%`, background: "var(--iris-strong)" }}
        />
      </span>
      {middle !== undefined && <span className="text-right text-fg-3 tabular-nums">{middle}</span>}
      <span className="text-right text-fg tabular-nums">{right}</span>
    </li>
  );
}

const shareOf = (a: Sum, most: Sum) =>
  most.cost > 0 ? a.cost / most.cost : a.tokens / Math.max(1, most.tokens);

const detail = (u: Sum) =>
  `${u.read.toLocaleString()} read, ${u.written.toLocaleString()} written, ${u.cached.toLocaleString()} from cache`;

function ModelRow({ use, most }: { use: ModelUse; most: ModelUse }) {
  return (
    <Bar
      share={shareOf(use, most)}
      middle={compactNumber(use.tokens)}
      right={use.priced ? formatMoney(use.cost) : "No price"}
      title={detail(use)}
    >
      <ProviderMark
        kind={MARK.find(([test]) => test.test(use.model))?.[1] ?? "openai_compat"}
        providerId={use.model}
        modelId={use.model}
        className="size-4 shrink-0"
      />
      <span className="truncate text-fg">{use.label}</span>
      <span className="truncate text-2xs text-fg-4 tabular-nums">
        {use.replies > 0 &&
          `${use.replies.toLocaleString()} ${times(use.replies, "reply", "replies")}`}
      </span>
    </Bar>
  );
}

function SourceRow({ use, most, onPick }: { use: SourceUse; most: SourceUse; onPick: () => void }) {
  const { source } = use;
  return (
    <Bar
      share={shareOf(use, most)}
      middle={compactNumber(use.tokens)}
      right={use.cost > 0 ? formatMoney(use.cost) : ""}
      title={detail(use)}
    >
      <SourceMark source={source} />
      <button type="button" onClick={onPick} className="truncate text-fg hover:underline">
        {source.name}
      </button>
      <span className="truncate text-2xs text-fg-4">
        {source.place ? `${TOOL[source.tool].name}, ${source.place}` : TOOL[source.tool].name}
      </span>
    </Bar>
  );
}

function Small({ stats }: { stats: Stats }) {
  const share = stats.total.unpriced / Math.max(1, stats.total.tokens);
  return (
    <p className="mt-8 max-w-[72ch] text-2xs leading-relaxed text-fg-4">
      Costs use today's list prices of Anthropic, OpenAI and Google, with their cache, long prompt
      and web search prices. Your plans already cover this work, so it isn't a bill. Claude deletes
      old logs; those days are filled up from its own totals.
      {share > 0.005 && ` ${Math.round(share * 100)}% of the tokens have no known price.`}
    </p>
  );
}

function DayTable({ stats }: { stats: Stats }) {
  const days = stats.days.filter((d) => d.tokens + d.cached + d.ms > 0).reverse();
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
          <th className={cn(cell, "font-normal")}>Work time</th>
          <th className={cn(cell, "font-normal")}>At API prices</th>
        </tr>
      </thead>
      <tbody>
        {days.map((d) => (
          <tr key={d.start} className="border-b border-line text-fg-2 last:border-0">
            <td className="py-1.5">{dayName(d, stats.step, stats.step === 1)}</td>
            <td className={cell}>{d.read.toLocaleString()}</td>
            <td className={cell}>{d.written.toLocaleString()}</td>
            <td className={cell}>{d.cached.toLocaleString()}</td>
            <td className={cell}>{d.replies > 0 ? d.replies.toLocaleString() : ""}</td>
            <td className={cell}>{d.ms > 0 ? hours(d.ms) : ""}</td>
            <td className={cell}>{d.cost > 0 ? formatMoney(d.cost) : ""}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
