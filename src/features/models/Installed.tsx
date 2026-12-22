import { FileBox, FolderOpen, FolderSearch, MessageSquarePlus, Power, Trash2 } from "lucide-react";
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
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Tip } from "@/components/ui/tooltip";
import { WindowSize } from "@/features/composer/ContextControl";
import { ProviderMark } from "@/features/composer/ProviderMark";
import { formatContext } from "@/lib/format";
import { errorMessage, ipc } from "@/lib/ipc";
import { fileSize, memorySize } from "@/lib/localModels";
import type { Hardware, LocalModelView } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { chatWithLocal, LOCAL_ID, useLocal } from "@/stores/local";
import { FIT_LABEL, FitBar } from "./FitBar";

export function InstalledModels({ onFind }: { onFind: () => void }) {
  const o = useLocal((s) => s.overview);
  const working = useLocal((s) => s.working);
  const { addFile, find } = useLocal.getState();
  const [gone, setGone] = useState<LocalModelView | null>(null);
  if (!o) return null;
  return (
    <section className="mt-6">
      {o.models.length > 0 ? (
        <ul className="lit overflow-hidden rounded-card bg-glass">
          {o.models.map((m) => (
            <Item key={m.model.id} view={m} hw={o.hardware} onRemove={() => setGone(m)} />
          ))}
        </ul>
      ) : (
        <div className="max-w-[56ch] py-4">
          <p className="text-chat text-fg">Nothing installed yet.</p>
          <p className="mt-1 text-ui text-fg-3">
            Models you install run without internet, cost nothing per message, and nothing you write
            leaves this computer.
          </p>
          <Button variant="primary" size="sm" className="mt-4" onClick={onFind}>
            Find a model
          </Button>
        </div>
      )}
      <div className="mt-4 flex flex-wrap items-center gap-2">
        <Button
          variant="secondary"
          size="sm"
          disabled={working !== null}
          onClick={() => void addFile()}
        >
          <FileBox /> Add a model file
        </Button>
        <Button
          variant="secondary"
          size="sm"
          disabled={working !== null}
          onClick={async () => {
            const p = await ipc.localPickFolder().catch((e) => {
              toast.error(errorMessage(e));
              return null;
            });
            if (p) await find(p.folder);
          }}
        >
          <FolderSearch /> Find models from before
        </Button>
        <span className="text-2xs text-fg-4">
          {working === "add"
            ? "Adding…"
            : "For .gguf files you already have, or a folder from another installation."}
        </span>
      </div>
      <Remove view={gone} onClose={() => setGone(null)} />
    </section>
  );
}

function Item({
  view,
  hw,
  onRemove,
}: {
  view: LocalModelView;
  hw: Hardware;
  onRemove: () => void;
}) {
  const { model, missing, loaded, fit, needs, window } = view;
  const info = useChats((s) =>
    s.models.find((m) => m.providerId === LOCAL_ID && m.modelId === model.id),
  );
  const { unload, refresh } = useLocal.getState();
  const reveal = () => ipc.localReveal(model.id).catch((e) => toast.error(errorMessage(e)));
  return (
    <ContextActions
      actions={() => [
        !missing && {
          label: "Use in a new chat",
          icon: MessageSquarePlus,
          onSelect: () => chatWithLocal(model.id),
        },
        loaded && { label: "Free its memory", icon: Power, onSelect: () => void unload() },
        !missing && { label: "Show the file", icon: FolderOpen, onSelect: () => void reveal() },
        "-",
        { label: "Remove", icon: Trash2, onSelect: onRemove, danger: true },
      ]}
    >
      <li className="grid grid-cols-[28px_minmax(0,1fr)_132px_auto] items-center gap-x-3.5 border-b border-line px-4 py-3 last:border-b-0">
        <ProviderMark
          kind="local"
          modelId={model.label}
          className="size-7 rounded-ctl bg-glass-2 p-1.5"
        />
        <div className="min-w-0">
          <p className="flex min-w-0 items-center gap-2 text-ui font-medium text-fg">
            <span className="truncate">{model.label}</span>
            {loaded && (
              <span className="flex shrink-0 items-center gap-1.5 text-2xs font-normal text-fg-3">
                <span className="size-1.5 rounded-full bg-mint" /> In memory
              </span>
            )}
          </p>
          <p
            className={`mt-0.5 truncate text-2xs ${missing ? "text-amber" : "text-fg-3"}`}
            title={model.folder}
          >
            {missing
              ? `Its disk isn't connected, or the file was moved: ${model.folder}`
              : `${fileSize(model.size)} in ${model.folder}`}
          </p>
        </div>
        <Popover onOpenChange={(open) => !open && void refresh()}>
          <PopoverTrigger asChild>
            <button
              type="button"
              className="-mx-2 rounded-ctl px-2 py-1 text-left transition-colors hover:bg-glass-2"
            >
              <FitBar needs={needs} fit={fit} hw={hw} />
              <span className="mt-1.5 block text-2xs text-fg-3 tabular-nums">
                {FIT_LABEL[fit]}, {formatContext(window)} context
              </span>
            </button>
          </PopoverTrigger>
          <PopoverContent align="end" side="bottom" className="w-[340px] gap-3 p-4">
            <p className="text-2xs leading-relaxed text-fg-2">
              Uses about {memorySize(needs)} with {formatContext(window)} tokens of context.
              {hw.gpu && !hw.gpu.shared && ` Your graphics card has ${memorySize(hw.gpu.memory)}.`}
            </p>
            {info && <WindowSize model={info} />}
          </PopoverContent>
        </Popover>
        <div className="flex items-center gap-1">
          <Button
            variant="secondary"
            size="sm"
            disabled={missing}
            onClick={() => chatWithLocal(model.id)}
          >
            Use
          </Button>
          <Tip label="Remove">
            <Button size="icon" onClick={onRemove} aria-label={`Remove ${model.label}`}>
              <Trash2 />
            </Button>
          </Tip>
        </div>
      </li>
    </ContextActions>
  );
}

function Remove({ view, onClose }: { view: LocalModelView | null; onClose: () => void }) {
  const [last, setLast] = useState(view);
  if (view && view !== last) setLast(view);
  const m = last?.model;
  return (
    <Dialog open={!!view} onOpenChange={(o) => !o && onClose()}>
      <DialogContent className="w-[min(420px,92vw)] p-5">
        <DialogTitle className="text-chat font-medium text-fg">Remove {m?.label}?</DialogTitle>
        <DialogDescription className="mt-1.5 text-ui text-fg-3">
          {m?.ownFile
            ? "It disappears from this list. Your file stays where it is."
            : `This deletes its files and frees ${m ? fileSize(m.size) : ""}. You can install it again any time.`}
        </DialogDescription>
        <div className="mt-5 flex justify-end gap-2">
          <DialogClose asChild>
            <Button>Cancel</Button>
          </DialogClose>
          <Button
            variant="danger"
            onClick={() => {
              if (m) void useLocal.getState().remove(m.id);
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
