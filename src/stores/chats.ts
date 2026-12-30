import { open } from "@tauri-apps/plugin-dialog";
import { toast } from "sonner";
import { create } from "zustand";
import { createEventQueue } from "@/lib/eventQueue";
import { errorMessage, ipc, onAgentEvents } from "@/lib/ipc";
import { keepList } from "@/lib/keep";
import { findModel } from "@/lib/models";
import { fitting, modeAfter } from "@/lib/modes";
import { inTauri } from "@/lib/platform";
import { applyAgentEvents } from "@/lib/reduce";
import type {
  AgentEvent,
  ApprovalMode,
  ArchitectConfig,
  Chat,
  ChatMode,
  Effort,
  FileInput,
  ImageInput,
  MediaBase,
  MediaRequest,
  Message,
  ModelInfo,
  ModelRef,
  Project,
  ProviderInfo,
  RunStatus,
} from "@/lib/types";
import { IS_MAIN, IS_PANEL } from "@/lib/windows";
import { useAgents } from "./agents";
import { patiently, tellKept, useCopies } from "./copies";
import { NEW_CHAT, NEW_MEDIA, type Queued, useDrafts } from "./drafts";
import { useLater } from "./later";
import { useMedia } from "./media";
import { useMemories } from "./memories";
import { usePlan } from "./plan";
import { useSkills } from "./skills";
import { useTerminals } from "./terminals";
import { useUi } from "./ui";
import { pausedRun, useWorkflows } from "./workflows";

export interface Draft {
  model: ModelRef | null;
  effort: Effort;
  approvalMode: ApprovalMode;
  mode: ChatMode;
  architectConfig?: ArchitectConfig;
  projectIds: string[];
  ownCopy: boolean;
  media: boolean;
  rivals?: ModelRef[];
}

interface ChatsState {
  ready: boolean;
  projects: Project[];
  chats: Chat[];
  messages: Record<string, Message[]>;
  context: Record<string, number>;
  errors: Record<string, string | undefined>;
  partials: Record<string, string>;
  changes: Record<string, number>;
  notices: Record<string, string | undefined>;
  stopped: Record<string, string | undefined>;
  watching: Record<string, string[]>;
  models: ModelInfo[];
  providers: ProviderInfo[];
  activeChatId: string | null;
  defaultModel: ModelRef | null;
  draft: Draft;
  unseen: Record<string, "done" | "error">;

  hydrate: () => Promise<void>;
  refresh: () => Promise<void>;
  selectChat: (id: string | null) => void;
  loadMessages: (id: string) => void;
  newChat: (projectId?: string, media?: boolean) => void;
  setDraft: (patch: Partial<Draft>) => void;
  markSeen: (id: string) => void;
  send: (text: string, attached?: Attached) => Promise<boolean>;
  sendQueued: (chatId: string, id?: string) => Promise<void>;
  queue: (chatId: string, item: Omit<Queued, "id">) => void;
  unqueue: (chatId: string, id?: string) => Queued | undefined;
  setLate: (chatId: string, id: string, late: boolean) => void;
  stopWatching: (chatId: string) => void;
  stop: (chatId: string) => void;
  regenerate: (chatId: string) => Promise<void>;
  resume: (chatId: string) => Promise<void>;
  editMessage: (chatId: string, messageId: string, text: string) => Promise<boolean>;
  forkChat: (chatId: string, messageId: string) => Promise<void>;
  rewind: (chatId: string, messageId: string, files: boolean, chat: boolean) => Promise<boolean>;
  patchChat: (id: string, patch: Partial<Chat>) => Promise<void>;
  deleteChat: (id: string) => Promise<void>;
  archiveChat: (id: string) => Promise<void>;
  addProject: (path?: string) => Promise<Project | undefined>;
  addProjects: (paths: string[]) => Promise<Project[]>;
  touchProject: (id: string) => void;
  putAway: (ids: string[]) => void;
  pinProjects: (ids: string[], pinned: boolean) => void;
  removeProject: (id: string) => Promise<void>;
  deleteChats: (ids: string[]) => Promise<void>;
  archiveChats: (ids: string[]) => Promise<void>;
  removeProjects: (ids: string[]) => Promise<void>;
  patchProject: (id: string, patch: Partial<Project>) => Promise<void>;
  setProjectCover: (id: string, data: string | null) => Promise<void>;
  setProviders: (providers: ProviderInfo[]) => void;
  setModels: (models: ModelInfo[]) => void;
  setDefaultModel: (model: ModelRef) => void;
}

