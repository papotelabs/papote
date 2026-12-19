// `ui-pdf`'s look as Tailwind class lists (the pages as sheets on the view's second surface, one
// under another, fitted to the width), and the words it writes, by key: the shell has no i18n
// layer yet (wiki: UI component guidelines, "What exists"); catalog.ts fills them.

import { fill } from "../../state/catalog";
import { FOCUS_INSET } from "../lib/look";
import { cx } from "../lib/native";

/** The widget's box: it takes the room its parent gives, and some while it waits. */
export const PDF_BOX = "ui-pdf flex min-block-[6rem] min-inline-0 flex-[1_1_auto] flex-col";

/** The scroll the pages stand in: it alone scrolls, and the keyboard reaches it. */
export const PDF_SCROLL = cx("min-block-0 min-inline-0 flex-1 overflow-auto rounded-sm bg-surface-2 p-3", FOCUS_INSET);

/** The pages, one under another, as wide as the scroll's content box. */
export const PDF_COLUMN = "flex flex-col gap-3";

/** One page: a white sheet at its own ratio (set inline), its canvas filling it once drawn. */
export const PDF_PAGE = "relative w-full overflow-hidden bg-white shadow-sm";

/** A drawn page's canvas. */
export const PDF_CANVAS = "block h-full w-full";

/** The quiet line while the document comes, and the line in its place when it cannot be shown. */
export const PDF_NOTE = "m-auto p-4 text-sm text-muted [overflow-wrap:anywhere]";

const EN = {
  "loading": "Loading the document…",
  "failed": "{label} could not be shown. {message}",
  "page": "Page {n} of {pages}",
} as const;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export function pdt(key: keyof typeof EN, values: Record<string, string | number> = {}): string {
  return fill(EN[key], values);
}
