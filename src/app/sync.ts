import { requestInsert } from "@/features/composer/insert";
import { mentionFiles } from "@/features/files/mention";
import { sendPointed, showPage } from "@/features/page/show";
import { moved, placeOf } from "@/lib/arrange";
import { ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import {
  type Call,
  type Here,
  IS_MAIN,
  IS_PANEL,
  LABEL,
  onGone,
  onTold,
  SPEC,
  type Told,
  tell,
  type WindowSpec,
} from "@/lib/windows";
import { fromEvents, looking, useChats } from "@/stores/chats";
import { type DraftsState, NEW_CHAT, NEW_MEDIA, type Queued, useDrafts } from "@/stores/drafts";
import { openInPanel, useFiles } from "@/stores/files";
import { useLater } from "@/stores/later";
import { usePlan } from "@/stores/plan";
import { useTerminalLook } from "@/stores/terminalLook";
import { type MainView, type SettingsSection, useUi } from "@/stores/ui";
import { home, learn, moveHome, useWindows } from "@/stores/windows";

const SHARED = [
  "effects",
  "background",
  "stillPages",
  "showEdits",
  "compares",
  "newsSeen",
  "pages",
  "defaultApproval",
  "defaultMode",
  "ownCopies",
  "keepProjects",
  "projectsBy",
  "theme",
  "darkTheme",
  "lightTheme",
  "accent",
  "glow",
  "corners",
  "zoom",
  "chatText",
  "uiFont",
  "codeFont",
  "hiddenLogins",
  "ownWidgets",
  "ownLayouts",
] as const;

const SOLO = !!SPEC?.path;
const KEPT = "zowncode.windows";

let remote = false;
const quietly = (run: () => void) => {
  remote = true;
  try {
    run();
  } finally {
    remote = false;
  }
};

function soon(run: () => void, ms: number) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  return () => {
    clearTimeout(timer);
    timer = setTimeout(run, ms);
  };
}

const hereNow = (): Here => {
  const { activeChatId, draft } = useChats.getState();
  return { chatId: activeChatId, projectIds: draft.projectIds };
};

const waiting = (s: Pick<DraftsState, "queue" | "held">, chatIds: string[]): Told => ({
  kind: "queue",
  queue: Object.fromEntries(chatIds.map((id) => [id, s.queue[id] ?? []])),
  held: chatIds.filter((id) => s.held[id]),
});

function speakUp() {
  const lists = soon(() => tell({ kind: "lists" }), 140);
  useChats.subscribe((s, b) => {
    if (!b.ready) return;
    if (
      !remote &&
      !fromEvents.on &&
      (s.projects !== b.projects || s.chats !== b.chats || s.providers !== b.providers)
    )
      lists();
    if (!remote && s.unseen !== b.unseen)
      for (const id of Object.keys(b.unseen))
        if (!s.unseen[id] && looking(id)) tell({ kind: "seen", chatId: id });
    if (
      !IS_PANEL &&
      (s.activeChatId !== b.activeChatId || s.draft.projectIds !== b.draft.projectIds)
    )
      tell({ kind: "here", here: hereNow() });
    if (fromEvents.on && s.activeChatId && looking(s.activeChatId)) {
      const id = s.activeChatId;
      const ended = (c: typeof s.chats) => c.find((x) => x.id === id)?.status;
      if (ended(b.chats) === "running" && ended(s.chats) !== "running")
        setTimeout(() => tell({ kind: "seen", chatId: id }), 200);
    }
  });

  useUi.subscribe((s, b) => {
    if (remote) return;
    const patch: Record<string, unknown> = {};
    for (const k of SHARED) if (s[k] !== b[k]) patch[k] = s[k];
    if (patch.ownLayouts)
      patch.layouts = Object.fromEntries(
        s.ownLayouts.flatMap((l) => (s.layouts[l.id] ? [[l.id, s.layouts[l.id]]] : [])),
      );
    if (Object.keys(patch).length > 0) tell({ kind: "look", store: "ui", patch });
  });
  useTerminalLook.subscribe((s) => {
    if (remote) return;
    const patch = Object.fromEntries(Object.entries(s).filter(([, v]) => typeof v !== "function"));
    tell({ kind: "look", store: "terminal", patch });
  });
  usePlan.subscribe((s, b) => {
    if (!remote && (s.accounts !== b.accounts || s.found !== b.found))
      tell({ kind: "plans", accounts: s.accounts, found: s.found });
  });
  useLater.subscribe((s, b) => {
    if (!remote && s.at !== b.at) tell({ kind: "later", at: s.at });
  });

  const words: Record<string, string | null> = {};
  const sendWords = soon(() => {
    tell({ kind: "words", text: { ...words } });
    for (const k of Object.keys(words)) delete words[k];
  }, 250);
  useDrafts.subscribe((s, b) => {
    if (!remote && (s.queue !== b.queue || s.held !== b.held)) {
      const chats = new Set([...Object.keys(s.queue), ...Object.keys(b.queue)]);
      const changed = [...chats].filter(
        (id) => s.queue[id] !== b.queue[id] || s.held[id] !== b.held[id],
      );
      if (changed.length > 0) tell(waiting(s, changed));
    }
    if (remote || s.text === b.text) return;
    for (const k of new Set([...Object.keys(s.text), ...Object.keys(b.text)]))
      if (k !== NEW_CHAT && k !== NEW_MEDIA && s.text[k] !== b.text[k])
        words[k] = s.text[k] ?? null;
    if (Object.keys(words).length > 0) sendWords();
  });

  useFiles.subscribe((s, b) => {
    if (remote) return;
    if (s.docs !== b.docs) {
      const tabs = (list: typeof s.docs) => list.filter((d) => !d.quiet).map((d) => d.path);
      const [now, before] = [tabs(s.docs), tabs(b.docs)];
      const opened = now.filter((p) => !before.includes(p));
      const closed = before.filter((p) => !now.includes(p));
      if (!SOLO && opened.length > 0) tell({ kind: "opened", paths: opened });
      if (!SOLO && closed.length > 0) tell({ kind: "closed", paths: closed });
      for (const d of s.docs) {
        const old = b.docs.find((x) => x.path === d.path);
        if (old && old.file.hash !== d.file.hash && !s.dirty[d.path])
          tell({ kind: "saved", path: d.path, file: d.file });
      }
    }
    if (s.drafts !== b.drafts)
      for (const path of new Set([...Object.keys(s.drafts), ...Object.keys(b.drafts)])) {
        const [now, old] = [s.drafts[path], b.drafts[path]];
        if (now?.text !== old?.text)
          tell({ kind: "typed", path, text: now?.text ?? null, hash: now?.hash ?? "" });
      }
    if (!SOLO && s.rooms !== b.rooms)
      for (const [id, r] of Object.entries(s.rooms))
        if (r !== b.rooms[id]) tell({ kind: "room", id, ...r });
  });
}

