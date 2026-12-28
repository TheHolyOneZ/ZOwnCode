import {
  Check,
  CircleAlert,
  Clapperboard,
  Copy,
  FileText,
  GitBranch,
  GitCompareArrows,
  ImageIcon,
  Pencil,
  RotateCcw,
  Sparkles,
  Timer,
  Undo2,
} from "lucide-react";
import {
  memo,
  type RefObject,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { flushSync } from "react-dom";
import { toast } from "sonner";
import { Shimmer } from "@/components/effects/Shimmer";
import { ContextActions } from "@/components/ui/actions";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Tip } from "@/components/ui/tooltip";
import { MediaCard } from "@/features/media/MediaCard";
import { MediaMaking } from "@/features/media/Stage";
import { alternatives } from "@/lib/alternatives";
import { copy, copyText } from "@/lib/clipboard";
import { turnOf } from "@/lib/clock";
import { cn } from "@/lib/cn";
import { firstToKeep } from "@/lib/follow";
import { basename, compactNumber, formatDuration, formatMoney, usageCost } from "@/lib/format";
import { saysLimit } from "@/lib/limits";
import { A_WORD, orderIn, sameMedia } from "@/lib/media";
import { hasWork, isWake } from "@/lib/parts";
import { freeAgain, resetTime } from "@/lib/resets";
import { cutAt, startOf } from "@/lib/tail";
import { lastTodos } from "@/lib/todos";
import type { Helper, MediaRequest, Message, Part, ToolCall } from "@/lib/types";
import { changedIn } from "@/lib/work";
import { useChats } from "@/stores/chats";
import { useLater } from "@/stores/later";
import { useLimits } from "@/stores/limits";
import { useMediaModel } from "@/stores/media";
import { usePlanAccount } from "@/stores/plan";
import { useUi } from "@/stores/ui";
import { pricedBy, useUsage } from "@/stores/usage";
import { pausedRun, useWorkflows } from "@/stores/workflows";
import { Markdown } from "./parts/Markdown";
import { MemoryChip } from "./parts/MemoryChip";
import { MessageCtx } from "./parts/PlanCard";
import { StepHead, stepOf } from "./parts/StepHead";
import { usePicture } from "./parts/StoredImage";
import { SwitchLine } from "./parts/SwitchLine";
import { ThinkingBlock } from "./parts/ThinkingBlock";
import { LatestTodos, TodoCard } from "./parts/TodoCard";
import { Delta, ExploreGroup, isExploreTool, ToolCallView } from "./parts/ToolCalls";
import { SHOW_ASK } from "./RequestBar";
import { requestRewind } from "./RewindDialog";
import { RunClock } from "./RunClock";

type Block = { kind: "part"; part: Part } | { kind: "explore"; calls: ToolCall[]; first: Part };

const known = new WeakMap<Part[], Block[]>();

function blocksOf(parts: Part[]): Block[] {
  const old = known.get(parts);
  if (old) return old;
  const blocks = toBlocks(parts);
  known.set(parts, blocks);
  return blocks;
}

function toBlocks(parts: Part[]): Block[] {
  const out: Block[] = [];
  for (const part of parts) {
    if (part.type === "tool" && isExploreTool(part.call)) {
      const last = out[out.length - 1];
      if (last?.kind === "explore") last.calls.push(part.call);
      else out.push({ kind: "explore", calls: [part.call], first: part });
    } else {
      out.push({ kind: "part", part });
    }
  }
  return out.map((b) =>
    b.kind === "explore" && b.calls.length === 1 ? { kind: "part", part: b.first } : b,
  );
}

const PartView = memo(function PartView({ part, streaming }: { part: Part; streaming: boolean }) {
  switch (part.type) {
    case "text":
      return <Markdown text={part.text} streaming={streaming} />;
    case "thinking":
      return (
        <ThinkingBlock text={part.text} durationMs={part.durationMs} streaming={part.streaming} />
      );
    case "tool":
      return <ToolCallView call={part.call} />;
    case "todo":
      return <TodoCard items={part.items} />;
    case "memory":
      return <MemoryChip content={part.content} scope={part.scope} />;
    case "media":
      return <MediaCard {...part} />;
    case "switch":
      return <SwitchLine from={part.from} to={part.to} why={part.why} />;
    case "error":
      return <Failure message={part.message} />;
  }
});

