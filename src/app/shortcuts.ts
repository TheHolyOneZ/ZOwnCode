import { useEffect } from "react";
import { requestFind } from "@/features/chat/FindBar";
import { PANELS, type PanelId, PRESETS } from "@/lib/arrange";
import { useChats } from "@/stores/chats";
import { focusComposer } from "@/stores/desktop";
import { showFiles } from "@/stores/files";
import { openStudio } from "@/stores/media";
import { wantTerminal } from "@/stores/terminals";
import { useUi } from "@/stores/ui";
import { openHere } from "@/stores/windows";

const NUMBERS = PANELS.map((_, i) => String(i + 1));
export const IN_TERMINAL = new Set(["`", "j", ...NUMBERS]);

function openOrClose(id: PanelId) {
  const ui = useUi.getState();
  if (id === "terminal") wantTerminal();
  if (ui.view === "chat") return ui.togglePanel(id);
  ui.setView("chat");
  ui.showPanel(id);
}

export function useGlobalShortcuts() {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !e.defaultPrevented) {
        const { bigPanel, view, settingsOpen, paletteOpen, setBigPanel } = useUi.getState();
        const typing = (e.target as HTMLElement | null)?.closest?.(".xterm, [role=dialog]");
        if (bigPanel && view === "chat" && !settingsOpen && !paletteOpen && !typing) {
          e.preventDefault();
          setBigPanel(null);
        }
        return;
      }
      const mod = e.ctrlKey || e.metaKey;
      if (!mod || e.altKey) return;
      const key = e.key.toLowerCase();
      const shell = !e.metaKey && (e.target as HTMLElement | null)?.closest?.(".xterm");
      if (shell && !IN_TERMINAL.has(key)) return;
      if (e.defaultPrevented && (e.target as HTMLElement | null)?.closest?.("[data-editor]"))
        return;
      const ui = useUi.getState();
      if (NUMBERS.includes(key)) {
        e.preventDefault();
        openOrClose(PANELS[Number(key) - 1]);
        return;
      }
      switch (key) {
        case "p":
          if (e.shiftKey) return;
          e.preventDefault();
          if (ui.view !== "project" || ui.projectTab !== "files") showFiles();
          setTimeout(() => window.dispatchEvent(new Event("zown:files")), 60);
          break;
        case "l":
          e.preventDefault();
          if (e.shiftKey) {
            const ids = [...PRESETS, ...ui.ownLayouts].map((l) => l.id);
            ui.setLayout(ids[(ids.indexOf(ui.layoutId) + 1) % ids.length]);
            break;
          }
          if (ui.view !== "chat") ui.setView("chat");
          focusComposer();
          break;
        case "m":
          if (!e.shiftKey) return;
          e.preventDefault();
          window.dispatchEvent(new Event("zown:voice"));
          break;
        case "f":
          if (ui.view !== "chat" || ui.settingsOpen || !useChats.getState().activeChatId) return;
          e.preventDefault();
          requestFind(window.getSelection()?.toString().trim().split("\n")[0].slice(0, 200));
          break;
        case "k":
          e.preventDefault();
          ui.setPalette(!ui.paletteOpen);
          break;
        case "o":
          e.preventDefault();
          if (e.shiftKey) {
            void openHere();
            break;
          }
          ui.setView(ui.view === "projects" ? "chat" : "projects");
          break;
        case "h":
          e.preventDefault();
          ui.setView(ui.view === "news" ? "chat" : "news");
          break;
        case "b":
          e.preventDefault();
          ui.toggleSidebar();
          break;
        case "j":
          e.preventDefault();
          ui.toggleDocks();
          break;
        case "`":
          e.preventDefault();
          openOrClose("terminal");
          break;
        case ",":
          e.preventDefault();
          ui.openSettings();
          break;
        case "n":
          e.preventDefault();
          if (e.shiftKey) {
            void openStudio();
            break;
          }
          useChats.getState().newChat();
          ui.setView("chat");
          break;
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
}
