import { getCurrentWebview } from "@tauri-apps/api/webview";
import { FileText, ImageIcon, X } from "lucide-react";
import { AnimatePresence } from "motion/react";
import * as m from "motion/react-m";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { Tip } from "@/components/ui/tooltip";
import { cn } from "@/lib/cn";
import { errorMessage, ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { Attachment } from "@/lib/types";

export type Attached = Extract<Attachment, { kind: "image" } | { kind: "file" }>;

const MAX_IMAGE = 5 * 1024 * 1024;

const kb = (n: number) =>
  n < 1024 * 1024 ? `${Math.max(1, Math.round(n / 1024))} KB` : `${(n / 1048576).toFixed(1)} MB`;

function fromBlob(file: File): Promise<Attached | null> {
  return new Promise((resolve) => {
    if (file.size > MAX_IMAGE) {
      toast.error(`${file.name || "That image"} is larger than 5 MB.`);
      resolve(null);
      return;
    }
    const reader = new FileReader();
    reader.onload = () => {
      const url = String(reader.result);
      resolve({
        kind: "image",
        name: file.name || `pasted-${Date.now()}.png`,
        mediaType: file.type || "image/png",
        data: url.slice(url.indexOf(",") + 1),
        size: file.size,
      });
    };
    reader.onerror = () => resolve(null);
    reader.readAsDataURL(file);
  });
}

export function useAttachments({ onFolder }: { onFolder: (path: string) => void }) {
  const [items, setItems] = useState<Attached[]>([]);
  const [dragging, setDragging] = useState(false);
  const folderRef = useRef(onFolder);
  folderRef.current = onFolder;

  const take = (list: Attachment[]) => {
    const kept: Attached[] = [];
    for (const a of list) {
      if (a.kind === "image" || a.kind === "file") kept.push(a);
      else if (a.kind === "folder") folderRef.current(a.path);
      else toast.error(`${a.name}: ${a.reason}`);
    }
    if (kept.length) setItems((cur) => [...cur, ...kept]);
  };

  const pick = async () => {
    if (!inTauri) return;
    try {
      take(await ipc.pickAttachments());
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };

  const onPaste = async (e: React.ClipboardEvent) => {
    const images = [...e.clipboardData.files].filter((f) => f.type.startsWith("image/"));
    if (!images.length) return;
    e.preventDefault();
    const read = await Promise.all(images.map(fromBlob));
    const kept = read.filter((a): a is Attached => a !== null);
    if (kept.length) setItems((cur) => [...cur, ...kept]);
  };

  // biome-ignore lint/correctness/useExhaustiveDependencies: take only uses a setter and a ref; subscribe once
  useEffect(() => {
    if (!inTauri) return;
    let unlisten: (() => void) | undefined;
    let gone = false;
    void getCurrentWebview()
      .onDragDropEvent(async (e) => {
        const p = e.payload;
        if (p.type === "enter" || p.type === "over") setDragging(true);
        else if (p.type === "leave") setDragging(false);
        else if (p.type === "drop") {
          setDragging(false);
          if (!p.paths.length) return;
          try {
            take(await ipc.readDropped(p.paths));
          } catch (err) {
            toast.error(errorMessage(err));
          }
        }
      })
      .then((u) => {
        if (gone) u();
        else unlisten = u;
      });
    return () => {
      gone = true;
      unlisten?.();
    };
  }, []);

  return {
    items,
    dragging,
    pick,
    onPaste,
    remove: (i: number) => setItems((cur) => cur.filter((_, j) => j !== i)),
    clear: () => setItems([]),
    restore: (list: Attached[]) => setItems(list),
  };
}

export function AttachmentStrip({
  items,
  onRemove,
  imagesUnsupported,
}: {
  items: Attached[];
  onRemove: (i: number) => void;
  imagesUnsupported?: string;
}) {
  if (!items.length) return null;
  return (
    <div className="flex flex-wrap gap-2 px-3 pt-3">
      <AnimatePresence initial={false}>
        {items.map((a, i) => {
          const warn = a.kind === "image" && imagesUnsupported;
          return (
            <m.div
              key={`${a.name}-${i}`}
              layout
              initial={{ opacity: 0, scale: 0.92 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0, scale: 0.92 }}
              transition={{ duration: 0.18 }}
              className={cn(
                "group relative flex h-12 items-center gap-2.5 overflow-hidden rounded-ctl border bg-glass pr-8",
                warn ? "border-amber/40" : "border-line-2",
                a.kind === "image" ? "pl-1" : "pl-2.5",
              )}
            >
              {a.kind === "image" ? (
                <img
                  src={`data:${a.mediaType};base64,${a.data}`}
                  alt=""
                  className="size-10 rounded-[4px] object-cover"
                />
              ) : (
                <span className="grid size-7 place-items-center rounded-[4px] bg-glass-2 text-fg-3">
                  <FileText className="size-3.5" strokeWidth={1.8} />
                </span>
              )}
              <span className="min-w-0">
                <span className="block max-w-[180px] truncate text-2xs text-fg">{a.name}</span>
                <span className={cn("block text-[10.5px]", warn ? "text-amber" : "text-fg-4")}>
                  {warn ? (
                    <Tip label={imagesUnsupported}>
                      <span className="flex items-center gap-1">
                        <ImageIcon className="size-3" /> Not visible to this model
                      </span>
                    </Tip>
                  ) : a.kind === "file" && a.truncated ? (
                    `${kb(a.size)}, first 200 KB`
                  ) : (
                    kb(a.size)
                  )}
                </span>
              </span>
              <button
                type="button"
                onClick={() => onRemove(i)}
                aria-label={`Remove ${a.name}`}
                className="absolute top-1/2 right-1.5 grid size-5 -translate-y-1/2 place-items-center rounded-[4px] text-fg-4 opacity-60 transition hover:bg-glass-2 hover:text-fg group-hover:opacity-100"
              >
                <X className="size-3" strokeWidth={2.2} />
              </button>
            </m.div>
          );
        })}
      </AnimatePresence>
    </div>
  );
}

export function DropHint({ show }: { show: boolean }) {
  return (
    <AnimatePresence>
      {show && (
        <m.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.15 }}
          className="pointer-events-none absolute inset-0 z-20 grid place-items-center rounded-panel border border-dashed border-iris bg-[color-mix(in_oklab,var(--surface-2)_88%,var(--iris))] text-ui font-medium text-fg"
        >
          Drop to attach. Folders become projects.
        </m.div>
      )}
    </AnimatePresence>
  );
}
