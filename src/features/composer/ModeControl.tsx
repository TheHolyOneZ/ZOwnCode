import {
  Bot,
  Compass,
  type LucideIcon,
  Map as MapIcon,
  MessageCircleQuestion,
  SquareTerminal,
} from "lucide-react";
import { useState } from "react";
import { Shortcut } from "@/components/ui/kbd";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Tip } from "@/components/ui/tooltip";
import { cn } from "@/lib/cn";
import type {
  ArchitectConfig,
  ChatMode,
  Effort,
  ModelInfo,
  ModelRef,
  ProviderKind,
} from "@/lib/types";
import { useChats } from "@/stores/chats";
import { EffortControl } from "./EffortControl";
import { ModelPicker } from "./ModelPicker";

const RANK = [
  "opus",
  "fable",
  "gpt-5",
  "o3",
  "o4",
  "gemini-3",
  "gemini-2.5-pro",
  "sonnet",
  "deepseek-r",
  "qwen3",
];

const canPlan = (m: ModelInfo) => m.providerKind !== "acp";

export function suggestPlanner(models: ModelInfo[], fallback: ModelRef): ModelRef {
  const usable = models.filter((m) => canPlan(m) && m.caps.thinking && m.caps.tools);
  for (const key of RANK) {
    const m = usable.find((x) => x.modelId.toLowerCase().includes(key));
    if (m) return { providerId: m.providerId, modelId: m.modelId };
  }
  return fallback;
}

export const MODES: ChatMode[] = ["agent", "plan", "ask", "architect", "native"];

export const runsNative = (kind?: ProviderKind) => kind === "claude_code" || kind === "codex";

export const modesFor = (kind?: ProviderKind) =>
  MODES.filter((m) => m !== "native" || runsNative(kind));

export const nextMode = (m: ChatMode, kind?: ProviderKind): ChatMode => {
  const list = modesFor(kind);
  return list[(list.indexOf(m) + 1) % list.length];
};

const LOOK: Record<
  ChatMode,
  {
    icon: LucideIcon;
    label: string;
    hint: (builder: string, kind?: ProviderKind) => string;
  }
> = {
  agent: {
    icon: Bot,
    label: "Agent",
    hint: () => "Reads, edits and runs commands to get the task done.",
  },
  plan: {
    icon: MapIcon,
    label: "Plan",
    hint: () =>
      "Looks through the code, asks about anything unclear, and proposes a plan. Nothing changes until you approve it.",
  },
  ask: {
    icon: MessageCircleQuestion,
    label: "Ask",
    hint: () =>
      "Answers questions about your code. It can read, but never changes files or runs commands.",
  },
  architect: {
    icon: Compass,
    label: "Architect",
    hint: (builder) => `A thinking model plans, you approve, then ${builder} builds it.`,
  },
  native: {
    icon: SquareTerminal,
    label: "Native",
    hint: (_, kind) =>
      kind === "codex"
        ? "Runs Codex as installed, with its own tools and settings. It can't stop to ask here, so Ask first keeps it read-only."
        : "Runs Claude Code as installed, with its own tools, skills, MCP servers and settings. You still approve edits and commands here.",
  },
};

export const MODE_PLACEHOLDER: Record<ChatMode, string> = {
  agent: "Ask anything. Type @ to mention a file, / for commands",
  plan: "Describe what you want. It gets planned with you before anything changes",
  ask: "Ask about your code. Nothing will be changed",
  architect: "Describe the change to plan and build",
  native: "Ask anything. It runs with the CLI's own tools and settings",
};

