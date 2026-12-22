import { ChevronRight, type LucideIcon } from "lucide-react";
import { ContextMenu as C, DropdownMenu as D } from "radix-ui";
import { useState } from "react";
import { cn } from "@/lib/cn";
import { itemCls, menuSurface } from "./menu";

export type Action =
  | {
      label: string;
      icon?: LucideIcon;
      leading?: React.ReactNode;
      onSelect: () => void;
      danger?: boolean;
      disabled?: boolean;
      hint?: string;
    }
  | { label: string; icon?: LucideIcon; items: Actions; disabled?: boolean }
  | { label: string; heading: true }
  | "-";
export type Actions = (Action | false | null | undefined | "")[];

function tidy(actions: Actions): Action[] {
  const out: Action[] = [];
  for (const a of actions) {
    if (!a) continue;
    if (a === "-" && (out.length === 0 || out[out.length - 1] === "-")) continue;
    out.push(a);
  }
  while (out[out.length - 1] === "-") out.pop();
  return out;
}

type Kit = typeof D;

function Items({ kit: K, actions }: { kit: Kit; actions: Actions }) {
  return (
    <>
      {tidy(actions).map((a, i) => {
        if (a === "-") return <K.Separator key={`sep-${i}`} className="my-1 h-px bg-line" />;
        if ("heading" in a) {
          return (
            <K.Label key={a.label} className="px-2 pt-1.5 pb-1 text-2xs text-fg-4">
              {a.label}
            </K.Label>
          );
        }
        const Icon = a.icon;
        if ("items" in a) {
          return (
            <K.Sub key={a.label}>
              <K.SubTrigger
                disabled={a.disabled}
                className={cn(
                  itemCls,
                  "pr-1.5 data-[state=open]:bg-glass-2 data-[state=open]:text-fg",
                )}
              >
                {Icon && <Icon />}
                {a.label}
                <ChevronRight className="ml-auto size-3.5!" />
              </K.SubTrigger>
              <K.Portal>
                <K.SubContent
                  sideOffset={6}
                  collisionPadding={12}
                  className={cn(menuSurface, "max-h-[320px] min-w-[180px] overflow-y-auto")}
                >
                  <Items kit={K} actions={a.items} />
                </K.SubContent>
              </K.Portal>
            </K.Sub>
          );
        }
        return (
          <K.Item
            key={a.label}
            disabled={a.disabled}
            onSelect={a.onSelect}
            className={cn(
              itemCls,
              a.danger && "text-rose data-[highlighted]:text-rose [&_svg]:text-rose/80",
            )}
          >
            {a.leading ?? (Icon && <Icon />)}
            <span className="truncate">{a.label}</span>
            {a.hint && <span className="ml-auto pl-4 text-2xs text-fg-4">{a.hint}</span>}
          </K.Item>
        );
      })}
    </>
  );
}

export function DropdownActions({ actions }: { actions: Actions }) {
  return <Items kit={D} actions={actions} />;
}

export function ContextActions({
  actions,
  children,
  disabled,
}: {
  actions: () => Actions;
  children: React.ReactNode;
  disabled?: boolean;
}) {
  const [items, setItems] = useState<Actions>([]);
  const [open, setOpen] = useState(false);
  return (
    <C.Root
      modal={false}
      open={open}
      onOpenChange={(next) => {
        if (!next) return setOpen(false);
        const list = actions();
        if (tidy(list).length === 0) return;
        setItems(list);
        setOpen(true);
      }}
    >
      <C.Trigger asChild disabled={disabled}>
        {children}
      </C.Trigger>
      <C.Portal>
        <C.Content
          collisionPadding={12}
          className={cn(menuSurface, "origin-(--radix-context-menu-content-transform-origin)")}
        >
          <Items kit={C as unknown as Kit} actions={items} />
        </C.Content>
      </C.Portal>
    </C.Root>
  );
}
