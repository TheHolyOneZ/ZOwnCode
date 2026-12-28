import { ArrowUp } from "lucide-react";
import { type RefObject, useEffect, useState } from "react";
import { Tip } from "@/components/ui/tooltip";

const HEIGHT = 36;
const LOOK_MS = 90;

export const SHOW_ASK = "zown:show-ask";

const hiddenAsk = (el: HTMLElement) =>
  el.querySelector<HTMLElement>("[data-hidden-ask]") ?? undefined;

function bringBack(el: HTMLElement, id: string) {
  window.dispatchEvent(new CustomEvent(SHOW_ASK, { detail: id }));
  return el.querySelector<HTMLElement>(`[data-ask="${id}"]`);
}

export function toEnd(el: HTMLElement | null) {
  el?.scrollTo({ top: el.scrollHeight });
}

const asks = (el: HTMLElement) =>
  [...el.querySelectorAll<HTMLElement>("[data-ask]")].filter((ask) => ask.offsetHeight > 0);

export const leaveEnd = () => window.dispatchEvent(new Event("zown:jump"));

function toAsk(el: HTMLElement, ask: HTMLElement) {
  leaveEnd();
  const top = ask.getBoundingClientRect().top - el.getBoundingClientRect().top;
  el.scrollTo({ top: el.scrollTop + top - 16 });
}

export function RequestBar({ scroller }: { scroller: RefObject<HTMLElement | null> }) {
  const [above, setAbove] = useState<{ id: string; text: string } | null>(null);

  useEffect(() => {
    const el = scroller.current;
    if (!el) return;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const look = () => {
      timer = undefined;
      const edge = el.getBoundingClientRect().top;
      const hidden = hiddenAsk(el);
      let found = hidden;
      for (const ask of asks(el)) {
        const box = ask.getBoundingClientRect();
        if (box.bottom < edge + 8) found = ask;
        else {
          if (box.top < edge + HEIGHT + 8) found = undefined;
          break;
        }
      }
      setAbove((now) => {
        if (!found) return null;
        const id = found.dataset.ask ?? found.dataset.hiddenAsk ?? "";
        if (now?.id === id) return now;
        if (found === hidden) return { id, text: found.dataset.hiddenWords ?? "" };
        const words = found.querySelector("[data-words]") ?? found;
        return { id, text: (words.textContent ?? "").slice(0, 240) };
      });
    };
    const soon = () => {
      timer ??= setTimeout(look, LOOK_MS);
    };
    const onKey = (e: KeyboardEvent) => {
      if (!e.altKey || e.ctrlKey || e.metaKey) return;
      if (e.key === "End") {
        e.preventDefault();
        toEnd(el);
        return;
      }
      if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
      e.preventDefault();
      const edge = el.getBoundingClientRect().top + 16;
      const list = asks(el);
      const earlier = hiddenAsk(el)?.dataset.hiddenAsk;
      const next =
        e.key === "ArrowUp"
          ? (list.findLast((a) => a.getBoundingClientRect().top < edge - 2) ??
            (earlier ? bringBack(el, earlier) : null))
          : list.find((a) => a.getBoundingClientRect().top > edge + 2);
      if (next) toAsk(el, next);
      else if (e.key === "ArrowDown") toEnd(el);
    };
    look();
    const sizes = new ResizeObserver(soon);
    if (el.firstElementChild) sizes.observe(el.firstElementChild);
    el.addEventListener("scroll", soon, { passive: true });
    window.addEventListener("keydown", onKey);
    return () => {
      clearTimeout(timer);
      sizes.disconnect();
      el.removeEventListener("scroll", soon);
      window.removeEventListener("keydown", onKey);
    };
  }, [scroller]);

  const shown = above !== null;
  useEffect(() => {
    const el = scroller.current;
    el?.toggleAttribute("data-barred", shown);
    return () => el?.removeAttribute("data-barred");
  }, [scroller, shown]);

  if (!above) return null;
  return (
    <div className="absolute inset-x-0 top-0 z-10 border-b border-line bg-(--page)">
      <Tip label="Go to this message" keys={["Alt", "↑"]}>
        <button
          type="button"
          onClick={() => {
            const el = scroller.current;
            if (!el) return;
            const ask =
              el.querySelector<HTMLElement>(`[data-ask="${above.id}"]`) ?? bringBack(el, above.id);
            if (ask) toAsk(el, ask);
          }}
          className="group/ask mx-auto flex h-9 w-full max-w-(--col) items-center gap-2 px-10 text-left text-ui text-fg-2 hover:text-fg"
        >
          <span className="min-w-0 flex-1 truncate">{above.text}</span>
          <ArrowUp className="size-3.5 shrink-0 text-fg-4 opacity-0 group-hover/ask:opacity-100" />
        </button>
      </Tip>
    </div>
  );
}
