import { openUrl } from "@tauri-apps/plugin-opener";
import { ArrowUp, Check, Copy, Loader2, LogIn, Pencil, Plus, RefreshCw } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Meter, meterTone } from "@/components/ui/meter";
import { ROW } from "@/components/ui/page";
import { Tip } from "@/components/ui/tooltip";
import { copy } from "@/lib/clipboard";
import { cn } from "@/lib/cn";
import { errorMessage } from "@/lib/ipc";
import { behind, joined } from "@/lib/plan";
import type { PlanAccount, PlanKind, PlanUsage } from "@/lib/types";
import { percentLeft, resetLabel, windowName } from "@/lib/usage";
import {
  checkedLabel,
  newAccountKey,
  PLAN_INFO,
  planName,
  UPDATING,
  usageBlocked,
  usePlan,
} from "@/stores/plan";
import { ProviderMark } from "../composer/ProviderMark";

export function PlanSection({ kind }: { kind: PlanKind }) {
  const all = usePlan((s) => s.accounts);
  const accounts = all.filter((a) => a.kind === kind);
  const loaded = usePlan((s) => s.loaded);
  const adding = usePlan((s) => s.busy === newAccountKey(kind));
  const locked = usePlan((s) => s.busy !== null);
  const info = PLAN_INFO[kind];
  const primary = accounts.find((a) => a.primary);
  const canAdd = !!primary?.status.installed && accounts.some((a) => a.status.connected);

  const addAnother = async () => {
    try {
      const account = await usePlan.getState().add(kind);
      toast.success(`${account.name} added`);
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };

  if (!loaded && accounts.length === 0) {
    return (
      <div className={cn(ROW, "flex items-center gap-3.5 px-4 py-3.5 text-2xs text-fg-3")}>
        <ProviderMark kind={kind} className="size-7 shrink-0 rounded-ctl bg-glass-2 p-1.5" />
        Looking for {info.tool} on this computer…
        <Loader2 className="ml-auto size-4 animate-spin text-fg-4" />
      </div>
    );
  }

  return (
    <>
      <ToolUpdate accounts={accounts} />
      {accounts.map((a) => (
        <AccountCard key={a.id} account={a} />
      ))}
      {canAdd &&
        (adding ? (
          <div className={cn(ROW, "flex items-center gap-3 px-4 py-3 text-2xs text-fg-2")}>
            <Loader2 className="size-4 shrink-0 animate-spin text-iris" />
            <span className="min-w-0 flex-1 leading-relaxed">
              Finish signing in in the browser window that just opened. Pick an {info.account}{" "}
              account that isn't added yet.
            </span>
            <Button variant="secondary" size="sm" onClick={() => usePlan.getState().cancel()}>
              Cancel
            </Button>
          </div>
        ) : (
          <button
            type="button"
            disabled={locked}
            onClick={addAnother}
            className={cn(
              ROW,
              "flex h-10 w-full items-center gap-3.5 px-4 text-ui text-fg-2 transition-colors hover:bg-glass hover:text-fg disabled:pointer-events-none disabled:opacity-40",
            )}
          >
            <span className="grid w-7 place-items-center">
              <Plus className="size-4" />
            </span>
            Add another {info.account} account
          </button>
        ))}
    </>
  );
}

function ToolUpdate({ accounts }: { accounts: PlanAccount[] }) {
  const busy = usePlan((s) => s.busy === UPDATING);
  const locked = usePlan((s) => s.busy !== null);
  const [error, setError] = useState<string | null>(null);
  const old = behind(accounts);
  const newer = old?.status.newer;
  if (!old || !newer) return null;

  const update = async () => {
    setError(null);
    try {
      const after = await usePlan.getState().updateTool();
      const now = after.find((a) => a.id === old.id)?.status;
      const still = now?.newer;
      if (still) setError(`Updated to ${now.version}, which still lacks ${joined(still.models)}.`);
      else toast.success(`Claude Code updated to ${now?.version}. The new models are in the list.`);
    } catch (e) {
      setError(errorMessage(e));
    }
  };

  return (
    <div className={cn(ROW, "flex items-start gap-3.5 px-4 py-3.5")}>
      <span className="grid size-7 shrink-0 place-items-center rounded-ctl bg-amber/12 text-amber">
        <ArrowUp className="size-4" />
      </span>
      <div className="min-w-0 flex-1">
        <div className="text-ui font-medium text-fg">Newer Claude models are available</div>
        <p className="mt-0.5 max-w-[56ch] text-2xs leading-relaxed text-fg-3" aria-live="polite">
          {busy
            ? "Updating Claude Code. This can take a few minutes."
            : `${joined(newer.models)} need${newer.models.length > 1 ? "" : "s"} Claude Code ${newer.version} or newer. This computer has ${old.status.version}.`}
        </p>
        {error && <p className="mt-1.5 max-w-[64ch] text-2xs leading-relaxed text-rose">{error}</p>}
      </div>
      <Button variant="primary" size="sm" disabled={locked} onClick={update}>
        {busy && <Loader2 className="animate-spin" />}
        Update Claude Code
      </Button>
    </div>
  );
}

function describe(a: PlanAccount, twin?: PlanAccount): string {
  const { account, tool, tiers } = PLAN_INFO[a.kind];
  const s = a.status;
  if (!s.installed)
    return `Use ${tiers} here instead of an API key. It runs through ${tool}, which isn't installed on this computer yet.`;
  if (!s.signedIn && a.folder)
    return `The login in ${a.folder} was signed out. Sign in again to keep using it.`;
  if (!s.signedIn)
    return a.shared
      ? `Sign in with your ${account} account to use ${tiers} here. No API key.`
      : "This account was signed out. Sign in again to keep using it.";
  if (a.mismatch && a.folder)
    return `${a.folder} is now signed in as ${s.email}, but this account is ${a.email}. It's paused so chats don't run on the wrong plan.`;
  if (a.mismatch) {
    const also = twin ? `, which is already here as “${twin.name}”` : "";
    return `${tool} on this computer is now signed in as ${s.email}${also}, but this account is ${a.email}. It's paused so chats don't run on the wrong plan. Sign it in again and it gets its own sign-in that stays put.`;
  }
  if (s.method === "api_key" || (a.kind === "claude_code" && s.method && s.method !== "claude.ai"))
    return `${tool} is signed in with an API account, so usage is billed there instead of a plan.`;
  const who = s.email && s.email !== a.name ? `${s.email}. ` : "";
  if (!s.connected) return `${who}Signed in through ${tool}. Use it in ZOwnCode with no API key.`;
  if (a.folder) return `${who}Uses the login in ${a.folder}, the same one as in your terminal.`;
  return a.shared
    ? `${who}Follows ${tool}'s own login on this computer, so it changes if you switch accounts there.`
    : `${who}Has its own sign-in inside ZOwnCode, separate from ${tool}'s login.`;
}

function AccountCard({ account }: { account: PlanAccount }) {
  const { id, kind, status } = account;
  const signingIn = usePlan((s) => s.busy === id);
  const locked = usePlan((s) => s.busy !== null);
  const { connect, signIn, cancel, remove, rename, refreshUsage } = usePlan.getState();
  const [busy, setBusy] = useState<"connect" | "remove" | "usage" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [editing, setEditing] = useState(false);
  const all = usePlan((s) => s.accounts);
  const twin = all.find(
    (a) =>
      a.id !== id &&
      a.kind === kind &&
      !a.mismatch &&
      !!a.status.email &&
      a.status.email === status.email,
  );
  const info = PLAN_INFO[kind];

  const run = async (what: NonNullable<typeof busy>, fn: () => Promise<unknown>) => {
    setBusy(what);
    setError(null);
    try {
      await fn();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(null);
    }
  };

  const doConnect = () =>
    run("connect", async () => {
      const count = await connect(id);
      toast.success(`${planName(kind, status)} connected with ${count} models`);
    });

  const doSignIn = async () => {
    setError(null);
    try {
      const next = await signIn(id);
      if (next.status.signedIn && !next.status.connected) await doConnect();
    } catch (e) {
      setError(errorMessage(e));
    }
  };

  const doPin = () =>
    run("connect", async () => {
      await usePlan.getState().pin(id);
      toast.success(`${account.name} now has its own sign-in`);
    });
  const doRebind = () => run("connect", () => usePlan.getState().rebind(id));

  const connected = status.connected && status.signedIn && !account.mismatch;
  const usage = connected ? status.usage : undefined;
  const off = locked || !!busy;

  let actions: React.ReactNode;
  if (!status.installed)
    actions = (
      <Button
        variant="secondary"
        size="sm"
        onClick={() => openUrl(info.installUrl).catch(() => {})}
      >
        Get {info.tool}
      </Button>
    );
  else if (signingIn)
    actions = (
      <Button variant="secondary" size="sm" onClick={cancel}>
        <Loader2 className="animate-spin" />
        Cancel
      </Button>
    );
  else if (!status.signedIn)
    actions = (
      <>
        {!account.primary && (
          <Button
            variant="ghost"
            size="sm"
            disabled={off}
            onClick={() => run("remove", () => remove(id))}
          >
            Remove
          </Button>
        )}
        <Button variant="primary" size="sm" onClick={doSignIn} disabled={off}>
          <LogIn />
          Sign in with {info.account}
        </Button>
      </>
    );
  else if (account.mismatch)
    actions = (
      <>
        <Button variant="primary" size="sm" disabled={off} onClick={doPin}>
          <LogIn />
          Sign in again
        </Button>
        {!twin && (
          <Button variant="secondary" size="sm" disabled={off} onClick={doRebind}>
            Use {status.email} instead
          </Button>
        )}
        <Button
          variant="ghost"
          size="sm"
          disabled={off}
          onClick={() => run("remove", () => remove(id))}
        >
          {account.primary ? "Disconnect" : "Remove"}
        </Button>
      </>
    );
  else if (!connected)
    actions = (
      <>
        <Button variant="ghost" size="sm" onClick={doSignIn} disabled={off}>
          Switch account
        </Button>
        <Button variant="primary" size="sm" onClick={doConnect} disabled={off}>
          {busy === "connect" && <Loader2 className="animate-spin" />}
          Use this account
        </Button>
      </>
    );
  else
    actions = (
      <>
        <Button variant="secondary" size="sm" onClick={doSignIn} disabled={off}>
          <LogIn />
          {account.primary ? "Switch account" : "Sign in again"}
        </Button>
        <Button
          variant="ghost"
          size="sm"
          disabled={off}
          onClick={() => run("remove", () => remove(id))}
        >
          {busy === "remove" && <Loader2 className="animate-spin" />}
          {account.primary ? "Disconnect" : "Remove"}
        </Button>
      </>
    );

  return (
    <div className={cn(ROW, "px-4 py-3.5")}>
      <div className="flex items-start gap-3.5">
        <ProviderMark kind={kind} className="mt-0.5 size-7 shrink-0 rounded-ctl bg-glass-2 p-1.5" />
        <div className="min-w-0 flex-1">
          <div className="group/name flex min-h-5 items-center gap-2 text-ui font-medium text-fg">
            {editing ? (
              <NameField
                initial={account.name}
                onDone={(name) => {
                  setEditing(false);
                  if (name && name !== account.name)
                    rename(id, name).catch((e) => setError(errorMessage(e)));
                }}
              />
            ) : (
              <>
                <span className="truncate">{status.signedIn ? account.name : info.tiers}</span>
                {status.signedIn && status.plan && (
                  <span className="shrink-0 text-2xs font-normal text-fg-3">
                    {planName(kind, status)}
                  </span>
                )}
                {account.mismatch && (
                  <span className="shrink-0 text-2xs font-normal text-amber">Needs sign-in</span>
                )}
                {connected && (
                  <span className="inline-flex shrink-0 items-center gap-1 text-2xs font-normal text-mint">
                    <Check className="size-3" strokeWidth={2.4} />
                    Connected
                  </span>
                )}
                {connected && (
                  <Tip label="Rename">
                    <button
                      type="button"
                      aria-label="Rename account"
                      onClick={() => setEditing(true)}
                      className="grid size-5 shrink-0 place-items-center rounded-[5px] text-fg-4 opacity-0 transition-opacity hover:bg-glass-2 hover:text-fg-2 group-hover/name:opacity-100 focus-visible:opacity-100"
                    >
                      <Pencil className="size-3" />
                    </button>
                  </Tip>
                )}
              </>
            )}
          </div>
          <p className="mt-0.5 max-w-[56ch] text-2xs leading-relaxed text-fg-3" aria-live="polite">
            {signingIn
              ? "Finish signing in in the browser window that just opened."
              : describe(account, twin)}
          </p>
          {account.shared && !account.folder && connected && !signingIn && (
            <button
              type="button"
              disabled={off}
              onClick={doPin}
              className="mt-1 text-2xs text-iris hover:underline disabled:opacity-50"
            >
              Give it its own sign-in so it stays on this account
            </button>
          )}
          {account.mismatch && !signingIn && (
            <div className="mt-3 flex flex-wrap items-center gap-1.5">{actions}</div>
          )}
        </div>
        {(!account.mismatch || signingIn) && (
          <div className="flex shrink-0 items-center gap-1.5">{actions}</div>
        )}
      </div>
      {signingIn && account.primary && (
        <div className="mt-3.5 flex items-center gap-2 border-t border-line pt-3 text-2xs text-fg-3">
          <span>No browser window, or it asks for a code? Run this in a terminal instead:</span>
          <button
            type="button"
            onClick={() => copy(info.command, "Command copied")}
            className="well inline-flex h-6 items-center gap-1.5 rounded-[5px] px-2 font-mono text-[11.5px] text-fg-2 transition-colors hover:text-fg"
          >
            {info.command}
            <Copy className="size-3 text-fg-4" />
          </button>
        </div>
      )}
      {connected && (
        <UsagePanel
          usage={usage}
          busy={busy === "usage"}
          onRefresh={() => run("usage", () => refreshUsage(id))}
        />
      )}
      {error && <p className="mt-3 text-2xs leading-relaxed text-rose">{error}</p>}
    </div>
  );
}

function NameField({
  initial,
  onDone,
}: {
  initial: string;
  onDone: (name: string | null) => void;
}) {
  const ref = useRef<HTMLInputElement>(null);
  useEffect(() => ref.current?.select(), []);
  return (
    <input
      ref={ref}
      defaultValue={initial}
      maxLength={60}
      aria-label="Account name"
      spellCheck={false}
      onBlur={(e) => onDone(e.target.value.trim() || null)}
      onKeyDown={(e) => {
        if (e.key === "Enter") onDone(e.currentTarget.value.trim() || null);
        if (e.key === "Escape") {
          e.stopPropagation();
          onDone(null);
        }
      }}
      className="well h-6 w-[min(280px,100%)] rounded-[5px] px-2 text-ui font-medium text-fg outline-none"
    />
  );
}

function UsagePanel({
  usage,
  busy,
  onRefresh,
}: {
  usage?: PlanUsage;
  busy: boolean;
  onRefresh: () => void;
}) {
  const [, tick] = useState(0);
  useEffect(() => {
    const t = setInterval(() => tick((n) => n + 1), 30_000);
    return () => clearInterval(t);
  }, []);
  const blocked = usageBlocked(usage);
  const windows = usage?.windows ?? [];
  return (
    <div className="mt-3 pl-[42px]">
      {windows.length > 0 ? (
        <dl
          className="grid gap-x-6 gap-y-3"
          style={{ gridTemplateColumns: `repeat(${Math.min(windows.length, 3)}, minmax(0, 1fr))` }}
        >
          {windows.map((w) => (
            <div key={w.label}>
              <div className="flex items-baseline justify-between gap-3">
                <dt className="truncate text-2xs text-fg-3">{windowName(w.label)}</dt>
                <dd className="shrink-0 text-2xs text-fg-2 tabular-nums">{percentLeft(w)}% left</dd>
              </div>
              <Meter
                value={1 - w.used}
                tone={meterTone(w.used, blocked && w.used >= 1)}
                label={`${windowName(w.label)}, left`}
                className="mt-1.5"
              />
              <p className="mt-1.5 truncate text-2xs text-fg-4">
                {w.used >= 1 ? "Limit reached, " : ""}
                {resetLabel(w) ?? "Resets on a rolling window"}
              </p>
            </div>
          ))}
        </dl>
      ) : (
        <p className="text-2xs text-fg-4">This account doesn't report plan usage.</p>
      )}
      <div className="mt-3 flex items-center gap-2 text-2xs text-fg-4">
        <span>{checkedLabel(usage) ?? "Not checked yet"}</span>
        <button
          type="button"
          onClick={onRefresh}
          disabled={busy}
          className="inline-flex items-center gap-1 rounded-[5px] px-1 text-fg-3 transition-colors hover:text-fg disabled:opacity-50"
        >
          <RefreshCw className={busy ? "size-3 animate-spin" : "size-3"} />
          Check now
        </button>
      </div>
    </div>
  );
}
