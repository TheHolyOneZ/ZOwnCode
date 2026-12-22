import { Check, ChevronDown, Laptop, WandSparkles, X } from "lucide-react";
import { useMemo } from "react";
import {
  Menu,
  MenuContent,
  MenuLabel,
  MenuRadioGroup,
  MenuRadioItem,
  MenuTrigger,
} from "@/components/ui/menu";
import { Popover, PopoverClose, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Tip } from "@/components/ui/tooltip";
import { Thumb } from "@/features/media/Thumb";
import { cn } from "@/lib/cn";
import type { MadeHere } from "@/lib/media";
import type { MediaHelper, ModelInfo } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { useMedia } from "@/stores/media";

const ICON =
  "grid size-7 shrink-0 place-items-center rounded-ctl text-fg-4 transition-colors hover:bg-glass-2 hover:text-fg";

const about = (x: MadeHere) => (x.asked === "Another one" ? x.prompt : x.asked) || x.prompt;

export function ContinueStrip({
  id,
  made,
  from,
  changes,
  maker,
}: {
  id: string;
  made: MadeHere[];
  from: MadeHere | undefined;
  changes: boolean;
  maker?: string;
}) {
  const { continueFrom } = useMedia.getState();
  if (made.length === 0) return null;
  if (!from) {
    return (
      <div className="flex h-9 items-center gap-1.5 border-b border-line pr-1.5 pl-3.5 text-ui text-fg-3">
        Starts something new
        <button
          type="button"
          onClick={() => continueFrom(id, undefined)}
          className="ml-auto h-7 rounded-ctl px-2 text-fg-2 transition-colors hover:bg-glass-2 hover:text-fg"
        >
          Continue from the last one
        </button>
      </div>
    );
  }
  return (
    <div className="flex items-center gap-2.5 border-b border-line py-1.5 pr-1.5 pl-3">
      <Popover>
        <PopoverTrigger asChild>
          <button
            type="button"
            disabled={made.length < 2}
            className="group/base flex min-w-0 flex-1 items-center gap-2.5 rounded-ctl text-left"
          >
            <Thumb kind={from.kind} file={from.file} className="size-9 shrink-0 rounded-[5px]" />
            <span className="min-w-0">
              <span className="flex items-center gap-1 text-ui text-fg">
                {changes ? "Continues from this one" : "Makes a new one like this"}
                {made.length > 1 && (
                  <ChevronDown className="size-3.5 text-fg-4 group-hover/base:text-fg" />
                )}
              </span>
              <span className="block truncate text-2xs text-fg-3">
                {changes ? about(from) : `${maker ?? "This model"} can't change images`}
              </span>
            </span>
          </button>
        </PopoverTrigger>
        <PopoverContent className="w-[328px] p-2">
          <p className="px-1 pt-0.5 pb-2 text-2xs text-fg-3">Continue from</p>
          <div className="grid grid-cols-4 gap-1.5">
            {made.toReversed().map((x) => (
              <PopoverClose key={x.file} asChild>
                <button
                  type="button"
                  title={about(x)}
                  aria-label={about(x)}
                  aria-pressed={x.file === from.file}
                  onClick={() => continueFrom(id, { file: x.file })}
                  className="relative aspect-square overflow-hidden rounded-[6px] outline-offset-2"
                >
                  <Thumb kind={x.kind} file={x.file} className="size-full" />
                  {x.file === from.file && (
                    <span className="absolute right-1 bottom-1 grid size-4 place-items-center rounded-[4px] bg-iris text-on-accent">
                      <Check className="size-3" strokeWidth={3} />
                    </span>
                  )}
                </button>
              </PopoverClose>
            ))}
          </div>
        </PopoverContent>
      </Popover>
      <Tip label="Start something new instead" side="top">
        <button
          type="button"
          aria-label="Start something new instead"
          onClick={() => continueFrom(id, "fresh")}
          className={ICON}
        >
          <X className="size-4" strokeWidth={1.8} />
        </button>
      </Tip>
    </div>
  );
}

const keyOf = (h: MediaHelper) =>
  typeof h === "string" ? h : `${h.model.providerId}/${h.model.modelId}`;
const isHere = (m: ModelInfo) => m.providerKind === "ollama" || m.providerKind === "local";

export function HelperMenu() {
  const helper = useMedia((s) => s.overview?.helper ?? "auto");
  const name = useMedia((s) => s.overview?.helperName);
  const all = useChats((s) => s.models);
  const usual = useChats((s) => s.defaultModel);
  const models = useMemo(
    () =>
      all
        .filter((m) => m.providerKind !== "acp")
        .filter(
          (m) =>
            isHere(m) ||
            m.favorite ||
            (m.providerId === usual?.providerId && m.modelId === usual.modelId) ||
            keyOf(helper) === `${m.providerId}/${m.modelId}`,
        )
        .sort((a, b) => Number(isHere(b)) - Number(isHere(a)))
        .slice(0, 14),
    [all, usual, helper],
  );
  const pick = (v: string) => {
    const { setHelper } = useMedia.getState();
    if (v === "auto" || v === "off") return void setHelper(v);
    const m = models.find((x) => `${x.providerId}/${x.modelId}` === v);
    if (m) void setHelper({ model: { providerId: m.providerId, modelId: m.modelId } });
  };
  return (
    <Menu>
      <Tip
        label="Turns “good, but darker” into a full prompt, using what was made before. You can read and change it under every result."
        side="top"
      >
        <MenuTrigger asChild>
          <button
            type="button"
            className="flex h-7 min-w-0 items-center gap-1.5 rounded-ctl px-2 text-ui text-fg-3 transition-colors hover:bg-glass-2 hover:text-fg data-[state=open]:bg-glass-2"
          >
            <WandSparkles
              className={cn("size-3.5 shrink-0", name && "text-iris")}
              strokeWidth={1.8}
            />
            <span className="truncate">
              {name ? `Prompt helper: ${name}` : "Prompt helper is off"}
            </span>
          </button>
        </MenuTrigger>
      </Tip>
      <MenuContent side="top" className="w-[290px]">
        <MenuRadioGroup value={keyOf(helper)} onValueChange={pick}>
          <Choice
            value="auto"
            title="Automatic"
            detail="A model on this computer if there is one"
          />
          <Choice value="off" title="Off" detail="Sends your words the way you wrote them" />
          {models.length > 0 && <MenuLabel>Always use</MenuLabel>}
          {models.map((m) => (
            <MenuRadioItem
              key={`${m.providerId}/${m.modelId}`}
              value={`${m.providerId}/${m.modelId}`}
            >
              <span className="min-w-0 flex-1 truncate">{m.label}</span>
              {isHere(m) && <Laptop className="size-3.5 text-fg-4" strokeWidth={1.8} />}
            </MenuRadioItem>
          ))}
        </MenuRadioGroup>
      </MenuContent>
    </Menu>
  );
}

function Choice({ value, title, detail }: { value: string; title: string; detail: string }) {
  return (
    <MenuRadioItem value={value} className="h-auto items-start py-2">
      <span className="flex min-w-0 flex-col gap-0.5">
        <span className="text-fg">{title}</span>
        <span className="text-2xs text-fg-3">{detail}</span>
      </span>
    </MenuRadioItem>
  );
}
