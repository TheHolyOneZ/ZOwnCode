import {
  ChevronDown,
  Clapperboard,
  ImageIcon,
  ImagePlus,
  Plus,
  RectangleHorizontal,
  RectangleVertical,
  Square,
  X,
} from "lucide-react";
import {
  Menu,
  MenuContent,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuTrigger,
} from "@/components/ui/menu";
import { Tip } from "@/components/ui/tooltip";
import { cn } from "@/lib/cn";
import { A_WORD, costLine, lengths, sameMedia } from "@/lib/media";
import type { MediaKind, MediaRequest, MediaShape } from "@/lib/types";
import { useMedia, useMediaModel } from "@/stores/media";
import { useUi } from "@/stores/ui";

const SHAPES: { value: MediaShape; label: string; icon: typeof Square }[] = [
  { value: "square", label: "Square", icon: Square },
  { value: "wide", label: "Wide", icon: RectangleHorizontal },
  { value: "tall", label: "Tall", icon: RectangleVertical },
];

const PILL =
  "flex h-7 items-center gap-1.5 rounded-ctl px-2 text-ui text-fg-2 transition-colors hover:bg-glass-2 hover:text-fg data-[state=open]:bg-glass-2";

const none: never[] = [];

const KINDS: { value: MediaKind; label: string; icon: typeof Square }[] = [
  { value: "image", label: "Image", icon: ImageIcon },
  { value: "video", label: "Video", icon: Clapperboard },
];

function Kinds({ value, onPick }: { value: MediaKind; onPick: (kind: MediaKind) => void }) {
  return (
    <fieldset className="mr-2 flex shrink-0 rounded-ctl border-0 bg-well p-0.5">
      <legend className="sr-only">What to make</legend>
      {KINDS.map((k) => (
        <button
          key={k.value}
          type="button"
          aria-pressed={value === k.value}
          onClick={() => value !== k.value && onPick(k.value)}
          className={cn(
            "flex h-6 items-center gap-1.5 rounded-[5px] px-2 text-ui transition-colors",
            value === k.value ? "bg-surface-4 text-fg" : "text-fg-3 hover:text-fg",
          )}
        >
          <k.icon className={cn("size-3.5", value === k.value && "text-iris")} strokeWidth={1.9} />
          {k.label}
        </button>
      ))}
    </fieldset>
  );
}

export function CreateMenu({ onPick }: { onPick: (kind: MediaKind) => void }) {
  return (
    <Menu>
      <Tip label="Make an image or video in this chat" side="top">
        <MenuTrigger asChild>
          <button
            type="button"
            aria-label="Image / video"
            className="flex h-7 min-w-7 shrink-0 items-center justify-center gap-1.5 rounded-ctl px-1.5 text-ui whitespace-nowrap text-fg-3 transition-colors hover:bg-glass-2 hover:text-fg data-[state=open]:bg-glass-2 data-[state=open]:text-fg @max-[400px]:hidden @[740px]:px-2"
          >
            <ImagePlus className="size-4 shrink-0" strokeWidth={1.8} />
            <span className="hidden @[740px]:inline">Image / video</span>
          </button>
        </MenuTrigger>
      </Tip>
      <MenuContent side="top" onCloseAutoFocus={(e) => e.preventDefault()}>
        <MenuItem onSelect={() => onPick("image")}>
          <ImageIcon /> Make an image
        </MenuItem>
        <MenuItem onSelect={() => onPick("video")}>
          <Clapperboard /> Make a video
        </MenuItem>
      </MenuContent>
    </Menu>
  );
}

