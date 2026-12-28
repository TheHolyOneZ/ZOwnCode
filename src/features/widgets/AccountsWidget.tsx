import { useEffect } from "react";
import { Meter, meterTone } from "@/components/ui/meter";
import { ProviderMark } from "@/features/composer/ProviderMark";
import { useMinute } from "@/hooks/useSeconds";
import { cn } from "@/lib/cn";
import { percentLeft, resetLabel, windowName } from "@/lib/usage";
import { usePlan } from "@/stores/plan";
import { Frame, Quiet } from "./bits";

const LOOK_EVERY = 5 * 60_000;

export function AccountsWidget() {
  useMinute();
  const accounts = usePlan((s) => s.accounts).filter(
    (a) => a.status.connected && a.status.signedIn && !a.mismatch,
  );
  useEffect(() => {
    const timer = setInterval(() => {
      if (document.visibilityState === "visible") void usePlan.getState().refreshUsage();
    }, LOOK_EVERY);
    return () => clearInterval(timer);
  }, []);
  if (accounts.length === 0)
    return (
      <Frame>
        <Quiet>No plan is connected. Add your Claude or ChatGPT account under Providers.</Quiet>
      </Frame>
    );
  return (
    <Frame>
      <ul>
        {accounts.map((a) => (
          <li key={a.id} className="border-b border-line py-2.5 last:border-0">
            <p className="flex items-center gap-2 text-ui font-medium text-fg">
              <ProviderMark
                kind={a.kind === "codex" ? "codex" : "claude_code"}
                providerId={a.id}
                className="size-3.5 shrink-0"
              />
              <span className="truncate">{a.name}</span>
            </p>
            {(a.status.usage?.windows ?? []).map((w) => {
              const tone = meterTone(w.used, w.used >= 1);
              return (
                <div
                  key={w.label}
                  title={resetLabel(w) ?? undefined}
                  className="mt-1.5 grid grid-cols-[60px_minmax(0,1fr)_38px] items-center gap-2.5 text-2xs text-fg-3"
                >
                  <span className="truncate">{windowName(w.label)}</span>
                  <Meter value={1 - w.used} tone={tone} label={`${windowName(w.label)} left`} />
                  <span
                    className={cn(
                      "text-right text-fg-2 tabular-nums",
                      tone === "warn" && "text-amber",
                      tone === "bad" && "text-rose",
                    )}
                  >
                    {percentLeft(w)}%
                  </span>
                  {w.used >= 1 && resetLabel(w) && (
                    <span className="col-span-2 col-start-2 -mt-1 text-fg-4">{resetLabel(w)}</span>
                  )}
                </div>
              );
            })}
            {!a.status.usage?.windows.length && (
              <p className="mt-1 text-2xs text-fg-4">No usage reported</p>
            )}
          </li>
        ))}
      </ul>
    </Frame>
  );
}
