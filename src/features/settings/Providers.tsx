import { openUrl } from "@tauri-apps/plugin-opener";
import { ChevronDown, Loader2, Plus, RefreshCw, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Menu, MenuContent, MenuItem, MenuTrigger } from "@/components/ui/menu";
import { ROW } from "@/components/ui/page";
import { cn } from "@/lib/cn";
import { compactNumber } from "@/lib/format";
import { errorMessage, ipc } from "@/lib/ipc";
import type { ProviderInfo, ProviderKind, ProviderSpend } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { usePlan } from "@/stores/plan";
import { useUi } from "@/stores/ui";
import { PROVIDER_LABEL, ProviderMark } from "../composer/ProviderMark";
import { FoundLogins } from "./FoundLogins";
import { PlanSection } from "./PlanCard";
import { Group, Header, Tag, TextField } from "./parts";

export const FIRST_PARTY: { kind: ProviderKind; blurb: string; keyHint: string; keyUrl: string }[] =
  [
    {
      kind: "anthropic",
      blurb: "Claude Opus, Sonnet, Haiku and Fable, with adaptive thinking.",
      keyHint: "sk-ant-…",
      keyUrl: "https://console.anthropic.com/settings/keys",
    },
    {
      kind: "openai",
      blurb: "GPT and o-series reasoning models through the Responses API.",
      keyHint: "sk-…",
      keyUrl: "https://platform.openai.com/api-keys",
    },
    {
      kind: "gemini",
      blurb: "Gemini models with thinking summaries.",
      keyHint: "AIza…",
      keyUrl: "https://aistudio.google.com/apikey",
    },
  ];

const PRESETS: { name: string; url: string; needsKey: boolean; keyUrl?: string }[] = [
  {
    name: "OpenRouter",
    url: "https://openrouter.ai/api/v1",
    needsKey: true,
    keyUrl: "https://openrouter.ai/settings/keys",
  },
  {
    name: "Groq",
    url: "https://api.groq.com/openai/v1",
    needsKey: true,
    keyUrl: "https://console.groq.com/keys",
  },
  {
    name: "DeepSeek",
    url: "https://api.deepseek.com/v1",
    needsKey: true,
    keyUrl: "https://platform.deepseek.com/api_keys",
  },
  {
    name: "Mistral",
    url: "https://api.mistral.ai/v1",
    needsKey: true,
    keyUrl: "https://console.mistral.ai/api-keys",
  },
  { name: "xAI", url: "https://api.x.ai/v1", needsKey: true, keyUrl: "https://console.x.ai" },
  {
    name: "Cerebras",
    url: "https://api.cerebras.ai/v1",
    needsKey: true,
    keyUrl: "https://cloud.cerebras.ai",
  },
  { name: "Together", url: "https://api.together.xyz/v1", needsKey: true },
  { name: "Fireworks", url: "https://api.fireworks.ai/inference/v1", needsKey: true },
  { name: "Moonshot", url: "https://api.moonshot.ai/v1", needsKey: true },
  { name: "Z.ai", url: "https://api.z.ai/api/paas/v4", needsKey: true },
  {
    name: "Qwen (Alibaba)",
    url: "https://dashscope-intl.aliyuncs.com/compatible-mode/v1",
    needsKey: true,
  },
  {
    name: "Hugging Face",
    url: "https://router.huggingface.co/v1",
    needsKey: true,
    keyUrl: "https://huggingface.co/settings/tokens",
  },
  { name: "LM Studio", url: "http://localhost:1234/v1", needsKey: false },
  { name: "llama.cpp server", url: "http://localhost:8080/v1", needsKey: false },
  { name: "vLLM", url: "http://localhost:8000/v1", needsKey: false },
  { name: "Custom endpoint", url: "", needsKey: false },
];

export async function connect(input: Parameters<typeof ipc.saveProvider>[0]) {
  const st = useChats.getState();
  const existed = st.providers.some((p) => p.id === input.id);
  const saved = await ipc.saveProvider(input);
  let models: Awaited<ReturnType<typeof ipc.refreshModels>>;
  try {
    models = await ipc.refreshModels(saved.id);
  } catch (e) {
    if (!existed) await ipc.deleteProvider(saved.id).catch(() => {});
    throw e;
  }
  st.setModels(models);
  const b = await ipc.bootstrap();
  st.setProviders(b.providers);
  return { saved, count: models.filter((m) => m.providerId === saved.id).length };
}

function useSpend() {
  const [spend, setSpend] = useState<Record<string, ProviderSpend>>({});
  const runs = useChats((s) => s.chats.filter((c) => c.status === "running").length);
  // biome-ignore lint/correctness/useExhaustiveDependencies: recount when a run starts or ends
  useEffect(() => {
    ipc
      .providerSpend()
      .then((list) => setSpend(Object.fromEntries(list.map((x) => [x.providerId, x]))))
      .catch(() => {});
  }, [runs]);
  return spend;
}

