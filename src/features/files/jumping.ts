import { type Extension, Prec, StateEffect, StateField } from "@codemirror/state";
import { Decoration, type DecorationSet, EditorView, keymap } from "@codemirror/view";

export interface Asked {
  pos: number;
  uses: boolean;
}

const under = StateEffect.define<{ from: number; to: number } | null>();
const link = Decoration.mark({ class: "cm-jump" });

const lit = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(value, tr) {
    let next = value.map(tr.changes);
    for (const e of tr.effects)
      if (e.is(under))
        next = e.value ? Decoration.set([link.range(e.value.from, e.value.to)]) : Decoration.none;
    return next;
  },
  provide: (f) => EditorView.decorations.from(f),
});

const WORD = /[\p{L}\p{N}_$-]/u;

export function wordAround(text: string, at: number): { from: number; to: number } | null {
  let from = at;
  let to = at;
  while (from > 0 && WORD.test(text[from - 1])) from--;
  while (to < text.length && WORD.test(text[to])) to++;
  return to > from && !/^[\d-]+$/.test(text.slice(from, to)) ? { from, to } : null;
}

const held = (e: MouseEvent | KeyboardEvent) => e.ctrlKey || e.metaKey;

export function jumping(ask: (view: EditorView, asked: Asked) => void, back: () => boolean) {
  let last: { x: number; y: number } | null = null;
  const show = (view: EditorView, on: boolean) => {
    const pos = on && last ? view.posAtCoords(last) : null;
    const line = pos === null ? null : view.state.doc.lineAt(pos);
    const word = line && pos !== null ? wordAround(line.text, pos - line.from) : null;
    const now = word && line ? { from: line.from + word.from, to: line.from + word.to } : null;
    const old = view.state.field(lit, false);
    if (!now && !old?.size) return;
    view.dispatch({ effects: under.of(now) });
  };
  const at = (view: EditorView, uses: boolean) => {
    ask(view, { pos: view.state.selection.main.head, uses });
    return true;
  };
  return [
    lit,
    EditorView.clickAddsSelectionRange.of((e) => e.altKey),
    Prec.high(
      EditorView.domEventHandlers({
        mousemove(e, view) {
          last = { x: e.clientX, y: e.clientY };
          show(view, held(e));
        },
        mouseleave(_, view) {
          last = null;
          show(view, false);
        },
        keydown(e, view) {
          if (e.key === "Control" || e.key === "Meta") show(view, true);
        },
        keyup(e, view) {
          if (e.key === "Control" || e.key === "Meta") show(view, false);
        },
        mousedown(e, view) {
          if (!held(e) || e.button !== 0 || e.altKey) return false;
          const pos = view.posAtCoords({ x: e.clientX, y: e.clientY });
          if (pos === null) return false;
          e.preventDefault();
          show(view, false);
          ask(view, { pos, uses: false });
          return true;
        },
      }),
    ),
    Prec.high(
      keymap.of([
        { key: "F12", run: (v) => at(v, false) },
        { key: "Shift-F12", run: (v) => at(v, true) },
        { key: "Alt-ArrowLeft", run: back },
      ]),
    ),
  ] satisfies Extension;
}
