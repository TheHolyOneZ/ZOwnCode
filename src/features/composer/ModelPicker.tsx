import { ArrowUp, Brain, Check, ChevronDown, Eye, Search, Star, Wrench } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { Meter, meterTone } from "@/components/ui/meter";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { cn } from "@/lib/cn";
import { formatContext } from "@/lib/format";
import { findModel, groupModels, priceLine } from "@/lib/models";
import { behind, joined } from "@/lib/plan";
import type { ModelInfo, ModelRef } from "@/lib/types";
import { leftLine, percentLeft } from "@/lib/usage";
import { useChats } from "@/stores/chats";
import { tightest, usageBlocked, usePlan } from "@/stores/plan";
import { useUi } from "@/stores/ui";
import { useOpenRequest } from "./commands";
import { PROVIDER_LABEL, ProviderMark } from "./ProviderMark";

export function useAccountLabel() {
  const providers = useChats((s) => s.providers);
  return (m: Pick<ModelInfo, "providerId" | "providerKind">): string | null => {
    const siblings = providers.filter((p) => p.kind === m.providerKind);
    if (m.providerKind === "openai_compat" || m.providerKind === "acp")
      return providers.find((p) => p.id === m.providerId)?.name ?? null;
    if (siblings.length < 2) return null;
    return providers.find((p) => p.id === m.providerId)?.name ?? null;
  };
}

