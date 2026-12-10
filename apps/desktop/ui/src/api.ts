// The UI's link to the open score in the Rust core (crates/session through src-tauri/src/score.rs).
// In a plain browser (no Tauri) the score is a read-only fixture.
import { invoke } from "@tauri-apps/api/core";
import sketch from "./views/edit/fixtures/sketch.view.json";
import type { ScoreView } from "./views/edit/types";

export interface StepState {
  staff: number;
  caret: number;
  len: number;
  dotted: boolean;
  accidental: string | null;
}

export interface Reply {
  view: ScoreView;
  select: number[];
  step: StepState | null;
  undo: string | null;
  redo: string | null;
  dirty: boolean;
  message: string | null;
}

export interface Inspection {
  id: number;
  staff: number;
  written: string;
  /** Spelling with the accidental it sounds with, whatever its source. */
  sounding: string;
  midi: number;
  bar: number;
  beat: number;
  start: number;
  len: number;
  velocity: number;
  played: [number, number] | null;
  why: string | null;
  respell: string;
  tie: boolean;
}

export function inTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

const readOnly = (message: string | null = null): Reply => ({
  view: sketch as unknown as ScoreView,
  select: [],
  step: null,
  undo: null,
  redo: null,
  dirty: false,
  message,
});

const BROWSER = "Editing needs the desktop app; this browser preview is read-only.";

async function call(cmd: string, args?: Record<string, unknown>): Promise<Reply> {
  if (!inTauri()) return readOnly(cmd === "score_view" ? null : BROWSER);
  return JSON.parse(await invoke<string>(cmd, args)) as Reply;
}

export type Command = Record<string, unknown> & { cmd: string };

export interface Playhead {
  tick: number;
  playing: boolean;
}

export const playback = {
  start: async (fromTick: number, loop: [number, number] | null, metronome: boolean, playedTiming: boolean) => {
    if (!inTauri()) throw new Error(BROWSER);
    await invoke("play_start", {
      fromTick: Math.round(fromTick),
      loopStart: loop ? Math.round(loop[0]) : 0,
      loopEnd: loop ? Math.round(loop[1]) : 0,
      metronome,
      playedTiming,
    });
  },
  stop: async () => {
    if (inTauri()) await invoke("play_stop");
  },
  position: () => invoke<Playhead>("play_position"),
};

export const score = {
  view: () => call("score_view"),
  execute: (command: Command, selection: number[]) => call("score_execute", { command: JSON.stringify(command), selection }),
  text: (line: string, selection: number[], tick: number) => call("score_text", { line, selection, tick: Math.round(tick) }),
  undo: () => call("score_undo"),
  redo: () => call("score_redo"),
  stepStart: (staff: number, tick: number) => call("score_step_start", { staff, tick: Math.round(tick) }),
  stepKey: (key: string) => call("score_step_key", { key }),
  stepStop: () => call("score_step_stop"),
  openExample: (name: "sketch" | "stress" | "empty") => call("score_open_example", { name }),
  inspect: async (id: number): Promise<Inspection | null> => {
    if (!inTauri()) return null;
    return JSON.parse(await invoke<string>("score_inspect", { id })) as Inspection | null;
  },
  /** Returns the saved file name, or null when cancelled. */
  save: async (ask: boolean): Promise<string | null> => {
    if (!inTauri()) throw new Error(BROWSER);
    return invoke<string | null>("score_save", { ask });
  },
  /** Returns the reply for the opened file, or null when cancelled. */
  open: async (): Promise<Reply | null> => {
    if (!inTauri()) throw new Error(BROWSER);
    const text = await invoke<string | null>("score_open");
    return text ? (JSON.parse(text) as Reply) : null;
  },
};
