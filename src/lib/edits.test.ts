import { describe, expect, it } from "vitest";
import { clipped, editsOf, isCutShort } from "./edits";
import type { DiffLine, FileDiff, ToolCall } from "./types";
import { changedIn } from "./work";

const lines = (n: number, kind: DiffLine["kind"] = "add"): DiffLine[] =>
  Array.from({ length: n }, (_, i) => ({ kind, text: `${i}`, newNo: i + 1 }));

const call = (files: FileDiff[]): ToolCall => ({
  id: "1",
  name: "run_command",
  input: { command: "sed -i s/a/b/ a.ts" },
  status: "done",
  meta: { kind: "command", command: "sed", cwd: "/", exitCode: 0, changed: files.length, files },
});

describe("edits", () => {
  const file: FileDiff = {
    path: "a.ts",
    change: "modified",
    added: 2,
    removed: 1,
    lines: lines(3),
  };

  it("shows what a shell command changed like any other edit", () => {
    const list = editsOf(call([file, { ...file, path: "b.ts", change: "created" }]));
    expect(list.map((e) => [e.path, e.note])).toEqual([
      ["a.ts", undefined],
      ["b.ts", "new"],
    ]);
    expect(editsOf({ ...call([]), meta: undefined })).toEqual([]);
    expect(changedIn([{ type: "tool", call: call([file]) }])).toEqual({
      files: 1,
      added: 2,
      removed: 1,
    });
  });

  it("cuts a long change down to where it starts", () => {
    expect(clipped(lines(18))).toHaveLength(18);
    expect(clipped(lines(40))).toHaveLength(14);
    const late = [...lines(30, "ctx"), ...lines(20)];
    const shown = clipped(late);
    expect(shown[0].kind).toBe("ctx");
    expect(shown[2].kind).toBe("add");
  });

  it("knows when the rest was left out", () => {
    const edit = { path: "a", added: 900, removed: 0, lines: lines(160) };
    expect(isCutShort(edit)).toBe(true);
    expect(isCutShort({ ...edit, added: 160 })).toBe(false);
  });
});
