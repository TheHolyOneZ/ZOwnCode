import { describe, expect, it } from "vitest";
import { fitWindow, parseWindow, windowSteps } from "./contextWindow";
import type { ModelInfo } from "./types";

const model = (
  providerKind: ModelInfo["providerKind"],
  contextWindow: number,
  maxContext?: number,
) => ({ providerKind, contextWindow, maxContext }) as ModelInfo;

describe("context window", () => {
  it("reads sizes the way people write them", () => {
    expect(parseWindow("400k")).toBe(400_000);
    expect(parseWindow("0.5 M")).toBe(500_000);
    expect(parseWindow("250,000")).toBe(250_000);
    expect(parseWindow("250.000")).toBe(250_000);
    expect(parseWindow("lots")).toBeNull();
    expect(parseWindow("")).toBeNull();
  });

  it("offers sizes up to what the model can do", () => {
    expect(windowSteps(model("claude_code", 400_000, 1_000_000))).toEqual([
      100_000, 200_000, 400_000, 600_000, 1_000_000,
    ]);
    expect(windowSteps(model("ollama", 32_768, 262_144))).toEqual([
      16_384, 32_768, 65_536, 131_072, 262_144,
    ]);
    expect(windowSteps(model("gemini", 32_000, 32_000))).toEqual([16_000, 32_000]);
  });

  it("keeps a typed size inside the limits", () => {
    const claude = model("claude_code", 400_000, 1_000_000);
    expect(fitWindow(claude, 5_000)).toBe(100_000);
    expect(fitWindow(claude, 9_000_000)).toBe(1_000_000);
    expect(fitWindow(model("openai_compat", 32_000), 500_000)).toBe(500_000);
  });
});
