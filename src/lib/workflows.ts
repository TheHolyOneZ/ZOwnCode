import {
  ClipboardCheck,
  FlaskConical,
  Hammer,
  type LucideIcon,
  Map as MapIcon,
} from "lucide-react";
import type { RunStep, StepKind, WorkflowRun, WorkflowStep } from "./types";

export type SavedKind = Exclude<StepKind, "fix">;

export const STEP_KINDS: Record<
  SavedKind,
  { icon: LucideIcon; label: string; title: string; hint: string; ask: string }
> = {
  plan: {
    icon: MapIcon,
    label: "Plan",
    title: "Plan",
    hint: "Reads the code and proposes a plan. Changes nothing.",
    ask: "Anything the plan should pay attention to (optional)",
  },
  work: {
    icon: Hammer,
    label: "Work",
    title: "Build",
    hint: "Edits files and runs commands to do what you asked.",
    ask: "What to do in this step. Leave empty to carry out your request",
  },
  check: {
    icon: FlaskConical,
    label: "Test",
    title: "Test",
    hint: "Runs a command. When it fails, the model fixes the cause and it runs again.",
    ask: "",
  },
  review: {
    icon: ClipboardCheck,
    label: "Review",
    title: "Review",
    hint: "Another look at the changes with fresh eyes. The points it raises get fixed.",
    ask: "What the review should look at closely (optional)",
  },
};

export const MAX_STEPS = 12;
export const MAX_ROUNDS = 20;

export function newStep(kind: SavedKind): WorkflowStep {
  return {
    id: "",
    kind,
    title: STEP_KINDS[kind].title,
    instructions: "",
    command: "",
    rounds: kind === "check" ? 5 : kind === "review" ? 1 : 0,
    pause: kind === "plan",
  };
}

export function withKind(step: WorkflowStep, kind: SavedKind): WorkflowStep {
  const before = STEP_KINDS[step.kind as SavedKind];
  const fresh = newStep(kind);
  return {
    ...fresh,
    id: step.id,
    title: step.title.trim() && step.title !== before?.title ? step.title : fresh.title,
    instructions: kind === "check" ? "" : step.instructions,
    model: step.model,
    effort: step.effort,
  };
}

export function moved<T>(list: T[], from: number, to: number): T[] {
  if (to < 0 || to >= list.length) return list;
  const next = [...list];
  const [item] = next.splice(from, 1);
  next.splice(to, 0, item);
  return next;
}

export function copyName(name: string, taken: string[]): string {
  const base = `${name} copy`;
  if (!taken.includes(base)) return base;
  let n = 2;
  while (taken.includes(`${base} ${n}`)) n++;
  return `${base} ${n}`;
}

export const currentStep = (run: WorkflowRun): RunStep | undefined => run.steps[run.position];

const lower = (s: string) => s.charAt(0).toLowerCase() + s.slice(1);

export function headline(run: WorkflowRun): string {
  const step = currentStep(run)?.step;
  switch (run.status) {
    case "running": {
      if (!step) return "Finishing";
      return run.round > 0 && step.rounds > 0
        ? `${step.title}, round ${run.round} of ${step.rounds}`
        : step.title;
    }
    case "waiting":
      if (run.note) return run.note;
      return step?.kind === "plan"
        ? "The plan is ready. Reply to change it, or go on."
        : `${step?.title ?? "This step"} is done. Have a look, then go on.`;
    case "stopped":
      return run.note ?? `Stopped at ${step?.title ?? "the last step"}.`;
    case "failed":
      return run.note ?? "This step failed.";
    case "done": {
      const told = run.steps.filter((s) => s.note);
      if (told.length === 0) return "All steps finished.";
      return told.map((s) => `${s.step.title}: ${lower(s.note ?? "")}.`).join(" ");
    }
  }
}

export function nextTitle(run: WorkflowRun): string | undefined {
  return run.steps[run.position + 1]?.step.title;
}
