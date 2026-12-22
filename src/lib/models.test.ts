import { describe, expect, it } from "vitest";
import { formatMoney, formatPrice, usageCost } from "./format";
import { findModel, groupModels, plainName, priceLine } from "./models";
import type { ModelInfo } from "./types";

const model = (i: number, extra: Partial<ModelInfo> = {}): ModelInfo => ({
  providerId: "p",
  providerKind: "openai_compat",
  modelId: `vendor/model-${i}`,
  label: `Model ${i}`,
  contextWindow: 32_768,
  caps: { tools: true, thinking: false, vision: false },
  efforts: ["off"],
  favorite: false,
  older: false,
  ...extra,
});

describe("models", () => {
  it("shortens long lists but keeps stars and the current model", () => {
    const list = Array.from({ length: 100 }, (_, i) => model(i, { favorite: i === 90 }));
    const [g] = groupModels(list, "", new Set(), "p/vendor/model-70");
    expect(g.models[0].label).toBe("Model 90");
    expect(g.models.some((m) => m.label === "Model 70")).toBe(true);
    expect(g.models.length + g.hidden).toBe(100);
    expect(groupModels(list, "", new Set(["p"]))[0].hidden).toBe(0);
    expect(groupModels(list, "vendor 42", new Set())[0].models.map((m) => m.label)).toEqual([
      "Model 42",
    ]);
  });

  it("keeps older models out of the way until they're asked for", () => {
    const list = [model(1, { older: true }), model(2), model(3, { older: true, favorite: true })];
    const labels = (q: string, opened: string[], keep?: string) =>
      groupModels(list, q, new Set(opened), keep)[0].models.map((m) => m.label);
    expect(labels("", [])).toEqual(["Model 3", "Model 2"]);
    expect(groupModels(list, "", new Set())[0].hidden).toBe(1);
    expect(labels("", ["p"])).toEqual(["Model 3", "Model 2", "Model 1"]);
    expect(labels("", [], "p/vendor/model-1")).toContain("Model 1");
    expect(labels("model 1", [])).toEqual(["Model 1"]);
  });

  it("finds an agent's model again after its list changed", () => {
    const agent = model(1, { providerId: "agent-x", providerKind: "acp", modelId: "large" });
    const list = [model(1), agent];
    expect(findModel(list, { providerId: "agent-x", modelId: "default" })).toBe(agent);
    expect(findModel(list, { providerId: "p", modelId: "gone" })).toBeUndefined();
    expect(findModel(list, null)).toBeUndefined();
  });

  it("works out what a reply cost", () => {
    const price = { input: 4, output: 20, cacheRead: 0.2 };
    const usage = {
      inputTokens: 100_000,
      outputTokens: 10_000,
      cacheReadTokens: 1_000_000,
      cacheWriteTokens: 0,
    };
    expect(usageCost(usage, price)).toBeCloseTo(0.8);
    expect(formatMoney(0.004)).toBe("<$0.01");
    expect(formatPrice(0.105)).toBe("$0.105");
    expect(priceLine(model(1, { price }))).toBe("$4 in, $20 out per million tokens");
  });

  it("names Claude models that are not in the list", () => {
    expect(plainName("claude-sonnet-5-6")).toBe("Claude Sonnet 5.6");
    expect(plainName("claude-haiku-4-5-20251001")).toBe("Claude Haiku 4.5");
    expect(plainName("claude-opus-5")).toBe("Claude Opus 5");
    expect(plainName("gpt-5.5")).toBe("gpt-5.5");
  });
});
