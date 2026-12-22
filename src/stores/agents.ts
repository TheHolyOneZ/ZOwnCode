import { toast } from "sonner";
import { create } from "zustand";
import { errorMessage, ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { AgentEvent, AgentInfo, AgentListing, AgentPatch, NewAgent } from "@/lib/types";
import { useChats } from "./chats";

export type Choices = Record<string, string>;
export interface Progress {
  text: string;
  percent?: number;
}

interface AgentsState {
  loaded: boolean;
  agents: AgentInfo[];
  catalog: AgentListing[] | null;
  catalogError: string | null;
  progress: Record<string, Progress | undefined>;
  choices: Record<string, Choices | undefined>;
  load: () => Promise<void>;
  loadCatalog: (refresh?: boolean) => Promise<void>;
  loadChoices: (providerId: string, chatId?: string) => Promise<void>;
  choose: (providerId: string, option: string, value: string, chatId?: string) => Promise<void>;
  add: (input: NewAgent) => Promise<AgentInfo>;
  save: (providerId: string, patch: AgentPatch) => Promise<AgentInfo>;
  put: (agent: AgentInfo) => void;
  remove: (providerId: string) => Promise<void>;
  changed: (e: Extract<AgentEvent, { type: "agent_changed" }>) => void;
  moved: (e: Extract<AgentEvent, { type: "agent_progress" }>) => void;
}

export const choiceKey = (providerId: string, chatId?: string) =>
  chatId ? `${providerId}@${chatId}` : providerId;

const byName = (a: AgentInfo, b: AgentInfo) => a.name.localeCompare(b.name);

async function refreshLists() {
  const b = await ipc.bootstrap();
  useChats.getState().setProviders(b.providers);
  useChats.getState().setModels(b.models);
}

export const useAgents = create<AgentsState>()((set, get) => ({
  loaded: false,
  agents: [],
  catalog: null,
  catalogError: null,
  progress: {},
  choices: {},

  load: async () => {
    if (!inTauri) {
      set({ loaded: true });
      return;
    }
    try {
      set({ loaded: true, agents: (await ipc.listAgents()).sort(byName) });
    } catch (e) {
      toast.error(errorMessage(e));
    }
  },

  loadCatalog: async (refresh = false) => {
    if (!inTauri) {
      set({ catalog: [] });
      return;
    }
    try {
      set({ catalog: await ipc.agentCatalog(refresh), catalogError: null });
    } catch (e) {
      set((s) => ({ catalog: s.catalog ?? [], catalogError: errorMessage(e) }));
    }
  },

  loadChoices: async (providerId, chatId) => {
    if (!inTauri) return;
    try {
      const chosen = await ipc.agentChoices(providerId, chatId);
      set((s) => ({ choices: { ...s.choices, [choiceKey(providerId, chatId)]: chosen } }));
    } catch {}
  },

  choose: async (providerId, option, value, chatId) => {
    const key = choiceKey(providerId, chatId);
    const before = get().choices[key];
    set((s) => ({ choices: { ...s.choices, [key]: { ...before, [option]: value } } }));
    if (!inTauri) return;
    try {
      const chosen = await ipc.chooseAgentOption(providerId, option, value, chatId);
      set((s) => ({ choices: { ...s.choices, [key]: chosen } }));
    } catch (e) {
      set((s) => ({ choices: { ...s.choices, [key]: before } }));
      toast.error(errorMessage(e));
    }
  },

  add: async (input) => {
    try {
      const agent = await ipc.addAgent(input);
      get().put(agent);
      set((s) => ({
        catalog:
          s.catalog?.map((l) => (l.id === agent.registryId ? { ...l, added: true } : l)) ?? null,
      }));
      await refreshLists();
      return agent;
    } finally {
      const id = input.registryId;
      if (id) set((s) => ({ progress: { ...s.progress, [id]: undefined } }));
    }
  },

  save: async (providerId, patch) => {
    const agent = await ipc.saveAgent(providerId, patch);
    get().put(agent);
    if (patch.name) await refreshLists();
    return agent;
  },

  put: (agent) =>
    set((s) => ({
      agents: [...s.agents.filter((a) => a.providerId !== agent.providerId), agent].sort(byName),
    })),

  remove: async (providerId) => {
    const gone = get().agents.find((a) => a.providerId === providerId);
    await ipc.deleteProvider(providerId);
    set((s) => ({
      agents: s.agents.filter((a) => a.providerId !== providerId),
      catalog:
        s.catalog?.map((l) => (l.id === gone?.registryId ? { ...l, added: false } : l)) ?? null,
    }));
    await refreshLists();
  },

  changed: (e) => {
    const before = get().agents.find((a) => a.providerId === e.agent.providerId);
    if (before && !before.unasked && e.agent.unasked)
      toast.warning(`${e.agent.name} acted without asking`, {
        description: "This agent decides itself when to ask. Its file changes can still be undone.",
        duration: 10_000,
      });
    get().put(e.agent);
    set((s) => ({
      choices: { ...s.choices, [choiceKey(e.agent.providerId, e.chatId)]: e.chosen },
    }));
  },

  moved: (e) =>
    set((s) => ({ progress: { ...s.progress, [e.id]: { text: e.text, percent: e.percent } } })),
}));

export function useAgent(providerId?: string): AgentInfo | undefined {
  return useAgents((s) =>
    providerId ? s.agents.find((a) => a.providerId === providerId) : undefined,
  );
}
