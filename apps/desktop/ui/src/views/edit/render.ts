// Canvas 2D renderer for the Edit view. Draws only what is on screen.
//
// Glyphs come from Bravura (SMuFL) at 4 staff spaces per em, so a glyph's baseline sits on the
// staff position it belongs to. Anchors and sizes below are from Bravura's metadata, in spaces.

import {
  GLYPH_SIZE,
  RULER,
  ROW,
  SPACE,
  barOpacity,
  firstVisible,
  gridLines,
  middleY,
  visibleTicks,
  xOf,
  yOf,
  type GridStrength,
  type Viewport,
} from "./geometry";
import type { AccCode, ClefView, LayerId, NoteView, ScoreView, StaffView } from "./types";

export const GLYPH = {
  gClef: "",
  cClef: "",
  fClef: "",
  timeSig0: 0xe080,
  noteheadWhole: "",
  noteheadHalf: "",
  noteheadBlack: "",
  dot: "",
  flagUp: ["", "", "", "", ""],
  flagDown: ["", "", "", "", ""],
  parenLeft: "",
  parenRight: "",
  ped: "",
} as const;

const ACC_GLYPH: Record<AccCode, string> = { bb: "", b: "", n: "", "#": "", x: "" };
const ACC_WIDTH: Record<AccCode, number> = { bb: 1.644, b: 0.904, n: 0.672, "#": 0.996, x: 0.988 };
const MARK_TEXT: Record<string, string> = { "#": "♯", b: "♭", x: "𝄪", bb: "𝄫" };

/** Notehead widths in spaces. */
const HEAD_WIDTH = { black: 1.18, half: 1.18, whole: 1.688 } as const;
const STEM_THICKNESS = 0.12 * SPACE;
const STEM_ANCHOR_Y = 0.168 * SPACE;

export interface Palette {
  ground: string;
  ink: string;
  staffLine: string;
  bar: string;
  accent: string;
  grid: Record<GridStrength, string>;
  barText: string;
  ghost: string;
  hover: string;
}

export const DEFAULT_PALETTE: Palette = {
  ground: "#0D0D0D",
  ink: "#FAF8F6",
  staffLine: "rgba(250,248,246,0.55)",
  bar: "#FFB985",
  accent: "#FE8B48",
  grid: { bar: "rgba(250,248,246,0.55)", beat: "rgba(250,248,246,0.32)", half: "rgba(250,248,246,0.2)", fine: "rgba(250,248,246,0.13)" },
  barText: "#0D0D0D",
  ghost: "#FAF8F6",
  hover: "rgba(250,248,246,0.04)",
};

/** A drag in progress: the dragged notes are drawn moved, before the edit is sent. */
export interface DragPreview {
  ids: Set<number>;
  dTicks: number;
  dRows: number;
  dLen: number;
}

/** Step input caret. */
export interface Caret {
  staffIndex: number;
  tick: number;
  len: number;
}

export interface RenderState {
  view: ScoreView;
  viewport: Viewport;
  layers: Record<LayerId, boolean>;
  /** Layer ids from front to back (the Layers panel order). */
  order: LayerId[];
  selected: Set<number>;
  /** Tick range under the pointer (one beat) for Reveal actual, or null. */
  revealRange: [number, number] | null;
  drag?: DragPreview | null;
  caret?: Caret | null;
  /** Playback position in ticks, or null when stopped. */
  playhead?: number | null;
}

/** A note as drawn: moved by a drag preview when it is being dragged. */
function shown(n: NoteView, s: RenderState): NoteView {
  const d = s.drag;
  if (!d || !d.ids.has(n.id) || (d.dTicks === 0 && d.dRows === 0 && d.dLen === 0)) return n;
  const pos = n.pos + d.dRows;
  const stem = n.stem === undefined ? undefined : pos < 0 ? Math.max(7, -pos) : -Math.max(7, pos);
  return { ...n, t: Math.max(0, n.t + d.dTicks), pos, len: Math.max(s.view.tpq / 8, n.len + d.dLen), stem, ledgers: ledgerPositions(pos), acc: undefined, mark: undefined };
}

function ledgerPositions(pos: number): number[] {
  const out: number[] = [];
  for (let p = 6; p <= pos; p += 2) out.push(p);
  for (let p = -6; p >= pos; p -= 2) out.push(p);
  return out;
}

