import { useCallback, useEffect, useLayoutEffect, useRef, useState, type MouseEvent as ReactMouseEvent } from "react";
import type { Command, StepState } from "../../api";
import { ROW, gridDivisions, gridLabel, gutterFor, tickAt, zoomAt, type Viewport } from "./geometry";
import { draw, hitBarEnd, hitTest, scoreHeight, staffAt, type DragPreview, type RenderState } from "./render";
import type { Layer, LayerId, ScoreView } from "./types";

interface Props {
  view: ScoreView;
  layers: Layer[];
  selected: Set<number>;
  step: StepState | null;
  onSelect: (id: number | null, additive: boolean) => void;
  /** An edit made with the mouse (drag to move or to change length). */
  onEdit: (command: Command) => void;
  /** A click on the staff while step input is on: move the caret there. */
  onCaret: (staffId: number, tick: number) => void;
  /** Reports the grid label and the grid step in ticks whenever the zoom changes. */
  onGrid?: (label: string, stepTicks: number) => void;
  /** Reports the tick at the left edge, so typed commands can apply at the view. */
  onScroll?: (tick: number) => void;
  /** Playback position in ticks, or null when stopped. The view follows it. */
  playhead?: number | null;
}

const DEFAULT_ZOOM = 90;

interface Drag {
  mode: "move" | "length";
  ids: Set<number>;
  x0: number;
  y0: number;
  moved: boolean;
}

