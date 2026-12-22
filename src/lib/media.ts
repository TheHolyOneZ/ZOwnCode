import { formatMoney } from "./format";
import type {
  MediaBase,
  MediaChoice,
  MediaKind,
  MediaModel,
  MediaRequest,
  MediaShape,
  Message,
  Part,
} from "./types";

export const WORD: Record<MediaKind, string> = { image: "image", video: "video" };
export const A_WORD: Record<MediaKind, string> = { image: "an image", video: "a video" };

export type MediaPart = Extract<Part, { type: "media" }>;
export type OrderPart = Extract<Part, { type: "create" }>;

export const orderOf = (m: Message | undefined): OrderPart | undefined =>
  m?.parts.find((p) => p.type === "create");

export const orderIn = (m: Message | undefined) => orderOf(m)?.request;

export interface MadeHere extends MediaPart {
  messageId: string;
  asked: string;
}

export const wordsOf = (m: Message | undefined): string =>
  (m?.parts ?? [])
    .map((p) => (p.type === "text" ? p.text : ""))
    .filter(Boolean)
    .join("\n");

export function madeIn(messages: Message[] | undefined): MadeHere[] {
  const out: MadeHere[] = [];
  let asked = "";
  for (const m of messages ?? []) {
    if (m.role === "user") asked = wordsOf(m);
    else
      for (const p of m.parts) if (p.type === "media") out.push({ ...p, messageId: m.id, asked });
  }
  return out;
}

export function baseIn(made: MadeHere[], base: MediaBase | undefined): MadeHere | undefined {
  if (base === "fresh") return undefined;
  if (typeof base === "object") return made.findLast((x) => x.file === base.file);
  return made[made.length - 1];
}

const LENGTHS = [2, 3, 5, 8, 10, 15];

export function lengths(model: MediaModel | undefined): number[] {
  const range = model?.seconds;
  return range ? LENGTHS.filter((n) => n >= range[0] && n <= range[1]) : [];
}

export function costLine(model: MediaModel, seconds?: number): string {
  if (model.local) return "Free, runs here";
  if (model.price === undefined)
    return model.modelId === "chatgpt" ? "Uses your ChatGPT plan" : "Billed by your provider";
  const cost = model.kind === "video" ? model.price * (seconds ?? 5) : model.price;
  return `About ${formatMoney(cost)}`;
}

export const sameMedia = (
  m: Pick<MediaRequest, "providerId" | "modelId">,
  r: Pick<MediaRequest, "providerId" | "modelId"> | undefined,
) => !!r && m.providerId === r.providerId && m.modelId === r.modelId;

function fitted(model: MediaModel, shape: MediaShape, seconds?: number): MediaRequest {
  const all = lengths(model);
  const near = all.reduce(
    (a, b) => (Math.abs(b - (seconds ?? 5)) < Math.abs(a - (seconds ?? 5)) ? b : a),
    all[0],
  );
  return {
    kind: model.kind,
    providerId: model.providerId,
    modelId: model.modelId,
    shape: model.kind === "video" && shape === "square" ? "wide" : shape,
    seconds: near,
  };
}

export function requestFor(
  kind: MediaKind,
  models: MediaModel[],
  choice: MediaChoice | undefined,
  fromPicture: boolean,
): MediaRequest | null {
  const usable = models.filter((m) => m.kind === kind && (m.edits || !fromPicture));
  const usual = choice?.[kind];
  const last = [fromPicture ? choice?.[slotFor(kind, true)] : undefined, usual].filter(
    (r) => r !== undefined,
  );
  const model =
    last.map((r) => usable.find((m) => sameMedia(m, r))).find((m) => m !== undefined) ?? usable[0];
  return model ? fitted(model, last[0]?.shape ?? "square", last[0]?.seconds) : null;
}

export const slotFor = (kind: MediaKind, fromPicture: boolean): keyof MediaChoice =>
  kind === "image" && fromPicture ? "edit" : kind;

export const withModel = (r: MediaRequest, model: MediaModel): MediaRequest =>
  fitted(model, r.shape, r.seconds);

const TYPES: Record<string, string> = {
  png: "image/png",
  jpg: "image/jpeg",
  webp: "image/webp",
  gif: "image/gif",
  mp4: "video/mp4",
  webm: "video/webm",
};

export const mediaType = (file: string) => TYPES[file.split(".").pop() ?? ""] ?? "image/png";