const sameModel = (a: ModelRef | null | undefined, b: ModelRef | null | undefined) =>
  !!a && !!b && a.providerId === b.providerId && a.modelId === b.modelId;

function pickModel(models: ModelInfo[], preferred: ModelRef | null): ModelRef | null {
  if (preferred && models.some((m) => sameModel(m, preferred))) return preferred;
  const m = models.find((x) => x.favorite) ?? models[0];
  return m ? { providerId: m.providerId, modelId: m.modelId } : null;
}

const page = globalThis as { __zowncodeUnlisten?: () => void };

const turns = new Map<string, Promise<unknown>>();

function inTurn<T>(id: string, run: () => Promise<T>): Promise<T> {
  const next = (turns.get(id) ?? Promise.resolve()).then(run, run);
  turns.set(id, next);
  const done = () => {
    if (turns.get(id) === next) turns.delete(id);
  };
  next.then(done, done);
  return next;
}

interface Attached {
  images: ImageInput[];
  files: FileInput[];
  create?: MediaRequest;
  base?: MediaBase;
  literal?: string;
}

export const useChats = create<ChatsState>()((set, get) => ({
  ready: false,
  projects: [],
  chats: [],
  messages: {},
  context: {},
  errors: {},
  partials: {},
  changes: {},
  notices: {},
  stopped: {},
  watching: {},
  models: [],
  providers: [],
  activeChatId: null,
  defaultModel: null,
  draft: {
    model: null,
    effort: "medium",
    approvalMode: "auto_edit",
    mode: "agent",
    projectIds: [],
    ownCopy: false,
    media: false,
  },
  unseen: {},

  hydrate: async () => {
    void useMemories.getState().load();
    void useSkills.getState().load();
    void useAgents.getState().load();
    void useWorkflows.getState().load();
    if (!inTauri) {
      set({ ready: true });
      return;
    }
    void useTerminals.getState().start();
    void useCopies.getState().load();
    const b = await ipc.bootstrap();
    const model = pickModel(b.models, b.defaultModel ?? null);
    const { defaultApproval: approvalMode, defaultMode, ownCopies: ownCopy } = useUi.getState();
    const mode = fitting(defaultMode, findModel(b.models, model)?.providerKind);
    set({
      ready: true,
      projects: b.projects,
      chats: b.chats,
      providers: b.providers,
      models: b.models,
      defaultModel: model,
      draft: { ...get().draft, model, approvalMode, mode, ownCopy },
    });
    const unlisten = await onAgentEvents((list) => list.forEach(handleAgentEvent));
    const previous = page.__zowncodeUnlisten;
    page.__zowncodeUnlisten = unlisten;
    previous?.();
    ipc
      .watchedChats()
      .then((watching) => set({ watching }))
      .catch(() => {});
    ipc
      .ollamaStatus()
      .then(() => ipc.listModels())
      .then((models) => get().setModels(models))
      .catch(() => {});
  },

  refresh: async () => {
    if (!inTauri || !get().ready) return;
    const b = await ipc.bootstrap();
    fromEvents.on = true;
    set((s) => {
      const known = new Map(s.chats.map((c) => [c.id, c]));
      return {
        projects: b.projects,
        providers: b.providers,
        chats: b.chats.map((c) => ({ ...c, status: known.get(c.id)?.status ?? c.status })),
        activeChatId: b.chats.some((c) => c.id === s.activeChatId) ? s.activeChatId : null,
      };
    });
    if (b.models.length !== get().models.length) get().setModels(b.models);
    fromEvents.on = false;
  },

  selectChat: (id) => {
    set({ activeChatId: id });
    if (id) get().markSeen(id);
    if (id) get().loadMessages(id);
  },

  loadMessages: (id) => {
    if (inTauri && !get().messages[id]) {
      ipc
        .getMessages(id)
        .then((list) => {
          set((s) => ({ messages: { ...s.messages, [id]: keepList(s.messages[id], list) } }));
          const status = get().chats.find((c) => c.id === id)?.status;
          if (status === "running" || status === "waiting") void ipc.catchUp(id).catch(() => {});
        })
        .catch((e) => toast.error(errorMessage(e)));
    }
  },

  newChat: (projectId, media = false) => {
    const s = get();
    if (media) {
      set({ activeChatId: null, draft: { ...s.draft, media } });
      return;
    }
    const shown = s.chats.find((c) => c.id === s.activeChatId);
    const active = shown?.media ? undefined : shown;
    const projectIds = projectId ? [projectId] : (active?.projectIds ?? s.draft.projectIds);
    const model = active?.model ?? s.draft.model ?? s.defaultModel;
    const { defaultMode, ownCopies } = useUi.getState();
    set({
      activeChatId: null,
      draft: {
        ...s.draft,
        media,
        model,
        projectIds,
        ownCopy: ownCopies,
        rivals: undefined,
        mode: fitting(defaultMode, findModel(s.models, model)?.providerKind),
      },
    });
  },

  setDraft: (patch) =>
    set((s) => {
      if (!patch.model || patch.mode) return { draft: { ...s.draft, ...patch } };
      const kind = (ref: ModelRef | null) => findModel(s.models, ref)?.providerKind;
      const usual = useUi.getState().defaultMode;
      const mode = modeAfter(s.draft.mode, usual, kind(s.draft.model), kind(patch.model));
      return { draft: { ...s.draft, ...patch, mode } };
    }),
  markSeen: (id) => {
    if (!get().unseen[id]) return;
    set((s) => {
      const unseen = { ...s.unseen };
      delete unseen[id];
      return { unseen };
    });
  },

  send: async (text, attached) => {
    const s = get();
    let chatId = s.activeChatId;
    const create = attached?.create;
    const workflow = create ? null : useWorkflows.getState().picked;
    if (workflow) {
      const active = s.chats.find((c) => c.id === chatId);
      if ((active ?? s.draft).projectIds.length === 0) {
        toast.error("Add a project to this chat first. A workflow needs files to work on.");
        return false;
      }
      if (!text.trim()) {
        toast.error("Say what the workflow should work on.");
        return false;
      }
    }
    if (!chatId && !create && !workflow && s.draft.rivals?.length) {
      const { startCompare } = await import("./compare");
      return startCompare(text, s.draft, {
        images: attached?.images ?? [],
        files: attached?.files,
      });
    }
    try {
      if (!chatId) {
        const { draft } = s;
        const media = draft.media && !!create;
        const maker = create && { providerId: create.providerId, modelId: create.modelId };
        const model = (media ? maker : draft.model) ?? maker ?? null;
        if (!model) {
          toast.error("Choose a model first. Connect a provider in Settings if the list is empty.");
          return false;
        }
        const projectIds = media ? [] : draft.projectIds;
        const apart = draft.ownCopy && projectIds.length > 0;
        const chat = await patiently(
          "Copying the project for this chat",
          ipc.createChat({
            model,
            effort: draft.effort,
            approvalMode: draft.approvalMode,
            mode: fitting(draft.mode, findModel(s.models, model)?.providerKind),
            architectConfig: draft.architectConfig,
            projectIds,
            ownCopy: apart ? text : undefined,
            media,
          }),
        );
        chatId = chat.id;
        if (apart) await useCopies.getState().load();
        set((st) => ({
          chats: [chat, ...st.chats],
          messages: { ...st.messages, [chat.id]: [] },
          activeChatId: chat.id,
        }));
        useDrafts.getState().setText(media ? NEW_MEDIA : NEW_CHAT, "");
        if (media) useMedia.setState((m) => ({ orders: { ...m.orders, [chat.id]: create } }));
      }
      const input = {
        text,
        images: attached?.images ?? [],
        files: attached?.files.length ? attached.files : undefined,
        create,
        base: attached?.base,
        literal: attached?.literal,
      };
      if (workflow) {
        await ipc.startWorkflow(chatId, workflow, input);
        useWorkflows.getState().pick(null);
      } else {
        await ipc.sendMessage(chatId, input);
      }
      useDrafts.getState().hold(chatId, false);
      return true;
    } catch (e) {
      toast.error(errorMessage(e));
      return false;
    }
  },

  sendQueued: async (chatId, id) => {
    const drafts = useDrafts.getState();
    if (id) drafts.first(chatId, id);
    drafts.hold(chatId, false);
    const chat = get().chats.find((c) => c.id === chatId);
    if (chat && (chat.status === "running" || chat.status === "waiting")) {
      await ipc.cancelRun(chatId).catch(() => {});
      return;
    }
    const item = drafts.take(chatId);
    if (!item) return;
    try {
      await ipc.sendMessage(chatId, {
        text: item.text,
        images: item.images,
        files: item.files.length ? item.files : undefined,
        create: item.create,
        base: item.base,
      });
    } catch (e) {
      useDrafts.getState().putBack(chatId, item);
      useDrafts.getState().hold(chatId, true);
      toast.error(errorMessage(e));
    }
  },

  queue: (chatId, item) => {
    const queued = useDrafts.getState().add(chatId, item);
    if (!queued.late) steer(chatId, queued);
  },

  unqueue: (chatId, id) => {
    const drafts = useDrafts.getState();
    const item = id ? drafts.take(chatId, id) : drafts.take(chatId);
    if (item && inTauri) ipc.callBack(chatId, item.id).catch(() => {});
    return item;
  },

  setLate: (chatId, id, late) => {
    useDrafts.getState().setLate(chatId, id, late);
    const item = useDrafts.getState().queue[chatId]?.find((q) => q.id === id);
    if (!item || !inTauri) return;
    if (late) ipc.callBack(chatId, id).catch(() => {});
    else steer(chatId, item);
  },

  stopWatching: (chatId) => {
    ipc.stopWatching(chatId).catch((e) => toast.error(errorMessage(e)));
  },

  stop: (chatId) => {
    useDrafts.getState().hold(chatId, true);
    set((s) => ({ stopped: { ...s.stopped, [chatId]: s.messages[chatId]?.at(-1)?.id } }));
    ipc.cancelRun(chatId).catch(() => {});
  },

  regenerate: async (chatId) => {
    await ipc.regenerate(chatId).catch((e) => toast.error(errorMessage(e)));
  },

  resume: async (chatId) => {
    if (pausedRun(chatId)) {
      await useWorkflows.getState().goOn(chatId, "continue");
      return;
    }
    await ipc.carryOn(chatId).catch((e) => toast.error(errorMessage(e)));
  },

  editMessage: async (chatId, messageId, text) => {
    try {
      await ipc.editMessage(chatId, messageId, text);
      return true;
    } catch (e) {
      toast.error(errorMessage(e));
      return false;
    }
  },

  rewind: async (chatId, messageId, files, chat) => {
    const asked = get()
      .messages[chatId]?.find((m) => m.id === messageId)
      ?.parts.flatMap((p) => (p.type === "text" ? [p.text] : []))
      .join("\n\n");
    try {
      const n = await ipc.rewind(chatId, messageId, files, chat);
      if (chat) {
        const list = await ipc.getMessages(chatId);
        set((s) => {
          const errors = { ...s.errors };
          const context = { ...s.context };
          delete errors[chatId];
          delete context[chatId];
          const messages = { ...s.messages, [chatId]: keepList(s.messages[chatId], list) };
          return { messages, errors, context };
        });
        const drafts = useDrafts.getState();
        if (asked && !drafts.text[chatId]?.trim()) drafts.setText(chatId, asked);
      }
      if (n > 0) toast.success(`Put back ${n} ${n === 1 ? "file" : "files"}`);
      return true;
    } catch (e) {
      toast.error(errorMessage(e));
      return false;
    }
  },

  forkChat: async (chatId, messageId) => {
    try {
      const chat = await ipc.forkChat(chatId, messageId);
      if (useCopies.getState().byChat[chatId]?.length) await useCopies.getState().load();
      set((s) => ({ chats: [chat, ...s.chats] }));
      get().selectChat(chat.id);
      toast.success("Forked into a new chat");
    } catch (e) {
      toast.error(errorMessage(e));
    }
  },

  patchChat: async (id, patch) => {
    const before = get().chats.find((c) => c.id === id);
    if (!before) return;
    const next = { ...before, ...patch };
    set((s) => ({ chats: s.chats.map((c) => (c.id === id ? next : c)) }));
    if (!inTauri) return;
    try {
      const saved = await inTurn(id, () => ipc.updateChat(next));
      set((s) => ({
        chats: s.chats.map((c) => (c.id === id ? { ...saved, status: c.status } : c)),
      }));
    } catch (e) {
      set((s) => ({ chats: s.chats.map((c) => (c.id === id ? before : c)) }));
      toast.error(errorMessage(e));
    }
  },

  deleteChat: async (id) => {
    await ipc
      .deleteChat(id)
      .then(tellKept)
      .catch((e) => toast.error(errorMessage(e)));
    useDrafts.getState().forget([id]);
    set((s) => ({
      chats: s.chats.filter((c) => c.id !== id),
      activeChatId: s.activeChatId === id ? null : s.activeChatId,
    }));
  },

  archiveChat: async (id) => {
    await ipc.archiveChat(id).catch((e) => toast.error(errorMessage(e)));
    set((s) => ({
      chats: s.chats.filter((c) => c.id !== id),
      activeChatId: s.activeChatId === id ? null : s.activeChatId,
    }));
  },

  addProject: async (given) => {
    if (!inTauri) return undefined;
    const path =
      given ?? (await open({ directory: true, multiple: false, title: "Add a project folder" }));
    if (!path || Array.isArray(path)) return undefined;
    try {
      const project = await ipc.addProject(path);
      set((s) => ({ projects: [project, ...s.projects.filter((p) => p.id !== project.id)] }));
      return project;
    } catch (e) {
      toast.error(errorMessage(e));
      return undefined;
    }
  },

  addProjects: async (paths) => {
    if (!inTauri || paths.length === 0) return [];
    try {
      const added = await ipc.addProjects(paths);
      const ids = new Set(added.map((p) => p.id));
      set((s) => ({ projects: [...added, ...s.projects.filter((p) => !ids.has(p.id))] }));
      return added;
    } catch (e) {
      toast.error(errorMessage(e));
      return [];
    }
  },

  touchProject: (id) => {
    const p = get().projects.find((x) => x.id === id);
    if (!p || !inTauri || Date.now() - (p.lastOpened ?? 0) < 60_000) return;
    ipc
      .touchProject(id)
      .then((saved) => set((s) => ({ projects: s.projects.map((x) => (x.id === id ? saved : x)) })))
      .catch(() => {});
  },

  putAway: (ids) => {
    for (const id of ids) void get().patchProject(id, { awayAt: Date.now(), pinned: false });
  },

  pinProjects: (ids, pinned) => {
    for (const id of ids) void get().patchProject(id, { pinned });
  },

  deleteChats: async (ids) => {
    const gone = get().chats.filter((c) => ids.includes(c.id));
    if (gone.length === 0) return;
    const keys = gone.map((c) => c.id);
    try {
      await ipc.archiveChats(keys);
    } catch (e) {
      toast.error(errorMessage(e));
      return;
    }
    set((s) => ({
      chats: s.chats.filter((c) => !keys.includes(c.id)),
      activeChatId: s.activeChatId && keys.includes(s.activeChatId) ? null : s.activeChatId,
    }));
    let settled = false;
    const finish = () => {
      if (settled) return;
      settled = true;
      useDrafts.getState().forget(keys);
      ipc
        .deleteChats(keys)
        .then(tellKept)
        .catch((e) => toast.error(errorMessage(e)));
    };
    toast(`Deleted ${gone.length} ${gone.length === 1 ? "chat" : "chats"}`, {
      duration: 8000,
      action: {
        label: "Undo",
        onClick: () => {
          settled = true;
          ipc
            .unarchiveChats(keys)
            .then(() =>
              set((s) => ({
                chats: [...gone, ...s.chats].sort((a, b) => b.updatedAt - a.updatedAt),
              })),
            )
            .catch((e) => toast.error(errorMessage(e)));
        },
      },
      onAutoClose: finish,
      onDismiss: finish,
    });
  },

  archiveChats: async (ids) => {
    const gone = get().chats.filter((c) => ids.includes(c.id));
    if (gone.length === 0) return;
    const keys = gone.map((c) => c.id);
    try {
      await ipc.archiveChats(keys);
    } catch (e) {
      toast.error(errorMessage(e));
      return;
    }
    set((s) => ({
      chats: s.chats.filter((c) => !keys.includes(c.id)),
      activeChatId: s.activeChatId && keys.includes(s.activeChatId) ? null : s.activeChatId,
    }));
    toast(`Archived ${gone.length} ${gone.length === 1 ? "chat" : "chats"}`, {
      duration: 8000,
      action: {
        label: "Undo",
        onClick: () =>
          void ipc
            .unarchiveChats(keys)
            .then(() =>
              set((s) => ({
                chats: [...gone, ...s.chats].sort((a, b) => b.updatedAt - a.updatedAt),
              })),
            )
            .catch((e) => toast.error(errorMessage(e))),
      },
    });
  },

  removeProjects: async (ids) => {
    try {
      tellKept(await ipc.removeProjects(ids));
    } catch (e) {
      toast.error(errorMessage(e));
      return;
    }
    set((s) => ({
      projects: s.projects.filter((p) => !ids.includes(p.id)),
      chats: s.chats.map((c) => ({
        ...c,
        projectIds: c.projectIds.filter((p) => !ids.includes(p)),
      })),
    }));
    toast.success(
      `Removed ${ids.length} ${ids.length === 1 ? "project" : "projects"} from ZOwnCode`,
    );
  },

  removeProject: async (id) => {
    await ipc
      .removeProjects([id])
      .then(tellKept)
      .catch((e) => toast.error(errorMessage(e)));
    set((s) => ({
      projects: s.projects.filter((p) => p.id !== id),
      chats: s.chats.map((c) => ({ ...c, projectIds: c.projectIds.filter((p) => p !== id) })),
    }));
  },

  patchProject: async (id, patch) => {
    const before = get().projects.find((p) => p.id === id);
    if (!before) return;
    const next = { ...before, ...patch };
    set((s) => ({ projects: s.projects.map((p) => (p.id === id ? next : p)) }));
    if (!inTauri) return;
    try {
      const saved = await inTurn(id, () => ipc.updateProject(next));
      set((s) => ({ projects: s.projects.map((p) => (p.id === id ? saved : p)) }));
    } catch (e) {
      set((s) => ({ projects: s.projects.map((p) => (p.id === id ? before : p)) }));
      toast.error(errorMessage(e));
    }
  },

  setProjectCover: async (id, data) => {
    if (!inTauri) return;
    try {
      const saved = await ipc.setProjectCover(id, data);
      set((s) => ({ projects: s.projects.map((p) => (p.id === id ? saved : p)) }));
    } catch (e) {
      toast.error(errorMessage(e));
    }
  },

  setProviders: (providers) => set({ providers }),

  setModels: (models) =>
    set((s) => {
      const defaultModel = pickModel(models, s.defaultModel);
      const draftModel =
        s.draft.model && models.some((m) => sameModel(m, s.draft.model))
          ? s.draft.model
          : defaultModel;
      return { models, defaultModel, draft: { ...s.draft, model: draftModel } };
    }),

  setDefaultModel: (model) => {
    set({ defaultModel: model });
    if (inTauri) ipc.setDefaultModel(model).catch(() => {});
  },
}));

