import { AlertTriangle, Loader2, TerminalSquare } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { FIELD, Tick } from "@/components/ui/page";
import { cn } from "@/lib/cn";
import { errorMessage, ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { SkillCandidate, SkillSource } from "@/lib/types";
import { useSkills } from "@/stores/skills";
import { Markdown } from "../chat/parts/Markdown";

const TITLES: Record<SkillSource["kind"], string> = {
  claude: "Import from Claude Code",
  github: "Import from GitHub",
  folder: "Import from a folder",
  zip: "Import from a zip file",
};

type Phase = "url" | "scanning" | "review" | "error";

export function ImportDialog({
  source,
  onClose,
}: {
  source: SkillSource | null;
  onClose: () => void;
}) {
  const install = useSkills((s) => s.install);
  const [phase, setPhase] = useState<Phase>("scanning");
  const [url, setUrl] = useState("");
  const [error, setError] = useState("");
  const [found, setFound] = useState<SkillCandidate[]>([]);
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [focus, setFocus] = useState<string | null>(null);
  const [installing, setInstalling] = useState(false);
  const [scanned, setScanned] = useState<SkillSource | null>(null);
  const urlInput = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (phase === "url") requestAnimationFrame(() => urlInput.current?.focus());
  }, [phase]);

  const scan = async (src: SkillSource) => {
    setPhase("scanning");
    setScanned(src);
    if (!inTauri) {
      setError("Importing needs the desktop app.");
      setPhase("error");
      return;
    }
    try {
      const list = await ipc.scanSkills(src);
      setFound(list);
      const fresh = list.filter((c) => !c.problem && !c.installed);
      setPicked(new Set(list.length <= 3 ? fresh.map((c) => c.dir) : []));
      setFocus(list[0]?.dir ?? null);
      setPhase("review");
    } catch (e) {
      setError(errorMessage(e));
      setPhase("error");
    }
  };

  // biome-ignore lint/correctness/useExhaustiveDependencies: start when a new source opens the dialog
  useEffect(() => {
    if (!source) return;
    setFound([]);
    setError("");
    if (source.kind === "github" && !source.value) setPhase("url");
    else void scan(source);
  }, [source]);

  const current = useMemo(() => found.find((c) => c.dir === focus), [found, focus]);
  const toggle = (dir: string) =>
    setPicked((p) => {
      const n = new Set(p);
      if (n.has(dir)) n.delete(dir);
      else n.add(dir);
      return n;
    });

  const doInstall = async () => {
    if (!scanned || picked.size === 0) return;
    setInstalling(true);
    const added = await install(scanned, [...picked]);
    setInstalling(false);
    if (added.length > 0) onClose();
  };

  return (
    <Dialog open={source !== null} onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        className={cn(
          "flex flex-col overflow-hidden",
          phase === "review" && found.length > 0
            ? "h-[min(640px,86vh)] w-[min(920px,92vw)]"
            : "w-[min(560px,92vw)]",
        )}
      >
        <div className="border-b border-line px-6 pt-5 pb-4">
          <DialogTitle className="text-[15px] font-medium text-fg">
            {source ? TITLES[source.kind] : ""}
          </DialogTitle>
          <DialogDescription className="mt-1 text-ui text-fg-3">
            {phase === "review"
              ? found.length === 0
                ? "No skills found here."
                : `Found ${found.length} ${found.length === 1 ? "skill" : "skills"}. Read what each one does before installing it.`
              : phase === "url"
                ? "Paste a repository, or a link to one folder inside it."
                : phase === "scanning"
                  ? "Looking for SKILL.md files…"
                  : "Couldn't import."}
          </DialogDescription>
        </div>

        {phase === "url" && (
          <form
            className="flex flex-1 flex-col gap-3 px-6 py-6"
            onSubmit={(e) => {
              e.preventDefault();
              if (url.trim()) void scan({ kind: "github", value: url.trim() });
            }}
          >
            <input
              ref={urlInput}
              value={url}
              onChange={(e) => setUrl(e.target.value)}
              placeholder="https://github.com/anthropics/skills"
              className={cn(FIELD, "h-9 px-3 font-mono text-[12.5px]")}
            />
            <div className="flex justify-end">
              <Button variant="primary" size="md" type="submit" disabled={!url.trim()}>
                Find skills
              </Button>
            </div>
          </form>
        )}

        {phase === "scanning" && (
          <div className="grid flex-1 place-items-center py-12 text-fg-3">
            <Loader2 className="size-5 animate-spin" />
          </div>
        )}

        {phase === "error" && (
          <div className="flex flex-1 flex-col items-start gap-4 px-6 py-6">
            <p className="max-w-[60ch] text-chat text-rose">{error}</p>
            {source?.kind === "github" && (
              <Button variant="secondary" size="sm" onClick={() => setPhase("url")}>
                Try another link
              </Button>
            )}
          </div>
        )}

        {phase === "review" && found.length > 0 && (
          <div className="grid min-h-0 flex-1 grid-cols-[280px_1fr]">
            <div className="min-h-0 overflow-y-auto border-r border-line p-2">
              {found.length > 3 && (
                <div className="flex items-center justify-between px-2.5 pt-1 pb-2 text-2xs text-fg-4">
                  <span>Pick the ones you want</span>
                  <button
                    type="button"
                    className="text-iris hover:underline"
                    onClick={() =>
                      setPicked((p) =>
                        p.size > 0
                          ? new Set()
                          : new Set(found.filter((c) => !c.problem).map((c) => c.dir)),
                      )
                    }
                  >
                    {picked.size > 0 ? "Clear" : "Select all"}
                  </button>
                </div>
              )}
              {found.map((c) => (
                <div
                  key={c.dir}
                  className={cn(
                    "flex items-start gap-2.5 rounded-ctl px-2.5 py-2 transition-colors",
                    focus === c.dir ? "bg-glass-2" : "hover:bg-glass",
                  )}
                >
                  {/* biome-ignore lint/a11y/useSemanticElements: a styled checkbox that matches the app */}
                  <button
                    type="button"
                    role="checkbox"
                    aria-checked={picked.has(c.dir)}
                    aria-label={`Install ${c.name}`}
                    disabled={!!c.problem}
                    onClick={() => toggle(c.dir)}
                    className="mt-0.5 disabled:opacity-30"
                  >
                    <Tick on={picked.has(c.dir)} />
                  </button>
                  <button
                    type="button"
                    onClick={() => setFocus(c.dir)}
                    className="min-w-0 flex-1 text-left"
                  >
                    <span
                      className={cn(
                        "block truncate font-mono text-[13px]",
                        c.problem ? "text-fg-4" : "text-fg",
                      )}
                    >
                      /{c.name}
                    </span>
                    <span className="mt-0.5 block text-2xs text-fg-4">
                      {c.problem
                        ? "Can't install"
                        : c.installed
                          ? "Installed, will update"
                          : c.hasScripts
                            ? "Runs scripts"
                            : `${c.files.length} ${c.files.length === 1 ? "file" : "files"}`}
                    </span>
                  </button>
                </div>
              ))}
            </div>
            <div className="min-h-0 overflow-y-auto px-7 py-6">
              {current && <Preview c={current} />}
            </div>
          </div>
        )}

        <div className="flex items-center justify-between gap-3 border-t border-line px-6 py-3.5">
          <span className="text-ui text-fg-4">
            {phase === "review" && found.length > 0 && `${picked.size} selected`}
          </span>
          <div className="flex gap-1.5">
            <Button variant="ghost" size="md" onClick={onClose}>
              Cancel
            </Button>
            {phase === "review" && found.length > 0 && (
              <Button
                variant="primary"
                size="md"
                disabled={picked.size === 0 || installing}
                onClick={doInstall}
              >
                {installing && <Loader2 className="animate-spin" />}
                {picked.size === 1 ? "Install 1 skill" : `Install ${picked.size} skills`}
              </Button>
            )}
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}

