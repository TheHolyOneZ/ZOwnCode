import { useMinute } from "@/hooks/useSeconds";

export function ClockWidget() {
  const now = new Date(useMinute() || Date.now());
  return (
    <div className="@container grid h-full min-h-0 place-items-center overflow-hidden px-3 pb-2 text-center">
      <div>
        <time
          dateTime={now.toISOString()}
          className="block text-[clamp(26px,22cqw,64px)] leading-none font-semibold tracking-[-0.03em] text-ink tabular-nums"
        >
          {now.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })}
        </time>
        <span className="mt-1.5 block text-ui text-fg-3">
          {now.toLocaleDateString([], { weekday: "long", day: "numeric", month: "long" })}
        </span>
      </div>
    </div>
  );
}
