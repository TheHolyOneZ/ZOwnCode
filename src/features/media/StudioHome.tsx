import { ArrowUpRight } from "lucide-react";
import { useEffect, useState } from "react";
import { Composer } from "@/features/composer/Composer";
import { cn } from "@/lib/cn";
import type { Creation, MediaShape } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { focusComposer } from "@/stores/desktop";
import { NEW_MEDIA, useDrafts } from "@/stores/drafts";
import { useMedia } from "@/stores/media";
import { Thumb } from "./Thumb";

const IDEAS = {
  image: [
    "A paper boat on a dark lake at dawn, thin mist, shot from the water",
    "An app icon for a tide calendar: one wave, two flat colors",
    "A cutaway drawing of a tiny two-floor bookshop, ink and watercolor",
  ],
  video: [
    "Slow push through a greenhouse at night while rain runs down the glass",
    "A paper boat drifts past the camera and leaves ripples behind",
    "Time lapse of clouds rolling over a mountain hut, lights turn on inside",
  ],
};

const GROW: Record<MediaShape, number> = { square: 1, wide: 1.75, tall: 0.571 };
const FEW = 9;

export function StudioHome() {
  const recent = useMedia((s) => s.recent);
  const kind = useMedia((s) => s.orders[NEW_MEDIA]?.kind ?? "image");
  const [all, setAll] = useState(false);
  useEffect(() => {
    void useMedia.getState().loadRecent();
  }, []);
  const shown = all ? recent : recent?.slice(0, FEW);
  return (
    <div className="h-full overflow-y-auto">
      <div
        className={cn(
          "mx-auto flex min-h-full w-full max-w-(--col) flex-col px-[26px]",
          shown?.length ? "pt-[14vh] pb-16" : "justify-center pt-6 pb-[14vh]",
        )}
      >
        <h1 className="px-3.5 text-[26px] leading-8 font-semibold tracking-[-0.015em] text-ink">
          {kind === "video" ? "What should happen in it?" : "What should it show?"}
        </h1>
        <p className="px-3.5 pt-1 pb-5 text-ui text-fg-3">
          Describe it, then keep talking. “Good, but at night” is enough for the next one.
        </p>
        <Composer variant="hero" />
        {shown?.length ? (
          <section className="mt-9 px-1">
            <h2 className="flex items-center px-2.5 pb-2.5 text-ui text-fg-2">
              Made before
              {!all && (recent?.length ?? 0) > FEW && (
                <button
                  type="button"
                  onClick={() => setAll(true)}
                  className="ml-auto text-fg-3 transition-colors hover:text-fg"
                >
                  Show all
                </button>
              )}
            </h2>
            <div className="flex flex-wrap gap-1.5">
              {shown.map((c) => (
                <Tile key={c.file} creation={c} />
              ))}
              <span className="h-0 grow-[4]" />
            </div>
          </section>
        ) : (
          recent && (
            <section className="mt-5 px-1.5">
              <h2 className="px-2 pb-1 text-2xs text-fg-3">Try one of these</h2>
              {IDEAS[kind].map((text) => (
                <button
                  key={text}
                  type="button"
                  onClick={() => {
                    useDrafts.getState().setText(NEW_MEDIA, text);
                    focusComposer();
                  }}
                  className="flex h-[30px] w-full min-w-0 items-center gap-2 rounded-ctl px-2 text-left text-ui text-fg-2 transition-colors hover:bg-glass-2 hover:text-fg"
                >
                  <ArrowUpRight className="size-3.5 shrink-0 text-fg-4" strokeWidth={1.8} />
                  <span className="truncate">{text}</span>
                </button>
              ))}
            </section>
          )
        )}
      </div>
    </div>
  );
}

function Tile({ creation: c }: { creation: Creation }) {
  const grow = GROW[c.shape];
  return (
    <button
      type="button"
      onClick={() => useChats.getState().selectChat(c.chatId)}
      aria-label={`Open the chat with: ${c.prompt}`}
      className="group/tile relative h-[150px] overflow-hidden rounded-[7px] outline-offset-2"
      style={{ flexGrow: grow, flexBasis: 150 * grow, maxWidth: 150 * grow * 1.6 }}
    >
      <Thumb kind={c.kind} file={c.file} className="size-full" />
      <span className="pointer-events-none absolute inset-0 flex items-end bg-[linear-gradient(180deg,transparent_40%,rgb(0_0_0/0.72))] p-2 opacity-0 transition-opacity duration-200 group-hover/tile:opacity-100 group-focus-visible/tile:opacity-100">
        <span className="line-clamp-3 text-left text-2xs leading-snug text-white">{c.prompt}</span>
      </span>
    </button>
  );
}
