// The looks of files in conversations that are not images: the draft's chips (name, size, upload
// progress, ✕) and a sent message's chips. Each list written whole (look.ts).

import { cx } from "../lib/native";

/** The strip of file chips inside the composer's box, above the text. */
export const STRIP = "m-0 flex list-none flex-wrap gap-2 p-0";
/** One draft file: its icon, name, size, and the ✕ at its end; its progress bar along its foot. */
export const CHIP = cx(
  "relative flex max-inline-full min-inline-0 items-center gap-1.5 overflow-hidden rounded-sm border border-border bg-surface-2",
  "py-0.5 ps-2 pe-0.5 text-xs",
);
/** A failed one: its border says so, its reason beside its name. */
export const CHIP_FAILED = "border-bad-border";
export const ICON = "flex-none";
/** The name, cut with an ellipsis; the whole on hover. */
export const NAME = "min-inline-0 max-inline-[16rem] truncate";
export const SIZE = "flex-none text-muted";
export const ERROR = "min-inline-0 max-inline-[16rem] truncate text-bad-text";
/** How far it uploaded: a line along the chip's foot. */
export const BAR = "pointer-events-none absolute inset-be-0 start-0 block-[2px] bg-accent transition-[inline-size]";
/** The ✕: the library's small icon button, kept in the chip's height. */
export const REMOVE = "flex-none";

/** A sent message's files, after its images and before its text. */
export const MSG_FILES = "m-0 flex list-none flex-wrap gap-2 p-0 not-last:mbe-2";
export const MSG_CHIP = "flex max-inline-full min-inline-0 items-center gap-1.5 rounded-sm bg-white/15 px-2 py-1 text-xs";
export const MSG_SIZE = "flex-none opacity-80";
