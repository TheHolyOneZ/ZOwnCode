import { expect, it } from "vitest";
import type { TerminalInfo } from "@/lib/types";
import { applyTerminalEvent, groupOf, joined, nameOfTerminal, shortTitle } from "./terminals";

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
  expect(closed).toMatchObject({ list: [terminal("t2")], shown: { draft: "t2" } });
});

it("splits next to a terminal and shows the neighbour when one closes", () => {
  const groups = joined(joined([], "t1", "t2"), "t1", "t3");
  expect(groups).toEqual([["t1", "t3", "t2"]]);
  expect(groupOf(groups, "t2")).toEqual(["t1", "t3", "t2"]);
  expect(groupOf(groups, "t9")).toEqual(["t9"]);

  const list = ["t1", "t2", "t3"].map((id) => terminal(id));
  const state = {
    list,
    shown: { chat: "t3" },
    groups,
    titles: { t3: "vim" },
    names: {},
    folders: {},
  };
  const one = applyTerminalEvent(state, { type: "closed", id: "t3" });
  expect(one).toMatchObject({ shown: { chat: "t1" }, groups: [["t1", "t2"]], titles: {} });
  const two = applyTerminalEvent(one, { type: "closed", id: "t2" });
  expect(two.groups).toEqual([]);
});

it("names a terminal by what you called it, then by what runs in it", () => {
  const shell = terminal("t1", "fish");
  const server = { ...terminal("t2", "pnpm dev"), command: "pnpm dev" } as TerminalInfo;
  const told = { titles: { t1: "vim notes.md", t2: "node" }, names: {} };
  expect(nameOfTerminal(told, shell)).toBe("vim notes.md");
  expect(nameOfTerminal(told, server)).toBe("pnpm dev");
  expect(nameOfTerminal({ ...told, names: { t1: "Mine" } }, shell)).toBe("Mine");
  expect(nameOfTerminal({ titles: {}, names: {} }, shell)).toBe("fish");
});

it("shortens the folders shells put in their title", () => {
  expect(shortTitle("~/Documents/Projects-Github/ZOwnCode")).toBe("ZOwnCode");
  expect(shortTitle("~ - fish")).toBe("~");
  expect(shortTitle("/etc/nginx")).toBe("nginx");
  expect(shortTitle("vim ~/notes.md")).toBe("vim ~/notes.md");
});
