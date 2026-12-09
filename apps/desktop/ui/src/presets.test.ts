import { describe, expect, it } from "vitest";
import { PRESETS, presetForKey } from "./presets";

describe("presets", () => {
  it("maps F1 to F4 to the four presets in order", () => {
    expect(PRESETS.map((p) => p.id)).toEqual(["transcribe", "edit", "engrave", "mix"]);
    expect(presetForKey("F2")?.id).toBe("edit");
  });

  it("ignores other keys", () => {
    expect(presetForKey("F5")).toBeUndefined();
    expect(presetForKey("a")).toBeUndefined();
  });
});
