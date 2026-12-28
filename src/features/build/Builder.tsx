import { Check, Pencil, Plus, Trash2 } from "lucide-react";
import { useState } from "react";
import { type Actions, ContextActions } from "@/components/ui/actions";
import { Button } from "@/components/ui/button";
import { FIELD } from "@/components/ui/page";
import { Segmented } from "@/components/ui/segmented";
import { startDrag, useDragging } from "@/features/panels/dragging";
import { SIDE_NAME, useMeta } from "@/features/panels/meta";
import { LayoutThumb } from "@/features/titlebar/LayoutThumb";
import { editWidget, makeWidget } from "@/features/widgets/editing";
import {
  type Arrangement,
  type ChatLayout,
  EMPTY,
  emptied,
  isOwn,
  moved,
  PANELS,
  type PanelId,
  PRESETS,
  placeOf,
  removed,
  type Side,
  WIDGETS,
} from "@/lib/arrange";
import { cn } from "@/lib/cn";
import { useArrangement, useUi } from "@/stores/ui";

const MOST_STACKED = 4;

function put(id: PanelId, side: Side) {
  useUi.getState().arrange((a) => {
    const { groups } = a[side];
    const full = groups.length >= MOST_STACKED;
    return moved(
      a,
      id,
      full ? { side, group: groups.length - 1 } : { side, after: groups.length - 1 },
    );
  });
}

