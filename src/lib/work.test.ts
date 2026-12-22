import { describe, expect, it } from "vitest";
import type { Message, Part, ToolCall } from "./types";
import { changedIn, workOf } from "./work";

const edit = (path: string, added: number, removed: number, status = "done"): Part => ({
  type: "tool",
  call: {
    id: `${path}${added}`,
    name: "edit_file",
    input: {},
    status: status as ToolCall["status"],
    meta: { kind: "diff", path, added, removed, lines: [], truncated: false } as ToolCall["meta"],
  },
});

const reply = (id: string, role: Message["role"], parts: Part[], written = 0): Message => ({
  id,
  chatId: "c",
  role,
  parts,
  createdAt: 1,
  usage: written
    ? { inputTokens: 1, outputTokens: written, cacheReadTokens: 0, cacheWriteTokens: 0 }
    : undefined,
});

describe("changedIn", () => {
  it("counts a file once and leaves out edits that failed", () => {
    const parts = [edit("a", 3, 1), edit("a", 2, 0), edit("b", 1, 1), edit("c", 9, 9, "error")];
    expect(changedIn(parts)).toEqual({ files: 2, added: 6, removed: 2 });
  });
});

describe("workOf", () => {
  it("only looks at what came after the last request", () => {
    const list = [
      reply("1", "user", []),
      reply("2", "assistant", [edit("old", 5, 5)], 100),
      reply("3", "user", []),
      reply("4", "assistant", [edit("new", 1, 0)], 40),
      reply("5", "assistant", [], 2),
    ];
    const work = workOf(list, false);
    expect(work).toMatchObject({ steps: 1, written: 42, changed: { files: 1, added: 1 } });
    expect(work.doing).toBeUndefined();
  });

  it("knows what is going on right now", () => {
    const running = edit("x", 0, 0, "running");
    const text: Part = { type: "text", text: "Hi" };
    const now = (parts: Part[]) => workOf([reply("a", "assistant", parts)], true).doing?.kind;
    expect(now([text, running])).toBe("tool");
    expect(now([running, text])).toBe("tool");
    expect(now([edit("x", 1, 1), text])).toBe("writing");
    expect(now([{ type: "thinking", text: "hm", streaming: true } as Part])).toBe("thinking");
    expect(now([])).toBeUndefined();
  });
});
