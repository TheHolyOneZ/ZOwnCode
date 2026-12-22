import {
  ArrowDownToLine,
  Copy,
  FolderGit2,
  FolderOpen,
  GitBranch,
  LogOut,
  MoreHorizontal,
  RefreshCw,
} from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Menu, MenuContent, MenuItem, MenuSeparator, MenuTrigger } from "@/components/ui/menu";
import { Tip } from "@/components/ui/tooltip";
import { copy } from "@/lib/clipboard";
import { basename } from "@/lib/format";
import { errorMessage, ipc } from "@/lib/ipc";
import type { Chat, OwnCopy } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { useCopies } from "@/stores/copies";
import { reveal } from "../projects/actions";

const settle = (files: string[]) =>
  [
    "The project changed in the same places as this chat. Its current state is now merged into your copy, and these files have conflict markers (worktree/this-chat is your side, worktree/project is mine):",
    files.map((f) => `- ${f}`).join("\n"),
    "Resolve them so both changes keep working, then check the result.",
  ].join("\n\n");

const count = (n: number) => `${n} ${n === 1 ? "file" : "files"}`;

export function CopyCard({
  chat,
  copies,
  waiting,
}: {
  chat: Chat;
  copies: OwnCopy[];
  waiting: number;
}) {
  const projects = useChats((s) => s.projects);
  const bump = useChats((s) => s.changes[chat.id] ?? 0);
  const { bring, undo, update, leave } = useCopies.getState();
  const [busy, setBusy] = useState(false);
  const [news, setNews] = useState(0);
  const [clash, setClash] = useState<string[]>([]);
  const running = chat.status !== "idle";
  const name =
    copies
      .map((c) => projects.find((p) => p.id === c.projectId)?.name)
      .filter(Boolean)
      .join(" and ") || "the project";
  const missing = copies.some((c) => c.missing);

  const look = useCallback(() => {
    if (missing) return;
    ipc
      .projectNews(chat.id)
      .then(setNews)
      .catch(() => setNews(0));
  }, [chat.id, missing]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: look again after files changed
  useEffect(look, [look, bump]);
  useEffect(() => {
    window.addEventListener("focus", look);
    return () => window.removeEventListener("focus", look);
  }, [look]);

  const doing = async (work: () => Promise<void>) => {
    setBusy(true);
    await work();
    setBusy(false);
  };

  const onBring = () =>
    doing(async () => {
      const moved = await bring(chat.id);
      if (!moved) return;
      setClash(moved.conflicts);
      if (moved.conflicts.length > 0) return;
      if (moved.leftOut.length > 0)
        toast.warning(`Too large to bring over: ${moved.leftOut.join(", ")}`);
      if (moved.files === 0) toast.info(`${name} already has these changes`);
      else
        toast.success(`Brought ${count(moved.files)} into ${name}`, {
          duration: 10000,
          action: { label: "Undo", onClick: () => void undo(chat.id) },
        });
    });

  const ask = async (files: string[]) => {
    setClash([]);
    await ipc
      .sendMessage(chat.id, { text: settle(files), images: [] })
      .catch((e) => toast.error(errorMessage(e)));
  };

  const onUpdate = () =>
    doing(async () => {
      const moved = await update(chat.id);
      if (!moved) return;
      setNews(0);
      if (moved.conflicts.length > 0) await ask(moved.conflicts);
      else if (moved.files > 0) toast.success(`Took over ${count(moved.files)} from ${name}`);
      else toast.info("The copy is up to date");
    });

  const first = copies[0];
  return (
    <section aria-label="Own copy" className="mb-2 rounded-card bg-surface-2 px-3 py-2.5">
      <div className="flex items-start gap-2.5">
        <FolderGit2 className="mt-0.5 size-4 shrink-0 text-fg-3" strokeWidth={1.8} />
        <div className="min-w-0 flex-1">
          <p className="truncate text-ui text-fg">Own copy of {name}</p>
          <p className="flex min-w-0 items-center gap-1 text-2xs text-fg-3">
            <GitBranch className="size-3 shrink-0" strokeWidth={1.8} />
            <span className="truncate font-mono">{first.branch}</span>
          </p>
        </div>
        <Menu>
          <Tip label="More">
            <MenuTrigger asChild>
              <Button variant="ghost" size="icon-sm" aria-label="More about this copy">
                <MoreHorizontal />
              </Button>
            </MenuTrigger>
          </Tip>
          <MenuContent align="end" className="w-[230px]">
            {!missing && (
              <>
                <MenuItem onSelect={() => reveal(first.projectId, "", chat.id)}>
                  <FolderOpen className="size-3.5 text-fg-3" /> Show in file manager
                </MenuItem>
                <MenuItem onSelect={() => void copy(first.path, "Path copied")}>
                  <Copy className="size-3.5 text-fg-3" /> Copy path
                </MenuItem>
                <MenuItem onSelect={() => void copy(first.branch, "Branch copied")}>
                  <GitBranch className="size-3.5 text-fg-3" /> Copy branch name
                </MenuItem>
                <MenuItem disabled={running || busy} onSelect={() => void onUpdate()}>
                  <RefreshCw className="size-3.5 text-fg-3" /> Update from {name}
                </MenuItem>
                <MenuSeparator />
              </>
            )}
            <MenuItem disabled={running || busy} onSelect={() => void leave(chat.id)}>
              <LogOut className="size-3.5 text-fg-3" /> Work in the project itself
            </MenuItem>
          </MenuContent>
        </Menu>
      </div>

      {missing ? (
        <p className="mt-2 text-2xs leading-relaxed text-rose">
          The folder of this copy is gone from the disk. Choose “Work in the project itself” in the
          menu to go on without it.
        </p>
      ) : clash.length > 0 ? (
        <div className="mt-2.5 border-t border-line pt-2.5">
          <p className="text-2xs leading-relaxed text-fg-2">
            {name} and this chat changed the same lines in{" "}
            {clash.length === 1 ? basename(clash[0]) : `${clash.length} files`}. Nothing was brought
            over yet.
          </p>
          <div className="mt-2 flex gap-1.5">
            <Button
              variant="primary"
              size="xs"
              disabled={running || busy}
              onClick={() => void onUpdate()}
            >
              Let the agent merge them
            </Button>
            <Button variant="ghost" size="xs" onClick={() => setClash([])}>
              Not now
            </Button>
          </div>
        </div>
      ) : (
        <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
          <Button
            variant="secondary"
            size="xs"
            disabled={running || busy || waiting === 0}
            onClick={() => void onBring()}
          >
            <ArrowDownToLine /> Bring into {name}
          </Button>
          {news > 0 && (
            <Tip label={`Take over what changed in ${name} since this copy was made`}>
              <Button
                variant="ghost"
                size="xs"
                disabled={running || busy}
                onClick={() => void onUpdate()}
              >
                <RefreshCw /> {count(news)} newer there
              </Button>
            </Tip>
          )}
        </div>
      )}
    </section>
  );
}
