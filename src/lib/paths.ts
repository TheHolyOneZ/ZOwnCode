const isWindows = (p: string) => /^[A-Za-z]:|\\/.test(p);

export const sepOf = (p: string) => (isWindows(p) ? "\\" : "/");

export function nameOf(p: string): string {
  const parts = p.split(/[\\/]/).filter(Boolean);
  return parts.at(-1) ?? p;
}

export function parentOf(p: string): string | null {
  const trimmed = p.replace(/[\\/]+$/, "");
  const at = Math.max(trimmed.lastIndexOf("/"), trimmed.lastIndexOf("\\"));
  if (at < 0 || !trimmed) return null;
  const up = trimmed.slice(0, at);
  if (up === "") return "/";
  return /^[A-Za-z]:$/.test(up) ? `${up}\\` : up;
}

export const join = (dir: string, name: string) =>
  /[\\/]$/.test(dir) ? `${dir}${name}` : `${dir}${sepOf(dir)}${name}`;

export function isInside(p: string, dir: string): boolean {
  if (p === dir) return true;
  return p.startsWith(/[\\/]$/.test(dir) ? dir : dir + sepOf(dir));
}

export function within(p: string, dir: string): string {
  if (!isInside(p, dir)) return p;
  return p.slice(dir.length).replace(/^[\\/]+/, "");
}

export function between(p: string, dir: string): string[] {
  const out: string[] = [];
  let at = parentOf(p);
  while (at && at !== dir && isInside(at, dir)) {
    out.unshift(at);
    at = parentOf(at);
  }
  return out;
}

export function shortened(p: string, home: string | undefined): string {
  if (!home || !isInside(p, home)) return p;
  const rest = within(p, home);
  return rest ? `~${sepOf(p)}${rest}` : "~";
}

export function moved(p: string, from: string, to: string): string {
  return isInside(p, from) ? to + p.slice(from.length) : p;
}

export const stripLine = (text: string): { path: string; line?: number } => {
  const m = /(?::(\d+)(?::\d+)?|#L(\d+)(?:-L?\d+)?)$/.exec(text);
  return m
    ? { path: text.slice(0, m.index), line: Number(m[1] ?? m[2]) || undefined }
    : { path: text };
};

const COMMAND = /\s(-{1,2}\w|&&|\|)|[<>|;{}()=$*`"',]|:\/\//;

export function looksLikeFile(text: string): boolean {
  const { path } = stripLine(text.trim());
  if (path.length < 3 || path.length > 240 || COMMAND.test(path)) return false;
  if (/^[@.]?\w[\w.-]*\/[\w-]+$/.test(path) && !/\.\w{1,8}$/.test(path)) return false;
  const name = nameOf(path);
  const ends = /^\.?[\w@+~ -][\w@+~. -]*\.[A-Za-z][\w-]{0,9}$/.test(name);
  const known =
    /^(\.[a-z][\w.-]+|Dockerfile|Makefile|LICENSE|README|CHANGELOG|justfile|Procfile)$/i.test(name);
  if (/[\\/]/.test(path)) return !/[\\/]$/.test(path) && (ends || known || /^[~/]/.test(path));
  if (/\s/.test(path)) return false;
  return (ends && !/^\w+\.(length|map|push|log|then|get|set|js\w+)$/.test(name)) || known;
}
