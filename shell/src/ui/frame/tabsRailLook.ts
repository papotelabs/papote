// The tabs rail's looks (TabsRail.tsx; the mockups "A Side rail"), by its form (railForm.ts), set
// on the rail as `data-form` and read by its parts through `group/rail`. On the top bar's surface,
// apart from a tab's own pane rail (ui/lib/Rail.tsx: the second surface, its open pane marked by
// an accent bar): here the open tab is a filled row in the accent's soft fill and line, no bar.

import { FOCUS_INSET } from "../lib/look";
import { cx } from "../lib/native";

/** The rail: its form's width (railForm.ts's RAIL_WIDTH), its line toward the page; the width moves in `--panel-dur` (none under reduced motion). */
export const RAIL = cx(
  "group/rail relative flex flex-none flex-col border-e border-border bg-surface",
  "data-[form=labels]:inline-[176px] data-[form=labels]:p-2",
  "data-[form=stacked]:inline-[72px] data-[form=stacked]:px-1 data-[form=stacked]:py-[6px]",
  "data-[form=icons]:inline-[48px] data-[form=icons]:px-1 data-[form=icons]:py-2",
  "transition-[inline-size] duration-(--panel-dur) ease-out",
);

/**
 * The tabs: a column that scrolls with no bar; an edge with more tabs beyond it (`data-more`,
 * tabStrip.ts) fades over 1.5rem, as the top bar's strip does sideways.
 */
export const RAIL_LIST = cx(
  "flex min-block-0 flex-1 flex-col gap-[2px] overflow-y-auto overscroll-contain [scrollbar-width:none] [&::-webkit-scrollbar]:hidden",
  "data-[more=start]:[mask-image:linear-gradient(to_bottom,transparent,#000_1.5rem)]",
  "data-[more=end]:[mask-image:linear-gradient(to_bottom,#000_calc(100%_-_1.5rem),transparent)]",
  "data-[more=both]:[mask-image:linear-gradient(to_bottom,transparent,#000_1.5rem,#000_calc(100%_-_1.5rem),transparent)]",
);

/**
 * A row of the rail (a tab, All tabs): icon then label at 34px (`labels`), icon over label at 54px
 * (`stacked`), the icon alone in a 38px square (`icons`); muted icon, text-2 label, a fill on
 * hover; the open one (`aria-current`) filled, in the accent. Its focus ring inside it: the list
 * clips what is outside.
 */
export const RAIL_ROW = cx(
  // The hover's fill is the library's buttons' (All tabs is one), so a link row and a button row match.
  "relative flex flex-none items-center rounded-sm border border-transparent bg-transparent text-text-2 no-underline",
  "hover:bg-surface-2 hover:text-text [&_.rail-icon]:text-muted hover:[&_.rail-icon]:text-text",
  "aria-[current=page]:border-accent-line aria-[current=page]:bg-accent-soft aria-[current=page]:font-semibold aria-[current=page]:text-accent-text",
  "aria-[current=page]:[&_.rail-icon]:text-accent-text",
  "group-data-[form=labels]/rail:block-[34px] group-data-[form=labels]/rail:gap-[10px] group-data-[form=labels]/rail:px-[9px] group-data-[form=labels]/rail:text-[13px]",
  "group-data-[form=stacked]/rail:block-[54px] group-data-[form=stacked]/rail:flex-col group-data-[form=stacked]/rail:justify-center group-data-[form=stacked]/rail:gap-[5px] group-data-[form=stacked]/rail:text-[11px] group-data-[form=stacked]/rail:leading-none",
  "group-data-[form=icons]/rail:block-[38px] group-data-[form=icons]/rail:justify-center",
  FOCUS_INSET,
);

/**
 * A row's icon: 18px, 20px over its label. `svg.ui-icon`, so it outranks the library button's own
 * icon size in All tabs (`[&_.ui-icon]`), whatever the stylesheet's order.
 */
export const RAIL_ICON = cx(
  "rail-icon inline-flex flex-none [&_svg.ui-icon]:inline-[18px] [&_svg.ui-icon]:block-[18px]",
  "group-data-[form=stacked]/rail:[&_svg.ui-icon]:inline-[20px] group-data-[form=stacked]/rail:[&_svg.ui-icon]:block-[20px]",
);

