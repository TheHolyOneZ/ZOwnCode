import { useRef } from "react";
import { cn } from "@/lib/cn";

const STEP = 24;

export function Handle({
  flat,
  label,
  onStart,
  onDrag,
  onEnd,
  onReset,
  className,
  now,
  min,
  max,
}: {
  flat?: boolean;
  label: string;
  onStart?: () => void;
  onDrag: (moved: number) => void;
  onEnd: (moved: number) => void;
  onReset?: () => void;
  className?: string;
  now?: number;
  min?: number;
  max?: number;
}) {
  const from = useRef<number | null>(null);
  const where = (e: React.PointerEvent) => (flat ? e.clientY : e.clientX);
  const finish = (e: React.PointerEvent, keep: boolean) => {
    if (from.current === null) return;
    const moved = keep ? where(e) - from.current : 0;
    from.current = null;
    delete document.documentElement.dataset.dragging;
    if (moved !== 0) onEnd(moved);
    else onDrag(0);
  };
  return (
    // biome-ignore lint/a11y/useSemanticElements: a line that can be dragged and moved with the arrow keys
    <div
      role="separator"
      aria-orientation={flat ? "horizontal" : "vertical"}
      aria-label={label}
      aria-valuenow={now === undefined ? 50 : Math.round(now)}
      aria-valuemin={min}
      aria-valuemax={max}
      tabIndex={0}
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.preventDefault();
        from.current = where(e);
        e.currentTarget.setPointerCapture(e.pointerId);
        document.documentElement.dataset.dragging = flat ? "row" : "col";
        onStart?.();
      }}
      onPointerMove={(e) => {
        if (from.current !== null) onDrag(where(e) - from.current);
      }}
      onPointerUp={(e) => finish(e, true)}
      onPointerCancel={(e) => finish(e, false)}
      onDoubleClick={onReset}
      onKeyDown={(e) => {
        const way = (flat ? { ArrowUp: -1, ArrowDown: 1 } : { ArrowLeft: -1, ArrowRight: 1 })[
          e.key as never
        ] as number | undefined;
        if (!way) return;
        e.preventDefault();
        onStart?.();
        onEnd(way * STEP);
      }}
      className={cn(
        "group/line absolute z-20 touch-none outline-none",
        flat ? "inset-x-0 h-[9px] cursor-row-resize" : "inset-y-0 w-[9px] cursor-col-resize",
        className,
      )}
    >
      <span
        className={cn(
          "absolute bg-iris opacity-0 group-hover/line:opacity-100 group-focus-visible/line:opacity-100 group-active/line:opacity-100",
          flat ? "inset-x-0 top-1 h-px" : "inset-y-0 left-1 w-px",
        )}
      />
      <span
        className={cn(
          "absolute rounded-[2px] bg-iris opacity-0 group-hover/line:opacity-100 group-focus-visible/line:opacity-100 group-active/line:opacity-100",
          flat
            ? "top-[3px] left-1/2 h-[3px] w-7 -translate-x-1/2"
            : "top-1/2 left-[3px] h-7 w-[3px] -translate-y-1/2",
        )}
      />
    </div>
  );
}

export function Between({
  flat,
  label,
  onShare,
  onReset,
}: {
  flat?: boolean;
  label: string;
  onShare: (ratio: number) => void;
  onReset?: () => void;
}) {
  const line = useRef<HTMLDivElement>(null);
  const start = useRef<{ one: HTMLElement; two: HTMLElement; a: number; sum: number } | null>(null);
  const begin = () => {
    const one = line.current?.previousElementSibling as HTMLElement | null;
    const two = line.current?.nextElementSibling as HTMLElement | null;
    if (!one || !two) return;
    const size = (el: HTMLElement) => (flat ? el.offsetHeight : el.offsetWidth);
    start.current = { one, two, a: size(one), sum: size(one) + size(two) };
  };
  const ratio = (moved: number) => {
    const s = start.current;
    return s ? Math.max(0.1, Math.min(0.9, (s.a + moved) / Math.max(1, s.sum))) : 0.5;
  };
  return (
    <div
      ref={line}
      className={cn("relative z-20 shrink-0 bg-line-2", flat ? "h-px w-full" : "h-full w-px")}
    >
      <Handle
        flat={flat}
        label={label}
        className={flat ? "-top-1" : "-left-1"}
        onStart={begin}
        onDrag={(moved) => {
          const s = start.current;
          if (!s) return;
          const grow =
            Number.parseFloat(s.one.style.flexGrow) + Number.parseFloat(s.two.style.flexGrow);
          const r = ratio(moved);
          s.one.style.flexGrow = String(grow * r);
          s.two.style.flexGrow = String(grow * (1 - r));
        }}
        onEnd={(moved) => onShare(ratio(moved))}
        onReset={onReset}
      />
    </div>
  );
}