/** Starts of every note per staff, cached by view, for culling. */
const startsCache = new WeakMap<StaffView, Float64Array>();
function startsOf(staff: StaffView): Float64Array {
  let s = startsCache.get(staff);
  if (!s) {
    s = Float64Array.from(staff.notes, (n) => n.t);
    startsCache.set(staff, s);
  }
  return s;
}

/** Longest note per staff, so culling also finds long notes that started off screen. */
const longestCache = new WeakMap<StaffView, number>();
function longestOf(staff: StaffView): number {
  let l = longestCache.get(staff);
  if (l === undefined) {
    l = staff.notes.reduce((m, n) => Math.max(m, n.len), 0);
    longestCache.set(staff, l);
  }
  return l;
}

/** Calls `f` for each note that overlaps the visible ticks. */
export function forVisibleNotes(staff: StaffView, start: number, end: number, f: (n: NoteView) => void) {
  const starts = startsOf(staff);
  for (let i = firstVisible(starts, start - longestOf(staff)); i < staff.notes.length; i++) {
    const n = staff.notes[i];
    if (n.t >= end) break;
    if (n.t + n.len > start) f(n);
  }
}

function glyph(ctx: CanvasRenderingContext2D, text: string, x: number, y: number, color: string, size = GLYPH_SIZE) {
  ctx.fillStyle = color;
  ctx.font = `${size}px Bravura`;
  ctx.fillText(text, x, y);
}

function clefGlyph(c: ClefView): { text: string; position: number } {
  // The glyph's baseline sits on the clef's line.
  const position = (c.line - 3) * 2;
  if (c.sign === "G") return { text: GLYPH.gClef, position };
  if (c.sign === "F") return { text: GLYPH.fClef, position };
  return { text: GLYPH.cClef, position };
}

function timeSigDigits(n: number): string {
  return String(n)
    .split("")
    .map((d) => String.fromCharCode(GLYPH.timeSig0 + Number(d)))
    .join("");
}

/** The fixed area on the left: system line, clefs, key signatures, time signature. */
function drawGutter(ctx: CanvasRenderingContext2D, s: RenderState, p: Palette) {
  const { view, viewport } = s;
  ctx.fillStyle = p.ground;
  ctx.fillRect(0, 0, viewport.gutter, viewport.height);
  const staves = view.staves;
  if (staves.length === 0) return;
  ctx.fillStyle = p.ink;
  // System line joining the staves.
  ctx.fillRect(6, yOf(0, 4), 3, yOf(staves.length - 1, -4) - yOf(0, 4));
  const meter = view.measures[0]?.meter ?? [4, 4];
  staves.forEach((staff, i) => {
    for (const pos of [-4, -2, 0, 2, 4]) {
      ctx.fillStyle = p.staffLine;
      ctx.fillRect(6, yOf(i, pos) - 1, viewport.gutter - 6, 2);
    }
    const clef = clefGlyph(staff.clefs[0]?.clef ?? { sign: "G", line: 2, octave: 0 });
    glyph(ctx, clef.text, 16, yOf(i, clef.position), p.ink);
    let x = 86;
    for (const [acc, pos] of staff.keysig) {
      glyph(ctx, ACC_GLYPH[acc], x, yOf(i, pos), p.ink);
      x += 22;
    }
    const tx = Math.max(x + 8, 118);
    glyph(ctx, timeSigDigits(meter[0]), tx, yOf(i, 2), p.ink);
    glyph(ctx, timeSigDigits(meter[1]), tx, yOf(i, -2), p.ink);
  });
}

/** Bar numbers along the top. */
function drawRuler(ctx: CanvasRenderingContext2D, s: RenderState, p: Palette) {
  const { view, viewport } = s;
  const [start, end] = visibleTicks(viewport, view.tpq);
  ctx.fillStyle = p.grid.fine;
  ctx.fillRect(0, RULER - 1, viewport.width, 1);
  ctx.fillStyle = p.ink;
  ctx.font = "600 13px Manrope Variable, Manrope, sans-serif";
  ctx.textBaseline = "middle";
  view.measures.forEach((m, i) => {
    if (m.start + m.len < start || m.start > end) return;
    ctx.fillText(String(i + 1), xOf(m.start, viewport, view.tpq) + 6, RULER / 2);
  });
  ctx.textBaseline = "alphabetic";
}

function drawStaffLines(ctx: CanvasRenderingContext2D, s: RenderState, p: Palette) {
  const { viewport, view } = s;
  ctx.fillStyle = p.staffLine;
  view.staves.forEach((_, i) => {
    for (const pos of [-4, -2, 0, 2, 4]) ctx.fillRect(viewport.gutter, yOf(i, pos) - 1, viewport.width - viewport.gutter, 2);
  });
}

