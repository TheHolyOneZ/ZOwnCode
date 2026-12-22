import {
  Check,
  ChevronDown,
  Copy,
  Globe,
  MessageSquare,
  Pencil,
  Pin,
  PinOff,
  Trash2,
} from "lucide-react";
import { AnimatePresence, LayoutGroup } from "motion/react";
import * as mo from "motion/react-m";
import { useEffect, useMemo, useRef, useState } from "react";
import { ContextActions } from "@/components/ui/actions";
import { Button } from "@/components/ui/button";
import {
  Menu,
  MenuContent,
  MenuRadioGroup,
  MenuRadioItem,
  MenuTrigger,
} from "@/components/ui/menu";
import { CHIP, LIST, Page, PageHead, ROW, SearchBox, SectionHead } from "@/components/ui/page";
import { Switch } from "@/components/ui/switch";
import { Tip } from "@/components/ui/tooltip";
import { ProjectIcon } from "@/features/projects/ProjectIcon";
import { copy } from "@/lib/clipboard";
import { cn } from "@/lib/cn";
import type { Memory, Project } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { useMemories } from "@/stores/memories";
import { useUi } from "@/stores/ui";

const EASE = [0.22, 1, 0.36, 1] as const;
const YOU = "you";

function ago(ts: number, now = Date.now()) {
  const m = Math.floor((now - ts) / 60_000);
  if (m < 1) return "just now";
  if (m < 60) return `${m} ${m === 1 ? "minute" : "minutes"} ago`;
  const h = Math.floor(m / 60);
  if (h < 24) return `${h} ${h === 1 ? "hour" : "hours"} ago`;
  const d = Math.floor(h / 24);
  if (d < 30) return `${d} ${d === 1 ? "day" : "days"} ago`;
  return new Date(ts).toLocaleDateString(undefined, { month: "long", day: "numeric" });
}

const keyOf = (m: Memory) => (m.scope === "project" && m.projectId ? m.projectId : YOU);

export function MemoriesView() {
  const memories = useMemories((s) => s.memories);
  const loaded = useMemories((s) => s.loaded);
  const projects = useChats((s) => s.projects);
  const filter = useUi((s) => s.memoriesFilter);
  const setFilter = useUi((s) => s.setMemoriesFilter);
  const [query, setQuery] = useState("");
  const [landed, setLanded] = useState<string | null>(null);

  const suggested = memories.filter((m) => m.status === "suggested");
  const active = memories.filter((m) => m.status === "active");

  const groups = useMemo(() => {
    const q = query.trim().toLowerCase();
    const shown = active.filter(
      (m) =>
        (filter === "all" || keyOf(m) === filter) && (!q || m.content.toLowerCase().includes(q)),
    );
    const order = [YOU, ...projects.map((p) => p.id)];
    return order
      .map((key) => ({ key, items: shown.filter((m) => keyOf(m) === key) }))
      .filter((g) => g.items.length > 0);
  }, [active, filter, query, projects]);

  const counts = useMemo(() => {
    const c: Record<string, number> = {};
    for (const m of active) c[keyOf(m)] = (c[keyOf(m)] ?? 0) + 1;
    return c;
  }, [active]);

  const projectOf = (key: string) => projects.find((p) => p.id === key);

  return (
    <Page>
      <Header count={active.length} />
      <AddMemory projects={projects} defaultScope={filter === "all" ? YOU : filter} />

      <LayoutGroup>
        <AnimatePresence initial={false}>
          {suggested.length > 0 && (
            <mo.section
              key="inbox"
              initial={{ opacity: 0, height: 0 }}
              animate={{ opacity: 1, height: "auto" }}
              exit={{ opacity: 0, height: 0 }}
              transition={{ duration: 0.3, ease: EASE }}
              className="overflow-hidden"
            >
              <Inbox
                items={suggested}
                projectOf={projectOf}
                onKept={(id) => {
                  setFilter("all");
                  setLanded(id);
                }}
              />
            </mo.section>
          )}
        </AnimatePresence>

        {(active.length > 0 || projects.length > 0) && (
          <div className="mt-7 flex flex-wrap items-center gap-1">
            <FilterChip
              active={filter === "all"}
              onClick={() => setFilter("all")}
              label="All"
              count={active.length}
            />
            <FilterChip
              active={filter === YOU}
              onClick={() => setFilter(YOU)}
              label="Everywhere"
              count={counts[YOU] ?? 0}
              icon={<Everywhere />}
            />
            {projects.map((p) => (
              <FilterChip
                key={p.id}
                active={filter === p.id}
                onClick={() => setFilter(p.id)}
                label={p.name}
                count={counts[p.id] ?? 0}
                icon={<ProjectIcon project={p} size={14} />}
              />
            ))}
            <SearchBox
              value={query}
              onChange={setQuery}
              label="Search memories"
              className="ml-auto w-[200px]"
            />
          </div>
        )}

        <div className="mt-5 flex flex-col gap-7">
          {groups.map((g) => {
            const p = projectOf(g.key);
            return (
              <Group
                key={g.key}
                name={p ? p.name : "Everywhere"}
                hint={p ? `Read in chats with ${p.name} attached` : "Read in every chat"}
                icon={p ? <ProjectIcon project={p} size={16} /> : <Everywhere />}
                items={g.items}
                landed={landed}
              />
            );
          })}
        </div>
      </LayoutGroup>

      {loaded && active.length === 0 && suggested.length === 0 && <EmptyState />}
      {(active.length > 0 || filter !== "all") && groups.length === 0 && (
        <p className="mt-6 max-w-[60ch] text-ui leading-relaxed text-fg-3">
          {query.trim()
            ? `No memories match “${query.trim()}”.`
            : projectOf(filter)
              ? `Nothing remembered for ${projectOf(filter)?.name} yet. Add a fact above, or the agent saves this project's conventions and decisions here as you work in it.`
              : filter === YOU
                ? "Nothing remembered for every chat yet. Preferences about how you like to work end up here."
                : "No memories here yet."}
        </p>
      )}
    </Page>
  );
}

