import { open } from "@tauri-apps/plugin-dialog";
import {
  ChevronDown,
  Eye,
  FileArchive,
  FolderOpen,
  GitFork,
  MessageSquarePlus,
  Plus,
  Power,
  TerminalSquare,
} from "lucide-react";
import { AnimatePresence } from "motion/react";
import * as mo from "motion/react-m";
import { useState } from "react";
import { ContextActions } from "@/components/ui/actions";
import { Button } from "@/components/ui/button";
import { Menu, MenuContent, MenuItem, MenuTrigger } from "@/components/ui/menu";
import { LIST, Page, PageHead, ROW } from "@/components/ui/page";
import { Switch } from "@/components/ui/switch";
import { Tip } from "@/components/ui/tooltip";
import { cn } from "@/lib/cn";
import { inTauri } from "@/lib/platform";
import type { Skill, SkillSource } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { NEW_CHAT, useDrafts } from "@/stores/drafts";
import { useSkills } from "@/stores/skills";
import { useUi } from "@/stores/ui";
import { ImportDialog } from "./ImportDialog";
import { KitsSection } from "./Kits";
import { SkillSheet } from "./SkillSheet";

const EASE = [0.22, 1, 0.36, 1] as const;

function ago(ts: number, now = Date.now()) {
  const d = Math.floor((now - ts) / 86_400_000);
  if (d < 1) return "today";
  if (d === 1) return "yesterday";
  if (d < 30) return `${d} days ago`;
  return new Date(ts).toLocaleDateString(undefined, { month: "long", day: "numeric" });
}

export function sourceLabel(s: Skill): string {
  switch (s.source) {
    case "claude":
      return "From Claude Code";
    case "github": {
      const m = s.sourceRef?.match(/github\.com\/([^/]+\/[^/]+)/);
      return m ? `From GitHub, ${m[1]}` : "From GitHub";
    }
    case "zip":
      return "From a zip file";
    default:
      return "From a folder";
  }
}

export function SkillsView() {
  const skills = useSkills((s) => s.skills);
  const loaded = useSkills((s) => s.loaded);
  const [source, setSource] = useState<SkillSource | null>(null);
  const [openId, setOpenId] = useState<string | null>(null);
  const enabled = skills.filter((s) => s.enabled).length;

  const pickFolder = async () => {
    if (!inTauri) return;
    const path = await open({ directory: true, multiple: false, title: "Choose a skill folder" });
    if (typeof path === "string") setSource({ kind: "folder", value: path });
  };
  const pickZip = async () => {
    if (!inTauri) return;
    const path = await open({
      multiple: false,
      title: "Choose a skill archive",
      filters: [{ name: "Skill archive", extensions: ["zip", "skill"] }],
    });
    if (typeof path === "string") setSource({ kind: "zip", value: path });
  };

  const ways = [
    {
      icon: TerminalSquare,
      label: "From Claude Code",
      hint: "The ones already installed on this computer",
      go: () => setSource({ kind: "claude" }),
    },
    {
      icon: GitFork,
      label: "From GitHub",
      hint: "A repository, or one folder in it",
      go: () => setSource({ kind: "github" }),
    },
    {
      icon: FolderOpen,
      label: "From a folder",
      hint: "One with a SKILL.md inside",
      go: () => void pickFolder(),
    },
    {
      icon: FileArchive,
      label: "From a zip file",
      hint: "A .zip or .skill file",
      go: () => void pickZip(),
    },
  ];

  return (
    <Page>
      <PageHead
        title="Skills"
        actions={
          skills.length > 0 && (
            <Menu>
              <MenuTrigger asChild>
                <Button variant="primary" size="sm">
                  <Plus /> Add skills <ChevronDown />
                </Button>
              </MenuTrigger>
              <MenuContent align="end" className="w-[200px]">
                {ways.map((w) => (
                  <MenuItem key={w.label} onSelect={w.go}>
                    <w.icon /> {w.label}
                  </MenuItem>
                ))}
              </MenuContent>
            </Menu>
          )
        }
      >
        {skills.length === 0
          ? "A skill is a folder that teaches the agent one task, like writing your release notes or filling in a PDF. It loads when a task calls for it."
          : `${enabled} of ${skills.length} on. The agent loads a skill when a task matches it, or when you start a message with /name.`}
      </PageHead>

      {skills.length > 0 && (
        <div className={cn(LIST, "mt-6")}>
          <AnimatePresence initial={false}>
            {skills.map((s) => (
              <SkillRow key={s.id} skill={s} onOpen={() => setOpenId(s.id)} />
            ))}
          </AnimatePresence>
        </div>
      )}

      {loaded && skills.length === 0 && (
        <div className={cn(LIST, "mt-6")}>
          {ways.map((w) => (
            <button
              key={w.label}
              type="button"
              onClick={w.go}
              className={cn(
                ROW,
                "flex w-full items-center gap-3.5 px-4 py-2.5 text-left transition-colors hover:bg-glass",
              )}
            >
              <span className="grid size-7 shrink-0 place-items-center rounded-ctl bg-glass-2 text-fg-2">
                <w.icon className="size-4" strokeWidth={1.7} />
              </span>
              <span className="min-w-0 flex-1">
                <span className="block text-ui font-medium text-fg">{w.label}</span>
                <span className="mt-0.5 block text-2xs text-fg-3">{w.hint}</span>
              </span>
              <Plus className="size-4 shrink-0 text-fg-3" strokeWidth={1.8} />
            </button>
          ))}
        </div>
      )}
      <KitsSection />

      <ImportDialog source={source} onClose={() => setSource(null)} />
      <SkillSheet id={openId} onClose={() => setOpenId(null)} />
    </Page>
  );
}

