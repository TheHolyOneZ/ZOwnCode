import type { LimitRules, ModelInfo, ProviderInfo, ProviderKind, StandIn } from "./types";

const PLANS: ProviderKind[] = ["claude_code", "codex"];
const HOME: ProviderKind[] = ["ollama", "local"];

export const NO_RULES: LimitRules = {
  on: false,
  order: [],
  sameService: "never",
  fullAt: 100,
  outages: false,
  wait: false,
  stay: false,
};

export const isPlan = (kind: ProviderKind) => PLANS.includes(kind);
export const isHome = (kind: ProviderKind) => HOME.includes(kind);
export const paysPerUse = (kind: ProviderKind) => !isPlan(kind) && !isHome(kind) && kind !== "acp";

export function sameService(a: ProviderInfo, b: ProviderInfo): boolean {
  if (a.kind !== b.kind || a.kind === "acp" || isHome(a.kind)) return false;
  return a.kind !== "openai_compat" || a.baseUrl === b.baseUrl;
}

export const hasTwinBefore = (list: ProviderInfo[], at: number, p = list[at]) =>
  list.slice(0, at).some((x) => x.id !== p.id && sameService(x, p));

export function chainFrom(
  from: ProviderInfo,
  rules: LimitRules,
  providers: ProviderInfo[],
): ProviderInfo[] {
  const rows = rules.order.flatMap((s) => {
    const p = providers.find((x) => x.id === s.providerId && x.enabled);
    return p && (p.id !== from.id || s.modelId) ? [p] : [];
  });
  if (rules.sameService === "listed") return once(rows);
  const twin = (p: ProviderInfo) => p.id !== from.id && sameService(from, p);
  const others = rows.filter((p) => !twin(p));
  const firsts = others.filter((p, i) => !hasTwinBefore(others, i, p));
  const twins = rows.filter(twin);
  const all =
    rules.sameService === "first"
      ? [...twins, ...others]
      : rules.sameService === "last"
        ? [...others, ...twins]
        : firsts;
  return once(all);
}

export const saysLimit = (message: string) =>
  /usage limit|rate.?limit|limit reached|quota|credit balance|out of extra usage|you've (hit|reached) your/i.test(
    message,
  );

export interface Gap {
  stuck: ProviderInfo[];
  helpers: ProviderInfo[];
  fix: Pick<LimitRules, "order" | "sameService">;
}

export function gapIn(rules: LimitRules, providers: ProviderInfo[]): Gap | null {
  const plans = providers.filter((p) => p.enabled && isPlan(p.kind));
  const stuckBy = (r: LimitRules) => plans.filter((p) => chainFrom(p, r, providers).length === 0);
  const stuck = rules.on ? stuckBy(rules) : [];
  if (stuck.length === 0) return null;
  const missing = plans.filter((p) => !rules.order.some((s) => s.providerId === p.id));
  const order = [...rules.order, ...missing.map((p) => ({ providerId: p.id }))];
  const enough = stuckBy({ ...rules, order }).length === 0;
  const fix = { order, sameService: enough ? rules.sameService : ("listed" as const) };
  if (stuckBy({ ...rules, ...fix }).length === stuck.length)
    return { stuck, helpers: [], fix: { order: rules.order, sameService: rules.sameService } };
  const helpers = stuck.flatMap((p) => chainFrom(p, { ...rules, ...fix }, providers));
  return { stuck, helpers: once(helpers), fix };
}

const once = (list: ProviderInfo[]) =>
  list.filter((p, i) => list.findIndex((x) => x.id === p.id) === i);

export function nextEntry(
  provider: ProviderInfo,
  models: ModelInfo[],
  order: StandIn[],
): StandIn | null {
  const loose: StandIn = { providerId: provider.id };
  const taken = (s: StandIn) => order.some((x) => sameStandIn(x, s));
  if (!paysPerUse(provider.kind) && !taken(loose)) return loose;
  const own = models
    .filter((m) => m.providerId === provider.id && !taken({ ...loose, modelId: m.modelId }))
    .sort(
      (a, b) =>
        Number(b.caps.tools) - Number(a.caps.tools) ||
        Number(b.favorite) - Number(a.favorite) ||
        Number(a.older) - Number(b.older),
    );
  return own[0] ? { ...loose, modelId: own[0].modelId } : null;
}

export const hasTwins = (providers: ProviderInfo[]) =>
  providers.some(
    (a) => a.enabled && providers.some((b) => b.enabled && b.id !== a.id && sameService(a, b)),
  );

export const sameStandIn = (a: StandIn, b: StandIn) =>
  a.providerId === b.providerId && (a.modelId ?? "") === (b.modelId ?? "");
