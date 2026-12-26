import { Check, Loader2 } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/cn";
import { errorMessage, ipc } from "@/lib/ipc";
import type { ToolCall } from "@/lib/types";
import { Markdown } from "./Markdown";

export const planText = (call: ToolCall) =>
  typeof call.input.plan === "string" ? call.input.plan.trim() : "";

const isLong = (text: string) => text.length > 1600 || text.split("\n").length > 24;

export function PlanActions({ call }: { call: ToolCall }) {
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  const decide = async (decision: Parameters<typeof ipc.resolveApproval>[1]) => {
    if (busy) return;
    setBusy(true);
    try {
      await ipc.resolveApproval(call.id, decision);
    } catch (e) {
      toast.error(errorMessage(e));
      setBusy(false);
    }
  };
  if (note !== null)
    return (
      <form
        className="flex items-center gap-1.5"
        onSubmit={(e) => {
          e.preventDefault();
          void decide({ kind: "deny", note: note.trim() || undefined });
        }}
      >
        <input
          autoFocus
          value={note}
          disabled={busy}
          onChange={(e) => setNote(e.target.value)}
          onKeyDown={(e) => {
            if (e.key !== "Escape") return;
            e.preventDefault();
            e.stopPropagation();
            setNote(null);
          }}
          aria-label="What should change in the plan"
          placeholder="What should change?"
          className="well h-8 min-w-0 flex-1 rounded-ctl px-2.5 text-ui text-fg outline-none placeholder:text-fg-4 focus:shadow-[inset_0_0_0_1px_var(--iris)]"
        />
        <Button type="submit" variant="primary" size="sm" disabled={busy}>
          Send
        </Button>
        <Button variant="ghost" size="sm" disabled={busy} onClick={() => setNote(null)}>
          Cancel
        </Button>
      </form>
    );
  return (
    <div className="flex flex-wrap items-center gap-1.5">
      <Button
        variant="primary"
        size="sm"
        disabled={busy}
        onClick={() => void decide({ kind: "approve" })}
      >
        {busy && <Loader2 className="animate-spin" />}
        Build it
      </Button>
      <Button variant="secondary" size="sm" disabled={busy} onClick={() => setNote("")}>
        Change the plan
      </Button>
    </div>
  );
}

export function NativePlan({ call }: { call: ToolCall }) {
  const text = planText(call);
  const waits = call.status === "pending_approval";
  const approved = call.meta?.kind === "plan" && call.meta.status === "approved";
  const long = isLong(text);
  const [open, setOpen] = useState(false);
  const short = long && !open && !waits;
  return (
    <section
      aria-label="Plan"
      className={cn(
        "relative -mx-3.5 my-2 overflow-hidden rounded-card bg-surface-2",
        waits && "shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--amber)_55%,transparent)]",
      )}
    >
      <div className="flex items-center gap-2 px-3.5 pt-3">
        <span className="text-[15px] font-semibold text-fg">Plan</span>
        {approved && (
          <span className="flex items-center gap-1 text-2xs text-mint">
            <Check className="size-3" strokeWidth={2.6} /> Approved
          </span>
        )}
        {call.status === "denied" && <span className="text-2xs text-fg-4">Sent back</span>}
      </div>
      <div
        className={cn(
          "px-3.5 pt-2 pb-3",
          waits && "max-h-[56vh] overflow-y-auto",
          short &&
            "max-h-[220px] overflow-hidden [mask-image:linear-gradient(180deg,#000_70%,transparent)]",
        )}
      >
        {text ? (
          <Markdown text={text} />
        ) : (
          <p className="text-ui text-fg-3">The agent didn't write its plan down.</p>
        )}
      </div>
      {long && !waits && (
        <button
          type="button"
          aria-expanded={open}
          onClick={() => setOpen((o) => !o)}
          className="px-3.5 pb-3 text-2xs text-fg-3 transition-colors hover:text-fg"
        >
          {open ? "Show less" : "Show all"}
        </button>
      )}
      {call.status === "denied" && call.error && (
        <p className="selectable border-t border-line px-3.5 py-2.5 text-ui whitespace-pre-wrap text-fg-2">
          {call.error}
        </p>
      )}
      {waits && (
        <div className="border-t border-line px-3.5 py-2.5">
          <PlanActions call={call} />
        </div>
      )}
    </section>
  );
}
