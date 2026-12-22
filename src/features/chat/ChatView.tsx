import { ArrowDown } from "lucide-react";
import { Suspense, useEffect, useRef, useState } from "react";
import { Tip } from "@/components/ui/tooltip";
import { follows } from "@/lib/follow";
import { lazyView } from "@/lib/lazyView";
import type { RunStatus } from "@/lib/types";
import { useActiveChat, useChats } from "@/stores/chats";
import { focusComposer } from "@/stores/desktop";
import { useRun } from "@/stores/workflows";
import { Composer } from "../composer/Composer";
import { StudioHome } from "../media/StudioHome";
import { EmptyState } from "./EmptyState";
import { FindBar, wantsAll } from "./FindBar";
import { RequestBar, toEnd } from "./RequestBar";
import { RewindDialog } from "./RewindDialog";
import { WorkflowBar } from "./WorkflowBar";

const MessageList = lazyView(() => import("./MessageList"), "MessageList");

export function ChatView() {
  const chat = useActiveChat();
  const messages = useChats((s) => (chat ? s.messages[chat.id] : undefined));
  const scroller = useRef<HTMLElement>(null);
  const content = useRef<HTMLDivElement>(null);
  const pinned = useRef(true);
  const [away, setAway] = useState(false);
  const [finding, setFinding] = useState<string | null>(null);
  const chatId = chat?.id;
  const studio = useChats((s) => s.draft.media);
  const run = useRun(chatId);

  // biome-ignore lint/correctness/useExhaustiveDependencies: open each chat at its latest message
  useEffect(() => {
    pinned.current = true;
    const el = scroller.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [chatId, messages === undefined]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: re-attach when a chat (and its scroller) mounts
  useEffect(() => {
    const el = scroller.current;
    const inner = content.current;
    if (!el || !inner) return;
    let last = { top: el.scrollTop, height: el.scrollHeight };
    const measure = () => setAway(el.scrollHeight - el.scrollTop - el.clientHeight > 320);
    const onScroll = () => {
      const now = { top: el.scrollTop, height: el.scrollHeight };
      pinned.current = follows(pinned.current, last, now, el.clientHeight);
      last = now;
      measure();
    };
    const onWheel = (e: WheelEvent) => {
      if (e.deltaY < 0) pinned.current = false;
    };
    const onOpen = (e: MouseEvent) => {
      if ((e.target as HTMLElement).closest("[aria-expanded]:not([aria-haspopup])"))
        pinned.current = false;
    };
    const ro = new ResizeObserver(() => {
      if (pinned.current) el.scrollTop = el.scrollHeight;
      last = {
        top: Math.min(el.scrollTop, el.scrollHeight - el.clientHeight),
        height: el.scrollHeight,
      };
      measure();
    });
    const onLatest = () => {
      pinned.current = true;
      toEnd(el);
    };
    const onJump = () => {
      pinned.current = false;
    };
    window.addEventListener("zown:latest", onLatest);
    window.addEventListener("zown:jump", onJump);
    el.addEventListener("scroll", onScroll, { passive: true });
    el.addEventListener("wheel", onWheel, { passive: true });
    inner.addEventListener("click", onOpen, { capture: true });
    ro.observe(inner);
    ro.observe(el);
    return () => {
      window.removeEventListener("zown:latest", onLatest);
      window.removeEventListener("zown:jump", onJump);
      el.removeEventListener("scroll", onScroll);
      el.removeEventListener("wheel", onWheel);
      inner.removeEventListener("click", onOpen, { capture: true });
      ro.disconnect();
    };
  }, [chatId]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: another chat starts without a search
  useEffect(() => {
    setFinding(null);
    const onFind = (e: Event) =>
      setFinding((now) => (e as CustomEvent<string>).detail || now || "");
    window.addEventListener("zown:find", onFind);
    return () => window.removeEventListener("zown:find", onFind);
  }, [chatId]);

  if (!chat) return studio ? <StudioHome /> : <EmptyState />;

  return (
    <div className="relative flex h-full min-h-0 flex-col">
      <RunAnnouncer chatId={chat.id} status={chat.status} />
      <div className="relative min-h-0 flex-1">
        <section
          ref={scroller}
          aria-label="Conversation"
          className="page-edges h-full overflow-y-auto"
        >
          <div ref={content} className="mx-auto w-full max-w-(--col) px-10 pt-6 pb-12">
            {messages === undefined ? (
              <Loading />
            ) : messages.length > 0 ? (
              <Suspense fallback={<Loading />}>
                <MessageList
                  key={chat.id}
                  scroller={scroller}
                  messages={messages}
                  live={chat.status === "running" || chat.status === "waiting"}
                  all={wantsAll(finding)}
                  summary={chat.summary}
                  summaryUpto={chat.summaryUpto}
                />
              </Suspense>
            ) : (
              <p className="pt-24 text-center text-ui text-fg-3">Send a message to start.</p>
            )}
          </div>
        </section>
        {finding === null ? (
          <RequestBar key={chat.id} scroller={scroller} />
        ) : (
          <FindBar
            query={finding}
            onQuery={setFinding}
            scroller={scroller}
            onClose={() => {
              setFinding(null);
              focusComposer();
            }}
          />
        )}
        <RewindDialog />
        <div
          aria-hidden
          className="pointer-events-none absolute inset-x-0 bottom-0 h-6 bg-[linear-gradient(180deg,transparent,var(--page))]"
        />
        {away && (
          <Tip label="Go to the latest message" keys={["Alt", "End"]} side="top">
            <button
              type="button"
              aria-label="Go to the latest message"
              onClick={() => window.dispatchEvent(new Event("zown:latest"))}
              className="glass-strong absolute right-[max(12px,calc(50%-var(--col)/2+26px))] bottom-2 grid size-8 place-items-center rounded-ctl text-fg-2 transition-colors hover:text-fg"
            >
              <ArrowDown className="size-4" strokeWidth={2} />
            </button>
          </Tip>
        )}
      </div>
      <div className="flex shrink-0 justify-center px-[26px] pb-4">
        <Composer chat={chat} top={run && <WorkflowBar run={run} />} />
      </div>
    </div>
  );
}

function Loading() {
  return (
    <div className="flex flex-col gap-4 pt-6">
      {[60, 85, 40].map((w) => (
        <div
          key={w}
          className="h-4 animate-pulse rounded-[5px] bg-glass-2"
          style={{ width: `${w}%` }}
        />
      ))}
    </div>
  );
}

const ANNOUNCE: Partial<Record<RunStatus, string>> = {
  running: "Working on it",
  waiting: "Needs your approval",
  idle: "Response finished",
  error: "The run stopped with an error",
};

function RunAnnouncer({ chatId, status }: { chatId: string; status: RunStatus }) {
  const [text, setText] = useState("");
  const last = useRef({ chatId, status });
  useEffect(() => {
    const prev = last.current;
    last.current = { chatId, status };
    if (prev.chatId !== chatId || prev.status === status) return;
    setText(ANNOUNCE[status] ?? "");
  }, [chatId, status]);
  return (
    <div role="status" aria-live="polite" className="sr-only">
      {text}
    </div>
  );
}
