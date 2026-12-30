// Drawing a screencast's frames (wiki: Browser plugin › Piece 9 as built, the transport): the
// base64 JPEG to a bitmap, then onto the canvas where state/screencastLayout.ts places it: whole
// from the top-left corner for the person's tabs, the canvas's width (centred when the page is
// narrower) for an agent's page. `Uint8Array.fromBase64` where the engine has it (measured
// fastest); else an <img> on a `data:` URL, which the page's `img-src` allows. Not `atob` (three
// times slower) and not `fetch("data:…")`: the page's `connect-src` does not allow `data:`.

import { layoutPage, type PictureFill, type Size } from "../../state/screencastLayout";

/** A decoded frame: what `drawImage` takes, its size, and how to free it. */
export interface DecodedFrame {
  image: CanvasImageSource;
  width: number;
  height: number;
  close(): void;
}

type FromBase64 = (text: string) => Uint8Array<ArrayBuffer>;

/** The engine's `Uint8Array.fromBase64`, when it has one (Chromium 140+, Safari 18.2+). */
function fromBase64(): FromBase64 | null {
  const candidate: unknown = (Uint8Array as unknown as { fromBase64?: unknown }).fromBase64;
  return typeof candidate === "function" ? (candidate as FromBase64).bind(Uint8Array) : null;
}

async function viaImage(data: string, mime: string): Promise<DecodedFrame> {
  const img = new Image();
  img.src = `data:${mime};base64,${data}`;
  await img.decode();
  return { image: img, width: img.naturalWidth, height: img.naturalHeight, close: () => undefined };
}

/** Decodes one frame's base64 `data` of type `mime`. Rejects for data that is not an image. */
export async function decodeFrame(data: string, mime: string): Promise<DecodedFrame> {
  const decode = fromBase64();
  if (!decode) return viaImage(data, mime);
  const bitmap = await createImageBitmap(new Blob([decode(data)], { type: mime }));
  return { image: bitmap, width: bitmap.width, height: bitmap.height, close: () => { bitmap.close(); } };
}

/** Where a frame goes on the canvas, in canvas pixels. */
export interface Placement {
  x: number;
  y: number;
  width: number;
  height: number;
}

const NOWHERE: Placement = { x: 0, y: 0, width: 0, height: 0 };

/** Fits a `frameW` × `frameH` picture whole in a `boxW` × `boxH` canvas from its top-left corner, keeping its shape. */
export function placeFrame(frameW: number, frameH: number, boxW: number, boxH: number): Placement {
  const at = layoutPage({ width: frameW, height: frameH }, { width: boxW, height: boxH }, "fit");
  return at ? { x: 0, y: 0, width: Math.round(at.width), height: Math.round(at.height) } : { ...NOWHERE };
}

/**
 * Places a page of `page` CSS pixels on a canvas of `canvasW` × `canvasH` pixels holding `ratio`
 * of them per CSS pixel, as `fill` says. `fit` places the frame's own pixels, as it always has.
 */
export function placeOnCanvas(frame: Size, page: Size | null, canvasW: number, canvasH: number, fill: PictureFill, ratio: number): Placement {
  if (fill === "fit" || !page || !(ratio > 0)) return placeFrame(frame.width, frame.height, canvasW, canvasH);
  const at = layoutPage(page, { width: canvasW / ratio, height: canvasH / ratio }, "width");
  if (!at) return { ...NOWHERE };
  return { x: Math.round(at.x * ratio), y: Math.round(at.y * ratio), width: Math.round(at.width * ratio), height: Math.round(at.height * ratio) };
}

/** How the canvas shows the picture: the fill and the canvas pixels per CSS pixel. */
export interface CanvasView {
  fill: PictureFill;
  ratio: number;
}

/**
 * Paints frames on one canvas and keeps the last, so a canvas resized (which clears it) shows
 * the same picture again at once, while the stream restarts at the new size.
 */
export function createPainter(canvas: () => HTMLCanvasElement | undefined, decode = decodeFrame) {
  let last: DecodedFrame | null = null;
  // The last frame's page size, which places it in `width`; drawn with it, not after it.
  let page: Size | null = null;
  let view: CanvasView = { fill: "fit", ratio: 1 };
  const paint = () => {
    const el = canvas();
    const ctx = el?.getContext("2d");
    if (!el || !ctx) return;
    ctx.clearRect(0, 0, el.width, el.height);
    if (!last) return;
    const at = placeOnCanvas(last, page, el.width, el.height, view.fill, view.ratio);
    ctx.drawImage(last.image, at.x, at.y, at.width, at.height);
  };
  return {
    /** Decodes and draws one frame of a page of `pageSize` CSS pixels; resolves once it is on the canvas. */
    async draw(data: string, mime: string, pageSize: Size | null = null): Promise<void> {
      const next = await decode(data, mime);
      last?.close();
      last = next;
      page = pageSize;
      paint();
    },
    /** Sets the canvas's pixel size (and how it shows the picture) and draws the last frame again. */
    resize(width: number, height: number, how?: CanvasView): void {
      const el = canvas();
      if (!el) return;
      if (how) view = { ...how };
      if (el.width !== width) el.width = width;
      if (el.height !== height) el.height = height;
      paint();
    },
    /** Forgets the picture (a new page). */
    clear(): void {
      last?.close();
      last = null;
      page = null;
      paint();
    },
    dispose(): void {
      last?.close();
      last = null;
    },
  };
}
