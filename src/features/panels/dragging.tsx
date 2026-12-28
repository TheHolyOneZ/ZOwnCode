import { useEffect } from "react";
import { create } from "zustand";
import { moved, type PanelId, type Side, type Target } from "@/lib/arrange";
import { cn } from "@/lib/cn";
import { arrangementOf, useUi } from "@/stores/ui";
import { useMeta } from "./meta";

interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
}

interface Drop {
  to: Target;
  box: Box;
  split: boolean;
}

interface Dragging {
  id: PanelId | null;
  x: number;
  y: number;
  drop: Drop | null;
}

export const useDragging = create<Dragging>()(() => ({ id: null, x: 0, y: 0, drop: null }));

const EDGE = 96;
const START = 6;

const part = (r: DOMRect, from: [number, number], size: [number, number]): Box => ({
  left: r.left + r.width * from[0],
  top: r.top + r.height * from[1],
  width: r.width * size[0],
  height: r.height * size[1],
});

const holds = (r: DOMRect, x: number, y: number) =>
  x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;

function findDrop(id: PanelId, x: number, y: number): Drop | null {
  const a = arrangementOf(useUi.getState());
  for (const el of document.querySelectorAll<HTMLElement>("[data-drop-side]")) {
    const r = el.getBoundingClientRect();
    if (!holds(r, x, y)) continue;
    const side = el.dataset.dropSide as Side;
    return {
      to: { side, after: a[side].groups.length - 1 },
      box: part(r, [0, 0], [1, 1]),
      split: true,
    };
  }
  for (const el of document.querySelectorAll<HTMLElement>("[data-dock-group]")) {
    const r = el.getBoundingClientRect();
    if (!holds(r, x, y)) continue;
    const side = el.dataset.dockSide as Side;
    const group = Number(el.dataset.dockGroup);
    const tabs = a[side].groups[group]?.tabs ?? [];
    const alone = tabs.length === 1 && tabs[0] === id;
    const flat = side === "bottom";
    const at = flat ? (x - r.left) / r.width : (y - r.top) / r.height;
    if (!alone && y - r.top > 44 && (at < 0.26 || at > 0.74)) {
      const first = at < 0.26;
      return {
        to: { side, after: first ? group - 1 : group },
        box: flat
          ? part(r, [first ? 0 : 0.5, 0], [0.5, 1])
          : part(r, [0, first ? 0 : 0.5], [1, 0.5]),
        split: true,
      };
    }
    return { to: { side, group }, box: part(r, [0, 0], [1, 1]), split: false };
  }
  const stage = document.querySelector("[data-stage]")?.getBoundingClientRect();
  if (!stage || !holds(stage, x, y)) return null;
  const near: [Side, number, Box][] = [
    ["left", x - stage.left, part(stage, [0, 0], [0.3, 1])],
    ["right", stage.right - x, part(stage, [0.7, 0], [0.3, 1])],
    ["bottom", stage.bottom - y, part(stage, [0, 0.68], [1, 0.32])],
  ];
  const [side, gap, box] = near.sort((p, q) => p[1] - q[1])[0];
  if (gap > EDGE) return null;
  const { groups, open } = a[side];
  if (groups.length > 0 && !open) return { to: { side, group: 0 }, box, split: false };
  return { to: { side, after: groups.length - 1 }, box, split: true };
}

export function startDrag(e: React.PointerEvent, id: PanelId) {
  if (e.button !== 0) return;
  const from = { x: e.clientX, y: e.clientY };
  let on = false;
  const move = (m: PointerEvent) => {
    if (!on && Math.hypot(m.clientX - from.x, m.clientY - from.y) < START) return;
    on = true;
    useDragging.setState({
      id,
      x: m.clientX,
      y: m.clientY,
      drop: findDrop(id, m.clientX, m.clientY),
    });
  };
  const end = (drop: Drop | null) => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
    window.removeEventListener("pointercancel", stop);
    window.removeEventListener("keydown", key, true);
    if (!on) return;
    useDragging.setState({ id: null, drop: null });
    const quiet = (c: MouseEvent) => {
      c.stopPropagation();
      c.preventDefault();
    };
    window.addEventListener("click", quiet, { capture: true, once: true });
    setTimeout(() => window.removeEventListener("click", quiet, true), 60);
    if (drop) useUi.getState().arrange((a) => moved(a, id, drop.to));
  };
  const up = (u: PointerEvent) => end(on ? findDrop(id, u.clientX, u.clientY) : null);
  const stop = () => end(null);
  const key = (k: KeyboardEvent) => {
    if (k.key !== "Escape" || !on) return;
    k.preventDefault();
    k.stopPropagation();
    end(null);
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
  window.addEventListener("pointercancel", stop);
  window.addEventListener("keydown", key, true);
}

export function DragLayer() {
  const { id, x, y, drop } = useDragging();
  const meta = useMeta();
  useEffect(() => {
    if (!id) return;
    document.body.style.setProperty("cursor", "grabbing", "important");
    return () => void document.body.style.removeProperty("cursor");
  }, [id]);
  if (!id) return null;
  const { label, icon: Icon } = meta(id);
  return (
    <div aria-hidden className="fixed inset-0 z-50 cursor-grabbing">
      {drop && (
        <div
          className={cn(
            "absolute rounded-card bg-iris/14 shadow-[inset_0_0_0_1.5px_var(--iris)] transition-[left,top,width,height] duration-150 ease-[var(--ease-out-quint)]",
          )}
          style={{
            left: drop.box.left + 4,
            top: drop.box.top + 4,
            width: drop.box.width - 8,
            height: drop.box.height - 8,
          }}
        />
      )}
      <div
        className="glass-strong absolute flex h-8 items-center gap-2 rounded-ctl px-2.5 text-ui text-fg"
        style={{ left: x + 12, top: y + 10 }}
      >
        <Icon className="size-3.5 text-iris" strokeWidth={1.9} />
        {label}
      </div>
    </div>
  );
}