function Everywhere() {
  return <Globe className="size-3.5 text-fg-3" strokeWidth={1.8} />;
}

function Header({ count }: { count: number }) {
  const suggest = useMemories((s) => s.suggest);
  const setSuggest = useMemories((s) => s.setSuggest);
  return (
    <PageHead
      title="Memories"
      actions={
        <Tip
          label="After a chat, a quick pass proposes facts worth keeping. Costs one small extra request per chat."
          side="bottom"
        >
          {/* biome-ignore lint/a11y/noLabelWithoutControl: Radix switch renders the control */}
          <label className="flex h-7 cursor-pointer items-center gap-2.5 text-ui text-fg-2 select-none">
            Suggest after chats
            <Switch checked={suggest} onCheckedChange={(v) => void setSuggest(v)} />
          </label>
        </Tip>
      }
    >
      {count === 0
        ? "Facts the agent keeps for every chat, or for one project's chats."
        : `The agent remembers ${count} ${count === 1 ? "thing" : "things"}, for every chat or for one project. Change or remove anything that's wrong.`}
    </PageHead>
  );
}

function AddMemory({ projects, defaultScope }: { projects: Project[]; defaultScope: string }) {
  const create = useMemories((s) => s.create);
  const [text, setText] = useState("");
  const [scope, setScope] = useState(defaultScope);
  const [busy, setBusy] = useState(false);
  const ta = useRef<HTMLTextAreaElement>(null);

  useEffect(() => setScope(defaultScope), [defaultScope]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: re-measure when the text changes
  useEffect(() => {
    const el = ta.current;
    if (!el) return;
    el.style.height = "0px";
    el.style.height = `${el.scrollHeight}px`;
  }, [text]);

  const target = projects.find((p) => p.id === scope);
  const save = async () => {
    const content = text.trim();
    if (!content || busy) return;
    setBusy(true);
    const m = await create(
      target
        ? { content, scope: "project", projectId: target.id }
        : { content, scope: "user", projectId: undefined },
    );
    setBusy(false);
    if (m) setText("");
  };

  return (
    <div className="lit-2 mt-6 flex items-start gap-2 rounded-panel bg-[var(--composer-bg)] py-2 pr-2 pl-3.5 transition-shadow focus-within:shadow-[inset_0_0_0_1px_var(--line-3)]">
      <textarea
        ref={ta}
        rows={1}
        value={text}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault();
            void save();
          }
        }}
        placeholder="Add something for the agent to remember"
        className="min-h-7 flex-1 resize-none bg-transparent py-1 text-ui leading-5 text-fg outline-none placeholder:text-fg-4"
      />
      <Menu>
        <MenuTrigger asChild>
          <button
            type="button"
            className="flex h-7 shrink-0 items-center gap-1.5 rounded-ctl px-2 text-ui text-fg-3 transition-colors hover:bg-glass-2 hover:text-fg data-[state=open]:bg-glass-2"
          >
            {target ? <ProjectIcon project={target} size={14} /> : <Everywhere />}
            {target ? target.name : "Everywhere"}
            <ChevronDown className="size-3.5 text-fg-4" />
          </button>
        </MenuTrigger>
        <MenuContent align="end" className="w-[220px]">
          <MenuRadioGroup value={target ? target.id : YOU} onValueChange={setScope}>
            <MenuRadioItem value={YOU}>Everywhere</MenuRadioItem>
            {projects.map((p) => (
              <MenuRadioItem key={p.id} value={p.id}>
                {p.name}
              </MenuRadioItem>
            ))}
          </MenuRadioGroup>
        </MenuContent>
      </Menu>
      <Button variant="primary" size="sm" disabled={!text.trim() || busy} onClick={save}>
        Remember
      </Button>
    </div>
  );
}