function Spend({ spend }: { spend?: ProviderSpend }) {
  if (!spend || spend.week === 0) return null;
  return (
    <div className="mt-0.5 text-2xs text-fg-4 tabular-nums">
      {compactNumber(spend.day)} tokens in the last day, {compactNumber(spend.week)} this week
    </div>
  );
}

export function Providers() {
  const providers = useChats((s) => s.providers);
  const compat = providers.filter((p) => p.kind === "openai_compat");
  const [adding, setAdding] = useState<(typeof PRESETS)[number] | null>(null);
  const [extraKey, setExtraKey] = useState<ProviderKind | null>(null);
  const openSettings = useUi((s) => s.openSettings);
  const spend = useSpend();

  useEffect(() => {
    void usePlan.getState().load();
  }, []);

  return (
    <>
      <Header
        title="Providers"
        sub="Use a plan you already pay for, bring API keys, or run models on this computer."
      />
      <FoundLogins />
      <Group
        list
        title="Sign in with a plan"
        hint="Uses a subscription you already pay for. No API key."
      >
        <PlanSection kind="claude_code" />
        <PlanSection kind="codex" />
      </Group>
      <Group
        list
        title="API keys"
        hint="Stored in your system keychain. They only leave this computer to call the provider."
      >
        {FIRST_PARTY.flatMap((fp) => {
          const main = providers.find((p) => p.id === fp.kind);
          const extras = providers.filter((p) => p.kind === fp.kind && p.id !== fp.kind);
          const draft =
            extraKey === fp.kind ? `${fp.kind}-${crypto.randomUUID().slice(0, 8)}` : null;
          return [
            <ProviderCard
              key={fp.kind}
              id={fp.kind}
              {...fp}
              info={main}
              spend={spend[fp.kind]}
              onAddAnother={main?.hasKey && !draft ? () => setExtraKey(fp.kind) : undefined}
            />,
            ...extras.map((p) => (
              <ProviderCard key={p.id} id={p.id} {...fp} info={p} spend={spend[p.id]} extra />
            )),
            draft && (
              <ProviderCard
                key="draft"
                id={draft}
                {...fp}
                extra
                startOpen
                suggestedName={`${PROVIDER_LABEL[fp.kind]} ${extras.length + 2}`}
                onClose={() => setExtraKey(null)}
              />
            ),
          ];
        })}
      </Group>
      <Group
        list
        title="On this computer"
        hint="Free, works offline, and nothing you write leaves this computer."
      >
        <LocalCard />
        <div className={cn(ROW, "flex items-center gap-3.5 px-4 py-2.5")}>
          <ProviderMark kind="ollama" className="size-7 shrink-0 rounded-ctl bg-glass-2 p-1.5" />
          <div className="min-w-0 flex-1">
            <div className="text-ui font-medium text-fg">Ollama</div>
            <div className="text-2xs text-fg-3">
              A separate program for local models, if you already use it.
            </div>
            <Spend spend={spend.ollama} />
          </div>
          <Button variant="secondary" size="sm" onClick={() => openSettings("ollama")}>
            Manage models
          </Button>
        </div>
      </Group>

      <Group
        list={compat.length > 0}
        title="Other services"
        hint="OpenRouter, Groq, Mistral, DeepSeek, LM Studio, vLLM and anything else that speaks OpenAI's Chat Completions."
        action={
          <Menu>
            <MenuTrigger asChild>
              <Button variant="secondary" size="sm">
                <Plus /> Add a service <ChevronDown className="size-3!" />
              </Button>
            </MenuTrigger>
            <MenuContent align="end" className="max-h-[360px] min-w-[220px] overflow-y-auto">
              {PRESETS.map((p) => (
                <MenuItem key={p.name} onSelect={() => setAdding(p)}>
                  {p.name}
                  {p.url.startsWith("http://localhost") && (
                    <span className="ml-auto text-2xs text-fg-4">local</span>
                  )}
                </MenuItem>
              ))}
            </MenuContent>
          </Menu>
        }
      >
        {compat.map((p) => (
          <CompatCard key={p.id} info={p} spend={spend[p.id]} />
        ))}
        {compat.length === 0 && !adding && <p className="text-ui text-fg-3">None added yet.</p>}
      </Group>
      {adding && <CompatForm preset={adding} onDone={() => setAdding(null)} />}
    </>
  );
}

