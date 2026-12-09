import { describe, expect, it } from "vitest";
import { reorder } from "./LayersPanel";

describe("reorder", () => {
  it("moves an item down and up", () => {
    expect(reorder(["a", "b", "c", "d"], 0, 2)).toEqual(["b", "c", "a", "d"]);
    expect(reorder(["a", "b", "c", "d"], 3, 0)).toEqual(["d", "a", "b", "c"]);
  });

  it("leaves the input untouched", () => {
    const list = ["a", "b"];
    reorder(list, 0, 1);
    expect(list).toEqual(["a", "b"]);
  });
});
