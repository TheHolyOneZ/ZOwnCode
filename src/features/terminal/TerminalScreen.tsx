import {
  ClipboardPaste,
  Copy,
  Eraser,
  MessageSquarePlus,
  Search,
  SquareSplitHorizontal,
  TextCursorInput,
  TextSelect,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { type Actions, ContextActions } from "@/components/ui/actions";
import { copyText } from "@/lib/clipboard";
import { cn } from "@/lib/cn";
import { isMac, modKey } from "@/lib/platform";
import type { TerminalInfo } from "@/lib/types";
import { useTerminalLook } from "@/stores/terminalLook";
import { mayFocus } from "@/stores/terminals";
import { useTheme } from "@/stores/ui";
import { requestInsert } from "../composer/Mentions";
import { coloursOf, matchesOf, schemeOf } from "./colours";
import { FindBox } from "./FindBox";
import { fontList, fontsReady, type Session, screenOf, showTerminal } from "./session";

export function TerminalScreen({
  terminal,
  share,
  focused,
  onFocus,
  onSelection,
  onSplit,
  onNew,
  onClose,
}: {
  terminal: TerminalInfo;
  share: number;
  focused: boolean;
  onFocus: () => void;
  onSelection: (text: string) => void;
  onSplit: () => void;
  onNew: () => void;
  onClose: () => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const screen = useRef<Session | null>(null);
  const calls = useRef({ onFocus, onSelection, onSplit, onNew, onClose });
  calls.current = { onFocus, onSelection, onSplit, onNew, onClose };
  const [hint, setHint] = useState<string | null>(null);
  const [finding, setFinding] = useState<{ start: string; n: number } | null>(null);
  const app = useTheme();
  const look = useTerminalLook();
  const { scheme, seeThrough, font, size, spacing, cursor, blink, scrollback, fast } = look;
  const theme = schemeOf(scheme, app);
  const { id } = terminal;
  const [ready, setReady] = useState(false);

  // biome-ignore lint/correctness/useExhaustiveDependencies: only the first size has to be measured
  useEffect(() => {
    let gone = false;
    void fontsReady(font, size).then(() => !gone && setReady(true));
    return () => {
      gone = true;
    };
  }, []);

  // biome-ignore lint/correctness/useExhaustiveDependencies: looks are changed on the running terminal below
  useEffect(() => {
    const el = box.current;
    if (!ready || !el) return;
    const hide = showTerminal(id, el, {
      onFocus: () => calls.current.onFocus(),
      onSelection: (text) => calls.current.onSelection(text),
      onSplit: () => calls.current.onSplit(),
      onNew: () => calls.current.onNew(),
      onClose: () => calls.current.onClose(),
      onFind: (picked) =>
        setFinding((f) => ({ start: picked || f?.start || "", n: (f?.n ?? 0) + 1 })),
      onHint: setHint,
    });
    screen.current = screenOf(id) ?? null;
    return () => {
      screen.current = null;
      hide();
    };
  }, [id, ready, seeThrough, fast]);

  useEffect(() => {
    const t = screen.current?.term;
    if (t) t.options.theme = coloursOf(theme, seeThrough);
  }, [theme, seeThrough]);

  useEffect(() => {
    const t = screen.current?.term;
    if (!t) return;
    let gone = false;
    Object.assign(t.options, { cursorStyle: cursor, cursorBlink: blink, scrollback });
    void fontsReady(font, size).then(() => {
      if (gone) return;
      Object.assign(t.options, {
        fontFamily: fontList(font),
        fontSize: size,
        lineHeight: spacing,
      });
      screen.current?.fit();
    });
    return () => {
      gone = true;
    };
  }, [font, size, spacing, cursor, blink, scrollback]);

  useEffect(() => {
    if (ready && focused && mayFocus()) screen.current?.term.focus();
  }, [ready, focused]);

  const back = () => setTimeout(() => screen.current?.term.focus(), 0);
  const menu = (): Actions => {
    const s = screen.current;
    if (!s) return [];
    const picked = s.term.getSelection();
    const output = s.lastOutput();
    const run = (fn: () => void) => () => {
      fn();
      back();
    };
    const shift = isMac ? "⌘" : "Ctrl+Shift+";
    return [
      picked && { label: "Copy", icon: Copy, hint: `${shift}C`, onSelect: run(s.copy) },
      {
        label: "Paste",
        icon: ClipboardPaste,
        hint: `${shift}V`,
        onSelect: run(() => void s.paste()),
      },
      output && {
        label: "Copy the last output",
        icon: TextCursorInput,
        onSelect: run(() => void copyText(output).then(() => toast.success("Output copied"))),
      },
      {
        label: "Select all",
        icon: TextSelect,
        hint: `${shift}A`,
        onSelect: run(() => s.term.selectAll()),
      },
      (picked || output) && {
        label: picked ? "Add to message" : "Add the last output to the message",
        icon: MessageSquarePlus,
        onSelect: () => addToMessage(picked || output),
      },
      "-",
      {
        label: "Find",
        icon: Search,
        hint: `${shift}F`,
        onSelect: () => s.find(),
      },
      { label: "Clear", icon: Eraser, hint: `${shift}K`, onSelect: run(s.clear) },
      { label: "Split", icon: SquareSplitHorizontal, hint: `${shift}D`, onSelect: onSplit },
      "-",
      {
        label: "Bigger text",
        icon: ZoomIn,
        hint: `${modKey}+`,
        onSelect: run(() => look.bigger(1)),
      },
      {
        label: "Smaller text",
        icon: ZoomOut,
        hint: `${modKey}-`,
        onSelect: run(() => look.bigger(-1)),
      },
    ];
  };
  const pasting = look.rightClick === "paste";

  return (
    <div
      data-terminal={id}
      className={cn("relative flex min-h-0 min-w-0 flex-col", !focused && "opacity-75")}
      style={{ flex: `${share} 1 0`, background: seeThrough ? "transparent" : theme.bg }}
    >
      {finding && (
        <FindBox
          key={finding.n}
          start={finding.start}
          search={() => screen.current?.search}
          colours={matchesOf(theme)}
          onClose={() => {
            setFinding(null);
            screen.current?.search.clearDecorations();
            back();
          }}
        />
      )}
      <ContextActions actions={menu} disabled={pasting}>
        <div
          className="selectable min-h-0 flex-1 cursor-text py-2 pl-3"
          onContextMenu={
            pasting
              ? (e) => {
                  e.preventDefault();
                  const s = screen.current;
                  if (s?.term.hasSelection()) {
                    s.copy();
                    s.term.clearSelection();
                  } else void s?.paste();
                }
              : undefined
          }
        >
          <div ref={box} className="size-full" />
        </div>
      </ContextActions>
      {hint && (
        <span className="pointer-events-none absolute right-3 bottom-2 z-10 rounded-ctl bg-float px-2 py-1 text-2xs text-fg-2 shadow-pop">
          {modKey}+click to {hint}
        </span>
      )}
    </div>
  );
}

export const addToMessage = (text: string) =>
  requestInsert(`\`\`\`text\n${text.trimEnd()}\n\`\`\``);
