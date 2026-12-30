import { CalendarClock } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { Segmented } from "@/components/ui/segmented";
import { ToolCallView } from "@/features/chat/parts/ToolCalls";
import { RunClock } from "@/features/chat/RunClock";
import { ProjectIcon } from "@/features/projects/ProjectIcon";
import { useMinute } from "@/hooks/useSeconds";
import { cn } from "@/lib/cn";
import { formatDuration, relativeTime } from "@/lib/format";
import { ipc } from "@/lib/ipc";
import { type Entry, headline, type Range, since, sorted } from "@/lib/news";
import { inTauri } from "@/lib/platform";
import type { Chat, ToolCall, WorkNote } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { usePlanned } from "@/stores/planned";
import { useUi } from "@/stores/ui";

const openChat = (id: string) => {
  useChats.getState().selectChat(id);
  useUi.getState().setView("chat");
};

function useNotes(from: number) {
  const chats = useChats((s) => s.chats);
  const [notes, setNotes] = useState<WorkNote[] | null>(null);
  const stamp = useMemo(() => chats.map((c) => `${c.id}${c.updatedAt}${c.status}`).join(), [chats]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: looks again when a chat moved on
  useEffect(() => {
    if (!inTauri) return setNotes([]);
    let gone = false;
    ipc
      .workSince(from)
      .then((list) => !gone && setNotes(list))
      .catch(() => !gone && setNotes([]));
    return () => {
      gone = true;
    };
  }, [from, stamp]);
  return notes;
}

export function NewsView() {
  const [seen] = useState(() => useUi.getState().newsSeen);
  const [range, setRange] = useState<Range>("new");
  const from = useMemo(() => since(range, seen), [range, seen]);
  const notes = useNotes(from);
  const chats = useChats((s) => s.chats);
  const projects = useChats((s) => s.projects);
  const now = useMinute();
  const planned = usePlanned((s) => s.list.length > 0);
  useEffect(() => {
    const mark = () => {
      useUi.setState({ newsSeen: Date.now() });
    };
    mark();
    return mark;
  }, []);
  useEffect(() => {
    if (range === "new" && notes?.length === 0) setRange("today");
  }, [notes, range]);

  const { waiting, working, groups, finished } = useMemo(
    () => sorted(notes ?? [], chats, projects),
    [notes, chats, projects],
  );
  if (notes === null) return null;
  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto w-full max-w-[860px] px-10 pt-9 pb-16">
        <header className="flex flex-wrap items-end gap-x-6 gap-y-3 pb-8">
          <div className="min-w-0 flex-1">
            <h1 className="text-[28px] leading-9 font-semibold tracking-[-0.018em] text-ink">
              {headline(finished, waiting.length, working.length)}
            </h1>
            <p className="mt-1 text-ui text-fg-3">
              {range === "new"
                ? Date.now() - from < 120_000
                  ? "Since you last looked, a moment ago"
                  : `Since you last looked, ${relativeTime(from)} ago`
                : range === "today"
                  ? "Everything from today"
                  : "The last 7 days"}
            </p>
          </div>
          <Segmented<Range>
            value={range}
            onChange={setRange}
            options={[
              { value: "new", label: "New" },
              { value: "today", label: "Today" },
              { value: "week", label: "This week" },
            ]}
          />
        </header>
        {waiting.length > 0 && (
          <Part title="Needs you" tone="text-amber">
            {waiting.map((c) => (
              <Waiting key={c.id} chat={c} />
            ))}
          </Part>
        )}
        {working.length > 0 && (
          <Part title="Working right now" tone="text-iris">
            {working.map((c) => (
              <button
                key={c.id}
                type="button"
                onClick={() => openChat(c.id)}
                className="group flex w-full items-baseline gap-3 py-1 text-left"
              >
                <span className="min-w-0 truncate text-chat text-fg group-hover:text-ink">
                  {c.title}
                </span>
                <RunClock chatId={c.id} className="shrink-0 text-2xs text-fg-4" />
              </button>
            ))}
          </Part>
        )}
        {groups.map(({ project, entries }) => (
          <section key={project?.id ?? "none"} className="mb-9">
            <button
              type="button"
              disabled={!project}
              onClick={() => project && useUi.getState().openProject(project.id)}
              className="mb-2 flex items-center gap-2.5 text-[21px] leading-7 font-semibold tracking-[-0.014em] text-ink"
            >
              {project && <ProjectIcon project={project} size={18} />}
              {project?.name ?? "Without a project"}
            </button>
            {entries.map((e) => (
              <Note key={e.chat.id} entry={e} now={now} />
            ))}
          </section>
        ))}
        {groups.length + waiting.length + working.length === 0 && (
          <p className="text-ui text-fg-3">
            Once an agent has worked, you read here what it did, in every project.
          </p>
        )}
        {!planned && (
          <button
            type="button"
            onClick={() => useUi.getState().setView("planned")}
            className="mt-2 flex items-center gap-2 text-ui text-fg-4 transition-colors hover:text-fg"
          >
            <CalendarClock className="size-3.5" strokeWidth={1.9} />
            Agents can also start by themselves, at night for example
          </button>
        )}
      </div>
    </div>
  );
}

function Part({
  title,
  tone,
  children,
}: {
  title: string;
  tone: string;
  children: React.ReactNode;
}) {
  return (
    <section className="mb-9">
      <h2 className={cn("mb-2 text-ui font-medium", tone)}>{title}</h2>
      {children}
    </section>
  );
}

function Note({ entry: { chat, note }, now }: { entry: Entry; now: number }) {
  const unseen = useChats((s) => s.unseen[chat.id]);
  const more = note.fileCount - note.files.length;
  return (
    <button
      type="button"
      onClick={() => openChat(chat.id)}
      className="group relative block w-full border-l border-line-2 py-2.5 pl-5 text-left transition-colors hover:border-iris"
    >
      <span className="flex items-baseline gap-3">
        <span className="min-w-0 truncate text-chat font-medium text-fg group-hover:text-ink">
          {chat.title}
        </span>
        {unseen && (
          <span
            className={cn(
              "size-1.5 shrink-0 self-center rounded-full",
              unseen === "error" ? "bg-rose" : "bg-mint",
            )}
          />
        )}
        <span className="ml-auto shrink-0 text-2xs text-fg-4 tabular-nums">
          {relativeTime(note.at, now)}
        </span>
      </span>
      {note.said && (
        <span className="mt-0.5 line-clamp-2 text-ui leading-relaxed text-fg-3">{note.said}</span>
      )}
      <span className="mt-1 flex flex-wrap gap-x-3 text-2xs text-fg-4">
        {note.fileCount > 0 && (
          <span className="font-mono text-[11px]">
            {note.files.join("  ")}
            {more > 0 && `  and ${more} more`}
          </span>
        )}
        {note.ms > 0 && <span>worked {formatDuration(note.ms)}</span>}
      </span>
    </button>
  );
}

const pending = (calls: ToolCall[]) => calls.find((c) => c.status === "pending_approval");

function Waiting({ chat }: { chat: Chat }) {
  const call = useChats((s) =>
    pending(
      s.messages[chat.id]?.at(-1)?.parts.flatMap((p) => (p.type === "tool" ? [p.call] : [])) ?? [],
    ),
  );
  useEffect(() => useChats.getState().loadMessages(chat.id), [chat.id]);
  return (
    <div className="mb-3">
      <button
        type="button"
        onClick={() => openChat(chat.id)}
        className="py-1 text-left text-chat font-medium text-fg hover:text-ink"
      >
        {chat.title}
      </button>
      {call && <ToolCallView call={call} />}
    </div>
  );
}
