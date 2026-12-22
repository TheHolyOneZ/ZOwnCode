import { openUrl } from "@tauri-apps/plugin-opener";
import { HardDriveDownload, Loader2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { FIELD } from "@/components/ui/page";
import { Segmented } from "@/components/ui/segmented";
import { cn } from "@/lib/cn";
import { errorMessage, ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { PlanKind, ProviderKind } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { PLAN_INFO, planName, usePlan, useReadyLogins } from "@/stores/plan";
import { useUi } from "@/stores/ui";
import { PROVIDER_LABEL, ProviderMark } from "../composer/ProviderMark";
import { LoginRow, listed, useTakeLogins } from "../settings/FoundLogins";
import { connect, FIRST_PARTY } from "../settings/Providers";

export function FirstRun() {
  useEffect(() => {
    void usePlan.getState().load();
  }, []);
  return (
    <div className="lit-2 w-full max-w-[640px] overflow-hidden rounded-panel bg-[var(--composer-bg)]">
      <ReadyRow />
      <PlanRow kind="claude_code" />
      <div className="h-px bg-line" />
      <PlanRow kind="codex" />
      <FoundRows />
      <div className="h-px bg-line" />
      <LocalRow />
      <div className="h-px bg-line" />
      <CloudRow />
    </div>
  );
}

function ReadyRow() {
  const logins = useReadyLogins();
  const { busy, take } = useTakeLogins();
  if (logins.length < 2) return null;
  return (
    <div className="flex items-center gap-3.5 border-b border-line bg-iris/8 px-4 py-3.5">
      <div className="min-w-0 flex-1">
        <div className="text-ui font-medium text-fg">
          {logins.length} logins on this computer are ready
        </div>
        <p className="mt-0.5 text-2xs leading-relaxed text-fg-3">
          {listed(logins.map((l) => l.name))}. Nothing to sign in to.
        </p>
      </div>
      <Button variant="primary" size="sm" disabled={!!busy} onClick={() => void take(logins)}>
        {busy && <Loader2 className="animate-spin" />}
        Use all {logins.length}
      </Button>
    </div>
  );
}

function FoundRows() {
  const logins = useReadyLogins().filter((l) => !l.primary);
  const { busy, take } = useTakeLogins();
  if (logins.length === 0) return null;
  return (
    <ul className="border-t border-line">
      {logins.map((l) => (
        <LoginRow key={l.key} login={l} busy={busy} onUse={() => void take([l])} />
      ))}
    </ul>
  );
}

function PlanRow({ kind }: { kind: PlanKind }) {
  const account = usePlan((s) => s.accounts.find((a) => a.kind === kind && a.primary));
  const status = account?.status;
  const signingIn = usePlan((s) => !!account && s.busy === account.id);
  const [busy, setBusy] = useState(false);
  const info = PLAN_INFO[kind];

  const use = async () => {
    if (!account) return;
    setBusy(true);
    try {
      const count = await usePlan.getState().connect(account.id);
      toast.success(`${planName(kind, status)} connected with ${count} models`);
    } catch (e) {
      toast.error(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const signIn = async () => {
    if (!account) return;
    try {
      const next = await usePlan.getState().signIn(account.id);
      if (next.status.signedIn && !next.status.connected) await use();
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };

  let line: string;
  let action: React.ReactNode = null;
  if (!status) line = `Looking for ${info.tool} on this computer…`;
  else if (!status.installed) {
    line = `Have ${info.tiers}? Install ${info.tool} and ZOwnCode can use your plan.`;
    action = (
      <Button
        variant="secondary"
        size="sm"
        onClick={() => openUrl(info.installUrl).catch(() => {})}
      >
        Get {info.tool}
      </Button>
    );
  } else if (signingIn) {
    line = "Finish signing in in your browser.";
    action = (
      <Button variant="ghost" size="sm" onClick={() => usePlan.getState().cancel()}>
        Cancel
      </Button>
    );
  } else if (!status.signedIn) {
    line = `Sign in with your ${info.account} account to use ${info.tiers}. No API key.`;
    action = (
      <Button variant="primary" size="sm" onClick={signIn}>
        Sign in
      </Button>
    );
  } else {
    line = status.email
      ? `Signed in as ${status.email}. Use it here with no API key.`
      : `${info.tool} is already signed in. Use it here with no API key.`;
    action = (
      <Button variant="primary" size="sm" onClick={use} disabled={busy}>
        {busy && <Loader2 className="animate-spin" />}
        Use my plan
      </Button>
    );
  }

  return (
    <div className="flex items-center gap-3.5 px-4 py-3.5">
      <ProviderMark kind={kind} className="size-8 shrink-0 rounded-ctl bg-glass-2 p-1.5" />
      <div className="min-w-0 flex-1">
        <div className="text-ui font-medium text-fg">
          {status?.signedIn ? planName(kind, status) : `With ${info.tiers}`}
        </div>
        <p className="mt-0.5 text-2xs leading-relaxed text-fg-3" aria-live="polite">
          {line}
        </p>
      </div>
      {(!status || signingIn) && <Loader2 className="size-4 shrink-0 animate-spin text-fg-4" />}
      {action}
    </div>
  );
}

function LocalRow() {
  const [ready, setReady] = useState(0);
  const setView = useUi((s) => s.setView);

  useEffect(() => {
    if (!inTauri) return;
    ipc
      .ollamaStatus()
      .then((s) => setReady(s.running ? s.models.length : 0))
      .catch(() => {});
  }, []);

  const takeOllamaModels = async () => {
    try {
      useChats.getState().setModels(await ipc.listModels());
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };

  return (
    <div className="flex items-center gap-3.5 px-4 py-3.5">
      <span className="grid size-8 shrink-0 place-items-center rounded-ctl bg-glass-2 text-fg-2">
        <HardDriveDownload className="size-[18px]" strokeWidth={1.7} />
      </span>
      <div className="min-w-0 flex-1">
        <div className="text-ui font-medium text-fg">On this computer</div>
        <p className="mt-0.5 text-2xs leading-relaxed text-fg-3">
          Free, works offline, and nothing you write leaves this computer.
          {ready > 0 && ` Ollama already has ${ready} ${ready === 1 ? "model" : "models"}.`}
        </p>
      </div>
      {ready > 0 && (
        <Button variant="primary" size="sm" onClick={() => void takeOllamaModels()}>
          Use {ready === 1 ? "it" : "them"}
        </Button>
      )}
      <Button variant="secondary" size="sm" onClick={() => setView("models")}>
        See what runs here
      </Button>
    </div>
  );
}

function CloudRow() {
  const [kind, setKind] = useState<ProviderKind>("anthropic");
  const [key, setKey] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const input = useRef<HTMLInputElement>(null);
  const openSettings = useUi((s) => s.openSettings);
  const fp = FIRST_PARTY.find((p) => p.kind === kind) ?? FIRST_PARTY[0];

  const submit = async () => {
    if (!key.trim() || busy) return;
    setBusy(true);
    setError(null);
    try {
      const { count } = await connect({
        id: kind,
        kind,
        name: PROVIDER_LABEL[kind],
        apiKey: key.trim(),
      });
      setKey("");
      toast.success(`${PROVIDER_LABEL[kind]} connected with ${count} models`);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <form
      className="px-4 pt-3.5 pb-4"
      onSubmit={(e) => {
        e.preventDefault();
        void submit();
      }}
    >
      <div className="flex items-center gap-2">
        <span className="mr-auto text-ui font-medium text-fg">With an API key</span>
        <Segmented
          value={kind}
          onChange={(k) => {
            setKind(k);
            setError(null);
            input.current?.focus();
          }}
          options={FIRST_PARTY.map((p) => ({
            value: p.kind,
            label: (
              <span className="flex items-center gap-1.5">
                <ProviderMark kind={p.kind} className="size-3.5 shrink-0" />
                {PROVIDER_LABEL[p.kind]}
              </span>
            ),
          }))}
        />
      </div>
      <p className="mt-1 text-2xs text-fg-3">{fp.blurb}</p>
      <div className="mt-3 flex gap-2">
        <input
          ref={input}
          type="password"
          value={key}
          onChange={(e) => setKey(e.target.value)}
          placeholder={`${PROVIDER_LABEL[kind]} key, ${fp.keyHint}`}
          aria-label={`${PROVIDER_LABEL[kind]} API key`}
          autoComplete="off"
          spellCheck={false}
          className={cn(FIELD, "h-8 min-w-0 flex-1 font-mono text-[12.5px] placeholder:font-sans")}
        />
        <Button type="submit" variant="primary" size="md" disabled={!key.trim() || busy}>
          {busy && <Loader2 className="animate-spin" />}
          Connect
        </Button>
      </div>
      {error && <p className="mt-2 text-2xs leading-relaxed text-rose">{error}</p>}
      <div className="mt-2.5 flex items-center gap-4 text-2xs">
        <button
          type="button"
          onClick={() => openUrl(fp.keyUrl).catch(() => {})}
          className="text-iris hover:underline"
        >
          Get {/^[AEIOU]/.test(PROVIDER_LABEL[kind]) ? "an" : "a"} {PROVIDER_LABEL[kind]} key
        </button>
        <button
          type="button"
          onClick={() => openSettings("providers")}
          className="text-fg-3 hover:text-fg-2"
        >
          OpenRouter, Groq, LM Studio and more
        </button>
        <span className="ml-auto text-fg-4">Keys stay in your system keychain</span>
      </div>
    </form>
  );
}
