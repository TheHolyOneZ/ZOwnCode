import { Check, Mic, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { Meter } from "@/components/ui/meter";
import { Tip } from "@/components/ui/tooltip";
import { cn } from "@/lib/cn";
import { modKey } from "@/lib/platform";
import { useSpeech } from "@/stores/speech";

const BARS = 26;
const LOUD = 0.11;

export const VOICE_KEYS = [modKey, "Shift", "M"];

export const mb = (n: number) => `${Math.round(n / 1_000_000)} MB`;

export function VoiceButton({
  id,
  invites,
  onToggle,
}: {
  id: string;
  invites: boolean;
  onToggle: () => void;
}) {
  const on = useSpeech((s) => s.phase !== "off" && s.key === id);
  const asks = invites && !on;
  return (
    <Tip label={on ? "Stop listening" : "Talk instead of typing"} keys={VOICE_KEYS} side="top">
      <button
        type="button"
        aria-label={on ? "Stop listening" : "Talk instead of typing"}
        aria-pressed={on}
        onMouseDown={(e) => e.preventDefault()}
        onClick={onToggle}
        className={cn(
          "ml-1 flex h-8 min-w-8 shrink-0 items-center justify-center gap-1.5 rounded-ctl text-ui font-medium transition-colors",
          asks
            ? "bg-iris/14 text-iris hover:bg-iris/22 @[520px]:px-2.5"
            : on
              ? "bg-iris/22 text-iris"
              : "text-fg-3 hover:bg-glass-2 hover:text-fg",
        )}
      >
        <Mic className="size-4" strokeWidth={1.9} />
        {asks && <span className="hidden @[520px]:inline">Speak</span>}
      </button>
    </Tip>
  );
}

function Waves() {
  const [bars, setBars] = useState<number[]>(() => Array(BARS).fill(0));
  useEffect(
    () =>
      useSpeech.subscribe((s, before) => {
        if (s.level === before.level) return;
        const next = Math.min(1, Math.sqrt(s.level / LOUD));
        setBars((b) => [...b.slice(1), next]);
      }),
    [],
  );
  return (
    <span aria-hidden className="flex h-5 shrink-0 items-center gap-[2px]">
      {bars.map((v, i) => (
        <span
          key={i}
          className="h-full w-[2px] rounded-full bg-iris"
          style={{ transform: `scaleY(${Math.max(0.1, v)})`, opacity: 0.35 + (i / BARS) * 0.65 }}
        />
      ))}
    </span>
  );
}

export function VoiceBar({ id }: { id: string }) {
  const phase = useSpeech((s) => (s.key === id ? s.phase : "off"));
  const left = useSpeech((s) => s.left);
  if (phase === "off") return null;
  const { finish, cancel } = useSpeech.getState();
  const said =
    phase === "starting"
      ? "Starting the microphone"
      : phase === "ending"
        ? "Writing down the last words"
        : left > 0
          ? "Writing it down. Keep talking"
          : "Listening. The text appears when you pause";
  return (
    <section
      aria-label="Voice input"
      className="flex items-center gap-2.5 border-b border-line py-1.5 pr-1.5 pl-3.5"
    >
      <Waves />
      <p role="status" className="min-w-0 flex-1 truncate text-ui text-fg-2">
        {said}
      </p>
      <Tip label="Stop without the last words" keys={["Esc"]} side="top">
        <Button size="icon-sm" aria-label="Stop without the last words" onClick={cancel}>
          <X />
        </Button>
      </Tip>
      <Button
        size="xs"
        variant="secondary"
        disabled={phase === "ending"}
        onClick={() => finish()}
        onMouseDown={(e) => e.preventDefault()}
      >
        <Check /> Done
      </Button>
    </section>
  );
}

export function VoiceDownload({ onReady }: { onReady?: () => void }) {
  const status = useSpeech((s) => s.status);
  const progress = useSpeech((s) => s.progress);
  const { install, stopInstall, load } = useSpeech.getState();
  const ready = !!status?.ready;
  const told = useRef(ready);
  useEffect(() => void load(), [load]);
  useEffect(() => {
    if (ready && !told.current) onReady?.();
    told.current = ready;
  }, [ready, onReady]);
  if (!status) return null;
  if (!status.supported)
    return <p className="text-ui text-fg-3">This kind of computer isn't supported yet.</p>;
  if (progress) {
    const [done, whole] = progress;
    return (
      <div className="flex items-center gap-3">
        <div className="min-w-0 flex-1">
          <Meter value={done / Math.max(1, whole)} label="Download" />
          <p className="mt-1.5 text-2xs text-fg-3 tabular-nums">
            {mb(done)} of {mb(whole)}
          </p>
        </div>
        <Button size="sm" onClick={stopInstall}>
          Pause
        </Button>
      </div>
    );
  }
  if (ready) return null;
  return (
    <Button size="sm" variant="primary" className="self-start" onClick={() => void install()}>
      {status.have > 0 ? "Go on with the download" : `Download ${mb(status.size)}`}
    </Button>
  );
}

export function VoiceSetup({ onReady }: { onReady: () => void }) {
  const open = useSpeech((s) => s.setup);
  const { showSetup } = useSpeech.getState();
  return (
    <Dialog open={open} onOpenChange={showSetup}>
      <DialogContent className="w-[420px] p-5">
        <DialogTitle className="text-chat font-medium text-fg">Talk instead of typing</DialogTitle>
        <DialogDescription className="mt-1.5 mb-5 text-ui leading-relaxed text-fg-3">
          What you say is written into the message box. It runs on this computer, so nothing you say
          leaves it, and it works with every model. It understands English, German and 23 more
          European languages by itself. It needs one download first.
        </DialogDescription>
        <VoiceDownload onReady={onReady} />
      </DialogContent>
    </Dialog>
  );
}