function SkillRow({ skill, onOpen }: { skill: Skill; onOpen: () => void }) {
  const setEnabled = useSkills((s) => s.setEnabled);
  const menu = () => [
    { label: "Open", icon: Eye, onSelect: onOpen },
    {
      label: skill.enabled ? "Turn off" : "Turn on",
      icon: Power,
      onSelect: () => void setEnabled(skill.id, !skill.enabled),
    },
    skill.enabled && {
      label: "Use in a new chat",
      icon: MessageSquarePlus,
      onSelect: () => {
        const { newChat } = useChats.getState();
        newChat();
        useDrafts.getState().setText(NEW_CHAT, `/${skill.name} `);
        useUi.getState().setView("chat");
      },
    },
  ];
  return (
    <ContextActions actions={menu}>
      <mo.div
        layout
        initial={{ opacity: 0 }}
        animate={{ opacity: 1 }}
        exit={{ opacity: 0, height: 0 }}
        transition={{ duration: 0.25, ease: EASE }}
        className={cn(
          ROW,
          "group flex items-center gap-5 px-4 py-2.5 transition-colors hover:bg-glass",
        )}
      >
        <button type="button" onClick={onOpen} className="min-w-0 flex-1 text-left">
          <span className="flex min-w-0 items-baseline gap-2.5">
            <span
              className={cn(
                "shrink-0 font-mono text-[12.5px]",
                skill.enabled ? "text-fg" : "text-fg-3",
              )}
            >
              /{skill.name}
            </span>
            <span className="min-w-0 truncate text-2xs text-fg-4">
              {sourceLabel(skill)}, {ago(skill.installedAt)}
              {skill.hasScripts && ", runs scripts"}
            </span>
          </span>
          <span
            className={cn(
              "mt-0.5 line-clamp-1 max-w-[90ch] text-2xs",
              skill.enabled ? "text-fg-3" : "text-fg-4",
            )}
          >
            {skill.description}
          </span>
        </button>
        <Tip label={skill.enabled ? "Turn off" : "Turn on"}>
          <span className="flex">
            <Switch
              checked={skill.enabled}
              onCheckedChange={(v) => void setEnabled(skill.id, v)}
              aria-label={`Use /${skill.name}`}
            />
          </span>
        </Tip>
      </mo.div>
    </ContextActions>
  );
}