function Failure({ message }: { message: string }) {
  const [lead, ...detail] = message.split("\n");
  return (
    <div className="selectable -mx-3.5 rounded-card bg-rose/10 px-3.5 py-2.5 text-ui leading-relaxed text-rose">
      <div className="flex items-start gap-2">
        <CircleAlert className="mt-[3px] size-3.5 shrink-0" strokeWidth={2} />
        <div className="min-w-0">
          {lead}
          {detail.length > 0 && (
            <p className="mt-0.5 whitespace-pre-wrap text-fg-3">{detail.join("\n").trim()}</p>
          )}
        </div>
      </div>
      <LimitHelp message={message} />
      <RecoverHelp message={message} />
    </div>
  );
}

function LimitHelp({ message }: { message: string }) {
  const ctx = useContext(MessageCtx);
  const chat = useChats((s) => s.chats.find((c) => c.id === ctx?.chatId));
  const models = useChats((s) => s.models);
  const providers = useChats((s) => s.providers);
  const usage = usePlanAccount(ctx?.providerId ?? undefined)?.status.usage;
  const waits = useLater((s) => !!(ctx && s.at[ctx.chatId]));
  const free = freeAgain(usage);
  const rules = useLimits((s) => s.rules);
  if (!ctx?.last || ctx.live || !chat || !saysLimit(message)) return null;
  const used =
    ctx.providerId && ctx.model ? { providerId: ctx.providerId, modelId: ctx.model } : chat.model;
  const others = alternatives(used, models, providers);
  if (waits) return null;
  const go = async (providerId: string, modelId: string) => {
    if (pausedRun(chat.id)) {
      await useWorkflows.getState().goOn(chat.id, "continue", { providerId, modelId });
      return;
    }
    const { patchChat, resume } = useChats.getState();
    await patchChat(chat.id, { model: { providerId, modelId } });
    await resume(chat.id);
  };
  return (
    <div className="mt-2.5 flex flex-wrap items-center gap-1.5 pl-5.5">
      {free && (
        <Button
          variant="secondary"
          size="xs"
          onClick={() => useLater.getState().set(chat.id, free)}
        >
          Continue {resetTime(free)}
        </Button>
      )}
      {others.length > 0 && (
        <span className="text-2xs text-fg-3">{free ? "or carry on with" : "Carry on with"}</span>
      )}
      {others.map(({ provider, model }) => (
        <Button
          key={provider.id}
          variant="secondary"
          size="xs"
          onClick={() => void go(provider.id, model.modelId)}
        >
          {model.label}
          <span className="max-w-[160px] truncate font-normal text-fg-3">{provider.name}</span>
        </Button>
      ))}
      <Button
        size="xs"
        className="text-fg-3"
        onClick={() => useUi.getState().openSettings("limits")}
      >
        {rules.on ? "Nobody in your list could take over. Set it up" : "Switch by itself next time"}
      </Button>
    </div>
  );
}

const workedBefore = (list: Message[] | undefined) =>
  !!list?.slice(list.findLastIndex((m) => m.role === "user") + 1).some((m) => hasWork(m.parts));

function RecoverHelp({ message }: { message: string }) {
  const ctx = useContext(MessageCtx);
  if (!ctx?.last || ctx.live) return null;
  const { regenerate, resume } = useChats.getState();
  const worked = ctx.started || workedBefore(useChats.getState().messages[ctx.chatId]);
  const account = /API key|sign in|no credit/i.test(message);
  return (
    <div className="mt-2.5 flex flex-wrap items-center gap-1.5 pl-5.5">
      {account && (
        <Button
          variant="secondary"
          size="xs"
          onClick={() => useUi.getState().openSettings("providers")}
        >
          Open providers
        </Button>
      )}
      <Button variant="secondary" size="xs" onClick={() => void resume(ctx.chatId)}>
        {worked ? "Continue" : "Try again"}
      </Button>
      {worked && (
        <Tip label="Deletes this reply and answers your message again">
          <Button size="xs" className="text-fg-3" onClick={() => void regenerate(ctx.chatId)}>
            Start over
          </Button>
        </Tip>
      )}
    </div>
  );
}

