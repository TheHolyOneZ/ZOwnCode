import { Boxes, Loader2 } from "lucide-react";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { LIST, ROW, SectionHead } from "@/components/ui/page";
import { Switch } from "@/components/ui/switch";
import { installPack, suggestedPacks } from "@/features/skills/Packs";
import { cn } from "@/lib/cn";
import { errorMessage, ipc } from "@/lib/ipc";
import type { Project, ProjectOverview } from "@/lib/types";
import { useKits } from "@/stores/kits";
import { useSkills } from "@/stores/skills";
import { useUi } from "@/stores/ui";

export function Tools({ project, overview }: { project: Project; overview?: ProjectOverview }) {
  const kits = useKits((s) => s.kits);
  const skills = useSkills((s) => s.skills);
  const [attached, setAttached] = useState<string[]>([]);
  const [busy, setBusy] = useState<string | null>(null);

  useEffect(() => {
    void useKits.getState().load();
    ipc
      .projectKits(project.id)
      .then(setAttached)
      .catch(() => {});
  }, [project.id]);

  const save = async (next: string[]) => {
    const before = attached;
    setAttached(next);
    try {
      await ipc.setProjectKits(project.id, next);
    } catch (e) {
      setAttached(before);
      toast.error(errorMessage(e));
    }
  };
  const flip = (id: string, on: boolean) =>
    void save(on ? [...attached, id] : attached.filter((k) => k !== id));

  const everywhere = skills.filter((s) => s.enabled);
  const fromKits = skills.filter(
    (s) => !s.enabled && kits.some((k) => attached.includes(k.id) && k.skills.includes(s.id)),
  );
  const langs = overview?.languages.map((l) => l.name) ?? [];
  const suggestions = suggestedPacks(langs).filter(
    (p) => !kits.some((k) => k.name === p.name && attached.includes(k.id)),
  );

  const addPack = async (id: string) => {
    const pack = suggestions.find((p) => p.id === id);
    if (!pack) return;
    setBusy(id);
    try {
      const kitId = kits.find((k) => k.name === pack.name)?.id ?? (await installPack(pack));
      if (kitId) {
        await save([...new Set([...attached, kitId])]);
        toast.success(`${pack.name} is on for ${project.name}`);
      }
    } finally {
      setBusy(null);
    }
  };

  return (
    <div className="flex flex-col gap-6">
      {suggestions.length > 0 && (
        <div
          className={cn(
            LIST,
            "flex flex-wrap items-center justify-between gap-x-6 gap-y-2.5 px-4 py-3",
          )}
        >
          <p className="text-ui text-fg-2">
            This project is mostly {langs.slice(0, 2).join(" and ")}. These kits fit it.
          </p>
          <div className="flex flex-wrap gap-2">
            {suggestions.map((p) => (
              <Button
                key={p.id}
                size="sm"
                variant="secondary"
                disabled={busy !== null}
                onClick={() => void addPack(p.id)}
              >
                {busy === p.id && <Loader2 className="animate-spin" />}
                {kits.some((k) => k.name === p.name) ? "Use" : "Add"} {p.name}
              </Button>
            ))}
          </div>
        </div>
      )}

      <div>
        <SectionHead
          title="Kits"
          note="Switched on for every chat in this project"
          action={
            <Button size="xs" variant="ghost" onClick={() => useUi.getState().setView("skills")}>
              Make or edit kits
            </Button>
          }
        />
        {kits.length === 0 ? (
          <p className="text-ui text-fg-3">
            No kits yet. Make one on the Skills page, or add a ready-made one there.
          </p>
        ) : (
          <div className={LIST}>
            {kits.map((k) => (
              <div key={k.id} className={cn(ROW, "flex items-center gap-3 px-4 py-2.5")}>
                <Boxes className="size-4 shrink-0 text-fg-3" strokeWidth={1.8} />
                <span className="min-w-0 flex-1">
                  <span className="block truncate text-ui text-fg">{k.name}</span>
                  <span className="block truncate text-2xs text-fg-3">
                    {k.skills.length} {k.skills.length === 1 ? "skill" : "skills"}
                    {k.mcp.length > 0 &&
                      `, ${k.mcp.length} MCP ${k.mcp.length === 1 ? "server" : "servers"}`}
                    {k.instructions.trim() && ", instructions"}
                  </span>
                </span>
                <Switch
                  aria-label={`Use ${k.name} in ${project.name}`}
                  checked={attached.includes(k.id)}
                  onCheckedChange={(on) => flip(k.id, on)}
                />
              </div>
            ))}
          </div>
        )}
      </div>

      <div>
        <SectionHead title="Skills in chats here" />
        {everywhere.length + fromKits.length === 0 ? (
          <p className="text-ui text-fg-3">None yet.</p>
        ) : (
          <div className="flex flex-wrap gap-1.5">
            {fromKits.map((s) => (
              <span
                key={s.id}
                className="rounded-[5px] bg-iris/12 px-2 py-1 font-mono text-[11.5px] text-iris"
              >
                /{s.name}
              </span>
            ))}
            {everywhere.map((s) => (
              <span
                key={s.id}
                className="rounded-[5px] bg-glass-2 px-2 py-1 font-mono text-[11.5px] text-fg-2"
              >
                /{s.name}
              </span>
            ))}
          </div>
        )}
        <p className="mt-2 text-2xs text-fg-4">
          The colored ones come from this project's kits, the others are on everywhere. Each chat
          can still add or drop skills in its message box.
        </p>
      </div>
    </div>
  );
}
