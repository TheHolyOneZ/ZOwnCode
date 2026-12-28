import { Channel } from "@tauri-apps/api/core";
import { Maximize, Music, Pause, Play, Repeat, Volume2, VolumeX } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Meter } from "@/components/ui/meter";
import { Tip } from "@/components/ui/tooltip";
import { cn } from "@/lib/cn";
import { errorMessage, fileIpc, playIpc } from "@/lib/ipc";
import { nameOf } from "@/lib/paths";
import type { MediaAbout, Playable } from "@/lib/types";

const SPEEDS = [1, 1.25, 1.5, 2, 0.5, 0.75];

const clock = (s: number) => {
  if (!Number.isFinite(s)) return "0:00";
  const all = Math.floor(s);
  const [h, m, sec] = [Math.floor(all / 3600), Math.floor(all / 60) % 60, all % 60];
  const two = (n: number) => String(n).padStart(2, "0");
  return h > 0 ? `${h}:${two(m)}:${two(sec)}` : `${m}:${two(sec)}`;
};

type Trouble = { kind: "converting"; share: number } | { kind: "failed"; why: string };

function useFile(path: string) {
  const [file, setFile] = useState<Playable | null>(null);
  const [about, setAbout] = useState<MediaAbout | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    let gone = false;
    let url = "";
    playIpc
      .open(path)
      .then((f) => {
        if (gone) return void playIpc.close(f.url);
        url = f.url;
        setFile(f);
      })
      .catch((e) => !gone && setError(errorMessage(e)));
    playIpc
      .about(path)
      .then((a) => !gone && setAbout(a))
      .catch(() => {});
    return () => {
      gone = true;
      if (url) void playIpc.close(url);
    };
  }, [path]);
  return { file, about, error };
}

