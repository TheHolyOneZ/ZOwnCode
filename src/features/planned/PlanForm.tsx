import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { FIELD } from "@/components/ui/page";
import { Segmented } from "@/components/ui/segmented";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { ApprovalMenu } from "@/features/composer/ApprovalMenu";
import { EffortControl } from "@/features/composer/EffortControl";
import { ModeControl } from "@/features/composer/ModeControl";
import { ModelPicker } from "@/features/composer/ModelPicker";
import { ProjectIcon } from "@/features/projects/ProjectIcon";
import { cn } from "@/lib/cn";
import { ipc } from "@/lib/ipc";
import { isPlan } from "@/lib/limits";
import { fitting } from "@/lib/modes";
import {
  atClock,
  clockOf,
  DAY_LETTERS,
  DAY_NAMES,
  dayName,
  EVERY_DAY,
  GAPS,
  gapName,
  minuteOf,
  nextDays,
  readClock,
  whenName,
} from "@/lib/planned";
import { EFFORTS, type PlannedTask, type When } from "@/lib/types";
import { useChats, useModel } from "@/stores/chats";
import { usePhone } from "@/stores/phone";
import { closeForm, saveTask, UNATTENDED, usePlanned } from "@/stores/planned";

type Kind = When["kind"];

export function PlanForm() {
  const task = usePlanned((s) => s.form);
  return (
    <Dialog open={!!task} onOpenChange={(o) => !o && closeForm()}>
      <DialogContent className="flex max-h-[min(760px,90vh)] w-[min(640px,94vw)] flex-col">
        {task && <Fields key={task.id} start={task} />}
      </DialogContent>
    </Dialog>
  );
}

