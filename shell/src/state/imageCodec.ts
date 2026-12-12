// The browser's half of preparing an image: decoding it (`createImageBitmap`, which also refuses
// an image whose body is broken though its header reads) and drawing it again at a size, as PNG
// or JPEG. Behind an interface so the rules (draftImages.ts) run in the tests without a DOM.

/** A decoded image, drawn again on demand. */
export interface Decoded {
  readonly width: number;
  readonly height: number;
  /** The image drawn at that size, encoded; null when the browser cannot encode it. */
  encode(width: number, height: number, mime: "image/png" | "image/jpeg"): Promise<Uint8Array | null>;
  /** Frees the decoded pixels. */
  close(): void;
}

export interface ImageCodec {
  /** Decodes the whole image; null when it does not decode. */
  decode(blob: Blob): Promise<Decoded | null>;
}

/** JPEG quality when an image is still over the size limit as PNG. */
const JPEG_QUALITY = 0.9;

async function canvasBlob(bitmap: ImageBitmap, width: number, height: number, mime: string): Promise<Blob | null> {
  if (typeof OffscreenCanvas !== "undefined") {
    const canvas = new OffscreenCanvas(width, height);
    const ctx = canvas.getContext("2d");
    if (!ctx) return null;
    ctx.drawImage(bitmap, 0, 0, width, height);
    return canvas.convertToBlob({ type: mime, quality: JPEG_QUALITY });
  }
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d");
  if (!ctx) return null;
  ctx.drawImage(bitmap, 0, 0, width, height);
  return new Promise((resolve) => { canvas.toBlob(resolve, mime, JPEG_QUALITY); });
}

/** The codec of the page the shell runs in. */
export const browserCodec: ImageCodec = {
  async decode(blob) {
    let bitmap: ImageBitmap;
    try {
      bitmap = await createImageBitmap(blob);
    } catch {
      return null;
    }
    return {
      width: bitmap.width,
      height: bitmap.height,
      async encode(width, height, mime) {
        const out = await canvasBlob(bitmap, width, height, mime);
        // A browser that cannot write the type falls back to PNG: take only what was asked.
        if (out?.type !== mime) return null;
        return new Uint8Array(await out.arrayBuffer());
      },
      close() { bitmap.close(); },
    };
  },
};
