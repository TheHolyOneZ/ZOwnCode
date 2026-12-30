import { followLink } from "@/features/page/show";
import "@xterm/xterm/css/xterm.css";
import { Channel } from "@tauri-apps/api/core";
import { FitAddon } from "@xterm/addon-fit";
import { SearchAddon } from "@xterm/addon-search";
import { Unicode11Addon } from "@xterm/addon-unicode11";
import { WebLinksAddon } from "@xterm/addon-web-links";
import { WebglAddon } from "@xterm/addon-webgl";
import { type ILink, type IMarker, Terminal } from "@xterm/xterm";
import { toast } from "sonner";
import { copyText } from "@/lib/clipboard";
import { fileIpc, ipc } from "@/lib/ipc";
import { join, stripLine } from "@/lib/paths";
import { inTauri, isMac } from "@/lib/platform";
import { filesIn, folderFrom } from "@/lib/terminal";
import type { Theme } from "@/lib/themes";
import { IS_MAIN } from "@/lib/windows";
import { useChats } from "@/stores/chats";
import { openInPanel } from "@/stores/files";
import { useTerminalLook } from "@/stores/terminalLook";
import { useTerminals } from "@/stores/terminals";
import { currentTheme } from "@/stores/ui";
import { useWindows } from "@/stores/windows";
import { coloursOf, schemeOf } from "./colours";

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
const PASS_ON = new Set(["`", "j", "1", "2", "3", "4", "5", "6", "7", "8", "9"]);
const MOST_KEPT = 6;
let views = Math.floor(Math.random() * 2 ** 31);

export const fontList = (own: string) =>
  [own.trim(), USUAL, ...SYMBOLS]
    .filter(Boolean)
    .map((f) => `"${f.replaceAll('"', "")}"`)
    .concat("ui-monospace", "monospace")
    .join(", ");

const loaded = new Map<string, Promise<void>>();

export function fontsReady(own: string, size: number): Promise<void> {
  const key = `${size} ${own.trim()}`;
  const old = loaded.get(key);
  if (old) return old;
  const ready = loadFonts(own, size);
  loaded.set(key, ready);
  return ready;
}

