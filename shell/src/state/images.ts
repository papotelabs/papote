// What the composer decides about an image before it is uploaded (wiki: Conversations and agents,
// "Images in messages"): its type by its first bytes, never by its name or declared type; the
// limits; the size it is shrunk to; how it is named for a screen reader; and what a paste or a
// drop brings. Pure: the decoding and re-encoding are the browser's (imageCodec.ts).

import type { ImageMime } from "@bindings/ImageMime";

/** Defaults of the spec's limits; where their settings live is open. */
export const LIMITS = {
  /** Bytes of one image, as the core counts them: 5 MiB. */
  bytes: 5 * 1024 * 1024,
  /** A longer side above this is shrunk to it by the shell. */
  side: 2576,
  /** Images in one message. */
  perMessage: 8,
} as const;

/** The words the composer says. */
export const WORDS = {
  notImage: "Only images can be attached for now",
  tooMany: `At most ${LIMITS.perMessage} images can be sent in one message`,
  unreadable: "This image could not be read",
  tooBig: "Over 5 MiB, even shrunk",
  dropHint: "Drop an image to attach it",
  unavailable: "Image unavailable",
} as const;

/** "<Provider> cannot read images": the refusal when the conversation's model takes none. */
export function cannotRead(provider: string): string {
  return `${provider} cannot read images`;
}

const LABEL: Record<ImageMime, string> = {
  "image/png": "PNG",
  "image/jpeg": "JPEG",
  "image/webp": "WebP",
  "image/gif": "GIF",
};

/** The four types the API takes, by the file's first bytes; null for anything else (SVG included). */
export function sniffMime(head: Uint8Array): ImageMime | null {
  const starts = (bytes: readonly number[], at = 0) => bytes.every((b, i) => head[at + i] === b);
  if (starts([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])) return "image/png";
  if (starts([0xff, 0xd8, 0xff])) return "image/jpeg";
  if (starts([0x47, 0x49, 0x46, 0x38]) && (head[4] === 0x37 || head[4] === 0x39) && head[5] === 0x61) return "image/gif";
  if (starts([0x52, 0x49, 0x46, 0x46]) && starts([0x57, 0x45, 0x42, 0x50], 8)) return "image/webp";
  return null;
}

/** The size to draw it at: its own when the longer side is within `max`, else scaled down to `max`. */
export function fitWithin(width: number, height: number, max: number = LIMITS.side): { width: number; height: number } {
  const longer = Math.max(width, height);
  if (longer <= max) return { width, height };
  const scale = max / longer;
  return { width: Math.max(1, Math.round(width * scale)), height: Math.max(1, Math.round(height * scale)) };
}

/** A sent image's box: its proportions, within 240×180 CSS px, never larger than itself. */
export function boxWithin(width: number, height: number, maxWidth = 240, maxHeight = 180): { width: number; height: number } {
  if (width <= 0 || height <= 0) return { width: maxWidth, height: maxHeight };
  const scale = Math.min(1, maxWidth / width, maxHeight / height);
  return { width: Math.max(1, Math.round(width * scale)), height: Math.max(1, Math.round(height * scale)) };
}

/** "Image 1 of 2, 1280×720 PNG": the `alt` of a thumbnail, in the composer and in a message. */
export function imageAlt(index: number, count: number, width: number, height: number, mime: ImageMime): string {
  return `Image ${index + 1} of ${count}, ${width}×${height} ${LABEL[mime]}`;
}

/** Standard base64 of bytes, without a `data:` prefix (`attachment.add`'s `data`). */
export function toBase64(bytes: Uint8Array): string {
  let out = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) out += String.fromCodePoint(...bytes.subarray(i, i + chunk));
  return btoa(out);
}

/** Standard base64, padded: what a `data:` URL may hold. */
const BASE64 = /^[A-Za-z0-9+/]*={0,2}$/;

/** A `data:` URL for an image's base64, or null when the text is not base64 or the type not one of the four. */
export function dataUrl(mime: unknown, data: unknown): string | null {
  if (typeof mime !== "string" || !Object.hasOwn(LABEL, mime) || typeof data !== "string" || !BASE64.test(data)) return null;
  return `data:${mime};base64,${data}`;
}

/** What a clipboard offers: the part of a `DataTransfer` a paste reads. */
export interface ClipboardLike {
  getData(type: string): string;
  readonly files: ArrayLike<Blob>;
}

/**
 * The images a paste attaches: none when the clipboard holds text (the text wins and the browser
 * pastes it), else its files whose declared type is an image; any other file is ignored. The
 * declared type only picks them here: the first bytes decide afterwards.
 */
export function pastedImages(clipboard: ClipboardLike): Blob[] {
  if (clipboard.getData("text/plain") !== "") return [];
  return Array.from(clipboard.files).filter((f) => f.type.startsWith("image/"));
}

/** Whether a drag carries files (a dragged text or link does not open the drop outline). */
export function dragHasFiles(types: readonly string[]): boolean {
  return types.includes("Files");
}
