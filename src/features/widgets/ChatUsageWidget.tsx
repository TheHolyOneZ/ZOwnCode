import { useMemo, useState } from "react";
import { meterTone } from "@/components/ui/meter";
import { chatDrains, type ReplyDrain, replyDrains, total } from "@/lib/chatUse";
import { cn } from "@/lib/cn";
import type { StatsRange } from "@/lib/days";
import { compactNumber, formatContext, formatDuration, formatMoney } from "@/lib/format";
import type { Chat, ModelRef } from "@/lib/types";
import { useActiveChat, useChats } from "@/stores/chats";
import { pricedBy, useUsage, useUsageReport } from "@/stores/usage";
import { Bars, Choice, Frame, Headline, Quiet, RANGES } from "./bits";

type Show = "this" | "all";

const SHOWS: { value: Show; label: string }[] = [
  { value: "this", label: "This chat" },
  { value: "all", label: "All chats" },
];
const MOST_BARS = 40;
const MOST_CHATS = 12;
const TONE = { accent: "var(--fg-3)", warn: "var(--amber)", bad: "var(--rose)" };

export function ChatUsageWidget() {
  const [show, setShow] = useState<Show>("this");
  const chat = useActiveChat();
  return (
    <Frame>
      <Choice value={show} options={SHOWS} onChange={setShow} />
      {show === "all" ? (
        <AllChats />
      ) : chat ? (
        <ThisChat key={chat.id} chat={chat} />
      ) : (
        <Quiet>Open a chat to see what it uses.</Quiet>
      )}
    </Frame>
  );
}

function ThisChat({ chat }: { chat: Chat }) {
  const messages = useChats((s) => s.messages[chat.id]);
  const models = useChats((s) => s.models);
  const live = useChats((s) => s.context[chat.id]);
  const prices = useUsage((s) => s.prices);
  const [at, setAt] = useState<number | null>(null);
  const replies = useMemo(
    () => replyDrains(messages, (ref: ModelRef) => pricedBy(prices, models, ref)?.price),
    [messages, models, prices],
  );
  const sum = useMemo(() => total(replies), [replies]);
  const model = models.find(
    (m) => m.providerId === chat.model.providerId && m.modelId === chat.model.modelId,
  );
  const window = model?.contextWindow ?? 0;
  const context = live ?? replies.findLast((r) => r.context > 0)?.context ?? 0;
  if (replies.length === 0) return <Quiet>Nothing used yet.</Quiet>;
  const from = Math.max(0, replies.length - MOST_BARS);
  const shown = replies.slice(from);
  const reply = at === null ? undefined : shown[at];
  return (
    <>
      <div className="mt-1.5">
        <Headline note={extra(sum.cached, sum.cost)}>{compactNumber(sum.fresh)} tokens</Headline>
      </div>
      {window > 0 && context > 0 && (
        <>
          <Label name="Context">
            {compactNumber(context)} of {formatContext(window)}
          </Label>
          <Bars
            label={`Context after each reply, now ${compactNumber(context)} of ${formatContext(window)}`}
            height={44}
            top={window}
            picked={at}
            onPick={setAt}
            bars={shown.map((r) => ({
              key: r.id,
              value: r.context,
              tone: TONE[meterTone(r.context / window)],
            }))}
          />
        </>
      )}
      <Label name="Used by each reply">
        {from > 0 && `the last ${MOST_BARS} of ${replies.length}`}
      </Label>
      <Bars
        label="Tokens used by each reply"
        height={64}
        picked={at}
        onPick={setAt}
        bars={shown.map((r) => ({ key: r.id, value: r.fresh }))}
      />
      <Reading reply={reply} number={at === null ? 0 : from + at + 1} count={replies.length} />
    </>
  );
}

const extra = (cached: number, cost: number) =>
  [
    cached > 0 && `and ${compactNumber(cached)} from cache`,
    cost >= 0.005 && `${formatMoney(cost)} at API prices`,
  ]
    .filter(Boolean)
    .join(", ") || "read and written";

function Label({ name, children }: { name: string; children?: React.ReactNode }) {
  return (
    <p className="mt-3 mb-1.5 flex justify-between gap-2 text-2xs text-fg-3">
      {name}
      <span className="text-fg-2 tabular-nums">{children}</span>
    </p>
  );
}

function Reading({ reply, number, count }: { reply?: ReplyDrain; number: number; count: number }) {
  if (!reply)
    return (
      <p className="mt-2 min-h-10 text-2xs leading-relaxed text-fg-4">
        {count === 1 ? "1 reply" : `${count} replies`}. Point at one to see what it used.
      </p>
    );
  return (
    <p className="mt-2 min-h-10 text-2xs leading-relaxed text-fg-2 tabular-nums">
      Reply {number}: {compactNumber(reply.read)} read, {compactNumber(reply.written)} written
      {reply.cached > 0 && `, ${compactNumber(reply.cached)} from cache`}
      {reply.cost >= 0.005 && `, ${formatMoney(reply.cost)}`}
      {reply.ms >= 1000 && `, took ${formatDuration(reply.ms)}`}
    </p>
  );
}

function AllChats() {
  const report = useUsageReport();
  const failed = useUsage((s) => s.failed);
  const chats = useChats((s) => s.chats);
  const active = useChats((s) => s.activeChatId);
  const [range, setRange] = useState<StatsRange>("30");
  const list = useMemo(() => (report ? chatDrains(report.chats, range) : []), [report, range]);
  if (!report) return <Quiet>{failed ? "The usage couldn't be read." : "Reading the usage"}</Quiet>;
  const size = (c: { cost: number; fresh: number }) => (list[0].cost > 0 ? c.cost : c.fresh);
  return (
    <>
      <Choice value={range} options={RANGES} onChange={setRange} />
      {list.length === 0 && <Quiet>Nothing used in this time.</Quiet>}
      <ul className="mt-1">
        {list.slice(0, MOST_CHATS).map((c) => {
          const chat = chats.find((x) => x.id === c.chatId);
          return (
            <li key={c.chatId}>
              <button
                type="button"
                disabled={!chat}
                aria-current={c.chatId === active || undefined}
                title={`${compactNumber(c.fresh)} tokens ${extra(c.cached, c.cost)}`}
                onClick={() => useChats.getState().selectChat(c.chatId)}
                className="-mx-1.5 block w-[calc(100%+12px)] rounded-[5px] px-1.5 py-1.5 text-left transition-colors enabled:hover:bg-glass-2"
              >
                <span className="flex items-baseline gap-2 text-ui">
                  <span
                    className={cn(
                      "min-w-0 truncate",
                      c.chatId === active ? "text-fg" : "text-fg-2",
                      !chat && "text-fg-4",
                    )}
                  >
                    {chat?.title ?? "Archived chat"}
                  </span>
                  <span className="ml-auto shrink-0 text-2xs text-fg-3 tabular-nums">
                    {compactNumber(c.fresh)}
                  </span>
                  {c.cost > 0 && (
                    <span className="w-14 shrink-0 text-right text-fg tabular-nums">
                      {formatMoney(c.cost)}
                    </span>
                  )}
                </span>
                <span className="mt-1 block h-1 rounded-full bg-glass-2">
                  <span
                    className="block h-full min-w-0.5 rounded-full"
                    style={{
                      width: `${(size(c) / Math.max(size(list[0]), 1e-9)) * 100}%`,
                      background: "var(--iris-strong)",
                    }}
                  />
                </span>
              </button>
            </li>
          );
        })}
      </ul>
    </>
  );
}
