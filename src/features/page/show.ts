import { toast } from "sonner";
import { openLink } from "@/lib/openLink";
import { localAddress } from "@/lib/ownWidgets";
import { IS_PANEL, type PointedFile, SPEC } from "@/lib/windows";
import { useChats } from "@/stores/chats";
import { useUi } from "@/stores/ui";
import { home, sendTo, windowOf } from "@/stores/windows";

type Chats = ReturnType<typeof useChats.getState>;

export const pageKey = (s: Pick<Chats, "chats" | "activeChatId" | "draft">) =>
  (s.chats.find((c) => c.id === s.activeChatId)?.projectIds ?? s.draft.projectIds)[0] ?? "";

export function showPage(address: string) {
  if (IS_PANEL && SPEC?.panel !== "page") return sendTo(home(), { do: "page", address });
  useUi.getState().setPage(pageKey(useChats.getState()), address);
  if (IS_PANEL) return;
  const own = windowOf("page");
  if (own) return sendTo(own.id, { do: "page", address });
  useUi.getState().setView("chat");
  useUi.getState().showPanel("page");
}

export function followLink(url: string) {
  const here = localAddress(url);
  if (here) showPage(here);
  else void openLink(url);
}

export const ATTACH = "zown:attach";
export interface AttachRequest {
  text: string;
  files: PointedFile[];
}

export async function sendPointed(text: string, files: PointedFile[], now: boolean) {
  if (IS_PANEL) return sendTo(home(), { do: "pointed", text, files, now });
  const s = useChats.getState();
  const chat = s.chats.find((c) => c.id === s.activeChatId);
  if (chat?.media || (!chat && s.draft.media)) s.newChat();
  const put = () =>
    requestAnimationFrame(() =>
      window.dispatchEvent(new CustomEvent<AttachRequest>(ATTACH, { detail: { text, files } })),
    );
  if (!now) {
    useUi.getState().setBigPanel(null);
    return put();
  }
  if (chat && !chat.media && (chat.status === "running" || chat.status === "waiting")) {
    s.queue(chat.id, { text, images: [], files });
    toast.success("Added. The agent gets it after the current step.");
    return;
  }
  window.dispatchEvent(new Event("zown:latest"));
  if (await useChats.getState().send(text, { images: [], files })) {
    if (useUi.getState().bigPanel) toast.success("Sent. The agent is on it.");
  } else put();
}
