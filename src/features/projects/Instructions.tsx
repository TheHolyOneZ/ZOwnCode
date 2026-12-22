import { Check, FileText, Loader2 } from "lucide-react";
import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { FIELD, LIST, SectionHead } from "@/components/ui/page";
import { Markdown } from "@/features/chat/parts/Markdown";
import { cn } from "@/lib/cn";
import type { InstructionFile, Project, ProjectOverview } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { useUi } from "@/stores/ui";
import { chatIn } from "./actions";

const WRITE_AGENTS_MD =
  "Look through this project and write an AGENTS.md at its root: what it is, how to install, build, run and test it, the layout of the code, and the conventions to follow when changing it. Keep it short and specific to this project.";

function Notes({ project }: { project: Project }) {
  const patch = useChats((s) => s.patchProject);
  const [value, setValue] = useState(project.instructions);
  const [saved, setSaved] = useState(false);
  useEffect(() => setValue(project.instructions), [project.instructions]);
  const dirty = value.trim() !== project.instructions.trim();
  const save = async () => {
    await patch(project.id, { instructions: value.trim() });
    setSaved(true);
    setTimeout(() => setSaved(false), 1600);
  };
  return (
    <section className="flex flex-col">
      <SectionHead title="Notes for the agent" />
      <p className="max-w-[56ch] text-2xs leading-relaxed text-fg-3">
        Added to every chat in this project, after the project's own instruction file. Good for
        things that only matter on this machine or to you.
      </p>
      <textarea
        value={value}
        onChange={(e) => setValue(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && (e.metaKey || e.ctrlKey) && dirty) {
            e.preventDefault();
            void save();
          }
        }}
        placeholder={
          "For example:\nUse pnpm, not npm.\nThe dev server runs on port 5173.\nDon't touch the generated files in src/gen."
        }
        className={cn(
          FIELD,
          "selectable mt-3 min-h-[260px] w-full resize-y rounded-card p-3.5 font-mono text-[12.5px] leading-[1.7]",
        )}
      />
      <div className="mt-2.5 flex h-7 items-center gap-3">
        <Button
          size="sm"
          variant={dirty ? "primary" : "secondary"}
          disabled={!dirty}
          onClick={() => void save()}
        >
          {saved ? <Check /> : null}
          {saved ? "Saved" : "Save notes"}
        </Button>
        {dirty && <span className="text-2xs text-fg-4">Ctrl+Enter saves</span>}
      </div>
    </section>
  );
}

function FileCard({ file }: { file: InstructionFile }) {
  const [open, setOpen] = useState(false);
  return (
    <article className={LIST}>
      <header className="flex items-center gap-2.5 border-b border-line px-4 py-2.5">
        <FileText className="size-3.5 text-fg-3" strokeWidth={1.8} />
        <span className="font-mono text-[12.5px] text-fg">{file.name}</span>
        <span className={cn("ml-auto text-2xs", file.used ? "text-mint" : "text-fg-4")}>
          {file.used ? "The agent reads this one" : "Not read: another file comes first"}
        </span>
      </header>
      <div
        className={cn(
          "px-5 py-4",
          !open &&
            "max-h-[340px] overflow-hidden [mask-image:linear-gradient(180deg,black_calc(100%-72px),transparent)]",
        )}
      >
        <Markdown text={file.content} />
      </div>
      <div className="flex items-center gap-3 border-t border-line px-4 py-2">
        <button
          type="button"
          onClick={() => setOpen((o) => !o)}
          className="text-2xs text-fg-3 transition-colors hover:text-fg"
        >
          {open ? "Show less" : "Show all"}
        </button>
        {file.truncated && (
          <span className="text-2xs text-fg-4">The agent sees the first 20,000 characters.</span>
        )}
      </div>
    </article>
  );
}

export function Instructions({
  project,
  overview,
}: {
  project: Project;
  overview: ProjectOverview | null;
}) {
  const files = overview?.instructionFiles;
  return (
    <div className="grid grid-cols-1 items-start gap-8 lg:grid-cols-[minmax(0,1fr)_minmax(0,1.25fr)]">
      <Notes project={project} />
      <section>
        <SectionHead title="Instruction files" />
        <p className="max-w-[60ch] text-2xs leading-relaxed text-fg-3">
          AGENTS.md, CLAUDE.md or .github/copilot-instructions.md in the project folder. They travel
          with the code, so every agent and teammate gets the same guidance.
        </p>
        <div className="mt-3 flex flex-col gap-3">
          {files === undefined && (
            <div className="flex h-24 items-center justify-center text-fg-4">
              <Loader2 className="size-4 animate-spin" />
            </div>
          )}
          {files?.map((f) => (
            <FileCard key={f.name} file={f} />
          ))}
          {files && files.length === 0 && (
            <div className={cn(LIST, "px-4 py-4")}>
              <p className="text-ui font-medium text-fg">
                This project has no instruction file yet.
              </p>
              <p className="mt-1 max-w-[52ch] text-ui leading-relaxed text-fg-3">
                One short file about how to build, test and change the code saves the agent from
                rediscovering it in every chat.
              </p>
              <Button
                size="sm"
                variant="secondary"
                className="mt-4"
                onClick={() => {
                  useUi.getState().setView("chat");
                  chatIn(project.id, WRITE_AGENTS_MD);
                }}
              >
                Have the agent write AGENTS.md
              </Button>
            </div>
          )}
        </div>
      </section>
    </div>
  );
}
