import type { LucideIcon } from "lucide-react";

export function LoadingRows() {
  return (
    <div className="flex flex-col gap-2 p-2">
      {[70, 55, 80].map((w) => (
        <div
          key={w}
          className="h-3.5 animate-pulse rounded-[4px] bg-glass-2"
          style={{ width: `${w}%` }}
        />
      ))}
    </div>
  );
}

export function Placeholder({
  icon: Icon,
  text,
  children,
}: {
  icon: LucideIcon;
  text: string;
  children?: React.ReactNode;
}) {
  return (
    <div className="flex flex-col items-start gap-2.5 px-2 pt-2">
      <Icon className="size-4 text-fg-4" strokeWidth={1.7} />
      <p className="max-w-[300px] text-ui text-fg-3">{text}</p>
      {children}
    </div>
  );
}
