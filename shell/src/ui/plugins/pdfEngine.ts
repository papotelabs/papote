// pdf.js for `ui-pdf` (RemotePdf.tsx), loaded only when a view shows a PDF (RemotePdf imports this
// module on demand). The legacy build: the modern one needs `Promise.try` and other recent
// built-ins an older WebKit (Linux, macOS) lacks; both load under the main frame's frozen
// Object.prototype (test/scripts/pdfjsFrozenPrototype.test.ts).
//
// What a document may do: nothing but be drawn. It is passed as bytes, never as a URL; pdf.js 6
// has no `eval` path left (its old `isEvalSupported` is gone); no scripting (no sandbox is set up,
// and no annotation layer is drawn: the pages are canvases, so no link nor form field exists to
// click); no XFA; no WebAssembly (`useWasm: false`, so the CSP needs no `wasm-unsafe-eval`); no
// fetch of CMaps, standard fonts or ICC profiles (no URL given, `useWorkerFetch: false`). Its
// worker is a module served by the app (Vite's `?url`): the CSP's `worker-src 'self'`.

import {
  AnnotationMode,
  GlobalWorkerOptions,
  PasswordException,
  RenderingCancelledException,
  VerbosityLevel,
  getDocument,
  type PDFDocumentLoadingTask,
  type PDFDocumentProxy,
  type PDFPageProxy,
  type RenderTask,
} from "pdfjs-dist/legacy/build/pdf.mjs";
import workerUrl from "pdfjs-dist/legacy/build/pdf.worker.min.mjs?url";

GlobalWorkerOptions.workerSrc = workerUrl;

/** The most pixels one page's canvas holds (pdf.js's own default cap, 4096²): past it, fewer per CSS pixel. */
export const MAX_CANVAS_PIXELS = 16_777_216;

/** A page's size at scale 1, in PDF points: only its ratio is used. */
export interface PageSize {
  width: number;
  height: number;
}

/** A page drawn: its canvas and its own size; null when it was cancelled. */
export type PageDrawn = { canvas: HTMLCanvasElement; size: PageSize } | null;

/** A page being drawn. */
export interface PdfRender {
  done: Promise<PageDrawn>;
  cancel(): void;
}

/** An open document. */
export interface PdfDocument {
  readonly pages: number;
  /** The first page's size, which the others take until they are drawn. */
  readonly first: PageSize;
  /** Draws page `n` (from 1) `cssWidth` CSS pixels wide, `ratio` device pixels a CSS pixel. */
  render(n: number, cssWidth: number, ratio: number): PdfRender;
  /** Ends its worker; a render under way is cancelled. */
  destroy(): void;
}

/** A document opened, or why not. */
export type PdfOpen = { ok: true; doc: PdfDocument } | { ok: false; code: "password" | "decode"; message: string };

/** Device pixels per CSS pixel for a page of `size` drawn `cssWidth` wide, within {@link MAX_CANVAS_PIXELS}. */
export function pixelScale(size: PageSize, cssWidth: number, ratio: number): number {
  const scale = (cssWidth / size.width) * ratio;
  const area = size.width * size.height * scale * scale;
  return area > MAX_CANVAS_PIXELS ? Math.sqrt(MAX_CANVAS_PIXELS / (size.width * size.height)) : scale;
}

/** Opens `bytes` (pdf.js takes them over: they are not read again here). */
export async function openPdf(bytes: Uint8Array): Promise<PdfOpen> {
  const task = getDocument({
    data: bytes,
    enableXfa: false,
    useWasm: false,
    useWorkerFetch: false,
    disableWorkerRendering: true,
    disableRange: true,
    disableStream: true,
    disableAutoFetch: true,
    stopAtErrors: false,
    verbosity: VerbosityLevel.ERRORS,
  });
  try {
    const proxy = await task.promise;
    const page = await proxy.getPage(1);
    const { width, height } = page.getViewport({ scale: 1 });
    return { ok: true, doc: documentOf(task, proxy, { width, height }) };
  } catch (error) {
    void task.destroy().catch(() => undefined);
    if (error instanceof PasswordException) return { ok: false, code: "password", message: "The document is protected by a password." };
    return { ok: false, code: "decode", message: "The document could not be read as a PDF." };
  }
}

/** An open pdf.js document as `ui-pdf` uses it (exported for the tests). */
export function documentOf(task: PDFDocumentLoadingTask, proxy: PDFDocumentProxy, first: PageSize): PdfDocument {
  // The renders of each page under way: its operator list and decoded images are let go
  // (`cleanup`) once the last one settles, drawn, failed or cancelled.
  const active = new Map<number, number>();
  return {
    pages: proxy.numPages,
    first,
    render(n, cssWidth, ratio) {
      let cancelled = false;
      // Read through a function: `cancel` sets it while the drawing awaits.
      const isCancelled = () => cancelled;
      let drawing: RenderTask | null = null;
      let page: PDFPageProxy | null = null;
      active.set(n, (active.get(n) ?? 0) + 1);
      const settled = () => {
        const left = (active.get(n) ?? 1) - 1;
        if (left > 0) active.set(n, left);
        else {
          active.delete(n);
          page?.cleanup();
        }
      };
      const done = (async (): Promise<PageDrawn> => {
        page = await proxy.getPage(n);
        if (isCancelled()) return null;
        const base = page.getViewport({ scale: 1 });
        const viewport = page.getViewport({ scale: pixelScale(base, cssWidth, ratio) });
        const canvas = document.createElement("canvas");
        canvas.width = Math.max(1, Math.floor(viewport.width));
        canvas.height = Math.max(1, Math.floor(viewport.height));
        drawing = page.render({ canvas, viewport, annotationMode: AnnotationMode.ENABLE, background: "#ffffff" });
        try {
          await drawing.promise;
        } catch (error) {
          if (isCancelled() || error instanceof RenderingCancelledException) return null;
          throw error;
        }
        return isCancelled() ? null : { canvas, size: { width: base.width, height: base.height } };
      })().finally(settled);
      return {
        done,
        cancel() {
          cancelled = true;
          drawing?.cancel();
        },
      };
    },
    destroy() {
      void task.destroy().catch(() => undefined);
    },
  };
}
