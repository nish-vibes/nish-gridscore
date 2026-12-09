import { useCallback, useEffect, useLayoutEffect, useRef, useState, type MouseEvent as ReactMouseEvent } from "react";
import { gridLabel, gutterFor, tickAt, zoomAt, type Viewport } from "./geometry";
import { draw, hitTest, scoreHeight, type RenderState } from "./render";
import type { Layer, LayerId, ScoreView } from "./types";

interface Props {
  view: ScoreView;
  layers: Layer[];
  selected: Set<number>;
  onSelect: (id: number | null, additive: boolean) => void;
  /** Reports the grid label ("1/16") whenever the zoom changes. */
  onGrid?: (label: string) => void;
}

const DEFAULT_ZOOM = 90;

/** The score with the MIDI overlay, drawn on one canvas. Scroll sideways; Ctrl + scroll zooms. */
export function EditView({ view, layers, selected, onSelect, onGrid }: Props) {
  const wrap = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const [size, setSize] = useState({ width: 800, height: 400 });
  const [scrollTick, setScrollTick] = useState(0);
  const [zoom, setZoom] = useState(DEFAULT_ZOOM);
  const [hoverBeat, setHoverBeat] = useState<number | null>(null);
  const [holdS, setHoldS] = useState(false);
  const [fontsReady, setFontsReady] = useState(false);

  const keyAccidentals = Math.max(0, ...view.staves.map((s) => s.keysig.length));
  const viewport: Viewport = { gutter: gutterFor(keyAccidentals), scrollTick, pxPerQuarter: zoom, width: size.width, height: size.height };

  const layerOn = Object.fromEntries(layers.map((l) => [l.id, l.on])) as Record<LayerId, boolean>;
  const state: RenderState = {
    view,
    viewport,
    layers: { ...layerOn, reveal: layerOn.reveal || holdS },
    order: layers.map((l) => l.id),
    selected,
    revealRange: hoverBeat === null ? null : [hoverBeat * view.tpq, (hoverBeat + 1) * view.tpq],
  };
  const stateRef = useRef(state);
  stateRef.current = state;

  // Glyphs need Bravura loaded before the first useful frame.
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

  useEffect(() => onGrid?.(gridLabel(zoom)), [zoom, onGrid]);

  const maxScroll = Math.max(0, view.measures.length ? view.measures[view.measures.length - 1].start : 0);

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
    const down = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement) return;
      if (e.key === "s" && !e.ctrlKey && !e.metaKey && !e.altKey) setHoldS(true);
      if ((e.ctrlKey || e.metaKey) && (e.key === "=" || e.key === "+")) {
        e.preventDefault();
        zoomByRef.current(1.25);
      }
      if ((e.ctrlKey || e.metaKey) && e.key === "-") {
        e.preventDefault();
        zoomByRef.current(0.8);
      }
      if (e.key === "Home") setScrollTick(0);
      if (e.key === "End") setScrollTick(maxScroll);
    };
    const up = (e: KeyboardEvent) => {
      if (e.key === "s") setHoldS(false);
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
  }, [maxScroll]);

  const local = (e: ReactMouseEvent) => {
    const rect = canvas.current!.getBoundingClientRect();
    return [e.clientX - rect.left, e.clientY - rect.top] as const;
  };

  return (
    <div className="edit-view" ref={wrap} style={{ minHeight: scoreHeight(view.staves.length) }}>
      <canvas
        ref={canvas}
        className="edit-canvas"
        style={{ width: size.width, height: size.height, opacity: fontsReady ? 1 : 0 }}
        aria-label={`Score: ${view.title}`}
        role="img"
        onMouseMove={(e) => {
          const [x] = local(e);
          const v = stateRef.current.viewport;
          setHoverBeat(x > v.gutter ? Math.floor(tickAt(x, v, view.tpq) / view.tpq) : null);
        }}
        onMouseLeave={() => setHoverBeat(null)}
        onMouseDown={(e) => {
          const [x, y] = local(e);
          onSelect(hitTest(stateRef.current, x, y), e.shiftKey || e.ctrlKey);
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
