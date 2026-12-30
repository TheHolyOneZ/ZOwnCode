import { Check } from "lucide-react";
import { useMemo, useState } from "react";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { cn } from "@/lib/cn";
import { fits } from "@/lib/desk";
import type { FolderLook, FoundFolder } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { crateName, tell, useAdding } from "./adding";
import { shortPath } from "./ProjectsView";

const close = () => useAdding.setState({ looks: null });

export function AddFolders() {
  const looks = useAdding((s) => s.looks);
  return (
    <Dialog open={!!looks} onOpenChange={(o) => !o && close()}>
      <DialogContent className="flex max-h-[min(760px,86vh)] w-[min(920px,92vw)] flex-col p-6">
        {looks && <Pick looks={looks} />}
      </DialogContent>
    </Dialog>
  );
}

function Pick({ looks }: { looks: FolderLook[] }) {
  const all = useMemo(() => looks.flatMap((l) => l.found), [looks]);
  const free = useMemo(() => all.filter((f) => !f.known), [all]);
  const likely = useMemo(() => free.filter((f) => f.likely), [free]);
  const [chosen, setChosen] = useState<ReadonlySet<string>>(
    () => new Set(likely.map((f) => f.path)),
  );
  const [query, setQuery] = useState("");
  const [busy, setBusy] = useState(false);
  const unsure = free.length - likely.length;
  const flip = (path: string) =>
    setChosen((s) => {
      const next = new Set(s);
      if (!next.delete(path)) next.add(path);
      return next;
    });
  const groups = useMemo(() => {
    const out = new Map<string, FoundFolder[]>();
    for (const l of looks)
      for (const f of l.found) {
        const at = `${shortPath(l.path)}${f.within ? `/${f.within}` : ""}`;
        out.set(at, [...(out.get(at) ?? []), f]);
      }
    return [...out];
  }, [looks]);
  const add = async () => {
    setBusy(true);
    const added = await useChats.getState().addProjects([...chosen]);
    setBusy(false);
    close();
    tell(added.length);
  };
  return (
    <>
      <DialogTitle className="text-[22px] leading-7 font-semibold tracking-[-0.015em] text-ink">
        {likely.length} {likely.length === 1 ? "project" : "projects"} in {crateName(looks)}
      </DialogTitle>
      <DialogDescription className="mt-1 text-ui leading-relaxed text-fg-3">
        Click a name to leave it out or take it in.
        {unsure > 0 && ` ${unsure} more folders don't look like projects, so they start left out.`}
      </DialogDescription>
      <div className="mt-4 flex items-center gap-2 border-b border-line pb-3">
        <input
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Find a folder"
          aria-label="Find a folder"
          spellCheck={false}
          className="h-8 min-w-0 flex-1 bg-transparent text-chat text-fg caret-iris outline-none placeholder:text-fg-4"
        />
        <Button size="sm" onClick={() => setChosen(new Set(free.map((f) => f.path)))}>
          All
        </Button>
        <Button size="sm" onClick={() => setChosen(new Set(likely.map((f) => f.path)))}>
          Only projects
        </Button>
        <Button size="sm" onClick={() => setChosen(new Set())}>
          None
        </Button>
      </div>
      <div className="-mx-6 min-h-0 flex-1 overflow-y-auto px-6 py-4">
        {groups.map(([at, list]) => (
          <section key={at} className="mb-6 last:mb-0">
            <h3 className="mb-1.5 text-2xs text-fg-4">{at}</h3>
            <div className="flex flex-wrap items-baseline gap-x-5 gap-y-1">
              {list.map((f) => {
                const on = chosen.has(f.path);
                const hit = !query.trim() || fits(f, query) > 0;
                return (
                  <button
                    key={f.path}
                    type="button"
                    aria-pressed={f.known || on}
                    disabled={f.known}
                    title={f.known ? "Already in ZOwnCode" : f.path}
                    onClick={() => flip(f.path)}
                    className={cn(
                      "inline-flex max-w-full items-baseline gap-1.5 rounded-[4px] py-0.5 text-[17px] tracking-[-0.012em] transition-[opacity,color] duration-150",
                      f.known
                        ? "text-fg-4"
                        : on
                          ? "font-medium text-fg hover:text-ink"
                          : "text-fg-3 line-through decoration-line-3 hover:text-fg-2",
                      !hit && "opacity-15",
                    )}
                  >
                    {(on || f.known) && (
                      <Check
                        className={cn("size-3 shrink-0", f.known ? "text-fg-4" : "text-iris")}
                        strokeWidth={3}
                      />
                    )}
                    <span className="truncate">{f.name}</span>
                  </button>
                );
              })}
            </div>
          </section>
        ))}
      </div>
      <div className="flex items-center justify-end gap-2 border-t border-line pt-4">
        <p className="mr-auto text-2xs text-fg-4">
          They don't fill up your sidebar. You find them under All projects.
        </p>
        <Button size="sm" onClick={close}>
          Cancel
        </Button>
        <Button
          size="sm"
          variant="primary"
          disabled={chosen.size === 0 || busy}
          onClick={() => void add()}
        >
          Add {chosen.size} {chosen.size === 1 ? "project" : "projects"}
        </Button>
      </div>
    </>
  );
}
