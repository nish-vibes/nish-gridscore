import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { PRESETS, presetForKey, type PresetId } from "./presets";
import { AudioPanel } from "./AudioPanel";
import { describeStatus, engine, type EngineStatus, type Opened } from "./engine";
import { EditView } from "./views/edit/EditView";
import { LayersPanel } from "./views/edit/LayersPanel";
import { loadView, openExample } from "./views/edit/source";
import { DEFAULT_LAYERS, type Layer, type NoteView, type ScoreView } from "./views/edit/types";

interface AppInfo {
  version: string;
  protocol: number;
}

export function App() {
  const [preset, setPreset] = useState<PresetId>("edit");
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [status, setStatus] = useState<EngineStatus | null>(null);
  const [opened, setOpened] = useState<Opened | null>(null);
  const [audioOpen, setAudioOpen] = useState(false);
  const [view, setView] = useState<ScoreView | null>(null);
  const [layers, setLayers] = useState<Layer[]>(DEFAULT_LAYERS);
  const [selected, setSelected] = useState<Set<number>>(new Set());
  const [grid, setGrid] = useState("1/8");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    loadView()
      .then(setView)
      .catch((e) => setError(String(e)));
  }, []);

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
      .catch(() => setInfo(null)); // plain browser (pnpm dev without Tauri)
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const p = presetForKey(e.key);
      if (p) {
        e.preventDefault();
        setPreset(p.id);
      }
      if (e.key === "Escape") setSelected(new Set());
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const onSelect = useCallback((id: number | null, additive: boolean) => {
    setSelected((prev) => {
      if (id === null) return additive ? prev : new Set();
      const next = new Set(additive ? prev : []);
      if (additive && prev.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }, []);

  const notesById = useMemo(() => {
    const m = new Map<number, NoteView>();
    view?.staves.forEach((s) => s.notes.forEach((n) => m.set(n.id, n)));
    return m;
  }, [view]);

  const selectionText = useMemo(() => {
    if (selected.size === 0) return "Nothing selected";
    if (selected.size > 1) return `${selected.size} notes selected`;
    const n = notesById.get([...selected][0]);
    return n ? `${n.name} · MIDI ${n.midi} · velocity ${n.vel} · ${n.len} ticks` : "1 note selected";
  }, [selected, notesById]);

  const open = (name: "sketch" | "stress" | "empty") =>
    openExample(name)
      .then((v) => {
        setView(v);
        setSelected(new Set());
      })
      .catch((e) => setError(String(e)));

  return (
    <div className="app">
      <header className="header">
        <h1 className="title">GridScore</h1>
        <span className="file">{view ? `${view.title}.nishgrid` : ""}</span>
        <nav className="presets" aria-label="Layout presets">
          {PRESETS.map((p) => (
            <button key={p.id} type="button" className="preset" aria-pressed={preset === p.id} onClick={() => setPreset(p.id)}>
              <span className="kbd">{p.key}</span>
              {p.label}
            </button>
          ))}
        </nav>
        <span className="spacer" />
        <div className="examples" aria-label="Example scores">
          <button type="button" className="ghost" onClick={() => open("sketch")}>
            Sketch
          </button>
          <button type="button" className="ghost" onClick={() => open("stress")}>
            1,000 bars
          </button>
          <button type="button" className="ghost" onClick={() => open("empty")}>
            Empty
          </button>
        </div>
      </header>
      <div className="workspace">
        <main className="stage">
          {view ? (
            <EditView view={view} layers={layers} selected={selected} onSelect={onSelect} onGrid={setGrid} />
          ) : (
            <p className="stage-note">{error ?? "Loading the score…"}</p>
          )}
        </main>
        <aside className="side">
          <LayersPanel layers={layers} onChange={setLayers} />
        </aside>
      </div>
      {audioOpen && <AudioPanel opened={opened} onOpened={setOpened} onClose={() => setAudioOpen(false)} />}
      <footer className="status">
        <span>{selectionText}</span>
        <span>Grid {grid}</span>
        <span className="spacer" />
        <span className="hint">Hover a beat to reveal actual timing · hold S for the whole view · Ctrl + scroll to zoom</span>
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
