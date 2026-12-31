// The Start dialog's classes (look files: each list written whole). The preview marks each value by
// its source with a fill in the source's tone and an underline of its own style (solid, dotted,
// dashed), so the sources differ without colour too; a screen reader hears the source in words.

import type { PartSource } from "@bindings/PartSource";

/** The body: one column, two from 40rem of the dialog's width. */
export const BODY = "@container/start flex min-block-0 flex-col gap-4";
export const COLUMNS = "grid grid-cols-1 gap-4 @min-[40rem]/start:grid-cols-2";
export const COLUMN = "flex min-inline-0 flex-col gap-3";
export const NOTE = "m-0 text-xs text-muted";
export const NOTE_LIST = "m-0 flex list-none flex-col gap-1 p-0 text-xs text-muted";
export const HEAD_ROW = "flex flex-wrap items-center justify-between gap-2";

/** The rendered message: its text as it is sent, line breaks and spaces kept. */
export const PREVIEW = "m-0 max-block-[24rem] overflow-auto whitespace-pre-wrap break-words rounded-md border border-border bg-surface-2 p-3 font-mono text-xs leading-relaxed text-text";

const VALUE = "rounded-sm px-[0.2em] underline underline-offset-2 decoration-2";
export const VALUE_BY: Record<PartSource, string> = {
  env: `${VALUE} bg-accent-soft text-accent-text decoration-solid`,
  papote: `${VALUE} bg-surface text-text decoration-dotted`,
  fact: `${VALUE} bg-surface text-text decoration-dotted`,
  input: `${VALUE} bg-ok-bg text-ok-text decoration-dashed`,
};
export const VALUE_MISSING = `${VALUE} bg-bad-bg text-bad-text decoration-wavy`;

export const LEGEND = "m-0 flex list-none flex-wrap gap-x-3 gap-y-1 p-0 text-xs text-muted";
export const LEGEND_ITEM = "flex items-center gap-1";

/** The footer, kept in sight at the dialog's end however tall the body. */
export const FOOT = "sticky bottom-0 z-[1] flex flex-wrap items-center justify-between gap-2 bg-surface pbs-2";
export const FOOT_END = "ms-auto flex flex-wrap items-center gap-2";

export const ERROR_LINE = "m-0 text-xs text-bad-text";
export const ERROR_ROW = "flex flex-wrap items-center gap-2";
