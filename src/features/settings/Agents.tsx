import { openUrl } from "@tauri-apps/plugin-opener";
import {
  ChevronDown,
  Copy,
  Download,
  ExternalLink,
  Loader2,
  Plus,
  RefreshCw,
  Trash2,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Meter } from "@/components/ui/meter";
import { LIST, ROW, SearchBox } from "@/components/ui/page";
import { Switch } from "@/components/ui/switch";
import { envPatch, parseEnv } from "@/lib/agentOptions";
import { cn } from "@/lib/cn";
import { errorMessage, ipc } from "@/lib/ipc";
import type { AgentInfo, AgentListing } from "@/lib/types";
import { useAgents } from "@/stores/agents";
import { AgentOptionRows, useAgentChoices } from "../composer/AgentOptions";
import { AgentMark } from "../composer/ProviderMark";
import { AREA, Group, Header, Tag, TextField } from "./parts";

const PREVIEW = 8;
const FIRST = ["opencode", "gemini", "github-copilot-cli", "goose", "qwen-code", "cursor"];

export function Agents() {
  const { loaded, agents, catalog, catalogError } = useAgents();
  const { load, loadCatalog } = useAgents.getState();
  const [custom, setCustom] = useState(false);
  const [refreshing, setRefreshing] = useState(false);

  useEffect(() => {
    void load();
    void loadCatalog();
  }, [load, loadCatalog]);

  return (
    <>
      <Header
        title="Agents"
        sub="Run other coding agents inside ZOwnCode. They keep their own sign-in and models, and you get the same approvals, diffs and undo. Claude and ChatGPT plans are under Providers."
      />
      {agents.length > 0 && (
        <Group list title="Your agents">
          {agents.map((a) => (
            <AgentCard key={a.providerId} agent={a} />
          ))}
        </Group>
      )}
      <Group
        title={agents.length > 0 ? "Add another" : "Add an agent"}
        hint="From the public Agent Client Protocol list"
      >
        {catalogError && (
          <p className="text-2xs leading-relaxed text-amber">
            The list could not be loaded: {catalogError}
          </p>
        )}
        {catalog === null ? (
          <div className="flex items-center gap-2 py-4 text-ui text-fg-3">
            <Loader2 className="size-4 animate-spin" /> Loading the list
          </div>
        ) : (
          <Catalog list={catalog} />
        )}
        <div className="flex items-center gap-1.5">
          <Button variant="secondary" size="sm" onClick={() => setCustom((v) => !v)}>
            <Plus /> Use my own command
          </Button>
          <Button
            variant="ghost"
            size="sm"
            disabled={refreshing || !loaded}
            onClick={async () => {
              setRefreshing(true);
              await loadCatalog(true);
              await load();
              setRefreshing(false);
            }}
          >
            {refreshing ? <Loader2 className="animate-spin" /> : <RefreshCw />} Refresh the list
          </Button>
        </div>
        {custom && <CustomAgent onDone={() => setCustom(false)} />}
      </Group>
    </>
  );
}

function rank(l: AgentListing): number {
  if (l.found) return -1;
  const at = FIRST.indexOf(l.id);
  return at < 0 ? FIRST.length : at;
}

function Catalog({ list }: { list: AgentListing[] }) {
  const [q, setQ] = useState("");
  const [all, setAll] = useState(false);
  const rows = useMemo(() => {
    const words = q.toLowerCase().split(/\s+/).filter(Boolean);
    return list
      .filter((l) => !l.added)
      .filter((l) => {
        const hay = `${l.name} ${l.id} ${l.description}`.toLowerCase();
        return words.every((w) => hay.includes(w));
      })
      .sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name));
  }, [list, q]);
  const shown = q || all ? rows : rows.slice(0, PREVIEW);
  if (list.length === 0) return null;
  return (
    <>
      <SearchBox value={q} onChange={setQ} label={`Search ${list.length} agents`} className="h-8" />
      <div className={LIST}>
        {shown.map((l) => (
          <Listing key={l.id} listing={l} />
        ))}
        {rows.length === 0 && <p className="px-4 py-4 text-ui text-fg-3">No agent matches.</p>}
        {shown.length < rows.length && (
          <button
            type="button"
            onClick={() => setAll(true)}
            className="flex h-9 w-full items-center px-4 text-2xs text-iris hover:bg-glass-2"
          >
            Show {rows.length - shown.length} more
          </button>
        )}
      </div>
    </>
  );
}

