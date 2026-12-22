import { Sparkles } from "lucide-react";
import { useState } from "react";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Switch } from "@/components/ui/switch";
import { Tip } from "@/components/ui/tooltip";
import { cn } from "@/lib/cn";
import { ipc } from "@/lib/ipc";
import type { Chat, ChatTools } from "@/lib/types";
import { useKits } from "@/stores/kits";
import { useSkills } from "@/stores/skills";

export function ChatSkills({ chat }: { chat: Chat }) {
  const skills = useSkills((s) => s.skills);
  const [open, setOpen] = useState(false);
  const [tools, setTools] = useState<ChatTools>({ add: [], drop: [] });
  const [fromKits, setFromKits] = useState<string[]>([]);

  const load = async () => {
    await useKits.getState().load();
    const [t, ...lists] = await Promise.all([
      ipc.chatTools(chat.id),
      ...chat.projectIds.map((p) => ipc.projectKits(p)),
    ]);
    const ids = new Set(lists.flat());
    setTools(t as ChatTools);
    setFromKits(
      useKits
        .getState()
        .kits.filter((k) => ids.has(k.id))
        .flatMap((k) => k.skills),
    );
  };

  const base = (id: string, enabled: boolean) => enabled || fromKits.includes(id);
  const active = skills.filter(
    (s) => (base(s.id, s.enabled) || tools.add.includes(s.id)) && !tools.drop.includes(s.id),
  );
  const flip = (id: string, enabled: boolean, on: boolean) => {
    const next: ChatTools = {
      add: tools.add.filter((x) => x !== id),
      drop: tools.drop.filter((x) => x !== id),
    };
    if (on && !base(id, enabled)) next.add.push(id);
    if (!on && base(id, enabled)) next.drop.push(id);
    setTools(next);
    void ipc.setChatTools(chat.id, next).catch(() => {});
  };

  if (skills.length === 0) return null;
  return (
    <Popover
      open={open}
      onOpenChange={(o) => {
        setOpen(o);
        if (o) void load().catch(() => {});
      }}
    >
      <Tip label="Skills in this chat" side="top">
        <PopoverTrigger asChild>
          <button
            type="button"
            aria-label="Skills in this chat"
            className="flex h-7 items-center gap-1 rounded-ctl px-2 text-ui text-fg-3 transition-colors hover:bg-glass-2 hover:text-fg data-[state=open]:bg-glass-2"
          >
            <Sparkles className="size-3.5" strokeWidth={1.8} />
            {open && <span className="tabular-nums">{active.length}</span>}
          </button>
        </PopoverTrigger>
      </Tip>
      <PopoverContent side="top" align="start" className="w-[320px] p-1.5">
        <div className="px-2.5 pt-1.5 pb-2 text-2xs text-fg-3">
          Skills for this chat only. Project kits and Everywhere skills start on.
        </div>
        <div className="max-h-[320px] overflow-y-auto">
          {skills.map((s) => {
            const on = active.some((a) => a.id === s.id);
            const why = tools.add.includes(s.id)
              ? "added here"
              : tools.drop.includes(s.id)
                ? "off in this chat"
                : fromKits.includes(s.id)
                  ? "from a project kit"
                  : s.enabled
                    ? "on everywhere"
                    : "";
            return (
              <div
                key={s.id}
                className="flex items-center gap-3 rounded-ctl px-2.5 py-1.5 hover:bg-glass"
              >
                <span className="min-w-0 flex-1">
                  <span
                    className={cn(
                      "block truncate font-mono text-[12px]",
                      on ? "text-fg" : "text-fg-3",
                    )}
                  >
                    /{s.name}
                  </span>
                  {why && <span className="block text-2xs text-fg-4">{why}</span>}
                </span>
                <Switch
                  aria-label={`Use ${s.name} in this chat`}
                  checked={on}
                  onCheckedChange={(v) => flip(s.id, s.enabled, v)}
                />
              </div>
            );
          })}
        </div>
      </PopoverContent>
    </Popover>
  );
}
