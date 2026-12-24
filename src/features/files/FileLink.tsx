import { useEffect, useState } from "react";
import { fileIpc } from "@/lib/ipc";
import { looksLikeFile, stripLine } from "@/lib/paths";
import { inTauri } from "@/lib/platform";
import { useActiveChat, useChats } from "@/stores/chats";
import { openInPanel, openNamed } from "@/stores/files";

type Asked = { name: string; done: (path: string | null) => void };

const known = new Map<string, string | null>();
let queue: Asked[] = [];
let timer: ReturnType<typeof setTimeout> | undefined;

function ask(name: string, chatId: string, projectIds: string[]): Promise<string | null> {
  return new Promise((done) => {
    queue.push({ name, done });
    if (timer) return;
    timer = setTimeout(async () => {
      const list = queue;
      queue = [];
      timer = undefined;
      const names = [...new Set(list.map((q) => q.name))];
      const found = await fileIpc.locate(names, projectIds, chatId).catch(() => []);
      for (const q of list) q.done(found[names.indexOf(q.name)] ?? null);
    }, 40);
  });
}

function useLocated(text: string): string | null {
  const chat = useActiveChat();
  const settled = useChats((s) => (chat ? (s.changes[chat.id] ?? 0) : 0));
  const [path, setPath] = useState<string | null>(null);
  const chatId = chat?.id;
  const projects = chat?.projectIds.join() ?? "";
  useEffect(() => {
    if (!inTauri || !chatId || !looksLikeFile(text)) {
      setPath(null);
      return;
    }
    const key = `${chatId} ${settled} ${projects} ${text}`;
    const have = known.get(key);
    if (have !== undefined) {
      setPath(have);
      return;
    }
    let gone = false;
    void ask(text, chatId, projects ? projects.split(",") : []).then((found) => {
      if (known.size > 2000) known.clear();
      known.set(key, found);
      if (!gone) setPath(found);
    });
    return () => {
      gone = true;
    };
  }, [text, chatId, projects, settled]);
  return path;
}

export function InlineCode({ children }: { children?: React.ReactNode }) {
  const text = typeof children === "string" ? children : "";
  const path = useLocated(text);
  if (!path) return <code data-streamdown="inline-code">{children}</code>;
  return (
    <button
      type="button"
      title={`Open ${path}`}
      onClick={() => void openInPanel(path, stripLine(text).line)}
      className="file-link"
    >
      <code data-streamdown="inline-code">{children}</code>
    </button>
  );
}

export const openFromChat = (name: string, line?: number) => void openNamed(name, line);
