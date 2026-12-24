import { useEffect, useState } from "react";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { cn } from "@/lib/cn";
import { fromHsv, type Hsv, hsvOf, isHex } from "@/lib/colorMath";
import { FIELD } from "./page";

const part = (n: number) => Math.max(0, Math.min(1, n));

function Pad({
  label,
  at,
  onMove,
  className,
  style,
  children,
}: {
  label: string;
  at: [number, number];
  onMove: (x: number, y: number) => void;
  className: string;
  style: React.CSSProperties;
  children: React.ReactNode;
}) {
  const move = (e: React.PointerEvent) => {
    const r = e.currentTarget.getBoundingClientRect();
    onMove(part((e.clientX - r.left) / r.width), part((e.clientY - r.top) / r.height));
  };
  return (
    <div
      role="slider"
      aria-label={label}
      aria-valuenow={Math.round(at[0] * 100)}
      aria-valuemin={0}
      aria-valuemax={100}
      tabIndex={0}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        move(e);
      }}
      onPointerMove={(e) => e.currentTarget.hasPointerCapture(e.pointerId) && move(e)}
      onKeyDown={(e) => {
        const by = {
          ArrowLeft: [-0.02, 0],
          ArrowRight: [0.02, 0],
          ArrowUp: [0, -0.02],
          ArrowDown: [0, 0.02],
        }[e.key];
        if (!by) return;
        e.preventDefault();
        e.stopPropagation();
        onMove(part(at[0] + by[0]), part(at[1] + by[1]));
      }}
      className={cn("relative touch-none", className)}
      style={style}
    >
      {children}
    </div>
  );
}

export function ColorField({
  value,
  onChange,
  children,
}: {
  value: string;
  onChange: (hex: string) => void;
  children: React.ReactNode;
}) {
  const [hsv, setHsv] = useState<Hsv>(() => hsvOf(value));
  const [text, setText] = useState(value);
  useEffect(() => {
    setText(value);
    setHsv((now) => (fromHsv(now) === value ? now : hsvOf(value)));
  }, [value]);
  const [h, s, v] = hsv;
  const change = (next: Hsv) => {
    setHsv(next);
    onChange(fromHsv(next));
  };
  const knob =
    "pointer-events-none absolute -translate-x-1/2 -translate-y-1/2 border-2 border-white shadow-[0_0_0_1px_rgb(0_0_0/0.5)]";
  return (
    <Popover>
      <PopoverTrigger asChild>{children}</PopoverTrigger>
      <PopoverContent align="end" className="w-[236px] gap-2.5 p-2.5">
        <Pad
          label="Saturation and brightness"
          at={[s, 1 - v]}
          onMove={(x, y) => change([h, x, 1 - y])}
          className="h-[136px] cursor-crosshair rounded-ctl"
          style={{
            background: `linear-gradient(transparent, #000), linear-gradient(90deg, #fff, hsl(${h} 100% 50%))`,
          }}
        >
          <span
            className={cn(knob, "size-3.5 rounded-full")}
            style={{ left: `${s * 100}%`, top: `${(1 - v) * 100}%`, background: value }}
          />
        </Pad>
        <Pad
          label="Hue"
          at={[h / 360, 0.5]}
          onMove={(x) => change([Math.min(359.9, x * 360), s || 0.7, v || 0.9])}
          className="h-3 rounded-[4px]"
          style={{
            background:
              "linear-gradient(90deg,#f00,#ff0 17%,#0f0 33%,#0ff 50%,#00f 67%,#f0f 83%,#f00)",
          }}
        >
          <span
            className={cn(knob, "top-1/2 h-[18px] w-2 rounded-[3px]")}
            style={{ left: `${(h / 360) * 100}%`, background: `hsl(${h} 100% 50%)` }}
          />
        </Pad>
        <div className="flex items-center gap-2">
          <span className="size-7 shrink-0 rounded-ctl" style={{ background: value }} />
          <input
            value={text}
            spellCheck={false}
            aria-label="Color as hex"
            onChange={(e) => {
              setText(e.target.value);
              const hex = e.target.value.startsWith("#") ? e.target.value : `#${e.target.value}`;
              if (isHex(hex)) onChange(hex.toLowerCase());
            }}
            onBlur={() => setText(value)}
            className={cn(FIELD, "h-7 min-w-0 flex-1 font-mono text-[12px]")}
          />
        </div>
      </PopoverContent>
    </Popover>
  );
}
