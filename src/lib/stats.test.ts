import { describe, expect, it } from "vitest";
import { rangeStart } from "./days";
import { habitsOf, summarize, ticks } from "./stats";
import type { UsageSlot, UsageSource } from "./types";

const now = new Date(2026, 11, 22, 15).getTime();
const at = (day: number, hour = 12) => new Date(2026, 11, day, hour).getTime();
const slot = (when: number, source: string, input: number, model = source): UsageSlot => ({
  at: when,
  source,
  model,
  label: model.toUpperCase(),
  replies: 1,
  usage: { inputTokens: input, outputTokens: 10, cacheReadTokens: 1000, cacheWriteTokens: 0 },
  cost: { input: input / 100, output: 1, cacheRead: 0.5, cacheWrite: 0, search: 0 },
  priced: model !== "own",
  paid: source === "key",
  wholeDay: false,
});
const sources: UsageSource[] = [
  { id: "key", name: "Key", tool: "app", sessions: 0 },
  { id: "plan", name: "Plan", tool: "claude", sessions: 3 },
];

describe("usage statistics", () => {
  it("puts every reply on its own local day and keeps empty days", () => {
    const s = summarize(
      [slot(at(22, 0), "key", 90), slot(at(20, 23), "plan", 190)],
      sources,
      "7",
      now,
    );
    expect(s.days).toHaveLength(7);
    expect(s.days.map((d) => d.tokens)).toEqual([0, 0, 0, 0, 200, 0, 100]);
    expect(s.days[0].start).toBe(rangeStart("7", now));
    expect(s.activeDays).toBe(2);
    expect(s.total.cached).toBe(2000);
  });

  it("keeps money that was paid apart from what a plan would have cost", () => {
    const s = summarize([slot(at(22), "key", 1000), slot(at(22), "plan", 5000)], sources, "7", now);
    expect(s.total.cost).toBeCloseTo(11.5 + 51.5);
    expect(s.total.paid).toBeCloseTo(11.5);
    expect(s.parts.output).toBe(2);
    expect(s.sources.map((x) => x.source.id)).toEqual(["plan", "key"]);
  });

  it("adds up one model over all accounts and leaves older days out", () => {
    const list = [
      slot(at(22), "key", 100, "m"),
      slot(at(21), "plan", 100, "m"),
      slot(at(2), "plan", 100, "m"),
      slot(at(22), "plan", 100, "own"),
    ];
    const s = summarize(list, sources, "7", now);
    expect(s.models.map((m) => [m.model, m.replies])).toEqual([
      ["m", 2],
      ["own", 1],
    ]);
    expect(s.total.unpriced).toBe(110);
  });

  it("turns long spans into weeks", () => {
    const old = new Date(2026, 5, 1, 9).getTime();
    const s = summarize([slot(old, "key", 90), slot(at(22), "key", 90)], sources, "all", now);
    expect(s.step).toBe(7);
    expect(s.days.reduce((n, d) => n + d.tokens, 0)).toBe(200);
    expect(s.days.at(-1)?.tokens).toBe(100);
  });

  it("counts days in a row, also when today is still empty", () => {
    const days = [10, 11, 12, 13, 20, 21].map((d) => slot(at(d, 9), "plan", 1));
    expect(habitsOf(days, now)).toMatchObject({ streak: 2, longest: 4, hour: 9 });
    expect(habitsOf(days, at(24)).streak).toBe(0);
    expect(habitsOf([], now)).toMatchObject({ streak: 0, longest: 0, hour: undefined });
  });

  it("picks round numbers for the axis", () => {
    expect(ticks(0)).toEqual([0]);
    expect(ticks(870)).toEqual([0, 500, 1000]);
    expect(ticks(100)).toEqual([0, 50, 100]);
  });
});
