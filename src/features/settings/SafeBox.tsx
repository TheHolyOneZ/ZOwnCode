import { Folder, FolderPlus, X } from "lucide-react";
import { useEffect } from "react";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { shortPath } from "@/features/projects/ProjectsView";
import { useSafeBox } from "@/stores/safebox";
import { Row } from "./parts";

export function SafeBox() {
  const { possible, on, folders, load, change, allow } = useSafeBox();
  useEffect(() => void load(), [load]);
  return (
    <>
      <Row
        label="Keep Full auto inside the project"
        hint={
          possible
            ? "Commands can still read everything, but only write in the project, in temporary folders and in the usual caches. Works for Claude Code and Codex in Native too, not for agents like Gemini CLI. It protects from accidents, it isn't a prison for harmful programs."
            : "Works on Linux from 5.13 and on macOS. This system has nothing for it."
        }
      >
        <Switch
          checked={possible && on}
          disabled={!possible}
          onCheckedChange={(v) => void change({ on: v })}
        />
      </Row>
      {possible && on && (
        <div className="flex flex-col gap-1 border-b border-line px-4 py-3">
          <div className="flex items-center gap-2">
            <span className="flex-1 text-2xs text-fg-3">
              {folders.length > 0 ? "It may also write here" : "No other folders allowed yet"}
            </span>
            <Button size="sm" onClick={() => void allow()}>
              <FolderPlus /> Allow a folder
            </Button>
          </div>
          {folders.map((f) => (
            <div key={f} className="flex h-7 items-center gap-2 text-ui text-fg-2">
              <Folder className="size-3.5 shrink-0 text-fg-4" strokeWidth={1.8} />
              <span className="min-w-0 flex-1 truncate font-mono text-[12px]" title={f}>
                {shortPath(f)}
              </span>
              <Button
                size="icon-sm"
                aria-label={`Don't allow ${f}`}
                onClick={() => void change({ folders: folders.filter((x) => x !== f) })}
              >
                <X />
              </Button>
            </div>
          ))}
        </div>
      )}
    </>
  );
}
