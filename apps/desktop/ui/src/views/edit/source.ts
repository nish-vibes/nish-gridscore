// Where the score view comes from: the Rust core through Tauri, or a fixture in a plain browser.
import { invoke } from "@tauri-apps/api/core";
import sketch from "./fixtures/sketch.view.json";
import type { ScoreView } from "./types";

export function inTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function loadView(): Promise<ScoreView> {
  if (!inTauri()) return sketch as unknown as ScoreView;
  return JSON.parse(await invoke<string>("score_view")) as ScoreView;
}

export async function openExample(name: "sketch" | "stress" | "empty"): Promise<ScoreView> {
  if (!inTauri()) return sketch as unknown as ScoreView;
  return JSON.parse(await invoke<string>("score_open_example", { name })) as ScoreView;
}
