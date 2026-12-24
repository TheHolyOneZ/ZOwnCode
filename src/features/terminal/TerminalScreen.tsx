import "@xterm/xterm/css/xterm.css";
import { Channel } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { FitAddon } from "@xterm/addon-fit";
import { SearchAddon } from "@xterm/addon-search";
import { Unicode11Addon } from "@xterm/addon-unicode11";
import { WebLinksAddon } from "@xterm/addon-web-links";
import { WebglAddon } from "@xterm/addon-webgl";
import { type ILink, type IMarker, Terminal } from "@xterm/xterm";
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
import { errorMessage, fileIpc, ipc } from "@/lib/ipc";
import { join, stripLine } from "@/lib/paths";
import { inTauri, isMac, modKey } from "@/lib/platform";
import { filesIn, folderFrom } from "@/lib/terminal";
import type { TerminalInfo } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { openInPanel } from "@/stores/files";
import { useTerminalLook } from "@/stores/terminalLook";
import { useTerminals } from "@/stores/terminals";
import { useTheme } from "@/stores/ui";
import { requestInsert } from "../composer/Mentions";
import { coloursOf, matchesOf, schemeOf } from "./colours";
import { FindBox } from "./FindBox";

const SYMBOLS = [
  "Symbols Nerd Font Mono",
  "Symbols Nerd Font",
  "MesloLGS NF",
  "MesloLGS Nerd Font Mono",
  "JetBrainsMono Nerd Font Mono",
  "FiraCode Nerd Font Mono",
  "Hack Nerd Font Mono",
  "CaskaydiaCove Nerd Font Mono",
  "FantasqueSansM Nerd Font Mono",
  "PowerlineSymbols",
];
const USUAL = "JetBrains Mono Variable";
const ACK_EVERY = 100_000;
const MAX_PASTE = 5_000_000;
const PASS_ON = new Set(["`", "j", "1", "2", "3", "4", "5", "6", "7"]);
let views = 0;

const fontList = (own: string) =>
  [own.trim(), USUAL, ...SYMBOLS]
    .filter(Boolean)
    .map((f) => `"${f.replaceAll('"', "")}"`)
    .concat("ui-monospace", "monospace")
    .join(", ");

async function fontsReady(own: string, size: number) {
  const wanted = [own.trim(), USUAL].filter(Boolean);
  const all = wanted.flatMap((f) =>
    ["400", "700"].map((w) => document.fonts.load(`${w} ${size}px "${f}"`).catch(() => [])),
  );
  await Promise.race([Promise.all(all), new Promise((r) => setTimeout(r, 900))]);
}

export interface Screen {
  term: Terminal;
  search: SearchAddon;
  copy: () => void;
  paste: () => Promise<void>;
  clear: () => void;
  all: () => string;
  lastOutput: () => string;
  step: (way: 1 | -1) => void;
}

export const screens = new Map<string, Screen>();

interface Prompt {
  start: IMarker;
  output?: IMarker;
  end?: IMarker;
}

const textBetween = (t: Terminal, from: number, to: number) => {
  const lines: string[] = [];
  const { active } = t.buffer;
  for (let i = from; i < to; i++) {
    const line = active.getLine(i);
    if (!line) continue;
    const text = line.translateToString(true);
    if (line.isWrapped && lines.length > 0) lines[lines.length - 1] += text;
    else lines.push(text);
  }
  return lines.join("\n").trimEnd();
};

