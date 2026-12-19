// `ui-image`'s contract: a raster image or an SVG a view shows, drawn by the shell. The bytes never
// cross the worker (a view's message over 1,000,000 bytes stops it): the shell calls the view's own
// plugin's handler `source` with `args` itself, as `ui-diff` reads a side, checks the answer
// (`checkImageAnswer`) and draws it as `<img src="data:…;base64,…">`, the only form the shell's
// CSP allows. An SVG is only ever an `<img>`, never inlined, so its scripts never run.

/** The image types `ui-image` draws. */
export type ImageMime = "image/png" | "image/jpeg" | "image/webp" | "image/gif" | "image/svg+xml";

/** The values of {@link ImageMime}: any other `mime` in a handler's answer is refused (`bad-mime`). */
export const IMAGE_MIME_TYPES = ["image/png", "image/jpeg", "image/webp", "image/gif", "image/svg+xml"] as const satisfies readonly ImageMime[];

/**
 * The largest image `ui-image` draws, in bytes once decoded: 2.5 MiB (2,621,440 bytes). Its base64
 * is about 3.4 MiB, which keeps a handler's answer under its 4 MiB line. A larger one is refused
 * (`too-large`): a backend checks a file's size against it before reading it.
 */
export const MAX_IMAGE_BYTES = 2_621_440;

/** `contain`: fitted in the box, centred, never scaled past its natural size. `none`: natural size, scrollable. */
export type ImageFit = "contain" | "none";
export const IMAGE_FITS = ["contain", "none"] as const satisfies readonly ImageFit[];

/** `plain`: the view's background. `checker`: a checkerboard behind, to show transparency. */
export type ImageBackdrop = "checker" | "plain";
export const IMAGE_BACKDROPS = ["plain", "checker"] as const satisfies readonly ImageBackdrop[];

/** The props of `ui-image`. */
export interface ImageProps {
  /** The image's alt text: required, not blank. */
  label: string;
  /** A handler of the view's own plugin; the shell calls it with `args` and draws its {@link ImageAnswer}. */
  source: string;
  /** Passed to the handler (Files: `{ path }`). An object; `{}` when left out. */
  args?: Record<string, unknown>;
  /** When it changes the shell calls the handler again (Files: the file's version). */
  rev?: string | number;
  /** `contain` when left out or unknown. */
  fit?: ImageFit;
  /** `plain` when left out or unknown. */
  backdrop?: ImageBackdrop;
}

/** What the `source` handler answers: one call, no chunking. */
export interface ImageAnswer {
  /** One of {@link IMAGE_MIME_TYPES}. */
  mime: ImageMime;
  /** The image's bytes, standard base64 with its `=` padding, at most {@link MAX_IMAGE_BYTES} decoded. */
  data: string;
}

/**
 * Why `ui-image` shows no image: `bad-props` (no `label`, a `source` that is no handler name, `args`
 * not an object, `rev` neither text nor a number), `bad-answer` (not `{ mime, data }`), `bad-mime`,
 * `bad-base64`, `too-large`, `decode` (the browser could not draw it), or the handler's own code.
 */
export type ImageErrorCode = "bad-props" | "bad-answer" | "bad-mime" | "bad-base64" | "too-large" | "decode";

/**
 * A point on the image in its own pixels: its natural size, `0, 0` its top-left corner, whatever
 * size it is drawn at (a map converts it to a latitude and longitude). Kept within the image, to
 * two decimals.
 */
export interface ImagePoint {
  x: number;
  y: number;
}

/** The keys held during a pointer event of `ui-image`. */
export interface ImageModifiers {
  shift: boolean;
  ctrl: boolean;
  alt: boolean;
  meta: boolean;
}

/** `click`: pressed and let go without moving, at `x, y`; `button` 0 main, 1 middle, 2 secondary. */
export interface ImageClick extends ImagePoint, ImageModifiers {
  button: number;
}

/**
 * `drag` and `dragend`: the main button held and moved: `x, y` where the pointer is now, `dx, dy`
 * how far it moved since it was pressed, both in the image's own pixels.
 */
export interface ImageDrag extends ImagePoint, ImageModifiers {
  dx: number;
  dy: number;
}

/** `wheel`: one wheel step over `x, y`: `deltaY` -1 up (away from the person: a map zooms in), 1 down. */
export interface ImageWheel extends ImagePoint, ImageModifiers {
  deltaY: -1 | 1;
}

/** How far, in CSS pixels, the pointer moves while pressed before it is a drag rather than a click. */
export const IMAGE_DRAG_THRESHOLD = 4;
/** `drag` is sent at most this often, in milliseconds; `dragend` always comes with the last place. */
export const IMAGE_DRAG_EVERY_MS = 50;
/** `wheel` is sent at most this often, in milliseconds: a touchpad's flood of small steps is one step. */
export const IMAGE_WHEEL_EVERY_MS = 100;

