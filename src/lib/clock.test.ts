import { describe, expect, it } from "vitest";
import { clock, timeUntil, turnOf } from "./clock";
import type { Message } from "./types";

const message = (role: Message["role"], createdAt: number, durationMs?: number): Message => ({
  id: `${role}${createdAt}`,
  chatId: "c",
  role,
  parts: [],
  createdAt,
  durationMs,
});

describe("clock", () => {
  it("counts minutes, then hours", () => {
    expect(clock(0)).toBe("0:00");
    expect(clock(9.9)).toBe("0:09");
    expect(clock(84)).toBe("1:24");
    expect(clock(3729)).toBe("1:02:09");
    expect(clock(-3)).toBe("0:00");
  });

  it("says how long until a limit resets", () => {
    expect(timeUntil(20_000)).toBe("under a minute");
    expect(timeUntil(12 * 60_000)).toBe("12m");
    expect(timeUntil(120 * 60_000)).toBe("2h");
    expect(timeUntil(134 * 60_000)).toBe("2h 14m");
    expect(timeUntil(76 * 3600_000)).toBe("3d 4h");
  });
});

describe("turnOf", () => {
  it("runs from the reply that is being written", () => {
    const list = [message("user", 1), message("assistant", 5)];
    expect(turnOf(list, true)).toEqual({ doneMs: 0, since: 5 });
  });

  it("runs from the request until a reply exists", () => {
    expect(turnOf([message("user", 1)], true)).toEqual({ doneMs: 0, since: 1 });
  });

  it("adds up every reply since the last request", () => {
    const list = [
      message("user", 1),
      message("assistant", 2, 9000),
      message("user", 3),
      message("assistant", 4, 1000),
      message("assistant", 5, 2500),
    ];
    expect(turnOf(list, false)).toEqual({ doneMs: 3500 });
    expect(turnOf([...list, message("assistant", 8)], true)).toEqual({ doneMs: 3500, since: 8 });
  });

  it("has nothing to say about old replies without a time", () => {
    expect(turnOf([message("user", 1), message("assistant", 2)], false)).toEqual({ doneMs: 0 });
    expect(turnOf(undefined, true)).toEqual({ doneMs: 0 });
  });
});