function Stopped({ chatId, messageId }: { chatId: string; messageId: string }) {
  const here = useChats((s) => s.stopped[chatId] === messageId);
  const run = useWorkflows((s) => s.runs[chatId]);
  const ordered = useChats(
    (s) => !!orderIn(s.messages[chatId]?.findLast((m) => m.role === "user")),
  );
  if (!here || (run && run.status !== "done")) return null;
  const { resume, regenerate } = useChats.getState();
  return (
    <div className="flex h-[30px] items-center gap-2.5 text-ui text-fg-3">
      Stopped
      <Button
        variant="secondary"
        size="xs"
        onClick={() => void (ordered ? regenerate(chatId) : resume(chatId))}
      >
        {ordered ? "Start again" : "Continue"}
      </Button>
    </div>
  );
}

const UserMessage = memo(function UserMessage({
  message,
  busy,
}: {
  message: Message;
  busy: boolean;
}) {
  const text = message.parts.map((p) => (p.type === "text" ? p.text : "")).join("\n");
  const files = message.parts.flatMap((p) => (p.type === "file" ? [p.path] : []));
  const order = orderIn(message);
  const said = useChats((s) => {
    if (!order || !s.chats.find((c) => c.id === message.chatId)?.media) return false;
    const list = s.messages[message.chatId] ?? [];
    const before = orderIn(
      list
        .slice(
          0,
          list.findIndex((m) => m.id === message.id),
        )
        .findLast((m) => m.role === "user"),
    );
    return before?.kind === order.kind && sameMedia(before, order);
  });
  const images = message.parts.flatMap((p, index) =>
    p.type === "image" && (p.data || p.cut) ? [{ image: p, index }] : [],
  );
  const [editing, setEditing] = useState(false);
  if (editing) {
    return (
      <EditBubble
        initial={text}
        onCancel={() => setEditing(false)}
        onSave={async (value) => {
          const ok = await useChats.getState().editMessage(message.chatId, message.id, value);
          if (ok) setEditing(false);
        }}
      />
    );
  }
  const goBack = () => requestRewind({ chatId: message.chatId, messageId: message.id });
  return (
    <ContextActions
      actions={() => {
        const picked = window.getSelection()?.toString().trim();
        return [
          picked && { label: "Copy selection", icon: Copy, onSelect: () => copy(picked) },
          text.trim() && {
            label: "Copy message",
            icon: Copy,
            onSelect: () => copy(text, "Message copied"),
          },
          !busy && { label: "Edit and resend", icon: Pencil, onSelect: () => setEditing(true) },
          !busy && { label: "Go back to here", icon: Undo2, onSelect: goBack },
        ];
      }}
    >
      <div
        data-ask={message.id}
        className="group/msg relative -mx-3.5 rounded-card bg-surface-2 px-3.5 py-2.5"
      >
        {order && !said && <OrderTag order={order} />}
        {files.length > 0 && (
          <div className="mb-1.5 flex flex-wrap gap-1">
            {files.map((f) =>
              f.endsWith("/SKILL.md") ? (
                <Tip key={f} label="Skill loaded for this message">
                  <span className={FILE_TAG}>
                    <Sparkles className="size-3 text-fg-4" strokeWidth={2} />/
                    {f.slice(0, -"/SKILL.md".length)}
                  </span>
                </Tip>
              ) : (
                <Tip key={f} label={f}>
                  <span className={FILE_TAG}>
                    <FileText className="size-3 text-fg-4" strokeWidth={2} />
                    {basename(f)}
                  </span>
                </Tip>
              ),
            )}
          </div>
        )}
        {images.length > 0 && (
          <div className="mb-1.5 flex flex-wrap gap-1.5">
            {images.map(({ image, index }) => (
              <ImageThumb key={index} messageId={message.id} index={index} image={image} />
            ))}
          </div>
        )}
        {text.trim() && <Asked text={text} />}
        <div className="absolute top-1.5 right-1.5 flex rounded-ctl bg-surface-2 opacity-0 group-hover/msg:opacity-100 focus-within:opacity-100">
          {!busy && (
            <MsgAction label="Edit and resend" icon={Pencil} onClick={() => setEditing(true)} />
          )}
          {!busy && <MsgAction label="Go back to here" icon={Undo2} onClick={goBack} />}
          <CopyAction text={text} />
        </div>
      </div>
    </ContextActions>
  );
});

