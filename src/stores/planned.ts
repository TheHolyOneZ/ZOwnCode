import { toast } from "sonner";
import { create } from "zustand";
import { errorMessage, ipc, onPlanned } from "@/lib/ipc";
import { findModel } from "@/lib/models";
import { fitting } from "@/lib/modes";
import { EVERY_DAY } from "@/lib/planned";
import { inTauri } from "@/lib/platform";
import type { ChatMode, PlannedTask } from "@/lib/types";
import { useChats } from "./chats";
import { useUi } from "./ui";

interface PlannedStore {
  list: PlannedTask[];
  form: PlannedTask | null;
}

export const usePlanned = create<PlannedStore>()(() => ({ list: [], form: null }));

export const UNATTENDED: ChatMode[] = ["agent", "ask", "native"];

let started = false;

export async function startPlanned() {
  if (started || !inTauri) return;
  started = true;
  await onPlanned((list) => usePlanned.setState({ list }));
  usePlanned.setState({ list: await ipc.listPlanned().catch(() => []) });
}

export function planTask(about: Partial<PlannedTask> = {}) {
  const { draft, chats, activeChatId, models } = useChats.getState();
  const chat =
    useUi.getState().view === "chat" ? chats.find((c) => c.id === activeChatId) : undefined;
  const from = chat && !chat.media ? chat : draft;
  const model = from.model ?? useChats.getState().defaultModel;
  if (!model) {
    toast.error("Connect a model first. Then you can plan tasks for it.");
    return;
  }
  const mode = about.mode ?? from.mode;
  usePlanned.setState({
    form: {
      id: "",
      name: "",
      text: "",
      projectId: from.projectIds[0],
      model,
      effort: from.effort,
      approvalMode: from.approvalMode,
      ownCopy: false,
      sameChat: false,
      catchUp: true,
      awake: false,
      on: true,
      when: { kind: "weekly", minute: 180, days: EVERY_DAY },
      runs: [],
      ...about,
      mode: fitting(
        UNATTENDED.includes(mode) ? mode : "agent",
        findModel(models, model)?.providerKind,
      ),
    },
  });
}

export const editTask = (task: PlannedTask) => usePlanned.setState({ form: task });
export const closeForm = () => usePlanned.setState({ form: null });

export async function saveTask(task: PlannedTask): Promise<PlannedTask | null> {
  try {
    return await ipc.savePlanned(task);
  } catch (e) {
    toast.error(errorMessage(e));
    return null;
  }
}

export async function dropTask(task: PlannedTask) {
  try {
    await ipc.deletePlanned(task.id);
    toast(`Deleted ${task.name}`, {
      action: { label: "Undo", onClick: () => void saveTask({ ...task, on: false }) },
    });
  } catch (e) {
    toast.error(errorMessage(e));
  }
}

export async function runTask(task: PlannedTask) {
  try {
    const id = await ipc.runPlanned(task.id);
    toast(`Started ${task.name}`, {
      action: { label: "Open", onClick: () => openRun(id) },
    });
  } catch (e) {
    toast.error(errorMessage(e));
  }
}

export function openRun(chatId: string) {
  const { chats, selectChat } = useChats.getState();
  if (!chats.some((c) => c.id === chatId)) {
    toast("That chat isn't there anymore.");
    return;
  }
  selectChat(chatId);
  useUi.getState().setView("chat");
}
