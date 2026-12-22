import type { Brand } from "./brandPaths";
import type { ProviderKind } from "./types";

export const KIND_BRAND: Partial<Record<ProviderKind, Brand>> = {
  claude_code: "claude",
  anthropic: "anthropic",
  codex: "openai",
  openai: "openai",
  gemini: "gemini",
  ollama: "ollama",
};

const HOSTS: [string, Brand][] = [
  ["openrouter.ai", "openrouter"],
  ["groq.com", "groq"],
  ["deepseek.com", "deepseek"],
  ["mistral.ai", "mistral"],
  ["x.ai", "xai"],
  ["cerebras.ai", "cerebras"],
  ["together.xyz", "together"],
  ["together.ai", "together"],
  ["fireworks.ai", "fireworks"],
  ["moonshot.ai", "moonshot"],
  ["moonshot.cn", "moonshot"],
  ["z.ai", "zai"],
  ["bigmodel.cn", "zai"],
  ["aliyuncs.com", "qwen"],
  ["huggingface.co", "huggingface"],
  ["nvidia.com", "nvidia"],
  ["cohere.com", "cohere"],
  ["cohere.ai", "cohere"],
  ["azure.com", "microsoft"],
  ["googleapis.com", "google"],
  ["openai.com", "openai"],
  ["anthropic.com", "anthropic"],
];

const LOCAL_PORTS: Record<string, Brand> = { "1234": "lmstudio", "8000": "vllm" };

export function brandOfHost(url: string | undefined): Brand | undefined {
  if (!url) return undefined;
  let at: URL;
  try {
    at = new URL(url);
  } catch {
    return undefined;
  }
  const host = at.hostname.toLowerCase();
  if (host === "localhost" || host === "127.0.0.1") return LOCAL_PORTS[at.port];
  return HOSTS.find(([h]) => host === h || host.endsWith(`.${h}`))?.[1];
}

const FAMILIES: [RegExp, Brand][] = [
  [/claude/, "claude"],
  [/gemini/, "gemini"],
  [/gemma|palm/, "google"],
  [/deepseek/, "deepseek"],
  [/qwen|qwq/, "qwen"],
  [/llama/, "meta"],
  [/mi[sx]tral|codestral|devstral|magistral|ministral/, "mistral"],
  [/grok/, "xai"],
  [/kimi|moonshot/, "moonshot"],
  [/(^|[/-])glm/, "zai"],
  [/nemotron/, "nvidia"],
  [/(^|[/-])phi-?\d/, "microsoft"],
  [/command-(r|a)|cohere|aya-/, "cohere"],
  [/(^|[/-])(gpt|chatgpt|o[1345])(-|$)/, "openai"],
];

export function brandOfModel(modelId: string | undefined): Brand | undefined {
  const id = modelId?.toLowerCase();
  return id ? FAMILIES.find(([re]) => re.test(id))?.[1] : undefined;
}
