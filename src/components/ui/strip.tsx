import { useEffect, useRef, useState } from "react";
import { cn } from "@/lib/cn";

export function Strip({
  active,
  more,
  className,
  children,
  ref: outer,
  ...props
}: Omit<React.ComponentProps<"div">, "ref"> & {
  ref?: React.RefObject<HTMLDivElement | null>;
  active?: string | null;
  more?: React.ReactNode;
}) {
  const own = useRef<HTMLDivElement>(null);
  const box = outer ?? own;
  const [cut, setCut] = useState({ left: false, right: false });

  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const look = () => {
      const left = el.scrollLeft > 1;
      const right = el.scrollLeft + el.clientWidth < el.scrollWidth - 1;
      setCut((c) => (c.left === left && c.right === right ? c : { left, right }));
    };
    const onWheel = (e: WheelEvent) => {
      if (el.scrollWidth <= el.clientWidth || Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
      e.preventDefault();
      el.scrollLeft += e.deltaMode === 1 ? e.deltaY * 24 : e.deltaY;
    };
    look();
    const sizes = new ResizeObserver(look);
    sizes.observe(el);
    const inside = new MutationObserver(() => {
      sizes.disconnect();
      sizes.observe(el);
      for (const child of el.children) sizes.observe(child);
      look();
    });
    inside.observe(el, { childList: true });
    for (const child of el.children) sizes.observe(child);
    el.addEventListener("scroll", look, { passive: true });
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => {
      sizes.disconnect();
      inside.disconnect();
      el.removeEventListener("scroll", look);
      el.removeEventListener("wheel", onWheel);
    };
  }, [box]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: bring the chosen tab into view
  useEffect(() => {
    box.current
      ?.querySelector("[aria-selected=true]")
      ?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [active]);

  const fade =
    cut.left || cut.right
      ? `linear-gradient(90deg, ${cut.left ? "transparent, #000 22px" : "#000"}, ${cut.right ? "#000 calc(100% - 22px), transparent" : "#000"})`
      : undefined;
  return (
    <>
      <div
        ref={box}
        className={cn("no-scrollbar flex min-w-0 flex-1 overflow-x-auto", className)}
        style={{ maskImage: fade }}
        {...props}
      >
        {children}
      </div>
      {(cut.left || cut.right) && more}
    </>
  );
}
