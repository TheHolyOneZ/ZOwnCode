import { Check } from "lucide-react";
import { ColorField } from "@/components/ui/colorfield";
import { cn } from "@/lib/cn";
import { ACCENTS, THEMES, type Theme, type ThemeKind } from "@/lib/themes";
import { useTheme, useUi } from "@/stores/ui";

function Sample({ theme: t }: { theme: Theme }) {
  const panel = t.tokens["--surface-2"] ?? (t.kind === "dawn" ? "#f3f2f6" : "#1e1c24");
  const line = t.tokens["--fg-4"] ?? (t.kind === "dawn" ? "#7a7786" : "#7f7b8c");
  const { red, green, yellow, blue, magenta } = t.ansi;
  return (
    <svg aria-hidden viewBox="0 0 120 68" className="block w-full rounded-[5px]">
      <rect width={120} height={68} fill={t.bg} />
      <circle cx={104} cy={-4} r={34} fill={t.second} opacity={t.kind === "dawn" ? 0.14 : 0.18} />
      <circle cx={8} cy={70} r={36} fill={t.accent} opacity={t.kind === "dawn" ? 0.12 : 0.16} />
      <rect x={4} y={4} width={27} height={60} rx={3} fill={panel} />
      {[0, 1, 2, 3, 4].map((i) => (
        <rect
          key={i}
          x={8}
          y={10 + i * 7}
          width={[17, 12, 19, 14, 10][i]}
          height={2.2}
          rx={1.1}
          fill={i === 1 ? t.accent : line}
          opacity={i === 1 ? 1 : 0.55}
        />
      ))}
      <rect x={38} y={9} width={48} height={2.6} rx={1.3} fill={t.fg} />
      <rect x={38} y={15.5} width={62} height={2.4} rx={1.2} fill={line} opacity={0.75} />
      <rect x={38} y={23} width={74} height={22} rx={3} fill={panel} />
      {[
        [42, 27.5, 12, magenta],
        [56, 27.5, 20, t.fg],
        [46, 32.5, 16, blue],
        [64, 32.5, 24, green],
        [46, 37.5, 10, red],
        [58, 37.5, 18, yellow],
      ].map(([x, y, w, fill]) => (
        <rect
          key={`${x}-${y}`}
          x={x as number}
          y={y as number}
          width={w as number}
          height={2.2}
          rx={1.1}
          fill={fill as string}
        />
      ))}
      <rect x={38} y={51} width={74} height={12} rx={3} fill={panel} />
      <rect x={103} y={54} width={6} height={6} rx={1.6} fill={t.accent} />
    </svg>
  );
}

export function ThemePicker() {
  const mode = useUi((s) => s.theme);
  const now = useTheme();
  const kinds: ThemeKind[] = mode === "system" ? ["nocturne", "dawn"] : [now.kind];
  return (
    <div className="flex flex-col gap-4">
      {kinds.map((kind) => (
        <Gallery key={kind} kind={kind} titled={kinds.length > 1} />
      ))}
    </div>
  );
}

function Gallery({ kind, titled }: { kind: ThemeKind; titled: boolean }) {
  const chosen = useUi((s) => (kind === "dawn" ? s.lightTheme : s.darkTheme));
  const { pickTheme } = useUi.getState();
  const list = THEMES.filter((t) => t.kind === kind);
  const title = kind === "dawn" ? "When your computer is light" : "When your computer is dark";
  return (
    <div>
      {titled && <h4 className="mb-1.5 text-2xs text-fg-3">{title}</h4>}
      <div
        role="radiogroup"
        aria-label={titled ? title : "Theme"}
        className="-mx-1.5 grid grid-cols-[repeat(auto-fill,minmax(128px,1fr))]"
      >
        {list.map((t) => {
          const on = t.id === chosen;
          return (
            // biome-ignore lint/a11y/useSemanticElements: pictures styled as a radio group
            <button
              key={t.id}
              type="button"
              role="radio"
              aria-checked={on}
              onClick={() => pickTheme(t)}
              className="rounded-card p-1.5 text-left transition-colors hover:bg-glass-2"
            >
              <span
                className={cn(
                  "block rounded-ctl transition-shadow",
                  on ? "shadow-[0_0_0_2px_var(--iris)]" : "shadow-[0_0_0_1px_var(--line-2)]",
                )}
              >
                <Sample theme={t} />
              </span>
              <span
                className={cn(
                  "mt-1.5 flex items-center gap-1 text-[12.5px] leading-4",
                  on ? "text-fg" : "text-fg-2",
                )}
              >
                <span className="truncate">{t.label.replace(/ Light$/, "")}</span>
                {on && <Check className="size-3 shrink-0 text-iris" strokeWidth={2.4} />}
              </span>
            </button>
          );
        })}
      </div>
    </div>
  );
}

export function AccentPicker() {
  const accent = useUi((s) => s.accent);
  const now = useTheme();
  const { setLook } = useUi.getState();
  const own = !!accent && !ACCENTS.includes(accent);
  const ring = "shadow-[0_0_0_2px_var(--surface-1),0_0_0_3.5px_var(--iris)]";
  return (
    <div role="radiogroup" aria-label="Accent color" className="flex shrink-0 items-center gap-2">
      {/* biome-ignore lint/a11y/useSemanticElements: swatches styled as a radio group */}
      <button
        type="button"
        role="radio"
        aria-checked={!accent}
        onClick={() => setLook({ accent: null })}
        className={cn(
          "h-6 rounded-[5px] px-2 text-2xs transition-colors",
          accent ? "text-fg-3 hover:bg-glass-2 hover:text-fg" : "bg-glass-2 text-fg",
        )}
      >
        From the theme
      </button>
      {ACCENTS.map((c) => (
        // biome-ignore lint/a11y/useSemanticElements: swatches styled as a radio group
        <button
          key={c}
          type="button"
          role="radio"
          aria-checked={accent === c}
          aria-label={c}
          onClick={() => setLook({ accent: c })}
          className={cn("size-5 rounded-[5px]", accent === c && ring)}
          style={{ background: c }}
        />
      ))}
      <ColorField value={accent ?? now.accent} onChange={(c) => setLook({ accent: c })}>
        <button
          type="button"
          aria-label="Any color"
          className={cn("size-5 rounded-[5px]", own && ring)}
          style={{
            background:
              own && accent
                ? accent
                : "conic-gradient(#ff6474,#f5c542,#58da98,#3fd0c9,#57a8ff,#a585ff,#fa7fb3,#ff6474)",
          }}
        />
      </ColorField>
    </div>
  );
}
