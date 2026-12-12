// A popover's width (ui/lib/Menu.tsx's Popover, `ui-popover`'s `width` and `compactWidth`):
// pure, so it is tested without a page. The class lists are written whole for Tailwind; the
// 16px in them is twice plugins/placement.ts's EDGE, the room kept at each edge of the window.

import { EDGE } from "../../plugins/placement";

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
