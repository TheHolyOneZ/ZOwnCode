import { SquareArrowOutUpRight } from "lucide-react";
import { useMemo, useState } from "react";
import { Tip } from "@/components/ui/tooltip";
import { openFromChat } from "@/features/files/FileLink";
import { cn } from "@/lib/cn";
import { clipped, type Edit, isCutShort } from "@/lib/edits";
import { basename, dirname } from "@/lib/format";
import { DiffLines } from "./DiffView";
import { Delta } from "./ToolCalls";

const FEW = 4;

export function Edits({ edits, count, named }: { edits: Edit[]; count?: number; named: boolean }) {
  const [all, setAll] = useState(false);
  const shown = all ? edits : edits.slice(0, FEW);
  const hidden = edits.length - shown.length;
  const beyond = (count ?? edits.length) - edits.length;
  return (
    <div className="flex flex-col gap-1.5 pt-0.5 pb-1.5">
      {shown.map((e) => (
        <EditCard key={e.path} edit={e} named={named} />
      ))}
      {hidden > 0 && (
        <button
          type="button"
          aria-expanded={false}
          onClick={() => setAll(true)}
          className="self-start text-2xs text-fg-3 transition-colors hover:text-fg"
        >
          Show {hidden} more {hidden === 1 ? "file" : "files"}
        </button>
      )}
      {hidden === 0 && beyond > 0 && (
        <p className="text-2xs text-fg-4">
          {beyond} more {beyond === 1 ? "file is" : "files are"} listed under Changes.
        </p>
      )}
    </div>
  );
}

function EditCard({ edit, named }: { edit: Edit; named: boolean }) {
  const { path, note, added, removed, lines } = edit;
  const [open, setOpen] = useState(false);
  const short = useMemo(() => clipped(lines), [lines]);
  const more = short.length < lines.length;
  const cut = isCutShort(edit);
  const line = lines.find((l) => l.kind === "add")?.newNo;
  const dir = dirname(path);
  const openFile = (
    <Tip label="Open this file">
      <button
        type="button"
        aria-label={`Open ${basename(path)}`}
        onClick={() => openFromChat(path, line)}
        className="grid size-6 place-items-center rounded-[4px] text-fg-4 transition-colors hover:bg-glass-2 hover:text-fg"
      >
        <SquareArrowOutUpRight className="size-3.5" strokeWidth={1.8} />
      </button>
    </Tip>
  );
  return (
    <div className="well selectable group/edit relative overflow-hidden rounded-card">
      {named && (
        <div
          className={cn(
            "flex h-7 items-center gap-2 pr-0.5 pl-3 text-2xs",
            lines.length > 0 && "border-b border-line",
          )}
        >
          <button
            type="button"
            title={path}
            disabled={note === "deleted"}
            onClick={() => openFromChat(path, line)}
            className="min-w-0 truncate font-mono text-fg-2 enabled:hover:underline"
          >
            {dir && <span className="text-fg-4">{dir}/</span>}
            {basename(path)}
          </button>
          {note && (
            <span className={note === "deleted" ? "text-rose" : "text-mint"}>
              {note === "new" ? "New" : "Deleted"}
            </span>
          )}
          <Delta added={added} removed={removed} className="ml-auto" />
          {note === "deleted" ? <span className="w-1.5" /> : openFile}
        </div>
      )}
      {!named && note !== "deleted" && (
        <div className="absolute top-0.5 right-0.5 z-10 rounded-[4px] bg-well opacity-0 transition-opacity group-focus-within/edit:opacity-100 group-hover/edit:opacity-100">
          {openFile}
        </div>
      )}
      {lines.length > 0 && (
        <DiffLines
          lines={open ? lines : short}
          name={path}
          className={open ? "max-h-[520px]" : "overflow-y-hidden"}
        />
      )}
      {(more || (cut && lines.length > 0)) && (
        <div className="flex h-7 items-center border-t border-line px-3 text-2xs text-fg-3">
          {more && (
            <button
              type="button"
              aria-expanded={open}
              onClick={() => setOpen((o) => !o)}
              className="transition-colors hover:text-fg"
            >
              {open
                ? "Show less"
                : `Show all ${lines.filter((l) => l.kind !== "hunk").length} lines`}
            </button>
          )}
          {cut && (open || !more) && (
            <button
              type="button"
              onClick={() => openFromChat(path)}
              className={cn("transition-colors hover:text-fg", more && "ml-auto")}
            >
              The change is longer. Open the file
            </button>
          )}
        </div>
      )}
    </div>
  );
}
