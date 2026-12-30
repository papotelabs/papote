// The rest of the first component set (wiki: Remote rendering, "The first component set"): a grid
// of cells (and its editable mode, the dashboard's dragging), a box that scrolls, a table, a progress
// bar, an empty state, an avatar, and the props of `ui-chip`. Only a grid sends events (editable,
// or roving for `page`). Their entries in `ComponentProps`,
// `ComponentEvents` and `COMPONENTS` are in components.ts.

import type { Gap, Size } from "./components.js";
import type { Tone } from "./contract.js";
import type { ProgressSegment } from "./meter.js";
import type { TableExtras } from "./data.js";

/** The most columns a `ui-grid` takes; more is this many. */
export const MAX_GRID_COLUMNS = 12;
/** The row a `ui-grid-cell` may start on at the latest, and the most rows it may span. */
export const MAX_GRID_ROW = 1000;
export const MAX_GRID_ROWS = 12;

/**
 * A grid of `columns` equal columns (1 to {@link MAX_GRID_COLUMNS}), `gap` apart. Its children are
 * placed in order, one cell each, or where a `ui-grid-cell` says. Below the `regular` width of its
 * own box (48rem) it draws one column, in reading order, every placement and span ignored, so a
 * grid needs nothing of its own for a phone or a narrow pane. `fold: false` keeps the columns
 * (and every placement and span) at any width, for a grid whose few columns are meant to stay side
 * by side in a narrow box (a half-width panel); `fold: true` or absent is the folding above. Each
 * column then shrinks to its share, so the cells must cope with a narrow one (`minmax(0, 1fr)`).
 *
 * `fixedRows`: rows are a fixed height (the shell's row, 6rem) at least, and a cell with a number
 * of `rows` is exactly that tall, its content clipped (put a `ui-scroll` in it); a cell with
 * `rows: "fit"` is one row high and grows with its content. Without it, rows are as tall as
 * their content.
 *
 * `editable` (the dashboard's dragging): the person moves a keyed cell by its `ui-grid-handle`
 * and resizes it by the corner grip the shell draws, with the pointer or the keyboard (Space or
 * Enter picks up, the arrows move by a cell, Space or Enter drops, Escape cancels). While it lasts
 * the shell draws an outline of the cells the cell would take and nothing else moves; the view
 * hears once, at the drop: `move` or `resize` ({@link GridEvents}), and places the cells itself.
 * A drop where the cell was, a cancel, or a drop outside the grid (or past `maxRows`) sends
 * nothing. Not offered in the one-column layout. `maxRows`: the most rows a resize may give
 * (1 to {@link MAX_GRID_ROWS}; {@link MAX_GRID_ROWS} when absent). `label`: the grid's accessible
 * name (`Panels of Today`).
 *
 * `roving` (a month of days): the `ui-button`s and `ui-icon-button`s in its cells are one tab stop.
 * Tab enters the grid on one button and leaves it; the stop is the button last focused in the grid,
 * else the first of the cell whose `key` is `rovingKey`, else the grid's first. On a button, ← and
 * → move to the previous and next button in reading order (mirrored right to left), ↑ and ↓ by a
 * row (`columns` cells in the children's order, past the cells that hold no button; previous and
 * next in the one-column layout), Home and End to the row's first and last, Ctrl+Home and Ctrl+End
 * to the grid's. Nothing wraps: an arrow at an edge is left alone, so `keys` on a node around the
 * grid hears it. Disabled buttons are skipped. Meant for cells the grid places, one each; not with
 * `editable`. A view may redraw the grid on a press: when the cell that held focus is removed and
 * the same update inserts a cell with the same `key` in a `roving` grid, focus goes to that cell's
 * button.
 *
 * Page Up and Page Down (with Shift or not; not with Ctrl, Alt or Meta) on a button of a cell with
 * a `key` send `page` ({@link GridEvents}) to a view that listens to it, and are then taken from the
 * browser; a view that does not listen keeps the page's own scrolling. The view answers by redrawing
 * the grid (now or after a read, the whole grid or in place) with a new `rovingKey`: focus goes to
 * the first button of the cell it names, even when the new grid still holds a cell of the old key.
 * A redraw that keeps `rovingKey` before the answer keeps focus on the same key, as a press does, and
 * the answer is still awaited; a focus the person moves meanwhile ends the wait.
 */
export interface GridProps {
  columns: number;
  gap?: Gap;
  fixedRows?: boolean;
  fold?: boolean;
  editable?: boolean;
  maxRows?: number;
  label?: string;
  roving?: boolean;
  rovingKey?: string;
}

