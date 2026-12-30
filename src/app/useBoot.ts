import { useEffect } from "react";
import { startCarry } from "@/features/files/carry";
import { inTauri } from "@/lib/platform";
import { IS_MAIN, IS_PANEL, SPEC } from "@/lib/windows";
import { useChats } from "@/stores/chats";
import { followDesktop } from "@/stores/desktop";
import { useFiles } from "@/stores/files";
import { startLater } from "@/stores/later";
import { useLimits } from "@/stores/limits";
import { useLocal } from "@/stores/local";
import { useMedia } from "@/stores/media";
import { startPhone } from "@/stores/phone";
import { usePlan } from "@/stores/plan";
import { startPlanned } from "@/stores/planned";
import { useUi } from "@/stores/ui";
import { useUsage } from "@/stores/usage";
import { reopenWindow } from "@/stores/windows";
import { missingWindows, select, startSync } from "./sync";

async function arrive() {
  if (!SPEC || !inTauri) return;
  const { chatId, projectId, path } = SPEC;
  if (path) await useFiles.getState().open(path);
  if (chatId) select(chatId);
  else if (!IS_PANEL) useChats.getState().newChat(projectId);
  else if (projectId)
    useChats.setState((s) => ({ draft: { ...s.draft, projectIds: [projectId] } }));
  if (!IS_PANEL) useUi.getState().setView("chat");
}

async function reopen() {
  for (const spec of missingWindows()) await reopenWindow(spec);
}

export function useBoot() {
  useEffect(() => {
    const onMenu = (e: MouseEvent) => {
      if (e.defaultPrevented || (import.meta.env.DEV && e.shiftKey)) return;
      const t = e.target as HTMLElement | null;
      if (t?.closest("input, textarea, [contenteditable='true']")) return;
      if (window.getSelection()?.toString().trim()) return;
      e.preventDefault();
    };
    window.addEventListener("contextmenu", onMenu);
    return () => window.removeEventListener("contextmenu", onMenu);
  }, []);

  useEffect(() => {
    void startSync()
      .then(() => useChats.getState().hydrate())
      .then(IS_MAIN ? followDesktop : arrive)
      .then(IS_MAIN ? reopen : undefined)
      .catch((e) => console.error("hydrate failed", e));
    void useLocal.getState().start();
    useMedia.getState().start();
    startLater();
    void startPlanned();
    void startPhone();
    startCarry();
    void useUsage.getState().loadPrices();
    void useLimits.getState().load();
  }, []);

  useEffect(() => {
    if (!IS_MAIN) return;
    void usePlan.getState().load();
    let last = Date.now();
    const check = () => {
      if (document.visibilityState !== "visible" || Date.now() - last < 4 * 60_000) return;
      last = Date.now();
      void usePlan.getState().refreshUsage();
    };
    const timer = setInterval(check, 60_000);
    window.addEventListener("focus", check);
    return () => {
      clearInterval(timer);
      window.removeEventListener("focus", check);
    };
  }, []);
}
