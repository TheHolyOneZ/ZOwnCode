import { describe, expect, it } from "vitest";
import { chainFrom, hasTwins, NO_RULES, nextEntry, paysPerUse, sameService } from "./limits";
import type { LimitRules, ModelInfo, ProviderInfo, ProviderKind } from "./types";

const provider = (id: string, kind: ProviderKind, baseUrl = ""): ProviderInfo => ({
  id,
  kind,
  name: id,
  baseUrl,
  hasKey: true,
  enabled: true,
});

const providers = [
  provider("c1", "claude_code"),
  provider("c2", "claude_code"),
  provider("gpt", "codex"),
  provider("own", "ollama"),
  { ...provider("off", "codex"), enabled: false },
];
const rules = (patch: Partial<LimitRules> = {}): LimitRules => ({
  ...NO_RULES,
  on: true,
  order: ["c1", "c2", "off", "gpt", "own", "gone"].map((providerId) => ({ providerId })),
  ...patch,
});
const ids = (from: number, r: LimitRules) =>
  chainFrom(providers[from], r, providers).map((p) => p.id);

describe("who carries on", () => {
  it("leaves out accounts of the same service unless asked", () => {
    expect(NO_RULES.on).toBe(false);
    expect(ids(0, rules())).toEqual(["gpt", "own"]);
    expect(ids(0, rules({ sameService: "first" }))).toEqual(["c2", "gpt", "own"]);
    expect(ids(0, rules({ sameService: "last" }))).toEqual(["gpt", "own", "c2"]);
    expect(ids(2, rules())).toEqual(["c1", "own"]);
    expect(ids(2, rules({ sameService: "last" }))).toEqual(["c1", "c2", "own"]);
  });

  it("offers another model of the same account only when one is chosen", () => {
    const order = [{ providerId: "c1", modelId: "haiku" }, { providerId: "gpt" }];
    expect(ids(0, rules({ order }))).toEqual(["c1", "gpt"]);
  });

  it("names the model of a service that costs money", () => {
    const model = (providerId: string, modelId: string, favorite = false) =>
      ({
        providerId,
        modelId,
        favorite,
        older: false,
        caps: { tools: modelId !== "plain", thinking: true, vision: true },
      }) as ModelInfo;
    const key = provider("key", "openai");
    const models = [
      model("key", "plain", true),
      model("key", "big"),
      model("key", "small", true),
      model("c1", "opus"),
    ];
    expect(nextEntry(key, models, [])).toEqual({ providerId: "key", modelId: "small" });
    expect(nextEntry(key, models, [{ providerId: "key", modelId: "small" }])).toEqual({
      providerId: "key",
      modelId: "big",
    });
    expect(nextEntry(providers[0], models, [])).toEqual({ providerId: "c1" });
    const both = [{ providerId: "c1" }, { providerId: "c1", modelId: "opus" }];
    expect(nextEntry(providers[0], models, both)).toBeNull();
  });

  it("knows which services belong together and which cost money", () => {
    const a = provider("a", "openai_compat", "https://one.example");
    const b = provider("b", "openai_compat", "https://two.example");
    expect(sameService(a, b)).toBe(false);
    expect(sameService(a, { ...a, id: "c" })).toBe(true);
    expect(hasTwins(providers)).toBe(true);
    expect(hasTwins(providers.slice(1))).toBe(false);
    expect(paysPerUse("anthropic")).toBe(true);
    expect(paysPerUse("codex")).toBe(false);
    expect(paysPerUse("ollama")).toBe(false);
  });
});
