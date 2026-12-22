import type { ModelInfo, ModelRef, ProviderInfo } from "@/lib/types";

export interface Alternative {
  provider: ProviderInfo;
  model: ModelInfo;
  same: boolean;
}

export function alternatives(
  current: ModelRef,
  models: ModelInfo[],
  providers: ProviderInfo[],
  skip: (providerId: string) => boolean = () => false,
  limit = 3,
): Alternative[] {
  const from = models.find(
    (x) => x.providerId === current.providerId && x.modelId === current.modelId,
  );
  return providers
    .filter((p) => p.enabled && p.id !== current.providerId && !skip(p.id))
    .flatMap((p) => {
      const list = models.filter((x) => x.providerId === p.id);
      const same = list.find((x) => x.modelId === current.modelId);
      const kin = from && p.kind === from.providerKind ? list[0] : undefined;
      const model = same ?? kin;
      return model ? [{ provider: p, model, same: !!same }] : [];
    })
    .sort((a, b) => Number(b.same) - Number(a.same))
    .slice(0, limit);
}