/**
 * The events of `ui-image`. The pointer ones are opt-in: the shell sends `click`, `drag`, `dragend`
 * and `wheel` only to a view that listens to them, and only then takes the wheel from the page's
 * scrolling (`wheel`) or shows a grab cursor (`drag`). They come from a mouse, a pen or a touch; a
 * view that acts on them gives the same actions as buttons too (zoom, move), for the keyboard and
 * screen readers, which read the image's `label`.
 */
export interface ImageEvents {
  /** The image is drawn: its natural size, in CSS pixels. Sent for each image fetched. */
  load: { width: number; height: number };
  /** No image could be shown; see {@link ImageErrorCode}. The shell shows a short line in its place. */
  error: { code: string; message: string };
  /** Pressed and let go without moving more than {@link IMAGE_DRAG_THRESHOLD}; see {@link ImageClick}. */
  click: ImageClick;
  /** The main button held and moving, at most every {@link IMAGE_DRAG_EVERY_MS}; see {@link ImageDrag}. */
  drag: ImageDrag;
  /** The drag ended (let go, or the browser took the pointer): where it ended and the whole move. */
  dragend: ImageDrag;
  /** A wheel step, at most every {@link IMAGE_WHEEL_EVERY_MS}; see {@link ImageWheel}. */
  wheel: ImageWheel;
}

/** A handler name: dot-separated words, the same rule as the editor's and the diff's `source`. */
const HANDLER = /^[A-Za-z][A-Za-z0-9_-]*(\.[A-Za-z][A-Za-z0-9_-]*)*$/;
const BASE64 = /^[A-Za-z0-9+/]*={0,2}$/;

const isObject = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);

/** Why the props of a `ui-image` cannot fetch an image (`bad-props`), or null. `fit` and `backdrop` fall back instead. */
export function imagePropsProblem(props: unknown): string | null {
  if (!isObject(props)) return "ui-image: props must be an object.";
  if (typeof props.label !== "string" || props.label.trim() === "") return "ui-image: label (the alt text) is required.";
  if (typeof props.source !== "string" || !HANDLER.test(props.source)) return "ui-image: source must name a handler of the view's plugin.";
  if (props.args !== undefined && props.args !== null && !isObject(props.args)) return "ui-image: args must be an object.";
  const rev = props.rev;
  if (rev !== undefined && rev !== null && typeof rev !== "string" && !(typeof rev === "number" && Number.isFinite(rev))) {
    return "ui-image: rev must be a string or a number.";
  }
  return null;
}

/** The decoded size of padded base64 `data` (whose length is a multiple of 4). */
export function base64Bytes(data: string): number {
  let pad = 0;
  if (data.endsWith("==")) pad = 2;
  else if (data.endsWith("=")) pad = 1;
  return (data.length / 4) * 3 - pad;
}

/** A handler's answer, checked: the image to draw, or why not. */
export type ImageCheck = { ok: true; mime: ImageMime; data: string; bytes: number } | { ok: false; code: ImageErrorCode; message: string };

/**
 * Checks an answer as `ui-image` does: `{ mime, data }` strings, `mime` one of the five (any case,
 * trimmed), `data` non-empty padded base64 (nothing that could break out of a `data:` URL) of at
 * most `maxBytes` decoded.
 */
export function checkImageAnswer(answer: unknown, maxBytes: number = MAX_IMAGE_BYTES): ImageCheck {
  if (!isObject(answer) || typeof answer.mime !== "string" || typeof answer.data !== "string") {
    return { ok: false, code: "bad-answer", message: "The handler answered no { mime, data }." };
  }
  const mime = answer.mime.trim().toLowerCase();
  if (!(IMAGE_MIME_TYPES as readonly string[]).includes(mime)) {
    return { ok: false, code: "bad-mime", message: `${answer.mime.slice(0, 64)} is not an image type that can be shown (PNG, JPEG, WebP, GIF, SVG).` };
  }
  const data = answer.data;
  // Over the cap before the pattern: no need to scan a body that is refused anyway.
  if (Math.floor(data.length / 4) * 3 > maxBytes + 2) return tooLarge(maxBytes);
  if (data.length === 0 || data.length % 4 !== 0 || !BASE64.test(data)) {
    return { ok: false, code: "bad-base64", message: "The image's data is not base64." };
  }
  const bytes = base64Bytes(data);
  if (bytes > maxBytes) return tooLarge(maxBytes);
  return { ok: true, mime: mime as ImageMime, data, bytes };
}

function tooLarge(maxBytes: number): ImageCheck {
  const mb = (maxBytes / (1024 * 1024)).toFixed(1).replace(/\.0$/, "");
  return { ok: false, code: "too-large", message: `The image is over ${mb} MB.` };
}
