import {
  FileArchive,
  FileCode2,
  FileCog,
  FileImage,
  FileTerminal,
  FileText,
  Folder,
  FolderOpen,
} from "lucide-react";
import { cn } from "@/lib/cn";

const KINDS: [RegExp, typeof FileText][] = [
  [/\.(png|jpe?g|gif|webp|svg|ico|bmp|avif)$/i, FileImage],
  [/\.(md|mdx|txt|rst|log|csv|pdf)$|^(readme|license|changelog)/i, FileText],
  [/\.(sh|bash|zsh|fish|ps1|bat|cmd)$/i, FileTerminal],
  [/\.(zip|tar|gz|xz|zst|7z|rar|deb|rpm|appimage)$/i, FileArchive],
  [/\.(json|jsonc|ya?ml|toml|ini|conf|env|lock)$|^\./i, FileCog],
];

export function FileGlyph({ name, className }: { name: string; className?: string }) {
  const Icon = KINDS.find(([test]) => test.test(name))?.[1] ?? FileCode2;
  return <Icon className={cn("size-3.5 shrink-0 text-fg-4", className)} strokeWidth={1.7} />;
}

export function FolderGlyph({ open }: { open: boolean }) {
  const Icon = open ? FolderOpen : Folder;
  return (
    <Icon
      className={cn("size-3.5 shrink-0", open ? "text-iris/70" : "text-fg-4")}
      strokeWidth={1.7}
    />
  );
}
