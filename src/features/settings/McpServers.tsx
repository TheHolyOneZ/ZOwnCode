import {
  ChevronDown,
  ExternalLink,
  Globe,
  Loader2,
  LogOut,
  Pencil,
  Plus,
  Terminal,
  X,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { LIST, ROW } from "@/components/ui/page";
import { Switch } from "@/components/ui/switch";
import { Tip } from "@/components/ui/tooltip";
import { parseEnv } from "@/lib/agentOptions";
import { cn } from "@/lib/cn";
import { errorMessage, ipc } from "@/lib/ipc";
import { freeName, isAddress, nameFor, parseHeaders, readSnippet } from "@/lib/mcpServers";
import { inTauri } from "@/lib/platform";
import type { AppError, McpAccess, McpServer, McpTool } from "@/lib/types";
import { AREA, Tag, TextField } from "./parts";

type Status =
  | { state: "idle" }
  | { state: "testing" }
  | { state: "signing" }
  | { state: "ok"; tools: McpTool[] }
  | { state: "error"; message: string; signIn: boolean };

const IDLE: Status = { state: "idle" };
const NO_ACCESS: McpAccess = { headers: [], signedIn: false };

const kindOf = (e: unknown) =>
  e && typeof e === "object" && "kind" in e ? (e as AppError).kind : null;

function useConnection() {
  const [status, setStatus] = useState<Status>(IDLE);

  const test = async (server: McpServer, signIn = true, renew = true): Promise<boolean> => {
    setStatus({ state: "testing" });
    try {
      setStatus({ state: "ok", tools: await ipc.testMcpServer(server, renew) });
      return true;
    } catch (e) {
      const own = signIn && !!server.url && kindOf(e) === "auth";
      const access = own ? await ipc.mcpAccess(server.id).catch(() => NO_ACCESS) : NO_ACCESS;
      setStatus({
        state: "error",
        message: errorMessage(e),
        signIn: own && !access.headers.some((h) => h.toLowerCase() === "authorization"),
      });
      return false;
    }
  };

  const signIn = async (server: McpServer): Promise<boolean> => {
    setStatus({ state: "signing" });
    try {
      await ipc.signInMcpServer(server);
      return await test(server);
    } catch (e) {
      if (kindOf(e) === "cancelled") setStatus(IDLE);
      else setStatus({ state: "error", message: errorMessage(e), signIn: true });
      return false;
    }
  };

  return { status, setStatus, test, signIn };
}

export function McpServers() {
  const [servers, setServers] = useState<McpServer[] | null>(null);
  const [form, setForm] = useState<McpServer | "new" | null>(null);

  useEffect(() => {
    if (!inTauri) {
      setServers([]);
      return;
    }
    ipc
      .listMcpServers()
      .then(setServers)
      .catch((e) => toast.error(errorMessage(e)));
  }, []);

  const persist = async (next: McpServer[]) => {
    const before = servers;
    setServers(next);
    try {
      await ipc.saveMcpServers(next);
      return true;
    } catch (e) {
      setServers(before);
      toast.error(errorMessage(e));
      return false;
    }
  };

  if (!servers) return null;
  return (
    <>
      {servers.length === 0 && !form && <p className="text-ui text-fg-3">No servers yet.</p>}
      <div className={servers.length > 0 ? LIST : "hidden"}>
        {servers.map((s) =>
          form !== "new" && form?.id === s.id ? (
            <ServerForm
              key={s.id}
              server={s}
              taken={servers.filter((x) => x.id !== s.id).map((x) => x.name)}
              onCancel={() => setForm(null)}
              onSave={async (next) => {
                if (await persist(servers.map((x) => (x.id === s.id ? next : x)))) setForm(null);
              }}
            />
          ) : (
            <ServerRow
              key={s.id}
              server={s}
              onEdit={() => setForm(s)}
              onToggle={(enabled) =>
                void persist(servers.map((x) => (x.id === s.id ? { ...x, enabled } : x)))
              }
              onRemove={() => void persist(servers.filter((x) => x.id !== s.id))}
            />
          ),
        )}
      </div>
      {form === "new" ? (
        <ServerForm
          taken={servers.map((x) => x.name)}
          onCancel={() => setForm(null)}
          onSave={async (server) => {
            if (!(await persist([...servers, server]))) return;
            setForm(null);
            toast.success(`Connected ${server.name}`);
          }}
        />
      ) : (
        <Button
          variant="secondary"
          size="sm"
          className="mt-1 self-start"
          disabled={!inTauri}
          onClick={() => setForm("new")}
        >
          <Plus /> Add a server
        </Button>
      )}
    </>
  );
}

function IconButton({
  label,
  danger,
  onClick,
  children,
}: {
  label: string;
  danger?: boolean;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <Tip label={label}>
      <button
        type="button"
        aria-label={label}
        onClick={onClick}
        className={cn(
          "grid size-6 place-items-center rounded-[6px] text-fg-4 transition-colors hover:bg-glass-2 [&_svg]:size-3.5",
          danger ? "hover:text-rose" : "hover:text-fg",
        )}
      >
        {children}
      </button>
    </Tip>
  );
}

function ServerRow({
  server,
  onToggle,
  onEdit,
  onRemove,
}: {
  server: McpServer;
  onToggle: (on: boolean) => void;
  onEdit: () => void;
  onRemove: () => void;
}) {
  const { status, setStatus, test, signIn } = useConnection();
  const [access, setAccess] = useState<McpAccess>(NO_ACCESS);
  const Icon = server.url ? Globe : Terminal;

  // biome-ignore lint/correctness/useExhaustiveDependencies: a finished test can change the sign-in
  useEffect(() => {
    if (server.url)
      ipc
        .mcpAccess(server.id)
        .then(setAccess)
        .catch(() => {});
  }, [server.id, server.url, status.state]);

  const asked = JSON.stringify(server);
  // biome-ignore lint/correctness/useExhaustiveDependencies: look once, and again after an edit
  useEffect(() => {
    if (inTauri && server.enabled) void test(server, true, false);
  }, [asked]);

  const signOut = async () => {
    try {
      setAccess(await ipc.signOutMcpServer(server.id));
      setStatus(IDLE);
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };

  return (
    <div className={cn(ROW, "px-4 py-2.5")}>
      <div className="flex items-center gap-3">
        <Icon
          className={cn("size-4 shrink-0 text-fg-4", !server.enabled && "opacity-60")}
          strokeWidth={1.7}
        />
        <div className={cn("min-w-0 flex-1", !server.enabled && "opacity-60")}>
          <div className="flex items-center gap-2">
            <span className="truncate text-ui font-medium text-fg">{server.name}</span>
            {status.state === "ok" && (
              <Tag tone="ok">
                {status.tools.length} {status.tools.length === 1 ? "tool" : "tools"}
              </Tag>
            )}
            {status.state === "error" && (
              <Tag tone="bad">{status.signIn ? "Signed out" : "Not connected"}</Tag>
            )}
            {status.state !== "error" && access.signedIn && <Tag>Signed in</Tag>}
          </div>
          <code className="mt-0.5 block truncate font-mono text-[11.5px] text-fg-4">
            {server.url ?? server.command}
          </code>
        </div>
        <Button
          variant="secondary"
          size="xs"
          onClick={() => void test(server)}
          disabled={status.state === "testing" || status.state === "signing"}
        >
          {status.state === "testing" && <Loader2 className="animate-spin" />} Refresh
        </Button>
        <Switch
          checked={server.enabled}
          onCheckedChange={onToggle}
          aria-label={`Use ${server.name}`}
        />
        <div className="flex items-center gap-0.5">
          {access.signedIn && (
            <IconButton label={`Sign out of ${server.name}`} onClick={() => void signOut()}>
              <LogOut />
            </IconButton>
          )}
          <IconButton label={`Edit ${server.name}`} onClick={onEdit}>
            <Pencil />
          </IconButton>
          <IconButton label={`Remove ${server.name}`} danger onClick={onRemove}>
            <X />
          </IconButton>
        </div>
      </div>
      <Outcome status={status} onSignIn={() => void signIn(server)} />
      {status.state === "ok" && status.tools.length > 0 && <ToolList tools={status.tools} />}
    </div>
  );
}

function Outcome({ status, onSignIn }: { status: Status; onSignIn: () => void }) {
  if (status.state === "signing")
    return (
      <div className="mt-3 flex items-center gap-2 text-2xs text-fg-3">
        <Loader2 className="size-3.5 animate-spin text-iris" />
        <span>Finish signing in in your browser.</span>
        <Button variant="ghost" size="xs" onClick={() => void ipc.cancelMcpSignIn()}>
          Cancel
        </Button>
      </div>
    );
  if (status.state !== "error") return null;
  return (
    <div className="mt-3 flex flex-col items-start gap-2">
      <p
        className={cn(
          "selectable text-2xs leading-relaxed whitespace-pre-wrap",
          status.signIn ? "text-fg-3" : "text-rose",
        )}
      >
        {status.message}
      </p>
      {status.signIn && (
        <Button variant="primary" size="xs" onClick={onSignIn}>
          <ExternalLink /> Sign in with your browser
        </Button>
      )}
    </div>
  );
}

function ToolList({ tools }: { tools: McpTool[] }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="mt-2">
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
        className="flex items-center gap-1 text-2xs text-fg-3 hover:text-fg"
      >
        <ChevronDown className={cn("size-3 transition-transform", !open && "-rotate-90")} />
        {open ? "Hide tools" : "Show tools"}
      </button>
      {open && (
        <ul className="mt-1.5 flex max-h-60 flex-col gap-1 overflow-auto">
          {tools.map((t) => (
            <li key={t.name} className="text-2xs leading-relaxed">
              <code className="font-mono text-fg-2">{t.name}</code>
              {t.description && <span className="text-fg-4"> {t.description}</span>}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

function Field({
  id,
  label,
  top,
  children,
}: {
  id: string;
  label: string;
  top?: boolean;
  children: React.ReactNode;
}) {
  return (
    <>
      <label htmlFor={id} className={cn("text-ui text-fg-2", top && "self-start pt-1.5")}>
        {label}
      </label>
      {children}
    </>
  );
}

const toLines = (values: Record<string, string>, between: string) =>
  Object.entries(values)
    .map(([k, v]) => `${k}${between}${v}`)
    .join("\n");

function ServerForm({
  server,
  taken,
  onSave,
  onCancel,
}: {
  server?: McpServer;
  taken: string[];
  onSave: (s: McpServer) => Promise<void>;
  onCancel: () => void;
}) {
  const [id] = useState(() => server?.id ?? crypto.randomUUID());
  const [name, setName] = useState(server?.name ?? "");
  const [where, setWhere] = useState(server?.url ?? server?.command ?? "");
  const [env, setEnv] = useState(toLines(server?.env ?? {}, "="));
  const [key, setKey] = useState("");
  const [headers, setHeaders] = useState("");
  const [clientId, setClientId] = useState(server?.clientId ?? "");
  const [appSecret, setAppSecret] = useState("");
  const [more, setMore] = useState(!!server?.clientId);
  const [saved, setSaved] = useState<McpAccess>(NO_ACCESS);
  const [redirect, setRedirect] = useState("");
  const { status, setStatus, test, signIn } = useConnection();
  const kept = useRef(!!server);
  const box = useRef<HTMLFormElement>(null);
  const remote = isAddress(where);
  const busy = status.state === "testing" || status.state === "signing";
  const hasKey = saved.headers.some((h) => h.toLowerCase() === "authorization");
  const others = saved.headers.filter((h) => h.toLowerCase() !== "authorization");

  useEffect(() => {
    ipc
      .mcpRedirectAddress()
      .then(setRedirect)
      .catch(() => {});
    if (kept.current)
      ipc
        .mcpAccess(id)
        .then(setSaved)
        .catch(() => {});
    return () => {
      void ipc.cancelMcpSignIn().catch(() => {});
      if (!kept.current) void ipc.forgetMcpServer(id).catch(() => {});
    };
  }, [id]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: these change the height of the form
  useEffect(() => {
    box.current?.scrollIntoView({ block: "nearest" });
  }, [status.state, more, remote]);

  const change = (text: string) => {
    const found = readSnippet(text);
    if (!found.length) {
      setWhere(text);
      setStatus(IDLE);
      return;
    }
    const [first] = found;
    const { Authorization, authorization, ...rest } = first.headers;
    const auth = Authorization ?? authorization;
    setWhere(first.where);
    if (first.name) setName(first.name);
    setEnv(toLines(first.env, "="));
    setKey(auth ? auth.replace(/^bearer\s+/i, "") : "");
    setHeaders(toLines(rest, ": "));
    if (Object.keys(rest).length) setMore(true);
    if (found.length > 1)
      toast.info(`This snippet has ${found.length} servers. The first one is filled in.`);
  };

  const draft = (): McpServer => ({
    id,
    name: freeName(name.trim() || nameFor(where) || "Server", taken),
    command: remote ? "" : where.trim(),
    url: remote ? where.trim() : undefined,
    env: remote ? {} : parseEnv(env),
    clientId: remote && clientId.trim() ? clientId.trim() : undefined,
    enabled: server?.enabled ?? true,
  });

  const finish = async (next: McpServer) => {
    kept.current = true;
    await onSave(next);
  };

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (busy) return;
    const next = draft();
    try {
      if (remote && (key.trim() || headers.trim())) {
        const all = parseHeaders(headers);
        if (key.trim())
          all.Authorization = /^\w+\s+\S/.test(key.trim()) ? key.trim() : `Bearer ${key.trim()}`;
        setSaved(await ipc.setMcpHeaders(id, all));
      }
      if (remote && appSecret.trim()) await ipc.setMcpAppSecret(id, appSecret);
    } catch (err) {
      setStatus({ state: "error", message: errorMessage(err), signIn: false });
      return;
    }
    if (await test(next)) await finish(next);
  };

  const dropHeaders = async () => {
    try {
      setSaved(await ipc.setMcpHeaders(id, {}));
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };

  return (
    <form ref={box} onSubmit={submit} className="lit-2 rounded-card bg-glass p-4">
      <div className="grid grid-cols-[130px_1fr] items-center gap-x-3 gap-y-2.5">
        <Field id="mcp-where" label="Command or address">
          <TextField
            id="mcp-where"
            autoFocus
            value={where}
            onChange={(e) => change(e.target.value)}
            placeholder="https://mcp.example.com/mcp or npx -y some-server"
            className="font-mono text-[12.5px]"
          />
        </Field>
        <Field id="mcp-name" label="Name">
          <TextField
            id="mcp-name"
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder={nameFor(where) || "GitHub"}
          />
        </Field>
        {remote ? (
          <Field id="mcp-key" label="Access key">
            <TextField
              id="mcp-key"
              type="password"
              value={key}
              onChange={(e) => setKey(e.target.value)}
              placeholder={
                hasKey
                  ? "A key is saved. Paste a new one to replace it"
                  : "Leave empty to sign in with your browser"
              }
            />
          </Field>
        ) : (
          <Field id="mcp-env" label="Environment" top>
            <textarea
              id="mcp-env"
              value={env}
              onChange={(e) => setEnv(e.target.value)}
              rows={3}
              spellCheck={false}
              placeholder={"GITHUB_TOKEN=…\nOne KEY=value per line (optional)"}
              className={AREA}
            />
          </Field>
        )}
        {remote && more && (
          <>
            <Field id="mcp-headers" label="Other headers" top>
              <textarea
                id="mcp-headers"
                value={headers}
                onChange={(e) => setHeaders(e.target.value)}
                rows={2}
                spellCheck={false}
                placeholder={
                  others.length
                    ? `Saved: ${others.join(", ")}. New ones replace them`
                    : "X-Team: blue"
                }
                className={AREA}
              />
            </Field>
            <Field id="mcp-client" label="Client ID">
              <TextField
                id="mcp-client"
                value={clientId}
                onChange={(e) => setClientId(e.target.value)}
                placeholder="Only if the service asks you to create an app"
              />
            </Field>
            {clientId.trim() && (
              <>
                <Field id="mcp-secret" label="Client secret">
                  <TextField
                    id="mcp-secret"
                    type="password"
                    value={appSecret}
                    onChange={(e) => setAppSecret(e.target.value)}
                    placeholder="Only if the app has one"
                  />
                </Field>
                <p className="col-start-2 text-2xs leading-relaxed text-fg-3">
                  Enter this redirect address in the app:{" "}
                  <code className="selectable font-mono text-fg-2">{redirect}</code>
                </p>
              </>
            )}
          </>
        )}
      </div>
      <Outcome
        status={status}
        onSignIn={async () => {
          const next = draft();
          if (await signIn(next)) await finish(next);
        }}
      />
      <div className="mt-4 flex items-center gap-1.5">
        {remote && !more && (
          <Button variant="ghost" size="sm" onClick={() => setMore(true)}>
            More options
          </Button>
        )}
        {remote && more && saved.headers.length > 0 && (
          <Button variant="ghost" size="sm" onClick={() => void dropHeaders()}>
            Forget key and headers
          </Button>
        )}
        <span className="flex-1" />
        <Button variant="ghost" size="sm" onClick={onCancel}>
          Cancel
        </Button>
        <Button
          variant={status.state === "error" && status.signIn ? "secondary" : "primary"}
          size="sm"
          type="submit"
          disabled={busy || !where.trim()}
        >
          {status.state === "testing" && <Loader2 className="animate-spin" />}
          {server ? "Save" : "Connect"}
        </Button>
      </div>
    </form>
  );
}