const SOURCE: Record<string, string> = {
  npm: "Installs with npm",
  download: "Downloads the program",
  python: "Runs with uv",
};

function Listing({ listing: l }: { listing: AgentListing }) {
  const progress = useAgents((s) => s.progress[l.id]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const add = async (installed: boolean) => {
    setBusy(true);
    setError(null);
    try {
      const agent = await useAgents.getState().add({ registryId: l.id, installed, env: {} });
      toast.success(
        agent.needsSignIn
          ? `${agent.name} is added. It needs a sign-in.`
          : `${agent.name} is ready`,
      );
    } catch (e) {
      setError(errorMessage(e));
      setBusy(false);
    }
  };

  return (
    <div className={cn(ROW, "px-4 py-2.5")}>
      <div className="flex items-center gap-3.5">
        <AgentMark
          icon={l.icon}
          name={l.name}
          className="size-7 shrink-0 rounded-ctl bg-glass-2 p-1.5"
        />
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2">
            <span className="truncate text-ui font-medium text-fg">{l.name}</span>
            {l.found && <Tag tone="ok">On this computer</Tag>}
            {l.website && (
              <button
                type="button"
                aria-label={`Open the ${l.name} website`}
                onClick={() => openUrl(l.website ?? "").catch(() => {})}
                className="text-fg-4 transition-colors hover:text-fg-2"
              >
                <ExternalLink className="size-3" />
              </button>
            )}
          </div>
          <p className="truncate text-2xs text-fg-3" title={l.description}>
            {l.description}
          </p>
          <p className="mt-0.5 text-2xs text-fg-4">
            {[l.source && SOURCE[l.source], l.version, l.license].filter(Boolean).join(", ")}
          </p>
        </div>
        {l.found && (
          <Button variant="secondary" size="sm" disabled={busy} onClick={() => void add(true)}>
            {busy && <Loader2 className="animate-spin" />} Add
          </Button>
        )}
        {!l.found && l.source && !l.missing && (
          <Button variant="secondary" size="sm" disabled={busy} onClick={() => void add(false)}>
            {busy ? <Loader2 className="animate-spin" /> : <Download />} Install
          </Button>
        )}
        {!l.found && l.missing && (
          <span className="max-w-[170px] text-right text-2xs text-fg-4">{l.missing}</span>
        )}
      </div>
      {busy && progress && (
        <div role="status" className="mt-2 flex items-center gap-2 pl-[42px] text-2xs text-fg-3">
          {progress.percent !== undefined && (
            <Meter value={progress.percent / 100} className="w-24" />
          )}
          <span className="min-w-0 truncate">{progress.text}</span>
        </div>
      )}
      {error && (
        <p className="selectable mt-2 pl-[42px] text-2xs leading-relaxed whitespace-pre-wrap text-rose">
          {error}
        </p>
      )}
    </div>
  );
}

function CustomAgent({ onDone }: { onDone: () => void }) {
  const [name, setName] = useState("");
  const [command, setCommand] = useState("");
  const [env, setEnv] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const submit = async () => {
    setBusy(true);
    setError(null);
    try {
      const agent = await useAgents.getState().add({
        installed: false,
        name: name.trim() || undefined,
        command: command.trim(),
        env: parseEnv(env),
      });
      toast.success(`${agent.name} is ready`);
      onDone();
    } catch (e) {
      setError(errorMessage(e));
      setBusy(false);
    }
  };

  return (
    <form
      className="lit-2 flex flex-col gap-2.5 rounded-card bg-glass px-4 py-3.5"
      onSubmit={(e) => {
        e.preventDefault();
        if (command.trim()) void submit();
      }}
    >
      <div className="grid grid-cols-[1fr_1.8fr] gap-2">
        <TextField
          autoFocus
          placeholder="Name"
          aria-label="Agent name"
          value={name}
          onChange={(e) => setName(e.target.value)}
        />
        <TextField
          placeholder="my-agent --acp"
          aria-label="Command that starts the agent"
          className="font-mono text-[12.5px]"
          value={command}
          onChange={(e) => setCommand(e.target.value)}
        />
      </div>
      <textarea
        rows={2}
        spellCheck={false}
        aria-label="Environment"
        placeholder={"API_KEY=…\nOne KEY=value per line (optional, kept in your system keychain)"}
        className={AREA}
        value={env}
        onChange={(e) => setEnv(e.target.value)}
      />
      <p className="text-2xs leading-relaxed text-fg-4">
        The command must speak the Agent Client Protocol. It runs with your user account.
      </p>
      {error && (
        <p className="selectable text-2xs leading-relaxed whitespace-pre-wrap text-rose">{error}</p>
      )}
      <div className="flex justify-end gap-1.5">
        <Button variant="ghost" size="sm" onClick={onDone}>
          Cancel
        </Button>
        <Button type="submit" variant="primary" size="sm" disabled={busy || !command.trim()}>
          {busy && <Loader2 className="animate-spin" />} Add
        </Button>
      </div>
    </form>
  );
}

type Task = "check" | "update" | "remove" | "sign-in" | "sign-out" | "save";

function AgentCard({ agent }: { agent: AgentInfo }) {
  const { put, save, remove } = useAgents.getState();
  const progress = useAgents((s) => (agent.registryId ? s.progress[agent.registryId] : undefined));
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState<Task | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [sure, setSure] = useState(false);

  const run = async (task: Task, job: () => Promise<unknown>, done?: string) => {
    setBusy(task);
    setError(null);
    try {
      await job();
      if (done) toast.success(done);
    } catch (e) {
      setError(errorMessage(e));
    }
    setBusy(null);
  };
  const id = agent.providerId;

  return (
    <div className={cn(ROW, "px-4 py-2.5")}>
      <div className="flex items-center gap-3.5">
        <AgentMark
          icon={agent.icon}
          name={agent.name}
          className="size-7 shrink-0 rounded-ctl bg-glass-2 p-1.5"
        />
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2">
            <span className="truncate text-ui font-medium text-fg">{agent.name}</span>
            {agent.needsSignIn ? <Tag tone="warn">Needs sign-in</Tag> : <Tag tone="ok">Ready</Tag>}
          </div>
          <div className="truncate text-2xs text-fg-3">
            {[agent.version, agent.managed ? "installed by ZOwnCode" : agent.command]
              .filter(Boolean)
              .join(", ")}
          </div>
        </div>
        {agent.update && (
          <Button
            variant="secondary"
            size="sm"
            disabled={!!busy}
            onClick={() =>
              void run(
                "update",
                async () => put(await ipc.updateAgent(id)),
                `${agent.name} is up to date`,
              )
            }
          >
            {busy === "update" && <Loader2 className="animate-spin" />} Update to {agent.update}
          </Button>
        )}
        <Button
          variant="ghost"
          size="sm"
          disabled={!!busy}
          onClick={() =>
            void run("check", async () => put(await ipc.checkAgent(id)), `${agent.name} answers`)
          }
        >
          {busy === "check" && <Loader2 className="animate-spin" />} Check
        </Button>
        <Button
          variant="ghost"
          size="sm"
          aria-expanded={open}
          aria-label={`${agent.name} settings`}
          onClick={() => setOpen((v) => !v)}
        >
          <ChevronDown className={cn("transition-transform", open && "rotate-180")} />
        </Button>
      </div>
      {agent.unasked && (
        <p className="mt-2 pl-[42px] text-2xs leading-relaxed text-amber">
          This agent has acted without asking, even though the chat's approvals called for it. It
          decides itself when to ask, so check its own settings.
        </p>
      )}
      {busy === "update" && progress && (
        <p role="status" className="mt-2 pl-[42px] text-2xs text-fg-3">
          {progress.text}
        </p>
      )}
      {(agent.needsSignIn || busy === "sign-in") && (
        <SignIn
          agent={agent}
          busy={busy === "sign-in"}
          onSignIn={(method) =>
            void run(
              "sign-in",
              async () => put(await ipc.agentSignIn(id, method)),
              `Signed in to ${agent.name}`,
            )
          }
          onCheck={() => void run("check", async () => put(await ipc.checkAgent(id)))}
        />
      )}
      {error && (
        <p className="selectable mt-2.5 text-2xs leading-relaxed whitespace-pre-wrap text-rose">
          {error}
        </p>
      )}
      {open && (
        <Details
          agent={agent}
          busy={busy}
          onSave={(patch) => run("save", () => save(id, patch), "Saved")}
          footer={
            <>
              {agent.canSignOut && !agent.needsSignIn && (
                <Button
                  variant="ghost"
                  size="sm"
                  disabled={!!busy}
                  onClick={() =>
                    void run("sign-out", async () => put(await ipc.agentSignOut(id)), "Signed out")
                  }
                >
                  {busy === "sign-out" && <Loader2 className="animate-spin" />} Sign out
                </Button>
              )}
              <Button
                variant={sure ? "danger" : "ghost"}
                size="sm"
                disabled={!!busy}
                onBlur={() => setSure(false)}
                onClick={() => {
                  if (sure) void run("remove", () => remove(id), `Removed ${agent.name}`);
                  else setSure(true);
                }}
              >
                <Trash2 /> {sure ? "Remove for good" : "Remove"}
              </Button>
            </>
          }
        />
      )}
    </div>
  );
}

function SignIn({
  agent,
  busy,
  onSignIn,
  onCheck,
}: {
  agent: AgentInfo;
  busy: boolean;
  onSignIn: (method: string) => void;
  onCheck: () => void;
}) {
  return (
    <div className="mt-3 flex flex-col gap-2 border-t border-line pt-3">
      {busy ? (
        <div className="flex items-center justify-between gap-3 text-2xs text-fg-3">
          <span className="flex items-center gap-2">
            <Loader2 className="size-3.5 animate-spin" /> Finish the sign-in in your browser.
          </span>
          <Button variant="ghost" size="sm" onClick={() => void ipc.agentCancelSignIn()}>
            Cancel
          </Button>
        </div>
      ) : (
        <>
          {agent.signIn.length === 0 && (
            <p className="text-2xs leading-relaxed text-fg-3">
              Press Check to see how this agent signs in, or add its key below.
            </p>
          )}
          {agent.signIn.map((s) => (
            <div key={s.id} className="flex items-center justify-between gap-3">
              <div className="min-w-0">
                <div className="text-ui text-fg-2">{s.name}</div>
                {s.command ? (
                  <code className="selectable block truncate font-mono text-[11.5px] text-fg-4">
                    {s.command}
                  </code>
                ) : (
                  s.description && <div className="text-2xs text-fg-4">{s.description}</div>
                )}
              </div>
              {s.command ? (
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => {
                    void navigator.clipboard.writeText(s.command ?? "");
                    toast("Copied. Run it in a terminal, then press Check.");
                  }}
                >
                  <Copy /> Copy command
                </Button>
              ) : (
                <Button variant="secondary" size="sm" onClick={() => onSignIn(s.id)}>
                  Sign in
                </Button>
              )}
            </div>
          ))}
          {agent.signIn.some((s) => /key/i.test(`${s.name} ${s.description}`)) && (
            <p className="text-2xs leading-relaxed text-fg-4">
              Using a key? Open this card and add it under Environment first.
            </p>
          )}
          {agent.signIn.some((s) => s.command) && (
            <button
              type="button"
              onClick={onCheck}
              className="self-start text-2xs text-iris hover:underline"
            >
              I have signed in
            </button>
          )}
        </>
      )}
    </div>
  );
}

