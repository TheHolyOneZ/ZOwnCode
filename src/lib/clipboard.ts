import { toast } from "sonner";

export async function copyText(text: string) {
  try {
    const { writeText } = await import("@tauri-apps/plugin-clipboard-manager");
    await writeText(text);
  } catch {
    await navigator.clipboard.writeText(text);
  }
}

export function copy(text: string, done = "Copied") {
  copyText(text)
    .then(() => toast.success(done))
    .catch(() => toast.error("Couldn't copy to the clipboard."));
}
