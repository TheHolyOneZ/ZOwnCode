import { Clapperboard, ImageOff } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { cn } from "@/lib/cn";
import type { MediaKind } from "@/lib/types";
import { useMediaUrl } from "./useMediaUrl";

function useSeen<T extends Element>() {
  const ref = useRef<T>(null);
  const [seen, setSeen] = useState(false);
  useEffect(() => {
    const el = ref.current;
    if (!el || seen) return;
    const watch = new IntersectionObserver(([e]) => e.isIntersecting && setSeen(true), {
      rootMargin: "200px",
    });
    watch.observe(el);
    return () => watch.disconnect();
  }, [seen]);
  return [ref, seen] as const;
}

export function Thumb({
  kind,
  file,
  className,
}: {
  kind: MediaKind;
  file: string;
  className?: string;
}) {
  const [ref, seen] = useSeen<HTMLSpanElement>();
  return (
    <span ref={ref} className={cn("relative block overflow-hidden bg-surface-3", className)}>
      {seen && <Shown kind={kind} file={file} />}
    </span>
  );
}

function Shown({ kind, file }: { kind: MediaKind; file: string }) {
  const { url, error } = useMediaUrl(file);
  const [ready, setReady] = useState(false);
  const look = cn(
    "size-full object-cover transition-opacity duration-300",
    ready ? "opacity-100" : "opacity-0",
  );
  if (error) {
    return (
      <span className="grid size-full place-items-center text-fg-4">
        <ImageOff className="size-4" strokeWidth={1.8} />
      </span>
    );
  }
  if (!url) return null;
  if (kind === "image")
    return <img src={url} alt="" onLoad={() => setReady(true)} className={look} />;
  return (
    <>
      <video
        src={`${url}#t=0.1`}
        muted
        playsInline
        preload="metadata"
        onLoadedData={() => setReady(true)}
        className={look}
      />
      <span className="absolute bottom-1 left-1 grid size-5 place-items-center rounded-[4px] bg-black/55 text-white">
        <Clapperboard className="size-3" strokeWidth={2} />
      </span>
    </>
  );
}
