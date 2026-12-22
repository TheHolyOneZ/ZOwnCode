import { openUrl } from "@tauri-apps/plugin-opener";
import { ArrowUpRight, Clapperboard, FolderOpen, ImageIcon, Trash2, X } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { ContextActions } from "@/components/ui/actions";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogTitle,
} from "@/components/ui/dialog";
import { Tip } from "@/components/ui/tooltip";
import { cn } from "@/lib/cn";
import { errorMessage, ipc } from "@/lib/ipc";
import { fileSize, memorySize } from "@/lib/localModels";
import { costLine, WORD } from "@/lib/media";
import type { Fit, Hardware, MediaKind, MediaModel, RecipeView, StudioView } from "@/lib/types";
import { useLocal } from "@/stores/local";
import { createWith, useMedia } from "@/stores/media";
import { useUi } from "@/stores/ui";
import { DiskChoice, usePlace } from "./DiskChoice";
import { FitBar } from "./FitBar";

const ICON: Record<MediaKind, typeof ImageIcon> = { image: ImageIcon, video: Clapperboard };

export function MediaStore() {
  const o = useMedia((s) => s.overview);
  const hw = useLocal((s) => s.overview?.hardware);
  const [open, setOpen] = useState<RecipeView | null>(null);
  const [gone, setGone] = useState<StudioView | null>(null);
  if (!o || !hw) return null;
  const cloud = o.models.filter((m) => !m.local);
  return (
    <div className="mt-6">
      <h2 className="text-chat font-medium text-fg">On this computer</h2>
      <p className="mt-0.5 max-w-[62ch] text-ui text-fg-3">
        {o.supported
          ? "Free, works without internet, and your images stay here."
          : "This needs Windows or Linux on an Intel or AMD processor, or a Mac with Apple silicon."}
      </p>
      {o.supported && (
        <ul className="lit mt-3 overflow-hidden rounded-card bg-glass">
          {o.recipes.map((r) => (
            <Recipe
              key={r.id}
              recipe={r}
              hw={hw}
              have={o.installed.find((i) => i.model.id === r.id)}
              ready={o.models.find((m) => m.local && m.modelId === r.id)}
              onOpen={() => setOpen(r)}
              onRemove={setGone}
            />
          ))}
        </ul>
      )}

      <h2 className="mt-8 text-chat font-medium text-fg">From your accounts</h2>
      {cloud.length > 0 ? (
        <ul className="lit mt-3 overflow-hidden rounded-card bg-glass">
          {cloud.map((m) => (
            <Cloud key={`${m.providerId}/${m.modelId}`} model={m} />
          ))}
        </ul>
      ) : (
        <div className="mt-0.5 max-w-[62ch] text-ui text-fg-3">
          <p>
            Images come with a Gemini or OpenAI key, or with ChatGPT Plus and higher plans. Videos
            come with a Gemini key.
          </p>
          <Button
            variant="secondary"
            size="sm"
            className="mt-3"
            onClick={() => useUi.getState().openSettings("providers")}
          >
            Open providers
          </Button>
        </div>
      )}
      <InstallRecipe recipe={open} hw={hw} onClose={() => setOpen(null)} />
      <RemoveRecipe view={gone} onClose={() => setGone(null)} />
    </div>
  );
}

const FITS: Record<Fit, string> = { fast: "Fits", slow: "Slower", too_big: "Too big" };

const ROW =
  "grid grid-cols-[28px_minmax(0,1fr)_132px_84px] items-center gap-x-3.5 border-b border-line px-4 py-3 last:border-b-0";

function Kind({ kind }: { kind: MediaKind }) {
  const Icon = ICON[kind];
  return (
    <span className="grid size-7 place-items-center rounded-ctl bg-glass-2 text-fg-2">
      <Icon className="size-4" strokeWidth={1.7} />
    </span>
  );
}

