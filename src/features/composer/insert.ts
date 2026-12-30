import { IS_PANEL } from "@/lib/windows";
import { home, sendTo } from "@/stores/windows";

export function requestInsert(text: string) {
  if (IS_PANEL) return sendTo(home(), { do: "insert", text });
  window.dispatchEvent(new CustomEvent("zown:insert", { detail: text }));
}

export function requestMention(path: string) {
  window.dispatchEvent(new CustomEvent("zown:mention", { detail: path }));
}
