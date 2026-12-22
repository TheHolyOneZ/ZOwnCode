import { ArchiveRestore, FolderOpen, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { ROW } from "@/components/ui/page";
import { cn } from "@/lib/cn";
import { relativeTime } from "@/lib/format";
import { errorMessage, ipc } from "@/lib/ipc";
import { inTauri, modKey } from "@/lib/platform";
import type { Chat } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { Group, Header, Row, Rows } from "./parts";

export function Data() {
  const [dir, setDir] = useState("");
  const [archived, setArchived] = useState<Chat[] | null>(null);
  const [confirm, setConfirm] = useState<string | null>(null);

  useEffect(() => {
    if (!inTauri) {
      setArchived([]);
      return;
    }
    ipc
      .dataDir()
      .then(setDir)
      .catch(() => {});
    ipc
      .listArchivedChats()
      .then(setArchived)
      .catch((e) => toast.error(errorMessage(e)));
  }, []);

  const restore = async (c: Chat) => {
    try {
      const chat = await ipc.unarchiveChat(c.id);
      setArchived((a) => a?.filter((x) => x.id !== c.id) ?? null);
      useChats.setState((s) => ({ chats: [chat, ...s.chats.filter((x) => x.id !== chat.id)] }));
      toast.success("Restored", { description: c.title });
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };

  const remove = async (c: Chat) => {
    if (confirm !== c.id) return setConfirm(c.id);
    setConfirm(null);
    try {
      await ipc.deleteChat(c.id);
      setArchived((a) => a?.filter((x) => x.id !== c.id) ?? null);
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };

  return (
    <>
      <Header
        title="Data"
        sub="Everything stays on this computer: chats, memories, skills and settings. API keys are in your system keychain."
      />
      <Rows>
        <Row
          label="Data folder"
          hint={dir || "Where ZOwnCode keeps its database and installed skills."}
        >
          <Button
            variant="secondary"
            size="sm"
            disabled={!inTauri}
            onClick={() => ipc.openDataDir().catch((e) => toast.error(errorMessage(e)))}
          >
            <FolderOpen /> Open folder
          </Button>
        </Row>
        <Row
          label="Export a chat"
          hint={`With a chat open, press ${modKey}+K and choose Export as Markdown.`}
        >
          <span />
        </Row>
      </Rows>
      <Group title="Archived chats" list={!!archived?.length}>
        {archived?.length === 0 && (
          <p className="text-ui text-fg-3">
            No archived chats. Archive one from its menu in the sidebar.
          </p>
        )}
        {archived?.map((c) => (
          <div key={c.id} className={cn(ROW, "flex h-10 items-center gap-3 pr-2 pl-4")}>
            <span className="min-w-0 flex-1 truncate text-ui text-fg-2">{c.title}</span>
            <span className="shrink-0 text-2xs text-fg-4">{relativeTime(c.updatedAt)}</span>
            <Button variant="ghost" size="xs" onClick={() => restore(c)}>
              <ArchiveRestore /> Restore
            </Button>
            <Button
              variant={confirm === c.id ? "danger" : "ghost"}
              size="xs"
              onClick={() => remove(c)}
              aria-label={`Delete ${c.title}`}
            >
              <Trash2 /> {confirm === c.id ? "Delete for good" : ""}
            </Button>
          </div>
        ))}
      </Group>
    </>
  );
}
