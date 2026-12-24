import { Switch as S } from "radix-ui";
import { cn } from "@/lib/cn";

export function Switch({ className, ...props }: React.ComponentProps<typeof S.Root>) {
  return (
    <S.Root
      className={cn(
        "relative inline-flex h-[18px] w-[30px] shrink-0 items-center rounded-full bg-surface-4 inset-ring inset-ring-line-3 transition-[background-color] duration-150 data-[state=checked]:bg-iris data-[state=checked]:inset-ring-transparent",
        className,
      )}
      {...props}
    >
      <S.Thumb className="block size-3.5 translate-x-[2px] rounded-full bg-white shadow-[0_1px_2px_rgb(0_0_0/0.3)] transition-transform duration-150 ease-[var(--ease-out-quint)] data-[state=checked]:translate-x-[14px]" />
    </S.Root>
  );
}
