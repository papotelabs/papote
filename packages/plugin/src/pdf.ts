// `ui-pdf`'s contract: a PDF document a view shows, its pages one under another in a vertical
// scroll, drawn by the shell with pdf.js. View and scroll only: no text search, no annotations, no
// printing, no links. As `ui-image`'s, the bytes never cross the worker (a view's message over
// 1,000,000 bytes stops it): the shell calls the view's own plugin's handler `source` itself.
//
// A handler's answer must stay under its 4 MiB line and a PDF is often larger, so the shell reads it
// in slices. It calls `source` with `{ ...args, offset, length }` (`offset` and `length` win over
// keys of the same name in `args`): the bytes from `offset`, at most `length` of them, `length`
// being at most PDF_CHUNK_BYTES. The handler answers {@link PdfChunk}: `data`, those bytes as padded
// base64, and `size`, the whole file's length in bytes. The first call is `offset: 0`; the shell
// then asks from where the bytes it holds end, until it has `size` of them. A slice may be shorter
// than asked (the shell asks for the rest next), never empty before the end, never longer; the
// shell makes at most MAX_PDF_CALLS calls for one document. Every
// answer must give the same `size` (`changed` when the file changed under the reading). A `size`
// over MAX_PDF_BYTES is refused (`too-large`) at the first answer, before anything more is asked:
// a backend may as well refuse it itself, checking the file's size before reading.
//
// The document reaches pdf.js as bytes, never as a URL, with no script (`isEvalSupported: false`,
// no scripting, no XFA) and no link: the pages are drawn on canvases and nothing in them is
// clickable, fetched or run.

import { base64Bytes } from "./image.js";
import { BASE64, isObject, sourcePropsProblem } from "./sourceProps.js";

/**
 * The most bytes the shell asks for in one call: 2 MiB (2,097,152 bytes). Its base64 is 2,796,204
 * characters, which keeps a handler's answer well under its 4 MiB line.
 */
export const PDF_CHUNK_BYTES = 2_097_152;

/** The largest PDF `ui-pdf` reads: 64 MiB (67,108,864 bytes), 32 calls at most. Larger: `too-large`. */
export const MAX_PDF_BYTES = 67_108_864;

/**
 * The most calls of `source` for one document: 128, four times what a document at the cap takes in
 * whole slices. A handler whose slices are much shorter than asked runs out (`bad-answer`).
 */
export const MAX_PDF_CALLS = 128;

/** The props of `ui-pdf`. */
export interface PdfProps {
  /** What the document is, for assistive software (Files: the file's name): required, not blank. */
  label: string;
  /** A handler of the view's own plugin; the shell calls it with `{ ...args, offset, length }`, see {@link PdfChunk}. */
  source: string;
  /** Passed to the handler (Files: `{ path }`). An object; `{}` when left out. */
  args?: Record<string, unknown>;
  /**
   * When it changes the shell reads the document again (Files: the file's version), and shows the
   * one it has until the new one is ready.
   */
  rev?: string | number;
}

/** What the shell adds to `args` for each call of `source`. */
export interface PdfChunkArgs {
  /** The first byte asked for, from 0. */
  offset: number;
  /** The most bytes asked for, 1 to {@link PDF_CHUNK_BYTES}. */
  length: number;
}

/** What the `source` handler answers, for each slice. */
export interface PdfChunk {
  /** The bytes from `offset`, 1 to `length` of them (0 only at the end), standard base64 with its `=` padding. */
  data: string;
  /** The whole file's length in bytes, the same in every answer. */
  size: number;
}

/**
 * Why `ui-pdf` shows no document: `bad-props` (no `label`, a `source` that is no handler name,
 * `args` not an object, `rev` neither text nor a number), `bad-answer` (not `{ data, size }`, a
 * `size` that is no whole number, a slice empty before the end or longer than asked), `bad-base64`,
 * `too-large`, `changed` (the `size` changed between slices), `password` (the PDF is encrypted),
 * `decode` (pdf.js could not read it), or the handler's own code.
 */
export type PdfErrorCode = "bad-props" | "bad-answer" | "bad-base64" | "too-large" | "changed" | "password" | "decode";

/** The events of `ui-pdf`. */
export interface PdfEvents {
  /** The document is open: its number of pages. Sent for each document read (again on a new `rev`). */
  load: { pages: number };
  /** No document could be shown; see {@link PdfErrorCode}. The shell shows a short line in its place. */
  error: { code: string; message: string };
}

/** Why the props of a `ui-pdf` cannot read a document (`bad-props`), or null. */
export function pdfPropsProblem(props: unknown): string | null {
  return sourcePropsProblem("ui-pdf", props);
}

/** What one answer is checked against: the slice asked for and, after the first, the `size` given. */
export interface PdfChunkAsked extends PdfChunkArgs {
  /** The `size` of the first answer; left out for the first. */
  size?: number;
}

/** One answer, checked: its base64 and how many bytes it holds, with the file's size; or why not. */
export type PdfChunkCheck = { ok: true; data: string; bytes: number; size: number } | { ok: false; code: PdfErrorCode; message: string };

/**
 * Checks one answer of `source` as `ui-pdf` does: `{ data, size }`, `size` a whole number of at
 * most `maxBytes` and the same as before, `data` padded base64 (empty only when `offset` is the end)
 * of 1 to `length` bytes, none past `size`.
 */
export function checkPdfChunk(answer: unknown, asked: PdfChunkAsked, maxBytes: number = MAX_PDF_BYTES): PdfChunkCheck {
  if (!isObject(answer) || typeof answer.data !== "string" || typeof answer.size !== "number") {
    return bad("The handler answered no { data, size }.");
  }
  const { data, size } = answer;
  if (!Number.isSafeInteger(size) || size < 0) return bad("The handler's size is not a whole number of bytes.");
  if (asked.size !== undefined && size !== asked.size) {
    return { ok: false, code: "changed", message: "The document changed while it was read." };
  }
  if (size > maxBytes) return tooLarge(maxBytes);
  const want = Math.min(asked.length, size - asked.offset);
  // Over what was asked before the pattern: no need to scan a body that is refused anyway.
  if (Math.floor(data.length / 4) * 3 > Math.max(want, 0) + 2) return bad("The handler answered more bytes than asked.");
  if (data.length % 4 !== 0 || !BASE64.test(data)) return { ok: false, code: "bad-base64", message: "The document's data is not base64." };
  const bytes = base64Bytes(data);
  if (bytes > want) return bad("The handler answered more bytes than asked.");
  if (bytes === 0 && want > 0) return bad("The handler answered no bytes before the end of the document.");
  return { ok: true, data, bytes, size };
}

function bad(message: string): PdfChunkCheck {
  return { ok: false, code: "bad-answer", message };
}

function tooLarge(maxBytes: number): PdfChunkCheck {
  const mb = (maxBytes / (1024 * 1024)).toFixed(1).replace(/\.0$/, "");
  return { ok: false, code: "too-large", message: `The document is over ${mb} MB.` };
}
