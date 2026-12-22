import { describe, expect, it } from "vitest";
import { brandOfHost, brandOfModel } from "./brands";

describe("brands", () => {
  it("knows a service by its address, sub-domains included", () => {
    expect(brandOfHost("https://openrouter.ai/api/v1")).toBe("openrouter");
    expect(brandOfHost("https://api.groq.com/openai/v1")).toBe("groq");
    expect(brandOfHost("https://api.x.ai/v1")).toBe("xai");
    expect(brandOfHost("https://api.z.ai/v1")).toBe("zai");
    expect(brandOfHost("http://localhost:1234/v1")).toBe("lmstudio");
  });

  it("does not guess for other addresses", () => {
    expect(brandOfHost("https://notgroq.com/v1")).toBeUndefined();
    expect(brandOfHost("https://groq.com.example.org/v1")).toBeUndefined();
    expect(brandOfHost("http://localhost:8080/v1")).toBeUndefined();
    expect(brandOfHost("not an address")).toBeUndefined();
    expect(brandOfHost(undefined)).toBeUndefined();
  });

  it("knows a model by its family", () => {
    expect(brandOfModel("anthropic/claude-sonnet-5.6")).toBe("claude");
    expect(brandOfModel("qwen3.5:9b")).toBe("qwen");
    expect(brandOfModel("deepseek-r1-distill-llama-70b")).toBe("deepseek");
    expect(brandOfModel("meta-llama/llama-4-scout")).toBe("meta");
    expect(brandOfModel("openai/gpt-oss-120b")).toBe("openai");
    expect(brandOfModel("o3-mini")).toBe("openai");
    expect(brandOfModel("phi-4")).toBe("microsoft");
    expect(brandOfModel("mock/model-3")).toBeUndefined();
  });
});
