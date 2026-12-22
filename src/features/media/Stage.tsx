import { useContext, useEffect, useRef, useState } from "react";
import { Shimmer } from "@/components/effects/Shimmer";
import { Button } from "@/components/ui/button";
import { MessageCtx } from "@/features/chat/parts/PlanCard";
import { usePrefersReducedMotion } from "@/hooks/useReducedMotion";
import { cn } from "@/lib/cn";
import { ipc } from "@/lib/ipc";
import { orderIn, WORD, wordsOf } from "@/lib/media";
import { PALETTES } from "@/lib/palettes";
import type { MediaRequest, MediaShape } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { useMedia } from "@/stores/media";
import { useUi } from "@/stores/ui";
import { Forge, leaveForge, takeForge } from "./forge";

export const WIDTH: Record<MediaShape, string> = {
  square: "w-[min(420px,100%)]",
  wide: "w-[min(580px,100%)]",
  tall: "w-[min(300px,100%)]",
};
export const RATIO: Record<MediaShape, number> = { square: 1, wide: 7 / 4, tall: 4 / 7 };

const unit = ([r, g, b]: [number, number, number]): [number, number, number] => [
  r / 255,
  g / 255,
  b / 255,
];

function colors() {
  const p = PALETTES[useUi.getState().colors] ?? PALETTES.iris;
  return { c1: unit(p.aurora[0]), c2: unit(p.aurora[1]), c3: unit(p.alert[1]) };
}

export function useLively(): boolean {
  const reduced = usePrefersReducedMotion();
  const effects = useUi((s) => s.effects);
  return !reduced && effects !== "off";
}

export function Halo({ children }: { children?: React.Ref<HTMLDivElement> }) {
  return (
    <div
      ref={children}
      aria-hidden
      className="pointer-events-none absolute -inset-3 opacity-70 blur-[26px] transition-opacity duration-1000"
    />
  );
}

function clock(seconds: number) {
  return seconds < 60 ? `${seconds} s` : `${Math.floor(seconds / 60)} min ${seconds % 60} s`;
}

function useSeconds(from: number): number {
  const [n, setN] = useState(() => Math.max(0, Math.floor((Date.now() - from) / 1000)));
  useEffect(() => {
    const t = setInterval(() => setN(Math.max(0, Math.floor((Date.now() - from) / 1000))), 1000);
    return () => clearInterval(t);
  }, [from]);
  return n;
}

export function MediaMaking({
  chatId,
  request,
  since,
}: {
  chatId: string;
  request: MediaRequest;
  since: number;
}) {
  const id = useContext(MessageCtx)?.messageId ?? "";
  const now = useMedia((s) => s.making[chatId]);
  const words = useChats((s) => {
    const m = s.messages[chatId]?.findLast((x) => x.role === "user");
    return orderIn(m) ? wordsOf(m) : "";
  });
  const seconds = useSeconds(since);
  const lively = useLively();
  const [plain, setPlain] = useState(!lively);
  const stage = useRef<HTMLDivElement>(null);
  const halo = useRef<HTMLDivElement>(null);
  const forge = useRef<Forge | null>(null);

  // biome-ignore lint/correctness/useExhaustiveDependencies: one effect per reply, its words don't change
  useEffect(() => {
    if (!lively || !id) return;
    const f = takeForge(id, () => new Forge(words, colors()));
    if (!f) {
      setPlain(true);
      return;
    }
    forge.current = f;
    stage.current?.append(f.canvas);
    halo.current?.append(f.halo);
    const kept = useMedia.getState().making[chatId]?.preview;
    if (kept) void f.show(kept);
    return () => {
      forge.current = null;
      leaveForge(id);
    };
  }, [id, lively]);

  const writing = now?.text === "Writing the prompt";
  useEffect(() => {
    forge.current?.progress(now?.share, writing);
  }, [now?.share, writing]);
  useEffect(() => {
    if (now?.preview) void forge.current?.show(now.preview);
  }, [now?.preview]);

  const share = now?.share;
  return (
    <div className={cn("py-1.5", WIDTH[request.shape])}>
      <div className="relative">
        <Halo>{halo}</Halo>
        <div
          ref={stage}
          aria-hidden
          className="relative w-full overflow-hidden rounded-card bg-[#0b0a10]"
          style={{ aspectRatio: RATIO[request.shape] }}
        >
          {plain && now?.preview && (
            <img src={now.preview} alt="" className="absolute inset-0 size-full object-cover" />
          )}
          {plain && (
            <span className="absolute inset-x-0 bottom-0 h-[3px] bg-white/10">
              <span
                className="block h-full origin-left bg-iris transition-transform duration-500"
                style={{ transform: `scaleX(${share ?? 0})` }}
              />
            </span>
          )}
        </div>
      </div>
      <div role="status" className="flex h-8 items-center gap-3 text-ui">
        <Shimmer text={now?.text ?? `Starting the ${WORD[request.kind]}`} className="truncate" />
        {writing && seconds > 3 && (
          <Button
            size="xs"
            variant="secondary"
            onClick={() => void ipc.mediaSkipHelper(chatId).catch(() => {})}
          >
            Use my words
          </Button>
        )}
        <span className="ml-auto flex shrink-0 gap-3 text-2xs text-fg-3 tabular-nums">
          {share !== undefined && share > 0 && <span>{Math.round(share * 100)} %</span>}
          {seconds > 2 && <span>{clock(seconds)}</span>}
        </span>
      </div>
    </div>
  );
}
