import { useSeconds } from "@/hooks/useSeconds";
import { clock, turnOf } from "@/lib/clock";
import { cn } from "@/lib/cn";
import { useChats } from "@/stores/chats";

export interface Running {
  live: boolean;
  waiting: boolean;
  seconds: number;
  known: boolean;
}

export function useRunning(chatId: string | undefined): Running {
  const status = useChats((s) => s.chats.find((c) => c.id === chatId)?.status);
  const live = status === "running" || status === "waiting";
  const doneMs = useChats((s) => (chatId ? turnOf(s.messages[chatId], live).doneMs : 0));
  const since = useChats((s) => (chatId ? turnOf(s.messages[chatId], live).since : undefined));
  const now = useSeconds(since === undefined ? undefined : since - doneMs);
  return {
    live,
    waiting: status === "waiting",
    seconds: since === undefined ? Math.round(doneMs / 1000) : Math.max(0, now),
    known: since !== undefined || doneMs > 0,
  };
}

export function RunClock({ chatId, className }: { chatId: string; className?: string }) {
  const { live, seconds, known } = useRunning(chatId);
  if (!live || !known) return null;
  return (
    <span role="timer" aria-label="Time so far" className={cn("tabular-nums", className)}>
      {clock(seconds)}
    </span>
  );
}
