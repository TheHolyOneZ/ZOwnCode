import { ArrowDown, ArrowRight, ArrowUp, ChevronDown, Plus, Trash2 } from "lucide-react";
import { useEffect } from "react";
import { Button } from "@/components/ui/button";
import {
  Menu,
  MenuContent,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuTrigger,
} from "@/components/ui/menu";
import { LIST, ROW } from "@/components/ui/page";
import { Segmented } from "@/components/ui/segmented";
import { Switch } from "@/components/ui/switch";
import { Tip } from "@/components/ui/tooltip";
import { EFFORT_LABEL } from "@/features/composer/EffortControl";
import { ModelPicker } from "@/features/composer/ModelPicker";
import { PROVIDER_LABEL, ProviderMark } from "@/features/composer/ProviderMark";
import { cn } from "@/lib/cn";
import {
  chainFrom,
  gapIn,
  hasTwinBefore,
  hasTwins,
  isHome,
  isPlan,
  nextEntry,
  paysPerUse,
  sameStandIn,
} from "@/lib/limits";
import {
  EFFORTS,
  type Effort,
  type LimitRules,
  type ProviderInfo,
  type StandIn,
} from "@/lib/types";
import { percentLeft } from "@/lib/usage";
import { moved } from "@/lib/workflows";
import { useChats, useModel } from "@/stores/chats";
import { useLimits } from "@/stores/limits";
import { tightest, usageBlocked, usePlanAccount } from "@/stores/plan";
import { useUi } from "@/stores/ui";
import { Group, Header, Row, Rows, Tag } from "./parts";

const FULL_AT = ["100", "95", "90", "80"] as const;
type FullAt = (typeof FULL_AT)[number];

const RISK =
  "OpenAI's terms forbid getting around limits, and Anthropic's limits are meant for one person's normal use, so an account could be blocked for it.";

const names = (list: ProviderInfo[]) =>
  new Intl.ListFormat("en", { type: "conjunction" }).format(list.map((p) => p.name));

function NobodyLeft({ rules, providers }: { rules: LimitRules; providers: ProviderInfo[] }) {
  const gap = gapIn(rules, providers);
  if (!gap || rules.wait) return null;
  const { stuck, helpers, fix } = gap;
  const again = fix.sameService !== rules.sameService;
  return (
    <div className="mt-3 flex flex-col items-start gap-2.5 rounded-card bg-amber/10 px-4 py-3 text-ui">
      <p className="text-fg">
        Nobody takes over from {names(stuck)} yet, so a chat still stops at the limit.
      </p>
      {helpers.length > 0 ? (
        <>
          {again && (
            <p className="max-w-[70ch] text-2xs leading-relaxed text-fg-3">
              This switches between accounts of the same service. {RISK}
            </p>
          )}
          <Button variant="secondary" size="sm" onClick={() => void useLimits.getState().save(fix)}>
            Let {names(helpers)} take over
          </Button>
        </>
      ) : (
        <p className="text-fg-3">
          Add another account or model below, or let the chat wait until the limit resets.
        </p>
      )}
    </div>
  );
}

export function Limits() {
  const rules = useLimits((s) => s.rules);
  const providers = useChats((s) => s.providers);
  const { load, save } = useLimits.getState();
  useEffect(() => void load(), [load]);

  return (
    <>
      <Header
        title="Limits"
        sub="When an account reaches its limit in the middle of a task, the next one in your list can carry on with it."
      />
      <Rows>
        <Row
          label="Carry on by itself"
          hint="Works in chats, plans and workflows. Images and videos are left alone."
        >
          <Switch
            aria-label="Carry on by itself"
            checked={rules.on}
            onCheckedChange={(on) => void save({ on })}
          />
        </Row>
      </Rows>
      {rules.on && (
        <>
          <NobodyLeft rules={rules} providers={providers} />
          <Order rules={rules} providers={providers} />
          <Group title="Rules" list>
            {hasTwins(providers) && (
              <Row
                label="Second account of the same service"
                hint={`“Never” uses only the first account of each service, “As listed” follows your order. ${RISK}`}
              >
                <Segmented<LimitRules["sameService"]>
                  className="shrink-0"
                  value={rules.sameService}
                  onChange={(sameService) => void save({ sameService })}
                  options={[
                    { value: "never", label: "Never" },
                    { value: "listed", label: "As listed" },
                    { value: "last", label: "Last" },
                    { value: "first", label: "First" },
                  ]}
                />
              </Row>
            )}
            <Row
              label="Switch at"
              hint="Below 100% an account keeps a reserve, and the switch happens between two messages instead of in the middle of one."
            >
              <Segmented<FullAt>
                className="shrink-0"
                value={String(rules.fullAt) as FullAt}
                onChange={(v) => void save({ fullAt: Number(v) })}
                options={FULL_AT.map((value) => ({ value, label: `${value}%` }))}
              />
            </Row>
            <Row
              label="When everything is full, wait"
              hint="Goes on by itself as soon as the first account resets. ZOwnCode has to stay open."
            >
              <Switch
                aria-label="When everything is full, wait"
                checked={rules.wait}
                onCheckedChange={(wait) => void save({ wait })}
              />
            </Row>
            <Row
              label="Also when a service is down"
              hint="Switches after several tries without an answer."
            >
              <Switch
                aria-label="Also when a service is down"
                checked={rules.outages}
                onCheckedChange={(outages) => void save({ outages })}
              />
            </Row>
            <Row
              label="Stay with the new model"
              hint="Off, the chat returns to its own model once that is free again."
            >
              <Switch
                aria-label="Stay with the new model"
                checked={rules.stay}
                onCheckedChange={(stay) => void save({ stay })}
              />
            </Row>
          </Group>
          <Preview rules={rules} providers={providers} />
        </>
      )}
    </>
  );
}

