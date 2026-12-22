import { Popover as P } from "radix-ui";
import { cn } from "@/lib/cn";

export const Popover = P.Root;
export const PopoverTrigger = P.Trigger;
export const PopoverClose = P.Close;

const radios = (el: EventTarget & HTMLElement) => [
  ...el.querySelectorAll<HTMLElement>("[role=radio]:not(:disabled)"),
];

function walk(e: React.KeyboardEvent<HTMLElement>) {
  const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
  const list = radios(e.currentTarget);
  if (!step || list.length === 0 || e.target instanceof HTMLInputElement) return;
  e.preventDefault();
  const at = list.indexOf(document.activeElement as HTMLElement);
  list[(at + step + list.length) % list.length].focus();
}

function toChosen(e: Event) {
  const chosen = radios(e.currentTarget as HTMLElement).find(
    (r) => r.getAttribute("aria-checked") === "true",
  );
  if (!chosen) return;
  e.preventDefault();
  chosen.focus();
}

export function PopoverContent({
  className,
  align = "start",
  side = "top",
  sideOffset = 8,
  children,
  ...props
}: React.ComponentProps<typeof P.Content>) {
  return (
    <P.Portal>
      <P.Content
        align={align}
        side={side}
        sideOffset={sideOffset}
        collisionPadding={12}
        onKeyDown={walk}
        onOpenAutoFocus={toChosen}
        className={cn(
          "glass-strong z-50 flex max-h-(--radix-popover-content-available-height) flex-col overflow-y-auto rounded-card p-1.5 text-ui outline-none origin-(--radix-popover-content-transform-origin) data-[state=open]:animate-[pop-in_120ms_var(--ease-out-quint)]",
          className,
        )}
        {...props}
      >
        {children}
      </P.Content>
    </P.Portal>
  );
}
