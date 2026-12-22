import { FolderOpen, HardDrive } from "lucide-react";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { cn } from "@/lib/cn";
import { errorMessage, ipc } from "@/lib/ipc";
import { bestPlace, fileSize } from "@/lib/localModels";
import type { Place } from "@/lib/types";
import { useLocal } from "@/stores/local";

export function usePlace(size: number) {
  const places = useLocal((s) => s.places);
  const [own, setOwn] = useState<Place | null>(null);
  const [folder, setFolder] = useState<string | null>(null);
  useEffect(() => {
    void useLocal.getState().loadPlaces();
  }, []);
  const list = [...(places?.places ?? [])];
  if (own && !list.some((p) => p.folder === own.folder)) list.push(own);
  const place = list.find((p) => p.folder === folder) ?? bestPlace(list, size, places?.chosen);
  const tight = !!place && place.free > 0 && place.free < size + 1.1e9;
  return {
    list,
    place,
    tight,
    choose: (p: Place) => {
      setOwn(p);
      setFolder(p.folder);
    },
  };
}

export function DiskChoice({ size, at }: { size: number; at: ReturnType<typeof usePlace> }) {
  const { list, place, choose } = at;
  return (
    <>
      <h3 className="mt-5 mb-2 px-1 text-ui font-medium text-fg">Which disk?</h3>
      <div role="radiogroup" aria-label="Disk" className="flex flex-col gap-1.5">
        {list.map((p) => (
          <Disk
            key={p.folder}
            place={p}
            on={p.folder === place?.folder}
            needed={size}
            onPick={() => choose(p)}
          />
        ))}
      </div>
      <div className="mt-2 flex items-center justify-between gap-4 px-1">
        <p className="min-w-0 truncate text-2xs text-fg-3" title={place?.folder}>
          {place && <>The folder is made for you: {place.folder}</>}
        </p>
        <button
          type="button"
          className="flex shrink-0 items-center gap-1.5 text-2xs text-iris hover:underline"
          onClick={async () => {
            const p = await ipc.localPickFolder().catch((e) => {
              toast.error(errorMessage(e));
              return null;
            });
            if (p) choose(p);
          }}
        >
          <FolderOpen className="size-3.5" /> Another folder
        </button>
      </div>
    </>
  );
}

function Disk({
  place,
  on,
  needed,
  onPick,
}: {
  place: Place;
  on: boolean;
  needed: number;
  onPick: () => void;
}) {
  const used = place.total > 0 ? 1 - place.free / place.total : 0;
  const added = place.total > 0 ? needed / place.total : 0;
  const tight = place.free > 0 && place.free < needed + 1.1e9;
  return (
    // biome-ignore lint/a11y/useSemanticElements: a button styled as a radio card
    <button
      type="button"
      role="radio"
      aria-checked={on}
      onClick={onPick}
      className={cn(
        "grid grid-cols-[18px_minmax(0,1fr)_150px] items-center gap-3 rounded-card px-3 py-2.5 text-left transition-colors",
        on ? "bg-iris/14 shadow-[inset_0_0_0_1px_var(--iris)]" : "lit bg-glass hover:bg-glass-2",
      )}
    >
      <HardDrive className={cn("size-[18px]", on ? "text-iris" : "text-fg-3")} strokeWidth={1.6} />
      <span className="min-w-0">
        <span className="block truncate text-ui text-fg">{place.name}</span>
        <span className={cn("block text-2xs", tight ? "text-amber" : "text-fg-3")}>
          {place.free > 0 ? `${fileSize(place.free)} free` : place.folder}
          {tight && ", not enough"}
        </span>
      </span>
      {place.total > 0 && (
        <span className="relative block h-1.5 overflow-hidden rounded-full bg-glass-2">
          <span className="absolute inset-y-0 left-0 bg-fg-4" style={{ width: `${used * 100}%` }} />
          <span
            className={cn("absolute inset-y-0", tight ? "bg-amber" : "bg-iris")}
            style={{ left: `${used * 100}%`, width: `${Math.max(1.5, added * 100)}%` }}
          />
        </span>
      )}
    </button>
  );
}
