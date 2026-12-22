import { Loader2 } from "lucide-react";
import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { ROW } from "@/components/ui/page";
import { Switch } from "@/components/ui/switch";
import { cn } from "@/lib/cn";
import { ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { AppInfo } from "@/lib/types";
import { useUpdate } from "@/stores/update";
import { Header, Row, Rows } from "./parts";

export function About() {
  const [info, setInfo] = useState<AppInfo | null>(null);
  useEffect(() => {
    if (inTauri)
      ipc
        .appInfo()
        .then(setInfo)
        .catch(() => {});
  }, []);
  return (
    <>
      <Header title="About" sub="ZOwnCode is a desktop workspace for coding with AI models." />
      <Rows>
        {" "}
        <Row label="Version">
          <span className="font-mono text-ui text-fg-2">{info?.version ?? "dev"}</span>
        </Row>
        <Updates />
        <Row label="Platform">
          <span className="font-mono text-ui text-fg-2">
            {info ? `${info.os} ${info.arch}` : "browser"}
          </span>
        </Row>
        <Row label="Data folder" hint="Chats, settings and memories are stored here.">
          <span className="max-w-[360px] truncate font-mono text-2xs text-fg-3">
            {info?.dataDir ?? ""}
          </span>
        </Row>
      </Rows>{" "}
    </>
  );
}

const time = (ms: number) =>
  new Date(ms).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });

function Updates() {
  const status = useUpdate((s) => s.status);
  const auto = useUpdate((s) => s.auto);
  const { check, install, setAuto } = useUpdate.getState();

  useEffect(() => {
    if (inTauri)
      ipc
        .getAutoUpdate()
        .then((auto) => useUpdate.setState({ auto }))
        .catch(() => {});
  }, []);

  const busy = ["checking", "downloading", "installing"].includes(status.phase);
  const info = "info" in status ? status.info : undefined;

  let hint: React.ReactNode;
  switch (status.phase) {
    case "idle":
      hint = "New versions come from GitHub Releases and must carry ZOwnCode's signature.";
      break;
    case "checking":
      hint = "Checking…";
      break;
    case "current":
      hint = `You're on the latest version. Checked at ${time(status.checkedAt)}.`;
      break;
    case "available":
      hint = `Version ${status.info.version} is available. Updating restarts the app.`;
      break;
    case "downloading":
      hint = status.total
        ? `Downloading ${status.info.version}… ${Math.round((status.downloaded / status.total) * 100)}%`
        : `Downloading ${status.info.version}…`;
      break;
    case "installing":
      hint = `Installing ${status.info.version}. The app restarts when it's done.`;
      break;
    case "error":
      hint = <span className="text-rose">{status.message}</span>;
      break;
  }

  return (
    <>
      <div className={cn(ROW, "px-4 py-2.5")}>
        <div className="flex items-center justify-between gap-6">
          <div>
            <div className="text-ui text-fg">Updates</div>
            <div className="mt-0.5 max-w-[56ch] text-2xs text-fg-3" aria-live="polite">
              {hint}
            </div>
          </div>
          {info ? (
            <Button variant="primary" size="sm" disabled={busy} onClick={() => void install()}>
              {busy && <Loader2 className="animate-spin" />}
              {status.phase === "error" ? "Try again" : "Update and restart"}
            </Button>
          ) : (
            <Button
              variant="secondary"
              size="sm"
              disabled={busy || !inTauri}
              onClick={() => void check()}
            >
              {busy && <Loader2 className="animate-spin" />}
              Check for updates
            </Button>
          )}
        </div>
        {info?.notes && (
          <div className="well mt-3 max-h-40 overflow-y-auto whitespace-pre-wrap rounded-ctl px-3 py-2.5 text-2xs leading-relaxed text-fg-3">
            {info.notes}
          </div>
        )}
      </div>
      <Row label="Check automatically" hint="Look for a new version on startup and every 6 hours.">
        <Switch
          checked={auto}
          disabled={!inTauri}
          onCheckedChange={(v) => void setAuto(v)}
          aria-label="Check for updates automatically"
        />
      </Row>
    </>
  );
}