function Inbox({
  items,
  projectOf,
  onKept,
}: {
  items: Memory[];
  projectOf: (key: string) => Project | undefined;
  onKept: (id: string) => void;
}) {
  return (
    <div className="pt-7">
      <SectionHead
        title={items.length === 1 ? "One suggestion" : `${items.length} suggestions`}
        note="From recent chats. Keep what's right."
      />
      <div className={LIST}>
        <AnimatePresence initial={false}>
          {items.map((m) => (
            <Suggestion key={m.id} memory={m} project={projectOf(keyOf(m))} onKept={onKept} />
          ))}
        </AnimatePresence>
      </div>
    </div>
  );
}

function Suggestion({
  memory,
  project,
  onKept,
}: {
  memory: Memory;
  project?: Project;
  onKept: (id: string) => void;
}) {
  const { keep, remove, update } = useMemories.getState();
  const [editing, setEditing] = useState(false);
  return (
    <mo.article
      layoutId={memory.id}
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0, height: 0, transition: { duration: 0.2 } }}
      transition={{ layout: { duration: 0.45, ease: EASE } }}
      className={cn(ROW, "flex items-start gap-4 px-4 py-3")}
    >
      <div className="min-w-0 flex-1">
        {editing ? (
          <EditBox
            initial={memory.content}
            onDone={(value) => {
              setEditing(false);
              if (value && value !== memory.content) void update({ ...memory, content: value });
            }}
          />
        ) : (
          <Tip label="Click to change the wording">
            <button
              type="button"
              onClick={() => setEditing(true)}
              className="block max-w-[72ch] text-left text-ui leading-5 text-fg"
            >
              {memory.content}
            </button>
          </Tip>
        )}
        <Meta memory={memory} project={project} />
      </div>
      <div className="flex shrink-0 items-center gap-1">
        <Button variant="ghost" size="xs" onClick={() => remove(memory.id)}>
          Dismiss
        </Button>
        <Button
          variant="secondary"
          size="xs"
          onClick={() => {
            onKept(memory.id);
            void keep(memory);
          }}
        >
          <Check /> Keep
        </Button>
      </div>
    </mo.article>
  );
}

function Group({
  name,
  hint,
  icon,
  items,
  landed,
}: {
  name: string;
  hint: string;
  icon: React.ReactNode;
  items: Memory[];
  landed: string | null;
}) {
  return (
    <section>
      <SectionHead title={name} note={hint} icon={icon} />
      <div className={LIST}>
        <AnimatePresence initial={false}>
          {items.map((m) => (
            <Row key={m.id} memory={m} landed={landed === m.id} />
          ))}
        </AnimatePresence>
      </div>
    </section>
  );
}

function Row({ memory, landed }: { memory: Memory; landed: boolean }) {
  const { update, removeWithUndo } = useMemories.getState();
  const [editing, setEditing] = useState(false);

  const menu = () => {
    const chat = memory.sourceChatId
      ? useChats.getState().chats.find((c) => c.id === memory.sourceChatId)
      : undefined;
    return [
      { label: "Edit", icon: Pencil, onSelect: () => setTimeout(() => setEditing(true), 0) },
      {
        label: memory.pinned ? "Unpin" : "Pin to always include",
        icon: memory.pinned ? PinOff : Pin,
        onSelect: () => void update({ ...memory, pinned: !memory.pinned }),
      },
      { label: "Copy", icon: Copy, onSelect: () => copy(memory.content, "Memory copied") },
      chat && {
        label: "Open the chat it came from",
        icon: MessageSquare,
        onSelect: () => {
          useChats.getState().selectChat(chat.id);
          useUi.getState().setView("chat");
        },
      },
      "-" as const,
      { label: "Forget", icon: Trash2, danger: true, onSelect: () => void removeWithUndo(memory) },
    ];
  };

  return (
    <ContextActions actions={menu} disabled={editing}>
      <mo.article
        layoutId={memory.id}
        initial={{ opacity: 0 }}
        animate={{ opacity: 1 }}
        exit={{ opacity: 0, height: 0, transition: { duration: 0.2, ease: EASE } }}
        transition={{ layout: { duration: 0.45, ease: EASE } }}
        className={cn(ROW, "group/mem relative px-4 py-3 transition-colors hover:bg-glass")}
      >
        {landed && (
          <mo.span
            aria-hidden
            initial={{ opacity: 0.7 }}
            animate={{ opacity: 0 }}
            transition={{ duration: 1.6, delay: 0.35, ease: "easeOut" }}
            className="pointer-events-none absolute inset-0 bg-iris/14"
          />
        )}
        <div className="flex items-start gap-3">
          <div className="min-w-0 flex-1">
            {editing ? (
              <EditBox
                initial={memory.content}
                onDone={(value) => {
                  setEditing(false);
                  if (value && value !== memory.content) void update({ ...memory, content: value });
                }}
              />
            ) : (
              <p className="selectable max-w-[72ch] text-ui leading-5 text-fg">{memory.content}</p>
            )}
            <Meta memory={memory} />
          </div>
          {!editing && (
            <div className="flex shrink-0 items-center gap-0.5 opacity-0 transition-opacity group-hover/mem:opacity-100 focus-within:opacity-100">
              <RowAction label="Edit" onClick={() => setEditing(true)} icon={Pencil} />
              <RowAction
                label={memory.pinned ? "Unpin" : "Pin to always include"}
                onClick={() => update({ ...memory, pinned: !memory.pinned })}
                icon={memory.pinned ? PinOff : Pin}
              />
              <RowAction
                label="Forget"
                onClick={() => removeWithUndo(memory)}
                icon={Trash2}
                danger
              />
            </div>
          )}
        </div>
      </mo.article>
    </ContextActions>
  );
}