function Fields({ start }: { start: PlannedTask }) {
  const [task, setTask] = useState(start);
  const [busy, setBusy] = useState(false);
  const set = (patch: Partial<PlannedTask>) => setTask((t) => ({ ...t, ...patch }));
  const projects = useChats((s) => s.projects);
  const model = useModel(task.model);
  const external = model?.providerKind === "acp";
  const copyProblem = useCopyProblem(task.projectId);
  const phone = usePhone((s) => !!s.state?.on && s.state.waiting);
  const save = async () => {
    setBusy(true);
    const saved = await saveTask({ ...task, on: true });
    setBusy(false);
    if (saved) closeForm();
  };
  return (
    <form
      className="flex min-h-0 flex-col"
      onSubmit={(e) => {
        e.preventDefault();
        void save();
      }}
    >
      <div className="min-h-0 overflow-y-auto px-6 pt-5">
        <DialogTitle className="sr-only">
          {start.id ? "Change a planned task" : "Plan a task"}
        </DialogTitle>
        <DialogDescription className="sr-only">
          What an agent should do by itself, and when
        </DialogDescription>
        <input
          value={task.name}
          onChange={(e) => set({ name: e.target.value })}
          placeholder={start.id ? "Name" : "New planned task"}
          aria-label="Name"
          spellCheck={false}
          autoComplete="off"
          className="w-full bg-transparent text-[21px] leading-8 font-semibold tracking-[-0.014em] text-ink outline-none placeholder:text-fg-3"
        />
        <div className="well mt-3 rounded-card">
          <textarea
            autoFocus
            value={task.text}
            onChange={(e) => set({ text: e.target.value })}
            onKeyDown={(e) => {
              if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) void save();
            }}
            rows={5}
            placeholder="What should the agent do? Write it like a message in a chat."
            aria-label="What the agent should do"
            className="block w-full resize-none bg-transparent px-3.5 pt-3 pb-1 text-chat leading-relaxed text-fg outline-none placeholder:text-fg-4"
          />
          <div className="@container flex flex-wrap items-center gap-0.5 px-1.5 pb-1.5">
            <ModelPicker
              value={task.model}
              only={(m) => m.caps.tools}
              onChange={(m) => {
                const kind = useChats
                  .getState()
                  .models.find(
                    (x) => x.providerId === m.providerId && x.modelId === m.modelId,
                  )?.providerKind;
                set({ model: m, mode: fitting(task.mode, kind) });
              }}
            />
            {model?.caps.thinking && (
              <EffortControl
                value={task.effort}
                allowed={model.efforts ?? EFFORTS}
                onChange={(effort) => set({ effort })}
              />
            )}
            <ApprovalMenu
              value={task.approvalMode}
              title="Approvals for this task"
              onChange={(approvalMode) => set({ approvalMode })}
            />
            {!external && (
              <ModeControl
                mode={task.mode}
                builder={task.model}
                only={UNATTENDED}
                onChange={({ mode }) => mode && set({ mode })}
              />
            )}
          </div>
        </div>
        {task.approvalMode !== "full_auto" && task.mode !== "ask" && (
          <p className="mt-2 text-2xs leading-relaxed text-amber">
            It will stop and wait for you when it needs an approval
            {phone ? ", also on your phone" : ""}. With Full auto it works through on its own.
          </p>
        )}

        <Timing
          when={task.when}
          onChange={(when) => set({ when })}
          plan={!!model && isPlan(model.providerKind)}
        />

        <div className="mt-6 border-t border-line">
          <Line label="Project">
            <Select
              label="Project"
              value={task.projectId ?? ""}
              onChange={(id) =>
                set({ projectId: id || undefined, ownCopy: id ? task.ownCopy : false })
              }
              groups={[
                { options: [{ value: "", label: "No project" }] },
                {
                  options: projects.map((p) => ({
                    value: p.id,
                    label: p.name,
                    mark: <ProjectIcon project={p} size={14} />,
                  })),
                },
              ]}
            />
          </Line>
          {task.projectId && (
            <Line
              label="Work in its own copy of the project"
              note={copyProblem ?? "Your files stay as they are until you bring its changes over"}
            >
              <Switch
                checked={task.ownCopy && !copyProblem}
                disabled={!!copyProblem}
                onCheckedChange={(ownCopy) => set({ ownCopy })}
                aria-label="Work in its own copy of the project"
              />
            </Line>
          )}
          {(task.when.kind === "weekly" || task.when.kind === "every") && (
            <Line label="Go on in the same chat" note="Otherwise every start gets a new chat">
              <Switch
                checked={task.sameChat}
                onCheckedChange={(sameChat) => set({ sameChat })}
                aria-label="Go on in the same chat"
              />
            </Line>
          )}
          <Line
            label="Start late if the computer was off"
            note="Once, as soon as ZOwnCode runs again. Otherwise that time is skipped"
          >
            <Switch
              checked={task.catchUp}
              onCheckedChange={(catchUp) => set({ catchUp })}
              aria-label="Start late if the computer was off"
            />
          </Line>
          <Line
            label="Keep the computer awake for it"
            note="It won't fall asleep by itself in the 14 hours before"
          >
            <Switch
              checked={task.awake}
              onCheckedChange={(awake) => set({ awake })}
              aria-label="Keep the computer awake for it"
            />
          </Line>
        </div>
      </div>
      <div className="flex items-center gap-2 border-t border-line px-6 py-3.5">
        <p className="min-w-0 flex-1 truncate text-ui text-fg-3">
          {whenName(task.when)}
          {task.when.kind === "weekly" && ` at ${clockOf(task.when.minute)}`}
          {task.when.kind === "once" && ` at ${clockOf(minuteOf(task.when.at))}`}
        </p>
        <Button type="button" onClick={closeForm}>
          Cancel
        </Button>
        <Button
          type="submit"
          variant="primary"
          disabled={
            busy ||
            !task.text.trim() ||
            (task.when.kind === "weekly" && task.when.days.length === 0)
          }
        >
          {start.id ? "Save" : "Plan it"}
        </Button>
      </div>
    </form>
  );
}

function useCopyProblem(projectId?: string) {
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => {
    let gone = false;
    setProblem(null);
    if (projectId)
      ipc
        .ownCopyProblem([projectId])
        .then((p) => !gone && setProblem(p ?? null))
        .catch(() => {});
    return () => {
      gone = true;
    };
  }, [projectId]);
  return problem;
}

function Line({
  label,
  note,
  children,
}: {
  label: string;
  note?: string;
  children: React.ReactNode;
}) {
  return (
    <div className="flex min-h-11 items-center gap-4 border-b border-line py-2 last:border-b-0">
      <div className="min-w-0 flex-1">
        <p className="text-ui text-fg">{label}</p>
        {note && <p className="text-2xs text-fg-3">{note}</p>}
      </div>
      {children}
    </div>
  );
}

