import { lazy, memo, Suspense, useEffect } from "react";
import Noise from "@/components/reactbits/Noise/Noise";
import { usePrefersReducedMotion } from "@/hooks/useReducedMotion";
import { useTween } from "@/hooks/useTween";
import { useWindowState } from "@/hooks/useWindowFocus";
import { PALETTES } from "@/lib/palettes";
import type { RunStatus } from "@/lib/types";
import { useGlobalActivity } from "@/stores/chats";
import { useUi } from "@/stores/ui";

const DarkVeil = lazy(() => import("@/components/reactbits/DarkVeil/DarkVeil"));
const Grainient = lazy(() => import("@/components/reactbits/Grainient/Grainient"));
const SoftAurora = lazy(() => import("@/components/reactbits/SoftAurora/SoftAurora"));

const MOOD: Record<RunStatus, { speed: number; brightness: number; warm: number }> = {
  idle: { speed: 0.34, brightness: 0.8, warm: 0 },
  running: { speed: 0.8, brightness: 1.08, warm: 0 },
  waiting: { speed: 0.42, brightness: 0.92, warm: 1 },
  error: { speed: 0.28, brightness: 0.62, warm: 0 },
};

type Rgb = [number, number, number];

const mixRgb = (a: Rgb, b: Rgb, t: number): Rgb =>
  a.map((v, i) => Math.round(v + (b[i] - v) * t)) as Rgb;
const css = (c: Rgb, alpha = 1) => `rgb(${c[0]} ${c[1]} ${c[2]} / ${alpha})`;

function useAuroraColors(status: RunStatus): [Rgb, Rgb] {
  const palette = PALETTES[useUi((s) => s.colors)] ?? PALETTES.iris;
  const warm = useTween(MOOD[status].warm, 1400);
  const c1 = mixRgb(palette.aurora[0], palette.alert[0], warm);
  const c2 = mixRgb(palette.aurora[1], palette.alert[1], warm);
  const key = `${c1.join(" ")}|${c2.join(" ")}`;
  useEffect(() => {
    const [a, b] = key.split("|");
    const root = document.documentElement.style;
    root.setProperty("--amb-1", a);
    root.setProperty("--amb-2", b);
  }, [key]);
  return [c1, c2];
}

const Shader = memo(function Shader({ status, c1, c2 }: { status: RunStatus; c1: Rgb; c2: Rgb }) {
  const kind = useUi((s) => s.background);
  const { focused, visible } = useWindowState();
  const reduced = usePrefersReducedMotion();
  const mood = MOOD[status];
  const brightness = useTween(mood.brightness, 1200);
  const pace = reduced ? 0.25 : focused ? 1 : 0.6;
  const speed = useTween(visible ? mood.speed * pace : 0, 1500);
  const color2 = css(c2);

  if (kind === "aurora") {
    return (
      <SoftAurora
        className="absolute inset-0"
        speed={speed}
        brightness={brightness}
        color1={css(c1)}
        color2={color2}
        scale={1.0}
        bandHeight={0.84}
        bandSpread={0.55}
        noiseFrequency={1.8}
        noiseAmplitude={1.3}
        octaveDecay={0.15}
        layerOffset={0.8}
        colorSpeed={0.5}
        spectrum={0.06}
        tilt={-5}
        enableMouseInteraction={false}
        clickPulse={false}
        opacity={0.75}
      />
    );
  }
  if (kind === "veil") {
    return (
      <DarkVeil
        className="absolute inset-0"
        color={css(c1)}
        speed={speed}
        brightness={brightness * 1.1}
        paused={!visible}
        mouseInteraction={false}
        grain={0}
        dpr={1}
      />
    );
  }
  if (kind === "grainient") {
    return (
      <Grainient
        className="absolute inset-0"
        colors={["#05050a", css(mixRgb([5, 5, 10], c1, 0.25)), css(c1), color2, "#05050a"]}
        speed={speed * 0.8}
        saturation={0.85}
        contrast={0.9}
        grainAmount={0.034}
        interactive={false}
        clickSwirl={false}
        dpr={1}
        style={{ opacity: brightness }}
      />
    );
  }
  return null;
});

function GrainLayer() {
  const { visible } = useWindowState();
  const reduced = usePrefersReducedMotion();
  if (reduced) return null;
  return (
    <Noise opacity={0.03} fps={visible ? 14 : 0} size={1} contrast={0.35} blendMode="soft-light" />
  );
}

export function BackgroundFx() {
  const effects = useUi((s) => s.effects);
  const status = useGlobalActivity();
  const [c1, c2] = useAuroraColors(status);

  return (
    <div
      aria-hidden
      className="pointer-events-none fixed inset-0 z-0 overflow-hidden rounded-[var(--radius-window)] bg-bg"
    >
      {effects === "full" && (
        <Suspense fallback={null}>
          <Shader status={status} c1={c1} c2={c2} />
        </Suspense>
      )}
      {effects === "reduced" && (
        <div
          className="absolute inset-0"
          style={{
            background: `radial-gradient(60% 50% at 20% 0%, ${css(c1, 0.16)}, transparent 70%), radial-gradient(50% 40% at 85% 10%, ${css(c2, 0.1)}, transparent 70%)`,
          }}
        />
      )}
      {effects === "full" && (
        <div
          className="absolute -bottom-[28%] left-[2%] h-[78%] w-[70%] animate-[drift_46s_ease-in-out_infinite_alternate] rounded-full blur-[30px]"
          style={{
            background: `radial-gradient(closest-side, ${css(c1, 0.2)}, ${css(mixRgb(c1, c2, 0.5), 0.07)} 55%, transparent)`,
            transition: "background 1.4s ease",
          }}
        />
      )}
      <div className="absolute inset-0 bg-[linear-gradient(180deg,transparent_0%,rgb(var(--scrim-rgb)/0.1)_55%,rgb(var(--scrim-rgb)/0.4)_100%)]" />
      {effects === "full" && <GrainLayer />}
    </div>
  );
}
