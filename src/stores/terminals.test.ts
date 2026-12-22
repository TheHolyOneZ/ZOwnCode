import { expect, it } from "vitest";
import type { TerminalInfo } from "@/lib/types";
import { applyTerminalEvent } from "./terminals";

const terminal = (id: string, title = id) => ({ id, title }) as TerminalInfo;

it("adds, updates and closes terminals", () => {
  const empty = { list: [], shown: {} };
  const one = applyTerminalEvent(empty, { type: "changed", terminal: terminal("t1") });
  const two = applyTerminalEvent(one, { type: "changed", terminal: terminal("t2") });
  expect(two.list.map((t) => t.id)).toEqual(["t1", "t2"]);

  const renamed = applyTerminalEvent(two, { type: "changed", terminal: terminal("t1", "server") });
  expect(renamed.list.map((t) => t.title)).toEqual(["server", "t2"]);

  const closed = applyTerminalEvent(
    { ...renamed, shown: { chat: "t1", draft: "t2" } },
    { type: "closed", id: "t1" },
  );
  expect(closed).toEqual({ list: [terminal("t2")], shown: { draft: "t2" } });
});
