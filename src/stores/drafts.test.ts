import { beforeEach, describe, expect, it } from "vitest";
import { useDrafts } from "./drafts";

const plain = (text: string) => ({ text, images: [], files: [] });
const texts = (id: string) => (useDrafts.getState().queue[id] ?? []).map((q) => q.text);

describe("drafts", () => {
  beforeEach(() => useDrafts.setState({ text: {}, queue: {}, held: {} }));

  it("keeps a text per chat and drops empty ones", () => {
    const { setText } = useDrafts.getState();
    setText("a", "hello");
    setText("b", "there");
    setText("a", "");
    expect(useDrafts.getState().text).toEqual({ b: "there" });
  });

  it("hands out messages in order, or the one asked for", () => {
    const { add, take } = useDrafts.getState();
    for (const t of ["one", "two", "three"]) add("a", plain(t));
    const second = useDrafts.getState().queue.a[1].id;
    expect(take("a", second)?.text).toBe("two");
    expect(take("a")?.text).toBe("one");
    expect(take("a")?.text).toBe("three");
    expect(take("a")).toBeUndefined();
    expect(useDrafts.getState().queue).toEqual({});
  });

  it("moves one to the front and puts a failed one back there", () => {
    const { add, first, take, putBack } = useDrafts.getState();
    for (const t of ["one", "two", "three"]) add("a", plain(t));
    first("a", useDrafts.getState().queue.a[2].id);
    expect(texts("a")).toEqual(["three", "one", "two"]);
    const item = take("a");
    if (item) putBack("a", item);
    expect(texts("a")).toEqual(["three", "one", "two"]);
  });

  it("holds only chats that have something waiting, and lets go when it is empty", () => {
    const { add, hold, take, forget } = useDrafts.getState();
    hold("a", true);
    expect(useDrafts.getState().held).toEqual({});
    add("a", plain("one"));
    hold("a", true);
    expect(useDrafts.getState().held).toEqual({ a: true });
    take("a");
    expect(useDrafts.getState().held).toEqual({});
    add("b", plain("two"));
    forget(["b"]);
    expect(texts("b")).toEqual([]);
  });

  it("remembers which message should wait until everything is done", () => {
    const { add, setLate } = useDrafts.getState();
    const one = add("a", plain("one"));
    add("a", plain("two"));
    setLate("a", one.id, true);
    expect(useDrafts.getState().queue.a.map((q) => !!q.late)).toEqual([true, false]);
    setLate("a", one.id, false);
    expect(useDrafts.getState().queue.a.some((q) => q.late)).toBe(false);
  });
});
