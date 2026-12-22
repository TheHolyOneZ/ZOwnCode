import { describe, expect, it } from "vitest";
import { insertMention, insertSlash, mentionAt, slashAt } from "./Mentions";

describe("mentions", () => {
  it("finds an @query right before the caret", () => {
    expect(mentionAt("look at @src/ma", 15)).toEqual({ query: "src/ma", start: 8, end: 15 });
    expect(mentionAt("@", 1)).toEqual({ query: "", start: 0, end: 1 });
  });

  it("ignores emails and finished mentions", () => {
    expect(mentionAt("mail me@example.com", 19)).toBeNull();
    expect(mentionAt("see @a.ts now", 13)).toBeNull();
  });

  it("replaces the query with the picked path", () => {
    const text = "fix @gre please";
    const q = mentionAt(text, 8);
    expect(q).not.toBeNull();
    if (!q) return;
    const next = insertMention(text, q, "src/greet.py");
    expect(next.text).toBe("fix @src/greet.py please");
    expect(next.caret).toBe("fix @src/greet.py ".length);
  });

  it("finds /skill only in the first word", () => {
    expect(slashAt("/pd", 3)).toEqual({ query: "pd", start: 0, end: 3 });
    expect(slashAt("/pdf merge these", 16)).toBeNull();
    expect(slashAt("use /pdf", 8)).toBeNull();
    expect(insertSlash("/pd merge a.pdf", "pdf")).toEqual({ text: "/pdf merge a.pdf", caret: 5 });
    expect(insertSlash("/", "pdf")).toEqual({ text: "/pdf ", caret: 5 });
  });
});
