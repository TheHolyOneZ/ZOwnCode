import {
  ArrowLeft,
  ArrowRight,
  ExternalLink,
  FileCode2,
  MessageSquarePlus,
  Monitor,
  MousePointerClick,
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
import { openLink } from "@/lib/openLink";
import { join } from "@/lib/paths";
import { inTauri } from "@/lib/platform";
import type { PageAt, PointedAt } from "@/lib/pointed";
import { isWebFile, type PageMessage, readMessage, whereTo } from "@/lib/preview";
import type { Preview as Served, Visited } from "@/lib/types";
import { useFiles } from "@/stores/files";
import { requestInsert } from "../composer/insert";
import { Pointing } from "./Pointing";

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

interface BrowserProps {
  path?: string;
  root?: string | null;
  address?: string;
  onAddress?: (address: string) => void;
}

export function Browser({ path, root, address, onAddress }: BrowserProps) {
  const [served, setServed] = useState<Served | null>(null);
  const [visited, setVisited] = useState<Visited | null>(null);
  const [ready, setReady] = useState(false);
  const [picking, setPicking] = useState(false);
  const [picked, setPicked] = useState<PointedAt[]>([]);
  const site = visited ?? served;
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
  const lastLink = useRef(0);
  useTyped(!!served);

  useEffect(() => {
    if (!inTauri || !path) return;
    let gone = false;
    let port = 0;
    setServed(null);
    setVisited(null);
    setLog([]);
    previewIpc
      .open(path, root ?? undefined)
      .then((p) => {
        if (gone) return void previewIpc.close(p.port);
        port = p.port;
        setServed(p);
        setSrc(p.origin + p.page);
        setAt(p.page);
        setReady(false);
        setError("");
      })
      .catch((e) => !gone && setError(errorMessage(e)));
    return () => {
      gone = true;
      if (port) void previewIpc.close(port);
    };
  }, [path, root]);

  const visit = useCallback(async (to: string) => {
    try {
      const v = await previewIpc.visit(to);
      setLog([]);
      setReady(false);
      setPicked([]);
      setVisited(v);
      setSrc(v.origin + v.page);
      setAt(v.page);
      setRound((n) => n + 1);
    } catch (e) {
      toast.error(errorMessage(e));
    }
  }, []);
  const asked = useRef<string>(undefined);
  useEffect(() => {
    if (!inTauri || !address || address === asked.current) return;
    asked.current = address;
    void visit(address);
  }, [address, visit]);
  useEffect(() => {
    if (!visited) return;
    return () => void previewIpc.close(visited.port);
  }, [visited]);
  const report = useRef(onAddress);
  report.current = onAddress;
  useEffect(() => {
    if (!visited || !at || asked.current === visited.base + at) return;
    asked.current = visited.base + at;
    report.current?.(visited.base + at);
  }, [visited, at]);

  const say = useCallback(
    (what: string) => site && frame.current?.contentWindow?.postMessage(what, site.origin),
    [site],
  );
  const wants = useRef(picking);
  wants.current = picking;

  const hear = useCallback(
    (m: PageMessage) => {
      if (m.kind === "start") {
        setLog([]);
        setReady(true);
        setPicked([]);
        if (wants.current) say("zown-pick");
        return;
      }
      if (m.kind === "picked") {
        if (!wants.current) return;
        setPicked(m.items);
        if (m.items.length === 0 && !m.more) setPicking(false);
        return;
      }
      if (m.kind === "at") {
        setAt(m.path);
        return;
      }
      if (m.kind === "open") {
        const now = Date.now();
        if (now - lastLink.current < 1500) return;
        lastLink.current = now;
        toast(`Open ${new URL(m.url).host} in your browser?`, {
          action: { label: "Open", onClick: () => void openLink(m.url) },
        });
        return;
      }
      setLog((all) => {
        const last = all.at(-1);
        if (last?.text === m.text && last.level === m.level)
          return [...all.slice(0, -1), { ...last, times: last.times + 1 }];
        return [...all, { id: ++lines, level: m.level, text: m.text, times: 1 }].slice(-MOST_LINES);
      });
    },
    [say],
  );

  useEffect(() => {
    const on = (e: MessageEvent) => {
      if (!site || e.source !== frame.current?.contentWindow || e.origin !== site.origin) return;
      const m = readMessage(e.data);
      if (m) hear(m);
    };
    window.addEventListener("message", on);
    return () => window.removeEventListener("message", on);
  }, [site, hear]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: keep the newest line in view
  useEffect(() => {
    logBox.current?.scrollTo({ top: logBox.current.scrollHeight });
  }, [log.length, showLog]);

  const reload = () => {
    setLog([]);
    if (ready) say("zown-reload");
    else setRound((n) => n + 1);
  };
  const point = (on: boolean) => {
    setPicking(on);
    setPicked([]);
    say(on ? "zown-pick" : "zown-pick-off");
  };
  const shown = visited ? visited.base.replace("http://", "") + at : at;
  const pageAt = (): PageAt => {
    if (visited) return { address: visited.base + at };
    const name = decodeURIComponent(at.split(/[?#]/)[0]).replace(/^\/|\/$/g, "");
    const file = at.endsWith("/") ? `${name}${name ? "/" : ""}index.html` : name;
    return { address: at, file: served ? join(served.root, file) : undefined };
  };
  const go = (text: string) => {
    const next = whereTo(text, site?.origin ?? "");
    if (!next?.startsWith("http"))
      return void toast.info("Type a path, or an address on this computer like localhost:5173.");
    const base = [site?.origin, visited?.base].find((b) => b && next.startsWith(`${b}/`));
    if (!base || !site) return void visit(next);
    setLog([]);
    setReady(false);
    setSrc(site.origin + next.slice(base.length));
    setAt(next.slice(base.length));
    setRound((n) => n + 1);
  };
  const problems = log.filter((l) => l.level === "error").length;
  const tool = "text-fg-3";

  if (error) return <p className="p-6 text-ui text-fg-3">This page can't be shown. {error}</p>;
  return (
    <div className="@container flex min-h-0 min-w-0 flex-1 flex-col">
      <div className="flex h-9 shrink-0 items-center gap-0.5 border-b border-line px-1.5">
        <Tip label="Back">
          <Button
            size="icon-sm"
            aria-label="Back"
            disabled={!ready}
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
            disabled={!ready}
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
        {visited && served && (
          <Tip label="Back to the open file">
            <Button
              size="icon-sm"
              aria-label="Back to the open file"
              className={tool}
              onClick={() => {
                setVisited(null);
                setReady(false);
                setSrc(served.origin + served.page);
                setAt(served.page);
                setRound((n) => n + 1);
              }}
            >
              <FileCode2 />
            </Button>
          </Tip>
        )}
        <input
          key={shown}
          defaultValue={shown}
          spellCheck={false}
          aria-label="Address"
          title="A path in this folder, or an address on this computer like localhost:5173"
          onFocus={(e) => e.currentTarget.select()}
          onKeyDown={(e) => {
            e.stopPropagation();
            if (e.key === "Enter") go(e.currentTarget.value);
            if (e.key === "Escape") {
              e.currentTarget.value = shown;
              e.currentTarget.blur();
            }
          }}
          className="well mx-1 h-6 min-w-0 flex-1 rounded-ctl px-2 font-mono text-[11.5px] text-fg-2 outline-none focus:text-fg focus:shadow-[inset_0_0_0_1px_var(--iris)]"
        />
        <Tip
          label={
            ready || !src
              ? "Click something on the page and say what to change"
              : "Not possible on this page. It doesn't allow helper scripts"
          }
        >
          <Button
            size="xs"
            aria-label="Point at something"
            aria-pressed={picking}
            disabled={!ready}
            onClick={() => point(!picking)}
            className={cn("mr-0.5 px-1.5", picking ? "bg-iris/15 text-iris" : "text-fg-2")}
          >
            <MousePointerClick />
            <span className="hidden @[560px]:inline">Point</span>
          </Button>
        </Tip>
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
            disabled={!site}
            onClick={() => site && void openLink((visited?.base ?? site.origin) + at)}
            className={tool}
          >
            <ExternalLink />
          </Button>
        </Tip>
      </div>
      {served?.needsBuild && !visited && (
        <p className="shrink-0 border-b border-line bg-amber/10 px-3 py-2 text-ui text-fg-2">
          This page needs its own dev server. Start it in the terminal, then type its address above,
          for example localhost:5173.
        </p>
      )}
      <div
        ref={box}
        className={cn(
          "relative flex min-h-0 flex-1 justify-center",
          width > 0 && "overflow-x-auto bg-well py-3",
        )}
      >
        {src && (
          <iframe
            key={round}
            ref={frame}
            src={src}
            title={`Preview of ${shown}`}
            sandbox="allow-scripts allow-same-origin allow-forms allow-modals allow-pointer-lock"
            className={cn(
              "h-full shrink-0 border-0 bg-white",
              width > 0 && "rounded-card shadow-[0_0_0_1px_var(--line-2)]",
            )}
            style={{ width: width || "100%" }}
          />
        )}
        {picking && picked.length > 0 && (
          <Pointing
            items={picked}
            page={pageAt()}
            frame={frame}
            box={box}
            onClose={() => point(false)}
          />
        )}
        {picking && ready && picked.length === 0 && (
          <p className="glass-strong pointer-events-none absolute bottom-3 left-1/2 -translate-x-1/2 rounded-card px-3 py-1.5 text-2xs whitespace-nowrap text-fg-2">
            Click what you want to change. Esc stops.
          </p>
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
                    `The page ${shown} shows these errors in its console:\n\`\`\`text\n${log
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
