import { openUrl } from "@tauri-apps/plugin-opener";
import { ArrowUpRight, ChevronDown, X } from "lucide-react";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogTitle,
} from "@/components/ui/dialog";
import { Switch } from "@/components/ui/switch";
import { ProviderMark } from "@/features/composer/ProviderMark";
import { cn } from "@/lib/cn";
import { formatContext } from "@/lib/format";
import { errorMessage, ipc } from "@/lib/ipc";
import { abilities, fileSize, fitLine, memorySize } from "@/lib/localModels";
import type { Hardware, StoreDetail, StoreModel, Variant } from "@/lib/types";
import { chatWithLocal, useLocal } from "@/stores/local";
import { DiskChoice, usePlace } from "./DiskChoice";
import { FitBar } from "./FitBar";

export function InstallDialog({
  model,
  onClose,
}: {
  model: StoreModel | null;
  onClose: () => void;
}) {
  const [last, setLast] = useState(model);
  if (model && model !== last) setLast(model);
  const hw = useLocal((s) => s.overview?.hardware);
  return (
    <Dialog open={!!model} onOpenChange={(o) => !o && onClose()}>
      <DialogContent className="flex max-h-[min(720px,88vh)] w-[min(580px,92vw)] flex-col">
        {last && hw && <Body key={last.id} model={last} hw={hw} onClose={onClose} />}
      </DialogContent>
    </Dialog>
  );
}

function quality(v: Variant): string {
  if (v.bits >= 16) return "Original quality";
  if (v.bits >= 8) return "Nearly the original";
  if (v.bits >= 6) return "Very good";
  if (v.bits >= 4) return "Good";
  return v.bits === 3 ? "Noticeably weaker" : "Weak";
}

