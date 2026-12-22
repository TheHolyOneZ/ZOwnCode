import { formatPrice } from "./format";
import type { ModelInfo, ModelRef } from "./types";

const LARGE_GROUP = 24;
const PREVIEW = 8;

export interface ModelGroup {
  providerId: string;
  models: ModelInfo[];
  hidden: number;
  onlyOlder: boolean;
}

export function findModel(
  models: ModelInfo[],
  ref: ModelRef | null | undefined,
): ModelInfo | undefined {
  if (!ref) return undefined;
  return (
    models.find((m) => m.providerId === ref.providerId && m.modelId === ref.modelId) ??
    models.find((m) => m.providerId === ref.providerId && m.providerKind === "acp")
  );
}

export function plainName(modelId: string): string {
  const claude = /^claude-([a-z]+)-(\d+)(?:-(\d{1,2}))?(?:-\d{8})?$/.exec(modelId);
  if (!claude) return modelId;
  const [, family, major, minor] = claude;
  return `Claude ${family[0].toUpperCase()}${family.slice(1)} ${minor ? `${major}.${minor}` : major}`;
}

export function matches(m: ModelInfo, query: string): boolean {
  const hay = `${m.label} ${m.modelId}`.toLowerCase();
  return query
    .toLowerCase()
    .split(/\s+/)
    .every((w) => hay.includes(w));
}

export function groupModels(
  models: ModelInfo[],
  query: string,
  opened: ReadonlySet<string>,
  keep?: string,
): ModelGroup[] {
  const q = query.trim();
  const map = new Map<string, ModelInfo[]>();
  for (const m of models) {
    if (q && !matches(m, q)) continue;
    const list = map.get(m.providerId);
    if (list) list.push(m);
    else map.set(m.providerId, [m]);
  }
  return [...map].map(([providerId, list]) => {
    const rank = (m: ModelInfo) => (m.favorite ? 0 : m.older ? 2 : 1);
    const sorted = [...list].sort((a, b) => rank(a) - rank(b));
    const large = sorted.length > LARGE_GROUP;
    if (opened.has(providerId) || (q && !large))
      return { providerId, models: sorted, hidden: 0, onlyOlder: false };
    const shown = sorted.filter(
      (m, i) =>
        m.favorite || `${m.providerId}/${m.modelId}` === keep || (large ? i < PREVIEW : !m.older),
    );
    return {
      providerId,
      models: shown,
      hidden: sorted.length - shown.length,
      onlyOlder: !large,
    };
  });
}

export function priceLine(m: ModelInfo): string | null {
  if (!m.price) return null;
  if (m.price.input === 0 && m.price.output === 0) return "Free";
  return `${formatPrice(m.price.input)} in, ${formatPrice(m.price.output)} out per million tokens`;
}
