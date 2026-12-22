import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { cn } from "@/lib/cn";
import { fitWindow, parseWindow, smallestWindow, windowSteps } from "@/lib/contextWindow";
import { compactNumber, formatContext } from "@/lib/format";
import { errorMessage, ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { Chat, ContextKind, ContextReport, ModelInfo } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { compactNow, useOpenRequest } from "./commands";

const NAME: Record<ContextKind, string> = {
  instructions: "ZOwnCode's instructions",
  tools: "Built-in tools",
  servers: "Tools from MCP servers",
  rules: "Project instructions",
  skills: "Skill list",
  memories: "Memories",
  summary: "Summary of earlier messages",
  messages: "Messages",
  thinking: "Thinking",
  files: "Attached files and images",
  results: "Tool calls and their results",
};

export async function saveWindow(model: ModelInfo, window: number | undefined) {
  const custom = { ...model.custom, contextWindow: window };
  const kept = Object.values(custom).some((v) => v !== undefined) ? custom : null;
  const { models, setModels } = useChats.getState();
  try {
    setModels(
      inTauri
        ? await ipc.setModelOverride(model.providerId, model.modelId, kept)
        : models.map((m) =>
            m.providerId === model.providerId && m.modelId === model.modelId
              ? { ...m, contextWindow: window ?? m.contextWindow, custom: kept ?? undefined }
              : m,
          ),
    );
  } catch (e) {
    toast.error(errorMessage(e));
  }
}

function useReport(open: boolean, chat: Chat | undefined, model: ModelInfo, used?: number) {
  const [report, setReport] = useState<ContextReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  const seq = useRef(0);
  const summary = chat?.summaryUpto;
  const window = model.contextWindow;

  // biome-ignore lint/correctness/useExhaustiveDependencies: counted again when any of these change
  useEffect(() => {
    if (!open || !inTauri) return;
    const id = ++seq.current;
    const { projectIds, model: ref, effort, approvalMode, mode } = useChats.getState().draft;
    if (!chat && !ref) return;
    ipc
      .contextReport(
        chat?.id,
        chat || !ref ? undefined : { projectIds, model: ref, effort, approvalMode, mode },
      )
      .then((r) => {
        if (id !== seq.current) return;
        setReport(r);
        setError(null);
      })
      .catch((e) => id === seq.current && setError(errorMessage(e)));
  }, [open, chat?.id, chat?.mode, chat?.status, model.modelId, window, used, summary]);

  return { report, error };
}

export function ContextControl({
  chat,
  model,
  used,
  busy,
}: {
  chat?: Chat;
  model: ModelInfo;
  used?: number;
  busy: boolean;
}) {
  const [open, setOpen] = useState(false);
  useOpenRequest("context", () => setOpen(true));
  const { report, error } = useReport(open, chat, model, used);
  const total = model.contextWindow;
  const share = Math.min(1, (used ?? 0) / total);
  const label = used
    ? `${compactNumber(used)} of ${formatContext(total)} tokens in context`
    : `Context: ${formatContext(total)} tokens`;

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <button
          type="button"
          title={label}
          aria-label={label}
          className="mr-0.5 grid size-7 place-items-center rounded-ctl transition-colors hover:bg-glass-2 data-[state=open]:bg-glass-2"
        >
          <span
            aria-hidden
            className="size-3.5 rounded-full [mask:radial-gradient(circle,transparent_3.5px,#000_4px)]"
            style={{
              background: `conic-gradient(${share > 0.8 ? "var(--amber)" : "var(--fg-2)"} ${share}turn, var(--line-3) 0)`,
            }}
          />
        </button>
      </PopoverTrigger>
      <PopoverContent align="end" className="w-[372px] gap-4 p-4">
        <Filled report={report} used={used} total={total} error={error} model={model} />
        {report && report.groups.length > 0 && <Rows report={report} />}
        {report && report.largest.length > 0 && <Largest report={report} />}
        {model.providerKind !== "acp" && <WindowSize model={model} />}
        {chat && report?.canCompact && (
          <div className="flex items-center justify-between gap-3 border-t border-line pt-3">
            <p className="text-2xs text-fg-3">Swap earlier messages for a short summary.</p>
            <Button
              size="sm"
              disabled={busy}
              onClick={() => {
                compactNow(chat.id);
                setOpen(false);
              }}
            >
              Summarize now
            </Button>
          </div>
        )}
      </PopoverContent>
    </Popover>
  );
}

function Filled({
  report,
  used,
  total,
  error,
  model,
}: {
  report: ContextReport | null;
  used?: number;
  total: number;
  error: string | null;
  model: ModelInfo;
}) {
  const now = report?.used || used || 0;
  const share = Math.min(1, now / total);
  const at = report?.compactsAt;
  const self = report && report.groups.length === 0;
  return (
    <div>
      <div className="flex items-baseline justify-between gap-3">
        <h3 className="text-ui font-medium text-fg">Context</h3>
        <span className="text-2xs text-fg-3 tabular-nums">
          {now > 0 || report ? (
            <>
              <span className="text-fg">{compactNumber(now)}</span> of {formatContext(total)} tokens
            </>
          ) : (
            "Counting…"
          )}
        </span>
      </div>
      <div className="relative mt-2.5 h-1.5 rounded-full bg-glass-2">
        <span
          className={cn(
            "absolute inset-y-0 left-0 rounded-full transition-[width] duration-300 ease-[var(--ease-out-quint)]",
            at && now > at * 0.9 ? "bg-amber" : "bg-iris",
          )}
          style={{ width: `${Math.max(share * 100, now ? 1.5 : 0)}%` }}
        />
        {!!at && (
          <span
            className="absolute -inset-y-1 w-px bg-fg-3"
            style={{ left: `${(at / total) * 100}%` }}
          />
        )}
      </div>
      <p className="mt-2 text-2xs leading-relaxed text-fg-3">
        {error
          ? error
          : self
            ? `${model.providerKind === "claude_code" ? "Claude Code" : model.providerKind === "codex" ? "Codex" : "This agent"} runs this chat itself and decides what stays in its context.`
            : at
              ? `At ${compactNumber(at)}, earlier messages are replaced by a summary.`
              : "Everything the model reads before it answers."}
      </p>
    </div>
  );
}

