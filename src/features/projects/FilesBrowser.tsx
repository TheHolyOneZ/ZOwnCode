import {
  Copy,
  FileQuestion,
  FolderOpen,
  Loader2,
  MessageSquarePlus,
  MousePointerClick,
} from "lucide-react";
import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { Segmented } from "@/components/ui/segmented";
import { Tip } from "@/components/ui/tooltip";
import { Markdown } from "@/features/chat/parts/Markdown";
import { copy } from "@/lib/clipboard";
import { highlight } from "@/lib/highlight";
import { errorMessage, ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { Attachment, Project, TreeEntry } from "@/lib/types";
import { useResolvedTheme, useUi } from "@/stores/ui";
import { chatIn, fileActions, fullPath, reveal } from "./actions";
import { FileTree } from "./FileTree";

const kb = (n: number) =>
  n < 1024
    ? `${n} B`
    : n < 1048576
      ? `${Math.round(n / 1024)} KB`
      : `${(n / 1048576).toFixed(1)} MB`;

type Loaded = { path: string; file: Attachment } | { path: string; error: string };

function Code({ text, name }: { text: string; name: string }) {
  const dark = useResolvedTheme() !== "dawn";
  const [html, setHtml] = useState<string | null>(null);
  useEffect(() => {
    let gone = false;
    setHtml(null);
    void highlight(text, name, dark).then((h) => {
      if (!gone) setHtml(h);
    });
    return () => {
      gone = true;
    };
  }, [text, name, dark]);
  if (html === null) {
    return (
      <div className="flex h-24 items-center justify-center text-fg-4">
        <Loader2 className="size-4 animate-spin" />
      </div>
    );
  }
  return (
    <div
      className="code-preview selectable min-h-0 flex-1 overflow-auto"
      // biome-ignore lint/security/noDangerouslySetInnerHtml: Shiki output, or our own escaped lines
      dangerouslySetInnerHTML={{ __html: html }}
    />
  );
}

function Preview({ project, loaded }: { project: Project; loaded: Loaded | null }) {
  const [mdSource, setMdSource] = useState(false);
  if (!loaded) {
    return (
      <div className="flex flex-1 flex-col items-center justify-center gap-3 px-8 text-center">
        <MousePointerClick className="size-6 text-fg-4" strokeWidth={1.5} />
        <p className="max-w-[34ch] text-ui text-fg-3">
          Pick a file to preview it. Right-click one to mention it in a chat or find it on disk.
        </p>
      </div>
    );
  }
  const path = loaded.path;
  const cut = path.lastIndexOf("/");
  const dir = cut >= 0 ? path.slice(0, cut + 1) : "";
  const name = cut >= 0 ? path.slice(cut + 1) : path;
  const isMd = /\.(md|mdx)$/i.test(name);
  const file = "file" in loaded ? loaded.file : null;
  const size = file && (file.kind === "file" || file.kind === "image") ? file.size : null;

  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col">
      <div className="flex h-11 shrink-0 items-center gap-3 border-b border-line pr-2 pl-4">
        <p className="min-w-0 flex-1 truncate font-mono text-[12.5px]">
          <span className="text-fg-4">{dir}</span>
          <span className="text-fg">{name}</span>
          {size !== null && <span className="ml-3 font-sans text-2xs text-fg-4">{kb(size)}</span>}
        </p>
        {isMd && file?.kind === "file" && (
          <Segmented
            value={mdSource ? "source" : "preview"}
            onChange={(v) => setMdSource(v === "source")}
            options={[
              { value: "preview", label: "Preview" },
              { value: "source", label: "Source" },
            ]}
            className="scale-90"
          />
        )}
        <div className="flex shrink-0 gap-0.5">
          <Tip label="Start a chat about this file">
            <Button
              size="icon"
              variant="ghost"
              aria-label="Start a chat about this file"
              onClick={() => chatIn(project.id, `@${path} `)}
            >
              <MessageSquarePlus />
            </Button>
          </Tip>
          <Tip label="Copy full path">
            <Button
              size="icon"
              variant="ghost"
              aria-label="Copy full path"
              onClick={() => copy(fullPath(project, path), "Path copied")}
            >
              <Copy />
            </Button>
          </Tip>
          {inTauri && (
            <Tip label="Show in file manager">
              <Button
                size="icon"
                variant="ghost"
                aria-label="Show in file manager"
                onClick={() => reveal(project.id, path)}
              >
                <FolderOpen />
              </Button>
            </Tip>
          )}
        </div>
      </div>

      {"error" in loaded ? (
        <Unpreviewable text={loaded.error} />
      ) : file?.kind === "image" ? (
        <div className="grid min-h-0 flex-1 place-items-center overflow-auto bg-[repeating-conic-gradient(var(--glass-2)_0_25%,transparent_0_50%)] bg-[length:18px_18px] p-6">
          <img
            src={`data:${file.mediaType};base64,${file.data}`}
            alt={name}
            className="max-h-full max-w-full rounded-ctl"
          />
        </div>
      ) : file?.kind === "file" ? (
        <>
          {isMd && !mdSource ? (
            <div className="min-h-0 flex-1 overflow-auto px-8 py-6">
              <div className="max-w-[72ch]">
                <Markdown text={file.content} />
              </div>
            </div>
          ) : (
            <Code text={file.content} name={name} />
          )}
          {file.truncated && (
            <p className="shrink-0 border-t border-line px-4 py-2 text-2xs text-fg-4">
              Showing the first 200 KB of {kb(file.size)}.
            </p>
          )}
        </>
      ) : file?.kind === "skipped" ? (
        <Unpreviewable text={file.reason} />
      ) : (
        <Unpreviewable text="Folders open in the tree." />
      )}
    </div>
  );
}

function Unpreviewable({ text }: { text: string }) {
  return (
    <div className="flex flex-1 flex-col items-center justify-center gap-3 px-8 text-center">
      <FileQuestion className="size-6 text-fg-4" strokeWidth={1.5} />
      <p className="max-w-[36ch] text-ui text-fg-3">{text}</p>
    </div>
  );
}

const README = /^readme(\.(md|markdown|txt|rst))?$/i;

export function FilesBrowser({ project }: { project: Project }) {
  const selected = useUi((s) => s.projectFile);
  const setSelected = useUi((s) => s.setProjectFile);
  const [loaded, setLoaded] = useState<Loaded | null>(null);

  useEffect(() => {
    if (!selected) {
      setLoaded(null);
      return;
    }
    if (!inTauri) return;
    let gone = false;
    ipc
      .readProjectFile(project.id, selected)
      .then((file) => !gone && setLoaded({ path: selected, file }))
      .catch((e) => !gone && setLoaded({ path: selected, error: errorMessage(e) }));
    return () => {
      gone = true;
    };
  }, [project.id, selected]);

  const onRoot = (entries: TreeEntry[]) => {
    if (useUi.getState().projectFile) return;
    const readme = entries.find((e) => !e.dir && README.test(e.name));
    if (readme) setSelected(readme.path);
  };

  return (
    <div className="lit-2 flex h-[max(460px,calc(100vh-150px))] overflow-hidden rounded-card bg-well">
      <div className="w-[272px] shrink-0 overflow-y-auto border-r border-line p-2">
        <FileTree
          project={project}
          selected={selected ?? undefined}
          onPick={(e) => setSelected(e.path)}
          onRoot={onRoot}
          menu={(e) => fileActions(project, e, { onPreview: () => setSelected(e.path) })}
        />
      </div>
      <Preview key={loaded?.path} project={project} loaded={loaded} />
    </div>
  );
}
