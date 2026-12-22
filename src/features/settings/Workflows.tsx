import {
  ArrowDown,
  ArrowLeft,
  ArrowUp,
  ChevronDown,
  Copy,
  Loader2,
  Minus,
  Pencil,
  Plus,
  RotateCcw,
  Trash2,
} from "lucide-react";
import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { Menu, MenuContent, MenuItem, MenuTrigger } from "@/components/ui/menu";
import { LIST, ROW } from "@/components/ui/page";
import { Segmented } from "@/components/ui/segmented";
import { Switch } from "@/components/ui/switch";
import { Tip } from "@/components/ui/tooltip";
import { EffortControl } from "@/features/composer/EffortControl";
import { ModelPicker } from "@/features/composer/ModelPicker";
import { StepTrail } from "@/features/composer/WorkflowPicker";
import { cn } from "@/lib/cn";
import { ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import { EFFORTS, type Workflow, type WorkflowStep } from "@/lib/types";
import {
  copyName,
  MAX_ROUNDS,
  MAX_STEPS,
  moved,
  newStep,
  type SavedKind,
  STEP_KINDS,
  withKind,
} from "@/lib/workflows";
import { useChats, useModel } from "@/stores/chats";
import { useWorkflows } from "@/stores/workflows";
import { AREA, Header, Tag, TextField } from "./parts";

const KINDS = Object.keys(STEP_KINDS) as SavedKind[];
const BLANK: Workflow = {
  id: "",
  name: "",
  description: "",
  steps: [newStep("work"), newStep("check")],
  builtIn: false,
  edited: false,
};

export function Workflows() {
  const list = useWorkflows((s) => s.list);
  const { remove, save } = useWorkflows.getState();
  const [editing, setEditing] = useState<Workflow | null>(null);

  if (editing)
    return <Editor key={editing.id} initial={editing} onClose={() => setEditing(null)} />;

  const duplicate = (w: Workflow) =>
    void save({
      ...w,
      id: "",
      name: copyName(
        w.name,
        list.map((x) => x.name),
      ),
      steps: w.steps.map((s) => ({ ...s, id: "" })),
      builtIn: false,
      edited: false,
    });

  return (
    <>
      <Header
        title="Workflows"
        sub="Chains of steps you start from the message box. Each step can use its own model, and tests repeat until they pass."
      />
      <div className={LIST}>
        {list.map((w) => (
          <div key={w.id} className={cn(ROW, "flex items-start gap-3 py-3 pr-2.5 pl-4")}>
            <div className="min-w-0 flex-1">
              <div className="flex items-center gap-2">
                <span className="truncate text-ui font-medium text-fg">{w.name}</span>
                {w.edited && <Tag>Changed</Tag>}
              </div>
              {w.description && (
                <p className="mt-0.5 text-2xs leading-relaxed text-fg-3">{w.description}</p>
              )}
              <StepTrail workflow={w} />
            </div>
            <div className="flex items-center gap-0.5">
              <Tool label={`Edit ${w.name}`} onClick={() => setEditing(w)}>
                <Pencil />
              </Tool>
              <Tool label={`Duplicate ${w.name}`} onClick={() => duplicate(w)}>
                <Copy />
              </Tool>
              {w.builtIn ? (
                w.edited && (
                  <Tool label={`Undo changes to ${w.name}`} onClick={() => void remove(w.id)}>
                    <RotateCcw />
                  </Tool>
                )
              ) : (
                <Tool label={`Delete ${w.name}`} danger onClick={() => void remove(w.id)}>
                  <Trash2 />
                </Tool>
              )}
            </div>
          </div>
        ))}
      </div>
      <Button variant="secondary" size="sm" className="mt-3" onClick={() => setEditing(BLANK)}>
        <Plus /> New workflow
      </Button>
    </>
  );
}

function Tool({
  label,
  danger,
  disabled,
  onClick,
  children,
}: {
  label: string;
  danger?: boolean;
  disabled?: boolean;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <Tip label={label}>
      <button
        type="button"
        aria-label={label}
        disabled={disabled}
        onClick={onClick}
        className={cn(
          "grid size-6 place-items-center rounded-[5px] text-fg-4 transition-colors enabled:hover:bg-glass-2 disabled:opacity-30 [&_svg]:size-3.5",
          danger ? "enabled:hover:text-rose" : "enabled:hover:text-fg",
        )}
      >
        {children}
      </button>
    </Tip>
  );
}

type Keyed = WorkflowStep & { key: string };

const keyed = (s: WorkflowStep): Keyed => ({ ...s, key: s.id || crypto.randomUUID() });

function Editor({ initial, onClose }: { initial: Workflow; onClose: () => void }) {
  const [name, setName] = useState(initial.name);
  const [description, setDescription] = useState(initial.description);
  const [steps, setSteps] = useState<Keyed[]>(() => initial.steps.map(keyed));
  const [open, setOpen] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const change = (key: string, next: WorkflowStep) =>
    setSteps((l) => l.map((s) => (s.key === key ? { ...next, key } : s)));
  const add = (kind: SavedKind) => {
    const step = keyed(newStep(kind));
    setSteps((l) => [...l, step]);
    setOpen(step.key);
  };
  const submit = async () => {
    setBusy(true);
    const saved = await useWorkflows.getState().save({
      ...initial,
      name,
      description,
      steps: steps.map(({ key: _, ...s }) => s),
    });
    setBusy(false);
    if (saved) onClose();
  };

  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        void submit();
      }}
    >
      <button
        type="button"
        onClick={onClose}
        className="-ml-1 mb-3 flex items-center gap-1.5 rounded-[5px] px-1 text-2xs text-fg-3 hover:text-fg"
      >
        <ArrowLeft className="size-3.5" /> All workflows
      </button>
      <Header title={initial.id ? initial.name : "New workflow"} />
      <div className="grid grid-cols-[96px_1fr] items-center gap-x-4 gap-y-2.5">
        <label htmlFor="wf-name" className="text-ui text-fg-2">
          Name
        </label>
        <TextField
          id="wf-name"
          value={name}
          maxLength={60}
          autoFocus={!initial.id}
          onChange={(e) => setName(e.target.value)}
          placeholder="Build and polish"
        />
        <label htmlFor="wf-text" className="text-ui text-fg-2">
          Description
        </label>
        <TextField
          id="wf-text"
          value={description}
          maxLength={200}
          onChange={(e) => setDescription(e.target.value)}
          placeholder="What it is good for (optional)"
        />
      </div>

      <h3 className="mt-7 mb-2.5 text-ui font-medium text-fg">Steps</h3>
      <ol className={LIST}>
        {steps.map((s, i) => (
          <StepCard
            key={s.key}
            step={s}
            number={i + 1}
            last={i === steps.length - 1}
            open={open === s.key}
            onToggle={() => setOpen((k) => (k === s.key ? null : s.key))}
            onChange={(next) => change(s.key, next)}
            onMove={(by) => setSteps((l) => moved(l, i, i + by))}
            onRemove={() => setSteps((l) => l.filter((x) => x.key !== s.key))}
          />
        ))}
      </ol>
      {steps.length < MAX_STEPS && (
        <Menu>
          <MenuTrigger asChild>
            <Button variant="ghost" size="sm" className="mt-2">
              <Plus /> Add a step
            </Button>
          </MenuTrigger>
          <MenuContent align="start" className="w-[300px]">
            {KINDS.map((k) => {
              const { icon: Icon, label, hint } = STEP_KINDS[k];
              return (
                <MenuItem
                  key={k}
                  onSelect={() => add(k)}
                  className="h-auto items-start gap-2.5 py-2"
                >
                  <Icon className="mt-0.5 size-4 text-fg-3" strokeWidth={1.8} />
                  <span className="flex min-w-0 flex-col gap-0.5">
                    <span className="text-fg">{label}</span>
                    <span className="text-2xs leading-relaxed whitespace-normal text-fg-3">
                      {hint}
                    </span>
                  </span>
                </MenuItem>
              );
            })}
          </MenuContent>
        </Menu>
      )}

      <div className="mt-7 flex gap-2 border-t border-line pt-4">
        <Button
          type="submit"
          variant="primary"
          size="sm"
          disabled={busy || !name.trim() || steps.length === 0 || !inTauri}
        >
          {busy && <Loader2 className="animate-spin" />} Save
        </Button>
        <Button variant="ghost" size="sm" onClick={onClose}>
          Cancel
        </Button>
      </div>
    </form>
  );
}