export function Player({ path, video }: { path: string; video: boolean }) {
  const { file, about, error } = useFile(path);
  const [src, setSrc] = useState("");
  const [trouble, setTrouble] = useState<Trouble | null>(null);
  const [playing, setPlaying] = useState(false);
  const [at, setAt] = useState(0);
  const [length, setLength] = useState(0);
  const [volume, setVolume] = useState(1);
  const [muted, setMuted] = useState(false);
  const [speed, setSpeed] = useState(1);
  const [loop, setLoop] = useState(false);
  const media = useRef<HTMLVideoElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const converted = useRef(false);

  useEffect(() => setSrc(file?.url ?? ""), [file]);

  const convert = async () => {
    if (!file || converted.current) {
      setTrouble({ kind: "failed", why: "This file can't be played here." });
      return;
    }
    converted.current = true;
    if (!file.canConvert) {
      setTrouble({
        kind: "failed",
        why: "This format can't be played here. With ffmpeg installed, ZOwnCode can convert it.",
      });
      return;
    }
    setTrouble({ kind: "converting", share: 0 });
    const progress = new Channel<number>();
    progress.onmessage = (share) =>
      setTrouble((t) => (t?.kind === "converting" ? { ...t, share } : t));
    try {
      const url = await playIpc.convert(file.url, progress);
      setSrc(`${url}?ready`);
      setTrouble(null);
    } catch (e) {
      setTrouble({ kind: "failed", why: errorMessage(e) });
    }
  };

  const toggle = () => {
    const el = media.current;
    if (!el) return;
    if (el.paused) void el.play().catch(() => {});
    else el.pause();
  };
  const jump = (to: number) => {
    const el = media.current;
    if (!el || !Number.isFinite(el.duration)) return;
    el.currentTime = Math.max(0, Math.min(el.duration, to));
    setAt(el.currentTime);
  };
  const loud = (v: number) => {
    const el = media.current;
    if (!el) return;
    el.volume = Math.max(0, Math.min(1, v));
    el.muted = false;
  };
  const whole = () => {
    if (document.fullscreenElement) void document.exitFullscreen();
    else void box.current?.requestFullscreen?.().catch(() => {});
  };

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    if ((e.target as HTMLElement).tagName === "BUTTON" && (e.key === " " || e.key === "Enter"))
      return;
    const el = media.current;
    if (!el) return;
    const act = () => {
      switch (e.key) {
        case " ":
        case "k":
          return toggle();
        case "ArrowLeft":
          return jump(el.currentTime - 5);
        case "ArrowRight":
          return jump(el.currentTime + 5);
        case "ArrowUp":
          return loud(el.volume + 0.1);
        case "ArrowDown":
          return loud(el.volume - 0.1);
        case "m":
          el.muted = !el.muted;
          return;
        case "f":
          return video ? whole() : undefined;
        default:
          return false;
      }
    };
    if (act() === false) return;
    e.preventDefault();
    e.stopPropagation();
  };

  if (error || trouble?.kind === "failed")
    return (
      <div className="flex flex-1 flex-col items-center justify-center gap-3 px-8 text-center">
        <p className="max-w-[40ch] text-ui text-fg-3">
          {error || (trouble?.kind === "failed" && trouble.why)}
        </p>
        <Button
          size="sm"
          variant="secondary"
          onClick={() => fileIpc.show(path, true).catch((e) => toast.error(errorMessage(e)))}
        >
          Open with another app
        </Button>
      </div>
    );

  const tool = "text-fg-3";
  return (
    <div
      ref={box}
      role="application"
      aria-label={`Player for ${nameOf(path)}`}
      // biome-ignore lint/a11y/noNoninteractiveTabindex: the player takes play and seek keys
      tabIndex={0}
      onKeyDown={onKeyDown}
      className="flex min-h-0 flex-1 flex-col outline-none"
    >
      <div
        className={cn(
          "relative flex min-h-0 flex-1 items-center justify-center overflow-hidden",
          video && "bg-black",
        )}
      >
        {trouble?.kind === "converting" ? (
          <div className="w-[260px] text-center">
            <Meter value={trouble.share} label="Converting" />
            <p className={cn("mt-3 text-ui", video ? "text-white/70" : "text-fg-3")}>
              Getting this format ready to play
            </p>
          </div>
        ) : (
          src && (
            // biome-ignore lint/a11y/useMediaCaption: any file of the user, there are no captions
            <video
              ref={media}
              src={src}
              loop={loop}
              preload="metadata"
              playsInline
              onClick={toggle}
              onPlay={() => setPlaying(true)}
              onPause={() => setPlaying(false)}
              onTimeUpdate={(e) => setAt(e.currentTarget.currentTime)}
              onDurationChange={(e) => setLength(e.currentTarget.duration)}
              onLoadedMetadata={(e) => {
                e.currentTarget.playbackRate = speed;
                if (video && e.currentTarget.videoWidth === 0) void convert();
              }}
              onVolumeChange={(e) => {
                setVolume(e.currentTarget.volume);
                setMuted(e.currentTarget.muted);
              }}
              onError={() => void convert()}
              className={video ? "max-h-full max-w-full" : "hidden"}
            />
          )
        )}
        {!video && trouble?.kind !== "converting" && (
          <div className="flex max-w-full flex-col items-center gap-1 px-8 text-center">
            <Music className="mb-3 size-8 text-fg-4" strokeWidth={1.4} />
            <p className="max-w-full truncate text-chat text-fg">{about?.title ?? nameOf(path)}</p>
            {about?.artist && <p className="text-ui text-fg-3">{about.artist}</p>}
          </div>
        )}
      </div>
      <div className="flex shrink-0 flex-col gap-1 border-t border-line bg-surface px-3 pt-2.5 pb-1.5">
        <input
          type="range"
          min={0}
          max={Number.isFinite(length) && length > 0 ? length : 1}
          step="any"
          value={at}
          aria-label="Position"
          aria-valuetext={`${clock(at)} of ${clock(length)}`}
          onChange={(e) => jump(Number(e.target.value))}
          className="play-line"
          style={{ "--done": `${length > 0 ? (at / length) * 100 : 0}%` } as React.CSSProperties}
        />
        <div className="flex items-center gap-0.5">
          <Button
            size="icon-sm"
            aria-label={playing ? "Pause" : "Play"}
            onClick={toggle}
            disabled={!src || !!trouble}
          >
            {playing ? <Pause className="fill-current" /> : <Play className="fill-current" />}
          </Button>
          <span className="px-1.5 text-2xs text-fg-3 tabular-nums">
            {clock(at)} / {clock(length)}
          </span>
          <span className="min-w-0 flex-1 truncate px-2 text-right text-2xs text-fg-4">
            {about?.details.join(", ")}
          </span>
          <Tip label="Speed">
            <Button
              size="xs"
              aria-label={`Speed, ${speed} times`}
              onClick={() => {
                const next = SPEEDS[(SPEEDS.indexOf(speed) + 1) % SPEEDS.length];
                setSpeed(next);
                if (media.current) media.current.playbackRate = next;
              }}
              className={cn("px-1.5 tabular-nums", speed === 1 ? tool : "text-fg")}
            >
              {speed}×
            </Button>
          </Tip>
          <Tip label={loop ? "Don't repeat" : "Repeat"}>
            <Button
              size="icon-sm"
              aria-label="Repeat"
              aria-pressed={loop}
              onClick={() => setLoop(!loop)}
              className={loop ? "bg-glass-2 text-fg" : tool}
            >
              <Repeat />
            </Button>
          </Tip>
          <Button
            size="icon-sm"
            aria-label={muted ? "Sound on" : "Sound off"}
            onClick={() => {
              if (media.current) media.current.muted = !muted;
            }}
            className={tool}
          >
            {muted || volume === 0 ? <VolumeX /> : <Volume2 />}
          </Button>
          <input
            type="range"
            min={0}
            max={1}
            step={0.01}
            value={muted ? 0 : volume}
            aria-label="Volume"
            onChange={(e) => loud(Number(e.target.value))}
            className="play-line w-16!"
            style={{ "--done": `${(muted ? 0 : volume) * 100}%` } as React.CSSProperties}
          />
          {video && (
            <Tip label="Full screen" keys={["F"]}>
              <Button size="icon-sm" aria-label="Full screen" onClick={whole} className={tool}>
                <Maximize />
              </Button>
            </Tip>
          )}
        </div>
      </div>
    </div>
  );
}
