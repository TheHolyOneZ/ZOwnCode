import { RotateCw } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { type MeterTone, meterTone } from "@/components/ui/meter";
import { Tip } from "@/components/ui/tooltip";
import { useMinute } from "@/hooks/useSeconds";
import { timeUntil } from "@/lib/clock";
import { cn } from "@/lib/cn";
import { isHome } from "@/lib/limits";
import { resetTime } from "@/lib/resets";
import type { ModelInfo, PlanAccount, UsageWindow } from "@/lib/types";
import { dialWindows, isShortWindow, leftOf, percentLeft, windowName } from "@/lib/usage";
import { checkedLabel, planName, usageBlocked, usePlan } from "@/stores/plan";
import { useUi } from "@/stores/ui";
import { Dial, Key, Shelf } from "./Dial";

const TICKS = 72;

const working = (a: PlanAccount) => a.status.connected && a.status.signedIn && !a.mismatch;
function resetText(w: UsageWindow, now: number): string {
  if (w.resetsAt) {
    const at = w.resetsAt * 1000;
    if (at <= now) return "Resets any moment";
    return `Resets in ${timeUntil(at - now)}, ${resetTime(at, now)}`;
  }
  return w.resets ? `Resets ${w.resets}` : "Resets little by little";
}

function useFreshNumbers(account: PlanAccount | undefined, now: number) {
  const asked = useRef("");
  const usage = account?.status.usage;
  const passed = usage?.windows.find(
    (w) => w.resetsAt && w.resetsAt * 1000 < now && (usage.checkedAt ?? 0) < w.resetsAt * 1000,
  );
  const key = account && passed ? `${account.id} ${passed.resetsAt}` : "";
  useEffect(() => {
    if (!key || asked.current === key) return;
    asked.current = key;
    void usePlan.getState().refreshUsage(key.split(" ")[0]);
  }, [key]);
}

export function Limits({ model }: { model?: ModelInfo }) {
  const accounts = usePlan((s) => s.accounts).filter(working);
  const own = accounts.find((a) => a.id === model?.providerId);
  const account = own ?? (model ? undefined : accounts[0]);
  const others = accounts.filter((a) => a !== account);
  const now = useMinute();
  useFreshNumbers(account, now);
  if (!account) return <NoLimit model={model} others={others} />;

  const usage = account.status.usage;
  const windows = usage?.windows ?? [];
  const { first, second } = dialWindows(windows);
  const blocked = usageBlocked(usage);
  const left = first ? percentLeft(first) : 0;
  const tone = (w: UsageWindow | undefined): MeterTone =>
    w ? meterTone(w.used, blocked && w.used >= 1) : "accent";
  return (
    <>
      <Dial
        ticks={TICKS}
        lit={Math.round((left / 100) * TICKS)}
        tone={tone(first)}
        arc={second && percentLeft(second) / 100}
        arcTone={tone(second)}
        label={first ? `${left}% left, ${windowName(first.label)}` : "No plan usage reported"}
      >
        {first ? (
          <>
            <Big tone={tone(first)} unit="%">
              {left}
            </Big>
            <Under>{leftOf(first.label)}</Under>
          </>
        ) : (
          <Under>No usage reported</Under>
        )}
      </Dial>
      <Shelf />
      <AccountHead account={account} />
      <dl className="mt-3 flex flex-col gap-3">
        {windows.map((w) => (
          <div key={w.label}>
            <div className="flex items-center gap-2">
              <dt className="flex min-w-0 items-center gap-2 text-ui text-fg-2">
                {w === first && <Key kind="ticks" />}
                {w === second && <Key kind="arc" />}
                <span className="truncate">{windowName(w.label)}</span>
              </dt>
              <dd
                className={cn(
                  "ml-auto shrink-0 text-ui font-medium text-fg tabular-nums",
                  tone(w) === "warn" && "text-amber",
                  tone(w) === "bad" && "text-rose",
                )}
              >
                {w.used >= 1 ? "Used up" : `${percentLeft(w)}% left`}
              </dd>
            </div>
            <dd className="mt-0.5 text-2xs text-fg-3 tabular-nums">{resetText(w, now)}</dd>
          </div>
        ))}
      </dl>
      <Others accounts={others} />
    </>
  );
}