function StepCard({
  step,
  number,
  last,
  open,
  onToggle,
  onChange,
  onMove,
  onRemove,
}: {
  step: WorkflowStep;
  number: number;
  last: boolean;
  open: boolean;
  onToggle: () => void;
  onChange: (s: WorkflowStep) => void;
  onMove: (by: number) => void;
  onRemove: () => void;
}) {
  const kind = step.kind as SavedKind;
  const look = STEP_KINDS[kind];
  const Icon = look.icon;
  const model = useModel(step.model);
  const set = (patch: Partial<WorkflowStep>) => onChange({ ...step, ...patch });
  const facts = [
    kind === "check" && (step.command || "Finds the test command"),
    step.model && (model?.label ?? step.model.modelId),
    step.rounds > 0 && `up to ${step.rounds} ${step.rounds === 1 ? "fix round" : "fix rounds"}`,
    step.pause && !last && "waits for you",
  ].filter(Boolean);
  const id = `wf-step-${number}`;
  return (
    <li className={ROW}>
      <div className="flex items-center gap-1 py-1.5 pr-2 pl-1.5">
        <button
          type="button"
          aria-expanded={open}
          onClick={onToggle}
          className="flex h-8 min-w-0 flex-1 items-center gap-2.5 rounded-ctl px-2 text-left hover:bg-glass"
        >
          <Icon className="size-4 shrink-0 text-fg-3" strokeWidth={1.8} />
          <span className="shrink-0 text-ui text-fg">{step.title || look.label}</span>
          <span className="min-w-0 flex-1 truncate text-2xs text-fg-4">{facts.join(", ")}</span>
          <ChevronDown
            className={cn(
              "size-3.5 shrink-0 text-fg-4 transition-transform",
              !open && "-rotate-90",
            )}
          />
        </button>
        <Tool label="Move up" disabled={number === 1} onClick={() => onMove(-1)}>
          <ArrowUp />
        </Tool>
        <Tool label="Move down" disabled={last} onClick={() => onMove(1)}>
          <ArrowDown />
        </Tool>
        <Tool label={`Remove step ${number}`} danger onClick={onRemove}>
          <Trash2 />
        </Tool>
      </div>
      {open && (
        <div className="grid grid-cols-[96px_1fr] items-center gap-x-4 gap-y-3 border-t border-line px-3.5 py-3.5">
          <span className="text-ui text-fg-2">Kind</span>
          <Segmented<SavedKind>
            className="justify-self-start"
            value={kind}
            onChange={(k) => onChange(withKind(step, k))}
            options={KINDS.map((k) => ({ value: k, label: STEP_KINDS[k].label }))}
          />
          <span />
          <p className="-mt-1.5 text-2xs leading-relaxed text-fg-3">{look.hint}</p>

          <label htmlFor={`${id}-title`} className="text-ui text-fg-2">
            Name
          </label>
          <TextField
            id={`${id}-title`}
            value={step.title}
            maxLength={40}
            onChange={(e) => set({ title: e.target.value })}
            placeholder={look.title}
          />

          {kind === "check" ? (
            <TestCommand id={id} value={step.command} onChange={(command) => set({ command })} />
          ) : (
            <>
              <label htmlFor={`${id}-text`} className="self-start pt-1.5 text-ui text-fg-2">
                Instructions
              </label>
              <textarea
                id={`${id}-text`}
                value={step.instructions}
                rows={3}
                onChange={(e) => set({ instructions: e.target.value })}
                placeholder={look.ask}
                className={cn(AREA, "resize-y font-sans text-ui leading-relaxed")}
              />
            </>
          )}

          <StepModel step={step} onChange={set} />

          {(kind === "check" || kind === "review") && (
            <>
              <span className="text-ui text-fg-2">Fix rounds</span>
              <div className="flex items-center gap-3">
                <Rounds value={step.rounds} onChange={(rounds) => set({ rounds })} />
                <span className="text-2xs leading-relaxed text-fg-3">
                  {step.rounds === 0
                    ? kind === "check"
                      ? "Only runs it. The workflow stops if it fails."
                      : "Only reports what it finds."
                    : kind === "check"
                      ? "It stops earlier when the command passes."
                      : "It stops earlier when nothing is left to fix."}
                </span>
              </div>
            </>
          )}

          {!last && (
            <>
              <label htmlFor={`${id}-pause`} className="text-ui text-fg-2">
                Then wait
              </label>
              <div className="flex items-center gap-3">
                <Switch
                  id={`${id}-pause`}
                  checked={step.pause}
                  onCheckedChange={(pause) => set({ pause })}
                />
                <span className="text-2xs leading-relaxed text-fg-3">
                  {kind === "plan"
                    ? "You approve or change the plan before anything is built."
                    : "You decide when the next step starts."}
                </span>
              </div>
            </>
          )}
        </div>
      )}
    </li>
  );
}

