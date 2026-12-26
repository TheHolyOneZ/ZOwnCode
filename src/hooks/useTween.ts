import { useEffect, useRef, useState } from "react";
import { cancelBeat, requestBeat } from "@/lib/calm";

export function useTween(target: number, ms = 900): number {
  const [value, setValue] = useState(target);
  const from = useRef(target);
  const valueRef = useRef(target);
  valueRef.current = value;

  useEffect(() => {
    from.current = valueRef.current;
    if (from.current === target) return;
    let raf = 0;
    const start = performance.now();
    const tick = (now: number) => {
      const t = Math.min(1, (now - start) / ms);
      const eased = 1 - (1 - t) ** 3;
      setValue(from.current + (target - from.current) * eased);
      if (t < 1) raf = requestBeat(tick);
    };
    raf = requestBeat(tick);
    return () => cancelBeat(raf);
  }, [target, ms]);

  return value;
}
