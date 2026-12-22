import { openUrl } from "@tauri-apps/plugin-opener";
import { ArrowUpRight, FolderOpen, Gamepad2, Globe, LayoutGrid } from "lucide-react";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { ROW } from "@/components/ui/page";
import { cn } from "@/lib/cn";
import { errorMessage, ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { AppInfo } from "@/lib/types";
import icon from "../../../src-tauri/icons/128x128@2x.png";
import { Group, Row } from "./parts";

const LINKS = [
  {
    icon: Globe,
    label: "Homepage",
    hint: "What ZOwnCode does, and the downloads for Linux, Windows and macOS",
    url: "https://zsync.eu/zowncode/",
  },
  {
    icon: GitHubMark,
    label: "GitHub",
    hint: "Source code and releases by TheHolyOneZ",
    url: "https://github.com/TheHolyOneZ",
  },
  {
    icon: LayoutGrid,
    label: "More projects",
    hint: "Free desktop apps for Windows and Linux",
    url: "https://zsync.eu/",
  },
  {
    icon: Gamepad2,
    label: "Game mods",
    hint: "Mod menus for PC games",
    url: "https://zlogic.eu/",
  },
];

const OS: Record<string, string> = { linux: "Linux", windows: "Windows", macos: "macOS" };

export function About() {
  const [info, setInfo] = useState<AppInfo | null>(null);
  useEffect(() => {
    if (inTauri)
      ipc
        .appInfo()
        .then(setInfo)
        .catch(() => {});
  }, []);
  return (
    <>
      <div className="flex items-center gap-5 pr-8">
        <img src={icon} alt="" className="-ml-0.5 size-[76px] shrink-0" draggable={false} />
        <div>
          <h2 className="text-[26px] leading-8 font-semibold tracking-[-0.015em] text-ink">
            ZOwnCode
          </h2>
          <p className="mt-0.5 text-ui text-fg-3">
            Version {info?.version ?? "dev"}
            {info && ` for ${OS[info.os] ?? info.os}`}
          </p>
        </div>
      </div>
      <p className="mt-5 mb-7 max-w-[64ch] text-ui leading-relaxed text-fg-2">
        A desktop workspace for coding with AI models. Bring your own Claude or ChatGPT plan, an API
        key, or a model that runs on this computer. It reads and edits your projects, runs commands
        and makes images, and asks before it does anything you haven't allowed. Your chats and
        settings stay on this computer.
      </p>

      <Group title="Links" list>
        {LINKS.map((l) => (
          <button
            key={l.url}
            type="button"
            title={l.url}
            onClick={() => openUrl(l.url).catch((e) => toast.error(errorMessage(e)))}
            className={cn(
              ROW,
              "group flex w-full items-center gap-3.5 px-4 py-2.5 text-left transition-colors hover:bg-glass",
            )}
          >
            <l.icon className="size-4 shrink-0 text-fg-3 transition-colors group-hover:text-iris" />
            <span className="min-w-0 flex-1">
              <span className="block text-ui text-fg">{l.label}</span>
              <span className="mt-0.5 block text-2xs text-fg-3">{l.hint}</span>
            </span>
            <span className="shrink-0 text-2xs text-fg-3">
              {l.url.replace("https://", "").replace(/\/$/, "")}
            </span>
            <ArrowUpRight className="size-3.5 shrink-0 text-fg-4 transition-colors group-hover:text-fg-2" />
          </button>
        ))}
      </Group>

      <Group title="On this computer" list>
        <Row label="Data folder" hint={info?.dataDir ?? "Chats, settings and memories"}>
          <Button
            variant="secondary"
            size="sm"
            disabled={!info}
            onClick={() => ipc.openDataDir().catch((e) => toast.error(errorMessage(e)))}
          >
            <FolderOpen />
            Open folder
          </Button>
        </Row>
        <Row label="System">
          <span className="text-ui text-fg-2">
            {info ? `${OS[info.os] ?? info.os}, ${info.arch}` : "Browser"}
          </span>
        </Row>
        <Row
          label="License"
          hint="Free and open source. Model logos by lobe-icons, model data by models.dev, some effects from React Bits."
        >
          <span className="shrink-0 text-ui text-fg-2">GPL-3.0</span>
        </Row>
      </Group>
    </>
  );
}

function GitHubMark({ className }: { className?: string }) {
  return (
    <svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true" className={className}>
      <path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27s1.36.09 2 .27c1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8" />
    </svg>
  );
}