function Body({ model, hw, onClose }: { model: StoreModel; hw: Hardware; onClose: () => void }) {
  const [detail, setDetail] = useState<StoreDetail | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [pickedName, setPicked] = useState<string | null>(null);
  const [more, setMore] = useState(false);
  const [eyes, setEyes] = useState(true);
  const [busy, setBusy] = useState(false);
  const have = useLocal((s) => s.overview?.models.find((m) => m.model.repo === model.id));
  const coming = useLocal((s) => s.jobs.some((j) => j.repo === model.id));

  useEffect(() => {
    let live = true;
    ipc
      .storeDetail(model.id)
      .then((d) => live && setDetail(d))
      .catch((e) => live && setError(errorMessage(e)));
    return () => {
      live = false;
    };
  }, [model.id]);

  const variant =
    detail?.variants.find((v) => v.name === pickedName) ??
    detail?.variants.find((v) => v.best) ??
    detail?.variants[0];
  const withEyes = !!detail?.eyes && eyes;
  const size = variant ? variant.size + (withEyes ? (detail?.eyes?.size ?? 0) : 0) : 0;
  const at = usePlace(size);
  const { place, tight } = at;

  const install = async () => {
    if (!variant || !place) return;
    setBusy(true);
    const ok = await useLocal.getState().install(model.id, variant.name, place.folder, withEyes);
    setBusy(false);
    if (!ok) return;
    toast.info(`${model.name} is on its way`, {
      description: "You can go on working. You'll hear when it's ready.",
    });
    onClose();
  };

  return (
    <>
      <div className="flex items-start gap-3.5 px-5 pt-5">
        <ProviderMark
          kind="local"
          modelId={model.name}
          className="size-10 shrink-0 rounded-card bg-glass-2 p-2"
        />
        <div className="min-w-0 flex-1">
          <DialogTitle className="truncate text-[17px] leading-6 font-semibold text-ink">
            {model.name}
          </DialogTitle>
          <DialogDescription className="text-2xs text-fg-3">
            {abilities(model)}. Remembers up to {formatContext(model.maxContext)} tokens.
          </DialogDescription>
        </div>
        <DialogClose asChild>
          <Button size="icon" aria-label="Close">
            <X />
          </Button>
        </DialogClose>
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto px-5 pt-4 pb-1">
        {error ? (
          <p className="rounded-card bg-rose/10 px-4 py-3 text-ui text-rose">{error}</p>
        ) : !variant || !detail ? (
          <p className="py-10 text-center text-ui text-fg-3">Checking what fits…</p>
        ) : (
          <>
            <div className="lit rounded-card bg-glass px-4 py-3.5">
              <div className="flex items-baseline justify-between gap-4 text-ui">
                <span className="text-fg">{fitLine(variant.fit, hw)}</span>
              </div>
              <FitBar needs={variant.needs} fit={variant.fit} hw={hw} className="mt-3" />
              <p className="mt-2 text-2xs text-fg-3 tabular-nums">
                Uses about {memorySize(variant.needs)}
                {hw.gpu && !hw.gpu.shared
                  ? `, your graphics card has ${memorySize(hw.gpu.memory)}.`
                  : " of memory."}
              </p>
            </div>

            <button
              type="button"
              aria-expanded={more}
              onClick={() => setMore(!more)}
              className="mt-3 flex w-full items-center gap-2 rounded-ctl px-1 py-1 text-left text-ui text-fg-2 hover:text-fg"
            >
              <span className="min-w-0 flex-1 truncate">
                Version {variant.name}
                <span className="text-fg-3">
                  , {quality(variant).toLowerCase()}
                  {variant.best && ", the best match for this computer"}
                </span>
              </span>
              <ChevronDown
                className={cn("size-4 text-fg-4 transition-transform", more && "rotate-180")}
              />
            </button>
            {more && (
              <div
                role="radiogroup"
                aria-label="Version"
                className="mt-1 max-h-[208px] overflow-y-auto rounded-card bg-glass p-1"
              >
                {detail.variants.map((v) => {
                  const on = v === variant;
                  return (
                    // biome-ignore lint/a11y/useSemanticElements: a button styled as a radio row
                    <button
                      key={v.name}
                      type="button"
                      role="radio"
                      aria-checked={on}
                      onClick={() => setPicked(v.name)}
                      className={cn(
                        "grid w-full grid-cols-[104px_1fr_110px_58px] items-center gap-3 rounded-[5px] px-2.5 py-1.5 text-left text-2xs transition-colors",
                        on ? "bg-iris/16 text-fg" : "text-fg-2 hover:bg-glass-2",
                      )}
                    >
                      <span className="truncate font-mono text-[11px]">{v.name}</span>
                      <span className="truncate text-fg-3">
                        {quality(v)}
                        {v.best && ", best match"}
                      </span>
                      <FitBar needs={v.needs} fit={v.fit} hw={hw} />
                      <span className="text-right tabular-nums">{fileSize(v.size)}</span>
                    </button>
                  );
                })}
              </div>
            )}

            {detail.eyes && (
              <div className="mt-3 flex items-center justify-between gap-4 px-1">
                <span className="text-ui text-fg-2">
                  Reading images{" "}
                  <span className="text-fg-3">
                    adds {fileSize(detail.eyes.size)} to the download
                  </span>
                </span>
                <Switch checked={eyes} onCheckedChange={setEyes} aria-label="Reading images" />
              </div>
            )}

            <DiskChoice size={size} at={at} />
          </>
        )}
      </div>

      <div className="flex items-center gap-3 px-5 pt-3 pb-5">
        <button
          type="button"
          onClick={() => void openUrl(`https://huggingface.co/${model.id}`).catch(() => {})}
          className="flex min-w-0 items-center gap-1 truncate text-2xs text-fg-3 hover:text-fg"
        >
          By {detail?.base?.split("/")[0] ?? model.maker}
          {detail?.base && detail.base.split("/")[0] !== model.maker
            ? `, packed by ${model.maker}`
            : ""}
          <ArrowUpRight className="size-3" />
        </button>
        <div className="ml-auto flex items-center gap-2">
          {have && (
            <Button
              variant="secondary"
              onClick={() => {
                chatWithLocal(have.model.id);
                onClose();
              }}
            >
              Use it now
            </Button>
          )}
          <Button
            variant="primary"
            disabled={!variant || !place || busy || coming || tight || variant.fit === "too_big"}
            onClick={() => void install()}
          >
            {coming
              ? "On its way"
              : tight
                ? "Not enough space on this disk"
                : variant?.fit === "too_big"
                  ? "Too big for this computer"
                  : `Install${size ? `, ${fileSize(size)}` : ""}`}
          </Button>
        </div>
      </div>
    </>
  );
}
