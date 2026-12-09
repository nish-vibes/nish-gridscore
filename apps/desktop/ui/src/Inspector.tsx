import type { Inspection } from "./api";

interface Props {
  note: Inspection | null;
  count: number;
  onRespell: () => void;
}

const MARK: Record<string, string> = { "#": "♯", b: "♭", n: "♮", x: "𝄪", bb: "𝄫" };

/** "D#5" written as "D♯5". */
export function prettyPitch(name: string): string {
  const m = /^([A-G])(bb|b|n|#|x)?(-?\d+)$/.exec(name);
  return m ? `${m[1]}${m[2] ? MARK[m[2]] : ""}${m[3]}` : name;
}

/** The selected note: its sounding pitch, where it sits, and why it is sharp or flat. */
export function Inspector({ note, count, onRespell }: Props) {
  if (count === 0) {
    return (
      <section className="panel" aria-label="Inspector">
        <span className="label">Inspector</span>
        <p className="panel-empty">Select a note to see its pitch, timing and why it is sharp or flat.</p>
      </section>
    );
  }
  if (!note) {
    return (
      <section className="panel" aria-label="Inspector">
        <span className="label">Inspector</span>
        <p className="panel-empty">{count > 1 ? `${count} notes selected.` : "Note details need the desktop app."}</p>
      </section>
    );
  }
  return (
    <section className="panel" aria-label="Inspector">
      <span className="label">Inspector</span>
      <div className="inspect-head">
        <span className="inspect-name">{prettyPitch(note.sounding)}</span>
        <span className="inspect-midi">MIDI {note.midi}</span>
      </div>
      <dl className="facts">
        <div>
          <dt className="label">Start</dt>
          <dd>
            Bar {note.bar} · {Number.isInteger(note.beat) ? note.beat : note.beat.toFixed(2)}
          </dd>
        </div>
        <div>
          <dt className="label">Length</dt>
          <dd>{note.len} ticks</dd>
        </div>
        <div>
          <dt className="label">Velocity</dt>
          <dd>{note.velocity}</dd>
        </div>
        <div>
          <dt className="label">Played offset</dt>
          <dd>{note.played ? `${note.played[0] > 0 ? "+" : ""}${note.played[0]} ticks` : "—"}</dd>
        </div>
      </dl>
      {note.why && <p className="inspect-why">{note.why}</p>}
      <button type="button" className="outline wide" onClick={onRespell}>
        Respell as {prettyPitch(note.respell)} <span className="kbd">J</span>
      </button>
    </section>
  );
}
