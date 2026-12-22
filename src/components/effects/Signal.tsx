import { cn } from "@/lib/cn";
import { useActiveChat } from "@/stores/chats";

export function Signal() {
  const status = useActiveChat()?.status;
  if (status !== "running" && status !== "waiting") return null;
  return (
    <div
      aria-hidden
      className="pointer-events-none absolute inset-x-0 top-0 z-20 h-px overflow-hidden"
    >
      <div
        className={cn(
          "h-full",
          status === "waiting"
            ? "bg-amber"
            : "w-2/5 animate-[sweep_2.6s_ease-in-out_infinite] bg-[linear-gradient(90deg,transparent,var(--iris),transparent)]",
        )}
      />
    </div>
  );
}
