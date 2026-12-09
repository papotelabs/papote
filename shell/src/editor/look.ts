// The code editor widget's look (`ui-code-editor` and its find bar; mockup files/files-tab.html's
// .edwrap, .findbar, .fscroll), as Tailwind class lists (src/styles/tailwind.css). Each list is
// written whole, for Tailwind to find it here. CodeMirror's own elements (the editor, its scroller,
// its focus ring) are styled by its theme (theme.ts): its stylesheet is unlayered and would win
// over a utility. Colours are the theme tokens, so light and dark both hold. The editor is the
// find bar's container: under 26rem the bar takes the width.

import { cx } from "../ui/lib/native";

/**
 * The widget: a definite height, so the text scrolls inside it and CodeMirror draws only the
 * visible lines (a view's stack sizes to its content, and a plugin tab scrolls as a whole).
 */
export const EDITOR = cx(
  "ui-code-editor @container relative flex min-block-[12rem] block-[70dvh] flex-col overflow-clip",
  "rounded-sm border border-border bg-surface focus-within:border-border-strong",
);
/** Where CodeMirror mounts. */
export const CM_HOST = "flex min-block-0 min-inline-0 flex-1 flex-col";
/** Window mode: the text and the file's scroll bar side by side. */
export const ED_BODY = "flex min-block-0 flex-1 flex-row";

/* ---------- Window mode's scroll bar, for the whole file (the native one would be the page's) ---------- */

/**
 * The track, as wide as the shell's scroll bars (`--scrollbar-size`), keyboard-reachable; the
 * find bar's marks are drawn over it (FSCROLL, end 0).
 */
export const WS_TRACK = cx(
  "relative flex-none inline-[max(var(--scrollbar-size),0.6rem)] cursor-default touch-none select-none bg-surface",
  "focus-visible:outline-2 focus-visible:outline-accent focus-visible:-outline-offset-2",
);
/** The thumb: where the screen is in the file, never shorter than 1.5rem. */
export const WS_THUMB = "pointer-events-none absolute inset-x-px min-block-[1.5rem] rounded-[3px] bg-border-strong";
/** "Line n of m" beside the thumb while it is dragged. */
export const WS_TIP = cx(
  "pointer-events-none absolute end-[calc(100%+0.35rem)] z-16 -translate-y-1/2 whitespace-nowrap rounded-sm border border-border-strong",
  "bg-surface px-[0.4rem] py-[0.1rem] font-sans text-xs text-text shadow-pop",
);

/** Loading, failed, binary, too large: a muted line in place of the text. */
export const ED_STATE = "m-0 flex flex-col items-start gap-2 p-4 text-sm text-muted [overflow-wrap:anywhere]";
/** The loading bar, a part sliding along it (still and full under reduced motion). */
export const ED_PROGRESS = "inline-[min(16rem,100%)] block-[3px] overflow-hidden rounded-[2px] bg-surface-2";
export const ED_PROGRESS_BAR = "block block-full inline-[40%] animate-ed-slide bg-pending-border motion-reduce:inline-full motion-reduce:animate-none";

/* ---------- The find bar, over the top end of the text ---------- */

/**
 * The bar. Its icon buttons are smaller than the library's (and keep their 44 px height on a
 * phone); the open-replace chevron (`aria-expanded`) turns and takes the accent when open.
 */