function AccountHead({ account }: { account: PlanAccount }) {
  const [busy, setBusy] = useState(false);
  const refresh = () => {
    setBusy(true);
    void usePlan
      .getState()
      .refreshUsage(account.id)
      .finally(() => setBusy(false));
  };
  const plan = planName(account.kind, account.status);
  return (
    <div className="mt-2.5 flex items-center gap-1">
      <button
        type="button"
        onClick={() => useUi.getState().openSettings("providers")}
        title={account.name}
        className="pointer-events-auto -ml-1.5 min-w-0 truncate rounded-[5px] px-1.5 py-0.5 text-ui font-medium text-fg transition-colors hover:bg-glass-2"
      >
        {plan}
        {account.name !== plan && (
          <span className="ml-1.5 font-normal text-fg-3">{account.name}</span>
        )}
      </button>
      <Tip label={checkedLabel(account.status.usage) ?? "Check now"} side="top">
        <button
          type="button"
          onClick={refresh}
          disabled={busy}
          aria-label="Check the limits now"
          className="pointer-events-auto ml-auto grid size-6 shrink-0 place-items-center rounded-[5px] text-fg-4 transition-colors hover:bg-glass-2 hover:text-fg"
        >
          <RotateCw className={cn("size-3", busy && "animate-spin")} strokeWidth={2} />
        </button>
      </Tip>
    </div>
  );
}

function NoLimit({ model, others }: { model?: ModelInfo; others: PlanAccount[] }) {
  const home = !!model && isHome(model.providerKind);
  const about = !model
    ? "Choose a model to start"
    : home
      ? "Runs on this computer"
      : "Not part of a plan";
  return (
    <>
      <Dial ticks={TICKS} lit={0} label={model ? "This model has no plan limit" : "No model yet"}>
        <span className="text-[19px] leading-6 font-semibold text-ink">
          {model ? "No limit" : "No model"}
        </span>
        <Under>{about}</Under>
      </Dial>
      <Shelf />
      <Others accounts={others} />
    </>
  );
}

function Others({ accounts }: { accounts: PlanAccount[] }) {
  const shown = accounts.filter((a) => a.status.usage?.windows.length).slice(0, 4);
  if (shown.length === 0) return null;
  const cell = "py-[3px] pl-3 text-right tabular-nums";
  return (
    <table className="cockpit-extra mt-5 w-full table-fixed text-2xs text-fg-3">
      <colgroup>
        <col />
        <col className="w-[62px]" />
        <col className="w-[54px]" />
      </colgroup>
      <thead>
        <tr>
          <th className="pb-1 text-left font-medium text-fg-2">Other accounts, left</th>
          <th className={cn(cell, "pb-1 font-normal")}>5 hours</th>
          <th className={cn(cell, "pb-1 font-normal")}>Week</th>
        </tr>
      </thead>
      <tbody>
        {shown.map((a) => {
          const windows = a.status.usage?.windows ?? [];
          return (
            <tr key={a.id}>
              <td className="truncate py-[3px]" title={a.name}>
                {a.name}
              </td>
              <Left className={cell} of={windows.find(isShortWindow)} />
              <Left className={cell} of={windows.find((w) => w.label === "This week")} />
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

function Left({ of, className }: { of?: UsageWindow; className: string }) {
  const tone = of ? meterTone(of.used) : "accent";
  return (
    <td
      className={cn(
        className,
        "text-fg-2",
        tone === "warn" && "text-amber",
        tone === "bad" && "text-rose",
      )}
    >
      {of ? `${percentLeft(of)}%` : ""}
    </td>
  );
}

export function Big({
  children,
  unit,
  tone = "accent",
  small,
}: {
  children: React.ReactNode;
  unit?: string;
  tone?: MeterTone;
  small?: boolean;
}) {
  return (
    <span
      className={cn(
        "leading-none font-semibold tracking-[-0.03em] tabular-nums",
        small ? "text-[36px]" : "text-[46px]",
        tone === "accent" ? "text-ink" : tone === "warn" ? "text-amber" : "text-rose",
      )}
    >
      {children}
      {unit && <span className="ml-0.5 text-[20px] tracking-normal text-fg-3">{unit}</span>}
    </span>
  );
}

export function Under({ children, className }: { children: React.ReactNode; className?: string }) {
  return <span className={cn("mt-1.5 text-2xs text-fg-3", className)}>{children}</span>;
}
