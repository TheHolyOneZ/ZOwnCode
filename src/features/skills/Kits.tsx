import { Boxes, Pencil, Plus, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { FIELD, LIST, ROW, SectionHead, Tick } from "@/components/ui/page";
import { Tip } from "@/components/ui/tooltip";
import { cn } from "@/lib/cn";
import type { Kit } from "@/lib/types";
import { emptyKit, useKits } from "@/stores/kits";
import { useSkills } from "@/stores/skills";
import { PackGallery } from "./Packs";

export function KitsSection() {
  const kits = useKits((s) => s.kits);
  const skills = useSkills((s) => s.skills);
  const [editing, setEditing] = useState<Kit | null>(null);
  useEffect(() => {
    void useKits.getState().load();
  }, []);
  const names = (k: Kit) =>
    k.skills
      .map((id) => skills.find((s) => s.id === id)?.name)
      .filter(Boolean)
      .join(", ");

  return (
    <section className="mt-9">
      <SectionHead
        title="Kits"
        action={
          <Button variant="secondary" size="sm" onClick={() => setEditing(emptyKit())}>
            <Plus />
            New kit
          </Button>
        }
      />
      <p className="max-w-[72ch] text-ui leading-relaxed text-fg-3">
        A kit bundles skills, MCP servers and instructions for one kind of work. Attach it to a
        project and every chat there gets them.
      </p>
      {kits.length > 0 && (
        <div className={cn(LIST, "mt-3")}>
          {kits.map((k) => (
            <div
              key={k.id}
              className={cn(
                ROW,
                "group flex items-center gap-3.5 px-4 py-2.5 transition-colors hover:bg-glass",
              )}
            >
              <span className="grid size-7 shrink-0 place-items-center rounded-ctl bg-glass-2 text-fg-2">
                <Boxes className="size-4" strokeWidth={1.8} />
              </span>
              <div className="min-w-0 flex-1">
                <div className="truncate text-ui font-medium text-fg">{k.name}</div>
                <div className="mt-0.5 truncate text-2xs text-fg-3">
                  {[
                    names(k) || (k.skills.length > 0 && `${k.skills.length} skills`),
                    k.mcp.length > 0 &&
                      `${k.mcp.length} MCP ${k.mcp.length === 1 ? "server" : "servers"}`,
                    k.instructions.trim() && "instructions",
                  ]
                    .filter(Boolean)
                    .join(", ") ||
                    k.description ||
                    "Empty"}
                </div>
              </div>
              <div className="flex gap-0.5 opacity-0 transition-opacity group-hover:opacity-100 focus-within:opacity-100">
                <Tip label="Edit kit">
                  <Button
                    size="icon-sm"
                    variant="subtle"
                    aria-label="Edit kit"
                    onClick={() => setEditing(k)}
                  >
                    <Pencil />
                  </Button>
                </Tip>
                <Tip label="Delete kit">
                  <Button
                    size="icon-sm"
                    variant="subtle"
                    aria-label="Delete kit"
                    onClick={() => void useKits.getState().remove(k.id)}
                  >
                    <Trash2 />
                  </Button>
                </Tip>
              </div>
            </div>
          ))}
        </div>
      )}
      <PackGallery />
      <KitDialog kit={editing} onClose={() => setEditing(null)} />
    </section>
  );
}

function Pick({
  label,
  hint,
  on,
  onToggle,
}: {
  label: string;
  hint?: string;
  on: boolean;
  onToggle: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onToggle}
      aria-pressed={on}
      className={cn(
        "flex min-w-0 items-start gap-2.5 rounded-ctl px-2.5 py-2 text-left transition-colors",
        on ? "bg-glass-2" : "hover:bg-glass",
      )}
    >
      <Tick on={on} className="mt-px" />
      <span className="min-w-0">
        <span className="block truncate text-ui text-fg">{label}</span>
        {hint && <span className="line-clamp-1 text-2xs text-fg-3">{hint}</span>}
      </span>
    </button>
  );
}

export function KitDialog({ kit, onClose }: { kit: Kit | null; onClose: () => void }) {
  const skills = useSkills((s) => s.skills);
  const servers = useKits((s) => s.servers);
  const [draft, setDraft] = useState<Kit>(emptyKit());
  useEffect(() => {
    if (kit) setDraft(kit);
  }, [kit]);
  const flip = (key: "skills" | "mcp", id: string) =>
    setDraft((d) => ({
      ...d,
      [key]: d[key].includes(id) ? d[key].filter((x) => x !== id) : [...d[key], id],
    }));
  const save = async () => {
    if (await useKits.getState().save(draft)) onClose();
  };

  return (
    <Dialog open={kit !== null} onOpenChange={(o) => !o && onClose()}>
      <DialogContent className="flex max-h-[86vh] w-[min(640px,92vw)] flex-col overflow-hidden">
        <div className="border-b border-line px-6 pt-5 pb-4">
          <DialogTitle className="text-[15px] font-medium text-fg">
            {kit?.id ? "Edit kit" : "New kit"}
          </DialogTitle>
          <DialogDescription className="mt-1 text-ui text-fg-3">
            Everything here turns on for chats in projects that use this kit.
          </DialogDescription>
        </div>
        <div className="flex min-h-0 flex-1 flex-col gap-5 overflow-y-auto px-6 py-5">
          <div className="grid gap-2 sm:grid-cols-[1fr_1.4fr]">
            <input
              value={draft.name}
              onChange={(e) => setDraft({ ...draft, name: e.target.value })}
              placeholder="Name, like React + TS"
              className={cn(FIELD, "h-8")}
            />
            <input
              value={draft.description}
              onChange={(e) => setDraft({ ...draft, description: e.target.value })}
              placeholder="What it's for (optional)"
              className={cn(FIELD, "h-8")}
            />
          </div>
          <div>
            <h3 className="mb-1.5 text-ui font-medium text-fg">Skills</h3>
            {skills.length === 0 ? (
              <p className="text-ui text-fg-3">No skills installed yet. Add some above first.</p>
            ) : (
              <div className="grid gap-1 sm:grid-cols-2">
                {skills.map((s) => (
                  <Pick
                    key={s.id}
                    label={s.name}
                    hint={s.description}
                    on={draft.skills.includes(s.id)}
                    onToggle={() => flip("skills", s.id)}
                  />
                ))}
              </div>
            )}
          </div>
          {servers.length > 0 && (
            <div>
              <h3 className="mb-1.5 text-ui font-medium text-fg">MCP servers</h3>
              <div className="grid gap-1 sm:grid-cols-2">
                {servers.map((s) => (
                  <Pick
                    key={s.id}
                    label={s.name}
                    hint={s.enabled ? "Already on everywhere" : s.command}
                    on={draft.mcp.includes(s.id)}
                    onToggle={() => flip("mcp", s.id)}
                  />
                ))}
              </div>
            </div>
          )}
          <div>
            <h3 className="mb-1.5 text-ui font-medium text-fg">Instructions</h3>
            <textarea
              value={draft.instructions}
              onChange={(e) => setDraft({ ...draft, instructions: e.target.value })}
              rows={4}
              placeholder="Conventions for this stack, like: use TSX, prefer GSAP timelines, Tailwind for styling."
              className={cn(FIELD, "w-full resize-y py-2 leading-relaxed")}
            />
          </div>
        </div>
        <div className="flex justify-end gap-2 border-t border-line px-6 py-3.5">
          <Button variant="ghost" size="sm" onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            size="sm"
            onClick={() => void save()}
            disabled={!draft.name.trim()}
          >
            Save kit
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