function lookForFiles(id: string, t: Terminal, hover: (text: string | null) => void) {
  return t.registerLinkProvider({
    provideLinks: (y, done) => {
      const line = t.buffer.active.getLine(y - 1)?.translateToString(true) ?? "";
      const found = filesIn(line);
      if (found.length === 0) return done(undefined);
      const { chats, activeChatId, draft } = useChats.getState();
      const chat = chats.find((c) => c.id === activeChatId);
      const info = useTerminals.getState();
      const cwd = info.folders[id] ?? info.list.find((x) => x.id === id)?.cwd;
      const names = found.map((f) => stripLine(f.text).path);
      const full = names.map((n) => (cwd && !/^([~/]|[A-Za-z]:)/.test(n) ? join(cwd, n) : n));
      fileIpc
        .locate([...full, ...names], chat?.projectIds ?? draft.projectIds, chat?.id)
        .then((paths) => {
          const links = found.flatMap((f, i): ILink[] => {
            const path = paths[i] ?? paths[i + found.length];
            if (!path) return [];
            return [
              {
                text: f.text,
                range: { start: { x: f.at + 1, y }, end: { x: f.at + f.text.length, y } },
                activate: (e) => {
                  if (e.ctrlKey || e.metaKey) void openInPanel(path, stripLine(f.text).line);
                },
                hover: () => hover("open this file"),
                leave: () => hover(null),
              },
            ];
          });
          done(links.length > 0 ? links : undefined);
        })
        .catch(() => done(undefined));
    },
  });
}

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
  const screen = useRef<Screen | null>(null);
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
    const view = ++views;
    const follow = (e: MouseEvent, uri: string) => {
      if (e.ctrlKey || e.metaKey) openUrl(uri).catch((x) => toast.error(errorMessage(x)));
    };
    const over = { hover: () => setHint("open this link"), leave: () => setHint(null) };
    const t = new Terminal({
      allowProposedApi: true,
      allowTransparency: seeThrough,
      fontFamily: fontList(font),
      fontSize: size,
      lineHeight: spacing,
      cursorBlink: blink,
      cursorStyle: cursor,
      cursorWidth: 2,
      cursorInactiveStyle: "outline",
      scrollback,
      theme: coloursOf(theme, seeThrough),
      minimumContrastRatio: 4.5,
      macOptionClickForcesSelection: true,
      overviewRuler: { width: 10 },
      linkHandler: { activate: follow, ...over },
    });
    const fit = new FitAddon();
    const search = new SearchAddon({ highlightLimit: 2000 });
    t.loadAddon(fit);
    t.loadAddon(search);
    t.loadAddon(new WebLinksAddon(follow, over));
    t.loadAddon(new Unicode11Addon());
    t.unicode.activeVersion = "11";
    t.open(el);
    if (useTerminalLook.getState().fast) quicken(t);

    let live = false;
    let gone = false;
    let got = 0;
    let acked = 0;
    let replay = Number.POSITIVE_INFINITY;
    const settle = () => {
      if (got >= replay) live = true;
    };

    const prompts: Prompt[] = [];
    const osc = [
      t.parser.registerOscHandler(7, (data) => {
        const path = folderFrom(data);
        if (path) useTerminals.getState().tell("folders", id, path);
        return true;
      }),
      t.parser.registerOscHandler(133, (data) => {
        const last = prompts.at(-1);
        const here = () => t.registerMarker(0);
        if (data.startsWith("A")) prompts.push({ start: here() });
        else if (data.startsWith("C") && last) last.output = here();
        else if (data.startsWith("D") && last?.output && !last.end) {
          last.end = here();
          const code = Number(data.split(";")[1] ?? 0);
          if (code !== 0)
            t.registerDecoration({
              marker: last.start,
              overviewRulerOptions: { color: schemeNow().ansi.red, position: "left" },
            });
        }
        while (prompts.length > 500) prompts.shift();
        return false;
      }),
    ];
    const schemeNow = () => schemeOf(useTerminalLook.getState().scheme, app);

    const copy = () => {
      const text = t.getSelection();
      if (text) copyText(text).catch(() => toast.error("Couldn't copy to the clipboard."));
    };
    const paste = async () => {
      try {
        const { readText } = await import("@tauri-apps/plugin-clipboard-manager");
        const text = await readText();
        if (text.length > MAX_PASTE) return void toast.error("That's too much text to paste.");
        t.paste(text);
      } catch {
        toast.info("There's no text in the clipboard.");
      }
    };
    const clear = () => t.clear();
    const buffer = t.buffer.active;
    const own: Screen = {
      term: t,
      search,
      copy,
      paste,
      clear,
      all: () => textBetween(t, 0, buffer.length),
      lastOutput: () => {
        const last = prompts.findLast((p) => p.output && p.end && !p.output.isDisposed);
        return last?.output && last.end ? textBetween(t, last.output.line, last.end.line) : "";
      },
      step: (way) => {
        const top = buffer.viewportY;
        const lines = prompts.filter((p) => !p.start.isDisposed).map((p) => p.start.line);
        const next = way < 0 ? lines.findLast((l) => l < top) : lines.find((l) => l > top);
        if (next !== undefined) t.scrollToLine(next);
        else if (way > 0) t.scrollToBottom();
      },
    };
    screen.current = own;
    screens.set(id, own);

    t.attachCustomKeyEventHandler((e) => {
      if (e.type !== "keydown") return true;
      const key = e.key.toLowerCase();
      const { easyKeys, bigger } = useTerminalLook.getState();
      const take = (run: () => void) => {
        e.preventDefault();
        run();
        return false;
      };
      const mod = isMac ? e.metaKey : e.ctrlKey;
      const both = isMac ? e.metaKey : e.ctrlKey && e.shiftKey;
      const only = mod && !e.altKey && (isMac || !e.shiftKey);
      if (e.key === "Insert" && e.ctrlKey) return take(copy);
      if (e.key === "Insert" && e.shiftKey) return take(() => void paste());
      if (both && key === "c") return take(copy);
      if (both && key === "v") return take(() => void paste());
      if (both && key === "f") return take(() => find());
      if (both && key === "a") return take(() => t.selectAll());
      if (both && key === "k") return take(clear);
      if (both && key === "t") return take(() => calls.current.onNew());
      if (both && key === "d") return take(() => calls.current.onSplit());
      if (both && key === "w") return take(() => calls.current.onClose());
      if (both && e.key === "ArrowUp") return take(() => own.step(-1));
      if (both && e.key === "ArrowDown") return take(() => own.step(1));
      if (mod && !e.altKey && (key === "+" || key === "=")) return take(() => bigger(1));
      if (only && key === "-") return take(() => bigger(-1));
      if (only && key === "0") return take(() => bigger(0));
      if (easyKeys && only && key === "c" && t.hasSelection())
        return take(() => {
          copy();
          t.clearSelection();
        });
      if (easyKeys && only && key === "v" && t.buffer.active.type === "normal")
        return take(() => void paste());
      return !(mod && !e.shiftKey && !e.altKey && PASS_ON.has(key));
    });
    const find = () => {
      const picked = t.getSelection().split("\n")[0].trim().slice(0, 200);
      setFinding((f) => ({ start: picked || f?.start || "", n: (f?.n ?? 0) + 1 }));
    };

    const parts = [
      ...osc,
      lookForFiles(id, t, setHint),
      t.onData((data) => {
        if (live) void ipc.writeTerminal(id, data).catch(() => {});
      }),
      t.onResize(({ cols, rows }) => void ipc.resizeTerminal(id, cols, rows)),
      t.onSelectionChange(() => {
        const text = t.getSelection();
        calls.current.onSelection(text);
        if (text && useTerminalLook.getState().copyOnSelect) copy();
      }),
      t.onTitleChange((title) => useTerminals.getState().tell("titles", id, title)),
    ];
    const onFocusIn = () => calls.current.onFocus();
    el.addEventListener("focusin", onFocusIn);
    const onFind = () => find();
    el.addEventListener("zown:find", onFind);

    const resize = () => {
      if (el.clientWidth > 40 && el.clientHeight > 24) fit.fit();
    };
    resize();
    const seen = new ResizeObserver(resize);
    seen.observe(el);
    el.addEventListener("zown:fit", resize);

    if (inTauri) {
      const output = new Channel<ArrayBuffer>();
      output.onmessage = (chunk) => {
        if (gone) return;
        const bytes = new Uint8Array(chunk);
        t.write(bytes, () => {
          got += bytes.length;
          settle();
          if (got - acked >= ACK_EVERY) {
            acked = got;
            void ipc.terminalSeen(id, view, got);
          }
        });
      };
      void ipc.resizeTerminal(id, t.cols, t.rows);
      ipc
        .attachTerminal(id, view, output)
        .then((n) => {
          replay = n;
          settle();
        })
        .catch(() => {});
    }
    if (focused) t.focus();

    return () => {
      gone = true;
      seen.disconnect();
      el.removeEventListener("focusin", onFocusIn);
      el.removeEventListener("zown:find", onFind);
      el.removeEventListener("zown:fit", resize);
      for (const p of parts) p.dispose();
      if (screens.get(id) === own) screens.delete(id);
      screen.current = null;
      t.dispose();
      if (inTauri) void ipc.detachTerminal(id, view, got);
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
      box.current?.dispatchEvent(new Event("zown:fit"));
    });
    return () => {
      gone = true;
    };
  }, [font, size, spacing, cursor, blink, scrollback]);

  useEffect(() => {
    if (ready && focused) screen.current?.term.focus();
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
        onSelect: () => box.current?.dispatchEvent(new Event("zown:find")),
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

function quicken(t: Terminal) {
  try {
    const gl = new WebglAddon();
    gl.onContextLoss(() => gl.dispose());
    t.loadAddon(gl);
  } catch (e) {
    console.warn("terminal: drawing without the graphics card", e);
  }
}

export const addToMessage = (text: string) =>
  requestInsert(`\`\`\`text\n${text.trimEnd()}\n\`\`\``);
