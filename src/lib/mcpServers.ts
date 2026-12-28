export interface ServerDraft {
  name: string;
  where: string;
  env: Record<string, string>;
  headers: Record<string, string>;
}

const quote = (word: string) =>
  word && !/[\s"'\\]/.test(word) ? word : `"${word.replace(/"/g, '\\"')}"`;

const strings = (v: unknown): Record<string, string> =>
  v && typeof v === "object" && !Array.isArray(v)
    ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, String(x)]))
    : {};

export const isAddress = (text: string) => /^https?:\/\//i.test(text.trim());

const isRecord = (v: unknown): v is Record<string, unknown> =>
  !!v && typeof v === "object" && !Array.isArray(v);

function fromEntry(name: string, entry: unknown): ServerDraft | null {
  if (!isRecord(entry)) return null;
  const url = entry.url ?? entry.serverUrl ?? entry.httpUrl;
  if (typeof url === "string")
    return { name, where: url, env: {}, headers: strings(entry.headers ?? entry.http_headers) };
  const command = entry.command;
  const words = Array.isArray(command)
    ? command.map(String)
    : typeof command === "string"
      ? [command]
      : [];
  if (!words.length || !words[0]) return null;
  if (Array.isArray(entry.args)) words.push(...entry.args.map(String));
  return {
    name,
    where: words.length === 1 ? words[0] : words.map(quote).join(" "),
    env: strings(entry.env ?? entry.environment),
    headers: {},
  };
}

function fromJson(text: string): ServerDraft[] {
  let value: unknown;
  for (const attempt of [text, `{${text.replace(/,\s*$/, "")}}`]) {
    try {
      value = JSON.parse(attempt);
      break;
    } catch {
      value = undefined;
    }
  }
  if (!isRecord(value)) return [];
  const nested = isRecord(value.mcp) ? (value.mcp.servers ?? value.mcp) : undefined;
  const list = value.mcpServers ?? value.servers ?? nested ?? value;
  const single = fromEntry("", list);
  if (single) return [single];
  if (!isRecord(list)) return [];
  return Object.entries(list).flatMap(([name, entry]) => fromEntry(name, entry) ?? []);
}

function words(line: string): string[] {
  return [...line.matchAll(/"((?:\\.|[^"\\])*)"|'([^']*)'|(\S+)/g)].map(
    (m) => m[1]?.replace(/\\(.)/g, "$1") ?? m[2] ?? m[3],
  );
}

function fromCommandLine(text: string): ServerDraft[] {
  const all = words(text.replace(/\\\r?\n/g, " "));
  if (all[1] !== "mcp" || all[2] !== "add") return [];
  const env: Record<string, string> = {};
  const headers: Record<string, string> = {};
  const rest: string[] = [];
  for (let i = 3; i < all.length; i++) {
    const w = all[i];
    if (w === "--") {
      rest.push(...all.slice(i + 1));
      break;
    }
    if (rest.length > 1) rest.push(w);
    else if (w === "-e" || w === "--env") {
      const pair = all[++i] ?? "";
      const at = pair.indexOf("=");
      if (at > 0) env[pair.slice(0, at)] = pair.slice(at + 1);
    } else if (w === "-H" || w === "--header") {
      const pair = all[++i] ?? "";
      const at = pair.indexOf(":");
      if (at > 0) headers[pair.slice(0, at).trim()] = pair.slice(at + 1).trim();
    } else if (["-t", "--transport", "-s", "--scope"].includes(w)) i++;
    else if (w === "--url") rest.push(all[++i] ?? "");
    else if (!w.startsWith("-")) rest.push(w);
  }
  const [name, ...run] = rest;
  if (!name || !run.length) return [];
  if (isAddress(run[0])) return [{ name, where: run[0], env: {}, headers }];
  return [{ name, where: run.map(quote).join(" "), env, headers: {} }];
}

export function readSnippet(text: string): ServerDraft[] {
  const t = text.trim();
  if (t.startsWith("{") || /^"[^"]+"\s*:/.test(t)) return fromJson(t);
  return fromCommandLine(t);
}

const RUNNERS = new Set(
  "npx bunx uvx uv pnpm bun deno docker node python python3 yarn dlx run exec tool cmd".split(" "),
);

const capital = (word: string) => word.charAt(0).toUpperCase() + word.slice(1);

export function nameFor(where: string): string {
  if (isAddress(where)) {
    if (!URL.canParse(where.trim())) return "";
    const host = new URL(where.trim()).hostname;
    if (host === "localhost" || host.startsWith("[") || /^[\d.]+$/.test(host))
      return "Local server";
    const parts = host.split(".").filter((p) => !["mcp", "www", "api"].includes(p));
    return capital(parts.length > 1 ? parts[parts.length - 2] : (parts[0] ?? ""));
  }
  const word = words(where).find((w) => !w.startsWith("-") && !RUNNERS.has(w)) ?? "";
  const plain = (word.split(/[\\/]/).pop() ?? "")
    .replace(/(@[\w.^~-]+|\.\w+)$/, "")
    .split(/[-_]/)
    .filter((p) => !["mcp", "server"].includes(p.toLowerCase()))
    .join(" ");
  return capital(plain || (/^@([^/]+)\//.exec(word)?.[1] ?? ""));
}

export function freeName(wanted: string, taken: string[]): string {
  const used = new Set(taken.map((t) => t.toLowerCase()));
  let name = wanted;
  for (let n = 2; used.has(name.toLowerCase()); n++) name = `${wanted} ${n}`;
  return name;
}

export const parseHeaders = (text: string): Record<string, string> =>
  Object.fromEntries(
    text
      .split("\n")
      .map((l) => l.trim())
      .filter((l) => l.indexOf(":") > 0)
      .map((l) => [l.slice(0, l.indexOf(":")).trim(), l.slice(l.indexOf(":") + 1).trim()]),
  );

const RUNNER =
  /^((?:\S*[\\/])?(?:npx|bunx|pnpx|uvx|pnpm dlx|npm exec|bun x)(?:\.cmd|\.exe)?\s+(?:-\S+\s+)*)(["']?)(@?[^\s"'@=]+)((?:@|==)[^\s"']+)?(["']?)(?=\s|$)/;

export function withNewest(command: string): string {
  if (/\s--(python|with|index|registry)\s/.test(command)) return command;
  return command.replace(
    RUNNER,
    (_, lead, open, name, _version, close) => `${lead}${open}${name}@latest${close}`,
  );
}
