// The empty states' classes (EmptyState.tsx, EmptyFigure.tsx; logo mockup, empty-states.html):
// layout A, stacked and centred, for panes and pages; layout B, the figure beside the words, for
// dropdowns and strips. Every class written whole.

import { cx } from "../lib/native";

/** The figure's pieces glide from the square into the figure once, in the loader's 600 ms and easing; never under reduced motion. */
export const FIGURE_SVG = cx(
  "block flex-none [&_polygon]:origin-[0_0] [&_polygon]:[transform-box:view-box]",
  "[&_polygon]:transition-transform [&_polygon]:duration-600 [&_polygon]:ease-[cubic-bezier(0.65,0,0.35,1)] motion-reduce:[&_polygon]:transition-none",
);

/** The figure's size: 96 px in a pane or page (72 under 20rem of width), 64 beside an action, 56 in layout B. */
export const FIGURE_SIZE = {
  stacked: "inline-[6rem] block-[6rem] @max-[20rem]/empty:inline-[4.5rem] @max-[20rem]/empty:block-[4.5rem]",
  action: "inline-[4rem] block-[4rem]",
  beside: "inline-[3.5rem] block-[3.5rem]",
} as const;

/** The gaps between the pieces take the colour right behind the figure. */
export const FIGURE_GROUND = {
  bg: "[--logo-ground:var(--bg)]",
  surface: "[--logo-ground:var(--surface)]",
} as const;

/**
 * Layout A: centred at about 40 % of the area's height (more room under than over); the figure, 16
 * below it the title, 4 below the line, 20 below the action. It is the figure's container (72 px under 20rem),
 * so it stretches: a size container has no width of its own in a centring column.
 */
export const EMPTY_STACKED = cx(
  "@container/empty flex flex-1 flex-col items-center justify-center self-stretch px-5 pbs-6 text-center",
  "[&>svg]:mbe-4 [&>.ui-empty-icon]:mbe-3",
);
/** The room under layout A, by area, which lifts it above the middle: the mockup's 120 px in a page, 80 in a pane. */
export const EMPTY_ROOM = { page: "pbe-[7.5rem]", pane: "pbe-[5rem]", popover: "pbe-6" } as const;
/** Layout B: the figure 16 px to the left of the words, left-aligned. */
export const EMPTY_BESIDE = "flex items-center gap-4 p-4 text-start";

/** A compact empty state, inside a card or a panel: layout B with no padding of its own, as tall as its words. */
export const EMPTY_COMPACT = "flex items-start gap-3 text-start";

/** An icon in place of a figure: 2rem, muted, 12 above the title (stacked) or beside the words. */
export const EMPTY_ICON = "ui-empty-icon flex-none text-muted [&_.ui-icon]:inline-[2rem] [&_.ui-icon]:block-[2rem]";
/** The compact layout's icon: 1.25rem, beside the title. */
export const EMPTY_ICON_COMPACT = "ui-empty-icon flex-none text-muted [&_.ui-icon]:inline-[1.25rem] [&_.ui-icon]:block-[1.25rem]";

export const EMPTY_TITLE = "m-0 text-md font-semibold text-text [overflow-wrap:anywhere]";
export const EMPTY_LINE = "m-0 mbs-1 max-inline-[36ch] text-sm text-muted [overflow-wrap:anywhere]";
/** A line that says more (the activity's retention): wider, or it would be a tall column. */
export const EMPTY_LINE_WIDE = "m-0 mbs-1 max-inline-[52ch] text-sm text-muted [overflow-wrap:anywhere]";
export const EMPTY_ACTS = "mbs-5 flex flex-wrap items-center justify-center gap-2";
export const EMPTY_ACTS_BESIDE = "mbs-3 flex flex-wrap items-center gap-2";
/** First run: the arrow, turned to point at the one button beside it. */
export const EMPTY_POINT = "mbs-4 flex flex-wrap items-center justify-center gap-[0.9rem]";
/** A figure turned to point (the arrow) points the other way in a right-to-left page. */
export const FIGURE_MIRROR = "rtl:-scale-x-100";