function TestCommand({
  id,
  value,
  onChange,
}: {
  id: string;
  value: string;
  onChange: (v: string) => void;
}) {
  const projects = useChats(
    (s) => s.chats.find((c) => c.id === s.activeChatId)?.projectIds ?? s.draft.projectIds,
  );
  const project = useChats((s) => s.projects.find((p) => p.id === projects[0])?.name);
  const [found, setFound] = useState<string | null>(null);
  useEffect(() => {
    if (!inTauri || projects.length === 0) return;
    ipc
      .findTestCommand(projects)
      .then(setFound)
      .catch(() => {});
  }, [projects]);
  return (
    <>
      <label htmlFor={`${id}-command`} className="self-start pt-1.5 text-ui text-fg-2">
        Command
      </label>
      <div>
        <TextField
          id={`${id}-command`}
          value={value}
          className="font-mono text-[12px]"
          onChange={(e) => onChange(e.target.value)}
          placeholder="Found in the project, like npm run test"
        />
        <p className="mt-1.5 text-2xs leading-relaxed text-fg-3">
          {value ? (
            "It runs without asking, because you chose it here."
          ) : found && project ? (
            <>
              For {project} this is <code className="font-mono text-fg-2">{found}</code>.
            </>
          ) : (
            "Leave it empty to use the project's own test command."
          )}
        </p>
      </div>
    </>
  );
}