const without = <T>(map: Record<string, T>, key: string) => {
  const { [key]: _, ...rest } = map;
  return rest;
};

function typed({ path, text, hash }: Extract<Told, { kind: "typed" }>) {
  useFiles.setState((s) =>
    text === null
      ? { drafts: without(s.drafts, path), dirty: without(s.dirty, path) }
      : {
          drafts: { ...s.drafts, [path]: { text, hash } },
          dirty: s.docs.some((d) => d.path === path) ? { ...s.dirty, [path]: true } : s.dirty,
        },
  );
}

let follows = true;
export const setFollows = (on: boolean) => {
  follows = on;
  if (on) tell({ kind: "hello", spec: SPEC as WindowSpec }, home());
};

function goHere({ chatId, projectIds }: Here) {
  const s = useChats.getState();
  useChats.setState({ draft: { ...s.draft, projectIds } });
  if (s.activeChatId !== chatId) select(chatId);
}

export let select = useChats.getState().selectChat;

function answer(what: Call) {
  const ui = useUi.getState();
  const chats = useChats.getState();
  switch (what.do) {
    case "chat":
      chats.selectChat(what.id);
      ui.setView("chat");
      break;
    case "new":
      chats.newChat(what.projectId);
      ui.setView("chat");
      break;
    case "view":
      ui.setView(what.view as MainView);
      break;
    case "project":
      ui.openProject(what.id, what.tab as Parameters<typeof ui.openProject>[1]);
      break;
    case "settings":
      ui.openSettings(what.section as SettingsSection);
      break;
    case "panel":
      ui.setView("chat");
      ui.showPanel(what.id);
      break;
    case "mention":
      ui.setView("chat");
      mentionFiles(what.paths, what.lines);
      break;
    case "open":
      void openInPanel(what.path, what.line, what.column);
      break;
    case "insert":
      ui.setView("chat");
      requestInsert(what.text);
      break;
    case "pointed":
      ui.setView("chat");
      void sendPointed(what.text, what.files, what.now);
      break;
    case "page":
      showPage(what.address);
      break;
    case "back":
      break;
  }
}

