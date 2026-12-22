import { useEffect } from "react";
import { requestFind } from "@/features/chat/FindBar";
import { LAYOUT_IDS } from "@/features/titlebar/LayoutMenu";
import { useChats } from "@/stores/chats";
import { focusComposer } from "@/stores/desktop";
import { openStudio } from "@/stores/media";
import { type RightTab, useUi } from "@/stores/ui";

const TABS: RightTab[] = ["changes", "terminal", "files", "plan"];
const IN_TERMINAL = new Set(["`", "j", "1", "2", "3", "4"]);

export function useGlobalShortcuts() {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const mod = e.ctrlKey || e.metaKey;
      if (!mod || e.altKey) return;
      const key = e.key.toLowerCase();
      const shell = !e.metaKey && (e.target as HTMLElement | null)?.closest?.(".xterm");
      if (shell && !IN_TERMINAL.has(key)) return;
      const ui = useUi.getState();
      switch (key) {
        case "1":
        case "2":
        case "3":
        case "4": {
          e.preventDefault();
          const tab = TABS[Number(key) - 1];
          if (ui.view !== "chat") ui.setView("chat");
          ui.setRightPanel(!(ui.rightPanelOpen && ui.rightTab === tab), tab);
          break;
        }
        case "l":
          e.preventDefault();
          if (e.shiftKey) {
            ui.setLayout(LAYOUT_IDS[(LAYOUT_IDS.indexOf(ui.layout) + 1) % LAYOUT_IDS.length]);
            break;
          }
          if (ui.view !== "chat") ui.setView("chat");
          focusComposer();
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
        case "b":
          e.preventDefault();
          ui.toggleSidebar();
          break;
        case "j":
          e.preventDefault();
          ui.toggleRightPanel();
          break;
        case "`":
          e.preventDefault();
          if (ui.view !== "chat") ui.setView("chat");
          ui.setRightPanel(!(ui.rightPanelOpen && ui.rightTab === "terminal"), "terminal");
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
