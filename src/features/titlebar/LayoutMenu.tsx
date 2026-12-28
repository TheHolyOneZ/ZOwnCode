import { LayoutDashboard } from "lucide-react";
import { useState } from "react";
import { Shortcut } from "@/components/ui/kbd";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { modKey } from "@/lib/platform";
import { useUi } from "@/stores/ui";
import { LayoutPicker, layoutName } from "./LayoutPicker";

export function LayoutMenu() {
  const [open, setOpen] = useState(false);
  const layoutId = useUi((s) => s.layoutId);
  useUi((s) => s.ownLayouts);
  const stage = useUi((s) => s.layoutId === "cockpit" && !s.roomy);
  const building = useUi((s) => !!s.building);
  const label = building ? "Building" : layoutName(layoutId);
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <button
          type="button"
          disabled={building}
          aria-label={`Layout: ${label}`}
          className="flex h-7 items-center gap-1.5 rounded-ctl px-2 text-ui text-fg-3 transition-colors hover:bg-glass-2 hover:text-fg data-[state=open]:bg-glass-2 data-[state=open]:text-fg"
        >
          <LayoutDashboard className="size-3.5" strokeWidth={1.8} />
          <span className="max-w-[120px] truncate">{label}</span>
        </button>
      </PopoverTrigger>
      <PopoverContent align="end" side="bottom" className="w-[468px]">
        <div className="flex items-baseline justify-between px-1.5 pt-1 pb-1.5">
          <span className="text-ui font-medium text-fg">Layout</span>
          <span className="flex items-center gap-2 text-2xs text-fg-4">
            Drag any panel's tab to move it
            <Shortcut keys={[modKey, "Shift", "L"]} />
          </span>
        </div>
        <LayoutPicker onBuild={() => setOpen(false)} />
        {stage && (
          <p className="mx-1 mt-1.5 text-2xs leading-relaxed text-fg-3">
            There's no room for the instruments right now. They come back when the window is wider
            or the panels are closed.
          </p>
        )}
      </PopoverContent>
    </Popover>
  );
}