function drawGrid(ctx: CanvasRenderingContext2D, s: RenderState, p: Palette) {
  const { view, viewport } = s;
  const [start, end] = visibleTicks(viewport, view.tpq);
  const top = yOf(0, 4);
  const bottom = yOf(view.staves.length - 1, -4);
  const lines = gridLines(start, end, view.tpq, viewport.pxPerQuarter, view.measures.map((m) => m.start));
  for (const l of lines) {
    const x = Math.round(xOf(l.tick, viewport, view.tpq));
    ctx.fillStyle = p.grid[l.strength];
    ctx.fillRect(x, top, l.strength === "bar" ? 2 : 1, bottom - top);
  }
  if (s.revealRange) {
    const [a, b] = s.revealRange;
    ctx.fillStyle = p.hover;
    ctx.fillRect(xOf(a, viewport, view.tpq), 0, xOf(b, viewport, view.tpq) - xOf(a, viewport, view.tpq), viewport.height);
  }
}

function barWidth(n: NoteView, s: RenderState): number {
  return Math.max(HEAD_WIDTH[n.head] * SPACE, (n.len * s.viewport.pxPerQuarter) / s.view.tpq - 4);
}

/** The MIDI bar: the notehead's own shape at the start, then a straight bar one space tall. */
function drawBar(ctx: CanvasRenderingContext2D, n: NoteView, staffIndex: number, s: RenderState, p: Palette) {
  const x = xOf(n.t, s.viewport, s.view.tpq) + 1;
  const y = yOf(staffIndex, n.pos);
  const w = barWidth(n, s);
  ctx.globalAlpha = barOpacity(n.vel, s.layers.velocity);
  ctx.fillStyle = p.bar;
  const r = SPACE / 2;
  ctx.beginPath();
  ctx.moveTo(x + 14, y - r);
  ctx.lineTo(x + w - r, y - r);
  ctx.arc(x + w - r, y, r, -Math.PI / 2, Math.PI / 2);
  ctx.lineTo(x + 14, y + r);
  ctx.closePath();
  ctx.fill();
  if (n.head === "whole") {
    ctx.save();
    ctx.translate(x, y);
    ctx.scale(HEAD_WIDTH.whole / HEAD_WIDTH.black, 1);
    glyph(ctx, GLYPH.noteheadBlack, 0, 0, p.bar);
    ctx.restore();
  } else {
    glyph(ctx, GLYPH.noteheadBlack, x, y, p.bar);
  }
  if (n.mark && w > 48) {
    ctx.fillStyle = p.barText;
    ctx.font = "700 13px Manrope Variable, Manrope, sans-serif";
    ctx.textBaseline = "middle";
    ctx.fillText(MARK_TEXT[n.mark], x + 34, y + 1);
    ctx.textBaseline = "alphabetic";
  }
  ctx.globalAlpha = 1;
}

/** Dashed outline at the played timing, for Reveal actual. */
function drawGhost(ctx: CanvasRenderingContext2D, n: NoteView, staffIndex: number, s: RenderState, p: Palette) {
  if (!n.played) return;
  const [startOff, lenOff] = n.played;
  const x = xOf(n.t + startOff, s.viewport, s.view.tpq) + 1;
  const w = Math.max(SPACE, ((n.len + lenOff) * s.viewport.pxPerQuarter) / s.view.tpq - 4);
  const y = yOf(staffIndex, n.pos);
  ctx.strokeStyle = p.ghost;
  ctx.lineWidth = 1.5;
  ctx.setLineDash([4, 3]);
  ctx.beginPath();
  ctx.roundRect(x + 0.75, y - SPACE / 2 + 0.75, w - 1.5, SPACE - 1.5, SPACE / 2);
  ctx.stroke();
  ctx.setLineDash([]);
}

