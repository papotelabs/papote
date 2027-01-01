// The viewport shared by every zoomable thing the shell draws (an SVG drawing: DiagramViewer.tsx,
// a raster image: ImageViewer.tsx): the stage moved and scaled by a view (zoom.ts), the gestures
// (Ctrl + wheel or pinch, drag, double-click), the toolbar and the keys. What is drawn comes as
// `draw`, with its natural size.

import { createSignal, onCleanup, onMount, untrack, type JSX } from "solid-js";
import { IconButton } from "../Button";
import { DRAG_SLOP } from "../roving";
import { useKept } from "../useKept";
import { diagramWords } from "./diagramStrings";
import { PAN_STEP, ZOOM_STEP, clampView, fitView, panBy, zoomAt, type Size, type View } from "./zoom";

const BOX = "relative overflow-hidden touch-none select-none";
const STAGE = "absolute inset-bs-0 inset-s-0 origin-top-left [&>svg]:block [&>svg]:max-inline-none [&>img]:block [&>img]:max-inline-none [&>img]:max-block-none";
const BAR = "absolute inset-bs-1 inset-e-1 z-1 flex gap-0.5 rounded-sm border border-border bg-surface/95 p-0.5 shadow-pop";
/** The toolbar of a figure in a document: shown on hover and on keyboard focus only. */
export const BAR_HIDDEN = "opacity-0 transition-opacity group-hover:opacity-100 group-focus-within:opacity-100 motion-reduce:transition-none";

/** How many pixels a wheel step of `mode` (0 pixels, 1 lines, 2 pages) counts for. */
function wheelUnit(mode: number, pageHeight: number): number {
  if (mode === 1) return 33;
  return mode === 2 ? pageHeight : 1;
}

/** A kept view: a positive finite scale and a finite offset. */
export function readView(value: unknown): View | undefined {
  const v = value as { scale?: unknown; x?: unknown; y?: unknown } | null;
  const finite = (n: unknown): n is number => typeof n === "number" && Number.isFinite(n);
  return typeof v === "object" && v !== null && finite(v.scale) && v.scale > 0 && finite(v.x) && finite(v.y) ? { scale: v.scale, x: v.x, y: v.y } : undefined;
}

/** What the toolbar and the keys call on a pane. */
export interface PaneApi {
  zoom(factor: number): void;
  fit(): void;
  actual(): void;
  pan(dx: number, dy: number): void;
}

