import { useEffect, useState } from "react";
import { engine, groupDevices, type Device, type Opened } from "./engine";

interface Props {
  opened: Opened | null;
  onOpened: (o: Opened) => void;
  onClose: () => void;
}

const key = (d: Device) => `${d.driver}\u0000${d.name}`;

// Phase 0 audio setup: pick an output, open it, play a test tone.
export function AudioPanel({ opened, onOpened, onClose }: Props) {
  const [devices, setDevices] = useState<Device[]>([]);
  const [choice, setChoice] = useState<string>("");
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);

  const refresh = () => {
    setMessage(null);
    engine
      .listDevices()
      .then((list) => {
        setDevices(list);
        const current = list.find((d) => opened && d.driver === opened.driver && d.name === opened.device);
        setChoice(current ? key(current) : list[0] ? key(list[0]) : "");
        if (list.length === 0) setMessage("No audio outputs found.");
      })
      .catch((e) => setMessage(String(e)));
  };

  useEffect(refresh, []); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  const selected = devices.find((d) => key(d) === choice);

  const run = async (f: () => Promise<void>) => {
    setBusy(true);
    setMessage(null);
    try {
      await f();
    } catch (e) {
      setMessage(String(e));
    } finally {
      setBusy(false);
    }
  };

  const open = () =>
    run(async () => {
      if (!selected) return;
      onOpened(await engine.openDevice(selected));
    });

  const tone = () =>
    run(async () => {
      const isOpen = opened && selected && opened.driver === selected.driver && opened.device === selected.name;
      if (selected && !isOpen) onOpened(await engine.openDevice(selected));
      await engine.testTone(440, 1500);
      setMessage("Playing A4 (440 Hz) for 1.5 seconds.");
    });

  return (
    <section className="audio-panel" role="dialog" aria-label="Audio output">
      <div className="audio-row">
        <span className="label">Audio output</span>
        <span className="spacer" />
        <button type="button" className="ghost" onClick={refresh} disabled={busy}>
          Refresh
        </button>
        <button type="button" className="ghost" onClick={onClose} aria-label="Close audio settings">
          Close
        </button>
      </div>
      <select className="select" value={choice} onChange={(e) => setChoice(e.target.value)} disabled={busy || devices.length === 0}>
        {groupDevices(devices).map(([driver, list]) => (
          <optgroup key={driver} label={driver}>
            {list.map((d) => (
              <option key={key(d)} value={key(d)}>
                {d.name}
              </option>
            ))}
          </optgroup>
        ))}
      </select>
      <div className="audio-row">
        <button type="button" className="outline" onClick={open} disabled={busy || !selected}>
          Use this output
        </button>
        <button type="button" className="primary" onClick={tone} disabled={busy}>
          Play test tone
        </button>
      </div>
      {message && <p className="audio-message">{message}</p>}
    </section>
  );
}
