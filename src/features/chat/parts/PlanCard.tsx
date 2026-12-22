import { Check, FileCode2, Loader2, Plus, X } from "lucide-react";
import { createContext, useContext, useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/cn";
import { basename } from "@/lib/format";
import { errorMessage, ipc } from "@/lib/ipc";
import type { ToolCall } from "@/lib/types";
import { useChats } from "@/stores/chats";

export const MessageCtx = createContext<{
  chatId: string;
  messageId: string;
  model?: string;
  providerId?: string;
  live?: boolean;
  last?: boolean;
  started?: boolean;
} | null>(null);

function useModelLabel(providerId?: string, modelId?: string) {
  return useChats((s) => {
    if (!modelId) return undefined;
    return (
      s.models.find((m) => m.providerId === providerId && m.modelId === modelId)?.label ?? modelId
    );
  });
}

function Inline({ text }: { text: string }) {
  const parts = text.split(/(`[^`]+`)/g);
  return (
    <>
      {parts.map((p, i) =>
        p.startsWith("`") && p.endsWith("`") && p.length > 2 ? (
          <code
            key={i}
            className="rounded-[4px] bg-glass-2 px-1 py-px font-mono text-[0.88em] text-[var(--code-ink)]"
          >
            {p.slice(1, -1)}
          </code>
        ) : (
          p
        ),
      )}
    </>
  );
}

const asList = (v: unknown): string[] =>
  Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : [];

export function PlanCard({ call }: { call: ToolCall }) {
  const msg = useContext(MessageCtx);
  const chat = useChats((s) => s.chats.find((c) => c.id === msg?.chatId));
  const planner = useModelLabel(msg?.providerId, msg?.model);
  const builder = useModelLabel(chat?.model.providerId, chat?.model.modelId);
  const approved = call.meta?.kind === "plan" && call.meta.status === "approved";
  const summary = typeof call.input.summary === "string" ? call.input.summary : "";
  const files = asList(call.input.files);
  const [steps, setSteps] = useState<string[]>(() => asList(call.input.steps));
  const [editing, setEditing] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const busyChat = chat?.status === "running" || chat?.status === "waiting";

  // biome-ignore lint/correctness/useExhaustiveDependencies: resync when the saved steps change
  useEffect(() => setSteps(asList(call.input.steps)), [JSON.stringify(call.input.steps)]);

  const build = async () => {
    if (!msg || busy) return;
    setBusy(true);
    try {
      await ipc.executePlan(msg.chatId, msg.messageId, call.id, steps);
    } catch (e) {
      toast.error(errorMessage(e));
    }
    setBusy(false);
  };

  return (
    <section
      aria-label="Plan"
      className={cn(
        "relative -mx-3.5 my-2 overflow-hidden rounded-card bg-surface-2",
        !approved && "shadow-[inset_0_0_0_1px_var(--line-3)]",
      )}
    >
      <div className="flex items-center gap-2 px-3.5 pt-3">
        <span className="text-[15px] font-semibold text-fg">Plan</span>
        {approved && (
          <span className="flex items-center gap-1 text-2xs text-mint">
            <Check className="size-3" strokeWidth={2.6} /> Approved
          </span>
        )}
        {planner && <span className="ml-auto truncate text-2xs text-fg-4">by {planner}</span>}
      </div>

      {summary && (
        <p className="selectable px-3.5 pt-1.5 text-chat text-fg-2">
          <Inline text={summary} />
        </p>
      )}

      <ol className="flex flex-col px-3.5 pt-3">
        {steps.map((step, i) => (
          <li key={i} className="group/step flex items-start gap-3">
            <span
              className={cn(
                "mt-[3px] w-4 shrink-0 text-right text-ui tabular-nums",
                approved ? "text-mint" : "text-fg-4",
              )}
            >
              {i + 1}
            </span>
            {editing === i && !approved ? (
              <StepEditor
                value={step}
                onDone={(v) => {
                  setEditing(null);
                  setSteps((s) =>
                    v === null
                      ? s
                      : v
                        ? s.map((x, j) => (j === i ? v : x))
                        : s.filter((_, j) => j !== i),
                  );
                }}
              />
            ) : (
              <button
                type="button"
                disabled={approved}
                onClick={() => setEditing(i)}
                className="-ml-1 min-w-0 flex-1 rounded-[4px] px-1 py-0.5 text-left text-[14px] leading-[1.55] text-fg transition-colors enabled:hover:bg-glass-2 disabled:cursor-text"
              >
                <Inline text={step} />
              </button>
            )}
            {!approved && editing !== i && (
              <button
                type="button"
                aria-label={`Remove step ${i + 1}`}
                onClick={() => setSteps((s) => s.filter((_, j) => j !== i))}
                className="mt-0.5 grid size-6 shrink-0 place-items-center rounded-[6px] text-fg-4 opacity-0 transition-opacity group-hover/step:opacity-100 hover:bg-glass-2 hover:text-rose"
              >
                <X className="size-3.5" />
              </button>
            )}
          </li>
        ))}
      </ol>
      {!approved && (
        <button
          type="button"
          onClick={() => {
            setSteps((s) => [...s, ""]);
            setEditing(steps.length);
          }}
          className="mx-3.5 mt-0.5 flex h-7 items-center gap-3 text-ui text-fg-3 transition-colors hover:text-fg"
        >
          <span className="flex w-4 justify-end">
            <Plus className="size-3.5" />
          </span>
          Add a step
        </button>
      )}

      {files.length > 0 && (
        <div className="flex flex-wrap items-center gap-1 px-3.5 pt-3 text-2xs text-fg-4">
          <span className="mr-0.5">Touches</span>
          {files.slice(0, 8).map((f) => (
            <span
              key={f}
              title={f}
              className="flex h-[22px] items-center gap-1.5 rounded-[4px] bg-glass-2 px-2 font-mono text-[11px] text-fg-3"
            >
              <FileCode2 className="size-3 text-fg-4" />
              {basename(f)}
            </span>
          ))}
          {files.length > 8 && <span>and {files.length - 8} more</span>}
        </div>
      )}

      <div className="mt-3 flex items-center gap-3 border-t border-line px-3.5 py-2.5">
        {approved ? (
          <span className="text-ui text-fg-3">
            {builder ? `Built with ${builder}` : "Approved"}
          </span>
        ) : (
          <>
            <Button
              variant="primary"
              size="sm"
              disabled={busy || busyChat || steps.length === 0}
              onClick={build}
            >
              {busy && <Loader2 className="animate-spin" />}
              Build it
            </Button>
            {builder && <span className="truncate text-ui text-fg-4">with {builder}</span>}
            <span className="ml-auto hidden shrink-0 text-2xs text-fg-4 sm:block">
              Or reply to change the plan
            </span>
          </>
        )}
      </div>
    </section>
  );
}

function StepEditor({ value, onDone }: { value: string; onDone: (v: string | null) => void }) {
  const [text, setText] = useState(value);
  const ta = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    const el = ta.current;
    if (!el) return;
    el.focus();
    el.setSelectionRange(el.value.length, el.value.length);
  }, []);
  // biome-ignore lint/correctness/useExhaustiveDependencies: re-measure when the text changes
  useEffect(() => {
    const el = ta.current;
    if (!el) return;
    el.style.height = "0px";
    el.style.height = `${el.scrollHeight}px`;
  }, [text]);
  return (
    <textarea
      ref={ta}
      rows={1}
      value={text}
      onChange={(e) => setText(e.target.value)}
      onBlur={() => onDone(text.trim())}
      onKeyDown={(e) => {
        if (e.key === "Enter" && !e.shiftKey) {
          e.preventDefault();
          onDone(text.trim());
        } else if (e.key === "Escape") {
          e.preventDefault();
          e.stopPropagation();
          onDone(value ? null : "");
        }
      }}
      placeholder="Describe the step"
      className="-ml-1 min-w-0 flex-1 resize-none rounded-[4px] bg-surface-3 px-1 py-0.5 text-[14px] leading-[1.55] text-fg shadow-[inset_0_0_0_1px_var(--iris)] outline-none placeholder:text-fg-4"
    />
  );
}
