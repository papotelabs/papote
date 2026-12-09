// The top bar's shared looks (Topbar.tsx, HeaderTabs.tsx, and the icon buttons it holds).

import { cx } from "../lib/native";

/** Touch targets at compact width (the mockup's 44px). */
export const TOUCH = "max-regular:min-block-[44px]";

/**
 * The bar's icon buttons (Back, Forward, Search, the bell, the gear) from regular width: 1.75rem,
 * which keeps the bar about 40px high. Below it the library's 44px touch target holds.
 */
export const TB_ICON = "regular:inline-[1.75rem] regular:block-[1.75rem]";

/** A header tab: the bar's full height, the accent underline on the open one. */
export const TAB = cx(
  "relative inline-flex flex-none items-center gap-[0.4rem] border-be-2 border-be-transparent px-[0.7rem] text-sm whitespace-nowrap text-muted no-underline",
  "hover:bg-bg hover:text-text aria-[current=page]:border-be-accent aria-[current=page]:font-semibold aria-[current=page]:text-text",
  TOUCH,
);

/**
 * A tab's label: as wide as its semibold self whether open or not, so opening a tab does not
 * widen it and shift the tabs after it. A hidden, zero-high bold copy under the text sets the width.
 */
export const TAB_LABEL = "inline-flex flex-col items-center";
export const TAB_LABEL_SIZER = "invisible h-0 overflow-hidden font-semibold select-none";

/** A tab's icon: no colour of its own, so it takes its tab's text colour (muted, then text on hover and when open). */
export const TAB_ICON = "inline-flex items-center justify-center text-[0.85rem] [&_svg]:block-[1.05rem] [&_svg]:inline-[1.05rem]";

/** The small flask after an experimental plugin's tab label: the theme's red, smaller than the tab's icon. */
export const TAB_XP = "inline-flex items-center justify-center text-bad-text [&_svg]:block-[0.75rem] [&_svg]:inline-[0.75rem]";

/**
 * The bar: one row. Above the whole frame (z 30), its popovers too. From regular width its
 * controls are at most 1.75rem high, so with its 0.375rem padding it is about 40px. At compact
 * width the header tabs wrap to a row of their own (HeaderTabs.tsx) and the first row stays one
 * row at 390px: the 44px targets 4px apart (their own padding spaces their icons), the workspace
 * items taking what is left (WORKSPACE_ITEMS).
 */
export const BAR = "topbar relative z-30 flex flex-none items-center gap-3 border-be border-border bg-surface px-4 py-[0.375rem] max-wide:gap-2 max-regular:flex-wrap max-regular:gap-x-1 max-regular:px-3 max-regular:py-1";

/**
 * Items after the switcher: pulled toward it (the mockup's -space-1), 0.5rem shorter than the bar's
 * gap. At compact width they take the room the bar's first row leaves and no more: a zero basis,
 * so the row never wraps for them (a wrapping row breaks on content widths before anything
 * shrinks), grown into what is left, each item down to its view's root shrinking so a chip's
 * label is cut with its ellipsis rather than pushing Search, the bell and the gear to a second row.
 */
export const WORKSPACE_ITEMS = cx(
  "-ms-1 inline-flex min-inline-0 flex-none items-center gap-1 max-regular:ms-0 max-regular:flex-[1_1_0%]",
  "max-regular:[&_[data-status]]:min-inline-0 max-regular:[&_[data-status]]:shrink max-regular:[&_.remote-view]:min-inline-0 max-regular:[&_.remote-root]:min-inline-0",
);
/** The items plugins lend the header; no box while there is none, or its gap would take the chip's room. */
export const HEADER_ITEMS = "inline-flex flex-none items-center gap-1 empty:hidden";
