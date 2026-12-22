import { useMemo } from "react";
import { create } from "zustand";
import { ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type {
  AccountStatus,
  FoundLogin,
  PlanAccount,
  PlanKind,
  PlanUsage,
  UsageWindow,
} from "@/lib/types";
import { useChats } from "./chats";

export const PLAN_INFO: Record<
  PlanKind,
  { account: string; tiers: string; tool: string; installUrl: string; command: string }
> = {
  claude_code: {
    account: "Claude",
    tiers: "Claude Pro or Max",
    tool: "Claude Code",
    installUrl: "https://claude.com/claude-code",
    command: "claude auth login",
  },
  codex: {
    account: "ChatGPT",
    tiers: "ChatGPT Plus or Pro",
    tool: "Codex",
    installUrl: "https://developers.openai.com/codex/cli",
    command: "codex login",
  },
};

interface PlanState {
  accounts: PlanAccount[];
  found: FoundLogin[];
  loaded: boolean;
  busy: string | null;
  load: () => Promise<void>;
  refreshUsage: (id?: string) => Promise<void>;
  connect: (id: string) => Promise<number>;
  add: (kind: PlanKind) => Promise<PlanAccount>;
  look: () => Promise<void>;
  adopt: (login: FoundLogin) => Promise<PlanAccount>;
  signIn: (id: string) => Promise<PlanAccount>;
  cancel: () => void;
  remove: (id: string) => Promise<void>;
  rename: (id: string, name: string) => Promise<void>;
  pin: (id: string) => Promise<PlanAccount>;
  rebind: (id: string) => Promise<PlanAccount>;
  updateTool: () => Promise<PlanAccount[]>;
  setUsage: (id: string, usage: PlanUsage) => void;
}

async function syncModels() {
  const b = await ipc.bootstrap();
  const chats = useChats.getState();
  chats.setProviders(b.providers);
  chats.setModels(b.models);
  return b.models;
}

const put = (list: PlanAccount[], next: PlanAccount) =>
  list.some((a) => a.id === next.id)
    ? list.map((a) => (a.id === next.id ? next : a))
    : [...list, next];

export const newAccountKey = (kind: PlanKind) => `new:${kind}`;
export const UPDATING = "update";

export const usePlan = create<PlanState>()((set, get) => ({
  accounts: [],
  found: [],
  loaded: false,
  busy: null,

  load: async () => {
    if (!inTauri) {
      set({ loaded: true });
      return;
    }
    const accounts = await ipc.planAccounts();
    set({ accounts, loaded: true });
    await get().look();
  },

  look: async () => {
    if (!inTauri) return;
    const found = await ipc.planFound().catch(() => []);
    set({ found });
  },

  adopt: async (login) => {
    const account = await ipc.planAdopt(login.kind, login.path, login.name);
    set((s) => ({
      accounts: put(s.accounts, account),
      found: s.found.filter((f) => f.path !== login.path),
    }));
    await syncModels();
    return account;
  },

  refreshUsage: async (id) => {
    if (!inTauri) return;
    const targets = get().accounts.filter(
      (a) => a.status.connected && a.status.signedIn && !a.mismatch && (!id || a.id === id),
    );
    await Promise.all(
      targets.map(async (a) => {
        const usage = await ipc.planUsage(a.id).catch(() => null);
        if (usage) get().setUsage(a.id, usage);
      }),
    );
  },

  connect: async (id) => {
    const account = await ipc.planConnect(id);
    set((s) => ({ accounts: put(s.accounts, account) }));
    const models = await syncModels();
    return models.filter((m) => m.providerId === id).length;
  },

  add: async (kind) => {
    set({ busy: newAccountKey(kind) });
    try {
      const account = await ipc.planAdd(kind);
      set((s) => ({ accounts: put(s.accounts, account) }));
      await syncModels();
      return account;
    } finally {
      set({ busy: null });
    }
  },

  signIn: async (id) => {
    set({ busy: id });
    try {
      const account = await ipc.planLogin(id);
      set((s) => ({ accounts: put(s.accounts, account) }));
      if (account.status.connected) await syncModels();
      return account;
    } finally {
      set({ busy: null });
    }
  },

  cancel: () => {
    void ipc.planCancelLogin();
  },

  remove: async (id) => {
    await ipc.planRemove(id);
    await syncModels();
    await get().load();
  },

  rename: async (id, name) => {
    await ipc.planRename(id, name);
    set((s) => ({
      accounts: s.accounts.map((a) => (a.id === id ? { ...a, name: name.trim() } : a)),
    }));
    await syncModels();
  },

  pin: async (id) => {
    set({ busy: id });
    try {
      const account = await ipc.planPin(id);
      set((s) => ({ accounts: put(s.accounts, account) }));
      await syncModels();
      return account;
    } finally {
      set({ busy: null });
    }
  },

  rebind: async (id) => {
    const account = await ipc.planRebind(id);
    set((s) => ({ accounts: put(s.accounts, account) }));
    await syncModels();
    return account;
  },

  updateTool: async () => {
    set({ busy: UPDATING });
    try {
      const accounts = await ipc.planUpdateTool();
      set({ accounts });
      await syncModels();
      return accounts;
    } finally {
      set({ busy: null });
    }
  },

  setUsage: (id, usage) =>
    set((s) => ({
      accounts: s.accounts.map((a) => (a.id === id ? { ...a, status: { ...a.status, usage } } : a)),
    })),
}));

export interface ReadyLogin {
  key: string;
  kind: PlanKind;
  name: string;
  email?: string;
  plan?: string;
  folder?: string;
  revives?: string;
  primary: boolean;
  use: () => Promise<unknown>;
}

export function useReadyLogins(): ReadyLogin[] {
  const accounts = usePlan((s) => s.accounts);
  const found = usePlan((s) => s.found);
  return useMemo(
    () => [
      ...accounts
        .filter((a) => a.primary && a.status.signedIn && !a.status.connected)
        .map((a) => ({
          key: a.id,
          kind: a.kind,
          name: a.name,
          email: a.status.email,
          plan: a.status.plan,
          primary: true,
          use: () => usePlan.getState().connect(a.id),
        })),
      ...found.map((f) => ({
        key: f.path,
        kind: f.kind,
        name: f.name,
        email: f.email,
        plan: f.plan,
        folder: f.folder,
        revives: f.revives,
        primary: false,
        use: () => usePlan.getState().adopt(f),
      })),
    ],
    [accounts, found],
  );
}

export function planName(kind: PlanKind, status: Pick<AccountStatus, "plan"> | undefined): string {
  const { account } = PLAN_INFO[kind];
  if (!status?.plan) return kind === "codex" ? "ChatGPT plan" : `${account} plan`;
  const words = status.plan.replace(/[_-]+/g, " ").trim().split(" ");
  return `${account} ${words.map((w) => w.charAt(0).toUpperCase() + w.slice(1)).join(" ")}`;
}

export function tightest(usage: PlanUsage | undefined): UsageWindow | undefined {
  return usage?.windows.reduce<UsageWindow | undefined>(
    (top, w) => (!top || w.used > top.used ? w : top),
    undefined,
  );
}

export const usageBlocked = (usage: PlanUsage | undefined) =>
  !!usage && (usage.status === "rejected" || usage.windows.some((w) => w.used >= 1));

export function checkedLabel(usage: PlanUsage | undefined, now = Date.now()): string | null {
  if (!usage?.checkedAt) return null;
  const mins = Math.round((now - usage.checkedAt) / 60_000);
  if (mins < 1) return "Checked just now";
  if (mins < 60) return `Checked ${mins} min ago`;
  const hours = Math.round(mins / 60);
  return hours < 24 ? `Checked ${hours} h ago` : "Checked over a day ago";
}

export function usePlanAccount(id: string | undefined): PlanAccount | undefined {
  return usePlan((s) => (id ? s.accounts.find((a) => a.id === id) : undefined));
}
