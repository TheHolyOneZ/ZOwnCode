import { Check } from "lucide-react";
import { DropdownMenu as M } from "radix-ui";
import { cn } from "@/lib/cn";

export const Menu = M.Root;
export const MenuTrigger = M.Trigger;
export const MenuRadioGroup = M.RadioGroup;

export function MenuContent({
  className,
  sideOffset = 6,
  align = "start",
  ...props
}: React.ComponentProps<typeof M.Content>) {
  return (
    <M.Portal>
      <M.Content
        sideOffset={sideOffset}
        align={align}
        collisionPadding={12}
        className={cn(
          menuSurface,
          "origin-(--radix-dropdown-menu-content-transform-origin)",
          className,
        )}
        {...props}
      />
    </M.Portal>
  );
}

export const menuSurface =
  "glass-strong z-50 min-w-[200px] rounded-card p-1 text-ui outline-none data-[state=open]:animate-[pop-in_120ms_var(--ease-out-quint)]";

export const itemCls =
  "relative flex h-8 cursor-default select-none items-center gap-2 rounded-[5px] px-2 text-fg-2 outline-none data-[highlighted]:bg-glass-2 data-[highlighted]:text-fg data-[disabled]:opacity-40 [&_svg]:size-4 [&_svg]:text-fg-3";

export function MenuItem({
  className,
  danger,
  ...props
}: React.ComponentProps<typeof M.Item> & { danger?: boolean }) {
  return (
    <M.Item
      className={cn(
        itemCls,
        danger && "text-rose data-[highlighted]:text-rose [&_svg]:text-rose/80",
        className,
      )}
      {...props}
    />
  );
}

export function MenuRadioItem({
  className,
  children,
  ...props
}: React.ComponentProps<typeof M.RadioItem>) {
  return (
    <M.RadioItem className={cn(itemCls, "pr-8", className)} {...props}>
      {children}
      <M.ItemIndicator className="absolute right-2 inline-flex">
        <Check className="text-iris!" />
      </M.ItemIndicator>
    </M.RadioItem>
  );
}

export function MenuCheckboxItem({
  className,
  children,
  ...props
}: React.ComponentProps<typeof M.CheckboxItem>) {
  return (
    <M.CheckboxItem className={cn(itemCls, "h-auto min-h-8 py-1.5 pr-2.5", className)} {...props}>
      <span className="min-w-0 flex-1">{children}</span>
      <span className="grid size-4 shrink-0 place-items-center rounded-[4px] shadow-[inset_0_0_0_1px_var(--line-3)] group-data-[state=checked]:bg-iris">
        <M.ItemIndicator>
          <Check className="size-3 text-iris" strokeWidth={3} />
        </M.ItemIndicator>
      </span>
    </M.CheckboxItem>
  );
}

export function MenuLabel({ className, ...props }: React.ComponentProps<typeof M.Label>) {
  return <M.Label className={cn("px-2 pt-1.5 pb-1 text-2xs text-fg-4", className)} {...props} />;
}

export function MenuSeparator() {
  return <M.Separator className="my-1 h-px bg-line" />;
}
