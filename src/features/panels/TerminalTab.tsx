import { Bot, MessageSquarePlus, Plus, RotateCw, Square, SquareTerminal, X } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { Button } from "@/components/ui/button";
import { Tip } from "@/components/ui/tooltip";
import { cn } from "@/lib/cn";
import type { TerminalInfo } from "@/lib/types";
import { useActiveChat, useChats } from "@/stores/chats";
import { scopeOf, useTerminals } from "@/stores/terminals";
import { requestInsert } from "../composer/Mentions";
import { TerminalScreen } from "./TerminalScreen";

export function TerminalTab() {
  const chat = useActiveChat();
  const draftIds = useChats((s) => s.draft.projectIds);
  const projectId = (chat?.projectIds ?? draftIds)[0];
  const all = useTerminals((s) => s.list);
  const scope = scopeOf(chat?.id);
  const picked = useTerminals((s) => s.shown[scope]);
  const { open, show, rerun, stop, close } = useTerminals.getState();
  const list = useMemo(() => all.filter((t) => scopeOf(t.chatId) === scope), [all, scope]);
  const current = list.find((t) => t.id === picked) ?? list[list.length - 1];
  const [selection, setSelection] = useState("");

  // biome-ignore lint/correctness/useExhaustiveDependencies: a selection belongs to one terminal
  useEffect(() => setSelection(""), [current?.id]);

  const create = () => void open(chat?.id, projectId);

  if (!current)
    return (
      <div className="flex h-full flex-col items-start gap-2.5 px-4 pt-4">
        <SquareTerminal className="size-4 text-fg-4" strokeWidth={1.7} />
        <p className="max-w-[300px] text-ui text-fg-3">
          Servers and other long commands the agent starts keep running here. You can also open your
          own shell.
        </p>
        <Button size="sm" variant="secondary" className="mt-1" onClick={create}>
          <Plus /> New terminal
        </Button>
      </div>
    );

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex items-center gap-1 border-b border-line px-2 py-1.5">
        <div role="tablist" className="no-scrollbar flex min-w-0 flex-1 gap-1 overflow-x-auto">
          {list.map((t) => (
            <TerminalChip
              key={t.id}
              terminal={t}
              active={t.id === current.id}
              onPick={() => show(t)}
              onClose={() => close(t.id)}
            />
          ))}
        </div>
        <Tip label="New terminal">
          <Button size="xs" variant="ghost" aria-label="New terminal" onClick={create}>
            <Plus />
          </Button>
        </Tip>
      </div>
      <TerminalScreen key={current.id} terminal={current} onSelection={setSelection} />
      <div className="flex h-9 shrink-0 items-center gap-1.5 border-t border-line px-2 text-2xs text-fg-4">
        <State terminal={current} />
        <span className="min-w-0 flex-1 truncate font-mono" title={current.cwd}>
          {current.cwd}
        </span>
        {selection.trim() && (
          <Button
            size="xs"
            variant="secondary"
            onClick={() => requestInsert(`\`\`\`text\n${selection.trimEnd()}\n\`\`\``)}
          >
            <MessageSquarePlus /> Add to message
          </Button>
        )}
        {current.running ? (
          current.command && (
            <Button size="xs" variant="ghost" onClick={() => stop(current.id)}>
              <Square /> Stop
            </Button>
          )
        ) : (
          <Button size="xs" variant="ghost" onClick={() => void rerun(current.id)}>
            <RotateCw /> {current.command ? "Run again" : "Reopen"}
          </Button>
        )}
      </div>
    </div>
  );
}

function State({ terminal: t }: { terminal: TerminalInfo }) {
  if (t.running)
    return (
      <span className="flex shrink-0 items-center gap-1.5 text-fg-3">
        <span className="size-1.5 rounded-full bg-mint" /> Running
      </span>
    );
  const bad = t.exitCode !== undefined && t.exitCode !== 0;
  return (
    <span className={cn("shrink-0", bad ? "text-rose" : "text-fg-3")}>
      {t.exitCode === undefined ? "Stopped" : `Exit ${t.exitCode}`}
    </span>
  );
}

function TerminalChip({
  terminal: t,
  active,
  onPick,
  onClose,
}: {
  terminal: TerminalInfo;
  active: boolean;
  onPick: () => void;
  onClose: () => void;
}) {
  const Icon = t.byAgent ? Bot : SquareTerminal;
  return (
    <div
      className={cn(
        "group flex h-7 max-w-[180px] shrink-0 items-center rounded-[5px] transition-colors",
        active ? "bg-glass-2 text-fg" : "text-fg-3 hover:bg-glass hover:text-fg-2",
      )}
    >
      <button
        type="button"
        role="tab"
        aria-selected={active}
        title={t.command ?? t.title}
        onClick={onPick}
        onAuxClick={(e) => e.button === 1 && onClose()}
        className="flex h-full min-w-0 items-center gap-1.5 pl-2 text-2xs"
      >
        <Icon
          className={cn("size-3.5 shrink-0", t.running ? "text-mint" : "text-fg-4")}
          strokeWidth={1.8}
        />
        <span className="truncate font-mono">{t.title}</span>
      </button>
      <button
        type="button"
        aria-label={`Close ${t.title}`}
        onClick={onClose}
        className={cn(
          "mx-1 grid size-4.5 shrink-0 place-items-center rounded-[4px] text-fg-4 hover:bg-glass-2 hover:text-fg focus-visible:opacity-100",
          !active && "opacity-0 group-hover:opacity-100",
        )}
      >
        <X className="size-3" />
      </button>
    </div>
  );
}
