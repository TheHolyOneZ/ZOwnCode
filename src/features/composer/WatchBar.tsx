import { Button } from "@/components/ui/button";
import { Tip } from "@/components/ui/tooltip";
import type { Chat } from "@/lib/types";
import { useChats } from "@/stores/chats";

export function WatchBar({ chat }: { chat: Chat }) {
  const tasks = useChats((s) => s.watching[chat.id]);
  if (!tasks?.length || chat.status === "running" || chat.status === "waiting") return null;
  const [first, ...more] = tasks;
  const native = chat.mode === "native";
  return (
    <section
      aria-label="Watching a background task"
      className="flex items-center gap-1 border-b border-line py-1.5 pr-1.5 pl-3.5"
    >
      <span className="mr-2 grid size-3.5 shrink-0 place-items-center">
        <span className="size-2 animate-breathe rounded-[2px] bg-iris" />
      </span>
      <p className="min-w-0 flex-1 truncate text-ui text-fg-2" title={tasks.join("\n")}>
        Watching <span className="text-fg">{first}</span>
        {more.length > 0 && ` and ${more.length} more`}
        <span className="text-fg-4">. Goes on by itself when it ends</span>
      </p>
      <Tip
        side="top"
        label={
          native
            ? "Also ends what is running in the background"
            : "The command keeps running in its terminal"
        }
      >
        <Button size="xs" onClick={() => useChats.getState().stopWatching(chat.id)}>
          Stop watching
        </Button>
      </Tip>
    </section>
  );
}
