// The pages of a `ui-pdf` (RemotePdf.tsx): one under another in a vertical scroll, each as wide
// as the scroll's content box. A page is drawn only while it is near the viewport (within one
// viewport's height above or below, IntersectionObserver), and its canvas is let go when it leaves,
// so a long document holds a few canvases at a time. Before it is drawn a page is a blank sheet at
// the first page's ratio, then at its own. When the width changes the pages follow it at once
// (stretched) and are drawn again once it stops changing (WIDTH_SETTLE_MS). A new document (a new
// `rev`) keeps the scroll and each page's old canvas until its own is drawn (or fails: then blank).
// Under the node's `keep`, the scroll is kept and put back when the document is drawn again.

import { Index, Show, createEffect, createMemo, createSignal, onCleanup, onMount } from "solid-js";
import { useKeptScroll } from "../lib/keptScroll";
import { SCROLL_FOCUS } from "../lib/scrollFocus";
import type { PageSize, PdfDocument } from "./pdfEngine";
import { PDF_CANVAS, PDF_COLUMN, PDF_PAGE, PDF_SCROLL, pdt } from "./pdfLook";

/** How long the width must hold still before the pages are drawn again at it. */
export const WIDTH_SETTLE_MS = 150;
/** How far past the viewport, above and below, a page is drawn ahead. */
const NEAR_MARGIN = "100% 0px";

type Watch = (near: boolean) => void;

/** `keep`: the node's name, under which the scroll (so the page read) is kept (ui/lib/keptScroll.ts). */
export function PdfPages(props: { doc: PdfDocument; label: string; keep?: string }) {
  let scroller: HTMLDivElement | undefined;
  const keptScroll = useKeptScroll(() => props.keep);
  let column: HTMLDivElement | undefined;
  const [width, setWidth] = createSignal(0);
  const watching = new Map<Element, Watch>();
  let near: IntersectionObserver | undefined;
  const observer = (): IntersectionObserver => {
    near ??= new IntersectionObserver((entries) => {
      for (const entry of entries) watching.get(entry.target)?.(entry.isIntersecting);
    }, { root: scroller ?? null, rootMargin: NEAR_MARGIN });
    return near;
  };
  const watch = (el: Element, onNear: Watch): (() => void) => {
    watching.set(el, onNear);
    observer().observe(el);
    return () => { watching.delete(el); near?.unobserve(el); };
  };

  onMount(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const resized = new ResizeObserver((entries) => {
      const w = Math.floor(entries[entries.length - 1]?.contentRect.width ?? 0);
      clearTimeout(timer);
      // The first width at once; a change once it settles.
      if (width() === 0) setWidth(w);
      else timer = setTimeout(() => setWidth(w), WIDTH_SETTLE_MS);
    });
    if (column) resized.observe(column);
    onCleanup(() => { clearTimeout(timer); resized.disconnect(); near?.disconnect(); });
  });

  const numbers = createMemo(() => Array.from({ length: props.doc.pages }, (_, i) => i + 1));
  return (
    <div ref={(el) => { scroller = el; keptScroll(el); }} class={PDF_SCROLL} {...SCROLL_FOCUS} role="region" aria-label={props.label} data-pages={props.doc.pages}>
      <div ref={column} class={PDF_COLUMN}>
        <Index each={numbers()}>
          {(n) => <PdfPage doc={props.doc} n={n()} pages={props.doc.pages} width={width()} watch={watch} />}
        </Index>
      </div>
    </div>
  );
}

function PdfPage(props: { doc: PdfDocument; n: number; pages: number; width: number; watch: (el: Element, onNear: Watch) => () => void }) {
  let sheet: HTMLDivElement | undefined;
  const [isNear, setNear] = createSignal(false);
  const [size, setSize] = createSignal<PageSize | null>(null);
  const [canvas, setCanvas] = createSignal<HTMLCanvasElement | null>(null);
  onMount(() => { if (sheet) onCleanup(props.watch(sheet, setNear)); });

  createEffect(() => {
    if (!isNear()) {
      setCanvas(null);
      return;
    }
    const doc = props.doc;
    const width = props.width;
    if (width <= 0) return;
    const job = doc.render(props.n, width, window.devicePixelRatio || 1);
    let live = true;
    onCleanup(() => { live = false; job.cancel(); });
    job.done.then(
      (drawn) => {
        if (!live || !drawn) return;
        drawn.canvas.className = PDF_CANVAS;
        drawn.canvas.setAttribute("aria-hidden", "true");
        setSize(drawn.size);
        setCanvas(drawn.canvas);
      },
      // A page pdf.js cannot draw is a blank sheet (not the old document's page); the others are drawn.
      () => {
        if (!live) return;
        setCanvas(null);
        setSize(null);
      },
    );
  });

  const ratio = () => {
    const s = size() ?? props.doc.first;
    return `${s.width} / ${s.height}`;
  };
  return (
    <div
      ref={sheet}
      class={PDF_PAGE}
      style={{ "aspect-ratio": ratio() }}
      role="img"
      aria-label={pdt("page", { n: props.n, pages: props.pages })}
      data-page={props.n}
      data-drawn={canvas() ? "" : undefined}
    >
      <Show when={canvas()}>{(c) => <>{c()}</>}</Show>
    </div>
  );
}
