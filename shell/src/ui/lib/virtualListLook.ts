// The classes of VirtualList.tsx: the list, its rows and their parts.

import { FOCUS_INSET } from "./look";
import { cx } from "./native";

/**
 * How tall the list is at least: all its rows up to this. In a parent of definite height (a pane) it
 * fills it; in a page that scrolls, `100%` resolves to nothing and this is its height. A parent
 * that hands it the room left (a plugin tab, TAB_PAGE in ui/plugins/viewLook.ts) lowers it with
 * `--list-min`, so the list shrinks with the window instead of overflowing.
 */
export const LIST_MIN = "var(--list-min, 24rem)";

export const LIST = cx(
  "ui-virtual-list group/list relative flex-1 block-full overflow-auto overscroll-contain rounded-sm",
  "[contain:strict] focus-visible:outline-none",
);
export const ROW = cx(
  "ui-virtual-row group/row absolute inset-x-0 flex items-center gap-1 pe-2 text-sm whitespace-nowrap cursor-default select-none",
  "hover:bg-surface-2 aria-selected:bg-accent-soft aria-selected:text-accent-text",
  "group-focus-visible/list:data-focused:outline-2 group-focus-visible/list:data-focused:outline-accent group-focus-visible/list:data-focused:outline-offset-[-2px]",
  "data-dim:opacity-55 [&_.ui-icon]:inline-4 [&_.ui-icon]:block-4",
  // A trailing button fits the row: 2 px short of its height, under regular width too, where the
  // library's 44px touch floor (look.ts's TOUCH) drew each over the next row's (QA at 400px: a tap
  // on a folder's Stage staged the file under it). No button covers a neighbour's.
  "[&_.ui-icon-button]:inline-[calc(var(--row-h)_-_2px)] [&_.ui-icon-button]:block-[calc(var(--row-h)_-_2px)]",
  "[&_.ui-icon-button]:min-block-0 [&_.ui-icon-button]:max-block-[calc(var(--row-h)_-_2px)]",
  FOCUS_INSET,
);
export const CHEVRON = "flex-none inline-4 block-4 grid place-items-center text-muted rtl:-scale-x-100 data-open:rotate-90 rtl:data-open:-rotate-90";
export const SKELETON = "absolute inset-x-0 flex items-center px-2";
export const GRIP = "flex-none text-muted cursor-grab";
/**
 * A cramped row keeps a readable name (8 characters, or 40% of the row for a shorter one): the
 * trailing part gives way four times as fast, its texts (a file's +/−, a rename) shortening to an
 * ellipsis down to 3 characters, while its buttons and letters keep their size.
 */
export const ROW_NAME = "min-inline-[min(8ch,40%)] truncate";
export const ROW_TRAILING = cx(
  "ms-auto flex min-inline-min shrink-[4] items-center gap-1 ps-2 [&>.ui-text]:min-inline-[3ch]",
  // Clamped to one line, not `truncate`: a text that may break counts for one character in
  // `min-inline-min`, so the part stops shrinking at its buttons, never under them (they left the row).
  "[&>.ui-text]:line-clamp-1 [&>.ui-text]:break-all [&>.ui-text]:whitespace-normal",
);