function Timing({
  when,
  onChange,
  plan,
}: {
  when: When;
  onChange: (when: When) => void;
  plan: boolean;
}) {
  const [days] = useState(() => nextDays());
  const minute =
    when.kind === "weekly" ? when.minute : when.kind === "once" ? minuteOf(when.at) : 180;
  const pick = (kind: Kind) => {
    if (kind === when.kind) return;
    if (kind === "weekly") onChange({ kind, minute, days: EVERY_DAY });
    if (kind === "every") onChange({ kind, minutes: 120 });
    if (kind === "reset") onChange({ kind });
    if (kind === "once") {
      const today = atClock(days[0], minute);
      onChange({ kind, at: today > Date.now() ? today : atClock(days[1], minute) });
    }
  };
  const onceDay = when.kind === "once" ? new Date(when.at).setHours(0, 0, 0, 0) : 0;
  const listed = onceDay && !days.includes(onceDay) ? [onceDay, ...days] : days;
  return (
    <div className="mt-6">
      <Segmented<Kind>
        value={when.kind}
        onChange={pick}
        options={[
          { value: "weekly", label: "On days" },
          { value: "every", label: "Again and again" },
          { value: "once", label: "Once" },
          ...(plan || when.kind === "reset"
            ? [{ value: "reset" as const, label: "When my limit resets" }]
            : []),
        ]}
      />
      <div className="mt-3 flex min-h-8 flex-wrap items-center gap-3">
        {when.kind === "weekly" && (
          <>
            <TimeField minute={when.minute} onChange={(m) => onChange({ ...when, minute: m })} />
            <fieldset className="flex gap-1" aria-label="Days">
              {EVERY_DAY.map((d) => {
                const on = when.days.includes(d);
                return (
                  <button
                    key={d}
                    type="button"
                    aria-pressed={on}
                    aria-label={DAY_NAMES[d]}
                    title={DAY_NAMES[d]}
                    onClick={() =>
                      onChange({
                        ...when,
                        days: on
                          ? when.days.filter((x) => x !== d)
                          : [...when.days, d].sort((a, b) => a - b),
                      })
                    }
                    className={cn(
                      "grid size-8 place-items-center rounded-full text-ui transition-colors active:scale-95",
                      on
                        ? "bg-iris/20 font-medium text-iris"
                        : "text-fg-3 hover:bg-glass-2 hover:text-fg",
                    )}
                  >
                    {DAY_LETTERS[d]}
                  </button>
                );
              })}
            </fieldset>
          </>
        )}
        {when.kind === "every" && (
          <div className="flex items-center gap-3 text-ui text-fg-2">
            Every
            <Select
              label="How often"
              className="w-[150px]"
              value={String(when.minutes)}
              onChange={(v) => onChange({ kind: "every", minutes: Number(v) })}
              groups={[
                {
                  options: [...new Set([...GAPS, when.minutes])]
                    .sort((a, b) => a - b)
                    .map((m) => ({ value: String(m), label: gapName(m) })),
                },
              ]}
            />
          </div>
        )}
        {when.kind === "once" && (
          <>
            <TimeField
              minute={minute}
              onChange={(m) => onChange({ kind: "once", at: atClock(onceDay, m) })}
            />
            <Select
              label="Day"
              value={String(onceDay)}
              onChange={(v) => onChange({ kind: "once", at: atClock(Number(v), minute) })}
              groups={[
                {
                  options: listed.map((d) => {
                    const name = dayName(d);
                    return { value: String(d), label: name[0].toUpperCase() + name.slice(1) };
                  }),
                },
              ]}
            />
          </>
        )}
        {when.kind === "reset" && (
          <p className="text-ui leading-relaxed text-fg-3">
            Starts one minute after the running limit of this model's account resets, so nothing of
            the new one is lost.
          </p>
        )}
      </div>
    </div>
  );
}

function TimeField({ minute, onChange }: { minute: number; onChange: (minute: number) => void }) {
  const [typed, setTyped] = useState<string | null>(null);
  const wrong = typed !== null && readClock(typed) === null;
  return (
    <input
      value={typed ?? clockOf(minute)}
      aria-label="Time"
      aria-invalid={wrong}
      inputMode="numeric"
      autoComplete="off"
      spellCheck={false}
      onFocus={(e) => e.target.select()}
      onChange={(e) => {
        setTyped(e.target.value);
        const m = readClock(e.target.value);
        if (m !== null) onChange(m);
      }}
      onBlur={() => setTyped(null)}
      onKeyDown={(e) => {
        const by = e.key === "ArrowUp" ? 15 : e.key === "ArrowDown" ? -15 : 0;
        if (!by) return;
        e.preventDefault();
        setTyped(null);
        onChange((minute + by + 1440) % 1440);
      }}
      className={cn(
        FIELD,
        "h-8 w-[92px] text-center text-[15px] font-medium tabular-nums",
        wrong && "text-rose",
      )}
    />
  );
}
