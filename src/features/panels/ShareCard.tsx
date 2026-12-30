import { ArrowUpFromLine, ExternalLink, GitPullRequest } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { FIELD } from "@/components/ui/page";
import { Switch } from "@/components/ui/switch";
import { useChangeCount } from "@/lib/changes";
import { cn } from "@/lib/cn";
import { errorMessage, ipc } from "@/lib/ipc";
import { openLink } from "@/lib/openLink";
import { inTauri } from "@/lib/platform";
import type { PullRequest, ShareRepo } from "@/lib/types";

const commits = (n: number) => `${n} ${n === 1 ? "commit" : "commits"}`;

const branchFrom = (title: string) =>
  title
    .toLowerCase()
    .replace(/ß/g, "ss")
    .normalize("NFKD")
    .replace(/\p{M}/gu, "")
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 48)
    .replace(/-+$/, "") || "changes";

export function useSharing(chatId: string, committed: number) {
  const bump = useChangeCount(chatId);
  const [repos, setRepos] = useState<ShareRepo[]>([]);
  const look = useCallback(() => {
    if (!inTauri) return;
    ipc
      .shareState(chatId)
      .then(setRepos)
      .catch(() => setRepos([]));
  }, [chatId]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: look again after a commit
  useEffect(look, [look, bump, committed]);
  useEffect(() => {
    window.addEventListener("focus", look);
    return () => window.removeEventListener("focus", look);
  }, [look]);
  return { repos, look };
}

export function ShareCard({
  chatId,
  repo,
  several,
  onDone,
}: {
  chatId: string;
  repo: ShareRepo;
  several: boolean;
  onDone: () => void;
}) {
  const [busy, setBusy] = useState(false);
  const [writing, setWriting] = useState(false);
  const [pull, setPull] = useState<PullRequest | null>(null);
  const onMain = repo.branch === repo.main;
  const { root, branch, pushed, direct } = repo;

  useEffect(() => {
    setPull(null);
    if (!direct || !pushed || onMain) return;
    let gone = false;
    ipc
      .pullOf(chatId, root)
      .then((p) => !gone && setPull(p))
      .catch(() => {});
    return () => {
      gone = true;
    };
  }, [chatId, root, direct, pushed, onMain]);

  if (!repo.remote || (repo.ahead === 0 && !pull && (onMain || !pushed))) return null;
  const place = `${several ? `${repo.name}, ` : ""}${branch}`;
  const push = async () => {
    setBusy(true);
    try {
      await ipc.pushCommits(chatId, root);
      toast.success(`Pushed ${commits(repo.ahead)} to ${branch}`);
      onDone();
    } catch (e) {
      toast.error("Not pushed", { description: errorMessage(e), duration: 14000 });
    }
    setBusy(false);
  };

  if (writing)
    return (
      <NewPull
        chatId={chatId}
        repo={repo}
        onClose={() => setWriting(false)}
        onDone={(p) => {
          setWriting(false);
          setPull(p);
          onDone();
        }}
      />
    );
  const openPull = pull && pull.state === "OPEN";
  return (
    <section
      aria-label={`Share ${branch}`}
      className="flex flex-wrap items-center gap-x-2 gap-y-1.5 rounded-card border border-line py-1.5 pr-1.5 pl-2.5"
    >
      <p className="min-w-0 flex-1 truncate text-2xs text-fg-3" title={place}>
        {repo.ahead > 0 ? `${commits(repo.ahead)} not pushed` : "Everything is pushed"}
        <span className="text-fg-4"> · {place}</span>
        {repo.behind > 0 && <span className="text-amber"> · {repo.behind} new on the server</span>}
      </p>
      {repo.ahead > 0 && (
        <Button size="xs" variant="secondary" disabled={busy} onClick={() => void push()}>
          <ArrowUpFromLine /> {busy ? "Pushing" : onMain ? `Push to ${branch}` : "Push"}
        </Button>
      )}
      {openPull ? (
        <Button size="xs" onClick={() => void openLink(pull.url)}>
          <ExternalLink /> Pull request {pull.number}
        </Button>
      ) : (
        repo.web && (
          <Button size="xs" disabled={busy} onClick={() => setWriting(true)}>
            <GitPullRequest /> {repo.host === "gitlab" ? "Merge request" : "Pull request"}
          </Button>
        )
      )}
    </section>
  );
}

function NewPull({
  chatId,
  repo,
  onClose,
  onDone,
}: {
  chatId: string;
  repo: ShareRepo;
  onClose: () => void;
  onDone: (p: PullRequest | null) => void;
}) {
  const onMain = repo.branch === repo.main;
  const [title, setTitle] = useState("");
  const [body, setBody] = useState("");
  const [base, setBase] = useState(repo.main);
  const [branch, setBranch] = useState<string | null>(null);
  const [draft, setDraft] = useState(false);
  const [busy, setBusy] = useState<"write" | "open" | null>(null);
  const first = useRef<HTMLInputElement>(null);
  useEffect(() => first.current?.focus(), []);
  const named = branch ?? branchFrom(title);

  const write = async () => {
    setBusy("write");
    try {
      const said = await ipc.pullText(chatId, repo.root, base);
      setTitle(said.title);
      setBody(said.body);
    } catch (e) {
      toast.error(errorMessage(e));
    }
    setBusy(null);
  };
  const open = async () => {
    setBusy("open");
    try {
      const done = await ipc.openPull(chatId, repo.root, {
        title: title.trim(),
        body: body.trim(),
        base: base.trim() || repo.main,
        branch: onMain ? named : undefined,
        draft,
      });
      if (done.made)
        toast.success("The pull request is open", {
          action: { label: "Look at it", onClick: () => void openLink(done.url) },
        });
      else {
        toast.success("Pushed. The rest happens in your browser.");
        void openLink(done.url);
      }
      const number = Number(/\/(\d+)$/.exec(done.url)?.[1] ?? 0);
      onDone(done.made ? { number, url: done.url, state: "OPEN" } : null);
    } catch (e) {
      toast.error("No pull request yet", { description: errorMessage(e), duration: 14000 });
      setBusy(null);
    }
  };

  const field = cn(FIELD, "h-7 w-full");
  return (
    <section
      aria-label="New pull request"
      className="flex flex-col gap-2 rounded-card border border-line bg-surface-2 p-2"
    >
      <input
        ref={first}
        value={title}
        placeholder="Title"
        aria-label="Title"
        onChange={(e) => setTitle(e.target.value)}
        className={field}
      />
      <textarea
        value={body}
        rows={4}
        placeholder="What changes, and why?"
        aria-label="Description"
        onChange={(e) => setBody(e.target.value)}
        className={cn(FIELD, "max-h-60 w-full resize-none py-1.5 field-sizing-content")}
      />
      <div className="flex items-center gap-2 text-2xs text-fg-3">
        <span className="shrink-0">from</span>
        {onMain ? (
          <input
            value={named}
            aria-label="Name of the new branch"
            title="These commits get a branch of their own"
            spellCheck={false}
            onChange={(e) => setBranch(e.target.value)}
            className={cn(field, "min-w-0 flex-1 font-mono text-[12px]")}
          />
        ) : (
          <span className="min-w-0 flex-1 truncate font-mono text-fg-2">{repo.branch}</span>
        )}
        <span className="shrink-0">into</span>
        <input
          value={base}
          aria-label="Into which branch"
          spellCheck={false}
          onChange={(e) => setBase(e.target.value)}
          className={cn(field, "w-24 font-mono text-[12px]")}
        />
      </div>
      {repo.direct && (
        <div className="flex items-center justify-between px-0.5 text-2xs text-fg-3">
          Only a draft for now
          <Switch checked={draft} onCheckedChange={setDraft} />
        </div>
      )}
      <div className="flex items-center gap-1">
        <Button size="xs" disabled={!!busy} onClick={() => void write()}>
          {busy === "write" ? "Reading the changes" : "Write it for me"}
        </Button>
        <Button size="xs" className="ml-auto" disabled={busy === "open"} onClick={onClose}>
          Cancel
        </Button>
        <Button
          size="xs"
          variant="primary"
          disabled={!title.trim() || !!busy}
          onClick={() => void open()}
        >
          {busy === "open" ? "Pushing" : repo.direct ? "Push and open" : "Push and go on"}
        </Button>
      </div>
    </section>
  );
}
