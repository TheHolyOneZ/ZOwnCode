import type { ModelInfo, ModelRef, ProviderInfo } from "@/lib/types";
import { isHome } from "./limits";

export interface Alternative {
  provider: ProviderInfo;
  model: ModelInfo;
  same: boolean;
}

const best = (list: ModelInfo[]): ModelInfo | undefined =>
  list
    .filter((m) => m.caps.tools && !m.older)
    .sort((a, b) => Number(b.favorite) - Number(a.favorite))[0];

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
      const model = same ?? kin ?? best(list);
      return model ? [{ provider: p, model, same: !!same }] : [];
    })
    .sort(
      (a, b) =>
        Number(b.same) - Number(a.same) ||
        Number(b.provider.kind === from?.providerKind) -
          Number(a.provider.kind === from?.providerKind) ||
        Number(isHome(a.provider.kind)) - Number(isHome(b.provider.kind)),
    )
    .slice(0, limit);
}
