import { Segmented } from "@/components/ui/segmented";
import { Switch } from "@/components/ui/switch";
import { LayoutPicker } from "@/features/titlebar/LayoutPicker";
import { cn } from "@/lib/cn";
import { rgbOf } from "@/lib/colorMath";
import {
  type BackgroundKind,
  type Corners,
  type EffectsLevel,
  LOOK,
  type ThemeChoice,
  useTheme,
  useUi,
} from "@/stores/ui";
import { CODE_FONTS, FontField, Stepper, UI_FONTS } from "./fields";
import { Group, Header, Row } from "./parts";
import { AccentPicker, ThemePicker } from "./ThemePicker";

const ZOOMS = [0.8, 0.85, 0.9, 0.95, 1, 1.05, 1.1, 1.15, 1.25, 1.35, 1.5];
const TEXTS = [12.5, 13.5, 14.5, 15.5, 16.5, 18, 20];
const GLOWS = [0.4, 0.55, 0.7, 0.85, 1, 1.2, 1.4, 1.7];

const next = (list: number[], value: number, way: 1 | -1) => {
  const at = list.reduce(
    (best, n, i) => (Math.abs(n - value) < Math.abs(list[best] - value) ? i : best),
    0,
  );
  return list[Math.max(0, Math.min(list.length - 1, at + way))];
};

export function Appearance() {
  const s = useUi();
  const { setLook } = s;
  return (
    <>
      <Header title="Appearance" sub="Pick a theme and a layout, then make them your own." />
      <Group
        title="Theme"
        hint="Colors the whole app, code and terminal included."
        action={
          <Segmented<ThemeChoice>
            value={s.theme}
            onChange={s.setTheme}
            options={[
              { value: "system", label: "System" },
              { value: "nocturne", label: "Dark" },
              { value: "dawn", label: "Light" },
            ]}
          />
        }
      >
        <ThemePicker />
      </Group>
      <Group
        title="Layout"
        hint="Every layout remembers what you change about it. Drag the tab of a panel to move it."
      >
        <LayoutPicker wide />
      </Group>
      <Group
        title="Background"
        hint="It gets brighter while an agent works, and changes color when it needs you."
      >
        <Backgrounds />
      </Group>
      <Group list title="Details">
        <Row label="Accent color" hint="Buttons, highlights and the background.">
          <AccentPicker />
        </Row>
        <Row label="Background strength">
          <Stepper
            label="Background strength"
            value={s.glow}
            usual={LOOK.glow}
            shown={`${Math.round(s.glow * 100)}%`}
            onStep={(way) => setLook({ glow: next(GLOWS, s.glow, way) })}
            onReset={() => setLook({ glow: LOOK.glow })}
          />
        </Row>
        <Row
          label="Behind chats and pages"
          hint="Moving lets the background shine through. Still puts a plain surface behind the text."
        >
          <Segmented<"moving" | "still">
            value={s.stillPages ? "still" : "moving"}
            onChange={(v) => s.setStillPages(v === "still")}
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
            value={s.effects}
            onChange={s.setEffects}
            options={[
              { value: "full", label: "Full" },
              { value: "reduced", label: "Reduced" },
              { value: "off", label: "Off" },
            ]}
          />
        </Row>
        <Row label="Corners">
          <Segmented<Corners>
            value={s.corners}
            onChange={(corners) => setLook({ corners })}
            options={[
              { value: "sharp", label: "Sharp" },
              { value: "soft", label: "Soft" },
              { value: "round", label: "Round" },
            ]}
          />
        </Row>
      </Group>
      <Group list title="Text">
        <Row label="Size of everything">
          <Stepper
            label="Size of everything"
            value={s.zoom}
            usual={LOOK.zoom}
            shown={`${Math.round(s.zoom * 100)}%`}
            onStep={(way) => setLook({ zoom: next(ZOOMS, s.zoom, way) })}
            onReset={() => setLook({ zoom: LOOK.zoom })}
          />
        </Row>
        <Row label="Text in chats">
          <Stepper
            label="Text in chats"
            value={s.chatText}
            usual={LOOK.chatText}
            shown={`${s.chatText} px`}
            onStep={(way) => setLook({ chatText: next(TEXTS, s.chatText, way) })}
            onReset={() => setLook({ chatText: LOOK.chatText })}
          />
        </Row>
        <Row label="Font">
          <FontField
            label="Font"
            value={s.uiFont}
            usual="Atkinson Hyperlegible"
            offers={UI_FONTS}
            onChange={(uiFont) => setLook({ uiFont })}
          />
        </Row>
        <Row label="Font for code">
          <FontField
            label="Font for code"
            value={s.codeFont}
            usual="JetBrains Mono"
            offers={CODE_FONTS}
            onChange={(codeFont) => setLook({ codeFont })}
          />
        </Row>
        <Row
          label="Show changed code in chats"
          hint="Below every edit, and below commands that changed files. Off, it stays folded away."
        >
          <Switch
            aria-label="Show changed code in chats"
            checked={s.showEdits}
            onCheckedChange={s.setShowEdits}
          />
        </Row>
      </Group>
    </>
  );
}

const BACKGROUNDS: { id: BackgroundKind; label: string }[] = [
  { id: "aurora", label: "Aurora" },
  { id: "mesh", label: "Drift" },
  { id: "veil", label: "Veil" },
  { id: "grainient", label: "Grain" },
  { id: "waves", label: "Contours" },
  { id: "stars", label: "Stars" },
  { id: "horizon", label: "Horizon" },
  { id: "rain", label: "Light rain" },
  { id: "none", label: "None" },
];

