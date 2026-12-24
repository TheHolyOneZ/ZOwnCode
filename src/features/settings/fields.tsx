import { Minus, Plus } from "lucide-react";
import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { FIELD } from "@/components/ui/page";
import { Select } from "@/components/ui/select";
import { cn } from "@/lib/cn";

export function Stepper({
  label,
  value,
  shown,
  usual,
  onStep,
  onReset,
}: {
  label: string;
  value: number;
  shown: string;
  usual: number;
  onStep: (way: 1 | -1) => void;
  onReset: () => void;
}) {
  return (
    <div className="flex shrink-0 items-center gap-1">
      {value !== usual && (
        <Button size="xs" variant="ghost" onClick={onReset}>
          Reset
        </Button>
      )}
      <div className="well flex items-center rounded-card p-0.5">
        <Button size="icon-sm" aria-label={`${label}: smaller`} onClick={() => onStep(-1)}>
          <Minus />
        </Button>
        <output className="w-14 text-center text-ui text-fg tabular-nums">{shown}</output>
        <Button size="icon-sm" aria-label={`${label}: bigger`} onClick={() => onStep(1)}>
          <Plus />
        </Button>
      </div>
    </div>
  );
}

const measure = (() => {
  let pen: CanvasRenderingContext2D | null = null;
  return (font: string) => {
    pen ??= document.createElement("canvas").getContext("2d");
    if (!pen) return 0;
    pen.font = `72px ${font}`;
    return pen.measureText("mmmMMMiilW@0Oo1l").width;
  };
})();

export const isInstalled = (font: string) =>
  ["monospace", "serif"].some((f) => measure(`"${font}", ${f}`) !== measure(f));

const USUAL = "usual";
const OTHER = "other";

export function FontField({
  label,
  value,
  usual,
  offers,
  onChange,
}: {
  label: string;
  value: string;
  usual: string;
  offers: string[];
  onChange: (font: string) => void;
}) {
  const [there, setThere] = useState<string[]>([]);
  const [other, setOther] = useState(false);
  useEffect(() => setThere(offers.filter(isInstalled)), [offers]);
  const known = !value || there.includes(value);
  if (other || !known)
    return (
      <div className="flex shrink-0 flex-col items-end gap-1">
        <input
          autoFocus={other}
          defaultValue={value}
          spellCheck={false}
          aria-label={label}
          placeholder="Name of the font"
          onBlur={(e) => {
            onChange(e.target.value.trim());
            setOther(false);
          }}
          onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
          className={cn(FIELD, "h-8 w-[210px]")}
        />
        {value && !isInstalled(value) && (
          <span className="text-2xs text-amber">This font isn't installed.</span>
        )}
      </div>
    );
  return (
    <Select
      label={label}
      value={value || USUAL}
      onChange={(v) => (v === OTHER ? setOther(true) : onChange(v === USUAL ? "" : v))}
      groups={[
        {
          options: [
            { value: USUAL, label: usual },
            ...there.map((f) => ({ value: f, label: f, style: { fontFamily: `"${f}"` } })),
          ],
        },
        { options: [{ value: OTHER, label: "Another font…" }] },
      ]}
    />
  );
}

export const UI_FONTS = [
  "Inter",
  "Geist",
  "Noto Sans",
  "Roboto",
  "Ubuntu",
  "Cantarell",
  "Segoe UI Variable",
  "Segoe UI",
  "SF Pro Text",
  "Helvetica Neue",
  "Open Sans",
  "Fira Sans",
  "IBM Plex Sans",
  "Source Sans 3",
  "OpenDyslexic",
];

export const CODE_FONTS = [
  "JetBrains Mono",
  "JetBrainsMono Nerd Font",
  "Fira Code",
  "FiraCode Nerd Font",
  "Cascadia Code",
  "Cascadia Mono",
  "CaskaydiaCove Nerd Font",
  "Hack",
  "Hack Nerd Font",
  "Iosevka",
  "Source Code Pro",
  "IBM Plex Mono",
  "Geist Mono",
  "Monaspace Neon",
  "Ubuntu Mono",
  "Noto Sans Mono",
  "DejaVu Sans Mono",
  "Consolas",
  "SF Mono",
  "Menlo",
  "Monaco",
];
