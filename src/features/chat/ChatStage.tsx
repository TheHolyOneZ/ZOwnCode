import { memo, Suspense, useLayoutEffect, useRef } from "react";
import { lazyView } from "@/lib/lazyView";
import { arrangementOf, useUi } from "@/stores/ui";
import { ChatView } from "./ChatView";

const Cockpit = lazyView(() => import("@/features/cockpit/Cockpit"), "Cockpit");

const COCKPIT_FROM = 1240;

export const ChatStage = memo(function ChatStage() {
  const box = useRef<HTMLDivElement>(null);
  const chosen = useUi((s) => arrangementOf(s).stage);
  const roomy = useUi((s) => s.roomy);
  const layout = chosen === "cockpit" && !roomy ? "focused" : chosen;

  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const measure = () => {
      const fits = el.clientWidth >= COCKPIT_FROM;
      if (useUi.getState().roomy !== fits) useUi.setState({ roomy: fits });
    };
    measure();
    const sizes = new ResizeObserver(measure);
    sizes.observe(el);
    return () => sizes.disconnect();
  }, []);

  return (
    <div ref={box} className="@container relative h-full">
      <div data-layout={layout} className="stage relative h-full">
        <ChatView />
        {layout === "cockpit" && (
          <Suspense fallback={null}>
            <Cockpit />
          </Suspense>
        )}
      </div>
    </div>
  );
});
