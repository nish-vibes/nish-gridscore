import { describe, expect, it } from "vitest";
import { displayShortcut, findCommand, matches, shortcutOf, stepKeyOf, type CommandSpec } from "./keymap";

const ev = (key: string, code: string, mods: Partial<Record<"ctrlKey" | "metaKey" | "altKey" | "shiftKey", boolean>> = {}) => ({
  key,
  code,
  ctrlKey: false,
  metaKey: false,
  altKey: false,
  shiftKey: false,
  ...mods,
});

describe("shortcuts", () => {
  it("names keys the same way whatever the layout or Shift", () => {
    expect(shortcutOf(ev("z", "KeyZ", { ctrlKey: true, shiftKey: true }))).toBe("Ctrl+Shift+Z");
    expect(shortcutOf(ev("Z", "KeyZ", { metaKey: true }))).toBe("Ctrl+Z");
    expect(shortcutOf(ev("ArrowUp", "ArrowUp", { altKey: true }))).toBe("Alt+ArrowUp");
    expect(shortcutOf(ev("+", "Equal", { shiftKey: true }))).toBe("Shift+=");
    expect(shortcutOf(ev("!", "Digit1", { shiftKey: true }))).toBe("Shift+1");
    expect(shortcutOf(ev(" ", "Space"))).toBe("Space");
  });

  it("shows shortcuts readably", () => {
    expect(displayShortcut("Alt+ArrowUp")).toBe("Alt ↑");
  });

  it("finds commands and respects when", () => {
    let selected = false;
    const cmds: CommandSpec[] = [
      { id: "del", label: "Delete", keys: ["Delete"], when: () => selected, run: () => {} },
      { id: "undo", label: "Undo", keys: ["Ctrl+Z"], run: () => {} },
    ];
    expect(findCommand(cmds, "Ctrl+Z")?.id).toBe("undo");
    expect(findCommand(cmds, "Delete")).toBeUndefined();
    selected = true;
    expect(findCommand(cmds, "Delete")?.id).toBe("del");
  });

  it("palette search matches every word", () => {
    expect(matches("Move up an octave", "oct up")).toBe(true);
    expect(matches("Move up an octave", "down")).toBe(false);
    expect(matches("Anything", "")).toBe(true);
  });
});

describe("step input keys", () => {
  it("maps letters, chords, durations and accidentals", () => {
    expect(stepKeyOf(ev("c", "KeyC"))).toBe("C");
    expect(stepKeyOf(ev("E", "KeyE", { shiftKey: true }))).toBe("chord:E");
    expect(stepKeyOf(ev("5", "Digit5"))).toBe("dur:5");
    expect(stepKeyOf(ev("=", "Equal"))).toBe("acc:#");
    expect(stepKeyOf(ev("ArrowUp", "ArrowUp", { ctrlKey: true }))).toBe("up:octave");
    expect(stepKeyOf(ev("ArrowDown", "ArrowDown", { ctrlKey: true, altKey: true }))).toBe("staff:next");
    expect(stepKeyOf(ev("h", "KeyH"))).toBeNull();
    expect(stepKeyOf(ev("1", "Digit1"))).toBeNull();
  });
});
