import { Loader2, TerminalSquare, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { Switch } from "@/components/ui/switch";
import { errorMessage, ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { SkillDetail } from "@/lib/types";
import { useSkills } from "@/stores/skills";
import { Markdown } from "../chat/parts/Markdown";
import { sourceLabel } from "./SkillsView";

export function SkillSheet({ id, onClose }: { id: string | null; onClose: () => void }) {
  const skill = useSkills((s) => s.skills.find((x) => x.id === id));
  const { setEnabled, remove } = useSkills.getState();
  const [detail, setDetail] = useState<SkillDetail | null>(null);
  const [error, setError] = useState("");
  const [confirm, setConfirm] = useState(false);

  useEffect(() => {
    setDetail(null);
    setError("");
    setConfirm(false);
    if (!id || !inTauri) return;
    ipc
      .readSkill(id)
      .then(setDetail)
      .catch((e) => setError(errorMessage(e)));
  }, [id]);

  return (
    <Dialog open={id !== null && !!skill} onOpenChange={(o) => !o && onClose()}>
      <DialogContent className="top-2 right-2 bottom-2 left-auto flex w-[min(560px,92vw)] translate-x-0 translate-y-0 flex-col overflow-hidden data-[state=open]:animate-[sheet-in_260ms_var(--ease-out-quint)]">
        {skill && (
          <>
            <div className="border-b border-line px-6 pt-5 pb-4">
              <DialogTitle className="font-mono text-[17px] text-ink">/{skill.name}</DialogTitle>
              <DialogDescription className="mt-2 text-ui leading-relaxed text-fg-2">
                {skill.description}
              </DialogDescription>
              <div className="mt-4 flex items-center gap-4 text-2xs text-fg-4">
                <span className="min-w-0 truncate" title={skill.sourceRef}>
                  {sourceLabel(skill)}
                </span>
                {skill.hasScripts && (
                  <span className="flex shrink-0 items-center gap-1 text-amber/80">
                    <TerminalSquare className="size-3" /> Runs scripts
                  </span>
                )}
                {/* biome-ignore lint/a11y/noLabelWithoutControl: Radix switch renders the control */}
                <label className="ml-auto flex shrink-0 cursor-pointer items-center gap-2 text-ui text-fg-2">
                  On
                  <Switch
                    checked={skill.enabled}
                    onCheckedChange={(v) => void setEnabled(skill.id, v)}
                  />
                </label>
              </div>
            </div>
            <div className="min-h-0 flex-1 overflow-y-auto px-6 py-5">
              {error ? (
                <p className="text-ui text-rose">{error}</p>
              ) : !detail ? (
                inTauri ? (
                  <Loader2 className="size-4 animate-spin text-fg-3" />
                ) : (
                  <p className="text-ui text-fg-3">Skill contents load in the desktop app.</p>
                )
              ) : (
                <>
                  <div className="text-[14px]">
                    <Markdown text={detail.body} />
                  </div>
                  {detail.files.length > 1 && (
                    <div className="mt-6 border-t border-line pt-4">
                      <p className="text-2xs text-fg-4">Files in {detail.skill.dir}</p>
                      <ul className="mt-1.5 flex flex-col gap-0.5 font-mono text-[12px] text-fg-3">
                        {detail.files.map((f) => (
                          <li key={f} className="truncate">
                            {f}
                          </li>
                        ))}
                      </ul>
                    </div>
                  )}
                </>
              )}
            </div>
            <div className="flex items-center justify-between border-t border-line px-6 py-3.5">
              <Button
                variant={confirm ? "danger" : "ghost"}
                size="sm"
                onClick={() => {
                  if (!confirm) return setConfirm(true);
                  void remove(skill);
                  onClose();
                }}
              >
                <Trash2 /> {confirm ? "Click again to remove" : "Remove skill"}
              </Button>
              <Button variant="secondary" size="sm" onClick={onClose}>
                Done
              </Button>
            </div>
          </>
        )}
      </DialogContent>
    </Dialog>
  );
}
