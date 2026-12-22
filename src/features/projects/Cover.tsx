import { useEffect, useMemo, useState } from "react";
import { ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { Project } from "@/lib/types";
import { projectColor } from "./ProjectIcon";

function rng(seed: string) {
  let h = 2166136261;
  for (let i = 0; i < seed.length; i++) h = Math.imul(h ^ seed.charCodeAt(i), 16777619);
  let a = h >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const PERIOD = 1200;

function contours(rand: () => number, count: number, top: number, gap: number) {
  const k1 = 1 + Math.floor(rand() * 2);
  const k2 = k1 + 1 + Math.floor(rand() * 2);
  const p1 = rand() * Math.PI * 2;
  const p2 = rand() * Math.PI * 2;
  const amp = 16 + rand() * 14;
  return Array.from({ length: count }, (_, i) => {
    const a = amp * (0.7 + i * 0.14);
    const shift = i * 0.18;
    let d = "";
    for (let x = 0; x <= PERIOD * 2; x += 16) {
      const t = (x / PERIOD) * Math.PI * 2;
      const y =
        top +
        i * gap +
        a * Math.sin(k1 * t + p1 + shift) +
        a * 0.42 * Math.sin(k2 * t + p2 - shift);
      d += `${x === 0 ? "M" : "L"}${x} ${y.toFixed(1)}`;
    }
    return d;
  });
}

export function GeneratedCover({ project }: { project: Project }) {
  const art = useMemo(() => {
    const rand = rng(project.path);
    return {
      front: contours(rand, 6, 34, 27),
      back: contours(rand, 4, 20, 44),
    };
  }, [project.path]);
  const ink = projectColor(project.hue);

  return (
    <div
      className="absolute inset-0 overflow-hidden"
      style={{ background: `color-mix(in oklab, ${ink} 13%, var(--surface-2))` }}
    >
      {[
        { paths: art.back, opacity: 0.22, duration: "240s", reverse: true },
        { paths: art.front, opacity: 0.55, duration: "160s", reverse: false },
      ].map((layer, i) => (
        <svg
          key={i}
          aria-hidden
          viewBox={`0 0 ${PERIOD * 2} 200`}
          preserveAspectRatio="none"
          className="contour-layer absolute inset-y-0 left-0 h-full w-[200%]"
          style={{
            animation: `contour-slide ${layer.duration} linear infinite${layer.reverse ? " reverse" : ""}`,
          }}
        >
          {layer.paths.map((d, j) => (
            <path
              key={j}
              d={d}
              fill="none"
              stroke={ink}
              strokeOpacity={layer.opacity}
              strokeWidth={1}
              vectorEffect="non-scaling-stroke"
            />
          ))}
        </svg>
      ))}
    </div>
  );
}

const covers = new Map<string, string>();

export function useCoverImage(project: Project): string | null {
  const key = project.coverAt ? `${project.id}:${project.coverAt}` : null;
  const [data, setData] = useState<string | null>(key ? (covers.get(key) ?? null) : null);
  useEffect(() => {
    if (!key) {
      setData(null);
      return;
    }
    const hit = covers.get(key);
    if (hit) {
      setData(hit);
      return;
    }
    if (!inTauri) return;
    let gone = false;
    ipc
      .getProjectCover(project.id)
      .then((d) => {
        if (!d || gone) return;
        covers.set(key, d);
        setData(d);
      })
      .catch(() => {});
    return () => {
      gone = true;
    };
  }, [key, project.id]);
  return data;
}

export function Cover({ project, children }: { project: Project; children?: React.ReactNode }) {
  const image = useCoverImage(project);
  return (
    <div className="group/cover relative h-[132px] overflow-hidden rounded-panel">
      {image ? (
        <img
          src={image}
          alt=""
          draggable={false}
          className="absolute inset-0 size-full animate-[fade-in_400ms_ease-out] object-cover"
        />
      ) : (
        <GeneratedCover project={project} />
      )}
      {children}
    </div>
  );
}
