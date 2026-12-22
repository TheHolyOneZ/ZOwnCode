import { FolderOpen, ImagePlus, MoreHorizontal, Plus, RotateCcw, Upload } from "lucide-react";
import * as m from "motion/react-m";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { DropdownActions } from "@/components/ui/actions";
import { Button } from "@/components/ui/button";
import { Menu, MenuContent, MenuTrigger } from "@/components/ui/menu";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Tip } from "@/components/ui/tooltip";
import { copy } from "@/lib/clipboard";
import { cn } from "@/lib/cn";
import { inTauri } from "@/lib/platform";
import type { Project } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { chatIn, projectActions, reveal } from "./actions";
import { Cover } from "./Cover";
import { pickImage, toCover, toIcon } from "./image";
import { ProjectIcon, projectColor } from "./ProjectIcon";

const EMOJI = [
  "🚀",
  "⚡",
  "🔥",
  "🌙",
  "⭐",
  "🌊",
  "🌿",
  "🍀",
  "🦊",
  "🐙",
  "🦀",
  "🐍",
  "🐳",
  "🦉",
  "🐝",
  "🦄",
  "🎯",
  "🎨",
  "🎮",
  "🎧",
  "📦",
  "🧩",
  "🛠️",
  "⚙️",
  "🧪",
  "🔬",
  "💡",
  "🔒",
  "🔑",
  "📊",
  "📈",
  "🗂️",
  "📝",
  "📚",
  "💬",
  "🌐",
  "☁️",
  "🖥️",
  "📱",
  "🤖",
];
const HUES = [0, 25, 50, 80, 110, 145, 175, 200, 230, 260, 290, 325];

function IconPicker({ project, onDone }: { project: Project; onDone: () => void }) {
  const patch = useChats((s) => s.patchProject);
  const upload = async () => {
    const src = await pickImage("Choose an icon image");
    if (!src) return;
    try {
      await patch(project.id, { icon: await toIcon(src) });
      onDone();
    } catch (e) {
      toast.error(e instanceof Error ? e.message : "That image couldn't be used.");
    }
  };
  return (
    <div className="w-[300px] p-1.5">
      <p className="px-0.5 pb-2 text-2xs text-fg-4">Icon</p>
      <div className="grid grid-cols-8 gap-0.5">
        {EMOJI.map((e) => (
          <button
            key={e}
            type="button"
            onClick={() => void patch(project.id, { icon: e })}
            aria-label={`Use ${e}`}
            className={cn(
              "grid size-8 place-items-center rounded-[7px] text-[17px] transition-colors hover:bg-glass-2",
              project.icon === e && "bg-glass-2 shadow-[inset_0_0_0_1px_var(--line-3)]",
            )}
          >
            {e}
          </button>
        ))}
      </div>
      <div className="mt-2 flex gap-1.5">
        {inTauri && (
          <Button size="xs" variant="secondary" onClick={() => void upload()}>
            <Upload /> Upload image
          </Button>
        )}
        {project.icon && (
          <Button
            size="xs"
            variant="ghost"
            onClick={() => void patch(project.id, { icon: undefined })}
          >
            <RotateCcw /> Use the letter
          </Button>
        )}
      </div>
      <p className="px-0.5 pt-3.5 pb-2 text-2xs text-fg-4">Color</p>
      <div className="grid grid-cols-12 gap-[5px]">
        {HUES.map((h) => (
          <button
            key={h}
            type="button"
            onClick={() => void patch(project.id, { hue: h })}
            aria-label={`Hue ${h}`}
            className={cn(
              "aspect-square w-full rounded-[6px] transition-shadow",
              Math.abs(project.hue - h) < 6
                ? "shadow-[0_0_0_2px_var(--bg),0_0_0_3.5px_var(--fg-2)]"
                : "hover:shadow-[0_0_0_2px_var(--bg),0_0_0_3.5px_var(--line-3)]",
            )}
            style={{ background: projectColor(h) }}
          />
        ))}
      </div>
    </div>
  );
}

function Name({ project }: { project: Project }) {
  const patch = useChats((s) => s.patchProject);
  const [editing, setEditing] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (editing) input.current?.select();
  }, [editing]);
  const commit = (value: string) => {
    setEditing(false);
    const name = value.trim();
    if (name && name !== project.name) void patch(project.id, { name });
  };
  const type = "text-[26px] leading-8 font-semibold tracking-[-0.015em] text-ink";
  if (editing) {
    return (
      <input
        ref={input}
        defaultValue={project.name}
        aria-label="Project name"
        onBlur={(e) => commit(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter") commit(e.currentTarget.value);
          if (e.key === "Escape") setEditing(false);
        }}
        className={cn(
          type,
          "-mx-1.5 w-full min-w-0 rounded-ctl bg-glass-2 px-1.5 outline-none ring-1 ring-line-3",
        )}
      />
    );
  }
  return (
    <Tip label="Rename">
      <button
        type="button"
        onClick={() => setEditing(true)}
        className={cn(
          type,
          "-mx-1.5 min-w-0 truncate rounded-ctl px-1.5 text-left transition-colors hover:bg-glass",
        )}
      >
        {project.name}
      </button>
    </Tip>
  );
}

