// The score view as the Rust layout (crates/layout-prop) sends it.

export type Head = "black" | "half" | "whole";
export type AccCode = "bb" | "b" | "n" | "#" | "x";
export type Mark = "#" | "b" | "x" | "bb";

export interface NoteView {
  id: number;
  /** Sounding spelling for display, for example "D♯5". */
  name: string;
  /** Start tick. */
  t: number;
  len: number;
  /** Staff position: 0 is the middle line, +1 one row up. */
  pos: number;
  midi: number;
  vel: number;
  head: Head;
  /** ♯/♭ mark on the MIDI bar. */
  mark?: Mark;
  /** Accidental drawn before the notehead. */
  acc?: AccCode;
  courtesy?: boolean;
  dots?: number;
  flags?: number;
  /** Stem length in staff positions: positive points up, negative down, absent for none. */
  stem?: number;
  ledgers?: number[];
  tie?: boolean;
  /** Played start and length offsets in ticks. */
  played?: [number, number];
}

export interface ClefView {
  sign: "G" | "F" | "C";
  line: number;
  octave: number;
}

export interface StaffView {
  id: number;
  track: number;
  clefs: { t: number; clef: ClefView }[];
  /** Key signature at the start: accidental and staff position. */
  keysig: [AccCode, number][];
  notes: NoteView[];
}

export interface MeasureView {
  start: number;
  len: number;
  meter?: [number, number];
  key?: number;
}

export interface ScoreView {
  title: string;
  /** Ticks per quarter note. */
  tpq: number;
  end: number;
  measures: MeasureView[];
  staves: StaffView[];
}

export type LayerId = "score" | "bars" | "velocity" | "reveal";

export interface Layer {
  id: LayerId;
  label: string;
  hint: string;
  on: boolean;
}

export const DEFAULT_LAYERS: Layer[] = [
  { id: "score", label: "Score", hint: "Noteheads, stems, accidentals", on: true },
  { id: "bars", label: "MIDI bars", hint: "Same height as noteheads, ♯/♭ mark", on: true },
  { id: "velocity", label: "Velocity", hint: "As bar opacity", on: true },
  { id: "reveal", label: "Reveal actual", hint: "Ghost bars at played timing (hold S)", on: false },
];
