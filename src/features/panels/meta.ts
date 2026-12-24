import {
  FileCode2,
  FolderTree,
  Gauge,
  GitCompareArrows,
  ListChecks,
  type LucideIcon,
  SquareTerminal,
  Timer,
} from "lucide-react";
import type { PanelId, Side } from "@/lib/arrange";

export const PANEL: Record<PanelId, { label: string; hint: string; icon: LucideIcon }> = {
  changes: { label: "Changes", hint: "What the agent changed", icon: GitCompareArrows },
  terminal: { label: "Terminal", hint: "Your shells and running commands", icon: SquareTerminal },
  files: { label: "Files", hint: "The folder tree", icon: FolderTree },
  editor: { label: "Editor", hint: "Open files, apart from the tree", icon: FileCode2 },
  plan: { label: "Plan", hint: "The agent's steps", icon: ListChecks },
  limits: { label: "Limits", hint: "What is left of your plans", icon: Gauge },
  run: { label: "Run", hint: "What the agent does right now", icon: Timer },
};

export const SIDE_NAME: Record<Side, string> = {
  left: "Left",
  right: "Right",
  bottom: "Bottom",
};
