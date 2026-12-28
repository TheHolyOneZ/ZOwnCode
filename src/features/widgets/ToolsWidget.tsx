import { ChevronDown, RotateCw } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Tip } from "@/components/ui/tooltip";
import { useMinute } from "@/hooks/useSeconds";
import { timeAgo } from "@/lib/clock";
import { cn } from "@/lib/cn";
import { errorMessage, ipc } from "@/lib/ipc";
import { withNewest } from "@/lib/mcpServers";
import type { McpHealth, McpSeen } from "@/lib/types";
import { useMcpSeen, useTools } from "@/stores/mcpSeen";
import { useUi } from "@/stores/ui";
import { Frame, Quiet } from "./bits";

const HEALTH: Record<McpHealth, { say: string; dot: string }> = {
  on: { say: "Active", dot: "bg-mint" },
  starting: { say: "Starting", dot: "bg-iris animate-breathe" },
  idle: { say: "Starts when needed", dot: "bg-fg-4" },
  sign_in: { say: "Needs you to sign in", dot: "bg-amber" },
  failed: { say: "Not working", dot: "bg-rose" },
  off: { say: "Off", dot: "bg-line-3" },
};

const openTools = () => useUi.getState().openSettings("tools");

export function ToolsWidget() {
  const list = useTools();
  const [busy, setBusy] = useState(false);
  if (!list) return <Frame>{null}</Frame>;
  if (list.length === 0)
    return (
      <Frame>
        <Quiet>No MCP servers yet. They give every model more tools.</Quiet>
        <Button size="sm" variant="secondary" onClick={openTools}>
          Add one
        </Button>
      </Frame>
    );
  const active = list.filter((s) => s.health === "on").length;
  const wanted = list.filter((s) => s.health !== "off").length;
  const old = list.filter((s) => s.newest === false && s.health !== "off").length;
  const refresh = async () => {
    setBusy(true);
    const servers = await ipc.listMcpServers().catch(() => []);
    await Promise.all(
      servers.filter((s) => s.enabled).map((s) => ipc.testMcpServer(s, false).catch(() => {})),
    );
    await useMcpSeen.getState().load(true);
    setBusy(false);
  };
  return (
    <Frame>
      <div className="flex h-7 items-center gap-2 text-2xs text-fg-3">
        <span>
          {active} of {wanted} active
          {old > 0 && <span className="text-amber">, {old} with a newer version</span>}
        </span>
        <Tip label="Check all of them now">
          <Button
            size="icon-sm"
            aria-label="Check all of them now"
            className="ml-auto"
            disabled={busy}
            onClick={() => void refresh()}
          >
            <RotateCw className={cn(busy && "animate-spin")} />
          </Button>
        </Tip>
      </div>
      <ul>
        {list.map((s) => (
          <Server key={s.id} server={s} />
        ))}
      </ul>
    </Frame>
  );
}

function versionLine(s: McpSeen, now: number): { text: string; old?: boolean } | null {
  if (s.newest === false) return { text: `${s.version}, but ${s.latest} is out`, old: true };
  if (s.newest) return { text: `${s.version}, the newest` };
  if (s.filesAt) return { text: `Its files changed ${timeAgo(s.filesAt, now)}` };
  if (s.latest && s.version) return { text: `${s.version}. Newest is ${s.latest}` };
  if (s.latest) return { text: `Newest is ${s.latest}` };
  return s.version ? { text: `Version ${s.version}` } : null;
}

