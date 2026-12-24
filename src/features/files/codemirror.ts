import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import {
  bracketMatching,
  HighlightStyle,
  indentOnInput,
  indentUnit,
  LanguageDescription,
  syntaxHighlighting,
} from "@codemirror/language";
import { languages } from "@codemirror/language-data";
import { highlightSelectionMatches, search, searchKeymap } from "@codemirror/search";
import {
  type ChangeSpec,
  Compartment,
  EditorState,
  type Extension,
  RangeSet,
  StateEffect,
  StateField,
} from "@codemirror/state";
import {
  drawSelection,
  dropCursor,
  EditorView,
  GutterMarker,
  gutter,
  highlightActiveLine,
  highlightActiveLineGutter,
  highlightSpecialChars,
  keymap,
  lineNumbers,
} from "@codemirror/view";
import { tags as t } from "@lezer/highlight";
import type { DiffLine } from "@/lib/types";
import { searchPanel } from "./SearchBar";

export const language = new Compartment();
export const wrapping = new Compartment();
export const locked = new Compartment();

const colours = HighlightStyle.define([
  { tag: [t.comment, t.meta], color: "var(--code-comment)", fontStyle: "italic" },
  {
    tag: [t.keyword, t.modifier, t.operatorKeyword, t.controlKeyword, t.tagName, t.self],
    color: "var(--code-keyword)",
  },
  { tag: [t.operator, t.punctuation, t.bracket, t.separator], color: "var(--code-quiet)" },
  { tag: [t.string, t.special(t.string), t.inserted], color: "var(--code-string)" },
  { tag: [t.number, t.bool, t.null, t.atom, t.escape, t.regexp], color: "var(--code-value)" },
  {
    tag: [
      t.function(t.variableName),
      t.function(t.propertyName),
      t.function(t.definition(t.variableName)),
      t.function(t.definition(t.propertyName)),
      t.macroName,
      t.attributeName,
    ],
    color: "var(--code-call)",
  },
  { tag: [t.typeName, t.className, t.namespace, t.annotation], color: "var(--code-type)" },
  { tag: [t.propertyName, t.definition(t.variableName)], color: "var(--fg)" },
  { tag: t.heading, color: "var(--code-keyword)", fontWeight: "650" },
  { tag: t.strong, fontWeight: "650" },
  { tag: t.emphasis, fontStyle: "italic" },
  { tag: t.strikethrough, textDecoration: "line-through" },
  { tag: [t.link, t.url], color: "var(--code-call)" },
  { tag: t.monospace, color: "var(--code-string)" },
  { tag: [t.deleted, t.invalid], color: "var(--rose)" },
]);

export type Mark = "add" | "edit" | "cut";

class Sign extends GutterMarker {
  constructor(readonly kind: Mark) {
    super();
  }
  eq(other: Sign) {
    return other.kind === this.kind;
  }
  elementClass = "";
  toDOM() {
    const el = document.createElement("span");
    el.className = `cm-sign cm-sign-${this.kind}`;
    return el;
  }
}

const SIGNS: Record<Mark, Sign> = {
  add: new Sign("add"),
  edit: new Sign("edit"),
  cut: new Sign("cut"),
};

export const setMarks = StateEffect.define<Map<number, Mark>>();

const marks = StateField.define<RangeSet<GutterMarker>>({
  create: () => RangeSet.empty,
  update(set, tr) {
    let next = set.map(tr.changes);
    for (const e of tr.effects) {
      if (!e.is(setMarks)) continue;
      const { doc } = tr.state;
      const found = [...e.value]
        .filter(([line]) => line >= 1 && line <= doc.lines)
        .sort(([a], [b]) => a - b)
        .map(([line, kind]) => SIGNS[kind].range(doc.line(line).from));
      next = RangeSet.of(found);
    }
    return next;
  },
});

export function marksFrom(lines: DiffLine[]): Map<number, Mark> {
  const out = new Map<number, Mark>();
  let added: number[] = [];
  let removed = 0;
  let after = 0;
  const flush = () => {
    if (added.length > 0) for (const n of added) out.set(n, removed > 0 ? "edit" : "add");
    else if (removed > 0) out.set(Math.max(1, after), "cut");
    added = [];
    removed = 0;
  };
  for (const l of lines) {
    if (l.kind === "add" && l.newNo) {
      added.push(l.newNo);
      after = l.newNo;
    } else if (l.kind === "del") removed += 1;
    else {
      flush();
      if (l.newNo) after = l.newNo;
    }
  }
  flush();
  return out;
}

export function indentOf(text: string): string {
  const steps = new Map<string, number>();
  let last = 0;
  for (const line of text.slice(0, 40_000).split("\n")) {
    if (line.startsWith("\t")) steps.set("\t", (steps.get("\t") ?? 0) + 1);
    if (!line.trim()) continue;
    const spaces = line.length - line.trimStart().length;
    const step = spaces - last;
    if (step === 2 || step === 4 || step === 8)
      steps.set(" ".repeat(step), (steps.get(" ".repeat(step)) ?? 0) + 1);
    last = spaces;
  }
  const best = [...steps].sort((a, b) => b[1] - a[1])[0];
  return best?.[0] ?? "  ";
}

export function newState(
  text: string,
  options: { wrap: boolean; readOnly: boolean; extra: Extension },
): EditorState {
  const indent = indentOf(text);
  return EditorState.create({
    doc: text,
    extensions: [
      lineNumbers(),
      marks,
      gutter({ class: "cm-signs", markers: (v) => v.state.field(marks) }),
      highlightActiveLineGutter(),
      highlightSpecialChars(),
      history(),
      drawSelection(),
      dropCursor(),
      indentOnInput(),
      bracketMatching(),
      highlightActiveLine(),
      highlightSelectionMatches(),
      search({ top: true, createPanel: searchPanel }),
      indentUnit.of(indent),
      EditorState.tabSize.of(indent === "\t" ? 4 : indent.length),
      EditorState.allowMultipleSelections.of(true),
      syntaxHighlighting(colours),
      language.of([]),
      wrapping.of(options.wrap ? EditorView.lineWrapping : []),
      locked.of(EditorState.readOnly.of(options.readOnly)),
      keymap.of([...searchKeymap, ...defaultKeymap, ...historyKeymap, indentWithTab]),
      options.extra,
    ],
  });
}

export function smallestChange(before: string, after: string): ChangeSpec | null {
  if (before === after) return null;
  const most = Math.min(before.length, after.length);
  let from = 0;
  while (from < most && before[from] === after[from]) from++;
  let end = 0;
  while (end < most - from && before[before.length - 1 - end] === after[after.length - 1 - end])
    end++;
  return { from, to: before.length - end, insert: after.slice(from, after.length - end) };
}

export const describe = (name: string) => LanguageDescription.matchFilename(languages, name);
