// The header search's looks (mockups search/redo 1 to 5): the opener, the panel dropping from the
// top (a sheet the window's width under regular), the field, the kinds, the rows and the notes.

import { buttonClass } from "../lib/Button";
import { cx } from "../lib/native";

/**
 * The opener: field-shaped from regular width so search is seen without hovering, narrower until
 * wide so it leaves the header tabs their room; the icon alone, as the bar's other icons, below.
 */
export const OPENER = cx(
  "justify-start gap-2 text-muted! font-normal! hover:text-text!",
  "regular:block-[1.75rem] regular:inline-[8.5rem] regular:bg-bg! regular:ps-[0.6rem]! regular:pe-[0.375rem]! regular:text-[0.8125rem]! wide:inline-[14.5rem]",
  "max-regular:inline-[44px] max-regular:justify-center max-regular:border-transparent! max-regular:bg-transparent! max-regular:px-0! [&_.ui-icon]:inline-[0.95rem]! [&_.ui-icon]:block-[0.95rem]!",
);
/** Its word: gone with the field's shape. */
export const OPENER_TEXT = "flex-1 text-start max-regular:hidden";
/** Its key: only where the field is wide. */
export const OPENER_KEY = "max-wide:hidden";

/** The modal box: no look of its own, on the scrim; at the top of the window under regular. */
export const DIALOG = cx(
  "m-auto mbs-[12vh] max-block-[calc(100vh-14vh)] max-inline-[100vw] inline-[min(45rem,calc(100vw-2*var(--space-4)))] overflow-visible border-0 bg-transparent p-0 text-text backdrop:bg-backdrop",
  "max-regular:mbs-0 max-regular:inline-[100vw]",
);
export const PANEL = cx(
  "flex max-block-[min(40rem,76vh)] flex-col overflow-hidden rounded-lg bg-surface shadow-pop motion-safe:animate-dialog",
  "max-regular:max-block-[85vh] max-regular:rounded-ss-none max-regular:rounded-se-none",
);

export const FIELD_ROW = "flex flex-none items-center gap-[0.625rem] block-[3.25rem] border-be border-border ps-4 pe-3 text-muted max-regular:ps-[0.875rem] max-regular:pe-[0.875rem] [&>.ui-icon]:inline-[1.1rem] [&>.ui-icon]:block-[1.1rem]";
export const INPUT = "min-inline-0 flex-1 border-0 bg-transparent p-0 text-[0.9375rem] text-text outline-none placeholder:text-muted max-regular:text-[16px]";
/** The kind narrowed to, inside the field (mockup 3). */
export const TOKEN = "inline-flex flex-none items-center gap-[0.375rem] block-[1.625rem] rounded-sm border border-accent-line bg-accent-soft ps-[0.5rem] text-xs font-semibold text-accent-text [&_.ui-icon]:inline-[0.875rem] [&_.ui-icon]:block-[0.875rem]";

export const KINDS = "m-0 flex flex-none flex-wrap gap-1 border-0 border-be border-border px-3 py-2 max-regular:px-[0.625rem]";
/** A kind with nothing to go to: dimmed by its colour (the muted text's, which reads at 4.5:1), never by opacity. */
export const KIND_EMPTY = "text-muted! [&_span]:text-muted!";
export const KIND_COUNT = "font-normal text-muted";

export const LIST = "relative min-block-0 flex-1 overflow-y-auto overscroll-contain ps-2 pe-2 pbs-1 pbe-2 max-regular:ps-[0.375rem]";
export const HEAD = "flex items-baseline gap-2 ps-[0.625rem] pe-[0.625rem] pbs-[0.625rem] pbe-[0.3rem] text-[0.6875rem] font-bold leading-[1.3] text-muted";
export const HEAD_COUNT = "font-normal";
export const SHOW_ALL = "ms-auto";
/**
 * The room a "Show all" takes in its heading, kept while it is not there: the same button's box
 * (44 px tall on a phone), unseen, so it coming late makes the heading no taller.
 */
export const SHOW_ALL_ROOM = cx(buttonClass("neutral", "low"), SHOW_ALL, "invisible pointer-events-none");
/** A missing kind's Retry, an option of the list drawn as a button; marked as a row is when chosen. */
export const RETRY = cx(buttonClass(), "cursor-pointer aria-selected:border-accent-line aria-selected:bg-accent-soft aria-selected:text-accent-text");
/** Recent's Clear, an option of the list drawn as a low button; marked as a row is when chosen. */
export const HEAD_ACTION = "ms-auto cursor-pointer rounded-sm px-2 py-[0.15rem] text-xs font-semibold text-text-2 hover:bg-bg aria-selected:bg-accent-soft aria-selected:text-accent-text";

export const ROW = cx(
  "flex min-block-[2.125rem] cursor-pointer items-center gap-3 rounded-sm ps-[0.625rem] pe-[0.625rem] py-[0.375rem] text-[0.8125rem] leading-[1.4] aria-selected:bg-accent-soft",
  "max-regular:min-block-[44px] max-regular:gap-[0.625rem] max-regular:ps-2 max-regular:pe-2",
);
export const ROW_ICON = "flex flex-none text-muted [&_.ui-icon]:inline-[1rem] [&_.ui-icon]:block-[1rem]";
export const ROW_TEXT = "min-inline-0 flex-1";
export const LINE = "block truncate";
export const PLACE = "ms-2 text-xs text-muted";
export const LINE2 = "block truncate text-xs text-muted";
export const MARK = "bg-transparent font-bold text-accent-text";
export const WHEN = "inline-[3.625rem] flex-none text-end text-[0.6875rem] text-muted";
export const STATE = "flex inline-[5.75rem] flex-none max-regular:inline-auto";
export const ENTER = "flex inline-[1.375rem] flex-none justify-end";
export const KBD = "flex-none whitespace-nowrap rounded-[4px] border border-border-strong bg-surface px-[0.3rem] py-[0.2rem] font-mono text-[0.625rem] font-semibold leading-none text-muted";

export const NONE = "block ps-[0.625rem] pe-[0.625rem] pbs-4 pbe-2";
export const NONE_TITLE = "block text-sm font-semibold [overflow-wrap:anywhere]";
export const NONE_TEXT = "block text-xs text-muted";
export const QUIET = "flex flex-wrap items-center gap-[0.625rem] ps-[0.625rem] pe-[0.625rem] pbs-[0.625rem] pbe-[0.375rem] text-xs text-muted";
export const QUIET_TEXT = "min-inline-0 flex-1";
export const OFFLINE = "mbs-2 flex items-start gap-[0.625rem] rounded-sm border border-pending-border bg-pending-bg px-3 py-[0.55rem] text-xs text-pending-text [&_.ui-icon]:flex-none";

export const FOOT = "flex min-block-[2.125rem] flex-none flex-wrap items-center gap-x-4 gap-y-1 border-bs border-border bg-bg ps-[0.875rem] pe-[0.875rem] py-1 text-[0.6875rem] text-muted max-regular:gap-x-[0.875rem] max-regular:ps-3 max-regular:pe-3";
export const FOOT_ITEM = "inline-flex items-center gap-[0.3rem]";
/** The hints a narrow window leaves out (they are hints, not ways to do something). */
export const FOOT_ITEM_WIDE = "inline-flex items-center gap-[0.3rem] max-regular:hidden";
export const FOOT_STATUS = "ms-auto";
