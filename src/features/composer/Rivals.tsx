import { Columns2, Plus, X } from "lucide-react";
import { Tip } from "@/components/ui/tooltip";
import type { ModelInfo, ModelRef } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { MOST_SIDES, rivalFor } from "@/stores/compare";
import { ModelPicker } from "./ModelPicker";

const works = (m: ModelInfo) => m.caps.tools;

function useRivals() {
  const models = useChats((s) => s.models);
  const first = useChats((s) => s.draft.model);
  const rivals = useChats((s) => s.draft.rivals) ?? NONE;
  const set = (list: ModelRef[]) =>
    useChats.getState().setDraft({ rivals: list.length > 0 ? list : undefined });
  const next = first && rivalFor(models, [first, ...rivals]);
  return { rivals, set, next };
}

const NONE: ModelRef[] = [];

export function RivalButton() {
  const { rivals, set, next } = useRivals();
  if (!next || rivals.length > 0) return null;
  return (
    <Tip label="Let a second model do the same, side by side" side="top">
      <button
        type="button"
        aria-label="Compare with another model"
        onClick={() => set([next])}
        className="grid size-7 shrink-0 place-items-center rounded-ctl text-fg-3 transition-colors hover:bg-glass-2 hover:text-fg"
      >
        <Columns2 className="size-3.5" strokeWidth={1.8} />
      </button>
    </Tip>
  );
}

export function RivalStrip() {
  const { rivals, set, next } = useRivals();
  if (rivals.length === 0) return null;
  return (
    <div className="flex flex-wrap items-center gap-1 px-3 pt-1 pb-1.5 text-ui text-fg-3">
      <Columns2 className="mr-1 size-3.5 text-iris" strokeWidth={1.8} />
      <span className="mr-0.5">Side by side with</span>
      {rivals.map((r, i) => (
        <span
          key={`${r.providerId}/${r.modelId}`}
          className="flex items-center rounded-ctl bg-glass-2 pr-0.5"
        >
          <ModelPicker
            value={r}
            only={works}
            onChange={(m) => set(rivals.map((x, j) => (j === i ? m : x)))}
          />
          <button
            type="button"
            aria-label="Leave this model out"
            onClick={() => set(rivals.filter((_, j) => j !== i))}
            className="grid size-5 place-items-center rounded-[4px] text-fg-4 hover:bg-glass-2 hover:text-fg"
          >
            <X className="size-3" strokeWidth={2.2} />
          </button>
        </span>
      ))}
      {next && rivals.length < MOST_SIDES - 1 && (
        <button
          type="button"
          aria-label="Add another model"
          onClick={() => set([...rivals, next])}
          className="grid size-7 place-items-center rounded-ctl text-fg-3 transition-colors hover:bg-glass-2 hover:text-fg"
        >
          <Plus className="size-3.5" strokeWidth={2} />
        </button>
      )}
    </div>
  );
}
