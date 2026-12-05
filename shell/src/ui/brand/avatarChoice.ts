// A workspace's avatar as chosen in Settings › This workspace (`Workspace.avatar`): what to draw for
// it, a new figure to try, and the steps that turn a picked image into what `settings.set` takes.
// Pure (no Solid, no DOM), so it can be tested; the drawing is Avatar.tsx's, the canvas
// avatarImage.ts's.

import type { WorkspaceAvatar as AvatarChoice } from "@bindings/WorkspaceAvatar";
import type { AvatarImageMime } from "@bindings/AvatarImageMime";
import type { AvatarPlace } from "@bindings/AvatarPlace";
import { AVATAR_COLOURINGS, AVATAR_FIGURES, workspaceFace, type AvatarColouring, type AvatarFigure, type Face } from "./avatarFace";

/** What a workspace's tile shows: a tangram face, a figure the person made, or the image it was given. */
export type AvatarShown =
  | { readonly kind: "face"; readonly face: Face }
  | { readonly kind: "custom"; readonly colouring: AvatarColouring; readonly places: readonly AvatarPlace[] }
  | { readonly kind: "image"; readonly src: string };

/**
 * What to draw: the stored figure, the figure made in the configurator, the stored image as a `data:` URL, or, with none stored (`null`,
 * or `undefined` from a server older than the field), the face derived from the slug.
 */
export function avatarShown(slug: string, avatar: AvatarChoice | null | undefined): AvatarShown {
  if (!avatar) return { kind: "face", face: workspaceFace(slug) };
  if (avatar.kind === "figure") return { kind: "face", face: { figure: avatar.figure, colouring: avatar.colouring } };
  if (avatar.kind === "custom") return { kind: "custom", colouring: avatar.colouring, places: avatar.places };
  return { kind: "image", src: `data:${avatar.mime};base64,${avatar.data}` };
}

/** A figure in a colouring, the 8 × 5 a workspace may wear. */
export interface FigureChoice {
  readonly figure: AvatarFigure;
  readonly colouring: AvatarColouring;
}

const COMBINATIONS = AVATAR_FIGURES.length * AVATAR_COLOURINGS.length;

function combination(index: number): FigureChoice {
  return {
    figure: AVATAR_FIGURES[index % AVATAR_FIGURES.length] ?? "cat",
    colouring: AVATAR_COLOURINGS[Math.floor(index / AVATAR_FIGURES.length)] ?? "fig",
  };
}

function indexOf(shown: AvatarShown): number {
  if (shown.kind !== "face") return -1;
  // Papote's square or colouring is not among the 40: any of them is different.
  const figure = (AVATAR_FIGURES as readonly string[]).indexOf(shown.face.figure);
  const colouring = (AVATAR_COLOURINGS as readonly string[]).indexOf(shown.face.colouring);
  if (figure < 0 || colouring < 0) return -1;
  return figure + AVATAR_FIGURES.length * colouring;
}

/**
 * A figure and colouring picked at random among the 40, never the one shown now (an image or a made
 * figure shown: any of them). `random` answers in [0, 1), as `Math.random` does.
 */
export function differentFigure(shown: AvatarShown, random: () => number): FigureChoice {
  const current = indexOf(shown);
  const count = current < 0 ? COMBINATIONS : COMBINATIONS - 1;
  let pick = Math.min(count - 1, Math.floor(random() * count));
  if (current >= 0 && pick >= current) pick += 1;
  return combination(pick);
}

/** The largest image the server takes, decoded (`WorkspaceAvatar::validate`). */
export const AVATAR_IMAGE_MAX_BYTES = 256 * 1024;
/** The side of the square an image is drawn at, at most: no image is drawn larger than it is. */
export const AVATAR_IMAGE_SIDE = 256;

/** The square cut from the middle of a width × height image, and the side it is drawn at. */
export function centreSquare(width: number, height: number): { sx: number; sy: number; side: number; out: number } {
  const side = Math.min(width, height);
  return {
    sx: Math.floor((width - side) / 2),
    sy: Math.floor((height - side) / 2),
    side,
    out: Math.max(1, Math.min(side, AVATAR_IMAGE_SIDE)),
  };
}

/** A `data:<mime>;base64,<data>` URL's type and plain base64; null for any other text. */
export function splitDataUrl(url: string): { mime: string; data: string } | null {
  const match = /^data:([^;,]+);base64,(.*)$/s.exec(url);
  if (!match) return null;
  const [, mime, data] = match;
  return mime && data ? { mime, data } : null;
}

/** How many bytes base64 text decodes to. */
export function base64Bytes(data: string): number {
  let padding = 0;
  if (data.endsWith("==")) padding = 2;
  else if (data.endsWith("=")) padding = 1;
  return Math.max(0, Math.floor((data.length * 3) / 4) - padding);
}

/** The tries, in order: WebP, PNG where WebP is not written, then smaller WebP and JPEG. */
export const ENCODE_TRIES: readonly { readonly mime: AvatarImageMime; readonly quality?: number }[] = [
  { mime: "image/webp", quality: 0.9 },
  { mime: "image/png" },
  { mime: "image/webp", quality: 0.75 },
  { mime: "image/jpeg", quality: 0.85 },
  { mime: "image/webp", quality: 0.5 },
  { mime: "image/jpeg", quality: 0.6 },
  { mime: "image/jpeg", quality: 0.4 },
];

/**
 * The first try the canvas writes in the type asked (a canvas that cannot write a type gives PNG
 * instead) and that fits the server's limit, as an avatar; null when none does. `encode` answers a
 * `data:` URL, as `canvas.toDataURL` does.
 */
export function encodeAvatar(encode: (mime: AvatarImageMime, quality: number | undefined) => string): AvatarChoice | null {
  for (const attempt of ENCODE_TRIES) {
    const parts = splitDataUrl(encode(attempt.mime, attempt.quality));
    if (parts?.mime !== attempt.mime || base64Bytes(parts.data) > AVATAR_IMAGE_MAX_BYTES) continue;
    return { kind: "image", mime: attempt.mime, data: parts.data };
  }
  return null;
}
