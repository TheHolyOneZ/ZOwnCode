import { useEffect, useMemo } from "react";
import { create } from "zustand";
import { ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import { type Stats, summarize } from "@/lib/stats";
import type { ModelInfo, ModelPrice, ModelRef, UsageReport } from "@/lib/types";
import { useChats } from "./chats";

const FRESH = 20_000;
const EVERY = 60_000;

interface UsageState {
  report: UsageReport | null;
  at: number;
  failed: boolean;
  prices: Record<string, ModelPrice>;
  load: (force?: boolean) => Promise<void>;
  loadPrices: () => Promise<void>;
}

let running: Promise<void> | null = null;

export const useUsage = create<UsageState>()((set, get) => ({
  report: null,
  at: 0,
  failed: false,
  prices: {},

  load: async (force = false) => {
    if (!inTauri) return set({ report: { slots: [], sources: [], chats: [], work: [] } });
    if (!force && get().report && Date.now() - get().at < FRESH) return;
    running ??= ipc
      .usageReport(0)
      .then((report) => set({ report, at: Date.now(), failed: false }))
      .catch((e) => {
        console.error("usage not read", e);
        set({ failed: true });
      })
      .finally(() => {
        running = null;
      });
    await running;
  },

  loadPrices: async () => {
    if (!inTauri) return;
    const prices = await ipc.listPrices().catch(() => null);
    if (prices) set({ prices });
  },
}));

export function useUsageReport(): UsageReport | null {
  const report = useUsage((s) => s.report);
  const busy = useChats((s) => s.chats.filter((c) => c.status === "running").length);
  // biome-ignore lint/correctness/useExhaustiveDependencies: a finished run adds to the numbers
  useEffect(() => {
    void useUsage.getState().load();
    const timer = setInterval(() => {
      if (document.visibilityState === "visible") void useUsage.getState().load();
    }, EVERY);
    return () => clearInterval(timer);
  }, [busy]);
  return report;
}

const CALM_START = 10_000;
const NOW_AND_THEN = 5 * EVERY;

export function useToday(): Stats | null {
  const report = useUsage((s) => s.report);
  const busy = useChats((s) => s.chats.filter((c) => c.status === "running").length);
  // biome-ignore lint/correctness/useExhaustiveDependencies: a finished run adds to the numbers
  useEffect(() => {
    const look = () => {
      if (document.visibilityState === "visible") void useUsage.getState().load();
    };
    const first = setTimeout(look, useUsage.getState().report ? 2000 : CALM_START);
    const timer = setInterval(look, NOW_AND_THEN);
    return () => {
      clearTimeout(first);
      clearInterval(timer);
    };
  }, [busy]);
  return useMemo(
    () => report && summarize(report.slots, report.sources, "1", undefined, report.work),
    [report],
  );
}

export interface Priced {
  price: ModelPrice;
  plan: boolean;
}

const keyOf = (m: ModelRef) => `${m.providerId}/${m.modelId}`;

export function pricedBy(
  prices: Record<string, ModelPrice>,
  models: ModelInfo[],
  ref: ModelRef | undefined,
): Priced | undefined {
  if (!ref) return undefined;
  const own = models.find((m) => m.providerId === ref.providerId && m.modelId === ref.modelId);
  if (own?.price) return { price: own.price, plan: false };
  const listed = prices[keyOf(ref)];
  return listed && { price: listed, plan: true };
}

window.addEventListener("zown:models", () => void useUsage.getState().loadPrices());
