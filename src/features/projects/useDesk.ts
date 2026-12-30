import { useMemo, useRef } from "react";
import { useMinute } from "@/hooks/useSeconds";
import { chatsByProject, keptOrder, onDesk } from "@/lib/desk";
import type { Project } from "@/lib/types";
import { SCOPE } from "@/lib/windows";
import { useChats } from "@/stores/chats";
import { useUi } from "@/stores/ui";

let order: string[] = [];

export function useDesk() {
  const projects = useChats((s) => s.projects);
  const chats = useChats((s) => s.chats);
  const unseen = useChats((s) => s.unseen);
  const now = useMinute();
  const keepDays = useUi((s) => s.keepProjects);
  const shown = useUi((s) => (s.view === "project" ? s.projectId : null));
  const open = useChats(
    (s) =>
      (s.activeChatId
        ? s.chats.find((c) => c.id === s.activeChatId)?.projectIds
        : s.draft.projectIds)?.[0],
  );
  const kept = useRef(order);
  return useMemo(() => {
    const here = [shown, open].filter((id): id is string => !!id);
    const only = SCOPE && projects.filter((p) => p.id === SCOPE);
    const desk = only || onDesk({ projects, chats, unseen, here, keepDays, now });
    const by = chatsByProject(chats);
    order = keptOrder(kept.current, desk, by);
    kept.current = order;
    const known = new Map(desk.map((p) => [p.id, p]));
    return {
      desk: order.map((id) => known.get(id) as Project),
      by,
      all: only ? only.length : projects.length,
    };
  }, [projects, chats, unseen, shown, open, keepDays, now]);
}
