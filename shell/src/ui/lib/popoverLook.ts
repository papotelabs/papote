// A popover's width (ui/lib/Menu.tsx's Popover, `ui-popover`'s `width` and `compactWidth`) and
// whether it needs its own Close: pure, so it is tested without a page. The class lists are
// written whole for Tailwind; the 16px in them is twice plugins/placement.ts's EDGE, the room kept
// at each edge of the window.

import { EDGE, type Box } from "../../plugins/placement";

/** Without a width: its content's, between 14rem and 26rem, never wider than the window. */
const CONTENT = "min-inline-[14rem] max-inline-[min(26rem,calc(100vw-16px))]";
/** With a width: the one {@link popoverWidthStyle} sets, whatever its content. */
const FIXED = "inline-(--ui-pop-w)";
/** `compactWidth: "fill"`: the window's width less its margins below the regular size class. */
const FILL = "max-regular:min-inline-0 max-regular:max-inline-none max-regular:inline-[calc(100vw-16px)]";

/** The classes of a popover's width. */
export function popoverWidthLook(width: number | undefined, compact: "fill" | undefined): string {
  const base = width === undefined ? CONTENT : FIXED;
  return compact === "fill" ? `${base} ${FILL}` : base;
}

/** The inline style that carries a `width` in rem (already bounded: plugins/components.ts's popoverWidthOf). */
export function popoverWidthStyle(width: number | undefined): Record<string, string> {
  return width === undefined ? {} : { "--ui-pop-w": `min(${width}rem, calc(100vw - ${2 * EDGE}px))` };
}

/** The least room a finger needs to press outside a panel to close it: a touch target (look.ts's TOUCH). */
export const TOUCH_ROOM = 44;

/**
 * Whether a panel at `box` leaves no room to press outside it on any side of a window of `view`:
 * a tall popover on a phone, or in a short window. It then shows its own Close.
 */
export function leavesNoRoom(box: Box, view: { width: number; height: number }): boolean {
  const room = Math.max(box.top, view.height - box.top - box.height, box.left, view.width - box.left - box.width);
  return room < TOUCH_ROOM;
}

/**
 * The popover's Close row: kept at the top while its content scrolls (the negative inset and
 * margins take back the panel's `p-3`), drawn on a phone always, elsewhere only when
 * {@link leavesNoRoom} (`flex` then), never on a roomy desktop.
 */
export const POPOVER_CLOSE_BAR = "ui-popover-close sticky inset-bs-[-0.75rem] z-1 -mx-3 -mt-3 mb-2 justify-end border-b border-border bg-surface p-1";

/** The bar's shown state: always when cramped, else on a phone only. */
export function popoverCloseBarShow(cramped: boolean): string {
  return cramped ? "flex" : "hidden max-regular:flex";
}

/** Its button: a touch target at every size, as the bar only shows where touch is likely. */
export const POPOVER_CLOSE = "inline-grid inline-[44px] block-[44px] flex-none place-items-center rounded-sm border border-transparent bg-transparent text-muted hover:bg-surface-2 hover:text-text [&_.ui-icon]:inline-[1.1rem] [&_.ui-icon]:block-[1.1rem]";
