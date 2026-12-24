import {
  ArrowDownToLine,
  ArrowLeftToLine,
  ArrowRightToLine,
  EyeOff,
  Maximize2,
  Minimize2,
  Plus,
  SquareSplitVertical,
} from "lucide-react";
import { Fragment, useRef } from "react";
import { type Actions, ContextActions } from "@/components/ui/actions";
import { Between, Handle } from "@/components/ui/handle";
import { Menu, MenuContent, MenuItem, MenuLabel, MenuTrigger } from "@/components/ui/menu";
import { Strip } from "@/components/ui/strip";
import { Tip } from "@/components/ui/tooltip";
import {
  type Arrangement,
  type Group,
  isWide,
  MIN_BOTTOM,
  MIN_SIDE,
  moved,
  PANELS,
  type PanelId,
  placeOf,
  removed,
  type Side,
  shared,
  shown,
} from "@/lib/arrange";
import { cn } from "@/lib/cn";
import { modKey } from "@/lib/platform";
import { arrangementOf, useArrangement, useUi, usualSize, wantsMore } from "@/stores/ui";
import { startDrag, useDragging } from "./dragging";
import { PANEL } from "./meta";
import { PanelBody } from "./PanelBody";

export function Dock({ side, size, max }: { side: Side; size: number; max: number }) {
  const dock = useArrangement()[side];
  const wide = useUi(
    (s) => side !== "bottom" && isWide(arrangementOf(s)[side], wantsMore(s.reading)),
  );
  const box = useRef<HTMLElement>(null);
  const flat = side === "bottom";
  const measure = flat ? "height" : "width";
  const least = flat ? MIN_BOTTOM : MIN_SIDE;
  const grow = side === "left" ? 1 : -1;
  const sizeAfter = (moved: number) =>
    Math.round(Math.max(least, Math.min(Math.max(least, max), size + moved * grow)));
  return (
    <aside
      ref={box}
      aria-label={{ left: "Left panels", right: "Right panels", bottom: "Panels below" }[side]}
      className={cn(
        "relative z-10 flex shrink-0 bg-(--panel)",
        flat ? "flex-row border-t border-line" : "flex-col",
        side === "left" && "border-r border-line",
        side === "right" && "border-l border-line",
      )}
      style={{ [measure]: size }}
    >
      <Handle
        flat={flat}
        label="Size of these panels"
        now={size}
        min={least}
        max={max}
        className={flat ? "-top-[4.5px]" : side === "left" ? "-right-[4.5px]" : "-left-[4.5px]"}
        onDrag={(moved) => {
          if (box.current) box.current.style[measure] = `${sizeAfter(moved)}px`;
        }}
        onEnd={(moved) => useUi.getState().setDockSize(side, sizeAfter(moved), wide)}
        onReset={() => useUi.getState().setDockSize(side, usualSize(side, wide), wide)}
      />
      {dock.groups.map((g, i) => (
        <Fragment key={i}>
          {i > 0 && (
            <Between
              flat={!flat}
              label="Border between two panels"
              onShare={(ratio) => useUi.getState().arrange((a) => shared(a, side, i - 1, ratio))}
              onReset={() => useUi.getState().arrange((a) => shared(a, side, i - 1, 0.5))}
            />
          )}
          <GroupView side={side} index={i} group={g} />
        </Fragment>
      ))}
    </aside>
  );
}

export function BigPanel({ id }: { id: PanelId }) {
  const a = useArrangement();
  const at = placeOf(a, id);
  const group = at ? a[at.side].groups[at.group] : { tabs: [id], active: id, share: 1 };
  return (
    <section
      aria-label={PANEL[id].label}
      className="relative z-10 flex min-w-0 flex-1 bg-(--panel)"
    >
      <GroupView side={at?.side ?? "right"} index={at?.group ?? 0} group={group} big={id} />
    </section>
  );
}

function GroupView({
  side,
  index,
  group,
  big,
}: {
  side: Side;
  index: number;
  group: Group;
  big?: PanelId;
}) {
  const active = big ?? group.active;
  const pick = (id: PanelId) => {
    if (big) useUi.setState({ bigPanel: id });
    useUi.getState().arrange((a) => shown(a, id));
  };
  return (
    <div
      data-dock-group={index}
      data-dock-side={side}
      className="flex min-h-0 min-w-0 flex-col"
      style={{ flex: `${group.share} 1 0` }}
    >
      <Head side={side} index={index} group={group} active={active} big={!!big} onPick={pick} />
      <div
        role="tabpanel"
        aria-label={PANEL[active].label}
        className={cn(
          "min-h-0 flex-1",
          (active === "changes" || active === "plan") && "overflow-y-auto p-2",
        )}
      >
        <PanelBody key={active} id={active} />
      </div>
    </div>
  );
}

