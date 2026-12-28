import { useMemo } from "react";
import { meterTone } from "@/components/ui/meter";
import { TodoList } from "@/features/chat/parts/TodoCard";
import { Delta, describeCall } from "@/features/chat/parts/ToolCalls";
import { RunClock, useRunning } from "@/features/chat/RunClock";
import { useSeconds } from "@/hooks/useSeconds";
import { clock } from "@/lib/clock";
import { compactNumber, formatContext, formatMoney, usageCost } from "@/lib/format";
import { summarize } from "@/lib/stats";
import { lastTodos } from "@/lib/todos";
import type { Chat, Message, ModelInfo, TodoItem } from "@/lib/types";
import { type Doing, workOf } from "@/lib/work";
import { useChats } from "@/stores/chats";
import { useUi } from "@/stores/ui";
import { pricedBy, useUsage, useUsageReport } from "@/stores/usage";
import { Dial, Key, Shelf } from "./Dial";
import { Big, Under } from "./Limits";

const MOST_STEPS = 7;

export function Run({ chat, model }: { chat: Chat; model?: ModelInfo }) {
  const { live, waiting, seconds } = useRunning(chat.id);
  const messages = useChats((s) => s.messages[chat.id]);
  const context = useChats(
    (s) =>
      s.context[chat.id] ??
      s.messages[chat.id]?.findLast((m) => m.usage?.contextTokens)?.usage?.contextTokens ??
      0,
  );
  const work = useMemo(() => workOf(messages, live), [messages, live]);
  const todos = useMemo(() => lastTodos(messages), [messages]);
  const total = model?.contextWindow ?? 0;
  const share = total > 0 ? Math.min(1, context / total) : 0;
  const status = waiting
    ? "Waiting for you"
    : live
      ? "Working"
      : seconds > 0
        ? "Last run"
        : "Ready";
  return (
    <>
      <Dial
        ticks={60}
        lit={live ? (seconds % 60) + 1 : 0}
        tone={waiting ? "warn" : "accent"}
        arc={chat.media ? undefined : share}
        arcTone={share > 0.8 ? meterTone(share) : "accent"}
        live={live && !waiting}
        label={`${status}, ${clock(seconds)}`}
      >
        <Big small={seconds >= 3600} tone={waiting ? "warn" : "accent"}>
          {clock(seconds)}
        </Big>
        <Under className={waiting ? "text-amber" : undefined}>{status}</Under>
      </Dial>
      <Shelf />
      <Now doing={work.doing} live={live} />
      <dl className="mt-1 flex flex-col gap-1.5 text-ui">
        {total > 0 && !chat.media && (
          <Fact name="Context" mark={<Key kind="arc" />}>
            {compactNumber(context)} of {formatContext(total)}
          </Fact>
        )}
        {work.steps > 0 && <Fact name="Steps">{work.steps}</Fact>}
        {work.changed.files > 0 && (
          <Fact name="Changed">
            <button
              type="button"
              onClick={() => useUi.getState().showPanel("changes")}
              className="pointer-events-auto -my-0.5 -mr-1.5 flex items-center gap-2 rounded-[5px] px-1.5 py-0.5 transition-colors hover:bg-glass-2"
            >
              {work.changed.files} {work.changed.files === 1 ? "file" : "files"}
              <Delta added={work.changed.added} removed={work.changed.removed} />
            </button>
          </Fact>
        )}
        {work.written > 0 && <Fact name="Written">{compactNumber(work.written)} tokens</Fact>}
        <ChatCost messages={messages} />
      </dl>
      <Today />
      <Elsewhere chatId={chat.id} />
      {todos && todos.length > 0 && <Plan items={todos} live={live} />}
    </>
  );
}

function Fact({
  name,
  mark,
  children,
}: {
  name: string;
  mark?: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <div className="flex items-center gap-2">
      <dt className="flex items-center gap-2 text-fg-3">
        {mark}
        {name}
      </dt>
      <dd className="ml-auto text-fg tabular-nums">{children}</dd>
    </div>
  );
}

function ChatCost({ messages }: { messages?: Message[] }) {
  const models = useChats((s) => s.models);
  const prices = useUsage((s) => s.prices);
  const cost = useMemo(
    () =>
      (messages ?? []).reduce((sum, m) => {
        if (!m.usage || !m.providerId || !m.model) return sum;
        const p = pricedBy(prices, models, { providerId: m.providerId, modelId: m.model });
        return sum + (p ? usageCost(m.usage, p.price) : 0);
      }, 0),
    [messages, models, prices],
  );
  if (cost < 0.005) return null;
  return <Fact name="This chat at API prices">{formatMoney(cost)}</Fact>;
}

