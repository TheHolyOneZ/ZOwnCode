import { Columns3, Gauge, type LucideIcon, RectangleVertical } from "lucide-react";
import { Shortcut } from "@/components/ui/kbd";
import {
  Menu,
  MenuContent,
  MenuLabel,
  MenuRadioGroup,
  MenuRadioItem,
  MenuTrigger,
} from "@/components/ui/menu";
import { modKey } from "@/lib/platform";
import { type ChatLayout, useUi } from "@/stores/ui";

export const LAYOUTS: Record<ChatLayout, { label: string; hint: string; icon: LucideIcon }> = {
  focused: {
    label: "Focused",
    hint: "A narrow column that's easy to read",
    icon: RectangleVertical,
  },
  wide: { label: "Wide", hint: "More room for the chat and the message box", icon: Columns3 },
  cockpit: { label: "Cockpit", hint: "Limits on the left, the run on the right", icon: Gauge },
};

export const LAYOUT_IDS = Object.keys(LAYOUTS) as ChatLayout[];

export function LayoutMenu() {
  const layout = useUi((s) => s.layout);
  const setLayout = useUi((s) => s.setLayout);
  const roomy = useUi((s) => s.roomy);
  const { label, icon: Icon } = LAYOUTS[layout];
  return (
    <Menu>
      <MenuTrigger asChild>
        <button
          type="button"
          aria-label={`Layout: ${label}`}
          className="flex h-7 items-center gap-1.5 rounded-ctl px-2 text-ui text-fg-3 transition-colors hover:bg-glass-2 hover:text-fg data-[state=open]:bg-glass-2 data-[state=open]:text-fg"
        >
          <Icon className="size-3.5" strokeWidth={1.8} />
          {label}
        </button>
      </MenuTrigger>
      <MenuContent align="end" className="w-[290px]">
        <MenuLabel className="flex items-center justify-between">
          Layout
          <Shortcut keys={[modKey, "Shift", "L"]} />
        </MenuLabel>
        <MenuRadioGroup value={layout} onValueChange={(v) => setLayout(v as ChatLayout)}>
          {LAYOUT_IDS.map((id) => (
            <MenuRadioItem key={id} value={id} className="h-auto items-start py-2">
              <div className="flex flex-col gap-0.5">
                <span className="text-fg">{LAYOUTS[id].label}</span>
                <span className="text-2xs text-fg-3">{LAYOUTS[id].hint}</span>
              </div>
            </MenuRadioItem>
          ))}
        </MenuRadioGroup>
        {layout === "cockpit" && !roomy && (
          <p className="mx-1 mt-1 border-t border-line px-1 pt-2 pb-1 text-2xs leading-relaxed text-fg-3">
            There's no room for the instruments right now. They come back when the window is wider
            or the side panels are closed.
          </p>
        )}
      </MenuContent>
    </Menu>
  );
}
