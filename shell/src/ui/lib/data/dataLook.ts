// The looks of the data-display components (key-value list, stat tile, card, findings list, item
// list, the table's extras), every class written whole (look.ts says why).

import type { Severity, Trend } from "@papote/plugin";
import { FOCUS_INSET } from "../look";
import { ROW_LINKS, TEXT_LINK } from "../linkLook";
import { cx } from "../native";

/** A key-value list: a `<dl>` in two columns (name, value), or each value under its name. */
export const KV = {
  inline: "ui-kv m-0 grid grid-cols-[minmax(6rem,max-content)_minmax(0,1fr)] items-baseline gap-x-4 gap-y-1 text-sm @max-regular:grid-cols-1 @max-regular:gap-y-0",
  stacked: "ui-kv m-0 flex flex-col gap-2 text-sm",
  dt: "ui-kv-name m-0 text-xs font-bold text-muted @max-regular:mbs-2",
  dd: "ui-kv-value m-0 min-inline-0 [overflow-wrap:anywhere]",
  mono: "font-mono text-[0.85em]",
} as const;

/** A stat tile: a framed block, the value large, the delta under it in its tone. */
export const STAT = {
  tile: "ui-stat m-0 flex min-inline-0 flex-col gap-[0.15rem] rounded-md border border-border bg-surface p-3",
  label: "m-0 text-xs font-bold text-muted",
  value: "m-0 text-xl font-bold tabular-nums [overflow-wrap:anywhere]",
  delta: "m-0 inline-flex items-center gap-1 text-xs font-semibold tabular-nums",
  hint: "m-0 text-xs text-muted",
} as const;

/** A card: the panel's surface with a head ruled off from the body. */
export const CARD = {
  card: "ui-card flex min-inline-0 flex-col overflow-hidden rounded-md border border-border bg-surface",
  head: "ui-card-head flex flex-wrap items-center justify-between gap-2 border-be border-border px-3 py-2",
  titles: "flex min-inline-0 flex-col",
  /** A view's own head content (`ui-card-header`): a row that takes the titles' room. */
  header: "ui-card-header flex min-inline-0 flex-1 flex-wrap items-center gap-2 text-sm",
  title: "m-0 flex items-center gap-1 text-sm font-bold [overflow-wrap:anywhere]",
  subtitle: "m-0 text-xs text-muted [overflow-wrap:anywhere]",
  actions: "ui-card-actions flex flex-none items-center gap-1",
  body: "ui-card-body flex min-inline-0 flex-col gap-2 p-3",
} as const;

/** The severity's text colour, icon and the word a screen reader hears. */
export const SEVERITY_TEXT: Record<Severity, string> = {
  error: "text-bad-text",
  warning: "text-pending-text",
  info: "text-accent-text",
  hint: "text-muted",
};
export const SEVERITY_ICON: Record<Severity, string> = { error: "circle-alert", warning: "triangle-alert", info: "info", hint: "circle" };

/** The delta arrow of a trend. */
export const TREND_ICON: Record<Trend, string> = { up: "arrow-up", down: "arrow-down", flat: "circle" };

/** A findings list: groups (a heading with counts) of rows. */
export const FINDINGS = {
  list: "ui-findings flex min-inline-0 flex-col gap-2 text-sm",
  group: "ui-findings-group flex flex-col rounded-md border border-border bg-surface",
  head: cx("flex cursor-default list-none items-center gap-2 px-3 py-2 text-xs font-bold marker:hidden", FOCUS_INSET),
  name: "min-inline-0 flex-1 [overflow-wrap:anywhere]",
  counts: "flex flex-none items-center gap-2 font-normal tabular-nums",
  rows: "m-0 flex list-none flex-col p-0",
  row: "flex items-start gap-2 border-bs border-border px-3 py-[0.4rem]",
  message: "min-inline-0 flex-1 [overflow-wrap:anywhere]",
  source: "text-xs text-muted",
  location: cx("flex-none rounded-[4px] font-mono text-xs", TEXT_LINK, FOCUS_INSET),
} as const;

/** The table's extras: sortable headings, selectable rows, tree guides, total and group rows. */
export const TABLE_PLUS = {
  sortButton: cx("inline-flex cursor-pointer items-center gap-1 rounded-[4px] border-0 bg-transparent p-0 font-[inherit] text-[length:inherit] text-[inherit] hover:text-text", FOCUS_INSET),
  hideRegular: "@max-regular/table:hidden",
  hideWide: "@max-wide/table:hidden",
  container: "@container/table",
  /** Every row: a link in a cell is its title (ROW_LINKS). */
  row: cx("ui-table-row", ROW_LINKS),
  selectable: cx("cursor-default hover:bg-bg aria-selected:bg-accent-soft", FOCUS_INSET),
  total: "font-bold [&>td]:border-bs [&>td]:border-border-strong",
  group: "bg-surface-2 font-bold [&>td]:text-xs",
  lead: "inline-flex items-center align-middle",
  guide: "inline-block inline-4 self-stretch border-is border-border block-[1.4rem]",
  chevron: cx("inline-flex inline-4 flex-none cursor-pointer items-center justify-center rounded-[4px] border-0 bg-transparent p-0 text-muted hover:text-text", FOCUS_INSET),
  spacer: "inline-block inline-4 flex-none",
  /**
   * A first cell with a start (a movable row's grip, a tree row's guides and chevron): the start
   * and the content on one line that never breaks between them, so the column is at least as wide
   * as both. The content takes the room left, its own text wrapping beside the start.
   */
  line: "ui-table-line flex items-center",
  lineBody: "ui-table-line-body min-inline-0 flex-auto",
  scroller: "overflow-auto max-block-[var(--scroll-max,24rem)] [&_thead_th]:sticky [&_thead_th]:inset-bs-0 [&_thead_th]:bg-surface",
  /** A row that takes focus without being selectable (it is clicked, opens a menu or moves). */
  focusable: cx("cursor-default hover:bg-bg", FOCUS_INSET),
  /** A movable row's grip, at the start of its first cell: the pointer grabs the row. */
  grip: "ui-row-grip inline-flex flex-none items-center me-1 align-middle text-muted cursor-grab [&_.ui-icon]:inline-[0.9rem] [&_.ui-icon]:block-[0.9rem]",
  /** A span row's one cell, across every column: its content's own height. */
  span: "ui-table-span px-3 py-2 align-top",
} as const;

/**
 * An item list: rows of any height in the select list, with a second line. The wheel goes on to what
 * scrolls around it: a view stacks several whole lists in one pane, where a contained one would trap it.
 */
export const ITEM_LIST = {
  frame: "ui-item-list flex min-block-0 flex-1 flex-col [&_.ui-select-list]:overscroll-auto",
  row: "flex min-inline-0 flex-1 flex-col gap-[0.15rem]",
  line: "flex min-inline-0 items-center gap-2",
  /** A row with an icon and no label: the icon, then the row's children in the label's place (they wrap, the icon stays on their first line). */
  lead: "flex min-inline-0 items-start gap-2",
  label: "min-inline-0 flex-1 text-sm [overflow-wrap:anywhere]",
  detail: "text-xs text-muted [overflow-wrap:anywhere]",
  dim: "opacity-60",
  extras: "flex min-inline-0 flex-wrap items-center gap-1",
  empty: "m-0 px-3 py-2 text-sm text-muted",
} as const;
