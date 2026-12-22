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
  Workflow,
  X,
} from "lucide-react";
import * as m from "motion/react-m";
import { CrashGuard } from "@/components/CrashGuard";
import { Dialog, DialogClose, DialogContent, DialogTitle } from "@/components/ui/dialog";
import { Shortcut } from "@/components/ui/kbd";
import { Segmented } from "@/components/ui/segmented";
import { Tip } from "@/components/ui/tooltip";
import { LAYOUT_IDS, LAYOUTS } from "@/features/titlebar/LayoutMenu";
import { cn } from "@/lib/cn";
import { PALETTE_IDS, PALETTES } from "@/lib/palettes";
import { modKey } from "@/lib/platform";
import {
  type BackgroundKind,
  type ChatLayout,
  type EffectsLevel,
  type SettingsSection,
  type ThemeChoice,
  useUi,
} from "@/stores/ui";
import { About } from "./About";
import { Agent } from "./Agent";
import { Agents } from "./Agents";
import { Data } from "./Data";
import { Desktop } from "./Desktop";
import { Limits } from "./Limits";
import { Models } from "./Models";
import { Ollama } from "./Ollama";
import { Providers } from "./Providers";
import { Header, Row, Rows } from "./parts";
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
      { id: "appearance", label: "Appearance", icon: Palette },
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

  return (
    <Dialog open={open} onOpenChange={(o) => !o && close()}>
      <DialogContent
        className="flex h-[min(760px,88vh)] w-[min(1040px,94vw)] overflow-hidden p-0"
        aria-describedby={undefined}
        onOpenAutoFocus={(e) => e.preventDefault()}
      >
        <nav className="flex w-[206px] shrink-0 flex-col overflow-y-auto border-r border-line bg-well p-2.5">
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
        <div className="relative min-w-0 flex-1 overflow-y-auto px-8 pt-6 pb-10">
          <DialogClose className="absolute top-3.5 right-3.5 grid size-7 place-items-center rounded-ctl text-fg-3 transition-colors hover:bg-glass-2 hover:text-fg">
            <X className="size-4" />
          </DialogClose>
          <CrashGuard key={section} scope={`settings ${section}`}>
            {section === "appearance" && <Appearance />}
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
          </CrashGuard>
        </div>
      </DialogContent>
    </Dialog>
  );
}

const LAYOUT_HINT =
  "Wide gives the chat more room. Cockpit shows your limits and the running agent at the sides when the window is big enough.";

function Appearance() {
  const { effects, setEffects, background, setBackground, theme, setTheme } = useUi();
  const { stillPages, setStillPages, layout, setLayout } = useUi();
  return (
    <>
      <Header title="Appearance" sub="How ZOwnCode looks and moves." />
      <Rows>
        {" "}
        <Row label="Theme" hint="Nocturne is dark, Dawn is light. System follows your computer.">
          <Segmented<ThemeChoice>
            value={theme}
            onChange={setTheme}
            options={[
              { value: "system", label: "System" },
              { value: "nocturne", label: "Nocturne" },
              { value: "dawn", label: "Dawn" },
            ]}
          />
        </Row>
        <Row label="Colors" hint="Used for the background, buttons and highlights.">
          <ColorPicker />
        </Row>
        <Row label="Chat layout" hint={LAYOUT_HINT}>
          <Segmented<ChatLayout>
            value={layout}
            onChange={setLayout}
            options={LAYOUT_IDS.map((id) => ({ value: id, label: LAYOUTS[id].label }))}
          />
        </Row>
        <Row
          label="Background"
          hint="Aurora gets brighter while an agent works and warmer when it needs you."
        >
          <Segmented<BackgroundKind>
            value={background}
            onChange={setBackground}
            options={[
              { value: "aurora", label: "Aurora" },
              { value: "veil", label: "Veil" },
              { value: "grainient", label: "Grain" },
              { value: "none", label: "None" },
            ]}
          />
        </Row>
        <Row
          label="Behind chats and pages"
          hint="Moving lets the background shine through, like on the start screen. Still puts a plain surface behind the text."
        >
          <Segmented<"moving" | "still">
            value={stillPages ? "still" : "moving"}
            onChange={(v) => setStillPages(v === "still")}
            options={[
              { value: "moving", label: "Moving" },
              { value: "still", label: "Still" },
            ]}
          />
        </Row>
        <Row
          label="Effects"
          hint="Reduced stops the motion but keeps the colors. Off is easiest on battery and graphics card."
        >
          <Segmented<EffectsLevel>
            value={effects}
            onChange={setEffects}
            options={[
              { value: "full", label: "Full" },
              { value: "reduced", label: "Reduced" },
              { value: "off", label: "Off" },
            ]}
          />
        </Row>
      </Rows>{" "}
    </>
  );
}

function ColorPicker() {
  const colors = useUi((s) => s.colors);
  const setColors = useUi((s) => s.setColors);
  return (
    <div role="radiogroup" aria-label="Colors" className="flex gap-1.5">
      {PALETTE_IDS.map((id) => {
        const p = PALETTES[id];
        const [a, b] = p.aurora;
        const on = colors === id;
        return (
          <Tip key={id} label={p.label}>
            {/* biome-ignore lint/a11y/useSemanticElements: swatches styled as a radio group */}
            <button
              type="button"
              role="radio"
              aria-checked={on}
              aria-label={p.label}
              onClick={() => setColors(id)}
              className={cn(
                "grid size-8 place-items-center rounded-ctl transition-shadow",
                on
                  ? "shadow-[0_0_0_1.5px_var(--fg-2)]"
                  : "hover:shadow-[0_0_0_1.5px_var(--line-3)]",
              )}
            >
              <span className="flex size-6 overflow-hidden rounded-[4px]">
                <span className="flex-1" style={{ background: `rgb(${a.join(" ")})` }} />
                <span className="flex-1" style={{ background: `rgb(${b.join(" ")})` }} />
              </span>
            </button>
          </Tip>
        );
      })}
    </div>
  );
}

function Shortcuts() {
  const list: [string, string[]][] = [
    ["New chat", [modKey, "N"]],
    ["New image or video", [modKey, "Shift", "N"]],
    ["Search and commands", [modKey, "K"]],
    ["Find in this chat", [modKey, "F"]],
    ["Toggle sidebar", [modKey, "B"]],
    ["Toggle side panel", [modKey, "J"]],
    ["Next chat layout", [modKey, "Shift", "L"]],
    ["Changes, terminal, files, plan", [modKey, "1–4"]],
    ["Terminal", [modKey, "`"]],
    ["Settings", [modKey, ","]],
    ["Go to the message box", [modKey, "L"]],
    ["Previous or next request", ["Alt", "↑ ↓"]],
    ["Latest message", ["Alt", "End"]],
    ["Send message, or queue it", ["↵"]],
    ["Edit the last queued message", ["↑"]],
    ["New line", ["Shift", "↵"]],
    ["Stop the agent", ["Esc"]],
  ];
  return (
    <>
      <Header title="Shortcuts" sub="The last five work in the message box, the rest anywhere." />
      <Rows>
        {" "}
        {list.map(([label, keys]) => (
          <Row key={label} label={label}>
            <Shortcut keys={keys} />
          </Row>
        ))}
      </Rows>{" "}
    </>
  );
}
