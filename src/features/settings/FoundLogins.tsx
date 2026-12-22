import { Loader2, X } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { ROW } from "@/components/ui/page";
import { Tip } from "@/components/ui/tooltip";
import { cn } from "@/lib/cn";
import { errorMessage } from "@/lib/ipc";
import { planName, type ReadyLogin, useReadyLogins } from "@/stores/plan";
import { useUi } from "@/stores/ui";
import { ProviderMark } from "../composer/ProviderMark";
import { Group } from "./parts";

export function useTakeLogins() {
  const [busy, setBusy] = useState<string | null>(null);
  const take = async (logins: ReadyLogin[]) => {
    setBusy(logins.length === 1 ? logins[0].key : "all");
    const done: string[] = [];
    for (const l of logins) {
      try {
        await l.use();
        done.push(l.name);
      } catch (e) {
        toast.error(`${l.name}: ${errorMessage(e)}`);
      }
    }
    setBusy(null);
    if (done.length > 0) toast.success(`${listed(done)} can be used now`);
  };
  return { busy, take };
}

export function listed(names: string[]): string {
  if (names.length < 2) return names[0] ?? "";
  return `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}

export function FoundLogins() {
  const logins = useReadyLogins().filter((l) => !l.primary);
  const { busy, take } = useTakeLogins();
  if (logins.length === 0) return null;
  return (
    <Group
      list
      title="Found on this computer"
      hint="Already signed in, so you don't have to do it again. They stay in their own folders."
      action={
        logins.length > 1 && (
          <Button variant="primary" size="sm" disabled={!!busy} onClick={() => void take(logins)}>
            {busy === "all" && <Loader2 className="animate-spin" />}
            Use all {logins.length}
          </Button>
        )
      }
    >
      <ul>
        {logins.map((l) => (
          <LoginRow key={l.key} login={l} busy={busy} onUse={() => void take([l])} />
        ))}
      </ul>
    </Group>
  );
}

export function LoginRow({
  login,
  busy,
  onUse,
}: {
  login: ReadyLogin;
  busy: string | null;
  onUse: () => void;
}) {
  return (
    <li className={cn(ROW, "flex items-center gap-3 px-4 py-2.5")}>
      <ProviderMark kind={login.kind} className="size-7 shrink-0 rounded-ctl bg-glass-2 p-1.5" />
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-2 text-ui text-fg">
          <span className="truncate font-medium">{login.name}</span>
          <span className="shrink-0 text-2xs text-fg-3">
            {planName(login.kind, { plan: login.plan })}
          </span>
        </div>
        <p className="truncate text-2xs text-fg-3">
          {login.email}
          {login.folder && <span className="ml-2 font-mono text-fg-4">{login.folder}</span>}
        </p>
        {login.revives && (
          <p className="text-2xs text-amber">
            Brings “{login.revives}” back, which is signed out here.
          </p>
        )}
      </div>
      <Button variant="secondary" size="sm" disabled={!!busy} onClick={onUse}>
        {busy === login.key && <Loader2 className="animate-spin" />}
        Use
      </Button>
    </li>
  );
}

export function LoginHint() {
  const hidden = useUi((s) => s.hiddenLogins);
  const logins = useReadyLogins().filter((l) => !hidden.includes(l.key));
  const { busy, take } = useTakeLogins();
  if (logins.length === 0) return null;
  const one = logins.length === 1;
  const names = listed(logins.map((l) => l.name));
  return (
    <div className="mt-3 flex items-center gap-2.5 px-3.5 text-2xs text-fg-3">
      <span className="min-w-0 leading-relaxed">
        {names} {one ? "is" : "are"} already signed in on this computer.
      </span>
      <Button variant="secondary" size="xs" disabled={!!busy} onClick={() => void take(logins)}>
        {busy && <Loader2 className="animate-spin" />}
        Use {one ? "it" : "them"} here
      </Button>
      <Tip label="Don't show this again">
        <button
          type="button"
          aria-label="Hide this hint"
          onClick={() => useUi.getState().hideLogins(logins.map((l) => l.key))}
          className="grid size-6 shrink-0 place-items-center rounded-[5px] text-fg-4 transition-colors hover:bg-glass-2 hover:text-fg"
        >
          <X className="size-3.5" />
        </button>
      </Tip>
    </div>
  );
}
