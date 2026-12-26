import { useEffect, useState } from "react";
import { ipc } from "@/lib/ipc";

const MOST = 40;
const known = new Map<string, string>();

export type Picture = { mediaType: string; data?: string; cut?: boolean };

export function usePicture(messageId: string, index: number, image: Picture): string | undefined {
  const key = `${messageId}/${index}`;
  const [src, setSrc] = useState(() => known.get(key));
  const wanted = !!image.cut && !src;
  useEffect(() => {
    if (!wanted) return;
    let gone = false;
    ipc
      .messagePicture(messageId, index)
      .then((data) => {
        known.set(key, data);
        if (known.size > MOST) known.delete(known.keys().next().value as string);
        if (!gone) setSrc(data);
      })
      .catch(() => {});
    return () => {
      gone = true;
    };
  }, [wanted, key, messageId, index]);
  return image.data ? `data:${image.mediaType};base64,${image.data}` : src;
}
