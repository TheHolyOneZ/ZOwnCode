import { Columns2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import { useChats } from "@/stores/chats";
import { compareOf, openCompare } from "@/stores/compare";
import { useUi } from "@/stores/ui";

export function Beside({ chatId }: { chatId: string }) {
  const compare = useUi((s) => compareOf(s.compares, chatId));
  const others = useChats((s) =>
    s.chats
      .filter((c) => c.id !== chatId && compare?.chatIds.includes(c.id))
      .map((c) => s.models.find((m) => m.modelId === c.model.modelId)?.label ?? c.model.modelId)
      .join(" and "),
  );
  if (!compare || !others) return null;
  return (
    <div className="flex items-center gap-2 border-b border-line py-1 pr-1.5 pl-3.5 text-ui text-fg-3">
      <Columns2 className="size-3.5 shrink-0 text-iris" strokeWidth={1.8} />
      <span className="min-w-0 flex-1 truncate">{others} works on the same task</span>
      <Button size="sm" onClick={() => openCompare(compare.id)}>
        Side by side
      </Button>
    </div>
  );
}
