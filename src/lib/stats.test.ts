import { describe, expect, it } from "vitest";
import { rangeStart, summarize, ticks } from "./stats";
import type { ModelInfo, UsageSlot } from "./types";

const now = new Date(2026, 11, 22, 15).getTime();
const at = (day: number, hour = 12) => new Date(2026, 11, day, hour).getTime();
const slot = (when: number, modelId: string, input: number): UsageSlot => ({
  at: when,
  providerId: modelId === "plan" ? "claude" : "api",
  modelId,
  replies: 1,
  usage: { inputTokens: input, outputTokens: 10, cacheReadTokens: 1000, cacheWriteTokens: 0 },
});
const price = { input: 1, output: 10, cacheRead: 0.1, cacheWrite: 1 };
const models = [
  { providerId: "api", modelId: "paid", providerKind: "openai", price },
  { providerId: "claude", modelId: "plan", providerKind: "claude_code", price },
] as unknown as ModelInfo[];

describe("usage statistics", () => {
  it("puts every reply on its own local day and keeps empty days", () => {
    const s = summarize(
      [slot(at(22, 0), "paid", 90), slot(at(20, 23), "plan", 190)],
      models,
      "7",
      now,
    );
    expect(s.days).toHaveLength(7);
    expect(s.days.map((d) => d.tokens)).toEqual([0, 0, 0, 0, 200, 0, 100]);
    expect(s.days[0].start).toBe(rangeStart("7", now));
    expect(s.activeDays).toBe(2);
    expect(s.total.cached).toBe(2000);
  });

  it("only counts money where money is paid", () => {
    const s = summarize([slot(at(22), "paid", 1000), slot(at(22), "plan", 5000)], models, "7", now);
    expect(s.total.cost).toBeCloseTo((1000 * 1 + 10 * 10 + 1000 * 0.1) / 1e6);
    expect(s.models.map((m) => [m.modelId, m.priced])).toEqual([
      ["plan", false],
      ["paid", true],
    ]);
  });

  it("turns long spans into weeks", () => {
    const old = new Date(2026, 5, 1, 9).getTime();
    const s = summarize([slot(old, "paid", 90), slot(at(22), "paid", 90)], models, "all", now);
    expect(s.step).toBe(7);
    expect(s.days.reduce((n, d) => n + d.tokens, 0)).toBe(200);
    expect(s.days.at(-1)?.tokens).toBe(100);
  });

  it("picks round numbers for the axis", () => {
    expect(ticks(0)).toEqual([0]);
    expect(ticks(870)).toEqual([0, 500, 1000]);
    expect(ticks(100)).toEqual([0, 50, 100]);
  });
});
