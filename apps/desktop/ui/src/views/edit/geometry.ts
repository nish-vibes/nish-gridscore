// Geometry of the Edit view. Pure functions: no DOM, so they are easy to test.

/** Pixels per staff position (half a staff space). A staff space is 24 px. */
export const ROW = 12;
export const SPACE = 2 * ROW;
/** Bravura is drawn at 4 staff spaces per em, as SMuFL requires. */
export const GLYPH_SIZE = 4 * SPACE;
/** Default width of the fixed area on the left with clef, key and time signature. */
export const GUTTER = 164;

/** Gutter width for a key signature with this many accidentals. */
export function gutterFor(keyAccidentals: number): number {
  // Key signature starts at x = 86, 22 px per accidental, then the time signature and some room.
  return Math.max(GUTTER, 142 + 22 * keyAccidentals);
}
/** Distance between the middle lines of two staves in a grand staff (middle C meets in between). */
export const STAFF_GAP = 12 * ROW;
/** Height of the bar-number ruler at the top of the canvas. */
export const RULER = 28;
/** Middle line of the first staff, from the top of the canvas (room for ledger lines above). */
export const FIRST_MIDDLE = RULER + 108;
/** Space between the gutter and tick 0, so the first notes are not squeezed against the clef. */
export const LEAD = 16;
/** Minimum pixels between two grid lines. */
export const MIN_GRID_PX = 28;

export const ZOOM_MIN = 24;
export const ZOOM_MAX = 480;

export interface Viewport {
  /** Width of the fixed area on the left; the score area starts here. */
  gutter: number;
  /** Tick at the left edge of the score area. */
  scrollTick: number;
  /** Pixels per quarter note. */
  pxPerQuarter: number;
  /** Width and height of the canvas in CSS pixels. */
  width: number;
  height: number;
}

export function middleY(staffIndex: number): number {
  return FIRST_MIDDLE + staffIndex * STAFF_GAP;
}

export function yOf(staffIndex: number, position: number): number {
  return middleY(staffIndex) - position * ROW;
}

export function pxPerTick(v: Viewport, tpq: number): number {
  return v.pxPerQuarter / tpq;
}

export function xOf(tick: number, v: Viewport, tpq: number): number {
  return v.gutter + LEAD + (tick - v.scrollTick) * pxPerTick(v, tpq);
}

export function tickAt(x: number, v: Viewport, tpq: number): number {
  return v.scrollTick + (x - v.gutter - LEAD) / pxPerTick(v, tpq);
}

/** Ticks visible in the score area, as [start, end). */
export function visibleTicks(v: Viewport, tpq: number): [number, number] {
  return [tickAt(v.gutter, v, tpq), tickAt(v.width, v, tpq)];
}

/**
 * Grid divisions per quarter note at this zoom: the finest of quarters, eighths, sixteenths
 * and 32nds that keeps grid lines at least MIN_GRID_PX apart.
 */
export function gridDivisions(pxPerQuarter: number): number {
  let best = 1;
  for (const d of [1, 2, 4, 8]) {
    if (pxPerQuarter / d >= MIN_GRID_PX) best = d;
  }
  return best;
}

/** "1/16" for the status bar. */
export function gridLabel(pxPerQuarter: number): string {
  return `1/${gridDivisions(pxPerQuarter) * 4}`;
}

export type GridStrength = "bar" | "beat" | "half" | "fine";

/** Grid lines in [start, end): tick and strength. Bar lines come from the measures. */
export function gridLines(
  start: number,
  end: number,
  tpq: number,
  pxPerQuarter: number,
  measureStarts: number[],
): { tick: number; strength: GridStrength }[] {
  const div = gridDivisions(pxPerQuarter);
  const step = tpq / div;
  const bars = new Set(measureStarts);
  const out: { tick: number; strength: GridStrength }[] = [];
  const first = Math.max(0, Math.floor(start / step) * step);
  for (let t = first; t < end; t += step) {
    let strength: GridStrength = "fine";
    if (bars.has(t)) strength = "bar";
    else if (t % tpq === 0) strength = "beat";
    else if (div >= 4 && t % (tpq / 2) === 0) strength = "half";
    out.push({ tick: t, strength });
  }
  // Bar lines that do not fall on the grid (odd meters) are still drawn.
  for (const b of measureStarts) {
    if (b >= start && b < end && b % step !== 0) out.push({ tick: b, strength: "bar" });
  }
  return out;
}

/** Zoom around an anchor x so the tick under the pointer stays put. */
export function zoomAt(v: Viewport, tpq: number, factor: number, anchorX: number): Viewport {
  const anchorTick = tickAt(anchorX, v, tpq);
  const pxPerQuarter = Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, v.pxPerQuarter * factor));
  const scrollTick = Math.max(0, anchorTick - ((anchorX - v.gutter - LEAD) * tpq) / pxPerQuarter);
  return { ...v, pxPerQuarter, scrollTick };
}

/** Index of the first note that could be visible from `tick` on, given notes sorted by start. */
export function firstVisible(starts: ArrayLike<number>, tick: number): number {
  let lo = 0;
  let hi = starts.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (starts[mid] < tick) lo = mid + 1;
    else hi = mid;
  }
  return lo;
}

/** Bar opacity from velocity when the Velocity layer is on. */
export function barOpacity(velocity: number, velocityLayer: boolean): number {
  return velocityLayer ? 0.4 + (velocity / 127) * 0.6 : 1;
}
