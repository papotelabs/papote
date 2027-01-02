// The top bar's shared looks (Topbar.tsx, HeaderTabs.tsx, and the icon buttons it holds).

import { FOCUS_INSET } from "../lib/look";
import { cx } from "../lib/native";

/** Touch targets at compact width (the mockup's 44px). */
export const TOUCH = "max-regular:min-block-[44px]";

/**
 * The bar's icon buttons (a header item's, the robot, the bell, the gear) from regular width:
 * 36 by 32px, side by side with no gap, so they stand at the mockup's even 36px pitch in the 48px
 * bar. Below it the library's 44px touch target holds.
 */
export const TB_ICON = "regular:inline-[2.25rem] regular:block-[2rem]";

/** A header tab: the bar's full height, the accent underline on the open one; its focus ring inside it, for the strip clips what is outside. */
export const TAB = cx(
  "relative inline-flex flex-none items-center gap-[0.4rem] border-be-2 border-be-transparent px-[0.7rem] text-sm whitespace-nowrap text-muted no-underline",
  "hover:bg-bg hover:text-text aria-[current=page]:border-be-accent aria-[current=page]:font-semibold aria-[current=page]:text-text",
  FOCUS_INSET,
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
 * The bar. Above the whole frame (z 30), its popovers too.
 *
 * From regular width (the mockups "A Side rail"): 48px high, three columns: the context at the
 * start (BAR_START: the brand box over the tabs rail, Back and Forward, the workspace, branch and
 * checkout), the search (BAR_MIDDLE), the utilities at the end (BAR_END). The outer two share the
 * room equally while the start's parts fit in its half, so the search stands centred on the window;
 * a start that needs more takes its whole width first (`minmax(max-content,1fr)`: the end column
 * gives up its empty room, the search leaves the centre), then the search narrows, down to its
 * icon (`--search-min`), and only then is a name cut (BAR_START's cap). The end column keeps its
 * buttons (`min-content`). Its `data-form` is the rail's (railForm.ts), for the brand box's width.
 * It is the container (`bar`) whose width that cap reads.
 *
 * Under it, one row that wraps (BAR_START and BAR_END add no box): the workspace's tabs on a row
 * of their own (HeaderTabs.tsx), the rows touching (their 44px targets space them). Under 44rem the
 * first row cannot hold everything, so it keeps what never changes (the logo, the switcher, whose
 * name is cut, then Search, the robot, the bell, Sign out in a signed-in browser tab, and the gear)
 * and a second row holds Back and Forward, a dev build's pill, the workspace items and the header
 * items (BAR_BREAK; Topbar.tsx moves the nodes, no CSS `order`, so focus follows the eye): nothing
 * overlaps or leaves at 390px.
 */
export const BAR = cx(
  "topbar group/bar @container/bar relative z-30 flex flex-none items-center gap-3 border-be border-border bg-surface px-4 py-[0.375rem] max-wide:gap-2",
  "max-regular:flex-wrap max-regular:gap-x-1 max-[44rem]:gap-x-0 max-regular:gap-y-0 max-regular:px-3 max-regular:py-1",
  "regular:grid regular:block-[3rem] regular:grid-cols-[minmax(max-content,1fr)_minmax(var(--search-min),var(--search-max))_minmax(min-content,1fr)] regular:py-0 regular:ps-0 regular:pe-2",
);

/**
 * The bar's room from regular width, as custom properties on the bar: its gap (`--bar-gap`), the
 * search's narrowest (its icon) and usual widths (BAR_MIDDLE's column), and what the workspace
 * items (WORKSPACE_ITEMS) keep and take. Their floor counts only the parts there: the slash and
 * the branch chip at its narrowest (4rem), the folder chip (its slash, icon and caret; 4rem where
 * its name shows) and each quick button (a 0.25rem gap and a count's 2.375rem). They take what they
 * hold up to `--items-cap`: 10rem for the slash, the branch chip and the folder chip, and one quick
 * button (feature/one whole beside Publish), or 5.5rem for the first two beside every other part
 * (`main` whole beside the folder chip and both counts). Each selector reads the items' own boxes: none
 * nests a `:has()` in another, which a browser drops with the whole rule.
 */
export const BAR_ROOM = cx(
  "[--bar-gap:0.5rem] wide:[--bar-gap:0.75rem]",
  "has-[[data-area=workspace]_.ui-chip[data-join=end]]:[--checkout-floor:3.25rem]",
  "data-[form=labels]:min-[96rem]:has-[[data-area=workspace]_.ui-chip[data-join=end]]:[--checkout-floor:4rem]",
  "data-[form=icons]:min-[84rem]:has-[[data-area=workspace]_.ui-chip[data-join=end]]:[--checkout-floor:4rem]",
  "has-[[data-area=workspace]_.ui-row+.ui-row>.ui-button]:[--quick-floor:2.625rem]",
  "has-[[data-area=workspace]_.ui-row+.ui-row>.ui-button~.ui-button]:[--quick-floor:5.25rem]",
  "[--items-floor:calc(4rem_+_var(--checkout-floor,0rem)_+_var(--quick-floor,0rem))]",
  "[--items-cap:max(calc(10rem_+_min(var(--quick-floor,0rem),2.625rem)),calc(5.5rem_+_var(--checkout-floor,0rem)_+_var(--quick-floor,0rem)))]",
  "[--search-min:2.25rem]",
  "[--search-max:15rem] wide:[--search-max:18.75rem] min-[110rem]:[--search-max:27.5rem]",
);

/**
 * The bar's start from regular width: one row as wide as its parts (BAR's first column), never
 * wider than the bar leaves once the search is its icon and the end has its buttons (`--bar-end-w`,
 * measured by Topbar.tsx), so a long workspace, branch or checkout name is cut there, each shrinking
 * to its ellipsis, rather than reach the search; what still cannot shrink is clipped, clear of the
 * focus rings. No box below it.
 */
export const BAR_START = cx(
  "contents regular:flex regular:min-inline-0 regular:items-center regular:self-stretch regular:overflow-clip regular:[overflow-clip-margin:4px]",
  "regular:max-inline-[calc(100cqw_-_0.5rem_-_2_*_var(--bar-gap)_-_var(--search-min)_-_var(--bar-end-w,9rem))]",
);

/**
 * The search's column from regular width, between the two: its column's width (BAR: from its icon
 * to `--search-max`), a container the field reads (SearchField.tsx: its key, then its words, give
 * way when narrow). Its font is the switcher's name's, so the `ch` in its queries counts as the
 * name's characters do.
 */
export const BAR_MIDDLE = "@container/search flex min-inline-0 justify-center inline-full text-sm font-semibold";

/** The bar's end from regular width: the header items, the robot, the bell and the gear, at the end and with no gap (TB_ICON's pitch). No box below it. */
export const BAR_END = "contents regular:flex regular:min-inline-0 regular:items-center regular:justify-end regular:gap-0";

/**
 * The logo's box from regular width: as wide as the tabs rail under it (railForm.ts's
 * RAIL_WIDTH), the logo's mark over the rail's icons (16px in, or centred in the narrow forms;
 * the link's own 0.3rem padding counted), then the dev build's pill. No box below it.
 */
export const BRAND = cx(
  "contents regular:flex regular:flex-none regular:items-center regular:gap-[10px] regular:self-stretch",
  "regular:group-data-[form=labels]/bar:min-inline-[176px] regular:group-data-[form=labels]/bar:ps-[11px]",
  "regular:group-data-[form=stacked]/bar:min-inline-[72px] regular:group-data-[form=stacked]/bar:ps-[19px]",
  "regular:group-data-[form=icons]/bar:min-inline-[48px] regular:group-data-[form=icons]/bar:ps-[7px]",
);

/** The line between Back and Forward and the workspace, from regular width. */
export const BAR_RULE = "hidden flex-none regular:block regular:inline-px regular:block-[20px] regular:mx-[10px] regular:bg-border";

/** Under 44rem: ends the bar's first row, before Back and Forward (an empty line, no height). */
export const BAR_BREAK = "hidden basis-full max-[44rem]:block";

/** Back and Forward (HistoryNav.tsx): 8px after the logo's box; under 44rem, first on the bar's second row. */
export const HISTORY_NAV = "regular:ms-2";

/**
 * The switcher's buttons: shrink at every width, the name cut with an ellipsis (a very long
 * workspace name otherwise widens the box past the bar, under the search field); under 44rem they
 * take what the first row leaves. From regular width no narrower than its buttons at their
 * narrowest (Topbar.tsx's SWITCH_BUTTON: the icon, four characters, the ▾), or they would be drawn
 * over the branch chip.
 */
export const SWITCHER_BOX = "inline-flex min-inline-0 flex-[0_1_auto] items-center max-[44rem]:flex-[1_1_0%] regular:min-inline-auto";

/**
 * Items after the switcher (the Git plugin's branch and checkout chips). From regular width they
 * read as the breadcrumb's next parts (the mockup's `/ dev / Main checkout`): a "/" before them
 * and between the two chips, each chip a low button (no border nor fill at rest, the bar's 32px,
 * the body's size), the checkout's name in regular weight; they give way before the switcher, each
 * chip to its ellipsis. At compact width they take the room their row leaves and no more: a zero
 * basis, so the row never wraps for them (a wrapping row breaks on content widths before anything
 * shrinks), grown into what is left. At every width each item down to its view's root shrinks so a
 * chip's label is cut with its ellipsis; what still does not fit is clipped at the view's edge,
 * never drawn over the next item. Under 44rem they are on the second row, after Back and Forward.
 */
export const WORKSPACE_ITEMS = cx(
  // From regular width they give up their room before the switcher, whose name stays whole while
  // they can still shrink (a weight so large the switcher's share rounds to nothing, as the
  // checkout's below), down to a floor that counts only what is there (BAR_ROOM's, which the
  // search leaves room for), so no empty room after the chip is taken from the workspace's name.
  // From wide width, what they hold up to `--items-cap` (feature/one whole beside Publish, `main`
  // beside the folder chip and both counts). Under it, and in an engine without `calc-size`
  // (WebKit), the narrowest: the slash and the branch chip's icon and caret (4rem), plus the parts.
  "inline-flex min-inline-0 flex-none items-center gap-1 max-regular:flex-[1_1_0%] regular:flex-[0_100000_auto] regular:gap-0",
  "regular:has-[.ui-chip]:min-inline-[var(--items-floor)]",
  // A chip's label takes at most 22 characters from regular width (feature/one, Main checkout
  // whole): a longer branch is cut there rather than take the search's room.
  "regular:[&_.ui-chip-label]:max-inline-[22ch]",
  "wide:has-[.ui-chip]:supports-[min-inline-size:calc-size(max-content,size)]:min-inline-[calc-size(max-content,min(size,var(--items-cap)))]",
  // The quick Pull, Push and Publish buttons with the bar's tighter padding (their hover box still
  // around the icon and count), so the branch's name keeps the room.
  "regular:[&_.ui-row+.ui-row>.ui-button]:px-[0.25rem]",
  "[&_[data-status]]:min-inline-0 [&_[data-status]]:shrink [&_.remote-view]:min-inline-0 [&_.remote-root]:min-inline-0",
  "[&_.remote-root]:overflow-clip [&_.remote-root]:[overflow-clip-margin:3px]",
  // Every box of the view gives way too (a chip in a row in a row), so the cut falls on a chip's
  // label, with its ellipsis, not on the view's edge: at 400px too, where "Main checkout" ran past
  // the bar's second row.
  "[&_.remote-root_*]:min-inline-0",
  // A row with no chip (the branch's Pull ↓4 and Push ↑2 buttons) keeps its width: the chips give way
  // first, the checkout before the branch, down to its slash, icon and caret.
  // (Each "/" is drawn with an empty alternative text, `content: "/" / ""`: not read in a name.)
  "[&_.remote-root_.ui-row:not(:has(.ui-chip))]:flex-none",
  // A chip's own reserved width (the branch chip's `minWidth`) gives way at every width, to its icon
  // and caret; a row of chips clips what it cannot hold rather than draw it past the bar.
  "[&_.ui-chip]:min-inline-[3rem]! [&_.remote-root_.ui-row:has(>.ui-chip)]:overflow-clip [&_.remote-root_.ui-row:has(>.ui-chip)]:[overflow-clip-margin:3px]",
  // The weight is so large that the branch's share rounds to nothing (layout counts 1/64 px): a
  // fraction of a pixel would already cut its name with an ellipsis.
  "regular:[&_[data-status]:has(.ui-chip[data-join=end])]:shrink-[100000] regular:[&_.ui-chip[data-join=end]]:shrink-[100000] regular:[&_.ui-chip[data-join=end]]:min-inline-[4rem]!",
  // Even that weight takes a fraction of a pixel from the branch, enough for its ellipsis: from 110rem,
  // where the bar has the room, a branch joined to a checkout (at most the plugin's 12rem) keeps its
  // width whole. A branch alone still shrinks there, to its ellipsis, beside a long workspace name.
  "min-[110rem]:[&_.ui-chip[data-join=start]]:shrink-0",
  "regular:before:mx-[2px] regular:before:flex-none regular:before:text-[17px] regular:before:font-light regular:before:text-border-strong regular:before:content-['/'_/_'']",
  // From regular width a chip reads as a part of the breadcrumb (the checkout drawn as its icon, as
  // at 1280px in the mockup).
  "regular:[&_.ui-chip]:block-[2rem] regular:[&_.ui-chip]:rounded-sm regular:[&_.ui-chip]:border-transparent regular:[&_.ui-chip]:bg-transparent regular:[&_.ui-chip]:px-[7px] regular:[&_.ui-chip]:text-sm",
  "regular:[&_.ui-chip:hover]:bg-surface-2 regular:[&_.ui-chip[aria-expanded=true]]:bg-surface-2",
  "regular:[&_.ui-chip[data-join=end]]:ps-0 regular:[&_.ui-chip[data-join=end]]:before:me-[9px] regular:[&_.ui-chip[data-join=end]]:before:text-[17px] regular:[&_.ui-chip[data-join=end]]:before:font-light regular:[&_.ui-chip[data-join=end]]:before:text-border-strong regular:[&_.ui-chip[data-join=end]]:before:content-['/'_/_'']",
  "regular:[&_.ui-chip[data-join=end]_.ui-chip-label]:font-normal regular:[&_.ui-chip[data-join=end]_.ui-chip-label]:text-text-2",
  // Where the start column cannot hold the checkout's name (the mockup "narrow 1280x800"): under
  // 96rem with the labelled rail, always with the stacked one (only under 90rem), under 84rem with
  // the icons alone, the checkout is its slash, icon and caret, its name kept for assistive
  // software (and in the plugin's tooltip), its room given to the branch, which no longer gives way to it.
  "regular:max-[96rem]:group-data-[form=labels]/bar:[&_.ui-chip[data-join=end]_.ui-chip-label]:sr-only regular:max-[96rem]:group-data-[form=labels]/bar:[&_.ui-chip[data-join=end]]:min-inline-0! regular:max-[96rem]:group-data-[form=labels]/bar:[&_[data-status]:has(.ui-chip[data-join=end])]:shrink-0 regular:max-[96rem]:group-data-[form=labels]/bar:[&_.ui-chip[data-join=end]]:shrink-0",
  "regular:group-data-[form=stacked]/bar:[&_.ui-chip[data-join=end]_.ui-chip-label]:sr-only regular:group-data-[form=stacked]/bar:[&_.ui-chip[data-join=end]]:min-inline-0! regular:group-data-[form=stacked]/bar:[&_[data-status]:has(.ui-chip[data-join=end])]:shrink-0 regular:group-data-[form=stacked]/bar:[&_.ui-chip[data-join=end]]:shrink-0",
  "regular:max-[84rem]:group-data-[form=icons]/bar:[&_.ui-chip[data-join=end]_.ui-chip-label]:sr-only regular:max-[84rem]:group-data-[form=icons]/bar:[&_.ui-chip[data-join=end]]:min-inline-0! regular:max-[84rem]:group-data-[form=icons]/bar:[&_[data-status]:has(.ui-chip[data-join=end])]:shrink-0 regular:max-[84rem]:group-data-[form=icons]/bar:[&_.ui-chip[data-join=end]]:shrink-0",
);
/**
 * The items plugins lend the header; no box while there is none, or its gap would take the chip's
 * room. Under 44rem they end the second row. Spaced as the bar spaces its own: no gap from regular
 * width (BAR_END, the buttons' own 36px make the pitch), the bar's 0.25rem below it, so they and
 * Search, the robot and the bell are one evenly spaced group. A view's medium icon button (the
 * Screenshot plugin's camera) is drawn as the bar's own: the 36 by 32px box from regular width
 * (TB_ICON; the library's 44px below it) and a 1.15rem icon; no fill at rest, the library's on hover, as theirs.
 */
export const HEADER_ITEMS = cx(
  "inline-flex flex-none items-center gap-1 regular:gap-0 empty:hidden max-[44rem]:ms-auto",
  "regular:[&_.ui-icon-button:not([data-size])]:inline-[2.25rem] regular:[&_.ui-icon-button:not([data-size])]:block-[2rem]",
  "[&_.ui-icon-button:not([data-size])_.ui-icon]:inline-[1.15rem] [&_.ui-icon-button:not([data-size])_.ui-icon]:block-[1.15rem]",
);