function Rows({ report }: { report: ContextReport }) {
  const most = Math.max(...report.groups.map((g) => g.tokens), 1);
  return (
    <ul className="flex flex-col gap-1.5">
      {[...report.groups]
        .sort((a, b) => b.tokens - a.tokens)
        .map((g) => (
          <li key={g.kind} className="grid grid-cols-[1fr_88px_44px] items-center gap-3">
            <span className="truncate text-2xs text-fg-2">{NAME[g.kind]}</span>
            <span className="h-1 rounded-full bg-glass">
              <span
                className="block h-full rounded-full bg-fg-3"
                style={{ width: `${Math.max(2, (g.tokens / most) * 100)}%` }}
              />
            </span>
            <span className="text-right text-2xs text-fg-3 tabular-nums">
              {compactNumber(g.tokens)}
            </span>
          </li>
        ))}
    </ul>
  );
}

function Largest({ report }: { report: ContextReport }) {
  return (
    <div className="border-t border-line pt-3">
      <h4 className="mb-1.5 text-2xs text-fg-3">Largest single pieces</h4>
      <ul className="flex flex-col gap-1">
        {report.largest.map((item, i) => (
          <li key={i} className="flex items-baseline gap-2 text-2xs">
            <span className="shrink-0 text-fg-2">{item.label.replaceAll("_", " ")}</span>
            <span className="min-w-0 flex-1 truncate font-mono text-[11px] text-fg-4">
              {item.detail}
            </span>
            <span className="text-fg-3 tabular-nums">{compactNumber(item.tokens)}</span>
          </li>
        ))}
      </ul>
    </div>
  );
}

function hint(model: ModelInfo): string {
  switch (model.providerKind) {
    case "claude_code":
    case "codex":
      return "A smaller limit uses up less of your plan. A bigger one remembers more of a long chat.";
    case "ollama":
    case "local":
      return "A bigger limit takes more graphics memory. If replies get slow, choose a smaller one.";
    default:
      return "A smaller limit costs less per message. A bigger one remembers more of a long chat.";
  }
}

export function WindowSize({ model, bare }: { model: ModelInfo; bare?: boolean }) {
  const [text, setText] = useState("");
  const [bad, setBad] = useState(false);
  const custom = model.custom?.contextWindow;
  const steps = windowSteps(model);
  const apply = () => {
    if (!text.trim()) return;
    const wanted = parseWindow(text);
    setBad(wanted === null);
    if (wanted === null) return;
    void saveWindow(model, fitWindow(model, wanted));
    setText("");
  };
  return (
    <div className={cn(!bare && "border-t border-line pt-3")}>
      <div className="mb-2 flex items-baseline justify-between gap-3">
        <h4 className="text-ui text-fg-2">Limit for {model.label}</h4>
        {custom && (
          <button
            type="button"
            onClick={() => void saveWindow(model, undefined)}
            className="shrink-0 text-2xs text-iris hover:underline"
          >
            Back to default
          </button>
        )}
      </div>
      <div role="radiogroup" aria-label="Limit" className="flex gap-1">
        {steps.map((n) => {
          const on = n === model.contextWindow;
          return (
            // biome-ignore lint/a11y/useSemanticElements: buttons styled as a radio row
            <button
              key={n}
              type="button"
              role="radio"
              aria-checked={on}
              onClick={() => !on && void saveWindow(model, n)}
              className={cn(
                "h-7 min-w-0 flex-1 rounded-[5px] text-2xs tabular-nums transition-colors",
                on
                  ? "bg-iris/16 text-fg shadow-[inset_0_0_0_1px_var(--iris)]"
                  : "bg-glass text-fg-2 hover:bg-glass-2 hover:text-fg",
              )}
            >
              {formatContext(n)}
            </button>
          );
        })}
        <input
          value={text}
          onChange={(e) => {
            setText(e.target.value);
            setBad(false);
          }}
          onBlur={apply}
          onKeyDown={(e) => {
            if (e.key !== "Enter") return;
            e.preventDefault();
            apply();
          }}
          aria-label="Another limit, for example 250k"
          placeholder={
            steps.includes(model.contextWindow) ? "250k" : formatContext(model.contextWindow)
          }
          className={cn(
            "h-7 w-[62px] shrink-0 rounded-[5px] bg-glass px-2 text-2xs text-fg tabular-nums outline-none placeholder:text-fg-4 focus:shadow-[inset_0_0_0_1px_var(--line-3)]",
            !steps.includes(model.contextWindow) &&
              "placeholder:text-fg shadow-[inset_0_0_0_1px_var(--iris)]",
          )}
        />
      </div>
      <p className={cn("mt-2 text-2xs leading-relaxed", bad ? "text-amber" : "text-fg-3")}>
        {bad
          ? `Type a number like 250k. The smallest is ${formatContext(smallestWindow(model.providerKind))}.`
          : hint(model)}
      </p>
    </div>
  );
}
