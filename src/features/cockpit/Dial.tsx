import { memo } from "react";
import type { MeterTone } from "@/components/ui/meter";
import { cn } from "@/lib/cn";

const C = 130;
const INK: Record<MeterTone, string> = {
  accent: "var(--iris)",
  warn: "var(--amber)",
  bad: "var(--rose)",
};

const ARC = "color-mix(in oklab, var(--ink-strong) 82%, var(--iris))";

const at = (turn: number, r: number): [number, number] => {
  const a = (turn - 0.25) * Math.PI * 2;
  return [C + Math.cos(a) * r, C + Math.sin(a) * r];
};

function Ring({
  r,
  dash,
  seconds,
  back,
  live,
}: {
  r: number;
  dash: string;
  seconds: number;
  back?: boolean;
  live: boolean;
}) {
  return (
    <svg
      aria-hidden
      viewBox="0 0 260 260"
      className="cockpit-spin absolute inset-0 size-full"
      style={{
        animationDuration: `${seconds}s`,
        animationDirection: back ? "reverse" : "normal",
        animationPlayState: live ? "running" : "paused",
      }}
    >
      <circle
        cx={C}
        cy={C}
        r={r}
        fill="none"
        pathLength={360}
        strokeDasharray={dash}
        strokeWidth={1.25}
        className={cn(
          "transition-[stroke] duration-700",
          live ? "stroke-[color-mix(in_oklab,var(--iris)_70%,transparent)]" : "stroke-line-3",
        )}
      />
    </svg>
  );
}

interface DialProps {
  ticks: number;
  lit: number;
  tone?: MeterTone;
  arc?: number;
  arcTone?: MeterTone;
  live?: boolean;
  label: string;
  children: React.ReactNode;
}

export function Dial({ children, label, live = false, ...face }: DialProps) {
  return (
    <div role="img" aria-label={label} className="relative aspect-square w-full">
      <Face {...face} />
      <div
        aria-hidden
        className={cn("cockpit-sweep absolute inset-[17%] rounded-full", !live && "opacity-0")}
        style={{ animationPlayState: live ? "running" : "paused" }}
      />
      <Ring r={87} dash="64 10 6 10 118 14 6 14 98 20" seconds={26} live={live} />
      <Ring r={81} dash="22 8 40 50 8 8 74 60 30 60" seconds={17} back live={live} />
      <div className="absolute inset-0 flex flex-col items-center justify-center">{children}</div>
    </div>
  );
}

const Face = memo(function Face({
  ticks,
  lit,
  tone = "accent",
  arc,
  arcTone = "accent",
}: Pick<DialProps, "ticks" | "lit" | "tone" | "arc" | "arcTone">) {
  const every = ticks / 12;
  return (
    <svg aria-hidden viewBox="0 0 260 260" className="absolute inset-0 size-full">
      {Array.from({ length: ticks }, (_, i) => {
        const on = i < lit;
        const head = on && i === lit - 1 && lit < ticks;
        const [x1, y1] = at(i / ticks, 126);
        const [x2, y2] = at(i / ticks, head ? 106 : i % every === 0 ? 110 : 115);
        return (
          <line
            key={i}
            x1={x1}
            y1={y1}
            x2={x2}
            y2={y2}
            strokeWidth={head ? 3 : 2}
            strokeLinecap="round"
            className="transition-[stroke] duration-500"
            style={{ stroke: head ? "var(--ink-strong)" : on ? INK[tone] : "var(--line-2)" }}
          />
        );
      })}
      {arc !== undefined && (
        <>
          <circle cx={C} cy={C} r={98} fill="none" stroke="var(--line)" strokeWidth={4} />
          <circle
            cx={C}
            cy={C}
            r={98}
            fill="none"
            pathLength={100}
            strokeWidth={4}
            strokeLinecap={arc > 0.02 && arc < 0.98 ? "round" : "butt"}
            strokeDasharray={`${Math.min(1, Math.max(0, arc)) * 100} 100`}
            transform={`rotate(-90 ${C} ${C})`}
            className="transition-[stroke-dasharray] duration-700 ease-[var(--ease-out-quint)]"
            style={{ stroke: arcTone === "accent" ? ARC : INK[arcTone] }}
          />
        </>
      )}
    </svg>
  );
});

export function Shelf() {
  return (
    <div aria-hidden className="mt-3 flex h-2.5 items-end">
      <span className="h-px flex-1 bg-line-2" />
      <svg aria-hidden viewBox="0 0 28 10" className="h-2.5 w-7 shrink-0">
        <path d="M0 9.5H5L14 1L23 9.5H28" fill="none" stroke="var(--line-2)" />
      </svg>
      <span className="h-px flex-1 bg-line-2" />
    </div>
  );
}

export function Key({ kind }: { kind: "ticks" | "arc" }) {
  return (
    <svg aria-hidden viewBox="0 0 14 10" className="h-2.5 w-3.5 shrink-0">
      {kind === "ticks" ? (
        <path d="M1.5 1V9M5 1V9M8.5 1V9M12 1V9" stroke="var(--iris)" strokeWidth={1.75} />
      ) : (
        <path d="M1 5H13" stroke={ARC} strokeWidth={3.5} strokeLinecap="round" />
      )}
    </svg>
  );
}
