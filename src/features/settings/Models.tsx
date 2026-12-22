import { Brain, Eye, SlidersHorizontal, Star, Wrench } from "lucide-react";
import { useMemo, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { LIST, ROW, SearchBox } from "@/components/ui/page";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Switch } from "@/components/ui/switch";
import { cn } from "@/lib/cn";
import { formatContext, formatPrice } from "@/lib/format";
import { errorMessage, ipc } from "@/lib/ipc";
import { groupModels } from "@/lib/models";
import { inTauri } from "@/lib/platform";
import type { ModelInfo, ModelOverride } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { useUi } from "@/stores/ui";
import { WindowSize } from "../composer/ContextControl";
import { ProviderMark } from "../composer/ProviderMark";
import { Header, TextField } from "./parts";

export function Models() {
  const models = useChats((s) => s.models);
  const providers = useChats((s) => s.providers);
  const defaultModel = useChats((s) => s.defaultModel);
  const { setDefaultModel, setModels } = useChats.getState();
  const openSettings = useUi((s) => s.openSettings);
  const [q, setQ] = useState("");
  const [opened, setOpened] = useState<ReadonlySet<string>>(new Set());

  const defaultKey = defaultModel ? `${defaultModel.providerId}/${defaultModel.modelId}` : "";
  const groups = useMemo(
    () => groupModels(models, q, opened, defaultKey),
    [models, q, opened, defaultKey],
  );

  const toggleFavorite = (m: ModelInfo) => {
    setModels(models.map((x) => (x === m ? { ...x, favorite: !x.favorite } : x)));
    if (inTauri) void ipc.setModelFavorite(m.providerId, m.modelId, !m.favorite);
  };

  return (
    <>
      <Header
        title="Models"
        sub="Star the models you use most so they appear first. The default model is used for new chats. Prices are per million tokens, read and written."
      />
      {models.length === 0 ? (
        <div>
          <p className="text-ui text-fg-2">
            No models yet. Connect a provider or start Ollama to load some.
          </p>
          <Button
            variant="secondary"
            size="sm"
            className="mt-3"
            onClick={() => openSettings("providers")}
          >
            Open providers
          </Button>
        </div>
      ) : (
        <>
          <SearchBox value={q} onChange={setQ} label="Filter models" className="mb-5 h-8" />
          {groups.map(({ providerId, models: list, hidden }) => {
            const p = providers.find((x) => x.id === providerId);
            return (
              <section key={providerId} className="mb-6">
                <h3 className="mb-2 flex items-center gap-2 text-ui font-medium text-fg">
                  <ProviderMark kind={list[0].providerKind} providerId={providerId} />
                  {p?.name ?? providerId}
                </h3>
                <div className={LIST}>
                  {list.map((m) => {
                    const isDefault =
                      defaultModel?.providerId === m.providerId &&
                      defaultModel.modelId === m.modelId;
                    return (
                      <div
                        key={m.modelId}
                        className={cn(
                          ROW,
                          "group flex h-9 items-center gap-3 px-3.5 hover:bg-glass",
                        )}
                      >
                        <button
                          type="button"
                          onClick={() => toggleFavorite(m)}
                          aria-label={m.favorite ? "Unstar" : "Star"}
                        >
                          <Star
                            className={cn(
                              "size-4",
                              m.favorite ? "fill-amber text-amber" : "text-fg-4 hover:text-fg-3",
                            )}
                          />
                        </button>
                        <div className="min-w-0 flex-1">
                          <span className="text-ui text-fg">{m.label}</span>
                          {m.label !== m.modelId && (
                            <span className="ml-2 font-mono text-2xs text-fg-4">{m.modelId}</span>
                          )}
                        </div>
                        <span className="flex items-center gap-1.5 text-fg-4">
                          {m.caps.thinking && <Brain className="size-3.5" aria-label="Thinking" />}
                          {m.caps.tools && <Wrench className="size-3.5" aria-label="Tools" />}
                          {m.caps.vision && <Eye className="size-3.5" aria-label="Vision" />}
                        </span>
                        <span className="w-[92px] text-right text-2xs text-fg-4 tabular-nums">
                          {m.price &&
                            `${formatPrice(m.price.input)} / ${formatPrice(m.price.output)}`}
                        </span>
                        <span
                          className={cn(
                            "w-10 text-right text-2xs tabular-nums",
                            m.custom?.contextWindow ? "text-iris" : "text-fg-4",
                          )}
                        >
                          {formatContext(m.contextWindow)}
                        </span>
                        <Limits model={m} />
                        {isDefault ? (
                          <span className="w-[108px] text-right text-2xs text-iris">Default</span>
                        ) : (
                          <button
                            type="button"
                            onClick={() =>
                              setDefaultModel({ providerId: m.providerId, modelId: m.modelId })
                            }
                            className="w-[108px] text-right text-2xs text-fg-4 opacity-0 transition-opacity group-hover:opacity-100 hover:text-fg-2 focus-visible:opacity-100"
                          >
                            Use for new chats
                          </button>
                        )}
                      </div>
                    );
                  })}
                </div>
                {hidden > 0 && (
                  <button
                    type="button"
                    onClick={() => setOpened(new Set([...opened, providerId]))}
                    className="mt-2 text-2xs text-iris hover:underline"
                  >
                    Show {hidden} more
                  </button>
                )}
              </section>
            );
          })}
        </>
      )}
    </>
  );
}

