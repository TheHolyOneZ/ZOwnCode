import {
  Clapperboard,
  Copy,
  Dices,
  Download,
  FolderOpen,
  FolderPlus,
  ImageOff,
  Pencil,
  WandSparkles,
} from "lucide-react";
import { useContext, useEffect, useLayoutEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { ContextActions } from "@/components/ui/actions";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Tip } from "@/components/ui/tooltip";
import { MessageCtx } from "@/features/chat/parts/PlanCard";
import type { Attached } from "@/features/composer/attachments";
import { cn } from "@/lib/cn";
import { errorMessage, ipc } from "@/lib/ipc";
import { type MediaPart, madeIn, mediaType, orderIn, WORD } from "@/lib/media";
import type { MediaBase, MediaKind } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { focusComposer } from "@/stores/desktop";
import { useMedia, useMediaModel } from "@/stores/media";
import { type Forge, hasForge, leaveForge, takeForge } from "./forge";
import { Halo, RATIO, useLively, WIDTH } from "./Stage";
import { mediaBlob, useMediaUrl } from "./useMediaUrl";

export interface CreateRequest {
  kind: MediaKind;
  from?: Attached;
}

const said = (e: unknown) => toast.error(errorMessage(e));

async function asPng(blob: Blob): Promise<Blob> {
  if (blob.type === "image/png") return blob;
  const bitmap = await createImageBitmap(blob);
  const canvas = document.createElement("canvas");
  canvas.width = bitmap.width;
  canvas.height = bitmap.height;
  canvas.getContext("2d")?.drawImage(bitmap, 0, 0);
  bitmap.close();
  return new Promise((resolve, reject) =>
    canvas.toBlob((b) => (b ? resolve(b) : reject(new Error("no image"))), "image/png"),
  );
}

async function copyPicture(file: string) {
  try {
    await navigator.clipboard.write([
      new ClipboardItem({ "image/png": mediaBlob(file).then(asPng) }),
    ]);
    toast.success("Image copied");
  } catch {
    toast.error("Couldn't copy the image. Save it instead.");
  }
}

async function workFrom(file: string, kind: MediaKind) {
  try {
    const blob = await mediaBlob(file);
    const url = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result));
      reader.onerror = () => reject(reader.error);
      reader.readAsDataURL(blob);
    });
    const from: Attached = {
      kind: "image",
      name: file,
      mediaType: mediaType(file),
      data: url.slice(url.indexOf(",") + 1),
      size: blob.size,
    };
    window.dispatchEvent(new CustomEvent<CreateRequest>("zown:create", { detail: { kind, from } }));
  } catch (e) {
    said(e);
  }
}

type Card = Pick<MediaPart, "kind" | "file" | "shape" | "prompt"> &
  Partial<Pick<MediaPart, "from" | "how" | "helper">>;

