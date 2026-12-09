import { useEffect, useMemo, useRef, useState } from "react";
import { displayShortcut, matches, type CommandSpec } from "./keymap";

interface Props {
  commands: CommandSpec[];
  /** Typed commands the core understands (key Eb, time 3/4, …), shown as help. */
  textHelp: [string, string][];
  /** Runs a typed command line in the core. */
  onText: (line: string) => void;
  onClose: () => void;
}

/** Ctrl K: find any command by name, or type a command such as "key Eb" or "time 3/4". */
export function Palette({ commands, textHelp, onText, onClose }: Props) {
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => input.current?.focus(), []);

  const found = useMemo(() => commands.filter((c) => (c.when?.() ?? true) && matches(c.label, query)).slice(0, 12), [commands, query]);
  const typed = query.trim().length > 0 && found.length === 0;

  const runActive = () => {
    if (found[active]) {
      onClose();
      found[active].run();
    } else if (query.trim()) {
      onClose();
      onText(query.trim());
    }
  };

  return (
    <div className="palette-backdrop" onMouseDown={onClose}>
      <div className="palette" role="dialog" aria-label="Command palette" onMouseDown={(e) => e.stopPropagation()}>
        <input
          ref={input}
          className="palette-input"
          placeholder="Find a command, or type one: key Eb · time 3/4 · tempo 96"
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            setActive(0);
          }}
          onKeyDown={(e) => {
            if (e.key === "Escape") onClose();
            if (e.key === "ArrowDown") setActive((a) => Math.min(a + 1, Math.max(0, found.length - 1)));
            if (e.key === "ArrowUp") setActive((a) => Math.max(a - 1, 0));
            if (e.key === "Enter") runActive();
            e.stopPropagation();
          }}
        />
        <ul className="palette-list" role="listbox">
          {found.map((c, i) => (
            <li
              key={c.id}
              role="option"
              aria-selected={i === active}
              className="palette-item"
              onMouseEnter={() => setActive(i)}
              onMouseDown={() => {
                onClose();
                c.run();
              }}
            >
              <span>{c.label}</span>
              {c.keys[0] && <span className="kbd">{displayShortcut(c.keys[0])}</span>}
            </li>
          ))}
        </ul>
        {(typed || query.trim() === "") && (
          <div className="palette-help">
            {typed && (
              <p className="palette-run">
                Press Enter to run <b>{query.trim()}</b>
              </p>
            )}
            {textHelp.map(([example, what]) => (
              <div key={example} className="palette-help-row">
                <code>{example}</code>
                <span>{what}</span>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
