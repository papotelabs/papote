// A `ui-pdf`'s document read through its plugin's handler in slices (packages/plugin/src/pdf.ts):
// `source` is called with `{ ...args, offset, length }` until the bytes it answers reach the
// `size` its first answer gave. Each answer is checked by the contract (`checkPdfChunk`): the same
// `size` every time, within the cap (refused at the first answer, before asking more), padded
// base64 of 1 to `length` bytes. The bytes go into one buffer of `size`, which pdf.js gets as is.
// Pure but for the calls.

import { MAX_PDF_BYTES, MAX_PDF_CALLS, PDF_CHUNK_BYTES, checkPdfChunk, type PdfChunkAsked } from "@papote/plugin";
import { callError } from "./runtimeErrors";

/** Calls a handler of the view's own plugin (`rt.callBackend`). */
export type PdfCall = (handler: string, args: Record<string, unknown>) => Promise<unknown>;

/** The document's bytes, or why not (a contract code or the handler's own). */
export type PdfBytes = { ok: true; bytes: Uint8Array } | { ok: false; code: string; message: string };

export interface PdfFetchOptions {
  /** Once aborted, no call is made and the fetch answers null. */
  signal?: AbortSignal;
  /** Bytes asked per call; {@link PDF_CHUNK_BYTES} by default. */
  chunk?: number;
  /** The largest document; {@link MAX_PDF_BYTES} by default. */
  max?: number;
  /** The most calls; {@link MAX_PDF_CALLS} by default. */
  calls?: number;
}

/** Reads the document `source` gives for `args`; null when `signal` aborted it first. */
export async function fetchPdf(call: PdfCall, source: string, args: Record<string, unknown>, options: PdfFetchOptions = {}): Promise<PdfBytes | null> {
  const chunk = options.chunk ?? PDF_CHUNK_BYTES;
  const max = options.max ?? MAX_PDF_BYTES;
  const calls = options.calls ?? MAX_PDF_CALLS;
  const aborted = () => options.signal?.aborted === true;
  let out: Uint8Array | null = null;
  let offset = 0;
  for (let n = 0; n < calls; n++) {
    if (aborted()) return null;
    const asked: PdfChunkAsked = out === null ? { offset, length: chunk } : { offset, length: Math.min(chunk, out.length - offset), size: out.length };
    let answer: unknown;
    try {
      answer = await call(source, { ...args, offset: asked.offset, length: asked.length });
    } catch (error) {
      if (aborted()) return null;
      const f = callError(error);
      return { ok: false, code: String(f.code), message: f.message };
    }
    if (aborted()) return null;
    const checked = checkPdfChunk(answer, asked, max);
    if (!checked.ok) return checked;
    out ??= new Uint8Array(checked.size);
    decodeInto(checked.data, out, offset);
    offset += checked.bytes;
    if (offset >= out.length) return { ok: true, bytes: out };
  }
  return { ok: false, code: "bad-answer", message: `The handler took more than ${calls} calls to give the document.` };
}

/** Writes padded base64 `data` (already checked) into `out` from `at`. */
export function decodeInto(data: string, out: Uint8Array, at: number): void {
  const text = atob(data);
  for (let i = 0; i < text.length; i++) out[at + i] = text.charCodeAt(i);
}
