import { save as askWhere } from "@tauri-apps/plugin-dialog";
import {
  Bot,
  Copy,
  Ellipsis,
  Eraser,
  FileDown,
  MessageSquarePlus,
  Pencil,
  Plus,
  RotateCw,
  Search,
  Settings2,
  Square,
  SquareSplitHorizontal,
  SquareTerminal,
  X,
} from "lucide-react";
import { Fragment, useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import { type Actions, ContextActions, DropdownActions } from "@/components/ui/actions";
import { Button } from "@/components/ui/button";
import { Between } from "@/components/ui/handle";
import { Menu, MenuContent, MenuItem, MenuLabel, MenuTrigger } from "@/components/ui/menu";
import { Strip } from "@/components/ui/strip";
import { Tip } from "@/components/ui/tooltip";
import { copy } from "@/lib/clipboard";
import { cn } from "@/lib/cn";
import { errorMessage, fileIpc } from "@/lib/ipc";
import { cellsIn } from "@/lib/terminal";
import type { TerminalInfo } from "@/lib/types";
import { useActiveChat, useChats } from "@/stores/chats";
import { useDesktop } from "@/stores/desktop";
import { useTerminalLook } from "@/stores/terminalLook";
import { groupOf, MAX_SPLIT, nameOfTerminal, scopeOf, useTerminals } from "@/stores/terminals";
import { useUi } from "@/stores/ui";
import { addToMessage, screens, TerminalScreen } from "./TerminalScreen";

const TOOLBAR = 38;
const FOOTER = 32;

export function TerminalTab() {
  const chat = useActiveChat();
  const draftIds = useChats((s) => s.draft.projectIds);
  const projectId = (chat?.projectIds ?? draftIds)[0];
  const all = useTerminals((s) => s.list);
  const groups = useTerminals((s) => s.groups);
  const scope = scopeOf(chat?.id);
  const picked = useTerminals((s) => s.shown[scope]);
  const shares = useTerminals((s) => s.shares);
  const { open, show, rerun, stop, close, share } = useTerminals.getState();
  const list = useMemo(() => all.filter((t) => scopeOf(t.chatId) === scope), [all, scope]);
  const current = list.find((t) => t.id === picked) ?? list[list.length - 1];
  const [selection, setSelection] = useState("");
  const folder = useTerminals((s) => current && s.folders[current.id]) ?? current?.cwd;
  const shells = useDesktop((s) => s.state?.shells);
  const panes = useMemo(
    () =>
      current
        ? groupOf(groups, current.id).flatMap((id) => list.find((t) => t.id === id) ?? [])
        : [],
    [groups, current, list],
  );
  const box = useRef<HTMLDivElement>(null);
  const [across, setAcross] = useState(false);

  useEffect(() => {
    if (!useDesktop.getState().state) void useDesktop.getState().load();
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setAcross(el.clientWidth > el.clientHeight * 1.1));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // biome-ignore lint/correctness/useExhaustiveDependencies: a selection belongs to one terminal
  useEffect(() => setSelection(""), [current?.id]);

  const cells = (parts = 1) => {
    const { size, spacing } = useTerminalLook.getState();
    const w = (box.current?.clientWidth ?? 560) - 24;
    const h = (box.current?.clientHeight ?? 560) - TOOLBAR - FOOTER - 16;
    return cellsIn(across ? w / parts : w, across ? h : h / parts, size, spacing);
  };
  const create = (shell?: string) => void open(chat?.id, projectId, cells(), { shell });
  const split = () => {
    if (!current) return create();
    if (panes.length >= MAX_SPLIT) return void toast.info("Four next to each other is the most.");
    void open(chat?.id, projectId, cells(panes.length + 1), { beside: current.id });
  };
  const find = () => {
    const el = screens.get(current?.id ?? "")?.term.element?.parentElement;
    el?.dispatchEvent(new Event("zown:find"));
  };

  const more = (): Actions => {
    const s = current && screens.get(current.id);
    if (!s || !current) return [];
    return [
      {
        label: "Copy everything",
        icon: Copy,
        onSelect: () => copy(s.all(), "Copied everything in this terminal"),
      },
      {
        label: "Save as a text file",
        icon: FileDown,
        onSelect: () => void saveText(s.all(), nameOfTerminal(useTerminals.getState(), current)),
      },
      { label: "Clear", icon: Eraser, onSelect: () => s.clear() },
      "-",
      {
        label: "Terminal settings",
        icon: Settings2,
        onSelect: () => useUi.getState().openSettings("terminal"),
      },
    ];
  };

  return (
    <div ref={box} className="flex h-full min-h-0 flex-col">
      {!current ? (
        <Start onOpen={() => create()} />
      ) : (
        <>
          <div
            className="flex shrink-0 items-center gap-0.5 border-b border-line pr-1.5 pl-2"
            style={{ height: TOOLBAR }}
          >
            <Strip active={current.id} role="tablist" aria-label="Terminals" className="gap-0.5">
              {list.map((t) => (
                <TerminalChip
                  key={t.id}
                  terminal={t}
                  active={t.id === current.id}
                  beside={panes.length > 1 && panes.some((p) => p.id === t.id)}
                  onPick={() => show(t)}
                  onClose={() => close(t.id)}
                  onSplit={split}
                  onStop={() => stop(t.id)}
                  onAgain={() => void rerun(t.id, cells())}
                />
              ))}
            </Strip>
            <NewTerminal shells={shells ?? []} onOpen={create} />
            <Tip label="Split">
              <Button size="icon-sm" aria-label="Split the terminal" onClick={split}>
                <SquareSplitHorizontal className={cn(!across && "rotate-90")} />
              </Button>
            </Tip>
            <Tip label="Find">
              <Button size="icon-sm" aria-label="Find in this terminal" onClick={find}>
                <Search />
              </Button>
            </Tip>
            <Menu>
              <MenuTrigger asChild>
                <Button size="icon-sm" aria-label="More">
                  <Ellipsis />
                </Button>
              </MenuTrigger>
              <MenuContent align="end" className="min-w-[200px]">
                <DropdownActions actions={more()} />
              </MenuContent>
            </Menu>
          </div>
          <div className={cn("flex min-h-0 flex-1", across ? "flex-row" : "flex-col")}>
            {panes.map((t, i) => (
              <Fragment key={t.id}>
                {i > 0 && (
                  <Between
                    flat={!across}
                    label="Border between two terminals"
                    onShare={(ratio) => share(panes[i - 1].id, t.id, ratio)}
                    onReset={() => share(panes[i - 1].id, t.id, 0.5)}
                  />
                )}
                <TerminalScreen
                  terminal={t}
                  share={shares[t.id] ?? 1}
                  focused={t.id === current.id}
                  onFocus={() => t.id !== picked && show(t)}
                  onSelection={(text) => t.id === current.id && setSelection(text)}
                  onSplit={split}
                  onNew={() => create()}
                  onClose={() => close(t.id)}
                />
              </Fragment>
            ))}
          </div>
          <div
            className="flex shrink-0 items-center gap-1.5 border-t border-line px-2.5 text-2xs text-fg-4"
            style={{ height: FOOTER }}
          >
            <State terminal={current} />
            <span className="min-w-0 flex-1 truncate font-mono" title={folder}>
              {folder}
            </span>
            {selection.trim() && (
              <Button size="xs" variant="secondary" onClick={() => addToMessage(selection)}>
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
              <Button
                size="xs"
                variant="ghost"
                onClick={() => void rerun(current.id, cells(panes.length))}
              >
                <RotateCw /> {current.command ? "Run again" : "Reopen"}
              </Button>
            )}
          </div>
        </>
      )}
    </div>
  );
}

function Start({ onOpen }: { onOpen: () => void }) {
  return (
    <div className="flex flex-col items-start gap-2.5 px-4 pt-4">
      <SquareTerminal className="size-4 text-fg-4" strokeWidth={1.7} />
      <p className="max-w-[300px] text-ui text-fg-3">
        Servers and other long commands the agent starts keep running here. You can also open your
        own shell.
      </p>
      <Button size="sm" variant="secondary" className="mt-1" onClick={onOpen}>
        <Plus /> New terminal
      </Button>
    </div>
  );
}

async function saveText(text: string, name: string) {
  try {
    const safe = name.replace(/[^\w.-]+/g, "-").slice(0, 40) || "terminal";
    const path = await askWhere({ defaultPath: `${safe}.txt`, title: "Save the terminal's text" });
    if (!path) return;
    await fileIpc.save({ path, text: `${text}\n`, crlf: false, bom: false });
    toast.success("Saved");
  } catch (e) {
    toast.error(errorMessage(e));
  }
}

function NewTerminal({
  shells,
  onOpen,
}: {
  shells: { path: string; name: string }[];
  onOpen: (shell?: string) => void;
}) {
  const button = (
    <Button
      size="icon-sm"
      aria-label="New terminal"
      onClick={shells.length > 1 ? undefined : () => onOpen()}
    >
      <Plus />
    </Button>
  );
  if (shells.length < 2) return <Tip label="New terminal">{button}</Tip>;
  return (
    <Menu>
      <Tip label="New terminal">
        <MenuTrigger asChild>{button}</MenuTrigger>
      </Tip>
      <MenuContent align="end" className="min-w-[180px]">
        <MenuItem onSelect={() => onOpen()}>
          <Plus /> New terminal
        </MenuItem>
        <MenuLabel>With another shell</MenuLabel>
        {shells.map((s) => (
          <MenuItem key={s.path} onSelect={() => onOpen(s.path)}>
            <SquareTerminal strokeWidth={1.7} /> {s.name}
          </MenuItem>
        ))}
      </MenuContent>
    </Menu>
  );
}

function State({ terminal: t }: { terminal: TerminalInfo }) {
  if (t.running)
    return (
      <span title="Running" className="size-1.5 shrink-0 rounded-full bg-mint">
        <span className="sr-only">Running</span>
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
  beside,
  onPick,
  onClose,
  onSplit,
  onStop,
  onAgain,
}: {
  terminal: TerminalInfo;
  active: boolean;
  beside: boolean;
  onPick: () => void;
  onClose: () => void;
  onSplit: () => void;
  onStop: () => void;
  onAgain: () => void;
}) {
  const [naming, setNaming] = useState(false);
  const name = useTerminals((s) => nameOfTerminal(s, t));
  const Icon = t.byAgent ? Bot : SquareTerminal;
  const tell = useTerminals((s) => s.tell);
  const done = (value: string) => {
    setNaming(false);
    tell("names", t.id, value.trim());
  };
  return (
    <ContextActions
      actions={() => [
        { label: "Rename", icon: Pencil, onSelect: () => setTimeout(() => setNaming(true), 0) },
        active && { label: "Split", icon: SquareSplitHorizontal, onSelect: onSplit },
        t.running
          ? { label: "Stop", icon: Square, onSelect: onStop }
          : { label: t.command ? "Run again" : "Reopen", icon: RotateCw, onSelect: onAgain },
        "-",
        { label: "Close", icon: X, onSelect: onClose },
      ]}
    >
      <div
        className={cn(
          "group flex h-7 max-w-[190px] shrink-0 items-center rounded-[5px] transition-colors",
          active
            ? "bg-glass-2 text-fg"
            : beside
              ? "bg-glass text-fg-2"
              : "text-fg-3 hover:bg-glass hover:text-fg-2",
        )}
      >
        {naming ? (
          <input
            autoFocus
            defaultValue={name}
            aria-label="Name of the terminal"
            onFocus={(e) => e.currentTarget.select()}
            onBlur={(e) => done(e.currentTarget.value)}
            onKeyDown={(e) => {
              e.stopPropagation();
              if (e.key === "Enter") done(e.currentTarget.value);
              if (e.key === "Escape") setNaming(false);
            }}
            className="mx-1 h-5 w-[130px] rounded-[4px] bg-surface-2 px-1.5 font-mono text-2xs text-fg shadow-[inset_0_0_0_1px_var(--iris)] outline-none"
          />
        ) : (
          <button
            type="button"
            role="tab"
            aria-selected={active}
            title={t.command ?? name}
            onClick={onPick}
            onDoubleClick={() => setNaming(true)}
            onAuxClick={(e) => e.button === 1 && onClose()}
            className="flex h-full min-w-0 items-center gap-1.5 pl-2 text-2xs"
          >
            <Icon
              className={cn("size-3.5 shrink-0", t.running ? "text-mint" : "text-fg-4")}
              strokeWidth={1.8}
            />
            <span className="truncate font-mono">{name}</span>
          </button>
        )}
        <button
          type="button"
          aria-label={`Close ${name}`}
          onClick={onClose}
          className={cn(
            "mx-1 grid size-4.5 shrink-0 place-items-center rounded-[4px] text-fg-4 hover:bg-glass-2 hover:text-fg focus-visible:opacity-100",
            !active && "opacity-0 group-hover:opacity-100",
          )}
        >
          <X className="size-3" />
        </button>
      </div>
    </ContextActions>
  );
}
