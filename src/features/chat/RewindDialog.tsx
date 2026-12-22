import { FileCode2, FilePlus2, FileX2, TriangleAlert } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { basename, dirname } from "@/lib/format";
import { errorMessage, ipc } from "@/lib/ipc";
import type { RewindFile, RewindPreview, RewindStep } from "@/lib/types";
import { useChats } from "@/stores/chats";

interface Target {
  chatId: string;
  messageId: string;
}

export function requestRewind(target: Target) {
  window.dispatchEvent(new CustomEvent<Target>("zown:rewind", { detail: target }));
}

const STEP: Record<RewindStep, { word: string; icon: typeof FileCode2 }> = {
  restore: { word: "Put back", icon: FileCode2 },
  remove: { word: "Removed", icon: FileX2 },
  bring_back: { word: "Brought back", icon: FilePlus2 },
};

const files = (n: number) => `${n} ${n === 1 ? "file" : "files"}`;

export function RewindDialog() {
  const [target, setTarget] = useState<Target | null>(null);
  const [preview, setPreview] = useState<RewindPreview | null>(null);
  const [busy, setBusy] = useState(false);
  const main = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    const open = (e: Event) => {
      const to = (e as CustomEvent<Target>).detail;
      ipc
        .rewindPreview(to.chatId, to.messageId)
        .then((p) => {
          setPreview(p);
          setTarget(to);
        })
        .catch((err) => toast.error(errorMessage(err)));
    };
    window.addEventListener("zown:rewind", open);
    return () => window.removeEventListener("zown:rewind", open);
  }, []);

  const go = async (withFiles: boolean, withChat: boolean) => {
    if (!target) return;
    setBusy(true);
    const ok = await useChats
      .getState()
      .rewind(target.chatId, target.messageId, withFiles, withChat);
    setBusy(false);
    if (ok) setTarget(null);
  };

  const list = preview?.files ?? [];
  const after = (preview?.messages ?? 1) - 1;
  return (
    <Dialog open={!!target} onOpenChange={(o) => !o && !busy && setTarget(null)}>
      <DialogContent
        className="flex max-h-[min(620px,88vh)] w-[min(500px,92vw)] flex-col"
        onOpenAutoFocus={(e) => {
          e.preventDefault();
          main.current?.focus();
        }}
      >
        <div className="px-5 pt-5">
          <DialogTitle className="text-[17px] font-semibold tracking-[-0.01em] text-fg">
            Go back to before this message?
          </DialogTitle>
          <DialogDescription className="mt-1.5 text-ui text-fg-2">
            {after > 0
              ? `The message and everything after it leave the chat (${after} ${after === 1 ? "reply" : "messages"}).`
              : "The message leaves the chat."}{" "}
            Its text goes back into the message box.
          </DialogDescription>
        </div>
        {list.length > 0 && (
          <div className="mt-4 min-h-0 flex-1 overflow-y-auto px-5">
            <p className="text-ui text-fg">
              {files(list.length)} changed since then {list.length === 1 ? "goes" : "go"} back too:
            </p>
            <ul className="mt-2 overflow-hidden rounded-card border border-line">
              {list.map((f) => (
                <Row key={f.path} file={f} />
              ))}
            </ul>
            {list.some((f) => f.touched) && (
              <p className="mt-2.5 flex gap-2 text-2xs text-amber">
                <TriangleAlert className="mt-px size-3.5 shrink-0" strokeWidth={1.8} />
                Marked files were changed again after the agent's last edit. Those later changes are
                lost if you put the files back.
              </p>
            )}
          </div>
        )}
        <div className="mt-5 flex items-center gap-1.5 border-t border-line px-5 py-3.5">
          {list.length > 0 && (
            <Button size="sm" disabled={busy} onClick={() => void go(true, false)}>
              Only the files
            </Button>
          )}
          {list.length > 0 && (
            <Button size="sm" disabled={busy} onClick={() => void go(false, true)}>
              Only the chat
            </Button>
          )}
          <Button
            variant="secondary"
            size="sm"
            className="ml-auto"
            disabled={busy}
            onClick={() => setTarget(null)}
          >
            Cancel
          </Button>
          <Button
            ref={main}
            variant="primary"
            size="sm"
            disabled={busy}
            onClick={() => void go(true, true)}
          >
            Go back
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}

function Row({ file }: { file: RewindFile }) {
  const { word, icon: Icon } = STEP[file.step];
  return (
    <li
      title={file.display}
      className="flex h-9 items-center gap-2 border-b border-line px-2.5 last:border-b-0"
    >
      <Icon className="size-4 shrink-0 text-fg-4" strokeWidth={1.7} />
      <span className="min-w-0 flex-1 truncate text-ui">
        <span className="text-fg">{basename(file.display)}</span>
        <span className="ml-1.5 text-2xs text-fg-4">{dirname(file.display)}</span>
      </span>
      {file.touched && <TriangleAlert className="size-3.5 shrink-0 text-amber" strokeWidth={1.8} />}
      <span className="shrink-0 text-2xs text-fg-3">{word}</span>
    </li>
  );
}
