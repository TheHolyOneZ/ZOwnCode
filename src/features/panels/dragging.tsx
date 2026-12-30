import { AppWindow, type LucideIcon } from "lucide-react";
import { useEffect } from "react";
import { create } from "zustand";
import { moved, type PanelId, type Side, type Target } from "@/lib/arrange";
import { cn } from "@/lib/cn";
import { inTauri } from "@/lib/platform";
import { arrangementOf, useUi } from "@/stores/ui";
import { type At, eject } from "@/stores/windows";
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

export interface Pulled {
  label: string;
  icon: LucideIcon;
  over: string | null;
}

interface Dragging {
  id: PanelId | null;
  pulled: Pulled | null;
  out: boolean;
  x: number;
  y: number;
  drop: Drop | null;
}

export const useDragging = create<Dragging>()(() => ({
  id: null,
  pulled: null,
  out: false,
  x: 0,
  y: 0,
  drop: null,
}));

const AWAY = 6;
const isOut = (e: PointerEvent) =>
  inTauri &&
  (e.clientX < -AWAY ||
    e.clientY < -AWAY ||
    e.clientX > window.innerWidth + AWAY ||
    e.clientY > window.innerHeight + AWAY);
const onScreen = (e: PointerEvent): At => ({ x: e.screenX, y: e.screenY });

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

function follow(
  e: React.PointerEvent,
  onMove: (m: PointerEvent, out: boolean) => void,
  onDrop: (u: PointerEvent, out: boolean) => void,
) {
  if (e.button !== 0) return;
  const from = { x: e.clientX, y: e.clientY };
  let on = false;
  const move = (m: PointerEvent) => {
    if (!on && Math.hypot(m.clientX - from.x, m.clientY - from.y) < START) return;
    on = true;
    onMove(m, isOut(m));
  };
  const end = (u: PointerEvent | null) => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
    window.removeEventListener("pointercancel", stop);
    window.removeEventListener("keydown", key, true);
    if (!on) return;
    useDragging.setState({ id: null, pulled: null, out: false, drop: null });
    const quiet = (c: MouseEvent) => {
      c.stopPropagation();
      c.preventDefault();
    };
    window.addEventListener("click", quiet, { capture: true, once: true });
    setTimeout(() => window.removeEventListener("click", quiet, true), 60);
    if (u) onDrop(u, isOut(u));
  };
  const up = (u: PointerEvent) => end(u);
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

export function startDrag(e: React.PointerEvent, id: PanelId) {
  follow(
    e,
    (m, out) =>
      useDragging.setState({
        id,
        out,
        x: m.clientX,
        y: m.clientY,
        drop: out ? null : findDrop(id, m.clientX, m.clientY),
      }),
    (u, out) => {
      if (out && !useUi.getState().building) return void eject(id, onScreen(u));
      const drop = findDrop(id, u.clientX, u.clientY);
      if (drop) useUi.getState().arrange((a) => moved(a, id, drop.to));
    },
  );
}

export function startPull(
  e: React.PointerEvent,
  what: { label: string; icon: LucideIcon },
  go: { out: (at: At) => void; onto?: (project: string) => void },
) {
  const under = (m: PointerEvent) =>
    (go.onto &&
      (document.elementFromPoint(m.clientX, m.clientY) as HTMLElement | null)?.closest<HTMLElement>(
        "[data-onto-project]",
      )?.dataset.ontoProject) ||
    null;
  follow(
    e,
    (m, out) =>
      useDragging.setState({
        pulled: { ...what, over: out ? null : under(m) },
        out,
        x: m.clientX,
        y: m.clientY,
      }),
    (u, out) => {
      if (out) return go.out(onScreen(u));
      const project = under(u);
      if (project) go.onto?.(project);
    },
  );
}

export function DragLayer() {
  const { id, pulled, out, x, y, drop } = useDragging();
  const meta = useMeta();
  useEffect(() => {
    if (!id && !pulled) return;
    document.body.style.setProperty("cursor", "grabbing", "important");
    return () => void document.body.style.removeProperty("cursor");
  }, [id, pulled]);
  const shown = id ? meta(id) : pulled;
  if (!shown) return null;
  const { label, icon: Icon } = shown;
  return (
    <div
      aria-hidden
      className={cn("fixed inset-0 z-50 cursor-grabbing", !id && "pointer-events-none")}
    >
      {out && (
        <div className="absolute inset-0 grid place-items-center rounded-(--radius-window) bg-[color-mix(in_oklab,var(--page)_40%,transparent)] shadow-[inset_0_0_0_2px_var(--iris)]">
          <p className="glass-strong flex h-10 items-center gap-2.5 rounded-panel px-4 text-chat text-fg">
            <AppWindow className="size-4 text-iris" strokeWidth={1.8} />
            Let go to open {label} in its own window
          </p>
        </div>
      )}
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