function OrderTag({ order }: { order: MediaRequest }) {
  const model = useMediaModel(order);
  const Icon = order.kind === "video" ? Clapperboard : ImageIcon;
  return (
    <p className="mb-1 flex items-center gap-1.5 text-2xs text-fg-3">
      <Icon className="size-3.5 text-fg-4" strokeWidth={1.8} />
      Make {A_WORD[order.kind]}
      {model && ` with ${model.name}`}
    </p>
  );
}

const FILE_TAG =
  "flex h-[22px] items-center gap-1.5 rounded-[4px] bg-glass-2 px-2 font-mono text-[11.5px] text-fg-2";

const isLong = (text: string) => text.length > 1400 || text.split("\n").length > 16;

function Asked({ text }: { text: string }) {
  const long = isLong(text);
  const [open, setOpen] = useState(false);
  return (
    <>
      <div
        data-words
        className={cn(
          "selectable text-chat",
          long &&
            !open &&
            "max-h-[220px] overflow-hidden [mask-image:linear-gradient(180deg,#000_70%,transparent)]",
        )}
      >
        <Markdown text={text} typed />
      </div>
      {long && (
        <button
          type="button"
          aria-expanded={open}
          onClick={() => setOpen((o) => !o)}
          className="mt-1 text-2xs text-fg-3 transition-colors hover:text-fg"
        >
          {open ? "Show less" : "Show all"}
        </button>
      )}
    </>
  );
}

function ImageThumb({
  messageId,
  index,
  image,
}: {
  messageId: string;
  index: number;
  image: Extract<Part, { type: "image" }>;
}) {
  const src = usePicture(messageId, index, image);
  const name = image.name ?? "Image";
  if (!src) return <div className="h-28 w-40 rounded-ctl bg-glass-2" />;
  return (
    <Dialog>
      <DialogTrigger asChild>
        <button type="button" aria-label={`Open ${name}`} className="overflow-hidden rounded-ctl">
          <img src={src} alt={name} className="h-28 max-w-[220px] object-cover" />
        </button>
      </DialogTrigger>
      <DialogContent
        className="max-h-[88vh] max-w-[88vw] overflow-hidden p-1.5"
        aria-describedby={undefined}
      >
        <DialogTitle className="sr-only">{name}</DialogTitle>
        <img
          src={src}
          alt={name}
          className="max-h-[calc(88vh-12px)] max-w-[calc(88vw-12px)] rounded-ctl object-contain"
        />
      </DialogContent>
    </Dialog>
  );
}