function useReveal(url: string | undefined, kind: MediaKind) {
  const id = useContext(MessageCtx)?.messageId ?? "";
  const lively = useLively();
  const stage = useRef<HTMLDivElement>(null);
  const halo = useRef<HTMLDivElement>(null);
  const forge = useRef<Forge | null>(null);
  const [phase, setPhase] = useState<"forming" | "fading" | "done">(() =>
    lively && hasForge(id) ? "forming" : "done",
  );
  // biome-ignore lint/correctness/useExhaustiveDependencies: takes the running effect over once, when the card appears
  useLayoutEffect(() => {
    if (phase !== "forming") return;
    const f = takeForge(id);
    if (!f) {
      setPhase("done");
      return;
    }
    forge.current = f;
    stage.current?.append(f.canvas);
    halo.current?.append(f.halo);
    return () => {
      forge.current = null;
      leaveForge(id);
    };
  }, [id]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: runs once the finished file is there
  useEffect(() => {
    if (!url || phase !== "forming") return;
    let live = true;
    void firstFrame(url, kind)
      .then((frame) => forge.current?.reveal(frame))
      .then(() => live && setPhase("fading"));
    return () => {
      live = false;
    };
  }, [url]);
  useEffect(() => {
    if (phase !== "fading") return;
    const t = setTimeout(() => {
      forge.current?.end();
      setPhase("done");
    }, 620);
    return () => clearTimeout(t);
  }, [phase]);
  return { phase, stage, halo };
}

async function firstFrame(url: string, kind: MediaKind): Promise<TexImageSource | null> {
  if (kind === "image") {
    const img = new Image();
    img.src = url;
    return img.decode().then(
      () => img,
      () => null,
    );
  }
  const video = document.createElement("video");
  video.muted = true;
  video.preload = "auto";
  return new Promise((resolve) => {
    const give = setTimeout(() => resolve(null), 2500);
    video.onloadeddata = () => {
      clearTimeout(give);
      resolve(video);
    };
    video.onerror = () => {
      clearTimeout(give);
      resolve(null);
    };
    video.src = url;
  });
}

export function MediaCard({ kind, file, shape, prompt, from, how, helper }: Card) {
  const { url, error } = useMediaUrl(file);
  const [broken, setBroken] = useState(false);
  const [natural, setNatural] = useState<number | null>(null);
  const { phase, stage, halo } = useReveal(url, kind);
  const chatId = useContext(MessageCtx)?.chatId;
  const messageId = useContext(MessageCtx)?.messageId;
  const chat = useChats((s) => s.chats.find((c) => c.id === chatId));
  const canAnimate = useMedia((s) => s.overview?.models.some((m) => m.kind === "video" && m.edits));
  const latest = useChats((s) => madeIn(s.messages[chatId ?? ""]).at(-1)?.file === file);
  const [editing, setEditing] = useState(false);
  const word = WORD[kind];
  const picture = kind === "image";
  const studio = !!chat?.media;
  const forming = phase !== "done";

  const save = () =>
    ipc
      .mediaSave(file)
      .then((to) => to && toast.success("Saved", { description: to }))
      .catch(said);
  const toProject = (projectId: string) => {
    if (!chatId) return;
    ipc
      .mediaToProject(chatId, file, projectId)
      .then((to) => toast.success(`Added to the project as ${to}`))
      .catch(said);
  };
  const reveal = () => ipc.mediaReveal(file).catch(said);
  const change = (next: MediaKind) => {
    if (!studio || !chatId) return void workFrom(file, next);
    const { continueFrom, begin, orders } = useMedia.getState();
    continueFrom(chatId, latest ? undefined : { file });
    if (orders[chatId]?.kind !== next) void begin(chatId, next);
    focusComposer();
  };
  const again = (literal: string) => {
    if (chatId && messageId) void makeAgain(chatId, messageId, { from, how, prompt }, literal);
  };

  if (error) {
    return (
      <div className="flex items-center gap-2 py-1.5 text-ui text-fg-3">
        <ImageOff className="size-4 text-fg-4" strokeWidth={1.8} />
        The {word} isn't on this computer anymore.
      </div>
    );
  }
  return (
    <ContextActions
      actions={() => {
        const all = useChats.getState().projects;
        const own = all.filter((p) => chat?.projectIds.includes(p.id));
        const targets = own.length > 0 ? own : all.slice(0, 6);
        return [
          picture && {
            label: studio ? "Continue from this" : "Change it",
            icon: WandSparkles,
            onSelect: () => change("image"),
          },
          picture &&
            canAnimate && {
              label: "Make a video from it",
              icon: Clapperboard,
              onSelect: () => change("video"),
            },
          studio && { label: "Another one", icon: Dices, onSelect: () => again(prompt) },
          "-",
          { label: "Save a copy", icon: Download, onSelect: () => void save() },
          picture && { label: "Copy", icon: Copy, onSelect: () => void copyPicture(file) },
          ...targets.map((p) => ({
            label: `Add to ${p.name}`,
            icon: FolderPlus,
            onSelect: () => toProject(p.id),
          })),
          { label: "Show in folder", icon: FolderOpen, onSelect: () => void reveal() },
        ];
      }}
    >
      <figure className={cn("py-1.5", WIDTH[shape])}>
        <div className="relative">
          {forming && (
            <div
              className={cn("transition-opacity duration-700", phase === "fading" && "opacity-0")}
            >
              <Halo>{halo}</Halo>
            </div>
          )}
          <div
            className={cn(
              "relative w-full overflow-hidden rounded-card transition-[aspect-ratio] duration-500 ease-out",
              forming ? "bg-[#0b0a10]" : "bg-surface-2",
            )}
            style={{ aspectRatio: natural ?? RATIO[shape] }}
          >
            {!url ? null : picture ? (
              <Dialog>
                <DialogTrigger asChild>
                  <button type="button" aria-label="Open the image" className="block size-full">
                    <img
                      src={url}
                      alt={prompt}
                      onLoad={(e) =>
                        setNatural(e.currentTarget.naturalWidth / e.currentTarget.naturalHeight)
                      }
                      className={cn(
                        "block size-full object-cover",
                        phase === "forming" && "opacity-0",
                      )}
                    />
                  </button>
                </DialogTrigger>
                <DialogContent
                  className="max-h-[92vh] max-w-[92vw] overflow-hidden p-1.5"
                  aria-describedby={undefined}
                >
                  <DialogTitle className="sr-only">{prompt}</DialogTitle>
                  <img
                    src={url}
                    alt={prompt}
                    className="max-h-[calc(92vh-12px)] max-w-[calc(92vw-12px)] rounded-ctl object-contain"
                  />
                </DialogContent>
              </Dialog>
            ) : broken ? (
              <div className="flex size-full flex-col items-start justify-end gap-2.5 p-4">
                <p className="text-ui text-fg-2">
                  The video is ready, but it can't be played in here.
                </p>
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => void ipc.mediaOpen(file).catch(said)}
                >
                  Open it in your video player
                </Button>
              </div>
            ) : (
              // biome-ignore lint/a11y/useMediaCaption: made without speech, so there is nothing to caption
              <video
                src={url}
                controls={!forming}
                loop
                playsInline
                aria-label={prompt}
                onLoadedMetadata={(e) =>
                  setNatural(e.currentTarget.videoWidth / e.currentTarget.videoHeight || null)
                }
                onError={() => setBroken(true)}
                className={cn(
                  "block size-full bg-black object-cover",
                  phase === "forming" && "opacity-0",
                )}
              />
            )}
            {forming && (
              <div
                ref={stage}
                aria-hidden
                className={cn(
                  "absolute inset-0 transition-opacity duration-500",
                  phase === "fading" && "opacity-0",
                )}
              />
            )}
          </div>
        </div>
        <figcaption className="-ml-1.5 flex h-8 items-center">
          {studio ? (
            <Button size="sm" className="px-1.5 text-fg-3" onClick={() => again(prompt)}>
              <Dices /> Another one
            </Button>
          ) : (
            picture && (
              <Button size="sm" className="px-1.5 text-fg-3" onClick={() => change("image")}>
                <WandSparkles /> Change it
              </Button>
            )
          )}
          {studio && !latest && (
            <Button size="sm" className="px-1.5 text-fg-3" onClick={() => change(kind)}>
              <WandSparkles /> Continue from this
            </Button>
          )}
          {picture && canAnimate && (latest || !studio) && (
            <Button size="sm" className="px-1.5 text-fg-3" onClick={() => change("video")}>
              <Clapperboard /> Make a video
            </Button>
          )}
          <span className={picture || studio ? "ml-auto flex" : "flex"}>
            <Action label="Save a copy" icon={Download} onClick={() => void save()} />
            {picture && <Action label="Copy" icon={Copy} onClick={() => void copyPicture(file)} />}
            {!!chat?.projectIds.length && (
              <Action
                label="Add to the project"
                icon={FolderPlus}
                onClick={() => toProject(chat.projectIds[0])}
              />
            )}
            <Action label="Show in folder" icon={FolderOpen} onClick={() => void reveal()} />
          </span>
        </figcaption>
        {studio &&
          (editing ? (
            <PromptEditor
              start={prompt}
              onCancel={() => setEditing(false)}
              onMake={(value) => {
                setEditing(false);
                again(value);
              }}
            />
          ) : (
            <PromptLine
              prompt={prompt}
              helper={helper}
              again={how === "again"}
              kind={kind}
              onEdit={() => setEditing(true)}
            />
          ))}
      </figure>
    </ContextActions>
  );
}

