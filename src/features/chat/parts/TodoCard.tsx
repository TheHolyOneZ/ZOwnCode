import { Check, ChevronRight, ListChecks } from "lucide-react";
import { createContext, useContext, useState } from "react";
import { cn } from "@/lib/cn";
import type { TodoItem } from "@/lib/types";
import { MessageCtx } from "./PlanCard";
import { ROW } from "./row";

export const LatestTodos = createContext<TodoItem[] | undefined>(undefined);

export function TodoList({ items, working }: { items: TodoItem[]; working: boolean }) {
  return (
    <ol className="flex flex-col gap-1.5">
      {items.map((it, i) => (
        <li key={i} className="flex items-start gap-2.5 text-ui">
          <span
            className={cn(
              "mt-[1px] grid size-4 shrink-0 place-items-center rounded-[4px] border",
              it.status === "done" && "border-transparent bg-mint/20 text-mint",
              it.status === "in_progress" && (working ? "border-iris" : "border-iris/50"),
              it.status === "pending" && "border-line-3",
            )}
          >
            {it.status === "done" && <Check className="size-2.5" strokeWidth={3.5} />}
            {it.status === "in_progress" && working && (
              <span className="size-1.5 animate-breathe rounded-[1.5px] bg-iris" />
            )}
          </span>
          <span
            className={cn(
              it.status === "done" && "text-fg-3",
              it.status === "in_progress" && (working ? "text-fg" : "text-fg-2"),
              it.status === "pending" && "text-fg-2",
            )}
          >
            {it.text}
          </span>
        </li>
      ))}
    </ol>
  );
}

export function TodoCard({ items }: { items: TodoItem[] }) {
  const working = useContext(MessageCtx)?.live ?? false;
  const latest = useContext(LatestTodos) === items;
  const done = items.filter((i) => i.status === "done").length;
  const [open, setOpen] = useState(false);
  const count = done > 0 ? `${done} of ${items.length} done` : `${items.length} steps`;

  if (latest && done < items.length)
    return (
      <div className="well -mx-3.5 my-1.5 rounded-card px-3.5 py-2.5">
        <div className="mb-2 flex items-center justify-between text-2xs text-fg-3">
          <span className="font-medium text-fg-2">Plan</span>
          <span className="tabular-nums">{count}</span>
        </div>
        <TodoList items={items} working={working} />
      </div>
    );
  return (
    <div>
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
        className={cn(ROW, "text-fg-3")}
      >
        <span className="grid size-5 shrink-0 place-items-center text-fg-4">
          <ListChecks className="size-3.5" strokeWidth={1.8} />
        </span>
        <span>Plan</span>
        <span className="text-2xs text-fg-4 tabular-nums">{count}</span>
        <ChevronRight
          className={cn(
            "size-3.5 shrink-0 text-fg-4 opacity-0 transition-transform duration-150 group-hover/row:opacity-100 group-focus-visible/row:opacity-100",
            open && "rotate-90 opacity-100",
          )}
        />
      </button>
      {open && (
        <div className="pt-1 pb-2">
          <TodoList items={items} working={false} />
        </div>
      )}
    </div>
  );
}
