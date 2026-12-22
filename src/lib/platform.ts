import { isTauri } from "@tauri-apps/api/core";

export const inTauri = isTauri();

export const isMac = typeof navigator !== "undefined" && /Mac/i.test(navigator.platform);

export const modKey = isMac ? "⌘" : "Ctrl";
