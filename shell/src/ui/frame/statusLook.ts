// The status bar's look, shared by Papote's own items (StatusBar.tsx) and those plugins lend
// (ui/plugins/StatusItems.tsx). Each list is written whole, for Tailwind to find (wiki: UI
// component guidelines).

import type { Tone } from "@papote/plugin";
import { cx } from "../lib/native";

/** The bar: one line that scrolls sideways without a scroll bar; at compact width it wraps instead, every item in view. */
export const STATUS_BAR = cx(
  "relative z-5 flex min-block-[1.7rem] flex-none items-stretch gap-px overflow-x-auto border-bs border-border bg-surface-2 px-1 text-xs text-muted",
  "[scrollbar-width:none] [&::-webkit-scrollbar]:hidden max-regular:flex-wrap max-regular:overflow-x-visible",
);

/**
 * Who lent an item (`data-from`), shown on hover above the bar; not while a menu is open (an
 * item's right-click menu, `data-overlay="menu"`), which it would be drawn over.
 */
const FROM_TIP = cx(
  "hover:after:pointer-events-none hover:after:fixed hover:after:inset-be-[2rem] hover:after:z-50 hover:after:-translate-x-[30%]",
  "hover:after:rounded-sm hover:after:bg-tip-bg hover:after:px-[0.55rem] hover:after:py-[0.3rem] hover:after:text-xs hover:after:whitespace-nowrap",
  "hover:after:text-tip-text hover:after:content-[attr(data-from)] [body:has([data-overlay=menu])_&]:after:hidden!",
);

/** An item: a text, a link or a plugin's view, with its line icons and the tip of who lent it. */
export const STATUS_ITEM = cx(
  "relative inline-flex flex-none items-center gap-[0.3rem] border-0 bg-transparent px-[0.55rem] whitespace-nowrap no-underline [font-size:inherit]",
  "hover:bg-surface hover:text-text max-regular:min-block-[1.6rem]",
  "[&_svg]:block-[0.85rem] [&_svg]:inline-[0.85rem] [&_svg]:fill-none [&_svg]:stroke-current [&_svg]:stroke-2",
  "[&_svg]:[stroke-linecap:round] [&_svg]:[stroke-linejoin:round]",
  FROM_TIP,
);

/** Papote's own items, in the bar's colour. */
export const OWN_ITEM = cx(STATUS_ITEM, "text-inherit");

/** Do not disturb, at the bar's end while it holds: the accent, bold. */
export const DND_ITEM = cx(STATUS_ITEM, "font-semibold text-accent-text");

/** A plugin's item: the plugin colour, or the tone its value names. */
export const PLUGIN_ITEM: Record<Tone, string> = {
  neutral: cx(STATUS_ITEM, "text-alt-text"),
  primary: cx(STATUS_ITEM, "text-accent-text"),
  success: cx(STATUS_ITEM, "text-ok-text"),
  warning: cx(STATUS_ITEM, "text-pending-text"),
  danger: cx(STATUS_ITEM, "text-bad-text"),
};

/** A plugin's view drawn in the bar: one line, the text at the bar's size. */
export const STATUS_VIEW = cx(
  "[&_.remote-view]:inline-flex [&_.remote-view]:items-center",
  "[&_.remote-root]:inline-flex [&_.remote-root]:items-center [&_.remote-root]:gap-[0.3rem] [&_.remote-root_.ui-text]:[font-size:inherit]",
);

/**
 * A plugin's item in the top bar (`area: "header"`): one line in the bar's text colour, its icons
 * at the bar's size; no hover tip (it would open under the bar's own popovers), the lender is in
 * its accessible name. A view's `ui-icon-button` keeps its own 44 px target at compact width.
 */
export const HEADER_ITEM: Record<Tone, string> = {
  neutral: "inline-flex flex-none items-center gap-[0.3rem] text-sm text-muted no-underline hover:text-text",
  primary: "inline-flex flex-none items-center gap-[0.3rem] text-sm text-accent-text no-underline",
  success: "inline-flex flex-none items-center gap-[0.3rem] text-sm text-ok-text no-underline",
  warning: "inline-flex flex-none items-center gap-[0.3rem] text-sm text-pending-text no-underline",
  danger: "inline-flex flex-none items-center gap-[0.3rem] text-sm text-bad-text no-underline",
};

/** The top bar (Topbar.tsx's `topbar` class): a top-bar item's view takes its size class from the bar's width. */
export const TOP_BAR = "header.topbar";

/** A plugin's view drawn in the top bar: one line. */
export const HEADER_VIEW = "[&_.remote-view]:inline-flex [&_.remote-view]:items-center [&_.remote-root]:inline-flex [&_.remote-root]:items-center [&_.remote-root]:gap-1";