const AssistantMessage = memo(function AssistantMessage({
  message,
  unit,
  skip,
  live,
  last,
  busy,
}: {
  message: Message;
  unit: number;
  skip: number;
  live: boolean;
  last: boolean;
  busy: boolean;
}) {
  const blocks = blocksOf(message.parts);
  const text = useMemo(
    () =>
      message.parts
        .map((p) => (p.type === "text" ? p.text : ""))
        .filter(Boolean)
        .join("\n\n"),
    [message.parts],
  );
  const started = hasWork(message.parts);
  const ctx = useMemo(
    () => ({
      chatId: message.chatId,
      messageId: message.id,
      model: message.model,
      providerId: message.providerId,
      live,
      last,
      started,
    }),
    [message.chatId, message.id, message.model, message.providerId, live, last, started],
  );
  const empty = message.parts.length === 0;
  const madeOne = message.parts.some((p) => p.type === "media");
  const making = useChats((s) =>
    live && empty
      ? orderIn(s.messages[message.chatId]?.findLast((m) => m.role === "user"))
      : undefined,
  );
  const maker = useMediaModel(
    message.providerId && message.model
      ? { providerId: message.providerId, modelId: message.model }
      : undefined,
  );
  const modelLabel = useChats(
    (s) =>
      s.models.find((x) => x.providerId === message.providerId && x.modelId === message.model)
        ?.label,
  );
  return (
    <MessageCtx.Provider value={ctx}>
      <ContextActions
        disabled={live}
        actions={() => {
          const picked = window.getSelection()?.toString().trim();
          const { regenerate, forkChat } = useChats.getState();
          return [
            picked && { label: "Copy selection", icon: Copy, onSelect: () => copy(picked) },
            text && {
              label: "Copy message",
              icon: Copy,
              onSelect: () => copy(text, "Message copied"),
            },
            "-",
            last &&
              !busy &&
              !madeOne && {
                label: "Regenerate",
                icon: RotateCcw,
                onSelect: () => void regenerate(message.chatId),
              },
            !busy && {
              label: "Fork chat from here",
              icon: GitBranch,
              onSelect: () => void forkChat(message.chatId, message.id),
            },
          ];
        }}
      >
        <div className="group/msg relative flex flex-col gap-0.5">
          {making && (
            <MediaMaking chatId={message.chatId} request={making} since={message.createdAt} />
          )}
          {blocks.slice(skip).map((b, at) => {
            const i = at + skip;
            const words = b.kind === "part" && b.part.type === "text";
            return (
              <div key={i} data-unit={unit + i} className={words ? "py-1.5" : undefined}>
                {b.kind === "explore" ? (
                  <ExploreGroup calls={b.calls} />
                ) : (
                  <PartView part={b.part} streaming={live && i === blocks.length - 1} />
                )}
              </div>
            );
          })}
          {live && <RunLine chatId={message.chatId} making={!!making} />}
          {last && !live && (
            <div className="mt-1.5 flex items-center gap-3 empty:hidden">
              <Edited parts={message.parts} />
              <Took chatId={message.chatId} />
            </div>
          )}
          {last && !live && <Stopped chatId={message.chatId} messageId={message.id} />}
          <div
            className={cn(
              "absolute top-full -left-1.5 flex h-7 items-center opacity-0 group-hover/msg:opacity-100 focus-within:opacity-100",
              live && "hidden",
            )}
          >
            {text && <CopyAction text={text} />}
            {last && !busy && !madeOne && (
              <MsgAction
                label="Regenerate"
                icon={RotateCcw}
                onClick={() => void useChats.getState().regenerate(message.chatId)}
              />
            )}
            {!busy && (
              <MsgAction
                label="Fork chat from here"
                icon={GitBranch}
                onClick={() => void useChats.getState().forkChat(message.chatId, message.id)}
              />
            )}
            {(modelLabel ?? maker?.name) && (
              <span className="ml-1.5 self-center text-2xs text-fg-4">
                {modelLabel ?? maker?.name}
              </span>
            )}
            {!last && (message.durationMs ?? 0) >= 1000 && (
              <span className="ml-1.5 self-center text-2xs text-fg-4 tabular-nums">
                {formatDuration(message.durationMs ?? 0)}
              </span>
            )}
            {message.usage && message.usage.outputTokens > 0 && (
              <UsageNote
                usage={message.usage}
                helpers={message.parts.flatMap((p) =>
                  p.type === "tool" && p.call.meta?.kind === "helpers" ? p.call.meta.helpers : [],
                )}
                providerId={message.providerId}
                modelId={message.model}
              />
            )}
          </div>
        </div>
      </ContextActions>
    </MessageCtx.Provider>
  );
});

function Edited({ parts }: { parts: Part[] }) {
  const { files, added, removed } = useMemo(() => changedIn(parts), [parts]);
  if (files === 0) return null;
  return (
    <button
      type="button"
      onClick={() => useUi.getState().showPanel("changes")}
      className="flex h-[30px] items-center gap-2 rounded-ctl bg-glass pr-2.5 pl-2 text-ui text-fg-2 transition-colors hover:bg-glass-2 hover:text-fg"
    >
      <GitCompareArrows className="size-3.5 text-fg-4" strokeWidth={1.8} />
      Review {files === 1 ? "the change" : `${files} changed files`}
      <Delta added={added} removed={removed} />
    </button>
  );
}