function Recipe({
  recipe,
  hw,
  have,
  ready,
  onOpen,
  onRemove,
}: {
  recipe: RecipeView;
  hw: Hardware;
  have?: StudioView;
  ready?: MediaModel;
  onOpen: () => void;
  onRemove: (v: StudioView) => void;
}) {
  const coming = useLocal((s) => s.jobs.some((j) => j.id === `media:${recipe.id}`));
  const v =
    recipe.versions.find((x) => (have ? x.name === have.model.version : x.best)) ??
    recipe.versions[0];
  const reveal = () => ipc.mediaModelReveal(recipe.id).catch((e) => toast.error(errorMessage(e)));
  return (
    <ContextActions
      actions={() => [
        ready && {
          label: `Make a ${WORD[recipe.kind]}`,
          icon: ICON[recipe.kind],
          onSelect: () => createWith(ready),
        },
        ready && { label: "Show the files", icon: FolderOpen, onSelect: () => void reveal() },
        have && { label: "Remove", icon: Trash2, danger: true, onSelect: () => onRemove(have) },
      ]}
    >
      <li className={ROW}>
        <Kind kind={recipe.kind} />
        <div className="min-w-0">
          <p className="truncate text-ui font-medium text-fg">{recipe.name}</p>
          <p className={cn("mt-0.5 text-2xs", have?.missing ? "text-amber" : "text-fg-3")}>
            {have?.missing
              ? `Its disk isn't connected, or the files were moved: ${have.model.folder}`
              : recipe.about}
          </p>
        </div>
        <span>
          <FitBar needs={v.needs} fit={v.fit} hw={hw} />
          <span className="mt-1.5 block text-2xs text-fg-3 tabular-nums">
            {FITS[v.fit]}, {fileSize(v.size)}
          </span>
        </span>
        <span className="flex items-center justify-end gap-1">
          {ready ? (
            <Button variant="secondary" size="sm" onClick={() => createWith(ready)}>
              Use
            </Button>
          ) : (
            <Button
              variant="secondary"
              size="sm"
              disabled={coming || v.fit === "too_big"}
              onClick={onOpen}
            >
              {coming ? "On its way" : v.fit === "too_big" ? "Too big" : "Install"}
            </Button>
          )}
          {have && (
            <Tip label="Remove">
              <Button
                size="icon"
                onClick={() => onRemove(have)}
                aria-label={`Remove ${recipe.name}`}
              >
                <Trash2 />
              </Button>
            </Tip>
          )}
        </span>
      </li>
    </ContextActions>
  );
}

function Cloud({ model }: { model: MediaModel }) {
  return (
    <li className={ROW}>
      <Kind kind={model.kind} />
      <div className="min-w-0">
        <p className="truncate text-ui font-medium text-fg">{model.name}</p>
        <p className="mt-0.5 truncate text-2xs text-fg-3">
          {model.source},{" "}
          {model.kind === "video" ? "makes videos with sound" : "makes and changes images"}
        </p>
      </div>
      <span className="text-2xs text-fg-3 tabular-nums">
        {costLine(model, 1)}
        {model.price !== undefined && (model.kind === "video" ? " a second" : " each")}
      </span>
      <Button
        variant="secondary"
        size="sm"
        className="justify-self-end"
        onClick={() => createWith(model)}
      >
        Use
      </Button>
    </li>
  );
}

function speed(fit: Fit, kind: MediaKind, hw: Hardware): string {
  if (fit === "too_big") return "Too big for this computer.";
  if (fit === "slow")
    return hw.gpu
      ? "Bigger than your graphics memory, so it takes longer."
      : `Runs on your processor. A ${WORD[kind]} can take many minutes.`;
  return kind === "video"
    ? "Fits in your graphics memory. A short clip still takes a few minutes."
    : "Fits in your graphics memory.";
}

function InstallRecipe({
  recipe,
  hw,
  onClose,
}: {
  recipe: RecipeView | null;
  hw: Hardware;
  onClose: () => void;
}) {
  const [last, setLast] = useState(recipe);
  if (recipe && recipe !== last) setLast(recipe);
  return (
    <Dialog open={!!recipe} onOpenChange={(o) => !o && onClose()}>
      <DialogContent className="flex max-h-[min(720px,88vh)] w-[min(580px,92vw)] flex-col">
        {last && <Install key={last.id} recipe={last} hw={hw} onClose={onClose} />}
      </DialogContent>
    </Dialog>
  );
}