export function CreateBar({
  id,
  order,
  fromPicture,
  follows = false,
  steady = false,
}: {
  id: string;
  order: MediaRequest;
  fromPicture: boolean;
  follows?: boolean;
  steady?: boolean;
}) {
  const all = useMedia((s) => s.overview?.models ?? none);
  const model = useMediaModel(order);
  const { change, pick, end, begin } = useMedia.getState();
  const models = all.filter((m) => m.kind === order.kind);
  const shapes = order.kind === "video" ? SHAPES.slice(1) : SHAPES;
  const Icon = order.kind === "video" ? Clapperboard : ImageIcon;
  const times = lengths(model);
  return (
    <section
      aria-label={`Make ${A_WORD[order.kind]}`}
      className={cn(
        "flex items-center gap-0.5 border-b border-line py-1.5",
        steady ? "pr-3 pl-1.5" : "pr-1.5 pl-3.5",
      )}
    >
      {steady ? (
        <Kinds value={order.kind} onPick={(kind) => void begin(id, kind)} />
      ) : (
        <Icon className="mr-2 size-4 shrink-0 text-iris" strokeWidth={1.8} />
      )}
      <Menu>
        <MenuTrigger asChild>
          <button type="button" className={cn(PILL, "-ml-1 min-w-0")}>
            <span className="truncate">{model?.name ?? "Choose a model"}</span>
            <ChevronDown className="size-3.5 shrink-0 text-fg-4" />
          </button>
        </MenuTrigger>
        <MenuContent side="top" className="w-[300px]">
          <MenuRadioGroup
            value={`${order.providerId}/${order.modelId}`}
            onValueChange={(v) => {
              const next = models.find((m) => `${m.providerId}/${m.modelId}` === v);
              if (next) pick(id, next);
            }}
          >
            {models.map((m) => {
              const cannot = fromPicture && !m.edits;
              return (
                <MenuRadioItem
                  key={`${m.providerId}/${m.modelId}`}
                  value={`${m.providerId}/${m.modelId}`}
                  disabled={cannot && !sameMedia(m, order)}
                  className="h-auto items-start py-2"
                >
                  <span className="flex min-w-0 flex-col gap-0.5">
                    <span className="truncate text-fg">{m.name}</span>
                    <span className="truncate text-2xs text-fg-3">
                      {cannot
                        ? "Can't work from an image"
                        : m.local
                          ? costLine(m)
                          : `${m.source}. ${costLine(m, order.seconds)}`}
                      {follows &&
                        !cannot &&
                        !m.edits &&
                        ". Can't change images, only make new ones"}
                    </span>
                  </span>
                </MenuRadioItem>
              );
            })}
          </MenuRadioGroup>
          <MenuSeparator />
          <MenuItem onSelect={() => useUi.setState({ view: "models", modelsTab: "media" })}>
            <Plus /> Get more models
          </MenuItem>
        </MenuContent>
      </Menu>
      <fieldset className="ml-1 flex border-0 p-0">
        <legend className="sr-only">Shape</legend>
        {shapes.map((s) => {
          const on = order.shape === s.value;
          return (
            <Tip key={s.value} label={s.label} side="top">
              <button
                type="button"
                aria-pressed={on}
                aria-label={s.label}
                onClick={() => change(id, { shape: s.value })}
                className={cn(
                  "grid size-7 place-items-center rounded-ctl transition-colors",
                  on ? "bg-glass-2 text-fg" : "text-fg-4 hover:text-fg-2",
                )}
              >
                <s.icon className="size-4" strokeWidth={1.8} />
              </button>
            </Tip>
          );
        })}
      </fieldset>
      {times.length > 0 && (
        <Menu>
          <MenuTrigger asChild>
            <button type="button" className={cn(PILL, "ml-1 tabular-nums")}>
              {order.seconds} seconds
              <ChevronDown className="size-3.5 text-fg-4" />
            </button>
          </MenuTrigger>
          <MenuContent side="top" className="min-w-[140px]">
            <MenuRadioGroup
              value={String(order.seconds)}
              onValueChange={(v) => change(id, { seconds: Number(v) })}
            >
              {times.map((n) => (
                <MenuRadioItem key={n} value={String(n)}>
                  {n} seconds
                </MenuRadioItem>
              ))}
            </MenuRadioGroup>
          </MenuContent>
        </Menu>
      )}
      <span className="ml-auto truncate pl-2 text-2xs text-fg-3 tabular-nums">
        {model && costLine(model, order.seconds)}
      </span>
      {!steady && (
        <Tip label="Back to writing" side="top">
          <button
            type="button"
            aria-label="Back to writing"
            onClick={() => end(id)}
            className="grid size-7 shrink-0 place-items-center rounded-ctl text-fg-4 transition-colors hover:bg-glass-2 hover:text-fg"
          >
            <X className="size-4" strokeWidth={1.8} />
          </button>
        </Tip>
      )}
    </section>
  );
}