function Took({ chatId }: { chatId: string }) {
  const ms = useChats((s) => turnOf(s.messages[chatId], false).doneMs);
  if (ms < 1000) return null;
  return (
    <span className="flex h-[30px] items-center gap-1.5 text-ui text-fg-3 tabular-nums">
      <Timer className="size-3.5 text-fg-4" strokeWidth={1.8} />
      Took {formatDuration(ms)}
    </span>
  );
}

function RunLine({ chatId, making }: { chatId: string; making: boolean }) {
  const notice = useChats((s) => s.notices[chatId]);
  const waiting = useChats((s) => s.chats.find((c) => c.id === chatId)?.status === "waiting");
  if (making && !notice) return null;
  return (
    <div className="flex h-[26px] items-center gap-2 text-ui">
      {waiting ? (
        <span className="text-amber">Waiting for you</span>
      ) : (
        <Shimmer text={notice ?? "Working"} />
      )}
      {!making && <RunClock chatId={chatId} className="text-fg-4" />}
    </div>
  );
}

function CopyAction({ text }: { text: string }) {
  const [done, setDone] = useState(false);
  return (
    <MsgAction
      label={done ? "Copied" : "Copy"}
      icon={done ? Check : Copy}
      onClick={() =>
        copyText(text)
          .then(() => {
            setDone(true);
            setTimeout(() => setDone(false), 1400);
          })
          .catch(() => toast.error("Couldn't copy to the clipboard."))
      }
    />
  );
}

function MsgAction({
  label,
  icon: Icon,
  onClick,
}: {
  label: string;
  icon: typeof Copy;
  onClick?: () => void;
}) {
  return (
    <Tip label={label}>
      <button
        type="button"
        onClick={onClick}
        aria-label={label}
        className="grid size-7 place-items-center rounded-ctl text-fg-4 transition-colors hover:bg-glass-2 hover:text-fg"
      >
        <Icon className="size-3.5" strokeWidth={1.8} />
      </button>
    </Tip>
  );
}

const FIRST = 14;
const STEP = 16;
const MOST_SPARE = 60;
const TRIM_EVERY_MS = 900;
const AHEAD = 900;
const SLACK = 700;

const sizeOf = (m: Message) => (m.role === "user" ? 1 : Math.max(1, blocksOf(m.parts).length));

function useTail(sizes: number[], scroller: RefObject<HTMLElement | null>, all: boolean) {
  const total = sizes.reduce((n, s) => n + s, 0);
  const tail = Math.max(0, total - FIRST);
  const [start, setStart] = useState(tail);
  const from = Math.min(start, tail);
  const sentinel = useRef<HTMLDivElement>(null);
  const fromBottom = useRef<number | null>(null);

  const move = (next: number) => {
    const el = scroller.current;
    if (el) fromBottom.current = el.scrollHeight - el.scrollTop;
    setStart(next);
  };
  const moveRef = useRef(move);
  moveRef.current = move;

  // biome-ignore lint/correctness/useExhaustiveDependencies: keep the reading position when the window moves
  useLayoutEffect(() => {
    const el = scroller.current;
    if (el && fromBottom.current !== null) el.scrollTop = el.scrollHeight - fromBottom.current;
    fromBottom.current = null;
  }, [from]);

  const filled = useRef(false);
  // biome-ignore lint/correctness/useExhaustiveDependencies: fill the first screen before it is drawn
  useLayoutEffect(() => {
    const el = scroller.current;
    const top = sentinel.current?.getBoundingClientRect().top;
    if (filled.current || !el || top === undefined || el.clientHeight === 0) return;
    if (from > 0 && top > el.getBoundingClientRect().top - AHEAD)
      moveRef.current(Math.max(0, from - STEP));
    else filled.current = true;
  }, [from]);

  useEffect(() => {
    if (!all || from === 0) return;
    const timer = setTimeout(() => moveRef.current(Math.max(0, from - STEP * 4)), 0);
    return () => clearTimeout(timer);
  }, [all, from]);

  useEffect(() => {
    const el = sentinel.current;
    if (!el || from === 0) return;
    const io = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) moveRef.current(Math.max(0, from - STEP));
      },
      { root: scroller.current, rootMargin: `${AHEAD}px 0px 0px 0px` },
    );
    io.observe(el);
    return () => io.disconnect();
  }, [from, scroller]);

  const long = !all && tail - from >= MOST_SPARE;
  const fromRef = useRef(from);
  fromRef.current = from;
  useEffect(() => {
    const el = scroller.current;
    if (!el || !long) return;
    const timer = setInterval(() => {
      const atEnd = el.scrollHeight - el.scrollTop - el.clientHeight < 48;
      if (!atEnd || window.getSelection()?.toString()) return;
      const edge = el.getBoundingClientRect().top - AHEAD - SLACK;
      const rows = [...el.querySelectorAll<HTMLElement>("[data-unit]")].map((r) => ({
        unit: Number(r.dataset.unit),
        top: r.getBoundingClientRect().top,
      }));
      const keep = firstToKeep(rows, edge);
      if (keep !== null && keep - fromRef.current >= STEP) moveRef.current(keep);
    }, TRIM_EVERY_MS);
    return () => clearInterval(timer);
  }, [long, scroller]);

  return { from, sentinel, move };
}

