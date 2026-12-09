import { describe, expect, it } from "vitest";
import {
  GUTTER,
  LEAD,
  firstVisible,
  gridDivisions,
  gutterFor,
  gridLabel,
  gridLines,
  tickAt,
  xOf,
  yOf,
  zoomAt,
  ZOOM_MAX,
  ZOOM_MIN,
  type Viewport,
} from "./geometry";

const TPQ = 960;
const v: Viewport = { gutter: GUTTER, scrollTick: 0, pxPerQuarter: 90, width: 1200, height: 600 };

describe("geometry", () => {
  it("grand staff middle C meets between the staves", () => {
    // Treble middle C is position -6, bass middle C is +6: same y.
    expect(yOf(0, -6)).toBe(yOf(1, 6));
  });

  it("x and tick are inverses", () => {
    expect(xOf(0, v, TPQ)).toBe(GUTTER + LEAD);
    expect(xOf(TPQ, v, TPQ)).toBe(GUTTER + LEAD + 90);
    expect(tickAt(xOf(4321, v, TPQ), v, TPQ)).toBeCloseTo(4321);
  });

  it("grid follows the zoom: quarters, eighths, sixteenths, 32nds", () => {
    expect(gridDivisions(40)).toBe(1);
    expect(gridDivisions(60)).toBe(2);
    expect(gridDivisions(120)).toBe(4);
    expect(gridDivisions(240)).toBe(8);
    expect(gridDivisions(ZOOM_MAX)).toBe(8);
    expect(gridDivisions(ZOOM_MIN)).toBe(1);
    expect(gridLabel(120)).toBe("1/16");
  });

  it("gutter grows with the key signature", () => {
    expect(gutterFor(1)).toBe(GUTTER);
    expect(gutterFor(7)).toBeGreaterThan(gutterFor(1));
  });

  it("grid line strengths", () => {
    const lines = gridLines(0, 2 * TPQ, TPQ, 120, [0, 4 * TPQ]);
    expect(lines.map((l) => l.strength)).toEqual(["bar", "fine", "half", "fine", "beat", "fine", "half", "fine"]);
  });

  it("odd bar lines are drawn even off the grid", () => {
    const lines = gridLines(0, 3 * TPQ, TPQ, 40, [0, 1680]);
    expect(lines.some((l) => l.tick === 1680 && l.strength === "bar")).toBe(true);
  });

  it("zoom keeps the tick under the pointer", () => {
    const anchor = 700;
    const before = tickAt(anchor, v, TPQ);
    const z = zoomAt(v, TPQ, 2, anchor);
    expect(z.pxPerQuarter).toBe(180);
    expect(tickAt(anchor, z, TPQ)).toBeCloseTo(before);
    expect(zoomAt(v, TPQ, 1000, anchor).pxPerQuarter).toBe(ZOOM_MAX);
    expect(zoomAt(v, TPQ, 0.001, anchor).scrollTick).toBeGreaterThanOrEqual(0);
  });

  it("finds the first visible note", () => {
    const starts = [0, 0, 480, 960, 1920];
    expect(firstVisible(starts, 0)).toBe(0);
    expect(firstVisible(starts, 500)).toBe(3);
    expect(firstVisible(starts, 99999)).toBe(5);
  });
});
