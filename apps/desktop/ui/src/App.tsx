import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { PRESETS, presetForKey, type PresetId } from "./presets";

interface AppInfo {
  version: string;
  protocol: number;
}

// The shell only. The Edit view arrives in Phase 2; the engine link in the next piece of Phase 0.
export function App() {
  const [preset, setPreset] = useState<PresetId>("edit");
  const [info, setInfo] = useState<AppInfo | null>(null);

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
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  return (
    <div className="app">
      <header className="header">
        <h1 className="title">GridScore</h1>
        <span className="file">Untitled sketch.nishgrid</span>
        <nav className="presets" aria-label="Layout presets">
          {PRESETS.map((p) => (
            <button
              key={p.id}
              type="button"
              className="preset"
              aria-pressed={preset === p.id}
              onClick={() => setPreset(p.id)}
            >
              <span className="kbd">{p.key}</span>
              {p.label}
            </button>
          ))}
        </nav>
        <span className="spacer" />
      </header>
      <main className="stage">
        <p className="stage-note">
          <span className="label">{preset} preset</span>
          <br />
          The score and MIDI overlay arrive in Phase 2. This is the app shell with the JAMM Lux theme.
        </p>
      </main>
      <footer className="status">
        <span>{info ? `GridScore ${info.version}` : "GridScore (browser preview)"}</span>
        <span>Engine: not started</span>
        <span className="spacer" />
        <span>{info ? `Engine protocol ${info.protocol}` : ""}</span>
      </footer>
    </div>
  );
}
