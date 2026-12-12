// Drawing a screencast's frames (wiki: Browser plugin › Piece 9 as built, the transport): the
// base64 JPEG to a bitmap, then onto the canvas, scaled to fit and kept to the top-left corner,
// as a browser lays out a page. `Uint8Array.fromBase64` where the engine has it (measured
// fastest); else an <img> on a `data:` URL, which the page's `img-src` allows. Not `atob` (three
// times slower) and not `fetch("data:…")`: the page's `connect-src` does not allow `data:`.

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

/** Where a frame goes on the canvas: scaled to fit whole, from the top-left corner. */
export interface Placement {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** Fits a `frameW` × `frameH` picture in a `boxW` × `boxH` canvas, keeping its shape. */
export function placeFrame(frameW: number, frameH: number, boxW: number, boxH: number): Placement {
  if (frameW <= 0 || frameH <= 0 || boxW <= 0 || boxH <= 0) return { x: 0, y: 0, width: 0, height: 0 };
  const scale = Math.min(boxW / frameW, boxH / frameH);
  return { x: 0, y: 0, width: Math.round(frameW * scale), height: Math.round(frameH * scale) };
}

/**
 * Paints frames on one canvas and keeps the last, so a canvas resized (which clears it) shows
 * the same picture again at once, while the stream restarts at the new size.
 */
export function createPainter(canvas: () => HTMLCanvasElement | undefined, decode = decodeFrame) {
  let last: DecodedFrame | null = null;
  const paint = () => {
    const el = canvas();
    const ctx = el?.getContext("2d");
    if (!el || !ctx) return;
    ctx.clearRect(0, 0, el.width, el.height);
    if (!last) return;
    const at = placeFrame(last.width, last.height, el.width, el.height);
    ctx.drawImage(last.image, at.x, at.y, at.width, at.height);
  };
  return {
    /** Decodes and draws one frame; resolves once it is on the canvas. */
    async draw(data: string, mime: string): Promise<void> {
      const next = await decode(data, mime);
      last?.close();
      last = next;
      paint();
    },
    /** Sets the canvas's pixel size and draws the last frame again. */
    resize(width: number, height: number): void {
      const el = canvas();
      if (!el) return;
      if (el.width !== width) el.width = width;
      if (el.height !== height) el.height = height;
      paint();
    },
    /** Forgets the picture (a new page). */
    clear(): void {
      last?.close();
      last = null;
      paint();
    },
    dispose(): void {
      last?.close();
      last = null;
    },
  };
}
