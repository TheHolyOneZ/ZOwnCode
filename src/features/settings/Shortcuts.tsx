import { Shortcut } from "@/components/ui/kbd";
import { isMac, modKey } from "@/lib/platform";
import { Group, Header, Row } from "./parts";

type Keys = [label: string, keys: string[]][];

const EVERYWHERE: Keys = [
  ["New chat", [modKey, "N"]],
  ["New image or video", [modKey, "Shift", "N"]],
  ["Search and commands", [modKey, "K"]],
  ["Find in this chat", [modKey, "F"]],
  ["Find a file", [modKey, "P"]],
  ["All projects", [modKey, "O"]],
  ["What happened", [modKey, "H"]],
  ["Open this chat in a new window", [modKey, "Shift", "O"]],
  ["Show or hide the chat list", [modKey, "B"]],
  ["Show or hide the panels", [modKey, "J"]],
  ["Next layout", [modKey, "Shift", "L"]],
  ["Changes, terminal, files, editor, plan, limits, run, project editor, page", [modKey, "1–9"]],
  ["Terminal", [modKey, "`"]],
  ["Settings", [modKey, ","]],
  ["Go to the message box", [modKey, "L"]],
  ["Previous or next request", ["Alt", "↑ ↓"]],
  ["Latest message", ["Alt", "End"]],
];

const MESSAGE: Keys = [
  ["Send message, or queue it", ["↵"]],
  ["Edit the last queued message", ["↑"]],
  ["New line", ["Shift", "↵"]],
  ["Talk instead of typing", [modKey, "Shift", "M"]],
  ["Stop the agent", ["Esc"]],
];

const EDITOR: Keys = [
  ["Save", [modKey, "S"]],
  ["Find and replace", [modKey, "F"]],
  ["Undo, redo", [modKey, "Z"]],
  ["Go to where it's defined", ["F12"]],
  ["All places it's used", ["Shift", "F12"]],
  ["Back to where you were", ["Alt", "←"]],
];

const big = isMac ? [modKey] : ["Ctrl", "Shift"];
const TERMINAL: Keys = [
  ["Copy, paste", [...big, "C", "V"]],
  ["Find", [...big, "F"]],
  ["New terminal, split, close", [...big, "T", "D", "W"]],
  ["Clear", [...big, "K"]],
  ["Previous or next prompt", [...big, "↑ ↓"]],
  ["Bigger, smaller, usual text", [modKey, "+", "−", "0"]],
];

function List({ title, keys }: { title: string; keys: Keys }) {
  return (
    <Group list title={title}>
      {keys.map(([label, k]) => (
        <Row key={label} label={label}>
          <Shortcut keys={k} />
        </Row>
      ))}
    </Group>
  );
}

export function Shortcuts() {
  return (
    <>
      <Header
        title="Shortcuts"
        sub="With the mouse: drag any line to resize, double-click it for the usual size, and drag a panel's tab to move it."
      />
      <List title="Everywhere" keys={EVERYWHERE} />
      <List title="In the message box" keys={MESSAGE} />
      <List title="In the terminal" keys={TERMINAL} />
      <List title="In the editor" keys={EDITOR} />
    </>
  );
}
