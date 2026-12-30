import {
  CopyPlus,
  Ellipsis,
  FolderGit2,
  Pencil,
  Play,
  Plus,
  Repeat,
  TimerReset,
  Trash2,
} from "lucide-react";
import { type Actions, ContextActions, DropdownActions } from "@/components/ui/actions";
import { Button } from "@/components/ui/button";
import { Menu, MenuContent, MenuTrigger } from "@/components/ui/menu";
import { Switch } from "@/components/ui/switch";
import { Tip } from "@/components/ui/tooltip";
import { ProjectIcon } from "@/features/projects/ProjectIcon";
import { useMinute } from "@/hooks/useSeconds";
import { cn } from "@/lib/cn";
import { relativeTime } from "@/lib/format";
import {
  atClock,
  clock,
  clockOf,
  EVERY_DAY,
  fromNow,
  gapName,
  minuteOf,
  nextDays,
  WORKDAYS,
  whenName,
} from "@/lib/planned";
import type { PlannedRun, PlannedState, PlannedTask } from "@/lib/types";
import { useChats, useModel } from "@/stores/chats";
import {
  dropTask,
  editTask,
  openRun,
  planTask,
  runTask,
  saveTask,
  usePlanned,
} from "@/stores/planned";

const IDEAS: (Partial<PlannedTask> & { name: string; text: string })[] = [
  {
    name: "Test and fix at night",
    text: "Run all tests of this project. If something fails, find the cause and fix it, then run them again.",
    when: { kind: "weekly", minute: 180, days: EVERY_DAY },
  },
  {
    name: "What changed yesterday",
    text: "Read yesterday's commits and sum up in a few sentences what changed and what I should look at.",
    when: { kind: "weekly", minute: 510, days: WORKDAYS },
    mode: "ask",
  },
  {
    name: "Old packages",
    text: "Look for outdated packages with known security problems. Update the ones that are safe to update, run the tests, and list the rest.",
    when: { kind: "weekly", minute: 540, days: [0] },
  },
  {
    name: "Go on once the limit resets",
    text: "Look for TODO comments in this project and work through them one by one.",
    when: { kind: "reset" },
  },
];

const TONE: Record<PlannedState, string> = {
  running: "bg-iris",
  paused: "bg-amber",
  done: "bg-mint",
  failed: "bg-rose",
  skipped: "bg-fg-4",
};

const SAID: Record<PlannedState, string> = {
  running: "Working right now",
  paused: "Waits for the limit",
  done: "Done",
  failed: "Went wrong",
  skipped: "Skipped",
};

export function PlannedView() {
  const list = usePlanned((s) => s.list);
  const now = useMinute();
  const on = list
    .filter((t) => t.on)
    .sort((a, b) => (a.nextAt ?? Number.MAX_VALUE) - (b.nextAt ?? Number.MAX_VALUE));
  const off = list.filter((t) => !t.on);
  const next = on.find((t) => t.nextAt);
  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto w-full max-w-[860px] px-10 pt-9 pb-16">
        <header className="flex flex-wrap items-end gap-x-6 gap-y-3 pb-8">
          <div className="min-w-0 flex-1">
            <h1 className="text-[28px] leading-9 font-semibold tracking-[-0.018em] text-ink">
              {next?.nextAt
                ? `${next.name} starts ${fromNow(next.nextAt, now)}`
                : list.length > 0
                  ? "Nothing coming up"
                  : "Let agents start by themselves"}
            </h1>
            <p className="mt-1 text-ui text-fg-3">
              The computer has to be on and ZOwnCode running. It can wait in the background with its
              window closed.
            </p>
          </div>
          <Button variant="primary" onClick={() => planTask()}>
            <Plus /> Plan a task
          </Button>
        </header>
        {list.length === 0 && (
          <section>
            <h2 className="mb-2 text-ui font-medium text-fg-3">Some ideas to start with</h2>
            {IDEAS.map((idea) => (
              <button
                key={idea.name}
                type="button"
                onClick={() => planTask(idea)}
                className="group block w-full border-l border-line-2 py-2.5 pl-5 text-left transition-colors hover:border-iris"
              >
                <span className="flex items-baseline gap-3">
                  <span className="text-chat font-medium text-fg group-hover:text-ink">
                    {idea.name}
                  </span>
                  <span className="text-2xs text-fg-4">
                    {idea.when && whenName(idea.when)}
                    {idea.when?.kind === "weekly" && ` at ${clockOf(idea.when.minute)}`}
                  </span>
                </span>
                <span className="mt-0.5 block text-ui leading-relaxed text-fg-3">{idea.text}</span>
              </button>
            ))}
          </section>
        )}
        {on.map((t) => (
          <Task key={t.id} task={t} now={now} />
        ))}
        {off.length > 0 && (
          <section className={cn(on.length > 0 && "mt-9")}>
            <h2 className="mb-1 text-ui font-medium text-fg-3">Done or switched off</h2>
            {off.map((t) => (
              <Task key={t.id} task={t} now={now} />
            ))}
          </section>
        )}
      </div>
    </div>
  );
}

const actionsOf = (task: PlannedTask): Actions => [
  { label: "Start now", icon: Play, onSelect: () => void runTask(task) },
  { label: "Change", icon: Pencil, onSelect: () => editTask(task) },
  {
    label: "Make a copy",
    icon: CopyPlus,
    onSelect: () => editTask({ ...task, id: "", name: `${task.name} 2`, runs: [] }),
  },
  "-",
  { label: "Delete", icon: Trash2, danger: true, onSelect: () => void dropTask(task) },
];

