// The looks of images in conversations: the composer's thumbnails and drop outline, a sent
// message's images and the dialog that shows one larger. Each list written whole (look.ts).

import { cx } from "../lib/native";

/** The strip of thumbnails inside the composer's box, above the text. */
export const STRIP = "m-0 flex list-none flex-wrap gap-2 p-0";
/** One 64 px square thumbnail, the ✕ on its corner. */
export const THUMB = "relative inline-[64px] block-[64px] flex-none";
/** The thumbnail itself, a button that opens it larger; the library's button reshaped to a tile. */
export const THUMB_BUTTON = cx(
  "inline-full! block-full! justify-center overflow-hidden rounded-sm! border-border! bg-surface-2! p-0!",
  "focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent",
);
export const THUMB_IMG = "inline-full block-full object-cover";
/** A failed thumbnail: its reason, in small type, on the tile. */
export const THUMB_FAILED = cx(
  "flex inline-full block-full items-center justify-center overflow-hidden rounded-sm border border-bad-border bg-surface-2 p-1",
  "text-center text-[0.65rem] leading-tight text-bad-text [overflow-wrap:anywhere]",
);
/** A thumbnail not decoded yet. */
export const THUMB_PENDING = "inline-full block-full rounded-sm border border-border bg-surface-2";
/** The spinner over an uploading thumbnail. */
export const THUMB_BUSY = "absolute inset-0 grid place-items-center rounded-sm bg-surface/70";
/**
 * The ✕, on the top right corner, over the tile's edge: 24 px drawn; on a phone the library's 44 px
 * touch height gives way to a transparent ring that keeps the 44 px to tap.
 */
export const THUMB_REMOVE = cx(
  "absolute! inset-bs-[-0.5rem] end-[-0.5rem] inline-[1.5rem]! block-[1.5rem]! border-border-strong! bg-surface! shadow-pop",
  "[&_.ui-icon]:inline-[0.8rem]! [&_.ui-icon]:block-[0.8rem]!",
  "max-regular:min-block-0! max-regular:after:absolute max-regular:after:inset-[-10px] max-regular:after:content-['']",
);
/** The box while an image is dragged over the composer: a dashed outline. */
export const DROPPING = "outline-2 outline-dashed outline-offset-2 outline-accent";
/** "Drop an image to attach it", over the box. */
export const DROP_HINT = "pointer-events-none absolute inset-3 grid place-items-center rounded-md bg-surface/85 text-sm font-semibold text-accent-text";
/** The composer's refusal (not an image, too many, a model that reads none). */
export const NOTICE = "m-0 mbs-1 text-xs text-bad-text";

/** A sent message's images, before its text. */
export const MSG_IMAGES = "flex flex-wrap gap-2 not-last:mbe-2";
/** Holds a sent image at its size (boxWithin), whatever it shows. */
export const MSG_IMAGE_SLOT = "flex-none";
/** One sent image: within 240×180, of its own proportions (its size comes from the block). */
export const MSG_IMAGE = cx(
  "inline-full! block-full! justify-center overflow-hidden rounded-sm! border-0! bg-surface-2! p-0!",
  "focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-white",
);
export const MSG_IMAGE_IMG = "block inline-full block-full object-contain";
/** The box of an image loading, or gone. */
export const MSG_IMAGE_BOX = "grid inline-full block-full place-items-center rounded-sm bg-white/15 p-2 text-center text-xs";

/** The dialog showing an image larger: as wide as the window allows. */
export const BIG_DIALOG = "inline-[min(72rem,calc(100%-2*var(--space-5)))]!";
export const BIG_IMG = "mx-auto block max-inline-full max-block-[75vh] object-contain";
