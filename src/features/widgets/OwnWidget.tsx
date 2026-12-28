import { RotateCw } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { Tip } from "@/components/ui/tooltip";
import type { OwnId } from "@/lib/arrange";
import { cn } from "@/lib/cn";
import { errorMessage, ipc } from "@/lib/ipc";
import { localAddress } from "@/lib/ownWidgets";
import { useActiveChat, useChats } from "@/stores/chats";
import { type OwnWidget as Own, useUi } from "@/stores/ui";
import { Frame, Quiet } from "./bits";

export function OwnWidget({ id }: { id: OwnId }) {
  const w = useUi((s) => s.ownWidgets[id]);
  if (!w)
    return (
      <Frame>
        <Quiet>This widget was deleted.</Quiet>
      </Frame>
    );
  if (w.kind === "note") return <Note widget={w} />;
  if (w.kind === "command") return <CommandOutput key={`${w.command} ${w.every}`} widget={w} />;
  return <LocalPage widget={w} />;
}

function Note({ widget: w }: { widget: Own }) {
  return (
    <textarea
      value={w.text ?? ""}
      onChange={(e) => useUi.getState().saveWidget({ ...w, text: e.target.value })}
      placeholder="Write something down"
      aria-label={w.name}
      className="block h-full w-full resize-none bg-transparent px-3.5 pt-1 pb-3 text-ui leading-relaxed text-fg outline-none placeholder:text-fg-4"
    />
  );
}

export function useFolder(): string | undefined {
  const chat = useActiveChat();
  const draft = useChats((s) => s.draft.projectIds);
  const first = (chat?.projectIds ?? draft)[0];
  return useChats((s) => s.projects.find((p) => p.id === first)?.path);
}

export function useOutput(command: string, every: number, on = true) {
  const folder = useFolder();
  const [text, setText] = useState("");
  const [bad, setBad] = useState(false);
  const [at, setAt] = useState<number | null>(null);
  const busy = useRef(false);
  const run = useCallback(async () => {
    if (busy.current || !command.trim()) return;
    busy.current = true;
    try {
      const o = await ipc.runWidget(command, folder);
      setText(o.text);
      setBad(o.code !== 0);
    } catch (e) {
      setText(errorMessage(e));
      setBad(true);
    }
    setAt(Date.now());
    busy.current = false;
  }, [command, folder]);
  useEffect(() => {
    if (!on) return;
    void run();
    if (every <= 0) return;
    const timer = setInterval(() => {
      if (document.visibilityState === "visible") void run();
    }, every * 1000);
    return () => clearInterval(timer);
  }, [run, every, on]);
  return { text, bad, at, run };
}

function CommandOutput({ widget: w }: { widget: Own }) {
  const { text, bad, at, run } = useOutput(w.command ?? "", w.every ?? 0);
  return (
    <div className="group/c relative h-full">
      <pre
        className={cn(
          "selectable h-full overflow-auto px-3.5 pt-1 pb-3 font-mono text-[12px] leading-[1.6] whitespace-pre text-fg-2",
          bad && "text-rose",
        )}
      >
        {text || (at ? "It printed nothing." : "")}
      </pre>
      <Tip
        label={
          at
            ? `Run again. Last at ${new Date(at).toLocaleTimeString([], { hour: "numeric", minute: "2-digit", second: "2-digit" })}`
            : "Run again"
        }
      >
        <Button
          size="icon-sm"
          aria-label="Run again"
          onClick={() => void run()}
          className="absolute top-0 right-2 bg-(--panel) opacity-0 group-focus-within/c:opacity-100 group-hover/c:opacity-100"
        >
          <RotateCw />
        </Button>
      </Tip>
    </div>
  );
}

function LocalPage({ widget: w }: { widget: Own }) {
  const src = localAddress(w.url ?? "");
  if (!src)
    return (
      <Frame>
        <Quiet>Only pages from this computer work here, like localhost:3000.</Quiet>
      </Frame>
    );
  return (
    <iframe
      src={src}
      title={w.name}
      sandbox="allow-scripts allow-same-origin allow-forms"
      className="block h-full w-full border-0 bg-white"
    />
  );
}