/** The score with the MIDI overlay, drawn on one canvas. Scroll sideways; Ctrl + scroll zooms. */
export function EditView({ view, layers, selected, step, onSelect, onEdit, onCaret, onGrid, onScroll, playhead = null }: Props) {
  const wrap = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const [size, setSize] = useState({ width: 800, height: 400 });
  const [scrollTick, setScrollTick] = useState(0);
  const [zoom, setZoom] = useState(DEFAULT_ZOOM);
  const [hoverBeat, setHoverBeat] = useState<number | null>(null);
  const [holdS, setHoldS] = useState(false);
  const [fontsReady, setFontsReady] = useState(false);
  const [preview, setPreview] = useState<DragPreview | null>(null);
  const [cursor, setCursor] = useState("default");
  const drag = useRef<Drag | null>(null);

  const keyAccidentals = Math.max(0, ...view.staves.map((s) => s.keysig.length));
  const viewport: Viewport = { gutter: gutterFor(keyAccidentals), scrollTick, pxPerQuarter: zoom, width: size.width, height: size.height };
  const gridStep = view.tpq / gridDivisions(zoom);

  const layerOn = Object.fromEntries(layers.map((l) => [l.id, l.on])) as Record<LayerId, boolean>;
  const stepStaff = step ? view.staves.findIndex((s) => s.id === step.staff) : -1;
  const state: RenderState = {
    view,
    viewport,
    layers: { ...layerOn, reveal: layerOn.reveal || holdS },
    order: layers.map((l) => l.id),
    selected,
    revealRange: hoverBeat === null || preview ? null : [hoverBeat * view.tpq, (hoverBeat + 1) * view.tpq],
    drag: preview,
    playhead,
    caret: step && stepStaff >= 0 ? { staffIndex: stepStaff, tick: step.caret, len: step.len } : null,
  };
  const stateRef = useRef(state);
  stateRef.current = state;

  useEffect(() => {
    document.fonts.load("96px Bravura").finally(() => setFontsReady(true));
  }, []);

  useLayoutEffect(() => {
    const el = wrap.current;
    if (!el) return;
    const ro = new ResizeObserver(([entry]) => {
      setSize({ width: Math.floor(entry.contentRect.width), height: Math.floor(entry.contentRect.height) });
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // Redraw on the next animation frame after any change.
  const frame = useRef(0);
  useEffect(() => {
    cancelAnimationFrame(frame.current);
    frame.current = requestAnimationFrame(() => {
      const c = canvas.current;
      if (!c) return;
      const dpr = window.devicePixelRatio || 1;
      const w = Math.round(size.width * dpr);
      const h = Math.round(size.height * dpr);
      if (c.width !== w || c.height !== h) {
        c.width = w;
        c.height = h;
      }
      const ctx = c.getContext("2d");
      if (!ctx) return;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      draw(ctx, stateRef.current);
    });
  });

  useEffect(() => onGrid?.(gridLabel(zoom), view.tpq / gridDivisions(zoom)), [zoom, onGrid, view.tpq]);
  useEffect(() => onScroll?.(scrollTick), [scrollTick, onScroll]);

  const maxScroll = Math.max(0, view.measures.length ? view.measures[view.measures.length - 1].start : 0);

  // Keep the step-input caret in view.
  useEffect(() => {
    if (!step) return;
    const v = stateRef.current.viewport;
    const end = tickAt(v.width, v, view.tpq);
    if (step.caret < v.scrollTick || step.caret + step.len > end) {
      setScrollTick(Math.max(0, step.caret - 2 * view.tpq));
    }
  }, [step, view.tpq]);

  // While playing, page the view forward when the playhead leaves it.
  useEffect(() => {
    if (playhead == null) return;
    const v = stateRef.current.viewport;
    const end = tickAt(v.width, v, view.tpq);
    if (playhead < v.scrollTick || playhead > end) setScrollTick(Math.max(0, playhead - view.tpq));
  }, [playhead, view.tpq]);

  const onWheel = useCallback(
    (e: WheelEvent) => {
      e.preventDefault();
      const rect = canvas.current!.getBoundingClientRect();
      const v = stateRef.current.viewport;
      if (e.ctrlKey || e.metaKey) {
        const z = zoomAt(v, view.tpq, Math.exp(-e.deltaY * 0.002), e.clientX - rect.left);
        setZoom(z.pxPerQuarter);
        setScrollTick(Math.min(maxScroll, z.scrollTick));
      } else {
        const delta = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
        const ticks = (delta * view.tpq) / v.pxPerQuarter;
        setScrollTick((t) => Math.min(maxScroll, Math.max(0, t + ticks)));
      }
    },
    [view.tpq, maxScroll],
  );

  useEffect(() => {
    const c = canvas.current;
    if (!c) return;
    c.addEventListener("wheel", onWheel, { passive: false });
    return () => c.removeEventListener("wheel", onWheel);
  }, [onWheel]);

  const zoomBy = (factor: number) => {
    const v = stateRef.current.viewport;
    const z = zoomAt(v, view.tpq, factor, v.gutter + (v.width - v.gutter) / 2);
    setZoom(z.pxPerQuarter);
    setScrollTick(Math.min(maxScroll, z.scrollTick));
  };
  const zoomByRef = useRef(zoomBy);
  zoomByRef.current = zoomBy;

  useEffect(() => {
    const typing = (e: KeyboardEvent) => e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement;
    const down = (e: KeyboardEvent) => {
      if (typing(e)) return;
      // S reveals actual timing while held, except in step input where letters write notes.
      if (e.code === "KeyS" && !e.ctrlKey && !e.metaKey && !e.altKey && !step) setHoldS(true);
      if ((e.ctrlKey || e.metaKey) && (e.code === "Equal" || e.key === "+")) {
        e.preventDefault();
        zoomByRef.current(1.25);
      }
      if ((e.ctrlKey || e.metaKey) && e.code === "Minus") {
        e.preventDefault();
        zoomByRef.current(0.8);
      }
      if (e.key === "Home") setScrollTick(0);
      if (e.key === "End") setScrollTick(maxScroll);
    };
    const up = (e: KeyboardEvent) => {
      if (e.code === "KeyS") setHoldS(false);
    };
    const blur = () => setHoldS(false);
    window.addEventListener("keydown", down);
    window.addEventListener("keyup", up);
    window.addEventListener("blur", blur);
    return () => {
      window.removeEventListener("keydown", down);
      window.removeEventListener("keyup", up);
      window.removeEventListener("blur", blur);
    };
  }, [maxScroll, step]);

  const local = (e: ReactMouseEvent | MouseEvent) => {
    const rect = canvas.current!.getBoundingClientRect();
    return [e.clientX - rect.left, e.clientY - rect.top] as const;
  };

  /** Snaps a tick distance to the grid, unless Ctrl is held. */
  const snap = (ticks: number, free: boolean) => (free ? Math.round(ticks) : Math.round(ticks / gridStep) * gridStep);

  const previewFor = (d: Drag, e: MouseEvent): DragPreview => {
    const [x, y] = local(e);
    const v = stateRef.current.viewport;
    const dTicks = snap(((x - d.x0) * view.tpq) / v.pxPerQuarter, e.ctrlKey || e.metaKey);
    if (d.mode === "length") return { ids: d.ids, dTicks: 0, dRows: 0, dLen: dTicks };
    return { ids: d.ids, dTicks, dRows: Math.round((d.y0 - y) / ROW), dLen: 0 };
  };

  // Mouse moves and releases are followed on the window, so a drag can leave the canvas.
  useEffect(() => {
    const move = (e: MouseEvent) => {
      const d = drag.current;
      if (!d) return;
      const [x, y] = local(e);
      if (!d.moved && Math.hypot(x - d.x0, y - d.y0) < 4) return;
      d.moved = true;
      setPreview(previewFor(d, e));
    };
    const up = (e: MouseEvent) => {
      const d = drag.current;
      drag.current = null;
      if (!d) return;
      setPreview(null);
      if (!d.moved) return;
      const p = previewFor(d, e);
      const ids = [...d.ids];
      if (d.mode === "length") {
        if (p.dLen !== 0) onEdit({ cmd: "changeLength", ids, by: p.dLen });
        return;
      }
      const commands: Command[] = [];
      if (p.dTicks !== 0) commands.push({ cmd: "moveTime", ids, ticks: p.dTicks });
      // Alt moves by semitones; otherwise by staff rows (lines and spaces).
      if (p.dRows !== 0) commands.push(e.altKey ? { cmd: "moveSemitones", ids, semitones: p.dRows } : { cmd: "moveRows", ids, rows: p.dRows });
      if (commands.length === 1) onEdit(commands[0]);
      else if (commands.length > 1) onEdit({ cmd: "batch", commands });
    };
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
    return () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
    };
  });

  return (
    <div className="edit-view" ref={wrap} style={{ minHeight: scoreHeight(view.staves.length) }}>
      <canvas
        ref={canvas}
        className="edit-canvas"
        style={{ width: size.width, height: size.height, opacity: fontsReady ? 1 : 0, cursor }}
        aria-label={`Score: ${view.title}`}
        role="img"
        onMouseMove={(e) => {
          if (drag.current) return;
          const [x, y] = local(e);
          const s = stateRef.current;
          setHoverBeat(x > s.viewport.gutter ? Math.floor(tickAt(x, s.viewport, view.tpq) / view.tpq) : null);
          setCursor(hitBarEnd(s, x, y) !== null ? "ew-resize" : hitTest(s, x, y) !== null ? "grab" : "default");
        }}
        onMouseLeave={() => setHoverBeat(null)}
        onMouseDown={(e) => {
          if (e.button !== 0) return;
          const [x, y] = local(e);
          const s = stateRef.current;
          const additive = e.shiftKey || e.ctrlKey || e.metaKey;
          const end = hitBarEnd(s, x, y);
          const hit = end ?? hitTest(s, x, y);
          if (hit === null) {
            if (step && x > s.viewport.gutter) {
              onCaret(view.staves[staffAt(s, y)].id, tickAt(x, s.viewport, view.tpq));
            } else {
              onSelect(null, additive);
            }
            return;
          }
          // Dragging a selected note moves the whole selection; dragging another note selects it first.
          const ids = selected.has(hit) && !additive ? new Set(selected) : new Set([hit]);
          if (!selected.has(hit) || additive) onSelect(hit, additive);
          drag.current = { mode: end !== null ? "length" : "move", ids, x0: x, y0: y, moved: false };
        }}
      />
      <div className="zoom-control">
        <button type="button" className="zoom-button" aria-label="Zoom out (Ctrl + scroll)" onClick={() => zoomBy(0.8)}>
          −
        </button>
        <span className="zoom-label">Grid {gridLabel(zoom)}</span>
        <button type="button" className="zoom-button" aria-label="Zoom in (Ctrl + scroll)" onClick={() => zoomBy(1.25)}>
          +
        </button>
      </div>
    </div>
  );
}
