import { save } from "@tauri-apps/plugin-dialog";
import { toast } from "sonner";
import { errorMessage, ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";

export async function exportChat(chatId: string, title: string) {
  if (!inTauri) return;
  const name = title.replace(/[\\/:*?"<>|]+/g, " ").trim() || "chat";
  const path = await save({
    title: "Export chat",
    defaultPath: `${name}.md`,
    filters: [{ name: "Markdown", extensions: ["md"] }],
  });
  if (!path) return;
  try {
    await ipc.exportChat(chatId, path);
    toast.success("Exported", { description: path });
  } catch (e) {
    toast.error(errorMessage(e));
  }
}
