import type { EditorState } from "@codemirror/state";
import { EditorSelection } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { useEffect, useRef } from "react";
import { ipc } from "@/lib/ipc";
import { nameOf } from "@/lib/paths";
import { inTauri } from "@/lib/platform";
import { useChats } from "@/stores/chats";
import { type Doc, textOf, useFiles } from "@/stores/files";
import {
  describe,
  language,
  locked,
  type Mark,
  marksFrom,
  newState,
  setMarks,
  smallestChange,
  wrapping,
} from "./codemirror";
import { askFor, goBack, Jumps } from "./Jumps";
import { jumping } from "./jumping";

interface Kept {
  state: EditorState;
  top: number;
}

const kept = new Map<string, Kept>();
let shown: { path: string; view: EditorView } | null = null;

export interface Caret {
  line: number;
  column: number;
  chosen: number;
  from: number;
  to: number;
}

export function selectedLines(path: string): string {
  if (shown?.path !== path) return "";
  const { state } = shown.view;
  const { from, to, empty } = state.selection.main;
  if (empty) return "";
  const a = state.doc.lineAt(from).number;
  const b = state.doc.lineAt(to).number;
  return a === b ? `:${a}` : `:${a}-${b}`;
}

const caretOf = (state: EditorState): Caret => {
  const { head, from, to } = state.selection.main;
  const line = state.doc.lineAt(head);
  return {
    line: line.number,
    column: head - line.from + 1,
    chosen: to - from,
    from: state.doc.lineAt(from).number,
    to: state.doc.lineAt(to).number,
  };
};

export function Editor({
  doc,
  chatId,
  touched,
  onCaret,
}: {
  doc: Doc;
  chatId?: string;
  touched: boolean;
  onCaret: (c: Caret) => void;
}) {
  const { path } = doc;
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const tell = useRef(onCaret);
  tell.current = onCaret;
  const wrap = useFiles((s) => s.wrap);
  const jump = useFiles((s) => (s.jump?.path === path ? s.jump : null));
  const bump = useChats((s) => (chatId ? (s.changes[chatId] ?? 0) : 0));
  const jumped = useRef(0);

  // biome-ignore lint/correctness/useExhaustiveDependencies: one view per file, updated by the effects below
  useEffect(() => {
    if (!host.current) return;
    const old = kept.get(path);
    const text = textOf(doc, useFiles.getState().drafts);
    const extra = [
      EditorView.updateListener.of((u) => {
        if (u.docChanged) useFiles.getState().changed(path, u.state.doc.toString());
        if (u.docChanged || u.selectionSet) tell.current(caretOf(u.state));
      }),
      jumping((v, asked) => void askFor(path, v, asked), goBack),
    ];
    const state =
      old && old.state.doc.toString() === text
        ? old.state
        : newState(text, { wrap, readOnly: doc.file.readOnly, extra });
    const v = new EditorView({ state, parent: host.current });
    const onScroll = () => v.dom.classList.toggle("cm-shifted", v.scrollDOM.scrollLeft > 0);
    v.scrollDOM.addEventListener("scroll", onScroll, { passive: true });
    view.current = v;
    shown = { path, view: v };
    tell.current(caretOf(v.state));
    if (old?.state === state)
      requestAnimationFrame(() => {
        if (!jumped.current) v.scrollDOM.scrollTop = old.top;
      });
    let gone = false;
    const lang = describe(nameOf(path));
    if (lang && text.length < 1_500_000)
      lang
        .load()
        .then((support) => {
          if (!gone) v.dispatch({ effects: language.reconfigure(support) });
        })
        .catch(() => {});
    return () => {
      gone = true;
      if (useFiles.getState().docs.some((d) => d.path === path))
        kept.set(path, { state: v.state, top: v.scrollDOM.scrollTop });
      else kept.delete(path);
      if (shown?.view === v) shown = null;
      v.destroy();
      view.current = null;
    };
  }, [path]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: only when the file itself was read again
  useEffect(() => {
    const v = view.current;
    if (!v || useFiles.getState().dirty[path]) return;
    const change = smallestChange(v.state.doc.toString(), doc.file.text ?? "");
    if (change) v.dispatch({ changes: change });
  }, [doc.file.hash]);

  useEffect(
    () =>
      useFiles.subscribe((s, before) => {
        const v = view.current;
        if (!v || s.drafts[path] === before.drafts[path]) return;
        const now = s.docs.find((d) => d.path === path);
        const change = now && smallestChange(v.state.doc.toString(), textOf(now, s.drafts));
        if (change) v.dispatch({ changes: change });
      }),
    [path],
  );

  useEffect(() => {
    view.current?.dispatch({ effects: wrapping.reconfigure(wrap ? EditorView.lineWrapping : []) });
  }, [wrap]);

  useEffect(() => {
    view.current?.dispatch({
      effects: locked.reconfigure(EditorView.editable.of(!doc.file.readOnly)),
    });
  }, [doc.file.readOnly]);

  useEffect(() => {
    const v = view.current;
    if (!v || !jump || jumped.current === jump.n) return;
    jumped.current = jump.n;
    const line = v.state.doc.line(Math.max(1, Math.min(jump.line, v.state.doc.lines)));
    const at = Math.min(line.to, line.from + (jump.column ?? 1) - 1);
    v.dispatch({
      selection: EditorSelection.cursor(at),
      effects: EditorView.scrollIntoView(at, { y: "center" }),
    });
    v.focus();
  }, [jump]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: marks follow the saved file
  useEffect(() => {
    const show = (marks: Map<number, Mark>) =>
      view.current?.dispatch({ effects: setMarks.of(marks) });
    if (!touched || !chatId || !inTauri) {
      show(new Map());
      return;
    }
    let gone = false;
    ipc
      .fileDiff(chatId, path)
      .then((lines) => !gone && show(marksFrom(lines)))
      .catch(() => {});
    return () => {
      gone = true;
    };
  }, [path, chatId, touched, bump, doc.file.hash]);

  return (
    <div className="relative flex min-h-0 flex-1 flex-col">
      <div ref={host} data-editor className="min-h-0 flex-1 overflow-hidden" />
      <Jumps path={path} />
    </div>
  );
}
