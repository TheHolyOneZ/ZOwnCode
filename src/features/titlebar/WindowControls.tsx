import { getCurrentWindow } from "@tauri-apps/api/window";
import { Copy, Minus, Square, X } from "lucide-react";
import { useEffect, useState } from "react";
import { cn } from "@/lib/cn";
import { inTauri, isMac } from "@/lib/platform";

export const Controls = () => (isMac ? null : <WindowControls />);

export function WindowControls() {
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!inTauri) return;
    const win = getCurrentWindow();
    let unlisten: (() => void) | undefined;
    win.isMaximized().then(setMaximized);
    win
      .onResized(() => {
        win.isMaximized().then(setMaximized);
      })
      .then((u) => {
        unlisten = u;
      });
    return () => unlisten?.();
  }, []);

  useEffect(() => {
    document.documentElement.dataset.window = maximized ? "filled" : "floating";
  }, [maximized]);

  const act = (fn: (w: ReturnType<typeof getCurrentWindow>) => Promise<void>) => () => {
    if (inTauri) void fn(getCurrentWindow());
  };

  const btn =
    "grid h-full w-[46px] place-items-center text-fg-3 transition-colors duration-150 hover:bg-glass-2 hover:text-fg [&_svg]:size-[15px]";

  return (
    <div className="flex h-full items-stretch">
      <button
        type="button"
        aria-label="Minimize"
        className={btn}
        onClick={act((w) => w.minimize())}
      >
        <Minus strokeWidth={1.6} />
      </button>
      <button
        type="button"
        aria-label={maximized ? "Restore" : "Maximize"}
        className={btn}
        onClick={act((w) => w.toggleMaximize())}
      >
        {maximized ? (
          <Copy strokeWidth={1.6} className="size-[13px]! -scale-x-100" />
        ) : (
          <Square strokeWidth={1.6} className="size-[12.5px]!" />
        )}
      </button>
      <button
        type="button"
        aria-label="Close"
        className={cn(
          btn,
          "rounded-tr-[calc(var(--radius-window)-1px)] hover:bg-rose/85 hover:text-white",
        )}
        onClick={act((w) => w.close())}
      >
        <X strokeWidth={1.6} />
      </button>
    </div>
  );
}
