// Typed wrappers around the engine commands in src-tauri/src/engine.rs.
import { invoke } from "@tauri-apps/api/core";

export type EngineState = "not-started" | "running" | "failed" | "stopped";

export interface EngineStatus {
  state: EngineState;
  detail: string | null;
  starts: number;
}

export interface Device {
  driver: string;
  name: string;
}

export interface Opened {
  driver: string;
  device: string;
  sampleRate: number;
  bufferSize: number;
}

export const engine = {
  status: () => invoke<EngineStatus>("engine_status"),
  start: () => invoke<EngineStatus>("engine_start"),
  listDevices: () => invoke<Device[]>("engine_list_devices"),
  openDevice: (d: Device) => invoke<Opened>("engine_open_device", { driver: d.driver, device: d.name }),
  testTone: (frequencyHz = 440, durationMs = 1500) => invoke<void>("engine_test_tone", { frequencyHz, durationMs }),
};

/** Status bar text for the engine. */
export function describeStatus(s: EngineStatus | null, opened: Opened | null): string {
  if (!s) return "Engine: no connection";
  switch (s.state) {
    case "running":
      return opened ? `${opened.driver} · ${formatRate(opened.sampleRate)} · ${opened.bufferSize} samples` : "Engine ready";
    case "not-started":
      return "Engine starting";
    case "failed":
      return "Engine stopped after repeated failures";
    case "stopped":
      return "Engine off";
  }
}

export function formatRate(hz: number): string {
  return hz % 1000 === 0 ? `${hz / 1000} kHz` : `${(hz / 1000).toFixed(1)} kHz`;
}

/** Devices grouped by driver, ASIO first (lowest latency), keeping each driver's order. */
export function groupDevices(devices: Device[]): [string, Device[]][] {
  const groups = new Map<string, Device[]>();
  for (const d of devices) {
    const list = groups.get(d.driver) ?? [];
    list.push(d);
    groups.set(d.driver, list);
  }
  return [...groups.entries()].sort(([a], [b]) => (a === "ASIO" ? -1 : b === "ASIO" ? 1 : 0));
}
