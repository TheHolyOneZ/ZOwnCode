import { RunClock } from "@/features/chat/RunClock";
import { useMinute } from "@/hooks/useSeconds";
import { timeAgo } from "@/lib/clock";
import { cn } from "@/lib/cn";
import type { Chat } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { Frame, Quiet } from "./bits";

const RECENT = 8;
const rank = (c: Chat) => (c.status === "waiting" ? 0 : c.status === "running" ? 1 : 2);

export function ChatsWidget() {
  const now = useMinute();
  const chats = useChats((s) => s.chats);
  const active = useChats((s) => s.activeChatId);
  const list = [...chats].sort((a, b) => rank(a) - rank(b) || b.updatedAt - a.updatedAt);
  const shown = list.slice(0, Math.max(RECENT, list.filter((c) => rank(c) < 2).length));
  if (shown.length === 0)
    return (
      <Frame>
        <Quiet>No chats yet.</Quiet>
      </Frame>
    );
  return (
    <Frame className="px-2">
      <ul>
        {shown.map((c) => (
          <li key={c.id}>
            <button
              type="button"
              aria-current={c.id === active || undefined}
              onClick={() => useChats.getState().selectChat(c.id)}
              className={cn(
                "flex h-7 w-full items-center gap-2.5 rounded-[5px] px-1.5 text-left text-ui transition-colors hover:bg-glass-2",
                c.id === active ? "text-fg" : "text-fg-2",
              )}
            >
              <span
                className={cn(
                  "size-2 shrink-0 rounded-[2px]",
                  c.status === "waiting" && "bg-amber",
                  c.status === "running" && "animate-breathe bg-iris",
                  rank(c) === 2 && "bg-line-3",
                )}
              />
              <span className="min-w-0 flex-1 truncate">{c.title}</span>
              {c.status === "waiting" ? (
                <span className="shrink-0 text-2xs text-amber">Needs you</span>
              ) : c.status === "running" ? (
                <RunClock chatId={c.id} className="shrink-0 text-2xs text-fg-3" />
              ) : (
                <span className="shrink-0 text-2xs text-fg-4">{timeAgo(c.updatedAt, now)}</span>
              )}
            </button>
          </li>
        ))}
      </ul>
    </Frame>
  );
}
