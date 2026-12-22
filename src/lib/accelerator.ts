const MODIFIERS = new Set(["Control", "Shift", "Alt", "Meta", "AltGraph", "OS"]);

const NAMES: Record<string, string> = {
  Space: "Space",
  ArrowUp: "↑",
  ArrowDown: "↓",
  ArrowLeft: "←",
  ArrowRight: "→",
  Backquote: "`",
  Comma: ",",
  Period: ".",
  Slash: "/",
  Minus: "-",
  Equal: "=",
};

export interface KeyPress {
  key: string;
  code: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

export function accelerator(e: KeyPress): string | null {
  if (MODIFIERS.has(e.key) || !e.code) return null;
  const keys = [];
  if (e.ctrlKey) keys.push("Ctrl");
  if (e.metaKey) keys.push("Super");
  if (e.altKey) keys.push("Alt");
  if (e.shiftKey) keys.push("Shift");
  return [...keys, e.code].join("+");
}

export function acceleratorKeys(keys: string, mac: boolean): string[] {
  return keys.split("+").map((k) => {
    if (k === "Super") return mac ? "⌘" : "Super";
    if (mac && k === "Alt") return "⌥";
    if (k.startsWith("Key")) return k.slice(3);
    if (k.startsWith("Digit")) return k.slice(5);
    return NAMES[k] ?? k;
  });
}
