import type { ModelInfo, ProviderKind } from "./types";

const ROUND = [16_000, 32_000, 64_000, 100_000, 200_000, 400_000, 600_000];
const BINARY = [8_192, 16_384, 32_768, 65_536, 131_072, 262_144, 524_288];

const SMALLEST: Partial<Record<ProviderKind, number>> = {
  claude_code: 100_000,
  codex: 32_000,
  ollama: 4_096,
  local: 4_096,
};

export function smallestWindow(kind: ProviderKind): number {
  return SMALLEST[kind] ?? 8_000;
}

export function windowSteps(model: ModelInfo): number[] {
  const local = model.providerKind === "ollama" || model.providerKind === "local";
  const top = model.maxContext ?? Math.max(model.contextWindow, local ? 262_144 : 200_000);
  const low = smallestWindow(model.providerKind);
  const steps = (local ? BINARY : ROUND).filter((n) => n >= low && n <= top * 0.85);
  return [...steps.slice(-4), top];
}

export function parseWindow(text: string): number | null {
  const m = /^([\d.,\s]+?)\s*([km])?$/i.exec(text.trim());
  if (!m) return null;
  const unit = m[2]?.toLowerCase();
  const digits = m[1].replace(/\s/g, "");
  const n = unit
    ? Number(digits.replace(",", ".")) * (unit === "m" ? 1_000_000 : 1_000)
    : Number(digits.replace(/[.,]/g, ""));
  return Number.isFinite(n) && n > 0 ? Math.round(n) : null;
}

export function fitWindow(model: ModelInfo, wanted: number): number {
  const low = smallestWindow(model.providerKind);
  return Math.min(Math.max(wanted, low), model.maxContext ?? wanted);
}
