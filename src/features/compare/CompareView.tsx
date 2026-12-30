import { ArrowUp, Check, Columns2, Maximize2, X } from "lucide-react";
import { Suspense, useEffect, useMemo, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { Segmented } from "@/components/ui/segmented";
import { Tip } from "@/components/ui/tooltip";
import { useRunning } from "@/features/chat/RunClock";
import { useAccountLabel } from "@/features/composer/ModelPicker";
import { ProviderMark } from "@/features/composer/ProviderMark";
import { ChangesOf } from "@/features/panels/ChangesPanel";
import { changedFiles, useChangeCount } from "@/lib/changes";
import { replyDrains, total } from "@/lib/chatUse";
import { clock } from "@/lib/clock";
import { cn } from "@/lib/cn";
import { compactNumber } from "@/lib/format";
import { lazyView } from "@/lib/lazyView";
import type { ChangedFile, Chat } from "@/lib/types";
import { useChats, useModel } from "@/stores/chats";
import { type Compare, keepOne, stopComparing, tellAll } from "@/stores/compare";
import { useUi } from "@/stores/ui";
import { Delta } from "../chat/parts/ToolCalls";

const MessageList = lazyView(() => import("../chat/MessageList"), "MessageList");

type Shown = "chat" | "changes";

export function CompareView() {
  const compare = useUi((s) => s.compares.find((c) => c.id === s.compareId));
  const all = useChats((s) => s.chats);
  const chats = useMemo(
    () => compare?.chatIds.flatMap((id) => all.find((c) => c.id === id) ?? []) ?? [],
    [compare, all],
  );
  const [shown, setShown] = useState<Shown>("chat");
  if (!compare || chats.length === 0)
    return (
      <p className="p-10 text-ui text-fg-3">
        This comparison is over. Its chats are in the sidebar or in the archive.
      </p>
    );
  return (
    <div className="flex h-full min-h-0 flex-col">
      <header className="flex shrink-0 items-center gap-3 px-5 pt-4 pb-3">
        <Columns2 className="size-4 shrink-0 text-iris" strokeWidth={1.8} />
        <h1 className="min-w-0 flex-1 truncate text-chat font-medium text-fg" title={compare.ask}>
          {compare.ask}
        </h1>
        <Segmented<Shown>
          value={shown}
          onChange={setShown}
          options={[
            { value: "chat", label: "Chat" },
            { value: "changes", label: "Changes" },
          ]}
        />
        <Tip label="Stop comparing. All chats stay in the sidebar">
          <Button size="icon-sm" aria-label="Stop comparing" onClick={() => stopComparing(compare)}>
            <X />
          </Button>
        </Tip>
      </header>
      <div className="flex min-h-0 flex-1 overflow-x-auto border-t border-line">
        {chats.map((c) => (
          <Side key={c.id} chat={c} compare={compare} shown={shown} />
        ))}
      </div>
      <Ask compare={compare} count={chats.length} />
    </div>
  );
}

function useFiles(chatId: string) {
  const bump = useChangeCount(chatId);
  const [files, setFiles] = useState<ChangedFile[]>([]);
  useEffect(() => {
    let gone = false;
    changedFiles(chatId, bump)
      .then((list) => !gone && setFiles(list))
      .catch(() => {});
    return () => {
      gone = true;
    };
  }, [chatId, bump]);
  return files;
}

function Side({ chat, compare, shown }: { chat: Chat; compare: Compare; shown: Shown }) {
  const messages = useChats((s) => s.messages[chat.id]);
  const scroller = useRef<HTMLElement>(null);
  const model = useModel(chat.model);
  const account = useAccountLabel();
  const running = useRunning(chat.id);
  const files = useFiles(chat.id);
  const [busy, setBusy] = useState(false);
  const used = useMemo(() => total(replyDrains(messages, () => undefined)), [messages]);
  const added = files.reduce((n, f) => n + f.added, 0);
  const removed = files.reduce((n, f) => n + f.removed, 0);

  useEffect(() => useChats.getState().loadMessages(chat.id), [chat.id]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: stays at the end while an answer grows
  useEffect(() => {
    const el = scroller.current;
    if (el && el.scrollHeight - el.scrollTop - el.clientHeight < 260)
      el.scrollTop = el.scrollHeight;
  }, [messages, shown]);

  const open = () => {
    useChats.getState().selectChat(chat.id);
    useUi.getState().setView("chat");
  };
  const name = model?.label ?? chat.model.modelId;
  const more = model && account(model);
  return (
    <section
      aria-label={name}
      className="flex min-w-[340px] flex-1 flex-col border-r border-line last:border-r-0"
    >
      <div className="flex shrink-0 items-center gap-2 py-2.5 pr-2.5 pl-5">
        {model && (
          <ProviderMark
            kind={model.providerKind}
            providerId={model.providerId}
            modelId={model.modelId}
            className="size-4"
          />
        )}
        <div className="min-w-0 flex-1">
          <p className="truncate text-ui font-medium text-fg">
            {name}
            {more && <span className="ml-1.5 font-normal text-fg-4">{more}</span>}
          </p>
          <p className="flex h-4 items-center gap-2 text-2xs text-fg-4 tabular-nums">
            <span className={cn(running.waiting ? "text-amber" : running.live && "text-iris")}>
              {running.waiting
                ? "Needs you"
                : running.live
                  ? `Working ${clock(running.seconds)}`
                  : chat.status === "error"
                    ? "Stopped"
                    : running.known
                      ? `Done in ${clock(running.seconds)}`
                      : "Starting"}
            </span>
            {used.fresh > 0 && <span>{compactNumber(used.fresh)} tokens</span>}
            {files.length > 0 && (
              <span className="flex items-center gap-1">
                {files.length} {files.length === 1 ? "file" : "files"}
                <Delta added={added} removed={removed} />
              </span>
            )}
          </p>
        </div>
        <Tip label="Open this chat alone">
          <Button size="icon-sm" aria-label="Open this chat alone" onClick={open}>
            <Maximize2 />
          </Button>
        </Tip>
        <Tip
          label={
            files.length > 0
              ? "Brings its changes into the project. The other chats go to the archive"
              : "Goes on with this chat. The others go to the archive"
          }
        >
          <Button
            size="sm"
            variant="secondary"
            disabled={busy || running.live}
            onClick={async () => {
              setBusy(true);
              await keepOne(compare, chat.id);
              setBusy(false);
            }}
          >
            <Check /> Keep
          </Button>
        </Tip>
      </div>
      <section
        ref={scroller}
        aria-label={`Chat with ${name}`}
        className="page-edges min-h-0 flex-1 overflow-y-auto"
      >
        {shown === "changes" ? (
          <div className="px-3 py-2">
            <ChangesOf chat={chat} />
          </div>
        ) : (
          <div className="px-6 pt-2 pb-8">
            <Suspense fallback={null}>
              {messages && messages.length > 0 && (
                <MessageList
                  scroller={scroller}
                  messages={messages}
                  live={running.live}
                  all={false}
                  summary={chat.summary}
                  summaryUpto={chat.summaryUpto}
                />
              )}
            </Suspense>
          </div>
        )}
      </section>
    </section>
  );
}

function Ask({ compare, count }: { compare: Compare; count: number }) {
  const [text, setText] = useState("");
  const send = () => {
    const said = text.trim();
    if (!said) return;
    setText("");
    tellAll(compare, said);
  };
  return (
    <div className="flex shrink-0 items-end gap-2 border-t border-line px-5 py-3">
      <textarea
        value={text}
        rows={1}
        placeholder={count === 2 ? "Tell both" : `Tell all ${count}`}
        aria-label="Message to all"
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key !== "Enter" || e.shiftKey || e.nativeEvent.isComposing) return;
          e.preventDefault();
          send();
        }}
        className="selectable field-sizing-content max-h-40 min-h-9 min-w-0 flex-1 resize-none rounded-card bg-surface-2 px-3.5 py-2 text-ui text-fg shadow-[0_0_0_1px_var(--line-2)] outline-none placeholder:text-fg-4 focus:shadow-[0_0_0_1px_var(--line-3)]"
      />
      <Button
        size="icon"
        variant="primary"
        aria-label="Send to all"
        disabled={!text.trim()}
        onClick={send}
      >
        <ArrowUp />
      </Button>
    </div>
  );
}
