import { openUrl } from "@tauri-apps/plugin-opener";
import {
  ArrowLeft,
  ArrowRight,
  ExternalLink,
  MessageSquarePlus,
  Monitor,
  RotateCw,
  Smartphone,
  SquareTerminal,
  Tablet,
  Trash2,
} from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Handle } from "@/components/ui/handle";
import { Tip } from "@/components/ui/tooltip";
import { cn } from "@/lib/cn";
import { errorMessage, previewIpc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import { isWebFile, type PageMessage, readMessage, whereTo } from "@/lib/preview";
import type { Preview as Served } from "@/lib/types";
import { useFiles } from "@/stores/files";
import { requestInsert } from "../composer/Mentions";

const WIDTHS = [
  { id: "full", label: "Full width", icon: Monitor, width: 0 },
  { id: "tablet", label: "Tablet, 820 px", icon: Tablet, width: 820 },
  { id: "phone", label: "Phone, 390 px", icon: Smartphone, width: 390 },
] as const;
const MOST_LINES = 300;
const TYPED_AFTER = 220;

interface Line {
  id: number;
  level: "log" | "warn" | "error";
  text: string;
  times: number;
}

let lines = 0;

function useTyped(on: boolean) {
  useEffect(() => {
    if (!on || !inTauri) return;
    const sent = new Map<string, string>();
    let timer = 0;
    const tell = () => {
      const { drafts } = useFiles.getState();
      for (const [path, d] of Object.entries(drafts))
        if (isWebFile(path) && sent.get(path) !== d.text) {
          sent.set(path, d.text);
          void previewIpc.typed(path, d.text);
        }
      for (const path of sent.keys())
        if (!drafts[path]) {
          sent.delete(path);
          void previewIpc.typed(path);
        }
    };
    const stop = useFiles.subscribe((s, before) => {
      if (s.drafts === before.drafts) return;
      clearTimeout(timer);
      timer = window.setTimeout(tell, TYPED_AFTER);
    });
    tell();
    return () => {
      stop();
      clearTimeout(timer);
      for (const path of sent.keys()) void previewIpc.typed(path);
    };
  }, [on]);
}

export function Preview({ path, root }: { path: string; root: string | null }) {
  const [served, setServed] = useState<Served | null>(null);
  const [error, setError] = useState("");
  const [src, setSrc] = useState("");
  const [at, setAt] = useState("");
  const [width, setWidth] = useState(0);
  const [log, setLog] = useState<Line[]>([]);
  const [showLog, setShowLog] = useState(false);
  const [logHeight, setLogHeight] = useState(150);
  const [round, setRound] = useState(0);
  const frame = useRef<HTMLIFrameElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const logBox = useRef<HTMLDivElement>(null);
  const asked = useRef(0);
  useTyped(!!served);

  useEffect(() => {
    if (!inTauri) return;
    let gone = false;
    let port = 0;
    setServed(null);
    setLog([]);
    previewIpc
      .open(path, root ?? undefined)
      .then((p) => {
        if (gone) return void previewIpc.close(p.port);
        port = p.port;
        setServed(p);
        setSrc(p.origin + p.page);
        setAt(p.page);
        setError("");
      })
      .catch((e) => !gone && setError(errorMessage(e)));
    return () => {
      gone = true;
      if (port) void previewIpc.close(port);
    };
  }, [path, root]);

  const hear = useCallback((m: PageMessage) => {
    if (m.kind === "start") {
      setLog([]);
      return;
    }
    if (m.kind === "at") {
      setAt(m.path);
      return;
    }
    if (m.kind === "open") {
      const now = Date.now();
      if (now - asked.current < 1500) return;
      asked.current = now;
      toast(`Open ${new URL(m.url).host} in your browser?`, {
        action: { label: "Open", onClick: () => void openUrl(m.url).catch(() => {}) },
      });
      return;
    }
    setLog((all) => {
      const last = all.at(-1);
      if (last?.text === m.text && last.level === m.level)
        return [...all.slice(0, -1), { ...last, times: last.times + 1 }];
      return [...all, { id: ++lines, level: m.level, text: m.text, times: 1 }].slice(-MOST_LINES);
    });
  }, []);

  useEffect(() => {
    const on = (e: MessageEvent) => {
      if (!served || e.source !== frame.current?.contentWindow || e.origin !== served.origin)
        return;
      const m = readMessage(e.data);
      if (m) hear(m);
    };
    window.addEventListener("message", on);
    return () => window.removeEventListener("message", on);
  }, [served, hear]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: keep the newest line in view
  useEffect(() => {
    logBox.current?.scrollTo({ top: logBox.current.scrollHeight });
  }, [log.length, showLog]);

  const own = !!served && src.startsWith(served.origin);
  const say = (what: string) =>
    served && frame.current?.contentWindow?.postMessage(what, served.origin);
  const reload = () => {
    setLog([]);
    if (own) say("zown-reload");
    else setRound((n) => n + 1);
  };
  const go = (text: string) => {
    if (!served) return;
    const next = whereTo(text, served.origin);
    if (!next) return void toast.info("Type a path in this folder or an address on this computer.");
    setLog([]);
    setSrc(next);
    setAt(next.startsWith(served.origin) ? next.slice(served.origin.length) : next);
    setRound((n) => n + 1);
  };
  const problems = log.filter((l) => l.level === "error").length;
  const tool = "text-fg-3";

  if (error) return <p className="p-6 text-ui text-fg-3">This page can't be shown. {error}</p>;
  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col">
      <div className="flex h-9 shrink-0 items-center gap-0.5 border-b border-line px-1.5">
        <Tip label="Back">
          <Button
            size="icon-sm"
            aria-label="Back"
            disabled={!own}
            onClick={() => say("zown-back")}
            className={tool}
          >
            <ArrowLeft />
          </Button>
        </Tip>
        <Tip label="Forward">
          <Button
            size="icon-sm"
            aria-label="Forward"
            disabled={!own}
            onClick={() => say("zown-forward")}
            className={tool}
          >
            <ArrowRight />
          </Button>
        </Tip>
        <Tip label="Load again">
          <Button size="icon-sm" aria-label="Load again" onClick={reload} className={tool}>
            <RotateCw />
          </Button>
        </Tip>
        <input
          key={at}
          defaultValue={at}
          spellCheck={false}
          aria-label="Address"
          title="A path in this folder, or an address on this computer like localhost:5173"
          onFocus={(e) => e.currentTarget.select()}
          onKeyDown={(e) => {
            e.stopPropagation();
            if (e.key === "Enter") go(e.currentTarget.value);
            if (e.key === "Escape") {
              e.currentTarget.value = at;
              e.currentTarget.blur();
            }
          }}
          className="well mx-1 h-6 min-w-0 flex-1 rounded-ctl px-2 font-mono text-[11.5px] text-fg-2 outline-none focus:text-fg focus:shadow-[inset_0_0_0_1px_var(--iris)]"
        />
        {WIDTHS.map(({ id, label, icon: Icon, width: w }) => (
          <Tip key={id} label={label}>
            <Button
              size="icon-sm"
              aria-label={label}
              aria-pressed={width === w}
              onClick={() => setWidth(w)}
              className={cn(width === w ? "bg-glass-2 text-fg" : tool)}
            >
              <Icon />
            </Button>
          </Tip>
        ))}
        <Tip label="Console">
          <Button
            size="xs"
            aria-label={problems > 0 ? `Console, ${problems} errors` : "Console"}
            aria-pressed={showLog}
            onClick={() => setShowLog(!showLog)}
            className={cn("ml-0.5 px-1.5", showLog ? "bg-glass-2 text-fg" : tool)}
          >
            <SquareTerminal />
            {problems > 0 && <span className="text-rose tabular-nums">{problems}</span>}
          </Button>
        </Tip>
        <Tip label="Open in your browser">
          <Button
            size="icon-sm"
            aria-label="Open in your browser"
            disabled={!served}
            onClick={() =>
              openUrl(own && served ? served.origin + at : src).catch((e) =>
                toast.error(errorMessage(e)),
              )
            }
            className={tool}
          >
            <ExternalLink />
          </Button>
        </Tip>
      </div>
      {served?.needsBuild && own && (
        <p className="shrink-0 border-b border-line bg-amber/10 px-3 py-2 text-ui text-fg-2">
          This page needs its own dev server. Start it in the terminal, then type its address above,
          for example localhost:5173.
        </p>
      )}
      <div
        ref={box}
        className={cn(
          "flex min-h-0 flex-1 justify-center",
          width > 0 && "overflow-x-auto bg-well py-3",
        )}
      >
        {src && (
          <iframe
            key={round}
            ref={frame}
            src={src}
            title={`Preview of ${at}`}
            sandbox="allow-scripts allow-same-origin allow-forms allow-modals allow-pointer-lock"
            className={cn(
              "h-full shrink-0 border-0 bg-white",
              width > 0 && "rounded-card shadow-[0_0_0_1px_var(--line-2)]",
            )}
            style={{ width: width || "100%" }}
          />
        )}
      </div>
      {showLog && (
        <div
          className="relative flex shrink-0 flex-col border-t border-line"
          style={{ height: logHeight }}
        >
          <Handle
            flat
            label="Height of the console"
            now={logHeight}
            className="-top-[4.5px]"
            onDrag={(moved) => {
              const el = logBox.current?.parentElement;
              if (el) el.style.height = `${Math.max(60, logHeight - moved)}px`;
            }}
            onEnd={(moved) => {
              const most = (box.current?.clientHeight ?? 400) + logHeight - 80;
              setLogHeight(Math.max(60, Math.min(most, logHeight - moved)));
            }}
            onReset={() => setLogHeight(150)}
          />
          <div className="flex h-7 shrink-0 items-center gap-1 pr-1.5 pl-3 text-2xs text-fg-3">
            Console
            <span className="flex-1" />
            {problems > 0 && (
              <Button
                size="xs"
                onClick={() =>
                  requestInsert(
                    `The page ${at} shows these errors in its console:\n\`\`\`text\n${log
                      .filter((l) => l.level === "error")
                      .map((l) => l.text)
                      .join("\n")}\n\`\`\``,
                  )
                }
              >
                <MessageSquarePlus /> Add errors to message
              </Button>
            )}
            <Button size="icon-sm" aria-label="Clear the console" onClick={() => setLog([])}>
              <Trash2 />
            </Button>
          </div>
          <div
            ref={logBox}
            className="selectable min-h-0 flex-1 overflow-y-auto pb-1.5 font-mono text-[11.5px] leading-[1.6]"
          >
            {log.length === 0 && <p className="px-3 text-fg-4">Nothing yet.</p>}
            {log.map((l) => (
              <div
                key={l.id}
                className={cn(
                  "flex gap-2 px-3 break-words whitespace-pre-wrap",
                  l.level === "error" && "bg-rose/10 text-rose",
                  l.level === "warn" && "text-amber",
                  l.level === "log" && "text-fg-2",
                )}
              >
                <span className="min-w-0 flex-1">{l.text}</span>
                {l.times > 1 && <span className="shrink-0 text-fg-4">{l.times}×</span>}
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
