import {
  AppWindow,
  ArrowDown,
  ArrowDownToLine,
  ArrowLeft,
  ArrowLeftToLine,
  ArrowRight,
  ArrowRightToLine,
  ArrowUp,
  EyeOff,
  Maximize2,
  Minimize2,
  Pencil,
  Plus,
  SquareSplitVertical,
  X,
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
  isOwn,
  isWide,
  isWidget,
  MIN_BOTTOM,
  MIN_SIDE,
  moved,
  PANELS,
  type PanelId,
  type PanelKind,
  placeOf,
  removed,
  type Side,
  shared,
  shown,
  swapped,
  WIDGETS,
} from "@/lib/arrange";
import { cn } from "@/lib/cn";
import { inTauri, modKey } from "@/lib/platform";
import { arrangementOf, useArrangement, useUi, usualSize, wantsMore } from "@/stores/ui";
import { eject } from "@/stores/windows";
import { editWidget } from "../widgets/editing";
import { startDrag, useDragging } from "./dragging";
import { useMeta } from "./meta";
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
  const meta = useMeta();
  const at = placeOf(a, id);
  const group = at ? a[at.side].groups[at.group] : { tabs: [id], active: id, share: 1 };
  return (
    <section aria-label={meta(id).label} className="relative z-10 flex min-w-0 flex-1 bg-(--panel)">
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
  const meta = useMeta();
  const building = useUi((s) => !!s.building);
  const pick = (id: PanelId) => {
    if (big) useUi.setState({ bigPanel: id });
    useUi.getState().arrange((a) => shown(a, id));
  };
  return (
    <div
      data-dock-group={index}
      data-dock-side={side}
      className="relative flex min-h-0 min-w-0 flex-col"
      style={{ flex: `${group.share} 1 0` }}
    >
      <Head side={side} index={index} group={group} active={active} big={!!big} onPick={pick} />
      <div
        role="tabpanel"
        aria-label={meta(active).label}
        inert={building}
        className={cn(
          "min-h-0 flex-1",
          (active === "changes" || active === "plan") && "overflow-y-auto p-2",
        )}
      >
        <PanelBody key={active} id={active} />
      </div>
      {building && (
        <div
          onPointerDown={(e) => startDrag(e, active)}
          className="absolute inset-0 top-10 z-10 cursor-grab bg-[color-mix(in_oklab,var(--page)_38%,transparent)] shadow-[inset_0_0_0_1px_var(--line-3)]"
        />
      )}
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
    isOwn(id) && { label: "Edit this widget", icon: Pencil, onSelect: () => editWidget(id) },
    { label: "Make it big", icon: Maximize2, onSelect: () => setBigPanel(id) },
    inTauri && {
      label: "Open in its own window",
      icon: AppWindow,
      onSelect: () => void eject(id),
    },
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
  const meta = useMeta();
  const building = useUi((s) => !!s.building);
  const own = useUi((s) => s.ownWidgets);
  const all: PanelId[] = [...PANELS, ...WIDGETS, ...Object.values(own).map((w) => w.id)];
  const others = all.filter((p) => !tabs.includes(p));
  const count = useArrangement()[side].groups.length;
  const slim = !big && !building && tabs.length === 1 && isWidget(tabs[0]);
  const flat = side === "bottom";
  const titleOf = (id: PanelId) => {
    const at = PANELS.indexOf(id as PanelKind);
    const keys = at < 0 ? "" : ` (${modKey}+${at + 1})`;
    return `${meta(id).label}${keys}. Drag it to another place, or out of the window.`;
  };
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
    <div
      className={cn(
        "group/head flex shrink-0 items-stretch pr-1.5",
        slim ? "h-8" : "h-10 border-b border-line",
      )}
    >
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
                title={titleOf(id)}
                onPointerDown={(e) => !big && startDrag(e, id)}
                onClick={() => onPick(id)}
                className={cn(
                  "relative shrink-0 text-ui transition-colors",
                  slim
                    ? "text-fg-3 hover:text-fg"
                    : on
                      ? "text-fg after:absolute after:inset-x-0 after:bottom-0 after:h-[1.5px] after:bg-iris"
                      : "text-fg-3 hover:text-fg",
                  dragged === id && "opacity-40",
                )}
              >
                {meta(id).label}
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
                  className={cn(headButton, !building && quiet)}
                >
                  <Plus className="size-3.5" strokeWidth={1.9} />
                </button>
              </MenuTrigger>
            </Tip>
            <MenuContent align="end" className="max-h-[60vh] w-[280px] overflow-y-auto">
              <MenuLabel>Put here</MenuLabel>
              {others.map((id) => {
                const { label, hint, icon: Icon } = meta(id);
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
        {building && (
          <>
            {index > 0 && (
              <HeadButton
                label={flat ? "Move to the left" : "Move up"}
                icon={flat ? ArrowLeft : ArrowUp}
                onClick={() => useUi.getState().arrange((a) => swapped(a, side, index, -1))}
              />
            )}
            {index < count - 1 && (
              <HeadButton
                label={flat ? "Move to the right" : "Move down"}
                icon={flat ? ArrowRight : ArrowDown}
                onClick={() => useUi.getState().arrange((a) => swapped(a, side, index, 1))}
              />
            )}
            <HeadButton
              label={`Take ${meta(active).label} out`}
              icon={X}
              onClick={() => useUi.getState().arrange((a) => removed(a, active))}
            />
          </>
        )}
        {!building && (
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
        )}
      </div>
    </div>
  );
}

function HeadButton({
  label,
  icon: Icon,
  onClick,
}: {
  label: string;
  icon: typeof X;
  onClick: () => void;
}) {
  return (
    <Tip label={label}>
      <button type="button" aria-label={label} onClick={onClick} className={headButton}>
        <Icon className="size-3.5" strokeWidth={1.9} />
      </button>
    </Tip>
  );
}
