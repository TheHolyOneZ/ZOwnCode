import { describe, expect, it } from "vitest";
import { lastPlan, lastTodos, readPlan } from "./todos";
import type { Message, Part } from "./types";

const message = (parts: Part[]) => ({ id: "m", role: "assistant", parts }) as unknown as Message;
const tool = (name: string, input: unknown, status = "done") =>
  ({ type: "tool", call: { id: name, name, input, status } }) as unknown as Part;
const item = (text: string) => ({ text, status: "pending" });

describe("plans in a chat", () => {
  it("takes the newest step list", () => {
    const old = tool("todo_write", { todos: [item("old")] });
    const next = tool("todo_write", { todos: [item("new")] });
    expect(lastTodos([message([old]), message([next])])?.[0].text).toBe("new");
    expect(lastTodos([message([old, tool("read_file", {})])])?.[0].text).toBe("old");
    expect(lastTodos([])).toBeUndefined();
    expect(lastTodos(undefined)).toBeUndefined();
  });

  it("takes the newest plan that went through", () => {
    const good = tool("submit_plan", { summary: "Do it", steps: ["one", 2, "two"] });
    const failed = tool("submit_plan", { summary: "No", steps: [] }, "error");
    expect(readPlan(lastPlan([message([good]), message([failed])])?.input)).toEqual({
      summary: "Do it",
      steps: ["one", "two"],
    });
    expect(readPlan(lastPlan([message([failed])])?.input)).toBeUndefined();
  });

  it("shows a plan of Claude Code as soon as it is there", () => {
    const old = tool("submit_plan", { summary: "Do it", steps: ["one"] });
    const writing = tool("native_plan", {}, "streaming");
    const waits = tool("native_plan", { plan: "# Loader" }, "pending_approval");
    expect(lastPlan([message([old, writing])])?.name).toBe("submit_plan");
    expect(lastPlan([message([old, waits])])?.input.plan).toBe("# Loader");
  });
});