function Order({ rules, providers }: { rules: LimitRules; providers: ProviderInfo[] }) {
  const { save } = useLimits.getState();
  const openSettings = useUi((s) => s.openSettings);
  const models = useChats((s) => s.models);
  const order = rules.order.filter((s) => providers.some((p) => p.id === s.providerId));
  const listed = order.map((s) => providers.find((p) => p.id === s.providerId) as ProviderInfo);
  const usable = providers.filter((p) => p.enabled && models.some((m) => m.providerId === p.id));
  const add = (p: ProviderInfo) => {
    const next = nextEntry(p, models, order);
    if (next) void save({ order: [...order, next] });
  };
  const change = (i: number, next: StandIn) => {
    if (order.some((s, at) => at !== i && sameStandIn(s, next))) return;
    void save({ order: order.map((s, at) => (at === i ? next : s)) });
  };
  return (
    <Group
      title="Who carries on"
      hint="Tried from top to bottom. Full and signed-out accounts are skipped. Whoever carries on gets to read the chat so far."
    >
      {order.length > 0 ? (
        <ol className={LIST}>
          {order.map((s, i) => (
            <Entry
              key={`${s.providerId}/${s.modelId ?? ""}`}
              entry={s}
              provider={listed[i]}
              unused={rules.sameService === "never" && hasTwinBefore(listed, i)}
              first={i === 0}
              last={i === order.length - 1}
              onChange={(next) => change(i, next)}
              onMove={(by) => void save({ order: moved(order, i, i + by) })}
              onRemove={() => void save({ order: order.filter((_, at) => at !== i) })}
            />
          ))}
        </ol>
      ) : (
        <p className="text-ui text-fg-3">The list is empty, so tasks stop at a limit as before.</p>
      )}
      <Menu>
        <MenuTrigger asChild>
          <Button variant="ghost" size="sm" className="self-start">
            <Plus /> Add an account or model
          </Button>
        </MenuTrigger>
        <MenuContent className="max-h-[320px] w-[320px] overflow-y-auto">
          {usable.map((p) => (
            <MenuItem key={p.id} onSelect={() => add(p)}>
              <ProviderMark kind={p.kind} providerId={p.id} className="size-3.5" />
              <span className="min-w-0 flex-1 truncate">{p.name}</span>
              <span className="shrink-0 text-2xs text-fg-4">{note(p)}</span>
            </MenuItem>
          ))}
          <MenuItem onSelect={() => openSettings("providers")}>
            <Plus /> Connect something new
          </MenuItem>
        </MenuContent>
      </Menu>
    </Group>
  );
}

function note(p: ProviderInfo): string {
  if (isHome(p.kind)) return "On this computer";
  if (isPlan(p.kind)) return PROVIDER_LABEL[p.kind];
  return paysPerUse(p.kind) ? "Pay per use" : "Agent";
}

function State({ provider }: { provider: ProviderInfo }) {
  const account = usePlanAccount(provider.id);
  if (!provider.enabled) return <Tag tone="warn">Turned off</Tag>;
  if (account?.mismatch || (account && !account.status.signedIn))
    return <Tag tone="warn">Needs sign-in</Tag>;
  const usage = account?.status.usage;
  if (usageBlocked(usage)) return <Tag tone="bad">Full right now</Tag>;
  const top = tightest(usage);
  if (top) return <Tag>{percentLeft(top)}% left</Tag>;
  if (paysPerUse(provider.kind)) return <Tag tone="warn">Pay per use</Tag>;
  return isHome(provider.kind) ? <Tag>On this computer</Tag> : null;
}