/**
 * The events of a grid: `move` and `resize` of an `editable` one, each sent once, when a gesture
 * ends on a new place or size; `page` of a `roving` one.
 */
export interface GridEvents {
  /** The cell `key` was dropped with its first cell at `column`, `row` (its size unchanged). */
  move: { key: string; column: number; row: number };
  /** The cell `key` was resized; `rows` stays `"fit"` when a fitting cell kept one row. */
  resize: { key: string; columns: number; rows: number | "fit" };
  /**
   * Page Up (`step` -1) or Page Down (1) on a button of the cell `key`; `shift` when Shift was held
   * (a month: Page moves by a month, Shift+Page by a year). Answer with a new `rovingKey`.
   */
  page: { key: string; step: -1 | 1; shift: boolean };
}

/**
 * One cell of a `ui-grid`, only there, holding any nodes: `column` and `row` (from 1) place it,
 * `columns` and `rows` span it (1 by default; `"fit"`: one row, as tall as its content, in a
 * `fixedRows` grid). The shell keeps it inside the grid: a column past the last is the last, a span
 * is cut at the grid's edge, a row is at most {@link MAX_GRID_ROW} and spans at most
 * {@link MAX_GRID_ROWS}. Without `column` and `row` it takes the next free place. `key`: its id
 * in an `editable` grid's events (a cell without one cannot be moved), and what a `roving` grid's
 * `rovingKey` names. `label`: its name in what
 * the shell says while it moves (`Runs: column 2, row 1`) and on its grip; the key when absent.
 */
export interface GridCellProps {
  column?: number;
  row?: number;
  columns?: number;
  rows?: number | "fit";
  key?: string;
  label?: string;
}

/**
 * The move handle of the `ui-grid-cell` it is in (any depth: a panel's title in its frame), its
 * children the text. In an `editable` grid the shell draws it as a button the person drags, or
 * focuses and picks up with Space or Enter; elsewhere (a grid not editable, one column, a hosted
 * view inside the cell) as its text alone. No props, no events: the grid sends `move`.
 */
// eslint-disable-next-line @typescript-eslint/no-generated-empty-object-type -- a component without props takes none
export type GridHandleProps = Record<never, never>;

/**
 * A framed surface: the page's card look (a fill, a 1px border, rounded corners), its children in
 * a column that fills the box it is in (a grid cell), clipped at its edge. It has no padding: put
 * the head and the body in `ui-stack`s or `ui-row`s with their own `pad`, a `ui-divider` between.
 * `label` makes it a named region (`<section>`); without, it is a plain box. `lent`: its content
 * comes from another plugin, marked by a band in the plugins' colour along its top; `missing`:
 * what it should hold is not there, drawn dashed on the page's background. `tone` `warning`,
 * `danger`, `success` or `primary`: a notice box (a refused action, an operation under way),
 * filled and bordered in the tone, its text and links in the tone's colour, with its own inner
 * padding and its children 4 px apart; it takes its content's height. `neutral` is no tone.
 */
export interface PanelProps {
  label?: string;
  lent?: boolean;
  missing?: boolean;
  tone?: Tone;
}

/**
 * A box whose content scrolls, both ways, in the room it is given. `label` is its accessible name:
 * it is a focusable region, so the keyboard scrolls it. As a tab's body it takes the room left, as
 * a list does: straight under the view's root, or under a stack of the root (a header, the scroll
 * box, a footer `ui-row` that stays in sight); so does one in a `ui-splitter`'s region, alone or in
 * such a column. Elsewhere it is at most 24rem tall.
 *
 * `contentWidth` (px, a positive number, at most 4000; anything else is ignored): the content is
 * laid out at least that wide, and the box scrolls sideways while it is narrower (a mockup 1440 px
 * wide in a narrow pane, at its own size). A wider box gives the content its whole width. The box
 * never widens what it sits in, and is then as tall as its content: what is around it scrolls down.
 * In a tab's page, a box taller than the room left is cut to that room and scrolls both ways, so its
 * sideways bar stays in view. When a `ui-panel` holds the box directly, that panel keeps at least
 * 17rem (its content's height when shorter), the page scrolling below that: by `calc-size` where the
 * engine has it, else by the panel's own minimum as a flex item, for a panel straight under a
 * `ui-stack` or the view's root (elsewhere, in such an engine, the box may shrink to the room left).
 */
export interface ScrollProps {
  label: string;
  contentWidth?: number;
}