function menuFor(a: Arrangement, id: PanelId): Actions {
  const { arrange, setBigPanel } = useUi.getState();
  const at = placeOf(a, id);
  const alone = !!at && a[at.side].groups[at.group].tabs.length === 1;
  const only = alone && !!at && a[at.side].groups.length === 1;
  const to = (side: Side, label: string, icon: typeof ArrowLeftToLine) =>
    !(at?.side === side && only) && {
      label,
      icon,
      onSelect: () => arrange((x) => moved(x, id, { side, after: x[side].groups.length - 1 })),
    };
  return [
    to("left", "Move to the left", ArrowLeftToLine),
    to("right", "Move to the right", ArrowRightToLine),
    to("bottom", "Move below", ArrowDownToLine),
    !alone &&
      at && {
        label: "Split from these tabs",
        icon: SquareSplitVertical,
        onSelect: () => arrange((x) => moved(x, id, { side: at.side, after: at.group })),
      },
    "-",
    { label: "Make it big", icon: Maximize2, onSelect: () => setBigPanel(id) },
    { label: "Close", icon: EyeOff, onSelect: () => arrange((x) => removed(x, id)) },
  ];
}

const headButton =
  "grid size-6 shrink-0 place-items-center rounded-[5px] text-fg-4 transition-[color,background-color,opacity] hover:bg-glass-2 hover:text-fg data-[state=open]:bg-glass-2 data-[state=open]:text-fg data-[state=open]:opacity-100";

function Head({
  side,
  index,
  group,
  active,
  big,
  onPick,
}: {
  side: Side;
  index: number;
  group: Group;
  active: PanelId;
  big: boolean;
  onPick: (id: PanelId) => void;
}) {
  const list = useRef<HTMLDivElement>(null);
  const dragged = useDragging((s) => s.id);
  const { tabs } = group;
  const others = PANELS.filter((p) => !tabs.includes(p));
  const walk = (e: React.KeyboardEvent) => {
    const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
    if (!step) return;
    e.preventDefault();
    const at = (tabs.indexOf(active) + step + tabs.length) % tabs.length;
    onPick(tabs[at]);
    list.current?.querySelectorAll<HTMLElement>("[role=tab]")[at]?.focus();
  };
  const quiet =
    "opacity-0 group-hover/head:opacity-100 group-focus-within/head:opacity-100 focus-visible:opacity-100";
  return (
    <div className="group/head flex h-10 shrink-0 items-stretch border-b border-line pr-1.5">
      <Strip
        ref={list}
        active={active}
        role="tablist"
        aria-label="Panels"
        onKeyDown={walk}
        className="items-stretch gap-4 px-3.5"
      >
        {tabs.map((id) => {
          const on = id === active;
          return (
            <ContextActions key={id} actions={() => menuFor(arrangementOf(useUi.getState()), id)}>
              <button
                type="button"
                role="tab"
                aria-selected={on}
                tabIndex={on ? 0 : -1}
                title={`${PANEL[id].label} (${modKey}+${PANELS.indexOf(id) + 1}). Drag it to another place.`}
                onPointerDown={(e) => !big && startDrag(e, id)}
                onClick={() => onPick(id)}
                className={cn(
                  "relative shrink-0 text-ui transition-colors",
                  on
                    ? "text-fg after:absolute after:inset-x-0 after:bottom-0 after:h-[1.5px] after:bg-iris"
                    : "text-fg-3 hover:text-fg",
                  dragged === id && "opacity-40",
                )}
              >
                {PANEL[id].label}
              </button>
            </ContextActions>
          );
        })}
      </Strip>
      <div className="flex shrink-0 items-center gap-0.5">
        {!big && others.length > 0 && (
          <Menu>
            <Tip label="Put another panel here">
              <MenuTrigger asChild>
                <button
                  type="button"
                  aria-label="Put another panel here"
                  className={cn(headButton, quiet)}
                >
                  <Plus className="size-3.5" strokeWidth={1.9} />
                </button>
              </MenuTrigger>
            </Tip>
            <MenuContent align="end" className="w-[250px]">
              <MenuLabel>Put here</MenuLabel>
              {others.map((id) => {
                const { label, hint, icon: Icon } = PANEL[id];
                return (
                  <MenuItem
                    key={id}
                    onSelect={() =>
                      useUi.getState().arrange((a) => moved(a, id, { side, group: index }))
                    }
                  >
                    <Icon strokeWidth={1.7} />
                    <span className="text-fg">{label}</span>
                    <span className="ml-auto truncate pl-3 text-2xs text-fg-4">{hint}</span>
                  </MenuItem>
                );
              })}
            </MenuContent>
          </Menu>
        )}
        <Tip label={big ? "Back to its place" : "Make it big"} keys={big ? ["Esc"] : undefined}>
          <button
            type="button"
            aria-label={big ? "Back to its place" : "Make it big"}
            aria-pressed={big}
            onClick={() => useUi.getState().setBigPanel(big ? null : active)}
            className={cn(headButton, !big && quiet)}
          >
            {big ? (
              <Minimize2 className="size-3.5" strokeWidth={1.9} />
            ) : (
              <Maximize2 className="size-3.5" strokeWidth={1.9} />
            )}
          </button>
        </Tip>
      </div>
    </div>
  );
}