function Install({
  recipe,
  hw,
  onClose,
}: {
  recipe: RecipeView;
  hw: Hardware;
  onClose: () => void;
}) {
  const [picked, setPicked] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const v =
    recipe.versions.find((x) => x.name === picked) ??
    recipe.versions.find((x) => x.best) ??
    recipe.versions[0];
  const at = usePlace(v.size);
  const { place, tight } = at;
  const install = async () => {
    if (!place) return;
    setBusy(true);
    const ok = await useMedia.getState().install(recipe.id, v.name, place.folder);
    setBusy(false);
    if (!ok) return;
    toast.info(`${recipe.name} is on its way`, {
      description: "You can go on working. You'll hear when it's ready.",
    });
    onClose();
  };
  return (
    <>
      <div className="flex items-start gap-3.5 px-5 pt-5">
        <Kind kind={recipe.kind} />
        <div className="min-w-0 flex-1">
          <DialogTitle className="truncate text-[17px] leading-6 font-semibold text-ink">
            {recipe.name}
          </DialogTitle>
          <DialogDescription className="mt-0.5 text-2xs text-fg-3">
            {recipe.about}
          </DialogDescription>
        </div>
        <DialogClose asChild>
          <Button size="icon" aria-label="Close">
            <X />
          </Button>
        </DialogClose>
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto px-5 pt-4 pb-1">
        <div className="lit rounded-card bg-glass px-4 py-3.5">
          <p className="text-ui text-fg">{speed(v.fit, recipe.kind, hw)}</p>
          <FitBar needs={v.needs} fit={v.fit} hw={hw} className="mt-3" />
          <p className="mt-2 text-2xs text-fg-3 tabular-nums">
            Uses about {memorySize(v.needs)}
            {hw.gpu && !hw.gpu.shared
              ? `, your graphics card has ${memorySize(hw.gpu.memory)}.`
              : " of memory."}
          </p>
        </div>
        {recipe.versions.length > 1 && (
          <div role="radiogroup" aria-label="Version" className="mt-3 rounded-card bg-glass p-1">
            {recipe.versions.map((x) => {
              const on = x === v;
              return (
                // biome-ignore lint/a11y/useSemanticElements: a button styled as a radio row
                <button
                  key={x.name}
                  type="button"
                  role="radio"
                  aria-checked={on}
                  onClick={() => setPicked(x.name)}
                  className={cn(
                    "grid w-full grid-cols-[1fr_110px_58px] items-center gap-3 rounded-[5px] px-2.5 py-2 text-left text-2xs transition-colors",
                    on ? "bg-iris/16 text-fg" : "text-fg-2 hover:bg-glass-2",
                  )}
                >
                  <span>
                    {x.name === "Best" ? "Best quality" : "Smaller, a little less detail"}
                  </span>
                  <FitBar needs={x.needs} fit={x.fit} hw={hw} />
                  <span className="text-right tabular-nums">{fileSize(x.size)}</span>
                </button>
              );
            })}
          </div>
        )}
        <DiskChoice size={v.size} at={at} />
      </div>
      <div className="flex items-center gap-3 px-5 pt-3 pb-5">
        <button
          type="button"
          onClick={() => void openUrl(recipe.page).catch(() => {})}
          className="flex min-w-0 items-center gap-1 text-2xs text-fg-3 hover:text-fg"
        >
          <span className="truncate">
            By {recipe.maker}, {recipe.license}
          </span>
          <ArrowUpRight className="size-3 shrink-0" />
        </button>
        <Button
          variant="primary"
          className="ml-auto"
          disabled={!place || busy || tight || v.fit === "too_big"}
          onClick={() => void install()}
        >
          {tight
            ? "Not enough space on this disk"
            : v.fit === "too_big"
              ? "Too big for this computer"
              : `Install, ${fileSize(v.size)}`}
        </Button>
      </div>
    </>
  );
}

function RemoveRecipe({ view, onClose }: { view: StudioView | null; onClose: () => void }) {
  const [last, setLast] = useState(view);
  if (view && view !== last) setLast(view);
  const m = last?.model;
  return (
    <Dialog open={!!view} onOpenChange={(o) => !o && onClose()}>
      <DialogContent className="w-[min(420px,92vw)] p-5">
        <DialogTitle className="text-chat font-medium text-fg">Remove {m?.label}?</DialogTitle>
        <DialogDescription className="mt-1.5 text-ui text-fg-3">
          This deletes its files. Parts another model needs stay, and so does everything you made
          with it. You can install it again any time.
        </DialogDescription>
        <div className="mt-5 flex justify-end gap-2">
          <DialogClose asChild>
            <Button>Cancel</Button>
          </DialogClose>
          <Button
            variant="danger"
            onClick={() => {
              if (m) void useMedia.getState().remove(m.id, m.label);
              onClose();
            }}
          >
            Remove
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
