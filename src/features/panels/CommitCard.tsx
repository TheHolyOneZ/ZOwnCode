import { GitCommitHorizontal } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { errorMessage, ipc } from "@/lib/ipc";
import { inTauri, modKey } from "@/lib/platform";
import type { CommitRepo } from "@/lib/types";
import { useChats } from "@/stores/chats";

const count = (n: number) => `${n} ${n === 1 ? "file" : "files"}`;

export function useCommits(chatId: string): CommitRepo[] {
  const bump = useChats((s) => s.changes[chatId] ?? 0);
  const [repos, setRepos] = useState<CommitRepo[]>([]);
  const look = useCallback(() => {
    if (!inTauri) return;
    ipc
      .commitState(chatId)
      .then(setRepos)
      .catch(() => setRepos([]));
  }, [chatId]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: look again after files changed
  useEffect(look, [look, bump]);
  useEffect(() => {
    window.addEventListener("focus", look);
    return () => window.removeEventListener("focus", look);
  }, [look]);
  return repos;
}

export function CommitCard({
  chatId,
  repo,
  several,
}: {
  chatId: string;
  repo: CommitRepo;
  several: boolean;
}) {
  const [open, setOpen] = useState(false);
  const [text, setText] = useState("");
  const [busy, setBusy] = useState<"write" | "commit" | null>(null);
  const box = useRef<HTMLTextAreaElement>(null);
  const n = repo.open.length;

  // biome-ignore lint/correctness/useExhaustiveDependencies: grow with the text
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    el.style.height = "0px";
    el.style.height = `${Math.min(Math.max(el.scrollHeight, 56), 220)}px`;
  }, [text, open]);

  if (n === 0) return null;
  const where = [several && `in ${repo.name}`, repo.branch && `to ${repo.branch}`]
    .filter(Boolean)
    .join(" ");

  const write = async () => {
    setBusy("write");
    try {
      setText(await ipc.commitMessage(chatId, repo.root));
      box.current?.focus();
    } catch (e) {
      toast.error(errorMessage(e));
    }
    setBusy(null);
  };

  const commit = async () => {
    if (!text.trim() || busy) return;
    setBusy("commit");
    try {
      const done = await ipc.commitChanges(chatId, repo.root, text);
      toast.success(`Committed ${count(done.files)} ${where}`.trim(), { description: done.id });
      setText("");
      setOpen(false);
    } catch (e) {
      toast.error("Not committed", { description: errorMessage(e), duration: 12000 });
    }
    setBusy(null);
  };

  if (!open)
    return (
      <Button
        variant="secondary"
        size="sm"
        className="w-full min-w-0"
        onClick={() => {
          setOpen(true);
          setTimeout(() => box.current?.focus(), 0);
        }}
      >
        <GitCommitHorizontal />
        <span className="truncate">
          Commit {count(n)} {where}
        </span>
      </Button>
    );

  return (
    <section
      aria-label={`Commit ${count(n)} ${where}`}
      className="rounded-card border border-line bg-surface-2 p-2"
    >
      <p className="truncate px-1 pb-1.5 text-2xs text-fg-3">
        {count(n)} {where}. Nothing is pushed.
      </p>
      <textarea
        ref={box}
        value={text}
        disabled={busy === "commit"}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
            e.preventDefault();
            void commit();
          } else if (e.key === "Escape") {
            e.preventDefault();
            e.stopPropagation();
            setOpen(false);
          }
        }}
        aria-label="Commit message"
        placeholder="What changed?"
        className="block w-full resize-none rounded-ctl bg-desk px-2.5 py-2 text-ui text-fg outline-none placeholder:text-fg-4"
      />
      <div className="mt-2 flex items-center gap-1">
        <Button size="xs" disabled={!!busy} onClick={() => void write()}>
          {busy === "write" ? "Reading the changes" : "Write it for me"}
        </Button>
        <Button size="xs" className="ml-auto" disabled={!!busy} onClick={() => setOpen(false)}>
          Cancel
        </Button>
        <Button
          variant="primary"
          size="xs"
          disabled={!text.trim() || !!busy}
          title={`${modKey}+Enter`}
          onClick={() => void commit()}
        >
          {busy === "commit" ? "Committing" : "Commit"}
        </Button>
      </div>
    </section>
  );
}