function steer(chatId: string, item: Queued) {
  if (item.create || !inTauri) return;
  const { text, images, files } = item;
  ipc
    .steer(chatId, item.id, { text, images, files: files.length ? files : undefined })
    .catch(() => {});
}

export const fromEvents = { on: false };

function applyEvents(events: AgentEvent[]) {
  const s = useChats.getState();
  const next = applyAgentEvents(
    {
      chats: s.chats,
      messages: s.messages,
      context: s.context,
      errors: s.errors,
      partials: s.partials,
      changes: s.changes,
      notices: s.notices,
      watching: s.watching,
    },
    events,
  );
  fromEvents.on = true;
  useChats.setState({
    ...next,
    partials: next.partials ?? {},
    changes: next.changes ?? {},
    notices: next.notices ?? {},
    watching: next.watching ?? {},
  });
  fromEvents.on = false;
  for (const e of events) react(e);
}

export const looking = (chatId: string) =>
  !IS_PANEL &&
  document.hasFocus() &&
  useChats.getState().activeChatId === chatId &&
  useUi.getState().view === "chat";

const plansWaiting = (list: Message[] | undefined) =>
  !!list?.[list.length - 1]?.parts.some(
    (p) =>
      p.type === "tool" &&
      p.call.name === "submit_plan" &&
      !(p.call.meta?.kind === "plan" && p.call.meta.status === "approved"),
  );