function Now({ doing, live }: { doing?: Doing; live: boolean }) {
  if (!live) return <div className="h-2" />;
  const { verb, on } =
    doing?.kind === "tool"
      ? describeCall(doing.call)
      : { verb: doing?.kind === "writing" ? "Writing the answer" : "Thinking", on: "" };
  return (
    <p className="mt-2.5 flex h-6 items-baseline gap-2 text-ui text-fg" title={on || undefined}>
      <span className="shrink-0 font-medium">{verb}</span>
      {on && <span className="min-w-0 truncate font-mono text-[12px] text-fg-3">{on}</span>}
    </p>
  );
}

function Plan({ items, live }: { items: TodoItem[]; live: boolean }) {
  const done = items.filter((i) => i.status === "done").length;
  if (done === items.length && !live) return null;
  const now = Math.max(
    0,
    items.findIndex((i) => i.status !== "done"),
  );
  const from = Math.max(0, Math.min(now - 1, items.length - MOST_STEPS));
  const rest = items.length - from - MOST_STEPS;
  return (
    <section className="cockpit-extra mt-5">
      <h2 className="mb-2 flex justify-between text-ui font-medium text-fg-2">
        Plan
        <span className="font-normal text-fg-3 tabular-nums">
          {done} of {items.length} done
        </span>
      </h2>
      <TodoList items={items.slice(from, from + MOST_STEPS)} working={live} />
      {rest > 0 && <p className="mt-1.5 pl-[26px] text-2xs text-fg-4">{rest} more</p>}
    </section>
  );
}

function Elsewhere({ chatId }: { chatId?: string }) {
  const chats = useChats((s) => s.chats);
  const busy = chats.filter(
    (c) => c.id !== chatId && (c.status === "running" || c.status === "waiting"),
  );
  if (busy.length === 0) return null;
  return (
    <section className="cockpit-extra mt-5">
      <h2 className="mb-1 text-ui font-medium text-fg-2">Other chats at work</h2>
      <ul>
        {busy.slice(0, 4).map((c) => (
          <li key={c.id}>
            <button
              type="button"
              onClick={() => useChats.getState().selectChat(c.id)}
              className="pointer-events-auto -mx-1.5 flex w-[calc(100%+12px)] items-center gap-2 rounded-[5px] px-1.5 py-1 text-left text-ui text-fg-3 transition-colors hover:bg-glass-2 hover:text-fg"
            >
              <span className="min-w-0 truncate">{c.title}</span>
              {c.status === "waiting" ? (
                <span className="ml-auto shrink-0 text-2xs text-amber">Needs you</span>
              ) : (
                <RunClock chatId={c.id} className="ml-auto shrink-0 text-2xs" />
              )}
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}

function Today() {
  const report = useUsageReport();
  const sum = useMemo(() => report && summarize(report.slots, report.sources, "1").total, [report]);
  if (!sum || sum.replies === 0) return null;
  return (
    <button
      type="button"
      onClick={() => useUi.getState().setView("stats")}
      title={`Open Usage${sum.cost > 0 ? `. ${formatMoney(sum.cost)} at API prices` : ""}`}
      className="cockpit-extra pointer-events-auto -mx-1.5 mt-0.5 flex w-[calc(100%+12px)] items-baseline gap-2 rounded-[5px] px-1.5 py-1 text-ui transition-colors hover:bg-glass-2"
    >
      <span className="text-fg-3">Today</span>
      <span className="ml-auto text-fg tabular-nums">
        {compactNumber(sum.tokens)} tokens
        {sum.cost > 0 && `, ${formatMoney(sum.cost)}`}
      </span>
    </button>
  );
}

export function Idle() {
  const second = useSeconds(0);
  const now = new Date(second * 1000);
  const time = now.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
  return (
    <>
      <Dial ticks={60} lit={now.getSeconds() + 1} label={time}>
        <Big small={time.length > 5}>{time}</Big>
        <Under>
          {now.toLocaleDateString([], { weekday: "long", day: "numeric", month: "long" })}
        </Under>
      </Dial>
      <Shelf />
      <Elsewhere />
      <Today />
    </>
  );
}