function Server({ server: s }: { server: McpSeen }) {
  const [open, setOpen] = useState(false);
  const now = useMinute();
  const health = HEALTH[s.health];
  const version = versionLine(s, now);
  const recent = s.changedAt && now - s.changedAt < 48 * 3600_000;
  const facts: [string, string | undefined][] = [
    ["State", s.since ? `${health.say}, started ${timeAgo(s.since, now)}` : health.say],
    s.filesAt && s.newest === undefined
      ? ["Files changed", timeAgo(s.filesAt, now)]
      : ["Version", version?.text],
    ["Last updated", s.latestAt ? timeAgo(s.latestAt, now) : undefined],
    [
      "Tools changed",
      s.changedAt ? `${timeAgo(s.changedAt, now)}. ${s.change ?? ""}` : "Not since you added it",
    ],
    ["Last used", s.usedAt ? `${timeAgo(s.usedAt, now)}, ${s.usedTool}` : "Not yet"],
    ["Calls", s.calls > 0 ? s.calls.toLocaleString() : undefined],
  ];
  return (
    <li className="border-b border-line last:border-0">
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className="group/s flex w-full items-start gap-2.5 py-2 text-left"
      >
        <span
          role="img"
          aria-label={health.say}
          className={cn("mt-[7px] size-2 shrink-0 rounded-full", health.dot)}
        />
        <span className={cn("min-w-0 flex-1", s.health === "off" && "opacity-55")}>
          <span className="flex items-baseline gap-2">
            <span className="truncate text-ui font-medium text-fg">{s.name}</span>
            <span className="ml-auto shrink-0 text-2xs text-fg-3 tabular-nums">
              {s.tools.length > 0 && `${s.tools.length} ${s.tools.length === 1 ? "tool" : "tools"}`}
            </span>
          </span>
          <span className="block truncate text-2xs text-fg-3">
            {s.health === "on" || s.health === "idle" ? (
              <>
                {version && <span className={cn(version.old && "text-amber")}>{version.text}</span>}
                {version && s.usedAt && ". "}
                {s.usedAt && `Used ${timeAgo(s.usedAt, now)}`}
                {!version && !s.usedAt && health.say}
              </>
            ) : (
              <span
                className={cn(
                  s.health === "failed" && "text-rose",
                  s.health === "sign_in" && "text-amber",
                )}
              >
                {health.say}
              </span>
            )}
          </span>
          {recent && s.change && !open && (
            <span className="block truncate text-2xs text-mint">{s.change}</span>
          )}
        </span>
        <ChevronDown
          className={cn(
            "mt-1 size-3.5 shrink-0 text-fg-4 transition-transform group-hover/s:text-fg",
            !open && "-rotate-90",
          )}
        />
      </button>
      {open && (
        <div className="pb-3 pl-[18px]">
          {s.problem && (
            <p className="selectable mb-2 text-2xs leading-relaxed whitespace-pre-wrap text-fg-3">
              {s.problem}
            </p>
          )}
          <dl className="grid grid-cols-[88px_minmax(0,1fr)] gap-x-3 gap-y-1 text-2xs">
            {facts.map(
              ([name, value]) =>
                value && (
                  <div key={name} className="contents">
                    <dt className="text-fg-4">{name}</dt>
                    <dd className="text-fg-2">{value}</dd>
                  </div>
                ),
            )}
          </dl>
          {s.tools.length > 0 && (
            <p className="selectable mt-2 max-h-24 overflow-y-auto font-mono text-[11.5px] leading-relaxed text-fg-3">
              {s.tools.join(", ")}
            </p>
          )}
          <Acts server={s} />
        </div>
      )}
    </li>
  );
}

function Acts({ server: s }: { server: McpSeen }) {
  const [busy, setBusy] = useState(false);
  const act = async (work: () => Promise<unknown>) => {
    setBusy(true);
    try {
      await work();
    } catch (e) {
      toast.error(errorMessage(e));
    }
    await useMcpSeen.getState().load(true);
    setBusy(false);
  };
  const again = async () => {
    const mine = (await ipc.listMcpServers()).find((x) => x.id === s.id);
    if (mine) await ipc.testMcpServer(mine, true);
  };
  const update = async () => {
    const all = await ipc.listMcpServers();
    await ipc.saveMcpServers(
      all.map((x) => (x.id === s.id ? { ...x, command: withNewest(x.command) } : x)),
    );
    await again();
    toast.success(`${s.name} now always uses the newest version`);
  };
  return (
    <div className="mt-2.5 flex flex-wrap gap-1.5">
      {s.newest === false && (
        <Button size="xs" variant="primary" disabled={busy} onClick={() => void act(update)}>
          Update to {s.latest}
        </Button>
      )}
      {s.health !== "off" && (
        <Button size="xs" variant="secondary" disabled={busy} onClick={() => void act(again)}>
          {busy && <RotateCw className="animate-spin" />} Restart
        </Button>
      )}
      <Button size="xs" onClick={openTools}>
        Settings
      </Button>
    </div>
  );
}