const askedBefore = (messages: Message[], first: number) =>
  messages.findLast((m, i) => i < first && m.role === "user" && !stepOf(m) && !isWake(m));

const wordsOf = (m: Message | undefined) =>
  m?.parts
    .map((p) => (p.type === "text" ? p.text : ""))
    .join(" ")
    .slice(0, 240);

function gap(m: Message, before?: Message): string {
  if (!before) return "";
  if (isWake(m)) return "pt-3.5";
  if (m.role === "user" && !stepOf(m)) return "pt-10";
  if (stepOf(m)) return stepOf(before) ? "pt-4" : "pt-6";
  return stepOf(before) ? "pt-1" : "pt-3.5";
}

export function MessageList({
  scroller,
  messages,
  live,
  all,
  summary,
  summaryUpto,
}: {
  scroller: RefObject<HTMLElement | null>;
  messages: Message[];
  live: boolean;
  all: boolean;
  summary?: string;
  summaryUpto?: number;
}) {
  const lastId = messages[messages.length - 1]?.id;
  const firstKept = summaryUpto ? messages.find((m) => m.createdAt > summaryUpto)?.id : undefined;
  const sizes = messages.map(sizeOf);
  const { from, sentinel, move } = useTail(sizes, scroller, all);
  const { first, skip } = cutAt(sizes, from);
  const above = from > 0 ? askedBefore(messages, first) : undefined;
  const show = useRef<(id: string) => void>(() => {});
  show.current = (id) => {
    const at = messages.findIndex((m) => m.id === id);
    if (at >= 0) flushSync(() => move(startOf(sizes, at)));
  };
  useEffect(() => {
    const onShow = (e: Event) => show.current((e as CustomEvent<string>).detail);
    window.addEventListener(SHOW_ASK, onShow);
    return () => window.removeEventListener(SHOW_ASK, onShow);
  }, []);
  const todos = lastTodos(messages);
  return (
    <LatestTodos value={todos}>
      <div className="flex flex-col">
        {from > 0 && (
          <div
            ref={sentinel}
            aria-hidden
            data-hidden-ask={above?.id}
            data-hidden-words={wordsOf(above)}
            className="h-px"
          />
        )}
        {messages.slice(first).map((m, i, shown) => [
          m.id === firstKept && summary ? (
            <SummaryDivider key={`summary-${m.id}`} summary={summary} />
          ) : null,
          <div
            key={m.id}
            data-unit={m.role === "user" ? startOf(sizes, first + i) : undefined}
            className={cn(gap(m, shown[i - 1]))}
          >
            {stepOf(m) ? (
              <StepHead
                message={m}
                model={shown[i + 1]?.model}
                provider={shown[i + 1]?.providerId}
              />
            ) : isWake(m) ? (
              m.parts.map(
                (p) => p.type === "tool" && <ToolCallView key={p.call.id} call={p.call} />,
              )
            ) : m.role === "user" ? (
              <UserMessage message={m} busy={live} />
            ) : (
              <AssistantMessage
                message={m}
                unit={startOf(sizes, first + i)}
                skip={i === 0 ? skip : 0}
                live={live && m.id === lastId}
                last={m.id === lastId}
                busy={live}
              />
            )}
          </div>,
        ])}
      </div>
    </LatestTodos>
  );
}

