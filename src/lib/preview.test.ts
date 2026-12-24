import { expect, it } from "vitest";
import { isPage, readMessage, whereTo } from "./preview";

const own = "http://127.0.0.1:4100";

it("only follows addresses on this computer", () => {
  expect(whereTo("/about.html", own)).toBe(`${own}/about.html`);
  expect(whereTo("shop/index.html", own)).toBe(`${own}/shop/index.html`);
  expect(whereTo("localhost:5173", own)).toBe("http://localhost:5173/");
  expect(whereTo("http://127.0.0.1:8080/x?y=1", own)).toBe("http://127.0.0.1:8080/x?y=1");
  expect(whereTo("https://example.com", own)).toBeNull();
  expect(whereTo("example.com/a", own)).toBeNull();
  expect(whereTo("http://localhost.example.com", own)).toBeNull();
  expect(whereTo("javascript:alert(1)", own)).toBeNull();
  expect(whereTo("  ", own)).toBeNull();
});

it("takes only what it knows from a page", () => {
  expect(readMessage({ zown: { kind: "at", path: "/a" } })).toEqual({ kind: "at", path: "/a" });
  expect(readMessage({ zown: { kind: "log", level: "debug", text: "x" } })).toEqual({
    kind: "log",
    level: "log",
    text: "x",
  });
  expect(readMessage({ zown: { kind: "open", url: "file:///etc/passwd" } })).toBeNull();
  expect(readMessage({ zown: { kind: "open", url: "javascript:1" } })).toBeNull();
  expect(readMessage({ zown: { kind: "log", text: {} } })).toBeNull();
  expect(readMessage("hello")).toBeNull();
  expect(readMessage(null)).toBeNull();
});

it("knows a page by its name", () => {
  expect([isPage("a.html"), isPage("A.HTM"), isPage("a.html.erb")]).toEqual([true, true, false]);
});