function drawNote(ctx: CanvasRenderingContext2D, n: NoteView, staffIndex: number, s: RenderState, p: Palette) {
  const x = xOf(n.t, s.viewport, s.view.tpq) + 1;
  const y = yOf(staffIndex, n.pos);
  const headW = HEAD_WIDTH[n.head] * SPACE;
  // Ledger lines.
  ctx.fillStyle = p.ink;
  for (const l of n.ledgers ?? []) ctx.fillRect(x - 0.4 * SPACE, yOf(staffIndex, l) - 1, headW + 0.8 * SPACE, 2);
  // Notehead.
  const head = n.head === "whole" ? GLYPH.noteheadWhole : n.head === "half" ? GLYPH.noteheadHalf : GLYPH.noteheadBlack;
  glyph(ctx, head, x, y, p.ink);
  // Stem and flags.
  if (n.stem) {
    const up = n.stem > 0;
    const len = Math.abs(n.stem) * ROW;
    if (up) {
      const sx = x + headW - STEM_THICKNESS;
      ctx.fillRect(sx, y - len, STEM_THICKNESS, len - STEM_ANCHOR_Y);
      if (n.flags) glyph(ctx, GLYPH.flagUp[Math.min(n.flags, 4)], sx, y - len, p.ink);
    } else {
      ctx.fillRect(x, y + STEM_ANCHOR_Y, STEM_THICKNESS, len - STEM_ANCHOR_Y);
      if (n.flags) glyph(ctx, GLYPH.flagDown[Math.min(n.flags, 4)], x, y + len, p.ink);
    }
  }
  // Augmentation dots: in the space above when the note sits on a line.
  if (n.dots) {
    const dotY = yOf(staffIndex, n.pos % 2 === 0 ? n.pos + 1 : n.pos);
    for (let d = 0; d < n.dots; d++) glyph(ctx, GLYPH.dot, x + headW + 0.35 * SPACE + d * 0.6 * SPACE, dotY, p.ink);
  }
  // Accidental, bracketed when it is a courtesy one.
  if (n.acc) {
    const w = ACC_WIDTH[n.acc] * SPACE;
    if (n.courtesy) {
      const pw = 0.564 * SPACE;
      glyph(ctx, GLYPH.parenRight, x - 0.2 * SPACE - pw, y, p.ink);
      glyph(ctx, ACC_GLYPH[n.acc], x - 0.2 * SPACE - pw - w, y, p.ink);
      glyph(ctx, GLYPH.parenLeft, x - 0.2 * SPACE - 2 * pw - w, y, p.ink);
    } else {
      glyph(ctx, ACC_GLYPH[n.acc], x - 0.25 * SPACE - w, y, p.ink);
    }
  }
  // Selection ring.
  if (s.selected.has(n.id)) {
    ctx.strokeStyle = p.ground;
    ctx.lineWidth = 3;
    ctx.beginPath();
    ctx.ellipse(x + headW / 2, y, headW / 2 + 4, SPACE / 2 + 4, 0, 0, Math.PI * 2);
    ctx.stroke();
    ctx.strokeStyle = p.accent;
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.ellipse(x + headW / 2, y, headW / 2 + 6, SPACE / 2 + 6, 0, 0, Math.PI * 2);
    ctx.stroke();
  }
}

/** Draws the whole visible view. The canvas must already be scaled for device pixels. */
export function draw(ctx: CanvasRenderingContext2D, s: RenderState, p: Palette = DEFAULT_PALETTE) {
  const { view, viewport } = s;
  ctx.fillStyle = p.ground;
  ctx.fillRect(0, 0, viewport.width, viewport.height);
  ctx.textBaseline = "alphabetic";

  ctx.save();
  ctx.beginPath();
  ctx.rect(viewport.gutter, 0, viewport.width - viewport.gutter, viewport.height);
  ctx.clip();
  drawGrid(ctx, s, p);
  drawStaffLines(ctx, s, p);

  drawRuler(ctx, s, p);

  const [start, end] = visibleTicks(viewport, view.tpq);
  const margin = (2 * SPACE * view.tpq) / viewport.pxPerQuarter; // accidentals poke left of the note
  const painters: Partial<Record<LayerId, () => void>> = {
    bars: () => view.staves.forEach((staff, i) => forVisibleNotes(staff, start, end + margin, (n) => drawBar(ctx, shown(n, s), i, s, p))),
    reveal: () =>
      view.staves.forEach((staff, i) =>
        forVisibleNotes(staff, start, end, (n) => {
          if (s.layers.reveal || (s.revealRange && n.t >= s.revealRange[0] && n.t < s.revealRange[1])) drawGhost(ctx, n, i, s, p);
        }),
      ),
    score: () => view.staves.forEach((staff, i) => forVisibleNotes(staff, start, end + margin, (n) => drawNote(ctx, shown(n, s), i, s, p))),
  };
  // A drag can move notes past the visible range; widen it while dragging.
  if (s.drag) {
    const extra = Math.abs(s.drag.dTicks) + Math.abs(s.drag.dLen);
    painters.bars = s.layers.bars ? () => view.staves.forEach((staff, i) => forVisibleNotes(staff, start - extra, end + margin + extra, (n) => drawBar(ctx, shown(n, s), i, s, p))) : undefined;
    painters.score = () => view.staves.forEach((staff, i) => forVisibleNotes(staff, start - extra, end + margin + extra, (n) => drawNote(ctx, shown(n, s), i, s, p)));
  }
  // Back to front: the last layer in the panel is drawn first.
  for (const id of [...s.order].reverse()) {
    if (id === "reveal") {
      // Ghosts show when the layer is on, or for the beat under the pointer.
      if (s.layers.bars && (s.layers.reveal || s.revealRange)) painters.reveal?.();
    } else if (s.layers[id]) {
      painters[id]?.();
    }
  }
  if (s.caret) drawCaret(ctx, s, p);
  if (s.playhead != null) drawPlayhead(ctx, s, p);
  ctx.restore();

  drawGutter(ctx, s, p);
}

