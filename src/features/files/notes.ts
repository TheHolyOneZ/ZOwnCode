import { toast } from "sonner";
import { errorMessage, fileIpc, ipc } from "@/lib/ipc";
import { join } from "@/lib/paths";
import { inTauri } from "@/lib/platform";
import { useFiles } from "@/stores/files";

const two = (n: number) => String(n).padStart(2, "0");

export async function newNote() {
  if (!inTauri) return;
  try {
    const { dataDir } = await ipc.appInfo();
    const d = new Date();
    const day = `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`;
    const name = `Note ${day} ${two(d.getHours())}.${two(d.getMinutes())}.${two(d.getSeconds())}.md`;
    const path = await fileIpc.make(join(join(dataDir, "notes"), name), false);
    await useFiles.getState().open(path);
  } catch (e) {
    toast.error(errorMessage(e));
  }
}
