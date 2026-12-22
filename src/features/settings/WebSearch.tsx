import { openUrl } from "@tauri-apps/plugin-opener";
import { Check, Loader2 } from "lucide-react";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Segmented } from "@/components/ui/segmented";
import { errorMessage, ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { SearchEngine, SearchResult, SearchState } from "@/lib/types";
import { Tag, TextField } from "./parts";

interface Engine {
  id: SearchEngine;
  label: string;
  about: string;
  link?: { label: string; url: string };
}

const ENGINES: Engine[] = [
  {
    id: "auto",
    label: "Automatic",
    about:
      "Uses the search of the provider you chat with. Works with Anthropic, OpenAI and Google keys, and they bill it with your other usage. With other providers, pick an engine.",
  },
  {
    id: "brave",
    label: "Brave",
    about: "Its own search index. Needs a key.",
    link: { label: "Get a Brave key", url: "https://api-dashboard.search.brave.com/app/keys" },
  },
  {
    id: "tavily",
    label: "Tavily",
    about: "Made for agents, returns longer extracts. Needs a key.",
    link: { label: "Get a Tavily key", url: "https://app.tavily.com/home" },
  },
  {
    id: "exa",
    label: "Exa",
    about: "Finds pages by meaning, good for docs and code. Needs a key.",
    link: { label: "Get an Exa key", url: "https://dashboard.exa.ai/api-keys" },
  },
  {
    id: "ollama",
    label: "Ollama",
    about: "Needs an Ollama account and a key, also when your models run on this computer.",
    link: { label: "Get an Ollama key", url: "https://ollama.com/settings/keys" },
  },
  {
    id: "searxng",
    label: "SearXNG",
    about: "Your own server, no key. JSON has to be on under search.formats in its settings.yml.",
    link: { label: "How to set one up", url: "https://docs.searxng.org/admin/installation.html" },
  },
  { id: "off", label: "Off", about: "The agent can't search the web." },
];

const KEYED = new Set<SearchEngine>(["brave", "tavily", "exa", "ollama"]);
const NONE: SearchState = { settings: { engine: "auto", url: "" }, withKey: [] };

type Tried =
  | { state: "idle" }
  | { state: "busy" }
  | { state: "ok"; results: SearchResult[] }
  | { state: "error"; message: string };

export function WebSearch() {
  const [saved, setSaved] = useState<SearchState | null>(null);
  const [key, setKey] = useState("");
  const [url, setUrl] = useState("");
  const [tried, setTried] = useState<Tried>({ state: "idle" });

  useEffect(() => {
    if (!inTauri) {
      setSaved(NONE);
      return;
    }
    ipc
      .searchSettings()
      .then((s) => {
        setSaved(s);
        setUrl(s.settings.url);
      })
      .catch((e) => toast.error(errorMessage(e)));
  }, []);

  if (!saved) return null;
  const engine = ENGINES.find((e) => e.id === saved.settings.engine) ?? ENGINES[0];
  const keyed = KEYED.has(engine.id);
  const hasKey = saved.withKey.includes(engine.id);
  const busy = tried.state === "busy";

  const save = async (next: SearchState["settings"]) => {
    const before = saved;
    setSaved({ ...saved, settings: next });
    try {
      await ipc.saveSearchSettings(next);
      return true;
    } catch (e) {
      setSaved(before);
      toast.error(errorMessage(e));
      return false;
    }
  };

  const choose = (id: SearchEngine) => {
    setKey("");
    setTried({ state: "idle" });
    void save({ ...saved.settings, engine: id });
  };

  const test = async () => {
    setTried({ state: "busy" });
    try {
      setTried({ state: "ok", results: await ipc.testSearch(engine.id, url.trim()) });
    } catch (e) {
      setTried({ state: "error", message: errorMessage(e) });
    }
  };

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (busy) return;
    try {
      if (keyed && key.trim()) {
        await ipc.setSearchKey(engine.id, key.trim());
        setSaved((s) => s && { ...s, withKey: [...new Set([...s.withKey, engine.id])] });
        setKey("");
      }
      if (engine.id === "searxng" && !(await save({ ...saved.settings, url: url.trim() }))) return;
      await test();
    } catch (err) {
      toast.error(errorMessage(err));
    }
  };

  const removeKey = async () => {
    try {
      await ipc.setSearchKey(engine.id, null);
      setSaved((s) => s && { ...s, withKey: s.withKey.filter((k) => k !== engine.id) });
      setTried({ state: "idle" });
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };

  return (
    <div>
      <Segmented
        value={engine.id}
        onChange={(id) => choose(id)}
        options={ENGINES.map((e) => ({ value: e.id, label: e.label }))}
      />
      <p className="mt-2.5 max-w-[560px] text-2xs leading-relaxed text-fg-3">{engine.about}</p>
      {(keyed || engine.id === "searxng") && (
        <form onSubmit={submit} className="mt-3 max-w-[560px]">
          <div className="flex gap-2">
            {keyed ? (
              <TextField
                type="password"
                value={key}
                onChange={(e) => setKey(e.target.value)}
                aria-label={`${engine.label} key`}
                placeholder={hasKey ? "A key is saved. Paste a new one to replace it" : "Key"}
              />
            ) : (
              <TextField
                value={url}
                onChange={(e) => setUrl(e.target.value)}
                aria-label="SearXNG address"
                placeholder="http://localhost:8080"
                className="font-mono text-[12.5px]"
              />
            )}
            <Button
              type="submit"
              variant="secondary"
              size="md"
              className="h-8 shrink-0"
              disabled={busy || (keyed ? !key.trim() && !hasKey : !url.trim())}
            >
              {busy && <Loader2 className="animate-spin" />}
              {keyed && !key.trim() && hasKey ? "Test" : "Save and test"}
            </Button>
          </div>
          <div className="mt-2 flex min-h-5 items-center gap-4 text-2xs">
            {tried.state === "ok" && (
              <Tag tone={tried.results.length ? "ok" : "warn"}>
                <Check className="size-3" />
                {tried.results.length
                  ? `Works, ${tried.results.length} results`
                  : "Connected, but no results"}
              </Tag>
            )}
            {engine.link && (
              <button
                type="button"
                onClick={() => engine.link && openUrl(engine.link.url).catch(() => {})}
                className="text-iris hover:underline"
              >
                {engine.link.label}
              </button>
            )}
            {keyed && hasKey && (
              <button type="button" onClick={removeKey} className="text-fg-3 hover:text-rose">
                Remove key
              </button>
            )}
          </div>
          {tried.state === "error" && (
            <p className="mt-1.5 text-2xs leading-relaxed text-rose">{tried.message}</p>
          )}
        </form>
      )}
    </div>
  );
}