function hear(what: Told, from: string) {
  switch (what.kind) {
    case "hello":
      learn(what.spec);
      if (SPEC) tell({ kind: "iam", spec: SPEC }, from);
      if (!IS_PANEL) tell({ kind: "here", here: hereNow() }, from);
      if (IS_MAIN) {
        const { accounts, found } = usePlan.getState();
        tell({ kind: "plans", accounts, found }, from);
        tell({ kind: "later", at: useLater.getState().at }, from);
        const drafts = useDrafts.getState();
        tell(waiting(drafts, Object.keys(drafts.queue)), from);
      }
      break;
    case "iam":
      learn(what.spec);
      break;
    case "who":
      if (SPEC) tell({ kind: "iam", spec: SPEC }, from);
      break;
    case "lists":
      void useChats
        .getState()
        .refresh()
        .catch(() => {});
      break;
    case "look":
      if (what.store === "terminal") useTerminalLook.setState(what.patch);
      else
        useUi.setState((s) => ({
          ...what.patch,
          layouts: { ...s.layouts, ...(what.patch.layouts as typeof s.layouts) },
        }));
      break;
    case "seen":
      useChats.setState((s) =>
        s.unseen[what.chatId] ? { unseen: without(s.unseen, what.chatId) } : {},
      );
      break;
    case "here":
      if (IS_PANEL && !SOLO && follows && from === home()) goHere(what.here);
      if (IS_MAIN) remember(from, what.here);
      break;
    case "plans":
      usePlan.setState({ accounts: what.accounts, found: what.found, loaded: true });
      break;
    case "words":
      useDrafts.setState((s) => {
        const text = { ...s.text };
        for (const [k, v] of Object.entries(what.text))
          if (v === null) delete text[k];
          else text[k] = v;
        return { text };
      });
      break;
    case "later":
      useLater.setState({ at: what.at });
      break;
    case "opened":
      if (!SOLO) void loadAll(what.paths);
      break;
    case "closed":
      if (SOLO) break;
      for (const path of what.paths)
        if (useFiles.getState().docs.some((d) => d.path === path && !d.quiet))
          useFiles.getState().close(path, true);
      break;
    case "typed":
      typed(what);
      break;
    case "saved":
      useFiles.setState((s) => ({
        docs: s.docs.map((d) =>
          d.path === what.path
            ? { ...d, file: what.file, newer: false, gone: false, seen: undefined }
            : d,
        ),
      }));
      break;
    case "room":
      if (!SOLO)
        useFiles.setState((s) => ({
          rooms: { ...s.rooms, [what.id]: { paths: what.paths, active: what.active, at: what.at } },
        }));
      break;
    case "queue":
      useDrafts.getState().replace(what.queue as Record<string, Queued[]>, what.held);
      break;
    case "call":
      answer(what.call);
      break;
  }
}

async function loadAll(paths: string[]) {
  for (const path of paths) await useFiles.getState().load(path);
}

function putBack(spec: WindowSpec) {
  const { panel, spot } = spec;
  if (!panel || !spot) return;
  useUi.getState().arrange((a) => {
    if (placeOf(a, panel)) return a;
    const groups = a[spot.side].groups.length;
    const beside = spot.alone || spot.group >= groups;
    return moved(
      a,
      panel,
      beside
        ? { side: spot.side, after: Math.min(spot.group, groups) - 1 }
        : { side: spot.side, group: spot.group },
    );
  });
}

function left(label: string) {
  const spec = useWindows.getState().list.find((w) => w.id === label);
  useWindows.setState((s) => ({
    list: s.list
      .filter((w) => w.id !== label)
      .map((w) => (w.from === label ? { ...w, from: "main" } : w)),
  }));
  if (IS_PANEL && home() === label) {
    moveHome("main");
    setFollows(follows);
  }
  if (spec?.kind === "panel" && spec.from === LABEL) putBack(spec);
}

const places = new Map<string, Here>();
const remember = (label: string, here: Here) => {
  places.set(label, here);
  keep();
};
const keep = soon(() => {
  if (!IS_MAIN) return;
  const list = useWindows.getState().list.map((w) => {
    const here = places.get(w.id);
    return w.kind === "app" && here
      ? { ...w, chatId: here.chatId ?? undefined, projectId: here.projectIds[0] }
      : w;
  });
  try {
    localStorage.setItem(KEPT, JSON.stringify(list));
  } catch {}
}, 500);

function keptWindows(): WindowSpec[] {
  try {
    const list = JSON.parse(localStorage.getItem(KEPT) ?? "[]");
    return Array.isArray(list) ? list : [];
  } catch {
    return [];
  }
}

let keptBefore: WindowSpec[] = [];
export const missingWindows = () => {
  const open = new Set(useWindows.getState().list.map((w) => w.id));
  return keptBefore.filter((w) => !open.has(w.id));
};

let started = false;

export async function startSync() {
  if (started || !inTauri) return;
  started = true;
  if (IS_PANEL) askHome();
  await Promise.all([onTold((w, from) => quietly(() => hear(w, from))), onGone(left)]);
  speakUp();
  if (IS_MAIN) {
    keptBefore = keptWindows();
    useWindows.subscribe(keep);
    tell({ kind: "who" });
  }
  if (SPEC) {
    tell({ kind: "hello", spec: SPEC });
  }
}

function askHome() {
  select = useChats.getState().selectChat;
  const ask = (what: Call) => {
    tell({ kind: "call", call: what }, home());
    void ipc.focusWindow(home()).catch(() => {});
  };
  useChats.setState({
    selectChat: (id) => ask({ do: "chat", id }),
    newChat: (projectId) => ask({ do: "new", projectId }),
  });
  useUi.setState({
    setView: (view) => view !== "chat" && ask({ do: "view", view }),
    openProject: (id, tab) => ask({ do: "project", id, tab }),
    openSettings: (section) => ask({ do: "settings", section }),
    showPanel: (id) => id !== SPEC?.panel && ask({ do: "panel", id }),
  });
}