/** The viewport and its stage: owns the view, the gestures and the fit. */
export function Pane(props: {
  /** Draws the content once, at its natural size `size`. */
  draw: () => JSX.Element;
  size: Size;
  /** The box's height in pixels; the window's when null (maximised). */
  height: (width: number) => number | null;
  cap: number;
  /** Zoom on the plain wheel (maximised), else only with Ctrl. */
  plainWheel: boolean;
  gestures: boolean;
  api: (api: PaneApi) => void;
  class?: string;
  /** The owner's name (useKept.ts): the person's zoom and pan are kept under it, and drawn again. */
  keep?: string;
  /** Where in the owner this pane is (`pre2.`), before the part's name: a document names each figure. */
  keepAt?: string;
}): JSX.Element {
  let box: HTMLDivElement | undefined;
  const [boxSize, setBoxSize] = createSignal<Size>({ w: 0, h: 0 });
  // The zoom and pan the person set; null while fitted.
  const [kept, setKept] = useKept<View | null>(() => props.keep, `${untrack(() => props.keepAt) ?? ""}zoom`, null, readView, { continuous: true });
  const start = untrack(kept);
  const [view, setView] = createSignal<View>(start ?? { scale: 1, x: 0, y: 0 });
  // Fitted until the person zooms or pans; a fitted drawing fits again when its box changes size.
  let fitted = start === null;
  const set = (v: View, keepFit = false) => {
    fitted = keepFit;
    setView(v);
    // A fit at each resize writes nothing once nothing is kept.
    if (!keepFit) setKept(v);
    else if (untrack(kept) !== null) setKept(null);
  };
  const fit = () => { set(fitView(props.size, boxSize(), props.cap), true); };
  const centre = () => ({ x: boxSize().w / 2, y: boxSize().h / 2 });
  // Handed once to the owner, which calls it from its buttons and keys.
  // eslint-disable-next-line solid/reactivity
  props.api({
    zoom: (f) => { const c = centre(); set(zoomAt(view(), f, c.x, c.y, props.size, boxSize())); },
    fit,
    actual: () => { set(clampView({ scale: 1, x: view().x, y: view().y }, props.size, boxSize())); },
    pan: (dx, dy) => { set(panBy(view(), dx, dy, props.size, boxSize())); },
  });
  const measure = () => {
    if (!box) return;
    const w = box.clientWidth;
    const h = props.height(w);
    if (h !== null) box.style.blockSize = `${String(Math.round(h))}px`;
    setBoxSize({ w, h: box.clientHeight });
    if (fitted) fit();
    else setView(clampView(view(), props.size, boxSize()));
  };
  onMount(() => {
    const el = box;
    if (!el) return;
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    // The box's height follows the window's (at most 70% of it), which the box's own size does not tell.
    window.addEventListener("resize", measure);
    measure();
    onCleanup(() => {
      observer.disconnect();
      window.removeEventListener("resize", measure);
    });
    if (!props.gestures) return;
    const onWheel = (e: WheelEvent) => {
      if (!props.plainWheel && !e.ctrlKey) return;
      e.preventDefault();
      const r = el.getBoundingClientRect();
      const unit = wheelUnit(e.deltaMode, r.height);
      set(zoomAt(view(), Math.exp((-e.deltaY * unit) / 300), e.clientX - r.left, e.clientY - r.top, props.size, boxSize()));
    };
    // The pointer is captured only once it moved past the slop: a capture from the press would
    // send the click that follows to the box, not to the node pressed (RemoteGraph's node clicks).
    let drag: { id: number; x: number; y: number; moved: boolean } | null = null;
    const onDown = (e: PointerEvent) => {
      if (e.button !== 0) return;
      drag = { id: e.pointerId, x: e.clientX, y: e.clientY, moved: false };
    };
    const onMove = (e: PointerEvent) => {
      if (drag?.id !== e.pointerId) return;
      const dx = e.clientX - drag.x;
      const dy = e.clientY - drag.y;
      if (!drag.moved) {
        if (Math.hypot(dx, dy) < DRAG_SLOP) return;
        el.setPointerCapture(e.pointerId);
      }
      drag = { id: e.pointerId, x: e.clientX, y: e.clientY, moved: true };
      set(panBy(view(), dx, dy, props.size, boxSize()));
    };
    const onUp = (e: PointerEvent) => { if (drag?.id === e.pointerId) drag = null; };
    el.addEventListener("wheel", onWheel, { passive: false });
    el.addEventListener("pointerdown", onDown);
    el.addEventListener("pointermove", onMove);
    el.addEventListener("pointerup", onUp);
    el.addEventListener("pointercancel", onUp);
    el.addEventListener("dblclick", fit);
    onCleanup(() => {
      el.removeEventListener("wheel", onWheel);
      el.removeEventListener("pointerdown", onDown);
      el.removeEventListener("pointermove", onMove);
      el.removeEventListener("pointerup", onUp);
      el.removeEventListener("pointercancel", onUp);
      el.removeEventListener("dblclick", fit);
    });
  });
  const larger = () => props.size.w * view().scale > boxSize().w + 0.5 || props.size.h * view().scale > boxSize().h + 0.5;
  return (
    <div ref={box} class={`${BOX} ${props.class ?? ""}`} style={{ cursor: props.gestures && larger() ? "grab" : undefined }}>
      <div class={STAGE} style={{ transform: `translate(${String(view().x)}px, ${String(view().y)}px) scale(${String(view().scale)})` }}>
        {props.draw()}
      </div>
    </div>
  );
}

/** What the keys do on a focused viewer; true when the key was used. */
export function onKey(e: KeyboardEvent, api: PaneApi | undefined, maximise: (() => void) | null): boolean {
  if (!api || e.altKey || e.ctrlKey || e.metaKey) return false;
  switch (e.key) {
    case "+": case "=": api.zoom(ZOOM_STEP); return true;
    case "-": case "_": api.zoom(1 / ZOOM_STEP); return true;
    case "0": api.fit(); return true;
    case "ArrowLeft": api.pan(PAN_STEP, 0); return true;
    case "ArrowRight": api.pan(-PAN_STEP, 0); return true;
    case "ArrowUp": api.pan(0, PAN_STEP); return true;
    case "ArrowDown": api.pan(0, -PAN_STEP); return true;
    case "Enter": if (maximise) { maximise(); return true; } return false;
    default: return false;
  }
}

/** Zoom out, Zoom in, Fit, then `children` (Maximise; 100% and Close). */
export function Bar(props: { api: () => PaneApi | undefined; children?: JSX.Element; class?: string }) {
  return (
    <div class={`${BAR} ${props.class ?? ""}`} role="toolbar" aria-label={diagramWords.t("viewer.zoom")}>
      <IconButton size="small" icon="zoom-out" label={diagramWords.t("viewer.zoomOut")} onPress={() => props.api()?.zoom(1 / ZOOM_STEP)} />
      <IconButton size="small" icon="zoom-in" label={diagramWords.t("viewer.zoomIn")} onPress={() => props.api()?.zoom(ZOOM_STEP)} />
      <IconButton size="small" icon="scan" label={diagramWords.t("viewer.fit")} onPress={() => props.api()?.fit()} />
      {props.children}
    </div>
  );
}
