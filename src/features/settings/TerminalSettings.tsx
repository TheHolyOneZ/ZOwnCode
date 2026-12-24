import { useEffect } from "react";
import { Segmented } from "@/components/ui/segmented";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { coloursOf, schemeOf } from "@/features/terminal/colours";
import { cn } from "@/lib/cn";
import { isMac } from "@/lib/platform";
import { THEMES } from "@/lib/themes";
import { useDesktop } from "@/stores/desktop";
import {
  type CursorLook,
  type RightClick,
  TERMINAL_LOOK,
  useTerminalLook,
} from "@/stores/terminalLook";
import { useTheme } from "@/stores/ui";
import { CODE_FONTS, FontField, Stepper } from "./fields";
import { Group, Header, Row } from "./parts";

const SPACINGS = [1, 1.1, 1.2, 1.25, 1.35, 1.5, 1.7];
const LINES = [1_000, 5_000, 10_000, 50_000, 100_000];
const key = (k: string) => (isMac ? `⌘${k}` : `Ctrl+Shift+${k}`);

export function TerminalSettings() {
  const s = useTerminalLook();
  const { change } = s;
  const desktop = useDesktop((d) => d.state);
  useEffect(() => void useDesktop.getState().load(), []);
  const shells = desktop?.shells ?? [];
  const spacing = (way: 1 | -1) => {
    const at = SPACINGS.indexOf(s.spacing) + way;
    if (SPACINGS[at]) change({ spacing: SPACINGS[at] });
  };
  return (
    <>
      <Header title="Terminal" sub="Colors, text and keys of the built-in terminal." />
      <Preview />
      <Group list title="Look">
        <Row label="Colors">
          <Select
            label="Colors"
            value={s.scheme}
            onChange={(scheme) => change({ scheme })}
            groups={[
              { options: [{ value: "app", label: "Same as the app" }] },
              ...(["nocturne", "dawn"] as const).map((kind) => ({
                title: kind === "dawn" ? "Light" : "Dark",
                options: THEMES.filter((t) => t.kind === kind).map((t) => ({
                  value: t.id,
                  label: t.label,
                  mark: (
                    <span
                      aria-hidden
                      className="size-4 shrink-0 rounded-[4px] shadow-[inset_0_0_0_1px_var(--line-3)]"
                      style={{
                        background: `linear-gradient(135deg, ${t.bg} 52%, ${t.accent} 52%)`,
                      }}
                    />
                  ),
                })),
              })),
            ]}
          />
        </Row>
        <Row label="See-through" hint="The app's background shines through behind the text.">
          <Switch
            aria-label="See-through"
            checked={s.seeThrough}
            onCheckedChange={(seeThrough) => change({ seeThrough })}
          />
        </Row>
        <Row label="Font" hint="Icons come from a Nerd Font if one is installed.">
          <FontField
            label="Font"
            value={s.font}
            usual="JetBrains Mono"
            offers={CODE_FONTS}
            onChange={(font) => change({ font })}
          />
        </Row>
        <Row
          label="Text size"
          hint={`Also ${isMac ? "⌘" : "Ctrl"} and plus or minus in the terminal.`}
        >
          <Stepper
            label="Text size"
            value={s.size}
            usual={TERMINAL_LOOK.size}
            shown={`${s.size} px`}
            onStep={s.bigger}
            onReset={() => s.bigger(0)}
          />
        </Row>
        <Row label="Line spacing">
          <Stepper
            label="Line spacing"
            value={s.spacing}
            usual={TERMINAL_LOOK.spacing}
            shown={s.spacing.toFixed(2)}
            onStep={spacing}
            onReset={() => change({ spacing: TERMINAL_LOOK.spacing })}
          />
        </Row>
        <Row label="Cursor">
          <Segmented<CursorLook>
            value={s.cursor}
            onChange={(cursor) => change({ cursor })}
            options={[
              { value: "bar", label: "Line" },
              { value: "block", label: "Block" },
              { value: "underline", label: "Underline" },
            ]}
          />
        </Row>
        <Row label="Blinking cursor">
          <Switch
            aria-label="Blinking cursor"
            checked={s.blink}
            onCheckedChange={(blink) => change({ blink })}
          />
        </Row>
      </Group>
      <Group list title="Mouse and keys">
        {!isMac && (
          <Row
            label="Ctrl+C copies, Ctrl+V pastes"
            hint="Ctrl+C only copies while text is selected. Otherwise it still stops the running program."
          >
            <Switch
              aria-label="Ctrl+C copies, Ctrl+V pastes"
              checked={s.easyKeys}
              onCheckedChange={(easyKeys) => change({ easyKeys })}
            />
          </Row>
        )}
        <Row label="Copy as soon as text is selected">
          <Switch
            aria-label="Copy as soon as text is selected"
            checked={s.copyOnSelect}
            onCheckedChange={(copyOnSelect) => change({ copyOnSelect })}
          />
        </Row>
        <Row label="Right-click">
          <Segmented<RightClick>
            value={s.rightClick}
            onChange={(rightClick) => change({ rightClick })}
            options={[
              { value: "menu", label: "Opens a menu" },
              { value: "paste", label: "Copies or pastes" },
            ]}
          />
        </Row>
        <Row
          label="Always there"
          hint={`${key("C")} copy, ${key("V")} paste, ${key("F")} find, ${key("T")} new, ${key("D")} split, ${key("W")} close, ${key("↑")} and ${key("↓")} jump between prompts. Hold Shift to select text in programs that use the mouse.`}
        >
          {null}
        </Row>
      </Group>
      <Group list title="More">
        {shells.length > 1 && desktop && (
          <Row label="Shell for new terminals" hint="Agents always use the system's own shell.">
            <Select
              label="Shell for new terminals"
              value={desktop.settings.terminalShell || "usual"}
              onChange={(v) =>
                void useDesktop.getState().save({ terminalShell: v === "usual" ? undefined : v })
              }
              groups={[
                {
                  options: [
                    { value: "usual", label: "Default" },
                    ...shells.map((x) => ({ value: x.path, label: x.name })),
                  ],
                },
              ]}
            />
          </Row>
        )}
        <Row label="Lines to keep">
          <Select
            label="Lines to keep"
            value={String(s.scrollback)}
            onChange={(v) => change({ scrollback: Number(v) })}
            groups={[
              { options: LINES.map((n) => ({ value: String(n), label: n.toLocaleString() })) },
            ]}
          />
        </Row>
        <Row
          label="Draw with the graphics card"
          hint="Faster, with cleaner lines. Turn it off if the terminal looks wrong."
        >
          <Switch
            aria-label="Draw with the graphics card"
            checked={s.fast}
            onCheckedChange={(fast) => change({ fast })}
          />
        </Row>
      </Group>
    </>
  );
}