/** A `ui-scroll`'s widest `contentWidth`, in px: a larger one is taken as this. */
export const MAX_SCROLL_CONTENT_WIDTH = 4000;

/** A column of a `ui-table`: its heading, and `end` to align its cells at the end (numbers). */
export interface TableColumn {
  label: string;
  align?: "start" | "end";
  /** The heading is a button that sends `sort`; see {@link TableExtras}. */
  sortable?: boolean;
  /** Hidden while the table's box is narrower than this size class (`regular`: 48rem, `wide`: 75rem). */
  hideBelow?: "regular" | "wide";
}

/** The most columns a `ui-table` draws; the rest are dropped. */
export const MAX_TABLE_COLUMNS = 64;

/**
 * A table: `columns` head it, its children are `ui-table-row`s (and nothing else). `label` is its
 * accessible name. Not virtual: every row is drawn, so a long list is a `ui-list`. A table wider
 * than its box scrolls sideways in its own box.
 */
export interface TableProps extends TableExtras {
  label: string;
  columns: TableColumn[];
}

/**
 * A progress bar. `label` is its accessible name. `value` out of `max` (100 when absent or not
 * above 0), kept within 0 and `max`; without a `value` (or `null`) the progress is unknown and a
 * bar slides along (a still, faded bar under reduced motion). `tone`: the bar's colour, the accent's when
 * absent or `neutral`. `threshold`: a mark at that value, in the bar's units (an alert level; a
 * value outside 0 to `max` draws none). `segments`: a bar in parts instead of `value` (at most
 * `MAX_SEGMENTS`), each in its own tone. `valueText`: the reading in words for assistive
 * software (`3 of 8 files`).
 */
export interface ProgressProps {
  label: string;
  value?: number | null;
  max?: number;
  tone?: Tone;
  threshold?: number;
  segments?: ProgressSegment[];
  valueText?: string;
}

/**
 * An empty state: a place with nothing to show yet says why and offers the one action that fills
 * it. `title` is its heading, `text` the line under it, `icon` a Lucide name above it; its
 * children are the action (a `ui-button`, two at most). Centred in the room it is given.
 * `compact`: for a place inside a card, a panel or a pane that has other content: the icon beside
 * the words, aligned to the start, with no room lifted above or below, so it is as tall as its words.
 */
export interface EmptyProps {
  title: string;
  text?: string;
  icon?: string;
  compact?: boolean;
}

/**
 * An avatar for a person, an agent or a thing, drawn as Papote draws its own from `name` (the same
 * name, the same look; never Papote's own mark). `shape` `circle` (the default) for a
 * someone, `square` for a place; `size` `small` (20px), regular (28px) or `large` (40px).
 * Decorative unless `label` is given, which makes it an image of that name: a name written beside
 * it already says whose it is.
 */
export interface AvatarProps {
  name: string;
  label?: string;
  shape?: "circle" | "square";
  size?: Size;
}

/**
 * A small pill of text: a keyword, a filter. A view that listens to `press` gets a button;
 * `selected` (true or false) makes it a toggle, drawn pressed when true (a category filter).
 * `caret` ends it with ▾: it opens a `ui-menu` or `ui-popover` anchored on it (a picker), and its
 * children may be any nodes (an icon, a badge, text). `size` `large`: the body text's size, for
 * a page's head or a top bar. `tone` `warning` fills it amber (an operation under way),
 * `danger` red, `success` green; `primary` draws the accent's border.
 *
 * `label`: its name, drawn after the icon and before the children (counts, a badge); the part
 * cut with an ellipsis when the chip is too narrow, so put the full name in a `ui-tooltip`.
 * `mono`: the label in the monospace font (a branch, a hash). `dashed`: a dashed border (a
 * state apart: a detached HEAD). `maxWidth`: the chip's widest, in rem (4 to 40; any other value
 * is none), e.g. 16 in a top bar and 9.5 at compact size. `minWidth`: the chip's narrowest, in rem
 * (the same bounds; never wider than `maxWidth`), its content at the
 * start and its caret at the end edge: a picker whose text changes ("Branch…", then the branch's
 * name) keeps one width and moves nothing beside it.
 */
export interface ChipProps {
  icon?: string;
  tone?: Tone;
  selected?: boolean;
  disabled?: boolean;
  caret?: boolean;
  size?: Size;
  label?: string;
  mono?: boolean;
  dashed?: boolean;
  /** `start` or `end`: one half of two chips drawn as one block, a divider between them. */
  join?: "start" | "end";
  maxWidth?: number;
  minWidth?: number;
}
