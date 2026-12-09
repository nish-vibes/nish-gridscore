// Keyboard shortcuts as strings, like "Ctrl+Shift+Z", "Alt+ArrowUp", "J".

/** The shortcut string for a key event. Letters are upper case; modifiers in a fixed order. */
export function shortcutOf(e: Pick<KeyboardEvent, "key" | "code" | "ctrlKey" | "metaKey" | "altKey" | "shiftKey">): string {
  const parts: string[] = [];
  if (e.ctrlKey || e.metaKey) parts.push("Ctrl");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  parts.push(keyName(e));
  return parts.join("+");
}

/** The key's name, independent of Shift and keyboard layout where it matters (digits, letters). */
function keyName(e: Pick<KeyboardEvent, "key" | "code">): string {
  if (/^Key[A-Z]$/.test(e.code)) return e.code.slice(3);
  if (/^Digit\d$/.test(e.code)) return e.code.slice(5);
  if (e.code === "Equal") return "=";
  if (e.code === "Minus") return "-";
  if (e.code === "Period") return ".";
  if (e.code === "Space") return "Space";
  return e.key.length === 1 ? e.key.toUpperCase() : e.key;
}

/** Shortcut shown to people: "Ctrl Shift Z". */
export function displayShortcut(s: string): string {
  return s.replace(/\+/g, " ").replace("ArrowUp", "↑").replace("ArrowDown", "↓").replace("ArrowLeft", "←").replace("ArrowRight", "→");
}

export interface CommandSpec {
  id: string;
  label: string;
  /** Shortcuts that run it. The first is shown in the palette. */
  keys: string[];
  /** Only offered when this is true (for example: notes are selected). */
  when?: () => boolean;
  run: () => void;
}

/** Finds the command for a shortcut, skipping ones that do not apply right now. */
export function findCommand(commands: CommandSpec[], shortcut: string): CommandSpec | undefined {
  return commands.find((c) => c.keys.includes(shortcut) && (c.when?.() ?? true));
}

/** Palette search: every word typed must appear in the label (case ignored). */
export function matches(label: string, query: string): boolean {
  const l = label.toLowerCase();
  return query
    .toLowerCase()
    .split(/\s+/)
    .filter(Boolean)
    .every((w) => l.includes(w));
}

/** Maps a key press in step input to a session step key ("C", "chord:E", "dur:5", …), or null. */
export function stepKeyOf(e: Pick<KeyboardEvent, "key" | "code" | "ctrlKey" | "metaKey" | "altKey" | "shiftKey">): string | null {
  const s = shortcutOf(e);
  const letter = /^(Shift\+)?([A-G])$/.exec(s);
  if (letter) return letter[1] ? `chord:${letter[2]}` : letter[2];
  if (/^[2-7]$/.test(s)) return `dur:${s}`;
  const table: Record<string, string> = {
    ".": "dot",
    "=": "acc:#",
    "-": "acc:b",
    "0": "acc:n",
    Space: "rest",
    Backspace: "backspace",
    ArrowUp: "up",
    ArrowDown: "down",
    "Alt+ArrowUp": "up:semitone",
    "Alt+ArrowDown": "down:semitone",
    "Ctrl+ArrowUp": "up:octave",
    "Ctrl+ArrowDown": "down:octave",
    ArrowLeft: "left",
    ArrowRight: "right",
    "Ctrl+Alt+ArrowDown": "staff:next",
    "Ctrl+Alt+ArrowUp": "staff:prev",
  };
  return table[s] ?? null;
}
