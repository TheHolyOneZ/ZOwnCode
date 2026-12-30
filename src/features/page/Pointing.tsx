import { ArrowUp, MessageSquarePlus, X } from "lucide-react";
import { type RefObject, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { Tip } from "@/components/ui/tooltip";
import { asAttachment, calledBy, type PageAt, type PointedAt } from "@/lib/pointed";
import { sendPointed } from "./show";

const WIDE = 320;
const GAP = 10;

interface PointingProps {
  items: PointedAt[];
  page: PageAt;
  frame: RefObject<HTMLIFrameElement | null>;
  box: RefObject<HTMLDivElement | null>;
  onClose: () => void;
}

export function Pointing({ items, page, frame, box, onClose }: PointingProps) {
  const [text, setText] = useState("");
  const [spot, setSpot] = useState<{ left: number; top: number } | null>(null);
  const own = useRef<HTMLDivElement>(null);
  const area = useRef<HTMLTextAreaElement>(null);
  const last = items[items.length - 1];

  useLayoutEffect(() => {
    const f = frame.current;
    const b = box.current;
    const h = own.current?.offsetHeight ?? 120;
    if (!f || !b) return;
    const x = f.offsetLeft - b.scrollLeft + last.box[0];
    const y = f.offsetTop + last.box[1];
    const below = y + last.box[3] + GAP;
    const top = below + h <= b.clientHeight - GAP ? below : y - h - GAP;
    setSpot({
      left: Math.max(GAP, Math.min(b.clientWidth - WIDE - GAP, x)),
      top: Math.max(GAP, Math.min(b.clientHeight - h - GAP, top)),
    });
  }, [last, frame, box]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: a new pick takes the cursor back
  useEffect(() => area.current?.focus(), [last]);

  const files = () =>
    items.map((i) => {
      const { name, content } = asAttachment(i, page);
      return { name, content };
    });
  const done = (now: boolean) => {
    const said = text.trim();
    if (now && !said) return;
    onClose();
    void sendPointed(said, files(), now);
  };

  return (
    <div
      ref={own}
      role="dialog"
      aria-label="What should change?"
      className="glass-strong absolute z-10 flex flex-col gap-2 rounded-card p-2.5"
      style={{ width: WIDE, left: spot?.left ?? GAP, top: spot?.top ?? GAP, opacity: spot ? 1 : 0 }}
    >
      <div className="flex items-center gap-2 pl-0.5 text-2xs text-fg-3">
        <span className="min-w-0 flex-1 truncate" title={items.map(calledBy).join(", ")}>
          {items.length > 1 ? `${items.length} things` : calledBy(last)}
        </span>
        <Button size="icon-sm" aria-label="Stop pointing" onClick={onClose}>
          <X />
        </Button>
      </div>
      <textarea
        ref={area}
        value={text}
        rows={2}
        placeholder="What should change?"
        aria-label="What should change?"
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === "Escape") onClose();
          if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault();
            done(true);
          }
        }}
        className="well selectable w-full resize-none rounded-ctl px-2.5 py-2 text-ui text-fg outline-none placeholder:text-fg-4 focus:shadow-[inset_0_0_0_1px_var(--iris)]"
      />
      <div className="flex items-center gap-1.5">
        <span className="min-w-0 flex-1 truncate pl-0.5 text-2xs text-fg-4">
          Shift-click for more
        </span>
        <Tip label="Put it in the message box, to write more there">
          <Button size="sm" aria-label="Put it in the message box" onClick={() => done(false)}>
            <MessageSquarePlus /> Add
          </Button>
        </Tip>
        <Button size="sm" variant="primary" disabled={!text.trim()} onClick={() => done(true)}>
          <ArrowUp /> Send
        </Button>
      </div>
    </div>
  );
}
