import { describe, expect, it } from "vitest";
import { cellsIn, filesIn, folderFrom } from "./terminal";

const names = (line: string) => filesIn(line).map((f) => f.text);

describe("terminal output", () => {
  it("finds files in compiler messages, not web addresses", () => {
    expect(names("  --> src-tauri/src/lib.rs:42:9")).toEqual(["src-tauri/src/lib.rs:42:9"]);
    expect(names("src/app/App.tsx(12,3): error")).toEqual(["src/app/App.tsx"]);
    expect(names("see https://example.com/a/b.html for more")).toEqual([]);
    expect(names("just some words, 1.2.3 and more")).toEqual([]);
    const [f] = filesIn("error in ./main.go.");
    expect(f).toEqual({ text: "./main.go", at: 9 });
  });
  it("reads the folder a shell reports", () => {
    expect(folderFrom("file://box/home/me/My%20Code")).toBe("/home/me/My Code");
    expect(folderFrom("file:///C:/Users/me")).toBe("C:\\Users\\me");
    expect(folderFrom("nonsense")).toBeNull();
  });
  it("guesses how much fits", () => {
    expect(cellsIn(780, 400, 13, 1.25)).toEqual({ cols: 100, rows: 22 });
    expect(cellsIn(0, 0, 13, 1.25)).toEqual({ cols: 20, rows: 5 });
  });
});
