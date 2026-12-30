import {
  AppWindow,
  Archive,
  ArrowRightFromLine,
  AtSign,
  Brain,
  Copy,
  Eye,
  FolderInput,
  FolderMinus,
  FolderOpen,
  FolderTree,
  LayoutDashboard,
  ListChecks,
  MessageSquarePlus,
  Pencil,
  Pin,
  PinOff,
  Plus,
  Trash2,
} from "lucide-react";
import { toast } from "sonner";
import type { Actions } from "@/components/ui/actions";
import { copy } from "@/lib/clipboard";
import { errorMessage, ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { Chat, Project } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { NEW_CHAT, useDrafts } from "@/stores/drafts";
import { useSelection } from "@/stores/selection";
import { useUi } from "@/stores/ui";
import { openChat, openProjectWindow } from "@/stores/windows";
import { ProjectIcon } from "./ProjectIcon";

export function reveal(projectId: string, path = "", chatId?: string) {
  if (!inTauri) return;
  ipc.revealPath(projectId, path, chatId).catch((e) => toast.error(errorMessage(e)));
}

export function fullPath(project: Project, rel: string) {
  const sep = project.path.includes("\\") ? "\\" : "/";
  return rel && rel !== "." ? `${project.path}${sep}${rel.replaceAll("/", sep)}` : project.path;
}

export function chatIn(projectId: string, text = "") {
  const { newChat } = useChats.getState();
  newChat(projectId);
  if (text) useDrafts.getState().setText(NEW_CHAT, text);
  useUi.getState().setView("chat");
}

export function projectActions(project: Project, { onPage = false } = {}): Actions {
  const ui = useUi.getState();
  return [
    !onPage && {
      label: "Open project",
      icon: LayoutDashboard,
      onSelect: () => ui.openProject(project.id),
    },
    { label: "New chat", icon: Plus, onSelect: () => chatIn(project.id) },
    inTauri && {
      label: "Open in a new window",
      icon: AppWindow,
      onSelect: () => void openProjectWindow(project.id),
    },
    {
      label: "Browse files",
      icon: FolderTree,
      onSelect: () => ui.openProject(project.id, "files"),
    },
    {
      label: project.pinned ? "Unpin" : "Pin to the sidebar",
      icon: project.pinned ? PinOff : Pin,
      onSelect: () => useChats.getState().pinProjects([project.id], !project.pinned),
    },
    {
      label: "Put away",
      icon: ArrowRightFromLine,
      onSelect: () => useChats.getState().putAway([project.id]),
    },
    { label: "Project memories", icon: Brain, onSelect: () => ui.openMemories(project.id) },
    "-",
    inTauri && {
      label: "Show in file manager",
      icon: FolderOpen,
      onSelect: () => reveal(project.id),
    },
    { label: "Copy path", icon: Copy, onSelect: () => copy(project.path, "Path copied") },
    {
      label: "Select its chats",
      icon: ListChecks,
      onSelect: () =>
        useSelection.getState().addChats(
          useChats
            .getState()
            .chats.filter((c) => c.projectIds[0] === project.id)
            .map((c) => c.id),
        ),
    },
    "-",
    {
      label: "Remove from ZOwnCode",
      icon: FolderMinus,
      danger: true,
      onSelect: () => {
        if (useUi.getState().projectId === project.id && useUi.getState().view === "project") {
          ui.setView("chat");
        }
        void useChats.getState().removeProject(project.id);
      },
    },
  ];
}

export function chatActions(chat: Chat, { onRename }: { onRename?: () => void } = {}): Actions {
  const { projects, patchChat, archiveChat, deleteChat } = useChats.getState();
  const primary = chat.projectIds[0];
  return [
    onRename && {
      label: "Rename",
      icon: Pencil,
      onSelect: () => setTimeout(onRename, 0),
    },
    {
      label: "Select",
      icon: ListChecks,
      onSelect: () => useSelection.getState().toggleChat(chat.id),
    },
    inTauri && {
      label: "Open in a new window",
      icon: AppWindow,
      onSelect: () => void openChat(chat.id),
    },
    {
      label: chat.pinned ? "Unpin" : "Pin",
      icon: chat.pinned ? PinOff : Pin,
      onSelect: () => void patchChat(chat.id, { pinned: !chat.pinned }),
    },
    projects.length > 0 && {
      label: "Move to project",
      icon: FolderInput,
      items: [
        ...projects.map((p) => ({
          label: p.name,
          leading: <ProjectIcon project={p} size={16} />,
          disabled: p.id === primary,
          onSelect: () =>
            void patchChat(chat.id, {
              projectIds: [p.id, ...chat.projectIds.filter((id) => id !== p.id)],
            }),
        })),
        "-",
        {
          label: "No project",
          disabled: chat.projectIds.length === 0,
          onSelect: () => void patchChat(chat.id, { projectIds: [] }),
        },
      ],
    },
    { label: "Archive", icon: Archive, onSelect: () => void archiveChat(chat.id) },
    "-",
    { label: "Delete", icon: Trash2, danger: true, onSelect: () => void deleteChat(chat.id) },
  ];
}

export function fileActions(
  project: Project,
  entry: { path: string; dir: boolean },
  {
    onMention,
    onPreview,
    chatId,
  }: { onMention?: () => void; onPreview?: () => void; chatId?: string } = {},
): Actions {
  return [
    onPreview && !entry.dir && { label: "Preview", icon: Eye, onSelect: onPreview },
    onMention && { label: "Mention in message", icon: AtSign, onSelect: onMention },
    {
      label: "Start a chat about this",
      icon: MessageSquarePlus,
      onSelect: () => chatIn(project.id, `@${entry.path} `),
    },
    "-",
    { label: "Copy relative path", icon: Copy, onSelect: () => copy(entry.path, "Path copied") },
    {
      label: "Copy full path",
      icon: Copy,
      onSelect: () => copy(fullPath(project, entry.path), "Path copied"),
    },
    inTauri && {
      label: "Show in file manager",
      icon: FolderOpen,
      onSelect: () => reveal(project.id, entry.path, chatId),
    },
  ];
}
