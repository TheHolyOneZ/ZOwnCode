import { listen } from "@tauri-apps/api/event";
import { toast } from "sonner";
import { create } from "zustand";
import { errorMessage, ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";
import type { PhoneChange, PhoneState } from "@/lib/types";

const SAY_EVERY = 10_000;

interface PhoneStore {
  state: PhoneState | null;
  change: (change: PhoneChange) => Promise<boolean>;
  renew: () => Promise<void>;
  test: () => Promise<boolean>;
}

const guarded = async <T>(work: Promise<T>): Promise<T | null> => {
  try {
    return await work;
  } catch (e) {
    toast.error(errorMessage(e));
    return null;
  }
};

export const usePhone = create<PhoneStore>()((set) => ({
  state: null,
  change: async (change) => {
    const state = await guarded(ipc.changePhone(change));
    if (state) set({ state });
    return !!state;
  },
  renew: async () => {
    const state = await guarded(ipc.newPhoneCode());
    if (state) set({ state });
  },
  test: async () => (await guarded(ipc.testPhone().then(() => true))) ?? false,
}));

let started = false;
let said = 0;

export async function startPhone() {
  if (started || !inTauri) return;
  started = true;
  const here = () => {
    if (!usePhone.getState().state?.on || Date.now() - said < SAY_EVERY) return;
    said = Date.now();
    void ipc.phoneHere().catch(() => {});
  };
  for (const name of ["pointermove", "pointerdown", "wheel", "keydown"])
    window.addEventListener(name, here, { passive: true, capture: true });
  await listen<PhoneState>("phone://changed", (e) => usePhone.setState({ state: e.payload }));
  usePhone.setState({ state: await ipc.phoneState().catch(() => null) });
}
