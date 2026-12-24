import { CornerDownRight, Pencil, X } from "lucide-react";
import { Tip } from "@/components/ui/tooltip";
import type { Chat } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { type Queued, useDrafts } from "@/stores/drafts";
import { useRun } from "@/stores/workflows";

const NONE: Queued[] = [];

function extras(q: Queued): string {
  const n = q.images.length + q.files.length;
  return n > 0 ? `${n} ${n === 1 ? "attachment" : "attachments"}` : "";
}

export function Queue({ chat, onEdit }: { chat: Chat; onEdit: (id: string) => void }) {
  const list = useDrafts((s) => s.queue[chat.id] ?? NONE);
  const held = useDrafts((s) => !!s.held[chat.id]);
  const run = useRun(chat.id);
  if (list.length === 0) return null;
  const busy = chat.status === "running" || chat.status === "waiting";
  const inWorkflow = busy && run?.status === "running";
  const { sendQueued, setLate, unqueue } = useChats.getState();
  const waits = (q: Queued) => inWorkflow || !!q.late || !!q.create;
  const soon = list.some((q) => !waits(q));
  const small =
    "h-6 shrink-0 rounded-[4px] px-1.5 text-2xs text-fg-3 transition-colors hover:bg-glass-2 hover:text-fg";
  return (
    <section
      aria-label="Messages waiting to be sent"
      className="border-b border-line px-1.5 py-1.5"
    >
      <p className="px-2 pb-0.5 text-2xs text-fg-4">
        {busy && !held
          ? soon
            ? "Goes in after the current step"
            : "Goes out when this is done"
          : list.length === 1
            ? "This message was not sent yet"
            : "These messages were not sent yet"}
      </p>
      <ul>
        {list.map((q) => (
          <li
            key={q.id}
            className="group/q flex h-7 items-center gap-2 rounded-ctl pr-0.5 pl-2 text-ui hover:bg-glass"
          >
            <CornerDownRight className="size-3.5 shrink-0 text-fg-4" strokeWidth={1.8} />
            <span className="min-w-0 flex-1 truncate text-fg-2" title={q.text}>
              {q.text || extras(q)}
            </span>
            {q.text && extras(q) && (
              <span className="shrink-0 text-2xs text-fg-4">{extras(q)}</span>
            )}
            {busy && !held && !inWorkflow && !q.create && (
              <Tip
                label={
                  q.late
                    ? "Waits until everything is done"
                    : "Is read as soon as the current step is over"
                }
                side="top"
              >
                <button
                  type="button"
                  onClick={() => setLate(chat.id, q.id, !q.late)}
                  className={small}
                >
                  {q.late ? "Send after this step" : "Wait until done"}
                </button>
              </Tip>
            )}
            {!inWorkflow && (
              <Tip
                label={busy ? "Stops what is running and sends this" : "Send this message"}
                side="top"
              >
                <button
                  type="button"
                  onClick={() => void sendQueued(chat.id, q.id)}
                  className={small}
                >
                  {busy ? "Stop and send" : "Send"}
                </button>
              </Tip>
            )}
            <button
              type="button"
              aria-label="Edit this message"
              onClick={() => onEdit(q.id)}
              className="grid size-6 shrink-0 place-items-center rounded-[4px] text-fg-4 transition-colors hover:bg-glass-2 hover:text-fg"
            >
              <Pencil className="size-3.5" strokeWidth={1.8} />
            </button>
            <button
              type="button"
              aria-label="Remove this message"
              onClick={() => unqueue(chat.id, q.id)}
              className="grid size-6 shrink-0 place-items-center rounded-[4px] text-fg-4 transition-colors hover:bg-glass-2 hover:text-fg"
            >
              <X className="size-3.5" strokeWidth={1.8} />
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}
