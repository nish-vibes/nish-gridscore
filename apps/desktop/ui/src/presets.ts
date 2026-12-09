// Workspace presets (F1 to F4). Phase 8 gives each one a real panel layout.
export type PresetId = "transcribe" | "edit" | "engrave" | "mix";

export interface Preset {
  id: PresetId;
  key: "F1" | "F2" | "F3" | "F4";
  label: string;
}

export const PRESETS: readonly Preset[] = [
  { id: "transcribe", key: "F1", label: "Transcribe" },
  { id: "edit", key: "F2", label: "Edit" },
  { id: "engrave", key: "F3", label: "Engrave" },
  { id: "mix", key: "F4", label: "Mix" },
];

export function presetForKey(key: string): Preset | undefined {
  return PRESETS.find((p) => p.key === key);
}
