// The looks of the `file` card (FileCard.tsx), as Tailwind class lists written whole (look.ts):
// thumbnails that fit the conversation's width, and the chips of the files that are no image.

import { cx } from "../lib/native";

/** The images, side by side while they fit. */
export const IMAGES = "flex flex-wrap gap-2";
/** Holds one image: never wider than the card, so a large screenshot shrinks to fit. */
export const IMAGE_SLOT = "flex min-inline-0 max-inline-full flex-none";
/** The thumbnail's button: the library's button reshaped to hold the picture. */
export const IMAGE_BUTTON = cx(
  "inline-auto! block-auto! min-inline-0 max-inline-full justify-center overflow-hidden rounded-sm! border-border! bg-surface-2! p-0!",
  "focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent",
);
/** Within 28rem by 18rem, never larger than itself nor than the card. */
export const IMAGE = "block max-inline-full max-block-[18rem] inline-auto block-auto object-contain [max-inline-size:min(28rem,100%)]";
/** An image loading, gone or failed. */
export const IMAGE_BOX = "grid min-inline-[10rem] min-block-[5rem] place-items-center rounded-sm border border-border bg-surface-2 p-2 text-center text-xs text-muted";

/** The chips of the other files. */
export const CHIPS = "m-0 flex list-none flex-wrap gap-2 p-0";
export const CHIP_ITEM = "flex min-inline-0 max-inline-full flex-col gap-1";
export const CHIP = "max-inline-full min-inline-0";
/** The name, cut with an ellipsis. */
export const CHIP_NAME = "min-inline-0 max-inline-[20rem] truncate";
export const CHIP_DETAIL = "flex-none text-xs text-muted";
