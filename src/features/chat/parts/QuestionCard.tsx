import { Check, CornerDownLeft, MessageCircleQuestion } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/cn";
import { errorMessage, ipc } from "@/lib/ipc";
import type { ToolCall } from "@/lib/types";
import { ToolRow } from "./ToolCalls";

export function QuestionCard({ call }: { call: ToolCall }) {
  const q = call.meta?.kind === "question" ? call.meta : undefined;
  if (!q) return <ToolRow call={call} />;
  if (call.status !== "pending_approval") return <Answered call={call} />;
  return <Pending callId={call.id} q={q} />;
}

type Question = Extract<NonNullable<ToolCall["meta"]>, { kind: "question" }>;

function Answered({ call }: { call: ToolCall }) {
  const q = call.meta?.kind === "question" ? call.meta : undefined;
  const stopped = call.status === "error";
  return (
    <div className="-ml-7 flex min-w-0 items-start gap-2 py-1 text-ui">
      <span className="grid size-5 shrink-0 place-items-center text-fg-4">
        <MessageCircleQuestion className="size-3.5" strokeWidth={1.8} />
      </span>
      <div className="min-w-0">
        <span className="text-fg-3">{q?.question}</span>
        <div className="mt-0.5 text-fg-2">
          {stopped ? (
            <span className="text-fg-4">Not answered</span>
          ) : q?.answer ? (
            <span className="selectable">{q.answer}</span>
          ) : (
            <span className="text-fg-4">Skipped, so the agent picked a sensible default</span>
          )}
        </div>
      </div>
    </div>
  );
}

function Pending({ callId, q }: { callId: string; q: Question }) {
  const [picked, setPicked] = useState<string[]>([]);
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const input = useRef<HTMLInputElement>(null);

  const send = async (decision: Parameters<typeof ipc.resolveApproval>[1]) => {
    if (busy) return;
    setBusy(true);
    try {
      await ipc.resolveApproval(callId, decision);
    } catch (e) {
      toast.error(errorMessage(e));
      setBusy(false);
    }
  };
  const answer = (value: string) => void send({ kind: "answer", text: value });
  const choose = (label: string) => {
    if (!q.multiple) return answer(label);
    setPicked((p) => (p.includes(label) ? p.filter((x) => x !== label) : [...p, label]));
  };
  const submit = () => {
    const parts = [...picked, text.trim()].filter(Boolean);
    if (parts.length) answer(parts.join("; "));
  };

  // biome-ignore lint/correctness/useExhaustiveDependencies: choose reads the latest state
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement | null;
      if (t?.tagName === "TEXTAREA" || t?.tagName === "INPUT") return;
      const n = Number(e.key);
      if (n >= 1 && n <= q.options.length && !e.ctrlKey && !e.metaKey && !e.altKey) {
        e.preventDefault();
        choose(q.options[n - 1].label);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [q.options, q.multiple, picked]);

  return (
    <section
      aria-label="Question from the agent"
      className="relative -mx-3.5 my-1.5 rounded-card bg-surface-2 shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--amber)_55%,transparent)]"
    >
      <p className="selectable px-3.5 pt-3 text-chat font-medium text-fg">{q.question}</p>

      {q.options.length > 0 && (
        <div className="flex flex-col gap-px px-1.5 pt-2">
          {q.options.map((o, i) => {
            const on = picked.includes(o.label);
            return (
              <button
                key={o.label}
                type="button"
                disabled={busy}
                onClick={() => choose(o.label)}
                aria-pressed={q.multiple ? on : undefined}
                className={cn(
                  "group flex items-start gap-2.5 rounded-ctl px-2 py-1.5 text-left transition-colors",
                  on ? "bg-glass-2" : "hover:bg-glass-2",
                )}
              >
                <span
                  className={cn(
                    "grid size-[18px] shrink-0 place-items-center rounded-[4px] text-[11px] tabular-nums",
                    on ? "bg-iris text-on-accent" : "bg-glass-2 text-fg-3 group-hover:text-fg",
                  )}
                >
                  {on ? <Check className="size-3" strokeWidth={3} /> : i + 1}
                </span>
                <span className="min-w-0">
                  <span className="block text-ui text-fg">{o.label}</span>
                  {o.description && (
                    <span className="mt-0.5 block text-2xs leading-relaxed text-fg-3">
                      {o.description}
                    </span>
                  )}
                </span>
              </button>
            );
          })}
        </div>
      )}

      <form
        className="flex items-center gap-2 px-3.5 pt-2 pb-3"
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
      >
        <div className="relative min-w-0 flex-1">
          <input
            ref={input}
            value={text}
            onChange={(e) => setText(e.target.value)}
            placeholder={q.options.length ? "Or write your own answer" : "Your answer"}
            aria-label="Your answer"
            className="well h-8 w-full rounded-ctl pr-8 pl-2.5 text-ui text-fg outline-none placeholder:text-fg-4 focus:shadow-[inset_0_0_0_1px_var(--iris)]"
          />
          <CornerDownLeft className="pointer-events-none absolute top-1/2 right-2.5 size-3.5 -translate-y-1/2 text-fg-4" />
        </div>
        {(q.multiple || text.trim()) && (
          <Button
            type="submit"
            variant="primary"
            size="sm"
            disabled={busy || (!text.trim() && picked.length === 0)}
          >
            Answer
          </Button>
        )}
        <button
          type="button"
          disabled={busy}
          onClick={() => void send({ kind: "deny" })}
          className="shrink-0 px-1 text-2xs text-fg-4 transition-colors hover:text-fg-2"
        >
          Skip
        </button>
      </form>
    </section>
  );
}
