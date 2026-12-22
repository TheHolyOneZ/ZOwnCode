import { Dialog as D } from "radix-ui";
import { cn } from "@/lib/cn";

export const Dialog = D.Root;
export const DialogTrigger = D.Trigger;
export const DialogClose = D.Close;
export const DialogTitle = D.Title;
export const DialogDescription = D.Description;

export function DialogContent({
  className,
  children,
  overlayClassName,
  ...props
}: React.ComponentProps<typeof D.Content> & { overlayClassName?: string }) {
  return (
    <D.Portal>
      <D.Overlay
        className={cn(
          "fixed inset-0 z-40 rounded-[var(--radius-window)] bg-[var(--overlay)] data-[state=open]:animate-[fade-in_140ms_ease-out]",
          overlayClassName,
        )}
      />
      <D.Content
        className={cn(
          "glass-strong fixed top-1/2 left-1/2 z-50 -translate-x-1/2 -translate-y-1/2 rounded-panel outline-none data-[state=open]:animate-[dialog-in_160ms_var(--ease-out-quint)]",
          className,
        )}
        {...props}
      >
        {children}
      </D.Content>
    </D.Portal>
  );
}
