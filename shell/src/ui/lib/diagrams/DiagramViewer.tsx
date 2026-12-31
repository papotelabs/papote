// A drawing (an SVG already cleaned: svgClean.ts) with zoom, pan and maximise (wiki: Diagrams
// plugin › What the person sees). Used by fenced blocks drawn as diagrams and by `ui-svg`.
//
// - In the document: fitted to the column (never wider than drawn, at most 70% of the window's
//   height), centred. A toolbar shows on hover and on keyboard focus: Zoom out, Zoom in, Fit,
//   Maximise. The wheel scrolls the document; Ctrl + wheel (and a pinch) zooms around the pointer;
//   a drag pans once the drawing is larger than its box; a double-click fits.
// - Maximised: a modal `<dialog>` filling the window, the same drawing moved into it (not a copy:
//   its ids stay unique), the plain wheel zooms, plus 100% and Close. Escape or Close puts it back
//   and focus returns to Maximise.
// - Keys on the focused drawing: `+` `-` zoom, `0` fits, arrows pan, Enter maximises.
// - A drawing someone else made is drawn in a shadow root on the stage (drawingRoot.ts), so its
//   `<style>` stays inside it; only a drawing the shell made itself (`inPage`) is in the page.

import { Show, createSignal, onCleanup, onMount, type JSX } from "solid-js";
import { scrollFocus } from "../scrollFocus";
import { Portal } from "solid-js/web";
import { IconButton } from "../Button";
import { DRAG_SLOP } from "../roving";
import { diagramWords } from "./diagramStrings";
import { drawInShadow } from "./drawingRoot";
import { PAN_STEP, ZOOM_STEP, clampView, fitView, naturalSize, panBy, zoomAt, type Size, type View } from "./zoom";

const FRAME = "group relative m-0 rounded-sm border border-border bg-surface outline-none focus-visible:ring-2 focus-visible:ring-focus";
const FRAME_BARE = "m-0 outline-none";
const BOX = "relative overflow-hidden touch-none select-none";
const STAGE = "absolute inset-bs-0 inset-s-0 origin-top-left [&>svg]:block [&>svg]:max-inline-none";
const BAR = "absolute inset-bs-1 inset-e-1 z-1 flex gap-0.5 rounded-sm border border-border bg-surface/95 p-0.5 shadow-pop";
const BAR_HIDDEN = "opacity-0 transition-opacity group-hover:opacity-100 group-focus-within:opacity-100 motion-reduce:transition-none";
const LANG = "pointer-events-none absolute inset-bs-[0.3rem] inset-s-[0.45rem] font-mono text-xs font-semibold uppercase tracking-[0.04em] text-muted";
const DIALOG = "m-0 block-full inline-full max-block-none max-inline-none border-0 bg-surface p-0 text-inherit backdrop:bg-backdrop";

export interface DiagramViewerProps {
  svg: SVGSVGElement;
  label: string;
  /** Shown in the corner (`mermaid`); none for a `ui-svg`. */
  lang?: string;
  /** `width` (the default): fitted to the column; `none`: drawn at its own size, cut by the column. */
  fit?: "width" | "none";
  /** Without zoom: the drawing alone, fitted, with no toolbar nor gestures. */
  zoom?: boolean;
  /**
   * A drawing the shell made itself, of shell classes and text nodes (RemoteGraph): drawn in the
   * page, where its classes apply and its nodes' clicks reach the page. Any other drawing (a
   * view's or a frame's SVG, cleaned) is drawn in a shadow root, where its `<style>` stays.
   */
  inPage?: boolean;
}

/** How many pixels a wheel step of `mode` (0 pixels, 1 lines, 2 pages) counts for. */
function wheelUnit(mode: number, pageHeight: number): number {
  if (mode === 1) return 33;
  return mode === 2 ? pageHeight : 1;
}

/** The drawing's own size, read once; its width and height set to it so the stage scales it. */
function prepare(svg: SVGSVGElement): Size {
  const size = naturalSize(svg.getAttribute("viewBox"), svg.getAttribute("width"), svg.getAttribute("height")) ?? { w: 800, h: 600 };
  svg.setAttribute("width", String(size.w));
  svg.setAttribute("height", String(size.h));
  svg.style.removeProperty("max-width");
  return size;
}

interface PaneApi {
  zoom(factor: number): void;
  fit(): void;
  actual(): void;
  pan(dx: number, dy: number): void;
}

