import { open } from "@tauri-apps/plugin-dialog";
import { toast } from "sonner";
import { create } from "zustand";
import { errorMessage, ipc } from "@/lib/ipc";
import { nameOf } from "@/lib/paths";
import { inTauri } from "@/lib/platform";
import type { FolderLook } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { useUi } from "@/stores/ui";

export interface Adding {
  looks: FolderLook[] | null;
  busy: boolean;
}

export const useAdding = create<Adding>()(() => ({ looks: null, busy: false }));

const fresh = (l: FolderLook) => l.found.filter((f) => f.likely && !f.known);

export async function addFolders(given?: string[]) {
  if (!inTauri) return;
  const picked =
    given ??
    (await open({
      directory: true,
      multiple: true,
      title: "Add projects. Pick one, several, or the folder they are in",
    }));
  const paths = typeof picked === "string" ? [picked] : (picked ?? []);
  if (paths.length === 0) return;
  useAdding.setState({ busy: true });
  try {
    const looks = await Promise.all(paths.map((p) => ipc.lookForProjects(p)));
    const crates = looks.filter((l) => !l.isProject && fresh(l).length > 0);
    const plain = looks.filter((l) => !crates.includes(l)).map((l) => l.path);
    if (crates.length > 0) useAdding.setState({ looks: crates });
    if (plain.length === 1 && crates.length === 0) {
      const project = await useChats.getState().addProject(plain[0]);
      if (project) useUi.getState().openProject(project.id);
    } else if (plain.length > 0) {
      tell((await useChats.getState().addProjects(plain)).length);
    }
  } catch (e) {
    toast.error(errorMessage(e));
  } finally {
    useAdding.setState({ busy: false });
  }
}

export function tell(count: number) {
  if (count === 0) return;
  toast.success(`Added ${count} ${count === 1 ? "project" : "projects"}`, {
    description: "They wait under All projects until you use them.",
    action: { label: "Show", onClick: () => useUi.getState().setView("projects") },
  });
}

export const crateName = (looks: FolderLook[]) =>
  looks.length === 1 ? nameOf(looks[0].path) : `${looks.length} folders`;