function settle(chatId: string, failed: boolean) {
  const s = useChats.getState();
  if (!looking(chatId))
    useChats.setState({ unseen: { ...s.unseen, [chatId]: failed ? "error" : "done" } });
  if (!IS_MAIN) return;
  const { queue, held, hold } = useDrafts.getState();
  if (!queue[chatId]?.length || held[chatId]) return;
  const run = useWorkflows.getState().runs[chatId];
  const blocked = failed || (run && run.status !== "done") || plansWaiting(s.messages[chatId]);
  if (blocked) hold(chatId, true);
  else void s.sendQueued(chatId);
}

function react(e: AgentEvent) {
  switch (e.type) {
    case "memories_changed":
      void useMemories.getState().load();
      break;
    case "media_progress":
      useMedia.setState((s) => ({
        making: {
          ...s.making,
          [e.chatId]: {
            text: e.text,
            share: e.share,
            preview: e.preview ?? s.making[e.chatId]?.preview,
          },
        },
      }));
      break;
    case "plan_usage":
      usePlan.getState().setUsage(e.providerId, e.usage);
      break;
    case "models_changed":
      ipc
        .listModels()
        .then((models) => useChats.getState().setModels(models))
        .then(() => window.dispatchEvent(new Event("zown:models")))
        .catch(() => {});
      break;
    case "workflow_changed":
      useWorkflows.getState().changed(e);
      break;
    case "agent_changed":
      useAgents.getState().changed(e);
      break;
    case "agent_progress":
      useAgents.getState().moved(e);
      break;
    case "run_continued":
      for (const id of e.taken) useDrafts.getState().take(e.chatId, id);
      break;
    case "run_finished":
      if (useMedia.getState().making[e.chatId])
        useMedia.setState((s) => ({ making: { ...s.making, [e.chatId]: undefined } }));
      if (e.later) useLater.getState().set(e.chatId, e.later);
      if (e.error && IS_MAIN && !looking(e.chatId)) {
        const [lead, ...detail] = e.error.split("\n");
        toast.error(lead, { description: detail.join(" ").trim() || undefined });
      }
      settle(e.chatId, !!e.error);
      break;
  }
}

const events = createEventQueue(applyEvents);

export const handleAgentEvent = events.push;

export function useActiveChat(): Chat | undefined {
  return useChats((s) => s.chats.find((c) => c.id === s.activeChatId));
}

export function useModel(ref: ModelRef | null | undefined): ModelInfo | undefined {
  return useChats((s) => findModel(s.models, ref));
}

export function useGlobalActivity(): RunStatus {
  return useChats((s) => {
    if (s.chats.some((c) => c.status === "waiting")) return "waiting";
    if (s.chats.some((c) => c.status === "running")) return "running";
    return "idle";
  });
}

window.addEventListener("focus", () => {
  const { activeChatId, markSeen } = useChats.getState();
  if (activeChatId && useUi.getState().view === "chat") markSeen(activeChatId);
});