function Backgrounds() {
  const background = useUi((s) => s.background);
  const setBackground = useUi((s) => s.setBackground);
  const theme = useTheme();
  const [a, b] = [rgbOf(theme.accent).join(" "), rgbOf(theme.second).join(" ")];
  return (
    <div role="radiogroup" aria-label="Background" className="-mx-1.5 grid grid-cols-5">
      {BACKGROUNDS.map(({ id, label }) => {
        const on = id === background;
        return (
          // biome-ignore lint/a11y/useSemanticElements: pictures styled as a radio group
          <button
            key={id}
            type="button"
            role="radio"
            aria-checked={on}
            onClick={() => setBackground(id)}
            className="rounded-card p-1.5 text-left transition-colors hover:bg-glass-2"
          >
            <span
              className={cn(
                "relative block h-[52px] overflow-hidden rounded-ctl bg-bg",
                on ? "shadow-[0_0_0_2px_var(--iris)]" : "shadow-[0_0_0_1px_var(--line-2)]",
              )}
            >
              <Swatch id={id} a={a} b={b} />
            </span>
            <span
              className={cn("mt-1.5 block text-[12.5px] leading-4", on ? "text-fg" : "text-fg-2")}
            >
              {label}
            </span>
          </button>
        );
      })}
    </div>
  );
}

function Swatch({ id, a, b }: { id: BackgroundKind; a: string; b: string }) {
  const fill = (background: string, extra?: React.CSSProperties) => (
    <span className="absolute inset-0" style={{ background, ...extra }} />
  );
  switch (id) {
    case "none":
      return null;
    case "aurora":
      return fill(
        `linear-gradient(172deg, transparent 12%, rgb(${a} / .75) 38%, rgb(${b} / .5) 52%, transparent 74%)`,
      );
    case "mesh":
      return fill(
        `radial-gradient(60% 90% at 15% 10%, rgb(${a} / .75), transparent), radial-gradient(60% 90% at 90% 35%, rgb(${b} / .65), transparent), radial-gradient(60% 70% at 45% 110%, rgb(${a} / .5), transparent)`,
      );
    case "veil":
      return fill(
        `radial-gradient(80% 60% at 50% 0%, rgb(${a} / .7), transparent), radial-gradient(50% 100% at 30% 100%, rgb(${a} / .35), transparent)`,
      );
    case "grainient":
      return fill(
        `linear-gradient(120deg, transparent, rgb(${a} / .7) 40%, rgb(${b} / .7) 62%, transparent)`,
      );
    default:
      break;
  }
  if (id === "waves")
    return (
      <svg
        aria-hidden
        viewBox="0 0 100 52"
        preserveAspectRatio="none"
        className="absolute inset-0 size-full"
      >
        {[0, 1, 2, 3, 4, 5, 6].map((i) => (
          <path
            key={i}
            d={`M-4 ${4 + i * 8} C 20 ${-6 + i * 9}, 38 ${16 + i * 7}, 58 ${4 + i * 8} S 90 ${-2 + i * 9}, 106 ${8 + i * 7}`}
            fill="none"
            stroke={`rgb(${i % 2 ? b : a})`}
            strokeWidth={0.9}
            opacity={0.8}
          />
        ))}
      </svg>
    );
  if (id === "stars")
    return (
      <svg aria-hidden viewBox="0 0 100 52" className="absolute inset-0 size-full">
        {Array.from({ length: 34 }, (_, i) => (
          <circle
            key={i}
            cx={(i * 37.7) % 100}
            cy={(i * 23.3 + 7) % 52}
            r={0.35 + ((i * 7) % 5) * 0.17}
            fill={i % 3 ? "var(--fg)" : `rgb(${i % 2 ? a : b})`}
            opacity={0.5 + ((i * 3) % 5) / 10}
          />
        ))}
      </svg>
    );
  if (id === "horizon")
    return (
      <svg
        aria-hidden
        viewBox="0 0 100 52"
        preserveAspectRatio="none"
        className="absolute inset-0 size-full"
      >
        <circle cx={50} cy={25} r={10} fill={`rgb(${b})`} opacity={0.75} />
        <rect y={27} width={100} height={25} fill="var(--bg)" />
        {[28, 31, 35.5, 42, 51].map((y) => (
          <line key={y} x1={0} x2={100} y1={y} y2={y} stroke={`rgb(${a})`} strokeWidth={0.8} />
        ))}
        {[-60, -30, -10, 5, 20, 35, 50, 65, 80, 95, 110, 130, 160].map((x) => (
          <line
            key={x}
            x1={50 + (x - 50) * 0.22}
            x2={x}
            y1={28}
            y2={52}
            stroke={`rgb(${a})`}
            strokeWidth={0.6}
            opacity={0.8}
          />
        ))}
      </svg>
    );
  return (
    <>
      {Array.from({ length: 13 }, (_, i) => (
        <span
          key={i}
          className="absolute w-px"
          style={{
            left: `${4 + i * 7.6}%`,
            top: `${(i * 29) % 55}%`,
            height: `${28 + ((i * 17) % 40)}%`,
            background: `linear-gradient(transparent, rgb(${i % 2 ? a : b}))`,
          }}
        />
      ))}
    </>
  );
}
