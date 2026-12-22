import { Brain } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { cn } from "@/lib/cn";
import type { MemoryAction, MemoryScope } from "@/lib/types";
import { useMemories } from "@/stores/memories";

const VERB: Record<MemoryAction, string> = {
  saved: "Remembered",
  updated: "Updated memory",
  deleted: "Forgot",
};

export function MemoryChip({
  id,
  content,
  scope,
  projectId,
  action = "saved",
}: {
  id?: string;
  content: string;
  scope: MemoryScope;
  projectId?: string;
  action?: MemoryAction;
}) {
  const live = useMemories((s) => (id ? s.memories.find((m) => m.id === id) : undefined));
  const loaded = useMemories((s) => s.loaded);
  const { update, remove, create } = useMemories.getState();
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState("");
  const [restored, setRestored] = useState(false);
  const input = useRef<HTMLInputElement>(null);

  const gone = action !== "deleted" && loaded && !!id && !live;
  const text = live?.content ?? content;
  const where = scope === "project" ? "this project" : "you";

  useEffect(() => {
    if (editing) input.current?.select();
  }, [editing]);

  const save = () => {
    const value = draft.trim();
    if (live && value && value !== live.content) void update({ ...live, content: value });
    setEditing(false);
  };

  return (
    <div className="group/mem -ml-7 flex min-h-[26px] w-[calc(100%+28px)] items-center gap-2 text-ui">
      <span className="grid size-5 shrink-0 place-items-center text-fg-4">
        <Brain className="size-3.5" strokeWidth={1.8} />
      </span>
      <span className={cn("shrink-0", gone ? "text-fg-4" : "text-fg-3")}>
        {gone ? "Undone" : restored ? "Restored" : VERB[action]}
        {action === "saved" && !gone && <span className="text-fg-4"> for {where}</span>}
      </span>
      {editing ? (
        <input
          ref={input}
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onBlur={save}
          onKeyDown={(e) => {
            if (e.key === "Enter") save();
            if (e.key === "Escape") {
              e.stopPropagation();
              setEditing(false);
            }
          }}
          className="h-6 min-w-0 flex-1 rounded-[4px] bg-surface-3 px-2 text-fg shadow-[inset_0_0_0_1px_var(--iris)] outline-none"
        />
      ) : (
        <span
          className={cn(
            "min-w-0 flex-1 truncate",
            gone || (action === "deleted" && !restored)
              ? "text-fg-4 line-through decoration-fg-4/60"
              : "text-fg-2",
          )}
          title={text}
        >
          {text}
        </span>
      )}
      {!editing && (
        <span className="flex shrink-0 items-center opacity-60 transition-opacity group-hover/mem:opacity-100">
          {live && action !== "deleted" && (
            <ChipButton
              onClick={() => {
                setDraft(live.content);
                setEditing(true);
              }}
            >
              Edit
            </ChipButton>
          )}
          {live && action !== "deleted" && (
            <ChipButton onClick={() => remove(live.id)}>Undo</ChipButton>
          )}
          {action === "deleted" && !restored && (
            <ChipButton
              onClick={() => {
                setRestored(true);
                void create({ content, scope, projectId });
              }}
            >
              Undo
            </ChipButton>
          )}
        </span>
      )}
    </div>
  );
}

function ChipButton({ onClick, children }: { onClick: () => void; children: React.ReactNode }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="h-6 rounded-[4px] px-2 text-2xs text-fg-3 transition-colors hover:bg-glass-2 hover:text-fg"
    >
      {children}
    </button>
  );
}