function Entry({
  entry,
  provider,
  unused,
  first,
  last,
  onChange,
  onMove,
  onRemove,
}: {
  entry: StandIn;
  provider: ProviderInfo;
  unused: boolean;
  first: boolean;
  last: boolean;
  onChange: (s: StandIn) => void;
  onMove: (by: number) => void;
  onRemove: () => void;
}) {
  const { providerId, modelId } = entry;
  const model = useModel(modelId ? { providerId, modelId } : null);
  const efforts = EFFORTS.filter((e) => !model || model.efforts.includes(e));
  return (
    <li className={cn(ROW, "flex min-h-12 items-center gap-3 py-1.5 pr-2 pl-4")}>
      <ProviderMark
        kind={provider.kind}
        providerId={provider.id}
        className={cn("size-4 text-fg-2", !provider.enabled && "opacity-40")}
      />
      <div className="flex min-w-0 flex-1 flex-col">
        <span className="truncate text-ui text-fg">{provider.name}</span>
        {unused ? (
          <span className="flex items-center gap-1.5">
            <Tag>Not used, as another account of this service comes first</Tag>
            <Tip label={RISK}>
              <button
                type="button"
                onClick={() => void useLimits.getState().save({ sameService: "listed" })}
                className="text-2xs text-iris hover:underline"
              >
                Use it too
              </button>
            </Tip>
          </span>
        ) : (
          <State provider={provider} />
        )}
      </div>
      <ModelPicker
        value={{ providerId, modelId: modelId ?? "" }}
        only={(m) => m.providerId === providerId}
        auto={
          paysPerUse(provider.kind)
            ? undefined
            : {
                label: "Closest match",
                hint: "The same model, or the one most like it",
                on: !modelId,
                pick: () => onChange({ providerId, effort: entry.effort }),
              }
        }
        onChange={(m) => onChange({ ...entry, modelId: m.modelId })}
      />
      <Menu>
        <MenuTrigger asChild>
          <button
            type="button"
            className="flex h-7 w-[132px] shrink-0 items-center justify-between gap-1.5 rounded-ctl px-2 text-ui text-fg-3 transition-colors hover:bg-glass-2 hover:text-fg data-[state=open]:bg-glass-2"
          >
            {entry.effort ? `Thinking: ${EFFORT_LABEL[entry.effort]}` : "Same thinking"}
            <ChevronDown className="size-3 text-fg-4" strokeWidth={2.2} />
          </button>
        </MenuTrigger>
        <MenuContent align="end">
          <MenuRadioGroup
            value={entry.effort ?? "same"}
            onValueChange={(v) =>
              onChange({ ...entry, effort: v === "same" ? undefined : (v as Effort) })
            }
          >
            <MenuRadioItem value="same">Same as in the chat</MenuRadioItem>
            {efforts.map((e) => (
              <MenuRadioItem key={e} value={e}>
                {EFFORT_LABEL[e]}
              </MenuRadioItem>
            ))}
          </MenuRadioGroup>
        </MenuContent>
      </Menu>
      <div className="flex shrink-0 items-center">
        <Tool label={`Move ${provider.name} up`} disabled={first} onClick={() => onMove(-1)}>
          <ArrowUp />
        </Tool>
        <Tool label={`Move ${provider.name} down`} disabled={last} onClick={() => onMove(1)}>
          <ArrowDown />
        </Tool>
        <Tool label={`Remove ${provider.name}`} onClick={onRemove}>
          <Trash2 />
        </Tool>
      </div>
    </li>
  );
}

function Tool({
  label,
  disabled,
  onClick,
  children,
}: {
  label: string;
  disabled?: boolean;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <Tip label={label}>
      <button
        type="button"
        aria-label={label}
        disabled={disabled}
        onClick={onClick}
        className="grid size-6 place-items-center rounded-[5px] text-fg-4 transition-colors enabled:hover:bg-glass-2 enabled:hover:text-fg disabled:opacity-30 [&_svg]:size-3.5"
      >
        {children}
      </button>
    </Tip>
  );
}

function Preview({ rules, providers }: { rules: LimitRules; providers: ProviderInfo[] }) {
  const sources = providers.filter((p) => p.enabled && isPlan(p.kind)).slice(0, 6);
  if (sources.length === 0) return null;
  return (
    <Group title="What this means for your accounts" list>
      {sources.map((from) => {
        const chain = chainFrom(from, rules, providers);
        return (
          <div
            key={from.id}
            className={cn(ROW, "flex min-h-10 flex-wrap items-center gap-x-2 gap-y-1 px-4 py-2")}
          >
            <span className="text-ui text-fg-3">{from.name}</span>
            {chain.map((p) => (
              <span key={p.id} className="flex items-center gap-2 text-ui text-fg">
                <ArrowRight className="size-3 text-fg-4" aria-label="then" />
                {p.name}
              </span>
            ))}
            {(rules.wait || chain.length === 0) && (
              <span className="flex items-center gap-2 text-ui text-fg-3">
                <ArrowRight className="size-3 text-fg-4" aria-label="then" />
                {rules.wait ? "waits for the first reset" : "stops, as nothing in the list fits"}
              </span>
            )}
          </div>
        );
      })}
    </Group>
  );
}
