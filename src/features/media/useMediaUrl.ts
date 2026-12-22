import { useEffect, useState } from "react";
import { errorMessage, ipc } from "@/lib/ipc";
import { mediaType } from "@/lib/media";

interface Held {
  users: number;
  blob: Promise<Blob>;
  url: Promise<string>;
  timer?: ReturnType<typeof setTimeout>;
}

const KEEP_MS = 45_000;
const held = new Map<string, Held>();

function hold(file: string): Held {
  const have = held.get(file);
  if (have) {
    clearTimeout(have.timer);
    have.users += 1;
    return have;
  }
  const blob = ipc.mediaRead(file).then((data) => new Blob([data], { type: mediaType(file) }));
  const fresh: Held = { users: 1, blob, url: blob.then((b) => URL.createObjectURL(b)) };
  held.set(file, fresh);
  return fresh;
}

function release(file: string, h: Held) {
  h.users -= 1;
  if (h.users > 0) return;
  h.timer = setTimeout(() => {
    if (h.users > 0) return;
    if (held.get(file) === h) held.delete(file);
    h.url.then((u) => URL.revokeObjectURL(u)).catch(() => {});
  }, KEEP_MS);
}

export async function mediaBlob(file: string): Promise<Blob> {
  const h = hold(file);
  try {
    return await h.blob;
  } finally {
    release(file, h);
  }
}

export function useMediaUrl(file: string) {
  const [state, setState] = useState<{ url?: string; error?: string }>({});
  useEffect(() => {
    let live = true;
    const h = hold(file);
    h.url
      .then((url) => live && setState({ url }))
      .catch((e) => {
        if (held.get(file) === h) held.delete(file);
        if (live) setState({ error: errorMessage(e) });
      });
    return () => {
      live = false;
      release(file, h);
    };
  }, [file]);
  return state;
}
