import { Clock } from "lucide-react";
import { Button } from "@/components/ui/button";
import type { Chat } from "@/lib/types";
import { goOn, laterLabel, useLater } from "@/stores/later";

export function LaterBar({ chat }: { chat: Chat }) {
  const at = useLater((s) => s.at[chat.id]);
  if (!at) return null;
  return (
    <section
      aria-label="Goes on later"
      className="flex items-center gap-1 border-b border-line py-1.5 pr-1.5 pl-3.5"
    >
      <Clock className="mr-1.5 size-4 shrink-0 text-iris" strokeWidth={1.8} />
      <p className="min-w-0 flex-1 truncate text-ui text-fg-2">
        Goes on by itself {laterLabel(at)}
      </p>
      <Button size="xs" onClick={() => void goOn(chat.id)}>
        Now
      </Button>
      <Button size="xs" onClick={() => useLater.getState().cancel(chat.id)}>
        Don't continue
      </Button>
    </section>
  );
}