/** The viewport and its stage: owns the view, the gestures and the fit. */
function Pane(props: {
  svg: SVGSVGElement;
  size: Size;
  /** The box's height in pixels; the window's when null (maximised). */
  height: (width: number) => number | null;
  cap: number;
  /** Zoom on the plain wheel (maximised), else only with Ctrl. */
  plainWheel: boolean;
  gestures: boolean;
  /** Drawn in the page rather than in a shadow root (DiagramViewerProps.inPage). */
  inPage: boolean;
  api: (api: PaneApi) => void;
  class?: string;
}): JSX.Element {
  let box: HTMLDivElement | undefined;
  const [boxSize, setBoxSize] = createSignal<Size>({ w: 0, h: 0 });
  const [view, setView] = createSignal<View>({ scale: 1, x: 0, y: 0 });
  // Fitted until the person zooms or pans; a fitted drawing fits again when its box changes size.
  let fitted = true;
  const set = (v: View, keepFit = false) => { fitted = keepFit; setView(v); };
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
        <Show when={props.inPage} fallback={<div ref={(host) => { drawInShadow(host, props.svg); }} />}>
          {props.svg}
        </Show>
      </div>
    </div>
  );
}

/** What the keys do on a focused drawing; true when the key was used. */
function onKey(e: KeyboardEvent, api: PaneApi | undefined, maximise: (() => void) | null): boolean {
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

function Bar(props: { api: () => PaneApi | undefined; children?: JSX.Element; class?: string }) {
  return (
    <div class={`${BAR} ${props.class ?? ""}`} role="toolbar" aria-label={diagramWords.t("viewer.zoom")}>
      <IconButton size="small" icon="zoom-out" label={diagramWords.t("viewer.zoomOut")} onPress={() => props.api()?.zoom(1 / ZOOM_STEP)} />
      <IconButton size="small" icon="zoom-in" label={diagramWords.t("viewer.zoomIn")} onPress={() => props.api()?.zoom(ZOOM_STEP)} />
      <IconButton size="small" icon="scan" label={diagramWords.t("viewer.fit")} onPress={() => props.api()?.fit()} />
      {props.children}
    </div>
  );
}

export function DiagramViewer(props: DiagramViewerProps) {
  // One drawing per viewer: a new one comes with a new viewer (MarkdownDiagram's Match).
  // eslint-disable-next-line solid/reactivity
  const size = prepare(props.svg);
  const [maximised, setMaximised] = createSignal(false);
  let docApi: PaneApi | undefined;
  let maxApi: PaneApi | undefined;
  let maximiseButton: HTMLButtonElement | undefined;
  const zoomable = () => props.zoom !== false;
  // A small picture without zoom (a meter, a sparkline) is drawn at its own height, with no frame.
  // eslint-disable-next-line solid/reactivity -- one drawing per viewer, as `size` above.
  const bare = props.zoom === false && size.h < 48;
  const docHeight = (width: number) => {
    const scale = props.fit === "none" ? 1 : Math.min(1, width / size.w);
    return Math.max(bare ? 1 : 48, Math.min(size.h * scale, window.innerHeight * 0.7));
  };
  const open = () => { if (zoomable()) setMaximised(true); };
  const close = () => {
    setMaximised(false);
    queueMicrotask(() => maximiseButton?.focus());
  };
  return (
    <figure
      class={bare ? FRAME_BARE : FRAME}
      data-diagram={props.lang ?? "svg"}
      role="group"
      aria-label={props.label}
      {...scrollFocus(zoomable())}
      onKeyDown={(e) => { if (e.target === e.currentTarget && onKey(e, docApi, open)) e.preventDefault(); }}
    >
      <Show when={props.lang}>{(l) => <span class={LANG} aria-hidden="true">{l()}</span>}</Show>
      <Show
        when={!maximised()}
        fallback={<div style={{ "block-size": "6rem" }} class="grid place-items-center text-sm text-muted">{diagramWords.t("viewer.maximised")}</div>}
      >
        <Pane svg={props.svg} size={size} height={docHeight} cap={1} plainWheel={false} gestures={zoomable()} inPage={props.inPage === true} api={(a) => { docApi = a; }} />
      </Show>
      <Show when={zoomable()}>
        <Bar api={() => docApi} class={BAR_HIDDEN}>
          <IconButton ref={(el: HTMLButtonElement) => { maximiseButton = el; }} size="small" icon="maximize-2" label={diagramWords.t("viewer.maximise")} onPress={open} />
        </Bar>
      </Show>
      <Show when={maximised()}>
        <Portal>
          <dialog
            class={DIALOG}
            aria-label={props.label}
            ref={(el) => { queueMicrotask(() => { if (el.isConnected && !el.open) el.showModal(); }); }}
            onCancel={(e) => { e.preventDefault(); close(); }}
            onKeyDown={(e) => { if (e.key !== "Escape" && onKey(e, maxApi, null)) e.preventDefault(); }}
          >
            <div class="relative block-full inline-full" tabindex="-1">
              <Pane svg={props.svg} size={size} height={() => null} cap={4} plainWheel gestures inPage={props.inPage === true} api={(a) => { maxApi = a; }} class="block-full inline-full" />
              <Bar api={() => maxApi}>
                <IconButton size="small" icon="minimize-2" label={diagramWords.t("viewer.actual")} onPress={() => maxApi?.actual()} />
                <IconButton size="small" icon="x" label={diagramWords.t("viewer.close")} onPress={close} />
              </Bar>
            </div>
          </dialog>
        </Portal>
      </Show>
    </figure>
  );
}
