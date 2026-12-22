import { create } from "zustand";

interface SelectionState {
  on: boolean;
  chats: string[];
  projects: string[];
  anchor: string | null;
  order: string[];
  start: () => void;
  stop: () => void;
  setOrder: (order: string[]) => void;
  toggleChat: (id: string) => void;
  rangeTo: (id: string) => void;
  addChats: (ids: string[]) => void;
  toggleProject: (id: string) => void;
}

const flip = (list: string[], id: string) =>
  list.includes(id) ? list.filter((x) => x !== id) : [...list, id];

export const useSelection = create<SelectionState>((set, get) => ({
  on: false,
  chats: [],
  projects: [],
  anchor: null,
  order: [],
  start: () => set({ on: true }),
  stop: () => set({ on: false, chats: [], projects: [], anchor: null }),
  setOrder: (order) => {
    const prev = get().order;
    if (prev.length !== order.length || prev.some((id, i) => id !== order[i])) set({ order });
  },
  toggleChat: (id) => set((s) => ({ on: true, chats: flip(s.chats, id), anchor: id })),
  rangeTo: (id) => {
    const { anchor, order, chats } = get();
    const a = anchor ? order.indexOf(anchor) : -1;
    const b = order.indexOf(id);
    if (a < 0 || b < 0) {
      get().toggleChat(id);
      return;
    }
    const span = order.slice(Math.min(a, b), Math.max(a, b) + 1);
    set({ on: true, chats: [...new Set([...chats, ...span])] });
  },
  addChats: (ids) => set((s) => ({ on: true, chats: [...new Set([...s.chats, ...ids])] })),
  toggleProject: (id) => set((s) => ({ on: true, projects: flip(s.projects, id) })),
}));
