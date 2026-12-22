import { describe, expect, it } from "vitest";
import { accelerator, acceleratorKeys } from "./accelerator";

const press = (code: string, key: string, mods: Partial<Record<string, boolean>> = {}) => ({
  code,
  key,
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  metaKey: false,
  ...mods,
});

describe("shortcut keys", () => {
  it("waits for a real key", () => {
    expect(accelerator(press("ControlLeft", "Control", { ctrlKey: true }))).toBeNull();
    expect(accelerator(press("KeyZ", "z", { ctrlKey: true, altKey: true }))).toBe("Ctrl+Alt+KeyZ");
    expect(accelerator(press("F9", "F9"))).toBe("F9");
  });

  it("shows keys the way they are printed", () => {
    expect(acceleratorKeys("Ctrl+Alt+KeyZ", false)).toEqual(["Ctrl", "Alt", "Z"]);
    expect(acceleratorKeys("Super+Alt+Digit1", true)).toEqual(["⌘", "⌥", "1"]);
    expect(acceleratorKeys("Shift+ArrowUp", false)).toEqual(["Shift", "↑"]);
  });
});
