import { useEffect, useState } from "react";
import ShinyText from "@/components/reactbits/ShinyText/ShinyText";
import { resolveColor } from "@/lib/color";

const read = () => ({
  base: resolveColor("var(--fg-3)"),
  shine: resolveColor("var(--iris)"),
});

export function Shimmer({
  text,
  speed = 2,
  className,
}: {
  text: string;
  speed?: number;
  className?: string;
}) {
  const [colors, setColors] = useState(read);
  useEffect(() => {
    const root = document.documentElement;
    const sync = () => {
      const next = read();
      setColors((c) => (c.base === next.base && c.shine === next.shine ? c : next));
    };
    const observer = new MutationObserver(sync);
    observer.observe(root, { attributes: true, attributeFilter: ["data-theme", "style"] });
    sync();
    return () => observer.disconnect();
  }, []);
  if (!colors.base || !colors.shine) return <span className={className}>{text}</span>;
  return (
    <ShinyText
      text={text}
      color={colors.base}
      shineColor={colors.shine}
      speed={speed}
      className={className}
    />
  );
}
