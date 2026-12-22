import { describe, expect, it } from "vitest";
import { freeName, nameFor, parseHeaders, readSnippet } from "./mcpServers";

describe("readSnippet", () => {
  it("reads the usual JSON of a local server", () => {
    const text = `{"mcpServers": {"files": {"command": "npx", "args": ["-y", "server", "/my files"], "env": {"A": "1"}}}}`;
    expect(readSnippet(text)).toEqual([
      { name: "files", where: 'npx -y server "/my files"', env: { A: "1" }, headers: {} },
    ]);
  });

  it("reads remote servers and several at once", () => {
    const text = `{"servers": {"a": {"type": "http", "url": "https://a.dev/mcp", "headers": {"X-Key": "k"}}, "b": {"command": ["uvx", "b"]}}}`;
    expect(readSnippet(text).map((s) => [s.name, s.where, s.headers])).toEqual([
      ["a", "https://a.dev/mcp", { "X-Key": "k" }],
      ["b", "uvx b", {}],
    ]);
  });

  it("reads a piece without the outer braces and a bare entry", () => {
    expect(readSnippet(`"x": {"command": "x-server"},`)[0]).toMatchObject({
      name: "x",
      where: "x-server",
    });
    expect(readSnippet(`{"url": "https://a.dev/mcp"}`)[0].where).toBe("https://a.dev/mcp");
  });

  it("reads an add command", () => {
    expect(
      readSnippet(`claude mcp add --transport http linear https://mcp.linear.app/mcp -s user`)[0],
    ).toMatchObject({ name: "linear" });
    expect(
      readSnippet(
        `claude mcp add --transport http --header "Authorization: Bearer t" gh https://x.dev/mcp`,
      ),
    ).toEqual([
      { name: "gh", where: "https://x.dev/mcp", env: {}, headers: { Authorization: "Bearer t" } },
    ]);
    expect(readSnippet(`codex mcp add db -e URL=pg://x -- npx -y db --port 1`)).toEqual([
      { name: "db", where: "npx -y db --port 1", env: { URL: "pg://x" }, headers: {} },
    ]);
  });

  it("leaves plain commands and addresses alone", () => {
    expect(readSnippet("npx -y server")).toEqual([]);
    expect(readSnippet("https://a.dev/mcp")).toEqual([]);
    expect(readSnippet("{broken")).toEqual([]);
  });
});

it("suggests a name from an address", () => {
  expect(nameFor("https://mcp.linear.app/mcp")).toBe("Linear");
  expect(nameFor("http://localhost:3000/mcp")).toBe("Local server");
  expect(nameFor("http://127.0.0.1:8792/mcp")).toBe("Local server");
  expect(nameFor("https://")).toBe("");
});

it("suggests a name from a command", () => {
  expect(nameFor("npx -y @modelcontextprotocol/server-github")).toBe("Github");
  expect(nameFor("npx @playwright/mcp@latest")).toBe("Playwright");
  expect(nameFor("uvx mcp-server-fetch")).toBe("Fetch");
  expect(nameFor('python "/home/a b/notes_server.py"')).toBe("Notes");
});

it("keeps names apart", () => {
  expect(freeName("Linear", ["linear", "Linear 2"])).toBe("Linear 3");
  expect(freeName("Linear", [])).toBe("Linear");
});

it("reads header lines", () => {
  expect(parseHeaders("X-Team: blue\nnope\nX-Url: https://a.dev")).toEqual({
    "X-Team": "blue",
    "X-Url": "https://a.dev",
  });
});
