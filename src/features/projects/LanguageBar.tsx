import { Tip } from "@/components/ui/tooltip";
import type { LanguageShare } from "@/lib/types";

const SLOTS = ["#5089dc", "#da7134", "#c34e97", "#ae931d", "#8f77cf", "#29a987"];
const OTHER = "var(--fg-4)";
const SHOWN = 5;

const pct = (n: number) => (n >= 0.995 ? "100%" : n < 0.01 ? "<1%" : `${Math.round(n * 100)}%`);

export function LanguageBar({ languages }: { languages: LanguageShare[] }) {
  const total = languages.reduce((s, l) => s + l.bytes, 0);
  if (total === 0) return null;
  const top = languages.slice(0, SHOWN);
  const rest = languages.slice(SHOWN);
  const segments = [
    ...top.map((l, i) => ({ name: l.name, bytes: l.bytes, files: l.files, color: SLOTS[i] })),
    ...(rest.length
      ? [
          {
            name: rest.length === 1 ? rest[0].name : `${rest.length} others`,
            bytes: rest.reduce((s, l) => s + l.bytes, 0),
            files: rest.reduce((s, l) => s + l.files, 0),
            color: rest.length === 1 ? SLOTS[SHOWN] : OTHER,
          },
        ]
      : []),
  ];

  return (
    <div className="w-full max-w-[560px]">
      <div
        className="flex h-[6px] gap-[2px] overflow-hidden rounded-[3px]"
        role="img"
        aria-label="Languages by size"
      >
        {segments.map((s) => (
          <Tip
            key={s.name}
            label={`${s.name}, ${pct(s.bytes / total)} of the code, ${s.files} ${s.files === 1 ? "file" : "files"}`}
          >
            <span
              className="h-full min-w-[3px] transition-[filter] hover:brightness-125"
              style={{ flexGrow: s.bytes, flexBasis: 0, background: s.color }}
            />
          </Tip>
        ))}
      </div>
      <ul className="mt-2 flex flex-wrap gap-x-4 gap-y-1 text-2xs text-fg-3">
        {segments.map((s) => (
          <li key={s.name} className="flex items-center gap-1.5">
            <span className="size-2 rounded-[2px]" style={{ background: s.color }} />
            <span className="text-fg-2">{s.name}</span>
            <span className="tabular-nums">{pct(s.bytes / total)}</span>
          </li>
        ))}
      </ul>
    </div>
  );
}
