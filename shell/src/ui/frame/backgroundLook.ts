// The background tray's look (BackgroundTray.tsx): its button at the end of the status bar and the
// popover that lists what runs. Each list is written whole, for Tailwind to find (wiki: UI
// component guidelines).

import type { BackgroundSource } from "@bindings/BackgroundSource";
import { FOCUS_INSET } from "../lib/look";
import { cx } from "../lib/native";
import { OWN_ITEM } from "./statusLook";

/**
 * The button: one of the bar's own items, drawn on the library's Button, whose frame, padding and
 * icon size give way to the bar's (hence the `!`). Idle, its icon (a check, no spinner) is greyed; while
 * something runs (`data-running`) its spinner takes the accent and turns, unless the person asked for
 * reduced motion: the colour and the text beside it then say it alone.
 */
export const TRAY_ITEM = cx(
  OWN_ITEM,
  "rounded-none! border-0! gap-[0.3rem]! px-[0.55rem]! py-0! font-normal! hover:bg-surface! max-regular:min-block-[1.6rem]!",
  "[&_.ui-icon]:inline-[0.85rem]! [&_.ui-icon]:block-[0.85rem]! [&_.ui-icon]:stroke-2 [&_.ui-icon]:opacity-55",
  "data-running:text-accent-text data-running:[&_.ui-icon]:opacity-100",
  "motion-safe:data-running:[&_.ui-icon]:animate-[ui-spin_2s_linear_infinite]",
  "aria-expanded:bg-surface aria-expanded:text-text",
  // The tip of who lent it: at the bar's end, where the item is, so the window does not cut it; none over the open popover.
  "hover:after:end-2 hover:after:translate-x-0! aria-expanded:after:hidden!",
  FOCUS_INSET,
);

/** What runs, beside the icon: one line, cut; the icon alone in a narrow window. */
export const TRAY_TEXT = "max-inline-[14rem] truncate max-regular:hidden";

/** The popover's content: its title, then the list or a line. */
export const POP = "flex flex-col gap-3 text-sm";
export const POP_TITLE = "text-sm font-bold";
export const POP_NOTE = "text-sm text-muted";
export const POP_LIST = "m-0 flex list-none flex-col gap-3 p-0";

/** One activity: its label, its detail, who runs it and for how long, its bar. */
export const ROW = "flex min-inline-0 flex-col gap-[0.15rem]";
export const ROW_LABEL = "font-semibold [overflow-wrap:anywhere]";
export const ROW_DETAIL = "text-xs text-muted [overflow-wrap:anywhere]";
export const ROW_META = "text-xs text-muted";
export const ROW_BAR = "mbs-1";

/** Who declared it: a plugin's name in the plugins' colour (provenance), Papote's in the line's own. */
export const ROW_SOURCE: Record<BackgroundSource["kind"], string> = {
  papote: "",
  plugin: "text-alt-text",
};
