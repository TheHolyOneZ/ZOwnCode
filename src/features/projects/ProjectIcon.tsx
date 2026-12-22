import { cn } from "@/lib/cn";
import type { Project } from "@/lib/types";

export const projectColor = (hue: number, alpha = 1) =>
  alpha === 1 ? `oklch(0.74 0.15 ${hue})` : `oklch(0.74 0.15 ${hue} / ${alpha})`;

export function ProjectIcon({
  project,
  size = 16,
  className,
}: {
  project: Pick<Project, "name" | "hue" | "icon">;
  size?: number;
  className?: string;
}) {
  const radius = Math.max(3, Math.round(size * 0.27));
  const box = { width: size, height: size, borderRadius: radius };
  const icon = project.icon;
  if (icon?.startsWith("data:")) {
    return (
      <img
        src={icon}
        alt=""
        draggable={false}
        className={cn("shrink-0 object-cover", className)}
        style={box}
      />
    );
  }
  if (icon) {
    return (
      <span
        aria-hidden
        className={cn("grid shrink-0 place-items-center leading-none", className)}
        style={{
          ...box,
          fontSize: Math.round(size * (size < 24 ? 0.82 : 0.6)),
          background: size < 24 ? undefined : projectColor(project.hue, 0.16),
          boxShadow: size < 24 ? undefined : `inset 0 0 0 1px ${projectColor(project.hue, 0.28)}`,
        }}
      >
        {icon}
      </span>
    );
  }
  return (
    <span
      aria-hidden
      className={cn("grid shrink-0 place-items-center font-bold leading-none", className)}
      style={{
        ...box,
        fontSize: Math.max(8, Math.round(size * 0.48)),
        color: `oklch(var(--tag-l) 0.12 ${project.hue})`,
        background: projectColor(project.hue, 0.24),
      }}
    >
      {[...project.name.trim()][0]?.toUpperCase() ?? "?"}
    </span>
  );
}