async function makeAgain(
  chatId: string,
  messageId: string,
  { from, how, prompt }: Partial<Pick<MediaPart, "from" | "how">> & { prompt: string },
  literal: string,
) {
  const list = useChats.getState().messages[chatId] ?? [];
  const at = list.findIndex((m) => m.id === messageId);
  const asked = list.slice(0, at).findLast((m) => m.role === "user");
  const create = orderIn(asked);
  if (!create || !literal.trim()) return;
  const images = (asked?.parts ?? []).flatMap((p) =>
    p.type === "image" && p.data ? [{ mediaType: p.mediaType, data: p.data, name: p.name }] : [],
  );
  const base: MediaBase = from && how === "changed" ? { file: from } : "fresh";
  const chat = useChats.getState().chats.find((c) => c.id === chatId);
  const text = literal === prompt ? "Another one" : literal;
  if (chat && chat.status !== "idle" && chat.status !== "error") {
    toast.info("Wait until this one is done.");
    return;
  }
  window.dispatchEvent(new Event("zown:latest"));
  await useChats.getState().send(text, { images, files: [], create, base, literal });
}

function PromptLine({
  prompt,
  helper,
  again,
  kind,
  onEdit,
}: {
  prompt: string;
  helper?: string;
  again: boolean;
  kind: MediaKind;
  onEdit: () => void;
}) {
  const [open, setOpen] = useState(false);
  const ctx = useContext(MessageCtx);
  const maker = useMediaModel(
    ctx?.providerId && ctx.model ? { providerId: ctx.providerId, modelId: ctx.model } : undefined,
  );
  return (
    <div className="group/prompt pb-1 text-2xs leading-relaxed text-fg-3">
      {again && kind === "image" && maker && !maker.edits && (
        <p className="pb-1 text-fg-2">
          {maker.name} can't change an image, so this is a new one from the full description.
        </p>
      )}
      <button
        type="button"
        aria-expanded={open}
        title={open ? "Show less" : "Show the whole prompt"}
        onClick={() => window.getSelection()?.toString() || setOpen(!open)}
        className={cn(
          "selectable block w-full text-left transition-colors hover:text-fg-2",
          !open && "line-clamp-2",
        )}
      >
        {prompt}
      </button>
      <div className="flex items-center gap-2 pt-0.5">
        <button
          type="button"
          onClick={onEdit}
          className="flex items-center gap-1 text-fg-2 underline-offset-2 hover:text-fg hover:underline"
        >
          <Pencil className="size-3" strokeWidth={2} /> Edit prompt
        </button>
        {helper && <span className="text-fg-4">Written by {helper}</span>}
      </div>
    </div>
  );
}

