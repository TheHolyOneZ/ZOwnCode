import { describe, expect, it } from "vitest";
import { baseIn, costLine, lengths, madeIn, mediaType, requestFor, withModel } from "./media";
import type { MediaModel, Message, Part } from "./types";

const model = (patch: Partial<MediaModel>): MediaModel => ({
  providerId: "studio",
  modelId: "sd-turbo",
  name: "SD Turbo",
  kind: "image",
  source: "This computer",
  local: true,
  edits: false,
  ...patch,
});
const sd = model({});
const banana = model({
  providerId: "gemini",
  modelId: "nb",
  local: false,
  edits: true,
  price: 0.0336,
});
const omni = model({
  providerId: "gemini",
  modelId: "omni",
  kind: "video",
  local: false,
  edits: true,
  price: 0.07,
  seconds: [3, 15],
});
const wan = model({ modelId: "wan", kind: "video", edits: true, seconds: [1, 5] });

describe("media requests", () => {
  it("remembers the last model, and leaves it when it can't start from a picture", () => {
    const last = {
      image: {
        kind: "image" as const,
        providerId: "studio",
        modelId: "sd-turbo",
        shape: "wide" as const,
      },
    };
    expect(requestFor("image", [banana, sd], last, false)).toMatchObject({
      modelId: "sd-turbo",
      shape: "wide",
    });
    expect(requestFor("image", [banana, sd], last, true)?.modelId).toBe("nb");
    expect(requestFor("image", [sd], last, true)).toBeNull();
    const both = { ...last, edit: { ...last.image, providerId: "gemini", modelId: "nb" } };
    expect(requestFor("image", [banana, sd], both, false)?.modelId).toBe("sd-turbo");
    expect(requestFor("image", [sd, banana], both, true)?.modelId).toBe("nb");
    expect(requestFor("video", [sd], undefined, false)).toBeNull();
  });

  it("keeps lengths and shapes a video model can do", () => {
    const r = requestFor("video", [omni], undefined, false);
    expect(r).toMatchObject({ shape: "wide", seconds: 5 });
    expect(lengths(omni)).toEqual([3, 5, 8, 10, 15]);
    expect(r && withModel({ ...r, seconds: 15 }, wan).seconds).toBe(5);
  });

  it("says what it costs", () => {
    expect(costLine(banana)).toBe("About $0.03");
    expect(costLine(omni, 10)).toBe("About $0.70");
    expect(costLine(sd)).toBe("Free, runs here");
    expect(mediaType("a-boat.b.webm")).toBe("video/webm");
  });
});

describe("what a follow-up continues from", () => {
  const said = (role: "user" | "assistant", part: Part): Message => ({
    id: `${role}-${JSON.stringify(part).length}`,
    chatId: "c",
    role,
    parts: [part],
    createdAt: 0,
  });
  const image = (file: string): Part => ({
    type: "media",
    kind: "image",
    file,
    shape: "wide",
    prompt: `prompt of ${file}`,
    how: "new",
  });
  const made = madeIn([
    said("user", { type: "text", text: "a boat" }),
    said("assistant", image("a.png")),
    said("user", { type: "text", text: "at night" }),
    said("assistant", image("b.png")),
  ]);

  it("pairs every result with the words that asked for it", () => {
    expect(made.map((m) => [m.asked, m.file])).toEqual([
      ["a boat", "a.png"],
      ["at night", "b.png"],
    ]);
  });

  it("takes the latest one unless told otherwise", () => {
    expect(baseIn(made, undefined)?.file).toBe("b.png");
    expect(baseIn(made, { file: "a.png" })?.file).toBe("a.png");
    expect(baseIn(made, "fresh")).toBeUndefined();
    expect(baseIn(made, { file: "gone.png" })).toBeUndefined();
    expect(baseIn([], undefined)).toBeUndefined();
  });
});