export function ModeControl({
  mode,
  config,
  builder,
  onChange,
}: {
  mode: ChatMode;
  config?: ArchitectConfig;
  builder: ModelRef;
  onChange: (patch: { mode?: ChatMode; architectConfig?: ArchitectConfig }) => void;
}) {
  const models = useChats((s) => s.models);
  const [open, setOpen] = useState(false);
  const planner = config?.planner ?? suggestPlanner(models, builder);
  const plannerEffort: Effort = config?.plannerEffort ?? "high";
  const plannerInfo = models.find(
    (m) => m.providerId === planner.providerId && m.modelId === planner.modelId,
  );
  const builderInfo = models.find(
    (m) => m.providerId === builder.providerId && m.modelId === builder.modelId,
  );
  const builderLabel = builderInfo?.label ?? "the chat's model";
  const kind = builderInfo?.providerKind;
  const set = (p: Partial<ArchitectConfig>) =>
    onChange({ architectConfig: { planner, plannerEffort, ...p } });
  const current = LOOK[mode];
  const Icon = current.icon;

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <Tip label={`${current.label} mode`} keys={["Shift", "Tab"]} side="top">
        <PopoverTrigger asChild>
          <button
            type="button"
            aria-label={`Mode: ${current.label}`}
            className={cn(
              "flex h-7 shrink-0 items-center gap-1.5 rounded-ctl px-2 text-ui transition-colors data-[state=open]:bg-glass-2",
              mode === "agent"
                ? "text-fg-3 hover:bg-glass-2 hover:text-fg"
                : "bg-glass-2 text-fg hover:bg-[var(--line-2)]",
            )}
          >
            <Icon className="size-3.5" strokeWidth={1.8} />
            {mode !== "agent" && <span className="hidden @[430px]:inline">{current.label}</span>}
          </button>
        </PopoverTrigger>
      </Tip>
      <PopoverContent side="top" align="start" className="w-[330px] p-1.5">
        <div role="radiogroup" aria-label="Mode" className="flex flex-col gap-px">
          {modesFor(kind).map((m) => {
            const l = LOOK[m];
            const MIcon = l.icon;
            const on = m === mode;
            return (
              // biome-ignore lint/a11y/useSemanticElements: rich rows styled as a radio list
              <button
                key={m}
                type="button"
                role="radio"
                aria-checked={on}
                onClick={() => {
                  onChange({ mode: m });
                  if (m !== "architect") setOpen(false);
                }}
                className={cn(
                  "flex items-start gap-3 rounded-ctl px-2.5 py-2 text-left transition-colors",
                  on ? "bg-glass-2" : "hover:bg-glass",
                )}
              >
                <MIcon
                  className={cn("mt-0.5 size-4 shrink-0", on ? "text-iris" : "text-fg-3")}
                  strokeWidth={1.8}
                />
                <span className="min-w-0">
                  <span className={cn("block text-ui", on ? "text-fg" : "text-fg-2")}>
                    {l.label}
                  </span>
                  <span className="mt-0.5 block text-2xs leading-relaxed text-fg-3">
                    {l.hint(builderLabel, kind)}
                  </span>
                </span>
              </button>
            );
          })}
        </div>
        {mode === "architect" && (
          <div className="mx-1.5 mt-1.5 flex flex-col gap-2 border-t border-line px-1.5 pt-3 pb-1.5">
            <div className="flex items-center justify-between gap-2">
              <span className="text-2xs text-fg-3">Plans with</span>
              <ModelPicker value={planner} only={canPlan} onChange={(m) => set({ planner: m })} />
            </div>
            {plannerInfo?.caps.thinking && (
              <div className="flex items-center justify-between gap-2">
                <span className="text-2xs text-fg-3">Thinking</span>
                <EffortControl
                  value={plannerEffort}
                  allowed={plannerInfo.efforts}
                  onChange={(e) => set({ plannerEffort: e })}
                />
              </div>
            )}
          </div>
        )}
        <div className="mx-1.5 mt-1.5 flex items-center justify-between border-t border-line px-1.5 pt-2 pb-1 text-2xs text-fg-4">
          Switch modes while typing
          <Shortcut keys={["Shift", "Tab"]} />
        </div>
      </PopoverContent>
    </Popover>
  );
}
