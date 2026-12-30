import { toast } from "sonner";
import { create } from "zustand";
import { errorMessage, ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { CliChat } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { useUi } from "@/stores/ui";

interface FromTerminal {
  open: boolean;
  list: CliChat[] | null;
  busy: string | null;
}

export const useFromTerminal = create<FromTerminal>()(() => ({
  open: false,
  list: null,
  busy: null,
}));

export function showTerminalChats() {
  if (!inTauri) return;
  useFromTerminal.setState({ open: true });
  ipc
    .listCliChats()
    .then((list) => useFromTerminal.setState({ list }))
    .catch((e) => {
      useFromTerminal.setState({ open: false });
      toast.error(errorMessage(e));
    });
}

export async function bring(from: CliChat) {
  if (useFromTerminal.getState().busy) return;
  useFromTerminal.setState({ busy: from.id });
  const { draft, refresh, selectChat, chats } = useChats.getState();
  try {
    const chat = await ipc.bringCliChat(
      from.path,
      draft.effort,
      draft.approvalMode,
      draft.model ?? undefined,
    );
    if (!chats.some((c) => c.id === chat.id)) await refresh();
    selectChat(chat.id);
    useUi.getState().setView("chat");
    useFromTerminal.setState({ open: false });
  } catch (e) {
    toast.error(errorMessage(e));
  } finally {
    useFromTerminal.setState({ busy: null });
  }
}
