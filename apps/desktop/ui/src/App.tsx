import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { score, playback, type Command, type Inspection, type Reply } from "./api";
import { AudioPanel } from "./AudioPanel";
import { describeStatus, engine, type EngineStatus, type Opened } from "./engine";
import { Inspector } from "./Inspector";
import { findCommand, shortcutOf, stepKeyOf, type CommandSpec } from "./keymap";
import { Palette } from "./Palette";
import { PRESETS, presetForKey, type PresetId } from "./presets";
import { EditView } from "./views/edit/EditView";
import { LayersPanel } from "./views/edit/LayersPanel";
import { DEFAULT_LAYERS, type Layer, type NoteView } from "./views/edit/types";

interface AppInfo {
  version: string;
  protocol: number;
}

/** Typed commands the core understands (crates/score-model/src/text_command.rs HELP). */
const TEXT_HELP: [string, string][] = [
  ["key Eb · key F#m · key 2b", "Key signature from this bar"],
  ["time 3/4", "Time signature from this bar"],
  ["tempo 96", "Tempo from here"],
  ["velocity 90", "Velocity of the selected notes"],
  ["transpose -2", "Move the selected notes by semitones"],
  ["octave up · octave down", "Move the selected notes by an octave"],
  ["length 1/8 · length 3/8", "Length of the selected notes"],
  ["title Night song", "Title of the score"],
];

const ACC_SYMBOL: Record<string, string> = { "#": "♯", b: "♭", n: "♮", x: "𝄪", bb: "𝄫" };

const DURATION_NAMES: Record<number, string> = { 120: "32nd", 240: "16th", 480: "eighth", 960: "quarter", 1920: "half", 3840: "whole" };

