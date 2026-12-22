import { toast } from "sonner";
import { errorMessage, ipc } from "@/lib/ipc";
import { inTauri } from "@/lib/platform";

export async function pickImage(title: string): Promise<string | null> {
  if (!inTauri) return null;
  try {
    const a = await ipc.pickImage(title);
    if (!a) return null;
    if (a.kind === "image") return `data:${a.mediaType};base64,${a.data}`;
    if (a.kind === "skipped") toast.error(`${a.name}: ${a.reason}`);
    return null;
  } catch (e) {
    toast.error(errorMessage(e));
    return null;
  }
}

function load(src: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error("That image couldn't be opened."));
    img.src = src;
  });
}

export async function toIcon(src: string): Promise<string> {
  const img = await load(src);
  const side = Math.min(img.naturalWidth, img.naturalHeight);
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 128;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("Couldn't prepare the image.");
  ctx.imageSmoothingQuality = "high";
  ctx.drawImage(
    img,
    (img.naturalWidth - side) / 2,
    (img.naturalHeight - side) / 2,
    side,
    side,
    0,
    0,
    128,
    128,
  );
  const webp = canvas.toDataURL("image/webp", 0.92);
  return webp.startsWith("data:image/webp") ? webp : canvas.toDataURL("image/png");
}

export async function toCover(src: string): Promise<string> {
  const img = await load(src);
  const scale = Math.min(1, 1800 / img.naturalWidth, 1000 / img.naturalHeight);
  const canvas = document.createElement("canvas");
  canvas.width = Math.round(img.naturalWidth * scale);
  canvas.height = Math.round(img.naturalHeight * scale);
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("Couldn't prepare the image.");
  ctx.imageSmoothingQuality = "high";
  ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
  return canvas.toDataURL("image/jpeg", 0.86);
}
