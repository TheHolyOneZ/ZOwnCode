import { CircleFadingArrowUp, Loader2 } from "lucide-react";
import { Tip } from "@/components/ui/tooltip";
import { useUi } from "@/stores/ui";
import { useUpdate } from "@/stores/update";

export function UpdatePill() {
  const status = useUpdate((s) => s.status);
  const install = useUpdate((s) => s.install);
  const openSettings = useUi((s) => s.openSettings);

  if (status.phase === "available") {
    return (
      <Tip label={`Download ZOwnCode ${status.info.version} and restart`}>
        <button
          type="button"
          onClick={() => void install()}
          className="flex h-7 items-center gap-1.5 whitespace-nowrap rounded-[8px] border border-iris/35 bg-iris/10 pr-3 pl-2 text-2xs font-medium text-fg-2 transition-colors hover:border-iris/60 hover:bg-iris/15 hover:text-fg"
        >
          <CircleFadingArrowUp className="size-3.5 text-iris" strokeWidth={1.9} />
          Update to {status.info.version}
        </button>
      </Tip>
    );
  }

  if (status.phase === "downloading" || status.phase === "installing") {
    const pct =
      status.phase === "downloading" && status.total
        ? Math.min(100, Math.round((status.downloaded / status.total) * 100))
        : null;
    return (
      <output
        className="relative flex h-7 items-center gap-1.5 overflow-hidden whitespace-nowrap rounded-[8px] border border-iris/35 bg-iris/5 pr-3 pl-2 text-2xs font-medium text-fg-2"
        aria-live="polite"
      >
        <span
          aria-hidden
          className="absolute inset-y-0 left-0 bg-iris/15 transition-[width] duration-300"
          style={{ width: status.phase === "installing" ? "100%" : `${pct ?? 0}%` }}
        />
        <Loader2 className="relative size-3.5 animate-spin text-iris" />
        <span className="relative tabular-nums">
          {status.phase === "installing"
            ? "Installing…"
            : pct === null
              ? "Downloading…"
              : `Downloading ${pct}%`}
        </span>
      </output>
    );
  }

  if (status.phase === "error" && status.info) {
    return (
      <button
        type="button"
        onClick={() => openSettings("about")}
        className="flex h-7 items-center gap-1.5 whitespace-nowrap rounded-[8px] border border-rose/35 bg-rose/10 px-3 text-2xs font-medium text-rose transition-colors hover:border-rose/60"
      >
        Update failed
      </button>
    );
  }

  return null;
}