/** Playback position: one thin line across every staff. */
function drawPlayhead(ctx: CanvasRenderingContext2D, s: RenderState, p: Palette) {
  const x = Math.round(xOf(s.playhead!, s.viewport, s.view.tpq)) + 0.5;
  ctx.fillStyle = p.accent;
  ctx.fillRect(x - 0.5, 0, 1.5, s.viewport.height);
}

/** Step input caret: an orange line where the next note goes, and a faint box as long as that note. */
function drawCaret(ctx: CanvasRenderingContext2D, s: RenderState, p: Palette) {
  const c = s.caret!;
  const x = xOf(c.tick, s.viewport, s.view.tpq);
  const w = (c.len * s.viewport.pxPerQuarter) / s.view.tpq;
  const top = yOf(c.staffIndex, 8);
  const bottom = yOf(c.staffIndex, -8);
  ctx.fillStyle = "rgba(254,139,72,0.12)";
  ctx.fillRect(x, top, w, bottom - top);
  ctx.fillStyle = p.accent;
  ctx.fillRect(x - 1, top, 3, bottom - top);
}

/** The note under a point: noteheads first, then bars. */
export function hitTest(s: RenderState, px: number, py: number): number | null {
  const { view, viewport } = s;
  if (px < viewport.gutter) return null;
  const [start, end] = visibleTicks(viewport, view.tpq);
  let best: number | null = null;
  let bestIsHead = false;
  view.staves.forEach((staff, i) => {
    forVisibleNotes(staff, start, end, (n) => {
      const x = xOf(n.t, viewport, view.tpq) + 1;
      const y = yOf(i, n.pos);
      if (py < y - SPACE / 2 || py > y + SPACE / 2) return;
      const headW = HEAD_WIDTH[n.head] * SPACE;
      const onHead = px >= x - 2 && px <= x + headW + 2;
      const onBar = s.layers.bars && px >= x && px <= x + barWidth(n, s);
      if (onHead && !bestIsHead) {
        best = n.id;
        bestIsHead = true;
      } else if (onBar && best === null) {
        best = n.id;
      }
    });
  });
  return best;
}

/** Total score height in CSS pixels for this many staves. */
export function scoreHeight(staves: number): number {
  return middleY(Math.max(0, staves - 1)) + 4 * ROW + 6 * ROW + 40;
}

/** The note whose bar ends under the point (within 8 px), for dragging its length. */
export function hitBarEnd(s: RenderState, px: number, py: number): number | null {
  const { view, viewport } = s;
  if (!s.layers.bars || px < viewport.gutter) return null;
  const [start, end] = visibleTicks(viewport, view.tpq);
  let found: number | null = null;
  view.staves.forEach((staff, i) => {
    forVisibleNotes(staff, start, end, (n) => {
      const y = yOf(i, n.pos);
      if (py < y - SPACE / 2 || py > y + SPACE / 2) return;
      const x = xOf(n.t, viewport, view.tpq) + 1 + barWidth(n, s);
      if (Math.abs(px - x) <= 8) found = n.id;
    });
  });
  return found;
}

/** The staff nearest a y position. */
export function staffAt(s: RenderState, py: number): number {
  let best = 0;
  s.view.staves.forEach((_, i) => {
    if (Math.abs(py - middleY(i)) < Math.abs(py - middleY(best))) best = i;
  });
  return best;
}
