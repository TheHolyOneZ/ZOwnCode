import { AppWindow, RotateCw } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { previewIpc } from "@/lib/ipc";
import { localAddress } from "@/lib/ownWidgets";
import { inTauri } from "@/lib/platform";
import type { RunningPage } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { useUi } from "@/stores/ui";
import { Browser } from "./Browser";
import { pageKey } from "./show";

const LOOK_AGAIN = 4000;

export function PagePanel() {
  const key = useChats(pageKey);
  const kept = useUi((s) => s.pages[key]);
  const setPage = useUi((s) => s.setPage);
  const moved = useCallback((address: string) => setPage(key, address), [key, setPage]);
  if (!kept) return <Choose onPick={moved} />;
  return (
    <div className="flex h-full min-h-0">
      <Browser key={key} address={kept} onAddress={moved} />
    </div>
  );
}

function Choose({ onPick }: { onPick: (address: string) => void }) {
  const [typed, setTyped] = useState("");
  const [found, setFound] = useState<RunningPage[] | null>(null);
  const [round, setRound] = useState(0);
  const address = localAddress(typed);

  // biome-ignore lint/correctness/useExhaustiveDependencies: looks again when asked to
  useEffect(() => {
    if (!inTauri) return setFound([]);
    let gone = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const look = () =>
      previewIpc
        .running()
        .catch(() => [])
        .then((list) => {
          if (gone) return;
          setFound(list);
          if (list.length === 0) timer = setTimeout(look, LOOK_AGAIN);
        });
    void look();
    return () => {
      gone = true;
      clearTimeout(timer);
    };
  }, [round]);

  return (
    <div className="flex h-full flex-col items-start gap-2.5 overflow-y-auto px-4 pt-4 pb-3">
      <AppWindow className="size-4 text-fg-4" strokeWidth={1.7} />
      <p className="max-w-[340px] text-ui text-fg-3">
        See your app while it runs. Click any part of it and say what should change.
      </p>
      <form
        className="flex w-full max-w-[340px] gap-1.5"
        onSubmit={(e) => {
          e.preventDefault();
          if (address) onPick(address);
        }}
      >
        <input
          value={typed}
          spellCheck={false}
          placeholder="localhost:5173"
          aria-label="Address of your app"
          onChange={(e) => setTyped(e.target.value)}
          className="well h-8 min-w-0 flex-1 rounded-ctl px-2.5 font-mono text-[12px] text-fg outline-none placeholder:text-fg-4 focus:shadow-[inset_0_0_0_1px_var(--iris)]"
        />
        <Button type="submit" size="sm" variant="secondary" disabled={!address}>
          Open
        </Button>
      </form>
      <div className="mt-2 flex w-full max-w-[340px] items-center gap-1 text-2xs text-fg-4">
        <span className="flex-1">
          {found === null
            ? "Looking for running apps"
            : found.length > 0
              ? "Running right now"
              : "Nothing is running yet. It shows up here once your dev server starts."}
        </span>
        {!!found?.length && (
          <Button size="icon-sm" aria-label="Look again" onClick={() => setRound((n) => n + 1)}>
            <RotateCw />
          </Button>
        )}
      </div>
      {found?.map((p) => (
        <button
          key={p.address}
          type="button"
          onClick={() => onPick(p.address)}
          className="-mx-2.5 flex w-[calc(100%+20px)] max-w-[360px] items-center rounded-ctl px-2.5 py-1.5 text-left hover:bg-glass"
        >
          <span className="min-w-0 flex-1">
            <span className="block truncate text-ui text-fg">{p.title || "No title"}</span>
            <span className="block truncate font-mono text-2xs text-fg-4">
              {p.address.replace(/^http:\/\/|\/$/g, "")}
              {p.yours && ", from your terminal"}
            </span>
          </span>
        </button>
      ))}
    </div>
  );
}