export const FINDBAR = cx(
  "absolute z-15 inset-bs-[0.35rem] end-[1.3rem] flex inline-[min(27rem,calc(100%-2rem))] flex-col gap-[0.3rem]",
  "rounded-sm border border-border-strong bg-surface px-[0.35rem] py-[0.3rem] font-sans text-xs leading-[1.4] shadow-pop",
  "@max-[26rem]:inset-x-[0.35rem] @max-[26rem]:inline-auto",
  "[&_.ui-icon-button]:inline-[1.45rem] [&_.ui-icon-button]:block-[1.45rem] [&_.ui-icon-button]:flex-none",
  "[&_.ui-icon-button_.ui-icon]:inline-[0.85rem] [&_.ui-icon-button_.ui-icon]:block-[0.85rem]",
  "[&_.ui-icon-button:disabled]:cursor-default [&_.ui-icon-button:disabled]:opacity-40 [&_.ui-icon-button:focus-visible]:outline-offset-1",
  "[&_.ui-icon-button[aria-expanded=true]]:bg-accent-soft [&_.ui-icon-button[aria-expanded=true]]:text-accent-text",
  "[&_.ui-icon-button[aria-expanded]_.ui-icon]:transition-transform [&_.ui-icon-button[aria-expanded]_.ui-icon]:duration-[120ms]",
  "motion-reduce:[&_.ui-icon-button[aria-expanded]_.ui-icon]:transition-none",
  "[&_.ui-icon-button[aria-expanded=true]_.ui-icon]:rotate-90 rtl:[&_.ui-icon-button[aria-expanded=false]_.ui-icon]:-scale-x-100",
);
export const FB_ROW = "flex min-inline-0 items-center gap-[0.2rem]";
/** The replace row, its field under the find field. */
export const FB_REPLACE = cx(FB_ROW, "ps-[1.35rem]");
/** A field's frame: the input and, in find, its option toggles. */
const IN = "flex min-inline-0 flex-1 items-center gap-[0.25rem] rounded-sm border bg-surface py-[0.1rem] ps-[0.5rem] pe-[0.3rem]";
export const FB_IN = cx(IN, "border-border-strong focus-within:border-accent");
/** A query that is not a valid expression. */
export const FB_IN_BAD = cx(IN, "border-bad-border");
/** The input itself; its 1px 2px padding is the browser's, which the find bar was drawn with. */
export const FB_INPUT = "min-inline-0 flex-1 border-0 bg-transparent px-[2px] py-px text-sm text-text outline-none disabled:cursor-not-allowed disabled:opacity-50";
/** Match case, whole word, expression: the glyph (Aa, ab, .*) is drawn from `data-glyph`, the name is the option's. */
const TOGGLE = cx(
  "cursor-pointer rounded-[3px] border px-[0.2rem] py-[0.05rem] font-mono text-xs leading-normal font-semibold",
  "focus-visible:outline-offset-1",
);
export const FB_TOGGLE = cx(TOGGLE, "border-transparent bg-transparent text-muted");
export const FB_TOGGLE_ON = cx(TOGGLE, "border-accent bg-accent-soft text-accent-text");
export const FB_GLYPH = "before:content-[attr(data-glyph)]";
/** "3 of 12"; an invalid expression's message in its place. */
const COUNT = "px-[0.25rem] text-center text-xs leading-normal font-semibold @max-[26rem]:min-inline-0";
export const FB_COUNT = cx(COUNT, "min-inline-[3.6rem] font-mono whitespace-nowrap text-text");
export const FB_COUNT_BAD = cx(COUNT, "min-inline-[3.6rem] font-sans whitespace-normal text-bad-text");
/** Window mode: how much of the file the scan went through. */
export const FB_PROGRESS = "ms-[1.35rem] block-[3px] overflow-hidden rounded-[2px] bg-surface-2";
export const FB_PROGRESS_BAR = "block block-full bg-pending-border";

/* ---------- The matches on the scrollbar track, while the bar is open ---------- */

/** The track's end edge; its end half only while the change map (CMAP, drawn before it) has the start half. */
export const FSCROLL = "pointer-events-none absolute z-14 inset-y-0 end-0 inline-[0.6rem] [[data-change-map]~&]:inline-[0.3rem]";
export const FSCROLL_MARK = "absolute inset-x-px block-[3px] rounded-[1px] bg-pending-border";
export const FSCROLL_CURRENT = "absolute inset-x-px block-[4px] rounded-[1px] bg-pending-text";
/** Window mode: down the track's start edge, how far the scan went. */
export const FSCROLL_SCANNED = "absolute inset-bs-0 start-0 inline-[2px] bg-pending-border";

/* ---------- The change map on the scrollbar track: where the changed lines are in the file ---------- */

/** The start half of the track the find bar's marks are drawn on (FSCROLL); it lets every click and drag through. */
export const CMAP = "pointer-events-none absolute z-14 inset-y-0 end-[0.3rem] inline-[0.3rem]";
/** A run of changed lines, in the colour of its bar in the change gutter; never thinner than 2px. */
const CMAP_BAR = "absolute start-0 end-px min-block-[2px] rounded-[1px]";
export const CMAP_ADDED = cx(CMAP_BAR, "bg-ok-text");
export const CMAP_MODIFIED = cx(CMAP_BAR, "bg-accent");
/** Where lines were removed: a tick, in the colour of the gutter's wedge. */
export const CMAP_REMOVED = "absolute start-0 end-px block-[2px] rounded-[1px] bg-bad-text";
