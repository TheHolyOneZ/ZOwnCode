import { Tooltip as T } from "radix-ui";
import { Shortcut } from "./kbd";

export const TooltipProvider = ({ children }: { children: React.ReactNode }) => (
  <T.Provider delayDuration={450} skipDelayDuration={150}>
    {children}
  </T.Provider>
);

interface TipProps {
  label: React.ReactNode;
  keys?: string[];
  side?: "top" | "bottom" | "left" | "right";
  children: React.ReactNode;
}

export function Tip({ label, keys, side = "bottom", children }: TipProps) {
  return (
    <T.Root>
      <T.Trigger asChild>{children}</T.Trigger>
      <T.Portal>
        <T.Content
          side={side}
          sideOffset={6}
          className="z-50 flex max-w-[320px] items-center gap-2 rounded-ctl bg-float px-2 py-1 text-2xs leading-normal text-fg-2 shadow-pop data-[state=delayed-open]:animate-[fade-in_100ms_ease-out]"
        >
          {label}
          {keys && <Shortcut keys={keys} />}
        </T.Content>
      </T.Portal>
    </T.Root>
  );
}