const toNumber = (v: string) => {
  const n = Number(v.replace(/[^\d]/g, ""));
  return n > 0 ? n : undefined;
};

function Limits({ model }: { model: ModelInfo }) {
  const [open, setOpen] = useState(false);
  const [context, setContext] = useState("");
  const [output, setOutput] = useState("");
  const [tools, setTools] = useState(model.caps.tools);
  const [vision, setVision] = useState(model.caps.vision);
  if (model.providerKind === "acp") return <span className="w-6" />;
  const plan = model.providerKind === "claude_code" || model.providerKind === "codex";

  const save = async (custom: ModelOverride | null) => {
    try {
      if (inTauri)
        useChats
          .getState()
          .setModels(await ipc.setModelOverride(model.providerId, model.modelId, custom));
      setOpen(false);
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };
  const submit = () => {
    const old = model.custom;
    const c = toNumber(context);
    const o = toNumber(output);
    void save({
      contextWindow: c !== model.contextWindow ? c : old?.contextWindow,
      maxOutput: o !== model.maxOutput ? o : old?.maxOutput,
      tools: tools !== model.caps.tools ? tools : old?.tools,
      vision: vision !== model.caps.vision ? vision : old?.vision,
    });
  };

  return (
    <Popover
      open={open}
      onOpenChange={(o) => {
        setOpen(o);
        if (!o) return;
        setContext(model.contextWindow.toLocaleString("en-US"));
        setOutput(model.maxOutput?.toLocaleString("en-US") ?? "");
        setTools(model.caps.tools);
        setVision(model.caps.vision);
      }}
    >
      <PopoverTrigger asChild>
        <button
          type="button"
          aria-label={`Limits and abilities of ${model.label}`}
          title="Limits and abilities"
          className={cn(
            "flex size-6 items-center justify-center rounded-ctl transition-opacity hover:bg-glass-2 hover:text-fg-2 focus-visible:opacity-100 data-[state=open]:opacity-100",
            model.custom ? "text-iris" : "text-fg-4 opacity-0 group-hover:opacity-100",
          )}
        >
          <SlidersHorizontal className="size-3.5" />
        </button>
      </PopoverTrigger>
      <PopoverContent
        align="end"
        side="bottom"
        className={cn("p-4", plan ? "w-[340px]" : "w-[290px]")}
      >
        {plan ? (
          <WindowSize model={model} bare />
        ) : (
          <form
            className="flex flex-col gap-3"
            onSubmit={(e) => {
              e.preventDefault();
              submit();
            }}
          >
            <div className="truncate text-ui font-medium text-fg">{model.label}</div>
            <Field label="Context, in tokens">
              <TextField
                inputMode="numeric"
                value={context}
                onChange={(e) => setContext(e.target.value)}
              />
            </Field>
            <Field label="Longest reply, in tokens">
              <TextField
                inputMode="numeric"
                placeholder="Automatic"
                value={output}
                onChange={(e) => setOutput(e.target.value)}
              />
            </Field>
            <Toggle
              label="Built-in tool support"
              hint="When off, tools are described in plain text."
              checked={tools}
              onChange={setTools}
            />
            <Toggle label="Can see images" checked={vision} onChange={setVision} />
            <div className="mt-1 flex items-center justify-end gap-1.5">
              {model.custom && (
                <Button
                  type="button"
                  variant="ghost"
                  size="sm"
                  className="mr-auto"
                  onClick={() => void save(null)}
                >
                  Reset
                </Button>
              )}
              <Button type="submit" variant="primary" size="sm">
                Save
              </Button>
            </div>
          </form>
        )}
      </PopoverContent>
    </Popover>
  );
}

function Field({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    // biome-ignore lint/a11y/noLabelWithoutControl: the input is passed in as a child
    <label className="flex flex-col gap-1.5 text-2xs text-fg-3">
      {label}
      {children}
    </label>
  );
}

function Toggle({
  label,
  hint,
  checked,
  onChange,
}: {
  label: string;
  hint?: string;
  checked: boolean;
  onChange: (v: boolean) => void;
}) {
  return (
    <div className="flex items-center justify-between gap-4">
      <div>
        <div className="text-ui text-fg-2">{label}</div>
        {hint && <div className="text-2xs text-fg-4">{hint}</div>}
      </div>
      <Switch checked={checked} onCheckedChange={onChange} aria-label={label} />
    </div>
  );
}
