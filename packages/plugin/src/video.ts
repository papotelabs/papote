// `ui-video`'s contract: a short clip a view shows inline, looping like a GIF, drawn by the shell.
// As `ui-image`'s, the bytes never cross the worker: the shell calls the view's own plugin's handler
// `source` with `args` itself, checks the answer (`checkVideoAnswer`) and draws it as
// `<video src="data:video/webm;base64,…">`, the form the shell's CSP (`media-src data:`) allows.

import { BASE64, isObject, sourcePropsProblem } from "./sourceProps.js";

/** The video types `ui-video` draws. */
export type VideoMime = "video/webm";

/** The values of {@link VideoMime}: any other `mime` in a handler's answer is refused (`bad-mime`). */
export const VIDEO_MIME_TYPES = ["video/webm"] as const satisfies readonly VideoMime[];

/**
 * The largest clip `ui-video` draws, in bytes once decoded: 2.5 MiB (2,621,440 bytes), what keeps
 * the handler's answer under its 4 MiB line. A larger one is refused (`too-large`).
 */
export const MAX_VIDEO_BYTES = 2_621_440;

/** The props of `ui-video`. */
export interface VideoProps {
  /** The clip's accessible name (its `aria-label`): required, not blank. */
  label: string;
  /** A handler of the view's own plugin; the shell calls it with `args` and draws its {@link VideoAnswer}. */
  source: string;
  /** Passed to the handler. An object; `{}` when left out. */
  args?: Record<string, unknown>;
  /** When it changes the shell calls the handler again. */
  rev?: string | number;
  /** Play again at the end. Default `true`. */
  loop?: boolean;
  /** No sound. Default `true`. */
  muted?: boolean;
  /** Play when drawn. Default `true`; never when the person prefers reduced motion. */
  autoplay?: boolean;
  /** The browser's play, pause and seek controls. Default `true`. */
  controls?: boolean;
  /** The tallest the clip is drawn, in CSS pixels (a number from 40 to 1200). Default 240. */
  maxHeight?: number;
}

/** What the `source` handler answers: one call, no chunking. */
export interface VideoAnswer {
  /** One of {@link VIDEO_MIME_TYPES}. */
  mime: VideoMime;
  /** The clip's bytes, standard base64 with its `=` padding, at most {@link MAX_VIDEO_BYTES} decoded. */
  data: string;
}

/** Why `ui-video` shows no clip: `bad-props`, `bad-answer`, `bad-mime`, `bad-base64`, `too-large`, `decode`, or the handler's own code. */
export type VideoErrorCode = "bad-props" | "bad-answer" | "bad-mime" | "bad-base64" | "too-large" | "decode";

/** The events of `ui-video`. */
export interface VideoEvents {
  /** The clip is ready: its natural size, in CSS pixels. Sent for each clip fetched. */
  load: { width: number; height: number };
  /** No clip could be shown; see {@link VideoErrorCode}. The shell shows a short line in its place. */
  error: { code: string; message: string };
}

/** The default and the bounds of `maxHeight`, in CSS pixels. */
export const VIDEO_MAX_HEIGHT = { default: 240, min: 40, max: 1200 } as const;

/** Why the props of a `ui-video` cannot fetch a clip (`bad-props`), or null. The flags and `maxHeight` fall back instead. */
export function videoPropsProblem(props: unknown): string | null {
  return sourcePropsProblem("ui-video", props, "label (the accessible name)");
}

/** A handler's answer, checked: the clip to draw, or why not. */
export type VideoCheck = { ok: true; mime: VideoMime; data: string; bytes: number } | { ok: false; code: VideoErrorCode; message: string };

/**
 * Checks an answer as `ui-video` does: `{ mime, data }` strings, `mime` `video/webm` (any case,
 * trimmed), `data` non-empty padded base64 of at most `maxBytes` decoded.
 */
export function checkVideoAnswer(answer: unknown, maxBytes: number = MAX_VIDEO_BYTES): VideoCheck {
  if (!isObject(answer) || typeof answer.mime !== "string" || typeof answer.data !== "string") {
    return { ok: false, code: "bad-answer", message: "The handler answered no { mime, data }." };
  }
  const mime = answer.mime.trim().toLowerCase();
  if (!(VIDEO_MIME_TYPES as readonly string[]).includes(mime)) {
    return { ok: false, code: "bad-mime", message: `${answer.mime.slice(0, 64)} is not a video type that can be shown (WebM).` };
  }
  const data = answer.data;
  if (Math.floor(data.length / 4) * 3 > maxBytes + 2) return tooLarge(maxBytes);
  if (data.length === 0 || data.length % 4 !== 0 || !BASE64.test(data)) {
    return { ok: false, code: "bad-base64", message: "The video's data is not base64." };
  }
  const pad = data.endsWith("==") ? 2 : data.endsWith("=") ? 1 : 0;
  const bytes = (data.length / 4) * 3 - pad;
  if (bytes > maxBytes) return tooLarge(maxBytes);
  return { ok: true, mime: mime as VideoMime, data, bytes };
}

function tooLarge(maxBytes: number): VideoCheck {
  const mb = (maxBytes / (1024 * 1024)).toFixed(1).replace(/\.0$/, "");
  return { ok: false, code: "too-large", message: `The video is over ${mb} MB.` };
}