function switchOn(task: PlannedTask) {
  const { when } = task;
  if (when.kind !== "once" || when.at > Date.now()) return void saveTask({ ...task, on: true });
  const tomorrow = nextDays(Date.now(), 2)[1];
  editTask({ ...task, when: { kind: "once", at: atClock(tomorrow, minuteOf(when.at)) } });
}

function Start({ task }: { task: PlannedTask }) {
  const { when } = task;
  const big = "text-[26px] leading-8 font-semibold tracking-[-0.02em] tabular-nums";
  return (
    <span className="w-[124px] shrink-0">
      <span className={cn("flex h-8 items-center gap-2", task.on ? "text-ink" : "text-fg-4", big)}>
        {when.kind === "weekly" && clockOf(when.minute)}
        {when.kind === "once" && clock(new Date(when.at))}
        {when.kind === "every" && (
          <>
            <Repeat className="size-4 text-fg-3" strokeWidth={2} />
            <span className="text-[19px]">{gapName(when.minutes)}</span>
          </>
        )}
        {when.kind === "reset" && <TimerReset className="size-6" strokeWidth={1.8} />}
      </span>
      <span className="block truncate text-2xs text-fg-3">{whenName(when)}</span>
    </span>
  );
}

function Task({ task, now }: { task: PlannedTask; now: number }) {
  const project = useChats((s) => s.projects.find((p) => p.id === task.projectId));
  const model = useModel(task.model);
  const last = task.runs[0];
  return (
    <ContextActions actions={() => actionsOf(task)}>
      <div className="group flex items-start gap-5 border-b border-line py-4 last:border-b-0">
        <Start task={task} />
        <div className="min-w-0 flex-1">
          <button type="button" onClick={() => editTask(task)} className="block w-full text-left">
            <span
              className={cn(
                "block truncate text-chat leading-8 font-medium group-hover:text-ink",
                task.on ? "text-fg" : "text-fg-3",
              )}
            >
              {task.name}
            </span>
            <span className="line-clamp-2 text-ui leading-relaxed text-fg-3">{task.text}</span>
          </button>
          <p className="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-2xs text-fg-4">
            {project && (
              <span className="flex items-center gap-1.5">
                <ProjectIcon project={project} size={12} />
                {project.name}
              </span>
            )}
            {task.projectId && !project && (
              <span className="text-rose">Its project isn't in ZOwnCode anymore</span>
            )}
            {task.ownCopy && (
              <span className="flex items-center gap-1">
                <FolderGit2 className="size-3" /> own copy
              </span>
            )}
            {model ? (
              <span>{model.label}</span>
            ) : (
              <span className="text-rose">Its model isn't available</span>
            )}
            {task.on && task.nextAt && <span>{fromNow(task.nextAt, now)}</span>}
          </p>
          {last && <Past runs={task.runs} last={last} now={now} />}
        </div>
        <div className="flex h-8 shrink-0 items-center gap-2">
          <Menu>
            <MenuTrigger asChild>
              <button
                type="button"
                aria-label={`More for ${task.name}`}
                className="grid size-7 place-items-center rounded-ctl text-fg-4 opacity-0 transition-[opacity,color] group-hover:opacity-100 hover:text-fg focus-visible:opacity-100 data-[state=open]:opacity-100"
              >
                <Ellipsis className="size-4" />
              </button>
            </MenuTrigger>
            <MenuContent align="end">
              <DropdownActions actions={actionsOf(task)} />
            </MenuContent>
          </Menu>
          <Switch
            checked={task.on}
            aria-label={`${task.name} is on`}
            onCheckedChange={(on) => (on ? switchOn(task) : void saveTask({ ...task, on }))}
          />
        </div>
      </div>
    </ContextActions>
  );
}

function Past({ runs, last, now }: { runs: PlannedRun[]; last: PlannedRun; now: number }) {
  const ago = now - last.at < 60_000 ? "just now" : `${relativeTime(last.at, now)} ago`;
  const said =
    last.state === "running" || last.state === "paused"
      ? SAID[last.state]
      : `${SAID[last.state]} ${ago}`;
  const more = last.state === "failed" || last.state === "skipped" ? last.note : undefined;
  const text = more ? `${said}. ${more}` : said;
  return (
    <div className="mt-2 flex items-center gap-2.5">
      <span className="flex shrink-0 flex-row-reverse items-center gap-[3px]">
        {runs.map((r) => (
          <Tip
            key={`${r.at}${r.chatId}`}
            label={`${SAID[r.state]}, ${new Date(r.at).toLocaleString([], { dateStyle: "medium", timeStyle: "short" })}`}
            side="top"
          >
            <button
              type="button"
              disabled={!r.chatId}
              aria-label={`${SAID[r.state]}, open this chat`}
              onClick={() => r.chatId && openRun(r.chatId)}
              className="group/run py-1"
            >
              <span
                className={cn(
                  "block h-3 w-[5px] rounded-[2px] transition-transform group-enabled/run:group-hover/run:scale-y-125",
                  TONE[r.state],
                  r.state === "running" && "animate-pulse",
                  r.state === "skipped" && "opacity-50",
                )}
              />
            </button>
          </Tip>
        ))}
      </span>
      {last.chatId ? (
        <button
          type="button"
          onClick={() => last.chatId && openRun(last.chatId)}
          className={cn(
            "min-w-0 truncate text-2xs hover:text-fg",
            last.state === "failed" ? "text-rose" : "text-fg-3",
          )}
        >
          {text}
        </button>
      ) : (
        <span
          className={cn(
            "min-w-0 truncate text-2xs",
            last.state === "failed" ? "text-rose" : "text-fg-3",
          )}
        >
          {text}
        </span>
      )}
    </div>
  );
}
