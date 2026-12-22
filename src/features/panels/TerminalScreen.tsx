import "@xterm/xterm/css/xterm.css";
import { Channel } from "@tauri-apps/api/core";
import { FitAddon } from "@xterm/addon-fit";
import { type ITheme, Terminal } from "@xterm/xterm";
import { useEffect, useRef } from "react";
import { ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { TerminalInfo } from "@/lib/types";
import { useResolvedTheme, useUi } from "@/stores/ui";

const DARK: ITheme = {
  black: "#1d1a2b",
  red: "#ff7a90",
  green: "#5ee8a9",
  yellow: "#f4c56a",
  blue: "#7aa7ff",
  magenta: "#c79bff",
  cyan: "#62e3e8",
  white: "#d9d5ef",
  brightBlack: "#6f6a8c",
  brightRed: "#ff9dad",
  brightGreen: "#8df3c6",
  brightYellow: "#ffd98f",
  brightBlue: "#a3c2ff",
  brightMagenta: "#dcbfff",
  brightCyan: "#97f0f3",
  brightWhite: "#ffffff",
};

const LIGHT: ITheme = {
  black: "#2a2540",
  red: "#c22d49",
  green: "#0b7d55",
  yellow: "#8f5a0c",
  blue: "#2a58c9",
  magenta: "#7a3bd0",
  cyan: "#0a7f8b",
  white: "#6d6886",
  brightBlack: "#7b769a",
  brightRed: "#d64560",
  brightGreen: "#12976a",
  brightYellow: "#a86a12",
  brightBlue: "#3f6fe0",
  brightMagenta: "#8f52e4",
  brightCyan: "#0f97a5",
  brightWhite: "#1b1730",
};

function solid(name: string, fallback: string): string {
  const probe = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
  const value = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  if (!probe || !value) return fallback;
  probe.fillStyle = fallback;
  probe.fillStyle = value;
  probe.fillRect(0, 0, 1, 1);
  const [r, g, b] = probe.getImageData(0, 0, 1, 1).data;
  return `#${[r, g, b].map((n) => n.toString(16).padStart(2, "0")).join("")}`;
}

function themeOf(light: boolean): ITheme {
  const accent = solid("--iris", light ? "#6a45e6" : "#a585ff");
  return {
    ...(light ? LIGHT : DARK),
    background: solid("--desk", light ? "#ffffff" : "#141318"),
    foreground: solid("--fg", light ? "#1b1730" : "#eceaf7"),
    cursor: accent,
    cursorAccent: solid("--desk", light ? "#ffffff" : "#141318"),
    selectionBackground: `${accent}55`,
    scrollbarSliderBackground: light ? "#2a254026" : "#ffffff22",
    scrollbarSliderHoverBackground: light ? "#2a254040" : "#ffffff38",
    scrollbarSliderActiveBackground: light ? "#2a254059" : "#ffffff4d",
  };
}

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

function terminalFont(): string {
  const mono = getComputedStyle(document.documentElement).getPropertyValue("--font-mono").trim();
  const [first, ...rest] = mono.split(",");
  return [first, ...SYMBOLS.map((f) => `"${f}"`), ...rest].join(", ");
}

const ACK_EVERY = 100_000;
let views = 0;

export function TerminalScreen({
  terminal,
  onSelection,
}: {
  terminal: TerminalInfo;
  onSelection: (text: string) => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const term = useRef<Terminal | null>(null);
  const report = useRef(onSelection);
  report.current = onSelection;
  const theme = useResolvedTheme();
  const colors = useUi((s) => s.colors);
  const { id } = terminal;

  useEffect(() => {
    if (!box.current) return;
    const view = ++views;
    const t = new Terminal({
      fontFamily: terminalFont(),
      fontSize: 12.5,
      lineHeight: 1.25,
      cursorBlink: true,
      cursorStyle: "bar",
      scrollback: 10_000,
      theme: themeOf(document.documentElement.dataset.theme === "dawn"),
      minimumContrastRatio: 4.5,
    });
    const fit = new FitAddon();
    t.loadAddon(fit);
    t.open(box.current);
    term.current = t;

    let live = false;
    let gone = false;
    let got = 0;
    let acked = 0;
    let replay = Number.POSITIVE_INFINITY;
    const settle = () => {
      if (got >= replay) live = true;
    };

    t.attachCustomKeyEventHandler((e) => {
      if (e.type !== "keydown") return true;
      const mod = e.ctrlKey || e.metaKey;
      const key = e.key.toLowerCase();
      if (mod && (e.shiftKey || e.metaKey) && key === "c") {
        if (t.hasSelection()) void navigator.clipboard.writeText(t.getSelection());
        e.preventDefault();
        return false;
      }
      return !(mod && !e.shiftKey && !e.altKey && ["`", "j", "1", "2", "3", "4"].includes(key));
    });
    const typed = t.onData((data) => {
      if (live) void ipc.writeTerminal(id, data).catch(() => {});
    });
    const sized = t.onResize(({ cols, rows }) => void ipc.resizeTerminal(id, cols, rows));
    const selected = t.onSelectionChange(() => report.current(t.getSelection()));

    const resize = () => {
      if (box.current && box.current.clientWidth > 40 && box.current.clientHeight > 40) fit.fit();
    };
    resize();
    const seen = new ResizeObserver(resize);
    seen.observe(box.current);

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
        .then((size) => {
          replay = size;
          settle();
        })
        .catch(() => {});
    }
    t.focus();

    return () => {
      gone = true;
      seen.disconnect();
      typed.dispose();
      sized.dispose();
      selected.dispose();
      t.dispose();
      term.current = null;
      if (inTauri) void ipc.detachTerminal(id, view, got);
    };
  }, [id]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: colors change the variables themeOf reads
  useEffect(() => {
    const frame = requestAnimationFrame(() => {
      if (term.current) term.current.options.theme = themeOf(theme === "dawn");
    });
    return () => cancelAnimationFrame(frame);
  }, [theme, colors]);

  return (
    <div className="selectable min-h-0 flex-1 bg-surface-1 py-2 pl-2.5">
      <div ref={box} className="size-full" />
    </div>
  );
}
