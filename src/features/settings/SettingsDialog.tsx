import {
  ArrowRightLeft,
  Bot,
  Cpu,
  Database,
  Info,
  Keyboard,
  KeyRound,
  Layers,
  Monitor,
  Palette,
  Plug,
  ShieldCheck,
  Smartphone,
  SquareTerminal,
  Workflow,
  X,
} from "lucide-react";
import * as m from "motion/react-m";
import { useRef } from "react";
import { CrashGuard } from "@/components/CrashGuard";
import { Dialog, DialogClose, DialogContent, DialogTitle } from "@/components/ui/dialog";
import { Handle } from "@/components/ui/handle";
import { cn } from "@/lib/cn";
import { SETTINGS_NAV_W, type SettingsSection, useUi } from "@/stores/ui";
import { About } from "./About";
import { Agent } from "./Agent";
import { Agents } from "./Agents";
import { Appearance } from "./Appearance";
import { Data } from "./Data";
import { Desktop } from "./Desktop";
import { Limits } from "./Limits";
import { Models } from "./Models";
import { Ollama } from "./Ollama";
import { Phone } from "./Phone";
import { Providers } from "./Providers";
import { Shortcuts } from "./Shortcuts";
import { TerminalSettings } from "./TerminalSettings";
import { Tools } from "./Tools";
import { Workflows } from "./Workflows";

const GROUPS: {
  title: string;
  items: { id: SettingsSection; label: string; icon: typeof Info }[];
}[] = [
  {
    title: "Models and accounts",
    items: [
      { id: "providers", label: "Providers", icon: KeyRound },
      { id: "models", label: "Models", icon: Layers },
      { id: "ollama", label: "Ollama", icon: Cpu },
      { id: "agents", label: "Agents", icon: Bot },
      { id: "limits", label: "Limits", icon: ArrowRightLeft },
    ],
  },
  {
    title: "How it works",
    items: [
      { id: "agent", label: "Behavior", icon: ShieldCheck },
      { id: "tools", label: "Tools", icon: Plug },
      { id: "workflows", label: "Workflows", icon: Workflow },
    ],
  },
  {
    title: "The app",
    items: [
      { id: "desktop", label: "Desktop", icon: Monitor },
      { id: "phone", label: "Phone", icon: Smartphone },
      { id: "appearance", label: "Appearance", icon: Palette },
      { id: "terminal", label: "Terminal", icon: SquareTerminal },
      { id: "shortcuts", label: "Shortcuts", icon: Keyboard },
      { id: "data", label: "Data", icon: Database },
      { id: "about", label: "About", icon: Info },
    ],
  },
];

export function SettingsDialog() {
  const open = useUi((s) => s.settingsOpen);
  const close = useUi((s) => s.closeSettings);
  const section = useUi((s) => s.settingsSection);
  const openSettings = useUi((s) => s.openSettings);
  const navWidth = useUi((s) => s.settingsNav);
  const setSettingsNav = useUi((s) => s.setSettingsNav);
  const nav = useRef<HTMLElement>(null);

  return (
    <Dialog open={open} onOpenChange={(o) => !o && close()}>
      <DialogContent
        className="flex h-[min(760px,88vh)] w-[min(1040px,94vw)] overflow-hidden p-0"
        aria-describedby={undefined}
        onOpenAutoFocus={(e) => e.preventDefault()}
      >
        <nav
          ref={nav}
          className="flex shrink-0 flex-col overflow-y-auto border-r border-line bg-well p-2.5"
          style={{ width: navWidth }}
        >
          <DialogTitle className="px-2 pt-1.5 pb-1 text-ui font-medium text-fg">
            Settings
          </DialogTitle>
          {GROUPS.map((g) => (
            <div key={g.title} className="mt-3 flex flex-col gap-px">
              <h3 className="px-2 pb-1 text-2xs text-fg-4">{g.title}</h3>
              {g.items.map(({ id, label, icon: Icon }) => (
                <button
                  key={id}
                  type="button"
                  aria-current={section === id ? "page" : undefined}
                  onClick={() => openSettings(id)}
                  className={cn(
                    "relative flex h-[30px] items-center gap-2.5 rounded-ctl px-2 text-ui transition-colors",
                    section === id ? "text-fg" : "text-fg-3 hover:bg-glass hover:text-fg",
                  )}
                >
                  {section === id && (
                    <m.span
                      layoutId="settings-nav"
                      className="absolute inset-0 rounded-ctl bg-glass-2"
                      transition={{ type: "spring", stiffness: 520, damping: 40 }}
                    />
                  )}
                  <Icon className="relative size-4" strokeWidth={1.7} />
                  <span className="relative">{label}</span>
                </button>
              ))}
            </div>
          ))}
        </nav>
        <div className="relative w-0 shrink-0">
          <Handle
            label="Width of this list"
            now={navWidth}
            className="-left-[5px]"
            onDrag={(moved) => {
              if (nav.current)
                nav.current.style.width = `${Math.max(150, Math.min(340, navWidth + moved))}px`;
            }}
            onEnd={(moved) => setSettingsNav(navWidth + moved)}
            onReset={() => setSettingsNav(SETTINGS_NAV_W)}
          />
        </div>
        <div className="relative min-w-0 flex-1 overflow-y-auto px-8 pt-6 pb-10">
          <DialogClose className="absolute top-3.5 right-3.5 grid size-7 place-items-center rounded-ctl text-fg-3 transition-colors hover:bg-glass-2 hover:text-fg">
            <X className="size-4" />
          </DialogClose>
          <CrashGuard key={section} scope={`settings ${section}`}>
            {section === "appearance" && <Appearance />}
            {section === "terminal" && <TerminalSettings />}
            {section === "providers" && <Providers />}
            {section === "models" && <Models />}
            {section === "ollama" && <Ollama />}
            {section === "about" && <About />}
            {section === "shortcuts" && <Shortcuts />}
            {section === "agents" && <Agents />}
            {section === "limits" && <Limits />}
            {section === "agent" && <Agent />}
            {section === "data" && <Data />}
            {section === "tools" && <Tools />}
            {section === "workflows" && <Workflows />}
            {section === "desktop" && <Desktop />}
            {section === "phone" && <Phone />}
          </CrashGuard>
        </div>
      </DialogContent>
    </Dialog>
  );
}