function RowAction({
  label,
  onClick,
  icon: Icon,
  danger,
}: {
  label: string;
  onClick: () => void;
  icon: typeof Pin;
  danger?: boolean;
}) {
  return (
    <Tip label={label}>
      <button
        type="button"
        aria-label={label}
        onClick={onClick}
        className={cn(
          "grid size-6 place-items-center rounded-[5px] text-fg-4 transition-colors hover:bg-glass-2",
          danger ? "hover:text-rose" : "hover:text-fg",
        )}
      >
        <Icon className="size-3.5" strokeWidth={1.8} />
      </button>
    </Tip>
  );
}

function Meta({ memory, project }: { memory: Memory; project?: Project }) {
  const chat = useChats((s) =>
    memory.sourceChatId ? s.chats.find((c) => c.id === memory.sourceChatId) : undefined,
  );
  const openChat = () => {
    if (!chat) return;
    useChats.getState().selectChat(chat.id);
    useUi.getState().setView("chat");
  };
  return (
    <span className="mt-0.5 block text-2xs text-fg-4">
      {memory.status === "suggested" && project && <>For {project.name}, </>}
      {ago(memory.updatedAt)}
      {memory.pinned && memory.status === "active" && ", always included"}
      {chat && (
        <>
          , from{" "}
          <button
            type="button"
            onClick={openChat}
            className="text-fg-3 underline decoration-line-3 underline-offset-2 transition-colors hover:text-fg hover:decoration-fg-3"
          >
            {chat.title}
          </button>
        </>
      )}
    </span>
  );
}

function EditBox({ initial, onDone }: { initial: string; onDone: (value: string | null) => void }) {
  const [value, setValue] = useState(initial);
  const ta = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    const el = ta.current;
    if (!el) return;
    el.focus();
    el.setSelectionRange(el.value.length, el.value.length);
  }, []);
  // biome-ignore lint/correctness/useExhaustiveDependencies: re-measure when the text changes
  useEffect(() => {
    const el = ta.current;
    if (!el) return;
    el.style.height = "0px";
    el.style.height = `${el.scrollHeight}px`;
  }, [value]);
  return (
    <textarea
      ref={ta}
      rows={1}
      value={value}
      onChange={(e) => setValue(e.target.value)}
      onBlur={() => onDone(value.trim() || null)}
      onKeyDown={(e) => {
        if (e.key === "Enter" && !e.shiftKey) {
          e.preventDefault();
          onDone(value.trim() || null);
        } else if (e.key === "Escape") {
          e.preventDefault();
          onDone(null);
        }
      }}
      className="-mx-2 -my-1 block w-[calc(100%+16px)] resize-none rounded-ctl bg-surface-3 px-2 py-1 text-ui leading-5 text-fg shadow-[inset_0_0_0_1px_var(--line-3)] outline-none"
    />
  );
}

function FilterChip({
  active,
  onClick,
  label,
  count,
  icon,
}: {
  active: boolean;
  onClick: () => void;
  label: string;
  count: number;
  icon?: React.ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-pressed={active}
      className={cn(CHIP, active ? "bg-glass-2 text-fg" : "text-fg-3 hover:bg-glass hover:text-fg")}
    >
      {icon}
      {label}
      <span className="text-2xs text-fg-4 tabular-nums">{count}</span>
    </button>
  );
}

function EmptyState() {
  return (
    <div className="mt-8 max-w-[60ch]">
      <p className="text-ui font-medium text-fg">Nothing remembered yet</p>
      <p className="mt-1 text-ui leading-relaxed text-fg-3">
        When you share a preference or settle a project decision in a chat, the agent saves it here
        so you never have to repeat it. You can also add one yourself above.
      </p>
    </div>
  );
}
