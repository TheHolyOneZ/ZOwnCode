import { Fragment, useState } from "react";

export function Portions<T>({
  items,
  first = 60,
  step = 200,
  children,
}: {
  items: T[];
  first?: number;
  step?: number;
  children: (item: T) => React.ReactNode;
}) {
  const [most, setMost] = useState(first);
  const left = items.length - most;
  return (
    <>
      {items.slice(0, most).map((item, i) => (
        <Fragment key={i}>{children(item)}</Fragment>
      ))}
      {left > 0 && (
        <button
          type="button"
          onClick={() => setMost(most + step)}
          className="flex h-7 items-center rounded-ctl px-1.5 text-2xs text-fg-3 transition-colors hover:bg-glass hover:text-fg"
        >
          Show {Math.min(step, left)} more{left > step && ` of ${left}`}
        </button>
      )}
    </>
  );
}