export function App() {
  const [preset, setPreset] = useState<PresetId>("edit");
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [status, setStatus] = useState<EngineStatus | null>(null);
  const [opened, setOpened] = useState<Opened | null>(null);
  const [audioOpen, setAudioOpen] = useState(false);
  const [reply, setReply] = useState<Reply | null>(null);
  const [layers, setLayers] = useState<Layer[]>(DEFAULT_LAYERS);
  const [selected, setSelected] = useState<Set<number>>(new Set());
  const [grid, setGrid] = useState({ label: "1/8", step: 480 });
  const [message, setMessage] = useState<string | null>(null);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [inspection, setInspection] = useState<Inspection | null>(null);
  const [fileName, setFileName] = useState<string | null>(null);
  const scrollTick = useRef(0);
  const [playhead, setPlayhead] = useState<number | null>(null);
  const [metronome, setMetronome] = useState(false);
  const playingRef = useRef(false);
  const metronomeRef = useRef(false);
  metronomeRef.current = metronome;
  const stepRef = useRef<Reply["step"] | null>(null);

  const view = reply?.view ?? null;
  const step = reply?.step ?? null;

  /** Takes a reply from the core: new view, new selection, any message. */
  const take = useCallback((r: Reply | null) => {
    if (!r) return;
    setReply(r);
    setSelected(new Set(r.select));
    setMessage(r.message);
  }, []);

  const fail = (e: unknown) => setMessage(String(e));

  const stopPlayback = useCallback(() => {
    playingRef.current = false;
    setPlayhead(null);
    playback.stop().catch(fail);
  }, []);

  // Space bar of the transport: starts at the step caret, else at the left edge of the view.
  const togglePlayback = useCallback(() => {
    if (playingRef.current) {
      stopPlayback();
      return;
    }
    const from = stepRef.current ? stepRef.current.caret : scrollTick.current;
    playback
      .start(from, null, metronomeRef.current, false)
      .then(() => {
        playingRef.current = true;
        setPlayhead(from);
      })
      .catch(fail);
  }, [stopPlayback]);

  // While playing, ask the engine where it is a few times a second and move the playhead line.
  useEffect(() => {
    if (playhead === null) return;
    const id = window.setInterval(() => {
      playback
        .position()
        .then((p) => {
          if (!playingRef.current) return;
          if (p.playing) setPlayhead(p.tick);
          else stopPlayback();
        })
        .catch(() => stopPlayback());
    }, 40);
    return () => window.clearInterval(id);
  }, [playhead === null, stopPlayback]);

  useEffect(() => {
    score.view().then(take).catch(fail);
  }, [take]);

  // Messages fade after a few seconds.
  useEffect(() => {
    if (!message) return;
    const t = window.setTimeout(() => setMessage(null), 4000);
    return () => window.clearTimeout(t);
  }, [message]);

  // The engine starts in the background; poll its state for the status bar.
  useEffect(() => {
    let alive = true;
    const poll = () =>
      engine
        .status()
        .then((s) => alive && setStatus(s))
        .catch(() => alive && setStatus(null));
    poll();
    const timer = window.setInterval(poll, 2000);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, []);

  useEffect(() => {
    invoke<AppInfo>("app_info")
      .then(setInfo)
      .catch(() => setInfo(null));
  }, []);

  // The Inspector follows a single selected note.
  useEffect(() => {
    if (selected.size !== 1) {
      setInspection(null);
      return;
    }
    let alive = true;
    score
      .inspect([...selected][0])
      .then((i) => alive && setInspection(i))
      .catch(() => alive && setInspection(null));
    return () => {
      alive = false;
    };
  }, [selected, reply]);

  const notesById = useMemo(() => {
    const m = new Map<number, NoteView>();
    view?.staves.forEach((s) => s.notes.forEach((n) => m.set(n.id, n)));
    return m;
  }, [view]);

  const ids = () => [...selected];
  const exec = useCallback((c: Command) => score.execute(c, [...selected]).then(take).catch(fail), [selected, take]);
  const has = () => selected.size > 0;

  /** Where step input starts: after the selected note, or at the left edge of the view. */
  const startStep = () => {
    const first = [...selected].map((id) => notesById.get(id)).find(Boolean);
    const staff = first ? view?.staves.find((s) => s.notes.some((n) => n.id === first.id))?.id : view?.staves[0]?.id;
    if (staff === undefined) return;
    score
      .stepStart(staff, first ? first.t + first.len : scrollTick.current)
      .then(take)
      .catch(fail);
  };

  const save = (ask: boolean) =>
    score
      .save(ask)
      .then((name) => {
        if (name) {
          setFileName(name);
          setMessage(`Saved ${name}`);
          score.view().then((r) => setReply({ ...r, select: [...selected] }));
        }
      })
      .catch(fail);

  const commands: CommandSpec[] = [
    { id: "palette", label: "Command palette", keys: ["Ctrl+K"], run: () => setPaletteOpen(true) },
    { id: "undo", label: "Undo", keys: ["Ctrl+Z"], run: () => score.undo().then(take).catch(fail) },
    { id: "redo", label: "Redo", keys: ["Ctrl+Shift+Z", "Ctrl+Y"], run: () => score.redo().then(take).catch(fail) },
    { id: "step", label: "Step input (type notes)", keys: ["N"], run: startStep },
    { id: "up", label: "Move up a line or space", keys: ["ArrowUp"], when: has, run: () => exec({ cmd: "moveRows", ids: ids(), rows: 1 }) },
    { id: "down", label: "Move down a line or space", keys: ["ArrowDown"], when: has, run: () => exec({ cmd: "moveRows", ids: ids(), rows: -1 }) },
    { id: "semiup", label: "Move up a semitone", keys: ["Alt+ArrowUp"], when: has, run: () => exec({ cmd: "moveSemitones", ids: ids(), semitones: 1 }) },
    { id: "semidown", label: "Move down a semitone", keys: ["Alt+ArrowDown"], when: has, run: () => exec({ cmd: "moveSemitones", ids: ids(), semitones: -1 }) },
    { id: "octup", label: "Move up an octave", keys: ["Ctrl+ArrowUp"], when: has, run: () => exec({ cmd: "moveOctaves", ids: ids(), octaves: 1 }) },
    { id: "octdown", label: "Move down an octave", keys: ["Ctrl+ArrowDown"], when: has, run: () => exec({ cmd: "moveOctaves", ids: ids(), octaves: -1 }) },
    { id: "later", label: "Move later by the grid", keys: ["ArrowRight"], when: has, run: () => exec({ cmd: "moveTime", ids: ids(), ticks: grid.step }) },
    { id: "earlier", label: "Move earlier by the grid", keys: ["ArrowLeft"], when: has, run: () => exec({ cmd: "moveTime", ids: ids(), ticks: -grid.step }) },
    { id: "longer", label: "Make longer by the grid", keys: ["Shift+ArrowRight"], when: has, run: () => exec({ cmd: "changeLength", ids: ids(), by: grid.step }) },
    { id: "shorter", label: "Make shorter by the grid", keys: ["Shift+ArrowLeft"], when: has, run: () => exec({ cmd: "changeLength", ids: ids(), by: -grid.step }) },
    { id: "respell", label: "Respell (enharmonic flip)", keys: ["J"], when: has, run: () => exec({ cmd: "respell", ids: ids() }) },
    { id: "sharp", label: "Sharp", keys: ["="], when: has, run: () => exec({ cmd: "setAccidental", ids: ids(), accidental: "#" }) },
    { id: "flat", label: "Flat", keys: ["-"], when: has, run: () => exec({ cmd: "setAccidental", ids: ids(), accidental: "b" }) },
    { id: "natural", label: "Natural", keys: ["0"], when: has, run: () => exec({ cmd: "setAccidental", ids: ids(), accidental: "n" }) },
    { id: "noacc", label: "Remove written accidental", keys: ["Shift+0"], when: has, run: () => exec({ cmd: "setAccidental", ids: ids(), accidental: null }) },
    {
      id: "tie",
      label: "Tie to the next note",
      keys: ["T"],
      when: has,
      run: () => exec({ cmd: "setTie", ids: ids(), tie: !ids().every((id) => notesById.get(id)?.tie) }),
    },
    {
      id: "courtesy",
      label: "Courtesy accidental",
      keys: ["Shift+C"],
      when: has,
      run: () => exec({ cmd: "setCourtesy", ids: ids(), courtesy: !ids().every((id) => notesById.get(id)?.courtesy) }),
    },
    { id: "delete", label: "Delete", keys: ["Delete", "Backspace"], when: has, run: () => exec({ cmd: "deleteNotes", ids: ids() }) },
    {
      id: "all",
      label: "Select all",
      keys: ["Ctrl+A"],
      run: () => setSelected(new Set(view?.staves.flatMap((s) => s.notes.map((n) => n.id)) ?? [])),
    },
    { id: "none", label: "Select nothing", keys: ["Escape"], run: () => setSelected(new Set()) },
    { id: "save", label: "Save", keys: ["Ctrl+S"], run: () => save(false) },
    { id: "saveas", label: "Save as…", keys: ["Ctrl+Shift+S"], run: () => save(true) },
    {
      id: "open",
      label: "Open…",
      keys: ["Ctrl+O"],
      run: () =>
        score
          .open()
          .then((r) => {
            if (r) {
              take(r);
              setFileName(null);
            }
          })
          .catch(fail),
    },
    { id: "ex-sketch", label: "Open example: sketch", keys: [], run: () => score.openExample("sketch").then(take).catch(fail) },
    { id: "ex-stress", label: "Open example: 1,000 bars", keys: [], run: () => score.openExample("stress").then(take).catch(fail) },
    { id: "ex-empty", label: "New empty score", keys: [], run: () => score.openExample("empty").then(take).catch(fail) },
    { id: "play", label: "Play or stop", keys: ["Ctrl+Space"], run: togglePlayback },
    { id: "metronome", label: metronome ? "Metronome off" : "Metronome on", keys: [], run: () => setMetronome((m) => !m) },
    { id: "audio", label: "Audio output and test tone", keys: [], run: () => setAudioOpen(true) },
  ];
  const commandsRef = useRef(commands);
  commandsRef.current = commands;
  stepRef.current = step;

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement || e.target instanceof HTMLTextAreaElement) return;
      const p = presetForKey(e.key);
      if (p) {
        e.preventDefault();
        setPreset(p.id);
        return;
      }
      const s = shortcutOf(e);
      // Step input takes letters, durations and arrows; Escape or N ends it.
      if (stepRef.current) {
        if (s === "Escape" || s === "N") {
          e.preventDefault();
          score.stepStop().then(take).catch(fail);
          return;
        }
        const k = stepKeyOf(e);
        if (k) {
          e.preventDefault();
          score.stepKey(k).then(take).catch(fail);
          return;
        }
      }
      const c = findCommand(commandsRef.current, s);
      if (c) {
        e.preventDefault();
        c.run();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [take]);

  const onSelect = useCallback((id: number | null, additive: boolean) => {
    setSelected((prev) => {
      if (id === null) return additive ? prev : new Set();
      const next = new Set(additive ? prev : []);
      if (additive && prev.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }, []);

  const onGrid = useCallback((label: string, stepTicks: number) => setGrid({ label, step: stepTicks }), []);
  const onScroll = useCallback((t: number) => {
    scrollTick.current = t;
  }, []);

  const selectionText = useMemo(() => {
    if (selected.size === 0) return "Nothing selected";
    if (selected.size > 1) return `${selected.size} notes selected`;
    const n = notesById.get([...selected][0]);
    return n ? `${n.name} · MIDI ${n.midi} · velocity ${n.vel} · ${n.len} ticks` : "1 note selected";
  }, [selected, notesById]);

  const stepText = step
    ? `Step input · ${DURATION_NAMES[step.dotted ? (step.len * 2) / 3 : step.len] ?? `${step.len} ticks`}${step.dotted ? " dotted" : ""}${
        step.accidental ? ` · next note ${ACC_SYMBOL[step.accidental] ?? step.accidental}` : ""
      } · A–G notes, 2–7 lengths, Esc to stop`
    : null;

  const title = view ? fileName ?? `${view.title}.nishgrid` : "";

  return (
    <div className="app">
      <header className="header">
        <h1 className="title">GridScore</h1>
        <span className="file">
          {title}
          {reply?.dirty ? " ·" : ""}
        </span>
        <nav className="presets" aria-label="Layout presets">
          {PRESETS.map((p) => (
            <button key={p.id} type="button" className="preset" aria-pressed={preset === p.id} onClick={() => setPreset(p.id)}>
              <span className="kbd">{p.key}</span>
              {p.label}
            </button>
          ))}
        </nav>
        <span className="spacer" />
        <button type="button" className="command-button" onClick={() => setPaletteOpen(true)}>
          Run a command <span className="kbd">Ctrl K</span>
        </button>
      </header>
      <div className="workspace">
        <main className="stage">
          {view ? (
            <EditView
              view={view}
              layers={layers}
              selected={selected}
              step={step}
              onSelect={onSelect}
              onEdit={exec}
              onCaret={(staff, tick) => score.stepStart(staff, tick).then(take).catch(fail)}
              onGrid={onGrid}
              onScroll={onScroll}
              playhead={playhead}
            />
          ) : (
            <p className="stage-note">{message ?? "Loading the score…"}</p>
          )}
        </main>
        <aside className="side">
          <Inspector note={inspection} count={selected.size} onRespell={() => exec({ cmd: "respell", ids: ids() })} />
          <LayersPanel layers={layers} onChange={setLayers} />
        </aside>
      </div>
      {paletteOpen && (
        <Palette
          commands={commands}
          textHelp={TEXT_HELP}
          onText={(line) => score.text(line, ids(), scrollTick.current).then(take).catch(fail)}
          onClose={() => setPaletteOpen(false)}
        />
      )}
      {audioOpen && <AudioPanel opened={opened} onOpened={setOpened} onClose={() => setAudioOpen(false)} />}
      <footer className="status">
        <span className={step ? "status-step" : undefined}>{stepText ?? selectionText}</span>
        <span>Grid {grid.label} · Ctrl while dragging turns snap off</span>
        <span className="spacer" />
        {message && <span className="status-message">{message}</span>}
        {status?.state === "failed" && (
          <button type="button" className="status-button" onClick={() => engine.start().then(setStatus)}>
            Restart engine
          </button>
        )}
        <button
          type="button"
          className="status-button"
          aria-expanded={audioOpen}
          title={status?.detail ?? (info ? `GridScore ${info.version}` : "Audio output and test tone")}
          onClick={() => setAudioOpen((v) => !v)}
        >
          <span className={`dot dot-${status?.state ?? "none"}`} aria-hidden="true" />
          {describeStatus(status, opened)}
        </button>
      </footer>
    </div>
  );
}