export function Builder() {
  const building = useUi((s) => s.building);
  const own = useUi((s) => s.ownWidgets);
  const a = useArrangement();
  const [side, setSide] = useState<Side>("right");
  if (!building) return null;
  const { arrange, nameBuilding, finishBuilding, cancelBuilding } = useUi.getState();
  const full = [a.left, a.right, a.bottom].some((d) => d.groups.length > 0);
  return (
    <div className="absolute inset-0 z-20 grid grid-cols-[44px_minmax(0,1fr)_44px] grid-rows-[minmax(0,1fr)_40px] gap-1.5 bg-(--page) p-1.5">
      <Edge side="left" picked={side} onPick={setSide} />
      <div className="@container min-h-0 overflow-y-auto px-3">
        <div className="mx-auto max-w-[760px] pt-3 pb-8">
          <div className="flex flex-wrap items-center gap-2">
            <input
              value={building.label}
              maxLength={40}
              aria-label="Name of the layout"
              onChange={(e) => nameBuilding(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && finishBuilding()}
              className={cn(FIELD, "h-9 min-w-[160px] flex-1 text-[15px] font-medium")}
            />
            <div className="ml-auto flex gap-2">
              <Button size="lg" onClick={cancelBuilding}>
                Cancel
              </Button>
              <Button size="lg" variant="primary" onClick={finishBuilding}>
                Save layout
              </Button>
            </div>
          </div>
          <p className="mt-3 text-ui leading-relaxed text-fg-3">
            Drag a piece to where you want it, or click it to put it{" "}
            {side === "bottom" ? "below the chat" : `on the ${side}`}. Pieces that are already there
            can be dragged around, and the lines between them set the size.
          </p>
          <Pieces title="Panels" ids={PANELS} arrangement={a} side={side} />
          <Pieces
            title="Widgets"
            ids={[...WIDGETS, ...Object.values(own).map((w) => w.id)]}
            arrangement={a}
            side={side}
          >
            <button
              type="button"
              onClick={() => makeWidget((id) => put(id, side))}
              className="flex min-h-[58px] items-center gap-2.5 rounded-card border border-dashed border-line-3 px-3 text-left text-ui text-fg-2 transition-colors hover:border-iris hover:text-fg"
            >
              <Plus className="size-4 shrink-0 text-iris" strokeWidth={1.8} />
              Make your own
            </button>
          </Pieces>
          <Heading>The chat</Heading>
          <div className="flex flex-wrap items-center gap-3">
            <Segmented<ChatLayout>
              value={a.stage}
              onChange={(stage) => arrange((x) => ({ ...x, stage }))}
              options={[
                { value: "focused", label: "Narrow" },
                { value: "wide", label: "Wide" },
                { value: "cockpit", label: "With gauges" },
              ]}
            />
            <Segmented<"left" | "right">
              value={a.sidebar}
              onChange={(sidebar) => arrange((x) => ({ ...x, sidebar }))}
              options={[
                { value: "left", label: "Chat list left" },
                { value: "right", label: "Chat list right" },
              ]}
            />
          </div>
          <Heading>Start from</Heading>
          <div className="grid grid-cols-3 gap-2 @[560px]:grid-cols-5">
            <Start label="Empty" of={EMPTY} onPick={() => arrange(emptied)} on={!full} />
            {PRESETS.filter((p) => p.id !== "wide" && p.id !== "cockpit" && p.id !== "focused").map(
              (p) => (
                <Start
                  key={p.id}
                  label={p.label}
                  of={p.make()}
                  onPick={() => arrange(() => p.make())}
                />
              ),
            )}
          </div>
        </div>
      </div>
      <Edge side="right" picked={side} onPick={setSide} />
      <div className="col-span-3">
        <Edge side="bottom" picked={side} onPick={setSide} />
      </div>
    </div>
  );
}

function Edge({
  side,
  picked,
  onPick,
}: {
  side: Side;
  picked: Side;
  onPick: (side: Side) => void;
}) {
  const dragging = useDragging((s) => !!s.id);
  const on = picked === side;
  const name = side === "bottom" ? "Below the chat" : `${SIDE_NAME[side]} side`;
  return (
    <button
      type="button"
      data-drop-side={side}
      aria-pressed={on}
      aria-label={`Put clicked pieces here: ${name}`}
      onClick={() => onPick(side)}
      className={cn(
        "grid h-full w-full place-items-center rounded-card border border-dashed text-2xs transition-colors",
        dragging
          ? "border-iris bg-iris/8 text-fg"
          : on
            ? "border-iris text-iris"
            : "border-line-3 text-fg-4 hover:text-fg-2",
      )}
    >
      <span className={cn(side !== "bottom" && "[writing-mode:vertical-rl]")}>{name}</span>
    </button>
  );
}

function Heading({ children }: { children: React.ReactNode }) {
  return <h2 className="mt-7 mb-2.5 text-ui font-medium text-fg">{children}</h2>;
}

function Pieces({
  title,
  ids,
  arrangement,
  side,
  children,
}: {
  title: string;
  ids: PanelId[];
  arrangement: Arrangement;
  side: Side;
  children?: React.ReactNode;
}) {
  return (
    <>
      <Heading>{title}</Heading>
      <div className="grid grid-cols-1 gap-2 @[400px]:grid-cols-2 @[600px]:grid-cols-3">
        {ids.map((id) => (
          <Piece key={id} id={id} at={placeOf(arrangement, id)?.side} side={side} />
        ))}
        {children}
      </div>
    </>
  );
}

function Piece({ id, at, side }: { id: PanelId; at?: Side; side: Side }) {
  const { label, hint, icon: Icon } = useMeta()(id);
  const { arrange, deleteWidget } = useUi.getState();
  const actions: Actions = isOwn(id)
    ? [
        { label: "Edit", icon: Pencil, onSelect: () => editWidget(id) },
        { label: "Delete", icon: Trash2, danger: true, onSelect: () => deleteWidget(id) },
      ]
    : [];
  return (
    <ContextActions actions={() => actions} disabled={!isOwn(id)}>
      <div className="group/p relative">
        <button
          type="button"
          aria-pressed={!!at}
          title={at ? `Click to take it out again (${SIDE_NAME[at]})` : hint}
          onPointerDown={(e) => startDrag(e, id)}
          onClick={() => (at ? arrange((a) => removed(a, id)) : put(id, side))}
          className={cn(
            "flex min-h-[58px] w-full cursor-grab items-start gap-2.5 rounded-card px-3 py-2.5 text-left transition-[background-color,box-shadow]",
            at ? "bg-glass-2 shadow-[inset_0_0_0_1px_var(--iris)]" : "bg-glass hover:bg-glass-2",
          )}
        >
          <Icon
            className={cn("mt-px size-4 shrink-0", at ? "text-iris" : "text-fg-3")}
            strokeWidth={1.7}
          />
          <span className="min-w-0 flex-1">
            <span className="flex items-center gap-1.5 text-ui text-fg">
              <span className="truncate">{label}</span>
              {at && <Check className="size-3 shrink-0 text-iris" strokeWidth={2.4} />}
            </span>
            <span className="line-clamp-2 text-2xs leading-snug text-fg-3">{hint}</span>
          </span>
        </button>
        {isOwn(id) && (
          <button
            type="button"
            aria-label={`Edit ${label}`}
            onClick={() => editWidget(id)}
            className="absolute top-1.5 right-1.5 grid size-6 place-items-center rounded-[5px] text-fg-4 opacity-0 group-focus-within/p:opacity-100 group-hover/p:opacity-100 hover:bg-glass-2 hover:text-fg"
          >
            <Pencil className="size-3.5" strokeWidth={1.8} />
          </button>
        )}
      </div>
    </ContextActions>
  );
}

function Start({
  label,
  of,
  on,
  onPick,
}: {
  label: string;
  of: Arrangement;
  on?: boolean;
  onPick: () => void;
}) {
  return (
    <button
      type="button"
      aria-pressed={on}
      onClick={onPick}
      className="rounded-card p-1 text-left transition-colors hover:bg-glass-2"
    >
      <span
        className={cn(
          "block rounded-ctl p-px",
          on ? "shadow-[0_0_0_1.5px_var(--iris)]" : "shadow-[0_0_0_1px_var(--line-2)]",
        )}
      >
        <LayoutThumb of={of} />
      </span>
      <span className="mt-1 block truncate text-2xs text-fg-2">{label}</span>
    </button>
  );
}
