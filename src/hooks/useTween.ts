import { useEffect, useRef, useState } from "react";
import { beatTime, cancelBeat, requestBeat } from "@/lib/calm";
import { eased } from "@/lib/ease";

export function useTween(target: number, ms = 900): number {
  const [value, setValue] = useState(target);
  const from = useRef(target);
  const valueRef = useRef(target);
  valueRef.current = value;

  useEffect(() => {
    from.current = valueRef.current;
    if (from.current === target) return;
    let raf = 0;
    const start = beatTime();
    const tick = (now: number) => {
      const passed = now - start;
      setValue(eased(from.current, target, passed / ms));
      if (passed < ms) raf = requestBeat(tick);
    };
    raf = requestBeat(tick);
    return () => cancelBeat(raf);
  }, [target, ms]);

  return value;
}
