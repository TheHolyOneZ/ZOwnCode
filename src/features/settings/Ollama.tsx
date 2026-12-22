import { Download, Loader2, Play, RefreshCw, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { LIST, ROW } from "@/components/ui/page";
import { cn } from "@/lib/cn";
import { useOllama } from "@/stores/ollama";
import { formatBytes, Header, Tag, TextField } from "./parts";

const SUGGESTED = ["qwen3-coder:30b", "gpt-oss:20b", "gemma3:12b", "deepseek-r1:8b"];

export function Ollama() {
  const { status, loading, pulls, refresh, start, pull, remove } = useOllama();
  const [name, setName] = useState("");

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const pulling = Object.values(pulls);

  return (
    <>
      <Header
        title="Ollama"
        sub="Run open models locally. Models you download here appear in the model picker right away."
      />
      <div className={cn(LIST, "flex items-center gap-3 px-4 py-2.5")}>
        <span
          className={
            status?.running ? "size-2 rounded-full bg-mint" : "size-2 rounded-full bg-fg-4"
          }
        />
        <div className="min-w-0 flex-1">
          <div className="text-ui text-fg">
            {status === null
              ? "Checking…"
              : status.running
                ? `Running${status.version ? ` (v${status.version})` : ""}`
                : "Not running"}
          </div>
          <div className="font-mono text-2xs text-fg-4">
            {status?.baseUrl ?? "http://localhost:11434"}
          </div>
        </div>
        <Button
          variant="ghost"
          size="sm"
          onClick={() => refresh()}
          disabled={loading}
          title="Refresh"
        >
          {loading ? <Loader2 className="animate-spin" /> : <RefreshCw />}
        </Button>
        {status && !status.running && (
          <Button variant="primary" size="sm" onClick={() => start()}>
            <Play /> Start Ollama
          </Button>
        )}
      </div>

      {status?.running && (
        <>
          <form
            className="mt-6 flex gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              if (name.trim()) {
                void pull(name);
                setName("");
              }
            }}
          >
            <TextField
              placeholder="Model to download, e.g. qwen3.5:9b"
              value={name}
              onChange={(e) => setName(e.target.value)}
            />
            <Button type="submit" variant="secondary" size="md" disabled={!name.trim()}>
              <Download /> Download
            </Button>
          </form>
          <div className="mt-1.5 -ml-2 flex flex-wrap gap-0.5">
            {SUGGESTED.map((s) => (
              <button
                key={s}
                type="button"
                onClick={() => setName(s)}
                className="rounded-[5px] px-2 py-1 font-mono text-2xs text-fg-3 transition-colors hover:bg-glass-2 hover:text-fg"
              >
                {s}
              </button>
            ))}
          </div>

          {pulling.length > 0 && (
            <div className="mt-4 flex flex-col gap-2">
              {pulling.map((p) => {
                const pct = p.total > 0 ? Math.min(100, (p.completed / p.total) * 100) : 0;
                return (
                  <div key={p.model} className="lit-2 rounded-card bg-glass px-4 py-3">
                    <div className="flex items-center justify-between text-ui">
                      <span className="font-mono text-fg">{p.model}</span>
                      <span className="text-2xs text-fg-3">
                        {p.total > 0
                          ? `${formatBytes(p.completed)} of ${formatBytes(p.total)}`
                          : p.status}
                      </span>
                    </div>
                    <div className="mt-2 h-1.5 overflow-hidden rounded-full bg-surface-4">
                      <div
                        className="h-full rounded-full accent-fill transition-[width] duration-300"
                        style={{ width: `${pct}%` }}
                      />
                    </div>
                  </div>
                );
              })}
            </div>
          )}

          <h3 className="mt-7 mb-2 text-ui font-medium text-fg">Installed</h3>
          {status.models.length === 0 ? (
            <p className="text-ui text-fg-3">No models installed yet. Download one above.</p>
          ) : (
            <div className={LIST}>
              {status.models.map((m) => {
                const loaded = status.loaded.find((l) => l.name === m.name);
                return (
                  <div
                    key={m.name}
                    className={cn(ROW, "group flex items-center gap-3 px-4 py-2 hover:bg-glass")}
                  >
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-2">
                        <span className="font-mono text-[12.5px] text-fg">{m.name}</span>
                        {loaded && <Tag tone="ok">loaded</Tag>}
                      </div>
                      <div className="mt-0.5 flex flex-wrap gap-3 text-2xs text-fg-4">
                        <span>{[m.parameterSize, m.quantization].filter(Boolean).join(" ")}</span>
                        <span>{formatBytes(m.size)}</span>
                        <span>{m.capabilities.filter((c) => c !== "completion").join(", ")}</span>
                      </div>
                    </div>
                    <Button
                      variant="ghost"
                      size="sm"
                      className="opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
                      onClick={() => remove(m.name)}
                      title={`Delete ${m.name}`}
                    >
                      <Trash2 />
                    </Button>
                  </div>
                );
              })}
            </div>
          )}
        </>
      )}
    </>
  );
}