/** A row's label: cut with an ellipsis; read but not shown while the rail shows its icons alone. */
export const RAIL_LABEL = cx(
  "min-inline-0 truncate group-data-[form=labels]/rail:flex-1 group-data-[form=labels]/rail:text-start group-data-[form=stacked]/rail:max-inline-[60px]",
  "group-data-[form=icons]/rail:sr-only",
);

/** The flask after an experimental plugin's label; on the icon's corner while the label is under it or gone. */
export const RAIL_XP = cx(
  "inline-flex flex-none text-bad-text [&_svg]:inline-[12px] [&_svg]:block-[12px] group-data-[form=labels]/rail:-ms-1",
  "group-data-[form=stacked]/rail:absolute group-data-[form=stacked]/rail:inset-bs-[5px] group-data-[form=stacked]/rail:end-[13px]",
  "group-data-[form=icons]/rail:absolute group-data-[form=icons]/rail:inset-bs-[3px] group-data-[form=icons]/rail:end-[3px]",
);

/** The line between the tabs and the rail's foot. */
export const RAIL_SEP = "block-px flex-none bg-border group-data-[form=labels]/rail:mx-[2px] group-data-[form=labels]/rail:my-[6px] mx-2 my-[6px]";

/**
 * The foot: Marketplace, then All tabs, then the collapse button; in `labels` the last two side by
 * side on a line under Marketplace's (it wraps), in the other forms each under the one before.
 */
export const RAIL_FOOT = "flex flex-none gap-[2px] group-data-[form=labels]/rail:items-center flex-col group-data-[form=labels]/rail:flex-row group-data-[form=labels]/rail:flex-wrap";

/**
 * Marketplace in the foot: a line of its own in `labels`. Over its icon (`stacked`) its label may
 * take the row's whole width, a little tighter, so the word is not cut at 72 px.
 */
export const RAIL_MARKET = "group-data-[form=labels]/rail:basis-full";
export const RAIL_MARKET_LABEL = "group-data-[form=stacked]/rail:max-inline-full! group-data-[form=stacked]/rail:tracking-[-0.03em]";

/** All tabs in the foot: a row, the room left beside the collapse button. */
export const RAIL_ALL = "group-data-[form=labels]/rail:min-inline-0 group-data-[form=labels]/rail:flex-1";

/** All tabs' count of the tabs out of view: a pill after its label, on its icon's corner while the label is under it or gone. */
export const RAIL_MORE = cx(
  "inline-grid min-inline-[20px] block-[16px] flex-none place-items-center rounded-pill border-2 border-surface bg-border-strong px-[3px] text-[0.6rem] leading-none font-extrabold text-text",
  "group-data-[form=stacked]/rail:absolute group-data-[form=stacked]/rail:inset-bs-[4px] group-data-[form=stacked]/rail:end-[9px]",
  "group-data-[form=icons]/rail:absolute group-data-[form=icons]/rail:inset-bs-[-4px] group-data-[form=icons]/rail:end-[-4px]",
);

/** All tabs' chevron toward the list it opens beside the rail; mirrored right to left. */
export const RAIL_CHEVRON = "inline-flex flex-none text-muted [&_svg.ui-icon]:inline-[14px] [&_svg.ui-icon]:block-[14px] rtl:-scale-x-100 group-data-[form=stacked]/rail:hidden group-data-[form=icons]/rail:hidden";

/**
 * The collapse button (the library's IconButton, its hover fill): muted, an 18px icon mirrored
 * right to left; 34px square in the row of `labels`, the row's width and 34px high under All tabs
 * otherwise. The form's sizes outrank the icon button's own 2rem through `group/rail`.
 */
export const RAIL_TOGGLE = cx(
  "text-muted hover:text-text [&_svg.ui-icon]:inline-[18px] [&_svg.ui-icon]:block-[18px] rtl:[&_svg.ui-icon]:-scale-x-100",
  "group-data-[form=labels]/rail:inline-[34px] group-data-[form=labels]/rail:block-[34px]",
  "group-data-[form=stacked]/rail:inline-full group-data-[form=stacked]/rail:block-[34px]",
  "group-data-[form=icons]/rail:inline-full group-data-[form=icons]/rail:block-[34px]",
);
