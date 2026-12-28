import { openUrl } from "@tauri-apps/plugin-opener";
import { toast } from "sonner";
import { copyText } from "./clipboard";
import { errorMessage } from "./ipc";
import { inTauri } from "./platform";

export const isWebLink = (href: string) => /^(https?:\/\/|mailto:|tel:)/i.test(href);

export async function openLink(url: string) {
  if (!inTauri) {
    window.open(url, "_blank", "noopener,noreferrer");
    return;
  }
  try {
    await openUrl(url);
  } catch (e) {
    toast.error(`Couldn't open the link. ${errorMessage(e)}`, {
      action: { label: "Copy it", onClick: () => void copyText(url) },
    });
  }
}
