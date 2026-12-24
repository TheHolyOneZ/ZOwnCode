import { ListChecks } from "lucide-react";
import { useMemo } from "react";
import { lastPlan, lastTodos, readPlan } from "@/lib/todos";
import { useActiveChat, useChats } from "@/stores/chats";
import { Markdown } from "../chat/parts/Markdown";
import { TodoList } from "../chat/parts/TodoCard";
import { Placeholder } from "./bits";

export function PlanPanel() {
  const chat = useActiveChat();
  const items = useChats((s) => lastTodos(chat ? s.messages[chat.id] : undefined));
  const input = useChats((s) => lastPlan(chat ? s.messages[chat.id] : undefined));
  const plan = useMemo(() => readPlan(input), [input]);

  if (!items || items.length === 0) {
    if (plan)
      return (
        <div className="selectable flex flex-col gap-3 p-1.5 text-ui">
          {plan.summary && (
            <div className="text-fg-2 [&_.prose-chat]:text-ui">
              <Markdown text={plan.summary} />
            </div>
          )}
          <ol className="flex flex-col gap-2">
            {plan.steps.map((step, i) => (
              <li key={i} className="flex gap-2.5">
                <span className="w-4 shrink-0 text-right text-fg-4 tabular-nums">{i + 1}</span>
                <div className="min-w-0 flex-1 text-fg [&_.prose-chat]:text-ui">
                  <Markdown text={step} />
                </div>
              </li>
            ))}
          </ol>
        </div>
      );
    return (
      <Placeholder
        icon={ListChecks}
        text="When the agent works through several steps, its plan shows up here."
      />
    );
  }
  return (
    <div className="p-1.5">
      <TodoList items={items} working={chat?.status === "running" || chat?.status === "waiting"} />
    </div>
  );
}