function StepModel({
  step,
  onChange,
}: {
  step: WorkflowStep;
  onChange: (patch: Partial<WorkflowStep>) => void;
}) {
  const usual = useChats((s) => s.defaultModel);
  const info = useModel(step.model);
  const same = step.kind === "check" ? "Same as before" : "Same as the chat";
  return (
    <>
      <span className="text-ui text-fg-2">{step.kind === "check" ? "Fixes use" : "Model"}</span>
      <div className="flex flex-wrap items-center gap-2">
        <Segmented<"same" | "own">
          value={step.model ? "own" : "same"}
          onChange={(v) =>
            onChange({
              model: v === "own" ? (step.model ?? usual ?? undefined) : undefined,
              effort: undefined,
            })
          }
          options={[
            { value: "same", label: same },
            { value: "own", label: "Another model" },
          ]}
        />
        {step.model && (
          <ModelPicker
            value={step.model}
            onChange={(model) => onChange({ model, effort: undefined })}
          />
        )}
        {step.model && info?.caps.thinking && (
          <EffortControl
            value={step.effort ?? "medium"}
            allowed={info.efforts ?? EFFORTS}
            onChange={(effort) => onChange({ effort })}
          />
        )}
      </div>
    </>
  );
}

function Rounds({ value, onChange }: { value: number; onChange: (n: number) => void }) {
  const button =
    "grid size-7 place-items-center rounded-ctl text-fg-3 transition-colors enabled:hover:bg-glass-2 enabled:hover:text-fg disabled:opacity-30 [&_svg]:size-3.5";
  return (
    <div className="well flex shrink-0 items-center rounded-ctl p-px">
      <button
        type="button"
        aria-label="Fewer rounds"
        disabled={value <= 0}
        onClick={() => onChange(value - 1)}
        className={button}
      >
        <Minus />
      </button>
      <output className="w-6 text-center text-ui text-fg tabular-nums">{value}</output>
      <button
        type="button"
        aria-label="More rounds"
        disabled={value >= MAX_ROUNDS}
        onClick={() => onChange(value + 1)}
        className={button}
      >
        <Plus />
      </button>
    </div>
  );
}
