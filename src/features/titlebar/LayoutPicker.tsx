import {
  Check,
  FlipHorizontal2,
  Hammer,
  MoreHorizontal,
  Pencil,
  Plus,
  RotateCcw,
  Trash2,
} from "lucide-react";
import { useState } from "react";
import { type Actions, ContextActions, DropdownActions } from "@/components/ui/actions";
import { Button } from "@/components/ui/button";
import { Menu, MenuContent, MenuTrigger } from "@/components/ui/menu";
import { FIELD } from "@/components/ui/page";
import { mirrored, PRESETS } from "@/lib/arrange";
import { cn } from "@/lib/cn";
import { arrangementOf, useArrangement, useUi } from "@/stores/ui";
import { LayoutThumb } from "./LayoutThumb";

export function layoutName(id: string): string {
  const own = useUi.getState().ownLayouts.find((l) => l.id === id);
  return own?.label ?? PRESETS.find((p) => p.id === id)?.label ?? "Layout";
}

export function LayoutPicker({
  onPicked,
  onBuild,
  wide,
}: {
  onPicked?: () => void;
  onBuild?: () => void;
  wide?: boolean;
}) {
  const layoutId = useUi((s) => s.layoutId);
  const layouts = useUi((s) => s.layouts);
  const own = useUi((s) => s.ownLayouts);
  const { setLayout, deleteLayout } = useUi.getState();
  const [renaming, setRenaming] = useState<string | null>(null);
  const pick = (id: string) => {
    setLayout(id);
    onPicked?.();
  };
  const all = [
    ...PRESETS.map((p) => ({ id: p.id, label: p.label, hint: p.hint, own: false })),
    ...own.map((l) => ({ ...l, hint: "Your own layout", own: true })),
  ];
  return (
    <div className="flex flex-col gap-2">
      <div
        role="radiogroup"
        aria-label="Layout"
        className={cn("grid gap-1", wide ? "-mx-1.5 grid-cols-4" : "grid-cols-3")}
      >
        {all.map((l) => {
          const on = l.id === layoutId;
          const actions: Actions = l.own
            ? [
                {
                  label: "Change",
                  icon: Hammer,
                  onSelect: () => {
                    useUi.getState().startBuilding({ id: l.id });
                    onBuild?.();
                  },
                },
                { label: "Rename", icon: Pencil, onSelect: () => setRenaming(l.id) },
                {
                  label: "Delete",
                  icon: Trash2,
                  danger: true,
                  onSelect: () => deleteLayout(l.id),
                },
              ]
            : [];
          return (
            <ContextActions key={l.id} actions={() => actions} disabled={!l.own}>
              <div className="group/l relative">
                {/* biome-ignore lint/a11y/useSemanticElements: pictures styled as a radio group */}
                <button
                  type="button"
                  role="radio"
                  aria-checked={on}
                  aria-label={l.label}
                  title={l.hint}
                  onClick={() => pick(l.id)}
                  className="block w-full rounded-card p-1.5 text-left transition-colors hover:bg-glass-2 focus-visible:bg-glass-2 focus-visible:outline-none"
                >
                  <span
                    className={cn(
                      "block rounded-ctl p-px transition-shadow",
                      on ? "shadow-[0_0_0_1.5px_var(--iris)]" : "shadow-[0_0_0_1px_var(--line-2)]",
                    )}
                  >
                    <LayoutThumb of={arrangementOf({ layoutId: l.id, layouts })} />
                  </span>
                  <span
                    className={cn(
                      "mt-1.5 flex items-center gap-1 text-[12.5px] leading-4",
                      on ? "text-fg" : "text-fg-2",
                    )}
                  >
                    {renaming === l.id ? (
                      <span className="h-4" />
                    ) : (
                      <span className="truncate">{l.label}</span>
                    )}
                    {on && renaming !== l.id && (
                      <Check className="size-3 shrink-0 text-iris" strokeWidth={2.4} />
                    )}
                  </span>
                </button>
                {renaming === l.id && (
                  <Name
                    start={l.label}
                    className="absolute inset-x-1.5 bottom-1"
                    onDone={(label) => {
                      if (label) useUi.getState().renameLayout(l.id, label);
                      setRenaming(null);
                    }}
                  />
                )}
                {l.own && renaming !== l.id && (
                  <Menu>
                    <MenuTrigger asChild>
                      <button
                        type="button"
                        aria-label={`More for ${l.label}`}
                        className="absolute right-1.5 bottom-1 grid size-5 place-items-center rounded-[4px] text-fg-4 opacity-0 group-hover/l:opacity-100 hover:text-fg focus-visible:opacity-100 data-[state=open]:opacity-100"
                      >
                        <MoreHorizontal className="size-3.5" />
                      </button>
                    </MenuTrigger>
                    <MenuContent align="end" className="min-w-[140px]">
                      <DropdownActions actions={actions} />
                    </MenuContent>
                  </Menu>
                )}
              </div>
            </ContextActions>
          );
        })}
      </div>
      <Change onBuild={onBuild} />
    </div>
  );
}

function Name({
  start,
  onDone,
  className,
}: {
  start: string;
  onDone: (label: string) => void;
  className?: string;
}) {
  return (
    <input
      autoFocus
      defaultValue={start}
      aria-label="Name of the layout"
      placeholder="Name"
      onFocus={(e) => e.currentTarget.select()}
      onBlur={(e) => onDone(e.currentTarget.value.trim())}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Enter") onDone(e.currentTarget.value.trim());
        if (e.key === "Escape") {
          e.preventDefault();
          onDone("");
        }
      }}
      className={cn(FIELD, "h-6 px-1.5 text-[12.5px]", className)}
    />
  );
}

function Change({ onBuild }: { onBuild?: () => void }) {
  const layoutId = useUi((s) => s.layoutId);
  const touched = useUi(
    (s) => !!s.layouts[s.layoutId] && !s.ownLayouts.some((l) => l.id === s.layoutId),
  );
  const a = useArrangement();
  const [naming, setNaming] = useState(false);
  const { arrange, resetLayout, saveLayout } = useUi.getState();
  return (
    <div className="flex flex-wrap items-center gap-1 border-t border-line px-1 pt-2 pb-0.5">
      <Button
        size="xs"
        variant="secondary"
        onClick={() => {
          useUi.getState().startBuilding("current");
          onBuild?.();
        }}
      >
        <Hammer /> Build your own
      </Button>
      {naming ? (
        <Name
          start={`${layoutName(layoutId)} 2`}
          className="w-[180px]"
          onDone={(label) => {
            if (label) saveLayout(label);
            setNaming(false);
          }}
        />
      ) : (
        <Button size="xs" variant="ghost" onClick={() => setNaming(true)}>
          <Plus /> Save as my own
        </Button>
      )}
      <Button size="xs" variant="ghost" onClick={() => arrange(mirrored)}>
        <FlipHorizontal2 /> Swap sides
      </Button>
      <Button
        size="xs"
        variant="ghost"
        onClick={() => arrange((x) => ({ ...x, sidebar: x.sidebar === "left" ? "right" : "left" }))}
      >
        Chats on the {a.sidebar === "left" ? "right" : "left"}
      </Button>
      {touched && (
        <Button size="xs" variant="ghost" className="ml-auto" onClick={resetLayout}>
          <RotateCcw /> Reset
        </Button>
      )}
    </div>
  );
}
