import { Check, Copy, RefreshCw, Send, TriangleAlert } from "lucide-react";
import { useMemo, useState } from "react";
import { toast } from "sonner";
import { encode } from "uqr";
import { Button } from "@/components/ui/button";
import { Segmented } from "@/components/ui/segmented";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { copyText } from "@/lib/clipboard";
import { cn } from "@/lib/cn";
import type { PhoneState } from "@/lib/types";
import { usePhone } from "@/stores/phone";
import { Group, Header, Row, Rows, TextField } from "./parts";

const PUBLIC = "https://ntfy.sh";
const AFTER = [
  [0, "Always, right away"],
  [30, "30 seconds"],
  [60, "1 minute"],
  [180, "3 minutes"],
  [600, "10 minutes"],
] as const;

export function Phone() {
  const state = usePhone((s) => s.state);
  return (
    <>
      <Header
        title="Phone"
        sub="When an agent waits for you and you aren't at the computer, your phone rings. You allow or deny right in the notification."
      />
      {state && <Options state={state} />}
    </>
  );
}

function Options({ state }: { state: PhoneState }) {
  const { change } = usePhone.getState();
  return (
    <>
      <Rows>
        <Row
          label="Ring my phone"
          hint="Uses ntfy, a free app for Android and iPhone. No account needed."
        >
          <Switch checked={state.on} onCheckedChange={(on) => void change({ on })} />
        </Row>
      </Rows>
      {state.on && (
        <>
          <Connect state={state} />
          <Group list title="When it rings">
            <Row
              label="An agent needs you"
              hint="Allow and deny, or the answers if it asks a short question. Allow only appears when the phone shows everything that would happen."
            >
              <Switch
                checked={state.waiting}
                onCheckedChange={(waiting) => void change({ waiting })}
              />
            </Row>
            <Row label="A chat is done" hint="With how the answer begins, or what went wrong.">
              <Switch checked={state.done} onCheckedChange={(done) => void change({ done })} />
            </Row>
            <Row
              label="After you've been away for"
              hint={
                state.after === 0
                  ? "It also rings while you're using ZOwnCode."
                  : "Using ZOwnCode counts as being there."
              }
            >
              <Select
                label="After you've been away for"
                className="w-[170px]"
                value={String(state.after)}
                onChange={(v) => void change({ after: Number(v) })}
                groups={[
                  {
                    options: AFTER.map(([s, label]) => ({ value: String(s), label })),
                  },
                ]}
              />
            </Row>
            <Row
              label="Show what it's about"
              hint="Commands, changes and chat names. Without it, the phone only says that something waits, and you answer on the computer."
            >
              <Switch
                checked={state.details}
                onCheckedChange={(details) => void change({ details })}
              />
            </Row>
          </Group>
          <Server state={state} />
        </>
      )}
    </>
  );
}

function Connect({ state }: { state: PhoneState }) {
  const [kind, setKind] = useState<"android" | "iphone">("android");
  const [sending, setSending] = useState(false);
  const [sent, setSent] = useState(false);
  const { test, renew } = usePhone.getState();
  const own = state.server !== PUBLIC;
  return (
    <section className="mt-7 flex gap-7">
      {kind === "android" && <Code text={state.appLink} />}
      <div className="min-w-0 flex-1">
        <Segmented
          value={kind}
          onChange={setKind}
          options={[
            { value: "android", label: "Android" },
            { value: "iphone", label: "iPhone" },
          ]}
        />
        <ol className="mt-3.5 flex list-decimal flex-col gap-1.5 pl-4 text-ui leading-relaxed text-fg-2 marker:text-fg-4">
          <li>
            Install the app “ntfy” from{" "}
            {kind === "android" ? "Google Play or F-Droid" : "the App Store"}.
          </li>
          {kind === "android" ? (
            <li>Scan this code with the camera. The app opens and connects.</li>
          ) : (
            <li>
              {own && <>Enter {state.server} as default server in its settings. </>}
              Tap + in the app and type this name:
            </li>
          )}
          <li>Send a test and press one of its buttons.</li>
        </ol>
        <button
          type="button"
          onClick={() => void copyText(state.topic).then(() => toast("Name copied"))}
          title="Copy"
          className={cn(
            "group mt-3 flex items-center gap-2 font-mono text-fg transition-colors hover:text-ink",
            kind === "iphone" ? "text-[19px] tracking-wide" : "text-[13px]",
          )}
        >
          {state.topic}
          <Copy className="size-3.5 text-fg-4 group-hover:text-fg-2" />
        </button>
        <div className="mt-4 flex flex-wrap items-center gap-2">
          <Button
            variant="secondary"
            size="sm"
            disabled={sending}
            onClick={async () => {
              setSending(true);
              setSent(await test());
              setSending(false);
            }}
          >
            <Send /> Send a test
          </Button>
          <Button size="sm" onClick={() => void renew()} title="The old code stops working">
            <RefreshCw /> New code
          </Button>
        </div>
        <p
          className={cn(
            "mt-2.5 flex min-h-5 items-center gap-1.5 text-2xs",
            state.problem ? "text-rose" : state.tested ? "text-mint" : "text-fg-3",
          )}
        >
          {state.problem ? (
            <>
              <TriangleAlert className="size-3.5 shrink-0" /> {state.problem}
            </>
          ) : state.tested ? (
            <>
              <Check className="size-3.5 shrink-0" /> It works. You pressed {state.tested}.
            </>
          ) : sent ? (
            "Sent. Press a button on your phone."
          ) : (
            "Keep the name to yourself. Whoever knows it can read along and answer."
          )}
        </p>
      </div>
    </section>
  );
}

function Code({ text }: { text: string }) {
  const { size, path } = useMemo(() => {
    const qr = encode(text, { ecc: "M", border: 2 });
    let path = "";
    qr.data.forEach((row, y) => {
      row.forEach((on, x) => {
        if (on) path += `M${x} ${y}h1v1h-1z`;
      });
    });
    return { size: qr.size, path };
  }, [text]);
  return (
    <svg
      viewBox={`0 0 ${size} ${size}`}
      role="img"
      aria-label="Code to scan with your phone"
      shapeRendering="crispEdges"
      className="size-[196px] shrink-0 rounded-card bg-white"
    >
      <path d={path} fill="#000" />
    </svg>
  );
}

function Server({ state }: { state: PhoneState }) {
  const { change } = usePhone.getState();
  const [server, setServer] = useState(state.server);
  const [token, setToken] = useState("");
  const own = state.server !== PUBLIC;
  return (
    <Group list title="Server">
      <Row
        label="Address"
        hint={
          own
            ? "Messages only go through your own server."
            : "Messages go through ntfy.sh, which can read them and keeps them for up to 12 hours. You can also run your own server."
        }
      >
        <TextField
          value={server}
          aria-label="Address of the server"
          className="w-[230px]"
          onChange={(e) => setServer(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
          onBlur={async () => {
            if (server.trim() !== state.server) await change({ server });
            setServer(usePhone.getState().state?.server ?? state.server);
          }}
        />
      </Row>
      {own && (
        <Row label="Access token" hint="Only if your server asks for one.">
          <TextField
            value={token}
            type="password"
            aria-label="Access token"
            placeholder={state.hasToken ? "Saved" : "tk_…"}
            className="w-[230px]"
            onChange={(e) => setToken(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
            onBlur={async () => {
              if (token.trim() && (await change({ token }))) setToken("");
            }}
          />
          {state.hasToken && (
            <Button size="sm" onClick={() => void change({ token: "" })}>
              Remove
            </Button>
          )}
        </Row>
      )}
    </Group>
  );
}
