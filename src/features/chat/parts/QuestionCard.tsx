import { Check, CornerDownLeft, MessageCircleQuestion } from "lucide-react";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/cn";
import { errorMessage, ipc } from "@/lib/ipc";
import { answerOf, NOTHING_PICKED, questionsOf } from "@/lib/questions";
import type { AskedQuestion, Decision, ToolCall } from "@/lib/types";
import { ToolRow } from "./ToolCalls";

export function QuestionCard({ call }: { call: ToolCall }) {
  const list = questionsOf(call);
  if (list.length === 0) return <ToolRow call={call} />;
  if (call.status !== "pending_approval") return <Answered call={call} list={list} />;
  return <Pending callId={call.id} list={list} several={call.meta?.kind === "questions"} />;
}

function Answered({ call, list }: { call: ToolCall; list: AskedQuestion[] }) {
  const stopped = call.status === "error";
  const own = call.status === "denied" ? call.output : undefined;
  return (
    <div className="-ml-7 flex min-w-0 items-start gap-2 py-1 text-ui">
      <span className="grid size-5 shrink-0 place-items-center text-fg-4">
        <MessageCircleQuestion className="size-3.5" strokeWidth={1.8} />
      </span>
      <div className="flex min-w-0 flex-col gap-1.5">
        {list.map((q) => (
          <div key={q.question}>
            <span className="text-fg-3">{q.question}</span>
            {!own && (
              <div className="mt-0.5 text-fg-2">
                {stopped ? (
                  <span className="text-fg-4">Not answered</span>
                ) : q.answer ? (
                  <span className="selectable">{q.answer}</span>
                ) : (
                  <span className="text-fg-4">Skipped, so the agent picked a sensible default</span>
                )}
              </div>
            )}
          </div>
        ))}
        {own && <p className="selectable whitespace-pre-wrap text-fg-2">{own}</p>}
      </div>
    </div>
  );
}

function Pending({
  callId,
  list,
  several,
}: {
  callId: string;
  list: AskedQuestion[];
  several: boolean;
}) {
  const [picks, setPicks] = useState(() => list.map(() => NOTHING_PICKED));
  const [busy, setBusy] = useState(false);
  const one = list.length === 1;

  const send = async (decision: Decision) => {
    if (busy) return;
    setBusy(true);
    try {
      await ipc.resolveApproval(callId, decision);
    } catch (e) {
      toast.error(errorMessage(e));
      setBusy(false);
    }
  };
  const answer = (from: typeof picks) => {
    const answers = list.map((q, i) => answerOf(q, from[i]));
    if (!answers.some(Boolean)) return;
    void send(
      several ? { kind: "answers", list: answers } : { kind: "answer", text: answers[0] ?? "" },
    );
  };
  const change = (at: number, patch: Partial<(typeof picks)[number]>) => {
    const next = picks.map((p, i) => (i === at ? { ...p, ...patch } : p));
    setPicks(next);
    return next;
  };
  const choose = (at: number, label: string) => {
    const q = list[at];
    const { labels } = picks[at];
    const on = labels.includes(label);
    if (q.multiple) {
      change(at, { labels: on ? labels.filter((x) => x !== label) : [...labels, label] });
      return;
    }
    const next = change(at, { labels: on ? [] : [label], text: "" });
    if (one) answer(next);
  };

  // biome-ignore lint/correctness/useExhaustiveDependencies: choose reads the latest state
  useEffect(() => {
    if (!one) return;
    const { options } = list[0];
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement | null;
      if (t?.tagName === "TEXTAREA" || t?.tagName === "INPUT") return;
      const n = Number(e.key);
      if (n >= 1 && n <= options.length && !e.ctrlKey && !e.metaKey && !e.altKey) {
        e.preventDefault();
        choose(0, options[n - 1].label);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [list, picks]);

  const given = list.filter((q, i) => answerOf(q, picks[i])).length;
  const button = !one || list[0].multiple || !!picks[0].text.trim();

  return (
    <section
      aria-label="Question from the agent"
      className="relative -mx-3.5 my-1.5 rounded-card bg-surface-2 shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--amber)_55%,transparent)]"
    >
      <form
        onSubmit={(e) => {
          e.preventDefault();
          answer(picks);
        }}
      >
        {list.map((q, at) => (
          <fieldset
            key={q.question}
            disabled={busy}
            className={cn("min-w-0 pb-2", at > 0 && "border-t border-line")}
          >
            <legend className="sr-only">{q.question}</legend>
            <p className="selectable px-3.5 pt-3 text-chat font-medium text-fg">{q.question}</p>
            {q.multiple && <p className="px-3.5 text-2xs text-fg-4">Pick as many as you like</p>}
            {q.options.length > 0 && (
              <div className="flex flex-col gap-px px-1.5 pt-2">
                {q.options.map((o, i) => (
                  <Choice
                    key={o.label}
                    label={o.label}
                    description={o.description}
                    mark={i + 1}
                    on={picks[at].labels.includes(o.label)}
                    stays={q.multiple || !one}
                    onPick={() => choose(at, o.label)}
                  />
                ))}
              </div>
            )}
            <div className="relative mx-3.5 mt-2">
              <input
                value={picks[at].text}
                onChange={(e) =>
                  change(at, {
                    text: e.target.value,
                    ...(q.multiple ? {} : { labels: [] }),
                  })
                }
                placeholder={q.options.length ? "Or write your own answer" : "Your answer"}
                aria-label={`Your answer to: ${q.question}`}
                className="well h-8 w-full rounded-ctl pr-8 pl-2.5 text-ui text-fg outline-none placeholder:text-fg-4 focus:shadow-[inset_0_0_0_1px_var(--iris)]"
              />
              <CornerDownLeft className="pointer-events-none absolute top-1/2 right-2.5 size-3.5 -translate-y-1/2 text-fg-4" />
            </div>
          </fieldset>
        ))}
        <div className="flex items-center gap-2 px-3.5 pt-1 pb-3">
          {button && (
            <Button type="submit" variant="primary" size="sm" disabled={busy || given === 0}>
              {given === 0 || given === list.length
                ? "Answer"
                : `Answer ${given} of ${list.length}`}
            </Button>
          )}
          <button
            type="button"
            disabled={busy}
            onClick={() => void send({ kind: "deny" })}
            className="px-1 text-2xs text-fg-4 transition-colors hover:text-fg-2"
          >
            {one ? "Skip" : "Skip all"}
          </button>
        </div>
      </form>
    </section>
  );
}

function Choice({
  label,
  description,
  mark,
  on,
  stays,
  onPick,
}: {
  label: string;
  description?: string;
  mark: number;
  on: boolean;
  stays: boolean;
  onPick: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onPick}
      aria-pressed={stays ? on : undefined}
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
        {on ? <Check className="size-3" strokeWidth={3} /> : mark}
      </span>
      <span className="min-w-0">
        <span className="block text-ui text-fg">{label}</span>
        {description && (
          <span className="mt-0.5 block text-2xs leading-relaxed text-fg-3">{description}</span>
        )}
      </span>
    </button>
  );
}