export function ProjectHeader({ project, files }: { project: Project; files?: number }) {
  const setCover = useChats((s) => s.setProjectCover);
  const [picking, setPicking] = useState(false);

  const changeCover = async () => {
    const src = await pickImage("Choose a cover image");
    if (!src) return;
    try {
      await setCover(project.id, await toCover(src));
    } catch (e) {
      toast.error(e instanceof Error ? e.message : "That image couldn't be used.");
    }
  };

  return (
    <header>
      <Cover project={project}>
        {inTauri && (
          <div className="absolute top-3 right-3 flex gap-1.5 opacity-0 transition-opacity group-hover/cover:opacity-100 focus-within:opacity-100">
            {project.coverAt && (
              <Button
                size="xs"
                variant="secondary"
                className="bg-float hover:bg-surface-4"
                onClick={() => void setCover(project.id, null)}
              >
                <RotateCcw /> Generated cover
              </Button>
            )}
            <Button
              size="xs"
              variant="secondary"
              className="bg-float hover:bg-surface-4"
              onClick={() => void changeCover()}
            >
              <ImagePlus /> {project.coverAt ? "Change cover" : "Add a cover"}
            </Button>
          </div>
        )}
      </Cover>

      <div className="relative flex items-start gap-4 px-5">
        <Popover open={picking} onOpenChange={setPicking}>
          <PopoverTrigger asChild>
            <m.button
              type="button"
              aria-label="Change icon and color"
              initial={{ scale: 0.9, opacity: 0 }}
              animate={{ scale: 1, opacity: 1 }}
              transition={{ type: "spring", stiffness: 380, damping: 26, delay: 0.08 }}
              className="-mt-7 shrink-0 rounded-[19px] bg-desk p-1 transition-transform hover:scale-[1.03]"
            >
              <ProjectIcon project={project} size={64} />
            </m.button>
          </PopoverTrigger>
          <PopoverContent side="bottom" align="start" className="p-2">
            <IconPicker project={project} onDone={() => setPicking(false)} />
          </PopoverContent>
        </Popover>

        <div className="flex min-w-0 flex-1 items-start justify-between gap-4 pt-3">
          <div className="min-w-0">
            <Name project={project} />
            <p className="mt-0.5 flex min-w-0 items-center gap-2.5 text-ui text-fg-3">
              <Tip label="Copy path">
                <button
                  type="button"
                  onClick={() => copy(project.path, "Path copied")}
                  className="min-w-0 truncate font-mono text-[12px] transition-colors hover:text-fg-2"
                >
                  {project.path}
                </button>
              </Tip>
              {files !== undefined && files > 0 && (
                <span className="shrink-0 text-2xs text-fg-4">
                  {files.toLocaleString()} {files === 1 ? "file" : "files"}
                </span>
              )}
            </p>
          </div>
          <div className="flex shrink-0 items-center gap-1.5 pt-0.5">
            {inTauri && (
              <Tip label="Show in file manager">
                <Button
                  size="icon"
                  variant="secondary"
                  aria-label="Show in file manager"
                  onClick={() => reveal(project.id)}
                >
                  <FolderOpen />
                </Button>
              </Tip>
            )}
            <Menu>
              <MenuTrigger asChild>
                <Button size="icon" variant="secondary" aria-label="More project actions">
                  <MoreHorizontal />
                </Button>
              </MenuTrigger>
              <MenuContent align="end" className="min-w-[220px]">
                <DropdownActions
                  actions={[
                    {
                      label: "Change icon and color",
                      icon: ImagePlus,
                      onSelect: () => setTimeout(() => setPicking(true), 0),
                    },
                    inTauri && {
                      label: project.coverAt ? "Change cover" : "Add a cover",
                      icon: ImagePlus,
                      onSelect: () => void changeCover(),
                    },
                    "-",
                    ...projectActions(project, { onPage: true }).filter(
                      (a) =>
                        !(a && typeof a === "object" && "label" in a && a.label === "New chat"),
                    ),
                  ]}
                />
              </MenuContent>
            </Menu>
            <Button variant="primary" size="sm" onClick={() => chatIn(project.id)}>
              <Plus /> New chat
            </Button>
          </div>
        </div>
      </div>
    </header>
  );
}