function LocalCard() {
  const count = useChats((s) => s.models.filter((m) => m.providerKind === "local").length);
  const go = () => {
    useUi.getState().closeSettings();
    useUi.getState().setView("models");
  };
  return (
    <div className={cn(ROW, "flex items-center gap-3.5 px-4 py-2.5")}>
      <ProviderMark kind="local" className="size-7 shrink-0 rounded-ctl bg-glass-2 p-1.5" />
      <div className="min-w-0 flex-1">
        <div className="text-ui font-medium text-fg">Models from ZOwnCode</div>
        <div className="text-2xs text-fg-3">
          {count > 0
            ? `${count} installed.`
            : "Shows what fits your computer and installs it for you."}
        </div>
      </div>
      <Button variant="secondary" size="sm" onClick={go}>
        {count > 0 ? "Manage models" : "Find a model"}
      </Button>
    </div>
  );
}

function ModelCount({ providerId }: { providerId: string }) {
  const n = useChats((s) => s.models.filter((m) => m.providerId === providerId).length);
  return (
    <span>
      {n} {n === 1 ? "model" : "models"}
    </span>
  );
}

function ProviderCard({
  id,
  kind,
  info,
  blurb,
  keyHint,
  keyUrl,
  spend,
  extra,
  startOpen,
  suggestedName,
  onAddAnother,
  onClose,
}: {
  id: string;
  kind: ProviderKind;
  info?: ProviderInfo;
  blurb: string;
  keyHint: string;
  keyUrl: string;
  spend?: ProviderSpend;
  extra?: boolean;
  startOpen?: boolean;
  suggestedName?: string;
  onAddAnother?: () => void;
  onClose?: () => void;
}) {
  const connected = !!info?.hasKey;
  const [open, setOpen] = useState(!!startOpen);
  const [key, setKey] = useState("");
  const [name, setName] = useState(info?.name ?? suggestedName ?? PROVIDER_LABEL[kind]);
  const [busy, setBusy] = useState<"connect" | "refresh" | "remove" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const title = extra ? (info?.name ?? name) : PROVIDER_LABEL[kind];
  const modelCount = useChats((s) => s.models.filter((m) => m.providerId === id).length);

  const close = () => {
    setOpen(false);
    onClose?.();
  };

  const doConnect = async () => {
    setBusy("connect");
    setError(null);
    try {
      const label = extra ? name.trim() || PROVIDER_LABEL[kind] : PROVIDER_LABEL[kind];
      const { count } = await connect({ id, kind, name: label, apiKey: key.trim() });
      toast.success(`${label} connected with ${count} models`);
      setKey("");
      close();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(null);
    }
  };

  const doRefresh = async () => {
    setBusy("refresh");
    setError(null);
    try {
      useChats.getState().setModels(await ipc.refreshModels(id));
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(null);
    }
  };

  const doRemove = async () => {
    setBusy("remove");
    try {
      await ipc.deleteProvider(id);
      const b = await ipc.bootstrap();
      useChats.getState().setProviders(b.providers);
      useChats.getState().setModels(b.models);
    } catch (e) {
      toast.error(errorMessage(e));
    } finally {
      setBusy(null);
    }
  };

  return (
    <div className={cn(ROW, "px-4 py-2.5")}>
      <div className="flex items-center gap-3.5">
        <ProviderMark kind={kind} className="size-7 shrink-0 rounded-ctl bg-glass-2 p-1.5" />
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2 text-ui font-medium text-fg">
            <span className="truncate">{title}</span>
            {connected ? (
              <Tag tone={modelCount === 0 ? "warn" : "ok"}>
                <ModelCount providerId={id} />
              </Tag>
            ) : null}
          </div>
          <div className="text-2xs text-fg-3">
            {connected && modelCount === 0
              ? "No models came back for this key. Check the key, then refresh."
              : extra
                ? `Another ${PROVIDER_LABEL[kind]} key, with its own models and billing.`
                : blurb}
          </div>
          {connected && <Spend spend={spend} />}
        </div>
        {connected ? (
          <div className="flex gap-1">
            {onAddAnother && (
              <Button variant="ghost" size="sm" onClick={onAddAnother} title="Add another key">
                <Plus />
              </Button>
            )}
            <Button
              variant="ghost"
              size="sm"
              onClick={doRefresh}
              disabled={!!busy}
              title="Refresh model list"
            >
              {busy === "refresh" ? <Loader2 className="animate-spin" /> : <RefreshCw />}
            </Button>
            <Button variant="ghost" size="sm" onClick={() => setOpen((o) => !o)}>
              Change key
            </Button>
            <Button
              variant="ghost"
              size="sm"
              onClick={doRemove}
              disabled={!!busy}
              title={extra ? "Remove this key" : "Disconnect"}
            >
              <Trash2 />
            </Button>
          </div>
        ) : (
          <Button
            variant={open ? "ghost" : "secondary"}
            size="sm"
            onClick={() => (open ? close() : setOpen(true))}
          >
            {open ? "Cancel" : "Add key"}
          </Button>
        )}
      </div>
      {open && (
        <form
          className="mt-2.5 flex flex-col gap-2 pb-1 pl-[42px]"
          onSubmit={(e) => {
            e.preventDefault();
            if (key.trim()) void doConnect();
          }}
        >
          <div className="flex gap-2">
            {extra && (
              <TextField
                className="w-[180px] shrink-0"
                placeholder="Name, like Work"
                aria-label="Key name"
                value={name}
                onChange={(e) => setName(e.target.value)}
              />
            )}
            <TextField
              autoFocus
              type="password"
              placeholder={keyHint}
              aria-label="API key"
              value={key}
              onChange={(e) => setKey(e.target.value)}
            />
            <Button type="submit" variant="primary" size="md" disabled={!key.trim() || !!busy}>
              {busy === "connect" ? <Loader2 className="animate-spin" /> : null}
              Connect
            </Button>
          </div>
          <button
            type="button"
            onClick={() => openUrl(keyUrl).catch(() => {})}
            className="self-start text-2xs text-iris hover:underline"
          >
            Get a key
          </button>
        </form>
      )}
      {error && <p className="mt-2.5 text-2xs leading-relaxed text-rose">{error}</p>}
    </div>
  );
}

