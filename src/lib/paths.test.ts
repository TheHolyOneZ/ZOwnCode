import { describe, expect, it } from "vitest";
import {
  between,
  isInside,
  join,
  looksLikeFile,
  moved,
  nameOf,
  parentOf,
  shortened,
  stripLine,
  within,
} from "./paths";

describe("paths", () => {
  it("walks up to the top and stops there", () => {
    expect(parentOf("/home/me/a.txt")).toBe("/home/me");
    expect(parentOf("/home")).toBe("/");
    expect(parentOf("/")).toBeNull();
    expect(parentOf("C:\\code\\a.txt")).toBe("C:\\code");
    expect(parentOf("C:\\code")).toBe("C:\\");
    expect(join("/", "etc")).toBe("/etc");
    expect(join("C:\\code", "a.txt")).toBe("C:\\code\\a.txt");
    expect(nameOf("/a/b/")).toBe("b");
  });

  it("tells inside from a similar name", () => {
    expect(isInside("/app/src", "/app")).toBe(true);
    expect(isInside("/app-two/src", "/app")).toBe(false);
    expect(isInside("/etc", "/")).toBe(true);
    expect(within("/app/src/a.ts", "/app")).toBe("src/a.ts");
    expect(within("/else/a.ts", "/app")).toBe("/else/a.ts");
    expect(between("/app/src/lib/a.ts", "/app")).toEqual(["/app/src", "/app/src/lib"]);
    expect(between("/app/a.ts", "/app")).toEqual([]);
    expect(moved("/app/src/a.ts", "/app/src", "/app/lib")).toBe("/app/lib/a.ts");
    expect(moved("/app/srcs/a.ts", "/app/src", "/app/lib")).toBe("/app/srcs/a.ts");
  });

  it("shortens the home folder", () => {
    expect(shortened("/home/me/notes", "/home/me")).toBe("~/notes");
    expect(shortened("/home/me", "/home/me")).toBe("~");
    expect(shortened("/etc", "/home/me")).toBe("/etc");
  });

  it("reads the line behind a path", () => {
    expect(stripLine("src/a.ts:12")).toEqual({ path: "src/a.ts", line: 12 });
    expect(stripLine("src/a.ts:12:4")).toEqual({ path: "src/a.ts", line: 12 });
    expect(stripLine("src/a.ts#L7-L9")).toEqual({ path: "src/a.ts", line: 7 });
    expect(stripLine("src/a.ts")).toEqual({ path: "src/a.ts" });
  });

  it("knows a file name from other code", () => {
    for (const yes of [
      "issue.txt",
      "src/main.rs:42",
      "/tmp/notes/plan",
      "~/x/y.md",
      ".gitignore",
      "Dockerfile",
      "src/features/My File.tsx",
    ])
      expect(looksLikeFile(yes), yes).toBe(true);
    for (const no of [
      "npm run build",
      "useState",
      "foo()",
      "a.b = 1",
      "list.length",
      "https://x.dev/a.html",
      "origin/main",
      "src/",
      "--flag",
      "git commit -m x.txt",
      "1.2.3",
    ])
      expect(looksLikeFile(no), no).toBe(false);
  });
});