async function loadFonts(own: string, size: number) {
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

export interface Host {
  onFocus: () => void;
  onSelection: (text: string) => void;
  onSplit: () => void;
  onNew: () => void;
  onClose: () => void;
  onFind: (start: string) => void;
  onHint: (text: string | null) => void;
}

const NOBODY: Host = {
  onFocus: () => {},
  onSelection: () => {},
  onSplit: () => {},
  onNew: () => {},
  onClose: () => {},
  onFind: () => {},
  onHint: () => {},
};

export interface Session extends Screen {
  show: (box: HTMLElement, host: Host) => () => void;
  fit: () => void;
  find: () => void;
  end: () => void;
}

const sessions = new Map<string, { session: Session; kind: string; shown: boolean }>();

export const screenOf = (id: string | undefined): Session | undefined =>
  id === undefined ? undefined : sessions.get(id)?.session;

const kindOf = () => {
  const { seeThrough, fast } = useTerminalLook.getState();
  return `${seeThrough} ${fast}`;
};

function drop(id: string) {
  const old = sessions.get(id);
  sessions.delete(id);
  old?.session.end();
}

function tidy() {
  const hidden = [...sessions].filter(([, s]) => !s.shown);
  for (const [id] of hidden.slice(0, Math.max(0, hidden.length - MOST_KEPT))) drop(id);
}

useTerminals.subscribe((now, before) => {
  if (now.list === before.list) return;
  for (const id of [...sessions.keys()]) if (!now.list.some((t) => t.id === id)) drop(id);
});

export function showTerminal(id: string, box: HTMLElement, host: Host): () => void {
  const kind = kindOf();
  if (sessions.get(id)?.kind !== kind) drop(id);
  const entry = sessions.get(id) ?? { session: start(id, box), kind, shown: false };
  sessions.delete(id);
  sessions.set(id, entry);
  entry.shown = true;
  const hide = entry.session.show(box, host);
  return () => {
    hide();
    entry.shown = false;
    tidy();
  };
}

function start(id: string, box: HTMLElement): Session {
  const look = useTerminalLook.getState();
  const app: Theme = currentTheme();
  const theme = schemeOf(look.scheme, app);
  const el = document.createElement("div");
  el.className = "size-full";
  box.append(el);
  let host = NOBODY;

  const follow = (e: MouseEvent, uri: string) => {
    if (e.ctrlKey || e.metaKey) followLink(uri);
  };
  const over = { hover: () => host.onHint("open this link"), leave: () => host.onHint(null) };
  const t = new Terminal({
    allowProposedApi: true,
    allowTransparency: look.seeThrough,
    fontFamily: fontList(look.font),
    fontSize: look.size,
    lineHeight: look.spacing,
    cursorBlink: look.blink,
    cursorStyle: look.cursor,
    cursorWidth: 2,
    cursorInactiveStyle: "outline",
    scrollback: look.scrollback,
    theme: coloursOf(theme, look.seeThrough),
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
  if (look.fast) quicken(t);

  let live = false;
  let place: Promise<number | undefined> = Promise.resolve(undefined);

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
            overviewRulerOptions: {
              color: schemeOf(useTerminalLook.getState().scheme, currentTheme()).ansi.red,
              position: "left",
            },
          });
      }
      while (prompts.length > 500) prompts.shift();
      return false;
    }),
  ];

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
  const find = () => host.onFind(t.getSelection().split("\n")[0].trim().slice(0, 200));
  const resize = () => {
    if (el.isConnected && el.clientWidth > 40 && el.clientHeight > 24) fit.fit();
  };

  const own: Session = {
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
    find,
    fit: resize,
    show: (where, now) => {
      host = now;
      if (el.parentElement !== where) where.append(el);
      dress();
      resize();
      const seen = new ResizeObserver(resize);
      seen.observe(where);
      const leave = inTauri ? listen() : () => {};
      return () => {
        host = NOBODY;
        seen.disconnect();
        leave();
        el.remove();
      };
    },
    end: () => {
      for (const p of parts) p.dispose();
      t.dispose();
      el.remove();
    },
  };

  const lookNow = () => {
    const { scheme, font, size, spacing, cursor, blink, scrollback } = useTerminalLook.getState();
    return {
      scheme: schemeOf(scheme, currentTheme()),
      font,
      size,
      spacing,
      cursor,
      blink,
      scrollback,
    };
  };
  let worn = JSON.stringify(lookNow());
  const dress = () => {
    const now = lookNow();
    const key = JSON.stringify(now);
    if (key === worn) return;
    worn = key;
    Object.assign(t.options, {
      theme: coloursOf(now.scheme, look.seeThrough),
      fontFamily: fontList(now.font),
      fontSize: now.size,
      lineHeight: now.spacing,
      cursorStyle: now.cursor,
      cursorBlink: now.blink,
      scrollback: now.scrollback,
    });
  };

  const listen = () => {
    const view = ++views;
    let gone = false;
    let got = 0;
    let acked = 0;
    let replay = Number.POSITIVE_INFINITY;
    const settle = () => {
      if (!gone && got >= replay) live = true;
    };
    const output = new Channel<ArrayBuffer>();
    output.onmessage = (chunk) => {
      if (gone) return;
      const bytes = new Uint8Array(chunk);
      if (bytes.length === 0) {
        t.write("\x1bc");
        return;
      }
      t.write(bytes, () => {
        got += bytes.length;
        settle();
        if (got - acked >= ACK_EVERY) {
          acked = got;
          void ipc.terminalSeen(id, view, got);
        }
      });
    };
    live = false;
    void ipc.resizeTerminal(id, t.cols, t.rows);
    const attached = place
      .then((after) => (gone ? undefined : ipc.attachTerminal(id, view, after, output)))
      .then((a) => {
        if (!a) return;
        replay = a.known - a.from;
        settle();
      })
      .catch(() => {});
    return () => {
      live = false;
      gone = true;
      const before = place;
      place = attached.then(async () => {
        await new Promise<void>((done) => t.write("", done));
        return (await ipc.detachTerminal(id, view, got).catch(() => null)) ?? before;
      });
    };
  };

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
    if (both && key === "t") return take(() => host.onNew());
    if (both && key === "d") return take(() => host.onSplit());
    if (both && key === "w") return take(() => host.onClose());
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

  const parts = [
    ...osc,
    lookForFiles(id, t, (text) => host.onHint(text)),
    t.onData((data) => {
      if (live) void ipc.writeTerminal(id, data).catch(() => {});
    }),
    t.onResize(({ cols, rows }) => void ipc.resizeTerminal(id, cols, rows)),
    t.onSelectionChange(() => {
      const text = t.getSelection();
      host.onSelection(text);
      if (text && useTerminalLook.getState().copyOnSelect) copy();
    }),
    t.onTitleChange((title) => useTerminals.getState().tell("titles", id, title)),
  ];
  el.addEventListener("focusin", () => {
    if (!IS_MAIN || useWindows.getState().list.length > 0)
      void ipc.resizeTerminal(id, t.cols, t.rows);
    host.onFocus();
  });
  return own;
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