function Details({
  agent,
  busy,
  onSave,
  footer,
}: {
  agent: AgentInfo;
  busy: Task | null;
  onSave: (patch: Parameters<ReturnType<typeof useAgents.getState>["save"]>[1]) => Promise<void>;
  footer: React.ReactNode;
}) {
  const known = agent.envNames.map((n) => `${n}=`).join("\n");
  const [name, setName] = useState(agent.name);
  const [command, setCommand] = useState(agent.command);
  const [env, setEnv] = useState(known);
  const chosen = useAgentChoices(agent);
  const dirty = name.trim() !== agent.name || command.trim() !== agent.command || env !== known;

  return (
    <div className="mt-3.5 flex flex-col gap-3 border-t border-line pt-3.5">
      <form
        className="grid grid-cols-[96px_1fr] items-center gap-x-3 gap-y-2.5"
        onSubmit={async (e) => {
          e.preventDefault();
          await onSave({
            name: name.trim() !== agent.name ? name.trim() : undefined,
            command: command.trim() !== agent.command ? command.trim() : undefined,
            env: env !== known ? envPatch(env, agent.envNames) : undefined,
          });
        }}
      >
        <label htmlFor={`${agent.providerId}-name`} className="text-ui text-fg-3">
          Name
        </label>
        <TextField
          id={`${agent.providerId}-name`}
          value={name}
          onChange={(e) => setName(e.target.value)}
        />
        <label htmlFor={`${agent.providerId}-cmd`} className="text-ui text-fg-3">
          Command
        </label>
        <TextField
          id={`${agent.providerId}-cmd`}
          className="font-mono text-[12px]"
          value={command}
          onChange={(e) => setCommand(e.target.value)}
        />
        <label htmlFor={`${agent.providerId}-env`} className="self-start pt-1.5 text-ui text-fg-3">
          Environment
        </label>
        <div>
          <textarea
            id={`${agent.providerId}-env`}
            rows={Math.max(2, agent.envNames.length + 1)}
            spellCheck={false}
            placeholder="API_KEY=…"
            className={AREA}
            value={env}
            onChange={(e) => setEnv(e.target.value)}
          />
          <p className="mt-1 text-2xs leading-relaxed text-fg-4">
            Kept in your system keychain. An empty value keeps the saved one, removing a line
            deletes it.
          </p>
        </div>
        {dirty && (
          <div className="col-start-2">
            <Button type="submit" variant="primary" size="sm" disabled={!!busy}>
              {busy === "save" && <Loader2 className="animate-spin" />} Save
            </Button>
          </div>
        )}
      </form>
      <div className="flex items-center justify-between gap-4 border-t border-line pt-3">
        <div>
          <div className="text-ui text-fg-2">Share my MCP servers</div>
          <div className="mt-0.5 text-2xs leading-relaxed text-fg-4">
            Passes the servers from Tools, with their keys, to this agent. It then calls them
            directly.
          </div>
        </div>
        <Switch
          checked={agent.shareMcp}
          onCheckedChange={(shareMcp) => void onSave({ shareMcp })}
          aria-label="Share my MCP servers"
        />
      </div>
      {agent.options.length > 0 && (
        <div className="border-t border-line pt-2">
          <p className="pb-1 text-2xs text-fg-4">New chats start with</p>
          <AgentOptionRows
            options={agent.options}
            chosen={chosen}
            onChange={(o, v) => void useAgents.getState().choose(agent.providerId, o, v)}
          />
        </div>
      )}
      <div className="flex justify-end gap-1.5 border-t border-line pt-3">{footer}</div>
    </div>
  );
}
