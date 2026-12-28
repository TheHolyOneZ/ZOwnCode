export function localAddress(text: string): string | null {
  const typed = text.trim();
  if (!typed) return null;
  try {
    const url = new URL(/^https?:\/\//i.test(typed) ? typed : `http://${typed}`);
    const here = url.hostname === "localhost" || url.hostname === "127.0.0.1";
    return here && url.protocol === "http:" ? url.href : null;
  } catch {
    return null;
  }
}

export type Desktop = "linux" | "mac" | "windows";

export interface Template {
  name: string;
  command: string;
  every: number;
}

const GIT: Template[] = [
  { name: "Git status", command: "git status -sb", every: 5 },
  { name: "Last commits", command: "git log --oneline -15", every: 30 },
];
const DISK: Template = { name: "Disk space", command: "df -h . /tmp", every: 60 };

export const TEMPLATES: Record<Desktop, Template[]> = {
  linux: [
    ...GIT,
    DISK,
    { name: "Busy programs", command: "ps -eo pcpu,pmem,comm --sort=-pcpu | head -12", every: 5 },
    { name: "Open ports", command: "ss -ltn | awk 'NR>1 {print $4}' | sort -u", every: 30 },
  ],
  mac: [
    ...GIT,
    DISK,
    { name: "Busy programs", command: "ps -Aceo pcpu,pmem,comm -r | head -12", every: 5 },
    {
      name: "Open ports",
      command: "lsof -nP -iTCP -sTCP:LISTEN | awk 'NR>1 {print $9, $1}' | sort -u",
      every: 30,
    },
  ],
  windows: [
    ...GIT,
    { name: "Busy programs", command: 'tasklist /fi "memusage gt 200000" /fo table', every: 30 },
  ],
};