export function ModelPicker({
  value,
  onChange,
  only,
  auto,
}: {
  value: ModelRef;
  onChange: (m: ModelRef) => void;
  only?: (m: ModelInfo) => boolean;
  auto?: { label: string; hint: string; on: boolean; pick: () => void };
}) {
  const known = useChats((s) => s.models);
  const models = useMemo(() => (only ? known.filter(only) : known), [known, only]);
  const accounts = usePlan((s) => s.accounts);
  const openSettings = useUi((s) => s.openSettings);
  const accountLabel = useAccountLabel();
  const [open, setOpen] = useState(false);
  const [q, setQ] = useState("");
  const [active, setActive] = useState(0);
  const [opened, setOpened] = useState<ReadonlySet<string>>(new Set());
  const listRef = useRef<HTMLDivElement>(null);
  const current = findModel(models, value);
  const currentAccount = current ? accountLabel(current) : null;

  const currentKey = current
    ? `${current.providerId}/${current.modelId}`
    : `${value.providerId}/${value.modelId}`;
  const groups = useMemo(
    () => (open ? groupModels(models, q, opened, currentKey) : []),
    [open, models, q, opened, currentKey],
  );
  const flat = useMemo(() => groups.flatMap((g) => g.models), [groups]);

  useEffect(() => {
    if (!open) return;
    const frame = requestAnimationFrame(() =>
      listRef.current
        ?.querySelector(`[data-index="${active}"]`)
        ?.scrollIntoView({ block: "nearest" }),
    );
    return () => cancelAnimationFrame(frame);
  }, [open, active]);

  const toggle = (o: boolean) => {
    setOpen(o);
    if (!o) return;
    setQ("");
    setOpened(new Set());
    const all = groupModels(models, "", new Set(), currentKey).flatMap((g) => g.models);
    setActive(Math.max(0, all.indexOf(current as ModelInfo)));
    void usePlan.getState().refreshUsage();
  };
  useOpenRequest("model", () => !only && toggle(true));

  const choose = (m: ModelInfo) => {
    onChange({ providerId: m.providerId, modelId: m.modelId });
    setOpen(false);
  };

  const onKeyDown = (e: React.KeyboardEvent) => {
    const step = { ArrowDown: 1, ArrowUp: -1, PageDown: 8, PageUp: -8 }[e.key];
    if (step) {
      e.preventDefault();
      setActive((i) => Math.min(flat.length - 1, Math.max(0, i + step)));
    } else if (e.key === "Enter" && flat[active]) {
      e.preventDefault();
      choose(flat[active]);
    }
  };
  let index = -1;
  const old = behind(accounts);

  return (
    <Popover open={open} onOpenChange={toggle}>
      <PopoverTrigger asChild>
        <button
          type="button"
          title={currentAccount ? `${current?.label}, ${currentAccount}` : undefined}
          className="flex h-7 min-w-14 items-center gap-1.5 rounded-ctl px-2 text-ui text-fg-2 transition-colors hover:bg-glass-2 hover:text-fg data-[state=open]:bg-glass-2 data-[state=open]:text-fg"
        >
          {current && (
            <ProviderMark
              kind={current.providerKind}
              providerId={current.providerId}
              modelId={current.modelId}
              className="size-3.5"
            />
          )}
          <span className="max-w-[170px] truncate">
            {auto?.on ? auto.label : (current?.label ?? "Choose a model")}
          </span>
          <ChevronDown className="size-3 shrink-0 text-fg-4" strokeWidth={2.2} />
        </button>
      </PopoverTrigger>
      <PopoverContent className="w-[380px] overflow-hidden p-0" onKeyDown={onKeyDown}>
        <div className="flex shrink-0 items-center gap-2 border-b border-line px-3">
          <Search className="size-3.5 text-fg-4" />
          <input
            autoFocus
            value={q}
            onChange={(e) => {
              setQ(e.target.value);
              setActive(0);
            }}
            placeholder="Search models"
            role="combobox"
            aria-expanded
            aria-controls="model-list"
            aria-activedescendant={flat[active] ? `model-${active}` : undefined}
            className="h-10 flex-1 bg-transparent text-ui text-fg outline-none placeholder:text-fg-4"
          />
        </div>
        <div
          ref={listRef}
          id="model-list"
          role="listbox"
          aria-label="Models"
          className="max-h-[360px] min-h-0 overflow-y-auto p-1.5"
        >
          {auto && !q && (
            <button
              type="button"
              onClick={() => {
                auto.pick();
                setOpen(false);
              }}
              className="mb-1 flex h-8 w-full items-center gap-2.5 rounded-[5px] px-2 text-left text-ui text-fg hover:bg-glass-2"
            >
              <span className="shrink-0">{auto.label}</span>
              <span className="min-w-0 flex-1 truncate text-2xs text-fg-3">{auto.hint}</span>
              <Check className={cn("size-3.5 text-iris", !auto.on && "invisible")} />
            </button>
          )}
          {groups.map(({ providerId, models: list, hidden, onlyOlder }) => {
            const head = list[0];
            const name = accountLabel(head);
            const acct = accounts.find((a) => a.id === providerId);
            const usage = acct?.status.usage;
            const top = tightest(usage);
            const blocked = usageBlocked(usage);
            return (
              <div key={providerId} className="mb-1">
                <div className="flex h-7 items-center gap-1.5 px-2 text-2xs text-fg-4">
                  {(head.providerKind !== "acp" || !name) && (
                    <span className="shrink-0">{PROVIDER_LABEL[head.providerKind]}</span>
                  )}
                  {name && <span className="min-w-0 truncate text-fg-3">{name}</span>}
                  {acct?.mismatch && (
                    <span className="ml-auto shrink-0 text-amber">Needs sign-in</span>
                  )}
                  {top && (
                    <span
                      className={cn(
                        "ml-auto flex shrink-0 items-center gap-1.5 tabular-nums",
                        blocked && "text-rose",
                      )}
                      title={(usage?.windows ?? []).map(leftLine).join("\n")}
                    >
                      <Meter
                        value={1 - top.used}
                        tone={meterTone(top.used, blocked)}
                        className="w-9"
                      />
                      {blocked ? "Limit reached" : `${percentLeft(top)}% left`}
                    </span>
                  )}
                </div>
                {list.map((m) => {
                  const selected = m === current;
                  index += 1;
                  const at = index;
                  const price = priceLine(m);
                  return (
                    <button
                      key={`${m.providerId}/${m.modelId}`}
                      id={`model-${at}`}
                      data-index={at}
                      type="button"
                      role="option"
                      aria-selected={selected}
                      tabIndex={-1}
                      title={price ? `${m.modelId}\n${price}` : m.modelId}
                      onClick={() => choose(m)}
                      onPointerMove={() => setActive(at)}
                      className={cn(
                        "flex h-8 w-full items-center gap-2.5 rounded-[5px] px-2 text-left text-ui",
                        at === active && "bg-glass-2",
                        selected ? "text-fg" : "text-fg-2",
                      )}
                    >
                      <ProviderMark
                        kind={m.providerKind}
                        providerId={m.providerId}
                        modelId={m.modelId}
                        className="size-3.5 text-fg-3"
                      />
                      <span className="min-w-0 flex-1 truncate">{m.label}</span>
                      {m.favorite && (
                        <Star className="size-3 fill-amber text-amber" aria-label="Starred" />
                      )}
                      <span className="flex items-center gap-1 text-fg-4">
                        {m.caps.thinking && <Brain className="size-3" aria-label="Thinking" />}
                        {m.caps.tools && <Wrench className="size-3" aria-label="Tools" />}
                        {m.caps.vision && <Eye className="size-3" aria-label="Vision" />}
                      </span>
                      <span className="w-9 text-right text-2xs text-fg-4 tabular-nums">
                        {formatContext(m.contextWindow)}
                      </span>
                      <Check className={cn("size-3.5 text-iris", !selected && "invisible")} />
                    </button>
                  );
                })}
                {hidden > 0 && (
                  <button
                    type="button"
                    onClick={() => setOpened(new Set([...opened, providerId]))}
                    className="flex h-8 w-full items-center rounded-[5px] px-2 text-left text-2xs text-iris hover:bg-glass-2"
                  >
                    {onlyOlder ? `Show ${hidden} older` : `Show ${hidden} more`}
                  </button>
                )}
                {old?.status.newer && old.id === providerId && (
                  <button
                    type="button"
                    onClick={() => {
                      setOpen(false);
                      openSettings("providers");
                    }}
                    className="flex w-full items-start gap-2.5 rounded-[5px] px-2 py-1.5 text-left text-2xs leading-relaxed text-fg-3 hover:bg-glass-2"
                  >
                    <ArrowUp className="mt-0.5 size-3.5 shrink-0 text-amber" />
                    <span>
                      {joined(old.status.newer.models)} need
                      {old.status.newer.models.length > 1 ? "" : "s"} a newer Claude Code.{" "}
                      <span className="text-iris">Update it in Settings</span>
                    </span>
                  </button>
                )}
              </div>
            );
          })}
          {groups.length === 0 && (
            <p className="px-2 py-6 text-center text-ui text-fg-3">No models match “{q}”.</p>
          )}
        </div>
        <button
          type="button"
          onClick={() => {
            setOpen(false);
            openSettings("providers");
          }}
          className="flex h-9 w-full shrink-0 items-center border-t border-line px-3.5 text-left text-2xs text-fg-3 transition-colors hover:text-fg-2"
        >
          Add an account, an API key or a local model in Settings
        </button>
      </PopoverContent>
    </Popover>
  );
}
