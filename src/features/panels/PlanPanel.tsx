import { Check, ListChecks } from "lucide-react";
import { useMemo } from "react";
import { lastPlan, lastTodos, readPlan } from "@/lib/todos";
import type { ToolCall } from "@/lib/types";
import { useActiveChat, useChats } from "@/stores/chats";
import { Markdown } from "../chat/parts/Markdown";
import { PlanActions, planText } from "../chat/parts/NativePlan";
import { TodoList } from "../chat/parts/TodoCard";
import { Placeholder } from "./bits";

export function PlanPanel() {
  const chat = useActiveChat();
  const items = useChats((s) => lastTodos(chat ? s.messages[chat.id] : undefined));
  const call = useChats((s) => lastPlan(chat ? s.messages[chat.id] : undefined));
  const working = chat?.status === "running" || chat?.status === "waiting";
  const todos = items && items.length > 0 ? items : undefined;

  if (!todos && !call)
    return (
      <Placeholder
        icon={ListChecks}
        text="When the agent works through several steps, its plan shows up here."
      />
    );
  const waits = call?.status === "pending_approval";
  const steps = todos && (
    <div className="p-1.5">
      <TodoList items={todos} working={working} />
    </div>
  );
  return (
    <div className="flex flex-col gap-3">
      {!waits && steps}
      {call && (
        <div className={todos && !waits ? "border-t border-line pt-3" : undefined}>
          <Plan call={call} />
        </div>
      )}
      {waits && steps && <div className="border-t border-line pt-3">{steps}</div>}
    </div>
  );
}

function Plan({ call }: { call: ToolCall }) {
  const steps = useMemo(() => readPlan(call.input), [call.input]);
  if (call.name === "native_plan") {
    const approved = call.meta?.kind === "plan" && call.meta.status === "approved";
    return (
      <div className="selectable flex flex-col gap-3 p-1.5 text-ui [&_.prose-chat]:text-ui">
        {call.status === "pending_approval" && <PlanActions call={call} />}
        {approved && (
          <span className="flex items-center gap-1 text-2xs text-mint">
            <Check className="size-3" strokeWidth={2.6} /> Approved
          </span>
        )}
        <Markdown text={planText(call)} />
      </div>
    );
  }
  if (!steps) return null;
  return (
    <div className="selectable flex flex-col gap-3 p-1.5 text-ui">
      {steps.summary && (
        <div className="text-fg-2 [&_.prose-chat]:text-ui">
          <Markdown text={steps.summary} />
        </div>
      )}
      <ol className="flex flex-col gap-2">
        {steps.steps.map((step, i) => (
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
}
