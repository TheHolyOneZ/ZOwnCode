import { Check, ChevronDown } from "lucide-react";
import { DropdownMenu as M } from "radix-ui";
import { cn } from "@/lib/cn";
import { itemCls, menuSurface } from "./menu";
import { FIELD } from "./page";

export interface Option {
  value: string;
  label: string;
  mark?: React.ReactNode;
  style?: React.CSSProperties;
}

export interface Options {
  title?: string;
  options: Option[];
}

const showChosen = (el: HTMLDivElement | null) =>
  el?.querySelector("[data-state=checked]")?.scrollIntoView({ block: "center" });

export function Select({
  value,
  onChange,
  groups,
  label,
  className,
}: {
  value: string;
  onChange: (value: string) => void;
  groups: Options[];
  label: string;
  className?: string;
}) {
  const chosen = groups.flatMap((g) => g.options).find((o) => o.value === value);
  return (
    <M.Root modal={false}>
      <M.Trigger asChild>
        <button
          type="button"
          aria-label={`${label}: ${chosen?.label ?? value}`}
          className={cn(
            FIELD,
            "flex h-8 w-[210px] shrink-0 items-center gap-2 pr-2 text-left data-[state=open]:shadow-[inset_0_0_0_1px_var(--iris)]",
            className,
          )}
        >
          {chosen?.mark}
          <span className="min-w-0 flex-1 truncate" style={chosen?.style}>
            {chosen?.label ?? value}
          </span>
          <ChevronDown className="size-3.5 shrink-0 text-fg-4" strokeWidth={2} />
        </button>
      </M.Trigger>
      <M.Portal>
        <M.Content
          ref={showChosen}
          align="end"
          sideOffset={5}
          collisionPadding={12}
          className={cn(
            menuSurface,
            "max-h-[min(380px,var(--radix-dropdown-menu-content-available-height))] min-w-(--radix-dropdown-menu-trigger-width) overflow-y-auto",
          )}
        >
          <M.RadioGroup value={value} onValueChange={onChange}>
            {groups.map((g, i) => (
              <div key={g.title ?? i}>
                {g.title && (
                  <M.Label className="px-2 pt-2 pb-1 text-2xs text-fg-4">{g.title}</M.Label>
                )}
                {g.options.map((o) => (
                  <M.RadioItem key={o.value} value={o.value} className={cn(itemCls, "pr-8")}>
                    {o.mark}
                    <span className="truncate" style={o.style}>
                      {o.label}
                    </span>
                    <M.ItemIndicator className="absolute right-2 inline-flex">
                      <Check className="text-iris!" />
                    </M.ItemIndicator>
                  </M.RadioItem>
                ))}
              </div>
            ))}
          </M.RadioGroup>
        </M.Content>
      </M.Portal>
    </M.Root>
  );
}