function UsageNote({
  usage,
  helpers,
  providerId,
  modelId,
}: {
  usage: NonNullable<Message["usage"]>;
  helpers: Helper[];
  providerId?: string | null;
  modelId?: string | null;
}) {
  const models = useChats((s) => s.models);
  const prices = useUsage((s) => s.prices);
  const ref = providerId && modelId ? { providerId, modelId } : undefined;
  const own = pricedBy(prices, models, ref);
  const helped = helpers.reduce((sum, h) => {
    const p = pricedBy(prices, models, h.model)?.price;
    return sum + (p ? usageCost(h.usage, p) : 0);
  }, 0);
  const cost = (own ? usageCost(usage, own.price) : 0) + helped;
  const about = own?.plan ? "with an API key. Your plan covers it" : "at list price";
  const input = usage.inputTokens + usage.cacheReadTokens + usage.cacheWriteTokens;
  const cached =
    usage.cacheReadTokens > 0 ? `, ${compactNumber(usage.cacheReadTokens)} from cache` : "";
  return (
    <Tip
      label={`${input.toLocaleString()} tokens read${cached}, ${usage.outputTokens.toLocaleString()} written${cost > 0 ? `, about ${formatMoney(cost)} ${about}${helped > 0 ? ` with helpers (${formatMoney(helped)})` : ""}` : ""}`}
    >
      <span className="ml-1 self-center text-2xs text-fg-4 tabular-nums">
        {compactNumber(input)} in, {compactNumber(usage.outputTokens)} out
        {cost > 0 && `, ${formatMoney(cost)}`}
      </span>
    </Tip>
  );
}

function SummaryDivider({ summary }: { summary: string }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="flex flex-col gap-3 pt-10">
      <div className="flex items-center gap-3 text-2xs text-fg-4">
        <span>The model reads a summary of the messages above</span>
        <button
          type="button"
          onClick={() => setOpen((o) => !o)}
          className="text-iris hover:underline"
        >
          {open ? "Hide summary" : "Show summary"}
        </button>
        <span className="h-px flex-1 bg-line" />
      </div>
      {open && (
        <div className="well selectable -mx-3.5 rounded-card px-3.5 py-3 text-ui">
          <Markdown text={summary} />
        </div>
      )}
    </div>
  );
}

function EditBubble({
  initial,
  onSave,
  onCancel,
}: {
  initial: string;
  onSave: (text: string) => Promise<void>;
  onCancel: () => void;
}) {
  const [value, setValue] = useState(initial);
  const [saving, setSaving] = useState(false);
  const ta = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    const el = ta.current;
    if (!el) return;
    el.focus();
    el.setSelectionRange(el.value.length, el.value.length);
  }, []);
  // biome-ignore lint/correctness/useExhaustiveDependencies: re-measure when the text changes
  useEffect(() => {
    const el = ta.current;
    if (!el) return;
    el.style.height = "0px";
    el.style.height = `${Math.min(el.scrollHeight, 360)}px`;
  }, [value]);
  const save = async () => {
    if (!value.trim() || saving) return;
    setSaving(true);
    await onSave(value.trim());
    setSaving(false);
  };
  return (
    <div className="-mx-3.5 rounded-card bg-surface-2 px-3.5 py-2.5 shadow-[inset_0_0_0_1px_var(--iris)]">
      <textarea
        ref={ta}
        value={value}
        onChange={(e) => setValue(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault();
            void save();
          } else if (e.key === "Escape") {
            e.preventDefault();
            e.stopPropagation();
            onCancel();
          }
        }}
        aria-label="Edit your message"
        className="block w-full resize-none bg-transparent text-chat text-fg outline-none"
      />
      <div className="mt-2 flex items-center gap-1.5">
        <span className="mr-auto text-2xs text-fg-4">
          Everything after this message is replaced
        </span>
        <Button variant="ghost" size="sm" onClick={onCancel}>
          Cancel
        </Button>
        <Button variant="primary" size="sm" disabled={!value.trim() || saving} onClick={save}>
          Send
        </Button>
      </div>
    </div>
  );
}