function CompatForm({ preset, onDone }: { preset: (typeof PRESETS)[number]; onDone: () => void }) {
  const [name, setName] = useState(preset.name === "Custom endpoint" ? "" : preset.name);
  const [url, setUrl] = useState(preset.url);
  const [key, setKey] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const submit = async () => {
    setBusy(true);
    setError(null);
    try {
      const { count } = await connect({
        kind: "openai_compat",
        name: name.trim() || "Custom endpoint",
        baseUrl: url.trim(),
        apiKey: key.trim() || undefined,
      });
      toast.success(`${name || "Endpoint"} added with ${count} models`);
      onDone();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <form
      className="lit-2 mt-2.5 flex flex-col gap-2.5 rounded-card bg-glass px-4 py-3.5"
      onSubmit={(e) => {
        e.preventDefault();
        void submit();
      }}
    >
      <div className="text-ui font-medium text-fg">Add {preset.name}</div>
      <div className="grid grid-cols-[1fr_1.6fr] gap-2">
        <TextField placeholder="Name" value={name} onChange={(e) => setName(e.target.value)} />
        <TextField
          placeholder="https://host/v1"
          value={url}
          onChange={(e) => setUrl(e.target.value)}
        />
      </div>
      <TextField
        type="password"
        placeholder={preset.needsKey ? "API key" : "API key (optional)"}
        value={key}
        onChange={(e) => setKey(e.target.value)}
      />
      {error && <p className="text-2xs leading-relaxed text-rose">{error}</p>}
      <div className="flex justify-end gap-1.5">
        {preset.keyUrl && (
          <button
            type="button"
            onClick={() => void openUrl(preset.keyUrl!)}
            className="mr-auto text-2xs text-iris hover:underline"
          >
            Get a key from {preset.name}
          </button>
        )}
        <Button variant="ghost" size="sm" onClick={onDone}>
          Cancel
        </Button>
        <Button
          type="submit"
          variant="primary"
          size="sm"
          disabled={!url.trim() || busy || (preset.needsKey && !key.trim())}
        >
          {busy && <Loader2 className="animate-spin" />}
          Add
        </Button>
      </div>
    </form>
  );
}

function CompatCard({ info, spend }: { info: ProviderInfo; spend?: ProviderSpend }) {
  const [busy, setBusy] = useState(false);
  const remove = async () => {
    setBusy(true);
    try {
      await ipc.deleteProvider(info.id);
      const b = await ipc.bootstrap();
      useChats.getState().setProviders(b.providers);
      useChats.getState().setModels(b.models);
    } catch (e) {
      toast.error(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const refresh = async () => {
    setBusy(true);
    try {
      useChats.getState().setModels(await ipc.refreshModels(info.id));
    } catch (e) {
      toast.error(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className={cn(ROW, "flex items-center gap-3.5 px-4 py-2.5")}>
      <ProviderMark kind="openai_compat" className="size-7 shrink-0 rounded-ctl bg-glass-2 p-1.5" />
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-2 text-ui font-medium text-fg">
          {info.name}
          <Tag>
            <ModelCount providerId={info.id} />
          </Tag>
        </div>
        <div className="truncate font-mono text-2xs text-fg-4">{info.baseUrl}</div>
        <Spend spend={spend} />
      </div>
      <Button
        variant="ghost"
        size="sm"
        onClick={refresh}
        disabled={busy}
        title="Refresh model list"
      >
        <RefreshCw />
      </Button>
      <Button variant="ghost" size="sm" onClick={remove} disabled={busy} title="Remove endpoint">
        <Trash2 />
      </Button>
    </div>
  );
}
