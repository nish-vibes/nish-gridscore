import { useState } from "react";
import type { Layer, LayerId } from "./types";

interface Props {
  layers: Layer[];
  onChange: (layers: Layer[]) => void;
}

/** Moves the item at `from` to `to`, shifting the rest. */
export function reorder<T>(list: T[], from: number, to: number): T[] {
  const out = list.slice();
  const [item] = out.splice(from, 1);
  out.splice(to, 0, item);
  return out;
}

/** Layer switches. The order is the drawing order: the top layer is in front. Drag by the handle. */
export function LayersPanel({ layers, onChange }: Props) {
  const [dragging, setDragging] = useState<LayerId | null>(null);

  const toggle = (id: LayerId) => onChange(layers.map((l) => (l.id === id ? { ...l, on: !l.on } : l)));

  return (
    <section className="panel" aria-label="Layers">
      <div className="panel-head">
        <span className="label">Layers</span>
        <span className="panel-hint">Drag to reorder</span>
      </div>
      <ul className="layers">
        {layers.map((l, i) => (
          <li
            key={l.id}
            className={`layer${dragging === l.id ? " dragging" : ""}`}
            onDragOver={(e) => {
              e.preventDefault();
              if (!dragging || dragging === l.id) return;
              const from = layers.findIndex((x) => x.id === dragging);
              onChange(reorder(layers, from, i));
            }}
            onDrop={(e) => e.preventDefault()}
          >
            <span
              className="handle"
              draggable
              aria-label={`Move ${l.label}`}
              role="button"
              tabIndex={0}
              onDragStart={(e) => {
                e.dataTransfer.effectAllowed = "move";
                e.dataTransfer.setData("text/plain", l.id);
                setDragging(l.id);
              }}
              onDragEnd={() => setDragging(null)}
              onKeyDown={(e) => {
                // Keyboard reordering: Alt + arrow keys.
                if (e.altKey && e.key === "ArrowUp" && i > 0) onChange(reorder(layers, i, i - 1));
                if (e.altKey && e.key === "ArrowDown" && i < layers.length - 1) onChange(reorder(layers, i, i + 1));
              }}
            >
              ⋮⋮
            </span>
            <span className="layer-text">
              <span className="layer-name">{l.label}</span>
              <span className="layer-hint">{l.hint}</span>
            </span>
            <button type="button" role="switch" aria-checked={l.on} aria-label={l.label} className="switch" onClick={() => toggle(l.id)}>
              <span className="knob" />
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}