function Preview() {
  const { scheme, font, size, spacing, cursor, blink } = useTerminalLook();
  const app = useTheme();
  const theme = schemeOf(scheme, app);
  const c = coloursOf(theme);
  const look: Record<CursorLook, React.CSSProperties> = {
    bar: { boxShadow: `inset 2px 0 0 ${c.cursor}` },
    block: { background: c.cursor },
    underline: { boxShadow: `inset 0 -2px 0 ${c.cursor}` },
  };
  const word = (color: string | undefined, text: string) => <span style={{ color }}>{text}</span>;
  return (
    <div
      aria-hidden
      className="mb-7 overflow-hidden rounded-card px-4 py-3 whitespace-pre shadow-[inset_0_0_0_1px_var(--line-2)]"
      style={{
        background: theme.bg,
        color: theme.fg,
        fontFamily: `${font ? `"${font}", ` : ""}"JetBrains Mono Variable", monospace`,
        fontSize: size,
        lineHeight: spacing + 0.12,
      }}
    >
      <div>
        {word(c.blue, "~/projects/app")} {word(c.magenta, "main")} {word(c.green, "❯")} pnpm test
      </div>
      <div>
        {word(c.green, "✓")} 121 passed {word(c.brightBlack, "(1.2 s)")}
      </div>
      <div>
        {word(c.yellow, "!")} 1 slow test {word(c.red, "✗")} 0 failed{" "}
        {word(c.cyan, "src/math.ts:12")}
      </div>
      <div>
        {word(c.blue, "~/projects/app")} {word(c.magenta, "main")} {word(c.green, "❯")}{" "}
        <span
          className={cn(
            "inline-block w-[0.6em]",
            blink && "animate-[blink_1.1s_step-end_infinite]",
          )}
          style={{ height: "1.15em", verticalAlign: "text-bottom", ...look[cursor] }}
        />
      </div>
    </div>
  );
}
