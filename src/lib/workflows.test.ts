import { describe, expect, it } from "vitest";
import type { WorkflowRun } from "./types";
import { copyName, headline, moved, newStep, nextTitle, withKind } from "./workflows";

const run = (patch: Partial<WorkflowRun>): WorkflowRun => ({
  chatId: "c",
  workflowId: "w",
  name: "Test",
  steps: [
    { step: newStep("plan"), state: "done" },
    { step: newStep("check"), state: "running" },
  ],
  position: 1,
  round: 0,
  status: "running",
  request: "m",
  startedAt: 0,
  ...patch,
});

describe("workflow steps", () => {
  it("keeps an own title when the kind changes", () => {
    const named = { ...newStep("work"), title: "Write docs", instructions: "Do it" };
    expect(withKind(named, "review").title).toBe("Write docs");
    expect(withKind(newStep("work"), "check").title).toBe("Test");
    expect(withKind(named, "check").instructions).toBe("");
    expect(withKind(named, "check").rounds).toBe(5);
  });

  it("moves steps without leaving the list", () => {
    expect(moved([1, 2, 3], 0, 1)).toEqual([2, 1, 3]);
    expect(moved([1, 2, 3], 0, -1)).toEqual([1, 2, 3]);
    expect(moved([1, 2, 3], 2, 3)).toEqual([1, 2, 3]);
  });

  it("names copies", () => {
    expect(copyName("A", [])).toBe("A copy");
    expect(copyName("A", ["A copy", "A copy 2"])).toBe("A copy 3");
  });

  it("says where a run is", () => {
    expect(headline(run({}))).toBe("Test");
    expect(headline(run({ round: 2 }))).toBe("Test, round 2 of 5");
    expect(headline(run({ status: "waiting", position: 0 }))).toContain("plan is ready");
    expect(headline(run({ status: "failed", note: "make test failed" }))).toBe("make test failed");
    const [plan, test] = run({}).steps;
    const steps = [plan, { ...test, note: "Passed after 1 round" }];
    expect(headline(run({ status: "done", steps }))).toBe("Test: passed after 1 round.");
    expect(headline(run({ status: "done" }))).toBe("All steps finished.");
    expect(nextTitle(run({ position: 0 }))).toBe("Test");
    expect(nextTitle(run({}))).toBeUndefined();
  });
});