function Preview({ c }: { c: SkillCandidate }) {
  const [allFiles, setAllFiles] = useState(false);
  const files = allFiles ? c.files : c.files.slice(0, 10);
  return (
    <div>
      <h3 className="font-mono text-[15px] text-ink">/{c.name}</h3>
      {c.description && (
        <p className="mt-2 max-w-[64ch] text-ui leading-relaxed text-fg-2">{c.description}</p>
      )}
      {c.problem && (
        <p className="mt-4 flex max-w-[64ch] items-start gap-2 rounded-ctl border border-rose/25 bg-rose/[0.06] px-3 py-2.5 text-ui text-rose">
          <AlertTriangle className="mt-0.5 size-3.5 shrink-0" /> {c.problem}
        </p>
      )}
      {c.hasScripts && (
        <p className="mt-4 flex max-w-[64ch] items-start gap-2 rounded-ctl border border-amber/25 bg-amber/[0.06] px-3 py-2.5 text-ui text-fg-2">
          <TerminalSquare className="mt-0.5 size-3.5 shrink-0 text-amber" />
          This skill includes scripts. The agent can only run them as commands, and those follow the
          chat's approval setting. Read them before installing if you don't know the source.
        </p>
      )}
      <div className="mt-5">
        <p className="text-2xs text-fg-4">Files</p>
        <ul className="mt-1.5 flex flex-col gap-0.5 font-mono text-[12px] text-fg-3">
          {files.map((f) => (
            <li key={f} className="truncate">
              {f}
            </li>
          ))}
        </ul>
        {c.files.length > 10 && !allFiles && (
          <button
            type="button"
            onClick={() => setAllFiles(true)}
            className="mt-1 text-2xs text-iris hover:underline"
          >
            Show all {c.files.length}
          </button>
        )}
      </div>
      <div className="mt-6 border-t border-line pt-5 text-[14px]">
        <Markdown text={c.body} />
      </div>
    </div>
  );
}
