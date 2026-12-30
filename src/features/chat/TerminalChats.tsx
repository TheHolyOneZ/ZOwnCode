import { Loader2 } from "lucide-react";
import { useMemo, useState } from "react";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { Segmented } from "@/components/ui/segmented";
import { cn } from "@/lib/cn";
import { groupByDate, relativeTime } from "@/lib/format";
import { nameOf } from "@/lib/paths";
import type { CliChat } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { ProviderMark } from "../composer/ProviderMark";
import { bring, useFromTerminal } from "./fromTerminal";

const MOST = 150;
const NAME = { claude: "Claude Code", codex: "Codex" };

const matches = (c: CliChat, words: string[]) => {
  const text = `${c.title} ${c.folder} ${NAME[c.tool]}`.toLowerCase();
  return words.every((w) => text.includes(w));
};

export function TerminalChats() {
  const open = useFromTerminal((s) => s.open);
  return (
    <Dialog open={open} onOpenChange={(o) => useFromTerminal.setState({ open: o })}>
      <DialogContent className="flex h-[min(680px,84vh)] w-[min(720px,92vw)] flex-col p-6">
        <Pick />
      </DialogContent>
    </Dialog>
  );
}

function Pick() {
  const list = useFromTerminal((s) => s.list);
  const busy = useFromTerminal((s) => s.busy);
  const here = useChats((s) => {
    const id = (s.chats.find((c) => c.id === s.activeChatId)?.projectIds ?? s.draft.projectIds)[0];
    return s.projects.find((p) => p.id === id)?.path;
  });
  const [query, setQuery] = useState("");
  const [only, setOnly] = useState<"all" | "here">("all");
  const inHere = useMemo(() => list?.filter((c) => c.folder === here).length ?? 0, [list, here]);
  const found = useMemo(() => {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    return (list ?? []).filter((c) => (only === "all" || c.folder === here) && matches(c, words));
  }, [list, query, only, here]);
  const groups = useMemo(
    () => groupByDate(found.slice(0, MOST).map((c) => ({ ...c, updatedAt: c.at }))),
    [found],
  );

  return (
    <>
      <DialogTitle className="text-[22px] leading-7 font-semibold tracking-[-0.015em] text-ink">
        Go on with a chat from the terminal
      </DialogTitle>
      <DialogDescription className="mt-1 text-ui leading-relaxed text-fg-3">
        Pick one, and it goes on here with everything that was said. The one in your terminal stays
        as it is.
      </DialogDescription>
      <div className="mt-4 flex items-center gap-2 border-b border-line pb-3">
        <input
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder={list ? `Find one of ${list.length} chats` : "Looking for your chats"}
          aria-label="Find a chat"
          spellCheck={false}
          className="h-8 min-w-0 flex-1 bg-transparent text-chat text-fg caret-iris outline-none placeholder:text-fg-4"
        />
        {inHere > 0 && here && (
          <Segmented
            value={only}
            onChange={setOnly}
            options={[
              { value: "all", label: "All" },
              { value: "here", label: `${nameOf(here)}, ${inHere}` },
            ]}
          />
        )}
      </div>
      <div className="-mx-6 min-h-0 flex-1 overflow-y-auto px-4 pt-3">
        {list === null && (
          <Loader2 className="mx-auto mt-16 size-4 animate-spin text-fg-4" strokeWidth={1.8} />
        )}
        {list && found.length === 0 && (
          <p className="px-2 pt-4 text-ui text-fg-3">
            {list.length === 0
              ? "No chats from Claude Code or Codex in the terminal yet."
              : "No chat matches that."}
          </p>
        )}
        {groups.map(([when, chats]) => (
          <section key={when} className="mb-4">
            <h3 className="px-2 pb-1 text-2xs text-fg-4">{when}</h3>
            {chats.map((c) => (
              <button
                key={`${c.tool}-${c.path}`}
                type="button"
                disabled={!!busy}
                title={c.folder}
                onClick={() => void bring(c)}
                className={cn(
                  "flex h-9 w-full min-w-0 items-center gap-2.5 rounded-ctl px-2 text-left text-ui text-fg-2 transition-colors enabled:hover:bg-glass enabled:hover:text-fg",
                  busy && busy !== c.id && "opacity-40",
                )}
              >
                {busy === c.id ? (
                  <Loader2 className="size-3.5 shrink-0 animate-spin text-iris" />
                ) : (
                  <ProviderMark
                    kind={c.tool === "claude" ? "claude_code" : "codex"}
                    className="size-3.5 shrink-0"
                  />
                )}
                <span className="min-w-0 flex-1 truncate">{c.title}</span>
                {c.chatId && <span className="shrink-0 text-2xs text-iris">Already here</span>}
                <span className="max-w-[180px] shrink-0 truncate text-2xs text-fg-4">
                  {nameOf(c.folder)}
                </span>
                <span className="w-10 shrink-0 text-right text-2xs text-fg-4 tabular-nums">
                  {relativeTime(c.at)}
                </span>
              </button>
            ))}
          </section>
        ))}
        {found.length > MOST && (
          <p className="px-2 pb-4 text-2xs text-fg-4">
            {found.length - MOST} older ones. Type to find them.
          </p>
        )}
      </div>
    </>
  );
}