function PromptEditor({
  start,
  onCancel,
  onMake,
}: {
  start: string;
  onCancel: () => void;
  onMake: (value: string) => void;
}) {
  const [value, setValue] = useState(start);
  return (
    <div className="rounded-card bg-surface-2 p-2 shadow-[0_0_0_1px_var(--line-2)]">
      <textarea
        autoFocus
        rows={5}
        aria-label="Prompt"
        value={value}
        onChange={(e) => setValue(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Escape") onCancel();
          if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault();
            onMake(value.trim());
          }
        }}
        className="block w-full resize-none bg-transparent px-1.5 py-1 text-ui leading-relaxed text-fg outline-none"
      />
      <div className="flex justify-end gap-1.5">
        <Button size="sm" onClick={onCancel}>
          Cancel
        </Button>
        <Button
          size="sm"
          variant="secondary"
          disabled={!value.trim()}
          onClick={() => onMake(value.trim())}
        >
          Make it
        </Button>
      </div>
    </div>
  );
}

function Action({
  label,
  icon: Icon,
  onClick,
}: {
  label: string;
  icon: typeof Copy;
  onClick: () => void;
}) {
  return (
    <Tip label={label}>
      <button
        type="button"
        aria-label={label}
        onClick={onClick}
        className="grid size-7 place-items-center rounded-ctl text-fg-4 transition-colors hover:bg-glass-2 hover:text-fg"
      >
        <Icon className="size-3.5" strokeWidth={1.8} />
      </button>
    </Tip>
  );
}
