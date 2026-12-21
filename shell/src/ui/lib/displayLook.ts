// The looks of the grid, the scroll box, the table, the progress bar and the avatar (display.tsx),
// every class written whole (look.ts says why). The empty state's are the brand's (emptyLook.ts).

import type { Gap, Size, Tone } from "@papote/plugin";
import type { AvatarSize } from "../brand/avatarLook";
import { FOCUS_INSET } from "./look";
import { cx } from "./native";

/**
 * The grid is its cells' container: under the `regular` width of its own box each cell takes the
 * whole line, in reading order (one column), its place and spans ignored. The column count and a
 * cell's place come as variables (`--grid-cols`, `--cell-col`, `--cell-row`) set from the props:
 * numbers, never a look.
 */
export const GRID = "ui-grid @container/grid grid grid-cols-[repeat(var(--grid-cols),minmax(0,1fr))] items-stretch";
export const GRID_CELL = "ui-grid-cell relative flex min-inline-0 flex-col [grid-column:var(--cell-col)] [grid-row:var(--cell-row)]";
/** The fold, left off a cell of a grid with `fold: false`, which keeps its columns at any width. */
export const GRID_CELL_FOLD = "@max-regular/grid:[grid-column:1/-1] @max-regular/grid:[grid-row:auto]";

/**
 * The framed surface (`ui-panel`), the mockup's dashboard frame (`.db-frame`): the surface's fill,
 * a 1px border, rounded, a column that fills the box it is in (a grid cell). Content wider than the
 * box is clipped (the rounded corners cut it); content taller than the box scrolls inside it
 * instead of being cut off, so a form in a short window stays reachable.
 */
export const PANEL_SURFACE = "ui-panel relative flex min-inline-0 flex-1 flex-col overflow-x-hidden overflow-y-auto rounded-md border border-border bg-surface";
/** Another plugin's content: a band in the plugins' colour along the top (`.db-frame.lent`). */
export const PANEL_LENT = "[border-block-start:3px_solid_color-mix(in_srgb,var(--plug)_45%,var(--border))]";
/** What it should hold is not there: dashed, on the page's background (`.db-frame.gone`). */
export const PANEL_MISSING = "border-dashed bg-bg";
/**
 * A toned panel, a notice box (the mockup's refusal `.br-refuse` and operation notice `.br-busy`):
 * rounded as a field, its own padding, its children 4 px apart, as tall as its content.
 */
export const PANEL_TONED = "ui-panel relative flex min-inline-0 flex-none flex-col gap-1 overflow-hidden rounded-sm border px-3 py-2 text-xs";
/** A toned panel's border, fill and text; its links in its text's colour, as the mockup's `.tool-link` in it. */
const PANEL_TONE: Record<Exclude<Tone, "neutral">, string> = {
  primary: "border-accent-line bg-accent-soft text-text",
  success: "border-ok-border bg-ok-bg text-ok-text [&_.ui-link]:text-current [&_.ui-link]:font-semibold",
  warning: "border-pending-border bg-pending-bg text-pending-text [&_.ui-link]:text-current [&_.ui-link]:font-semibold",
  danger: "border-bad-border bg-bad-bg text-bad-text [&_.ui-link]:text-current [&_.ui-link]:font-semibold",
};

/** The panel's classes: the framed surface, or with a tone other than `neutral` the notice box (`missing` is then not drawn). */
export function panelLook(look: { tone?: Tone; lent?: boolean; missing?: boolean }): string {
  const lent = look.lent === true && PANEL_LENT;
  if (look.tone !== undefined && look.tone !== "neutral") return cx(PANEL_TONED, PANEL_TONE[look.tone], lent);
  return cx(PANEL_SURFACE, lent, look.missing === true && PANEL_MISSING);
}

/**
 * `fixedRows`: every row at least the shell's row (6rem, the mockup's `--row`); the gap as a
 * variable too, so a cell of a number of rows is exactly that tall, gaps between included.
 */
export const GRID_FIXED_ROWS = "[--grid-row:6rem] auto-rows-[minmax(var(--grid-row),auto)]";
/** The gap step as `--grid-gap`, for a fixed cell's height; the same steps as `gap`. */
export const GRID_GAP_VAR: Record<Gap, string> = {
  0: "[--grid-gap:0px]",
  1: "[--grid-gap:var(--space-1)]",
  2: "[--grid-gap:var(--space-2)]",
  3: "[--grid-gap:var(--space-3)]",
  4: "[--grid-gap:var(--space-4)]",
  5: "[--grid-gap:var(--space-5)]",
  6: "[--grid-gap:var(--space-6)]",
};
/**
 * In a `fixedRows` grid: a cell of `--cell-h` rows is that tall in any layout (one column too),
 * its content clipped (a view scrolls it with a `ui-scroll`); a `fit` cell grows with its content.
 * Either way its content fills it, as a panel's frame does. In a fixed cell, the panel's own scroll
 * box (a `ui-scroll` right under the cell's `ui-panel`, the dashboard's body) fills the rest of the
 * panel down to its edge, uncapped (no 24rem, `--scroll-max` none on that box alone), and scrolls
 * only what overflows; a table or scroll box deeper in the panel keeps its own cap. A `fit` cell
 * leaves it at its content's height.
 */
export const GRID_CELL_FIXED = "block-[calc(var(--cell-h)*var(--grid-row)+(var(--cell-h)-1)*var(--grid-gap))] overflow-hidden [&>*]:min-block-0 [&>*]:flex-1 [&>.ui-panel>.ui-scroll]:flex-[1_1_auto] [&>.ui-panel>.ui-scroll]:min-block-0 [&>.ui-panel>.ui-scroll]:[--scroll-max:none]";
export const GRID_CELL_FIT = "[&>*]:flex-1";

/**
 * A box that scrolls both ways: it shrinks to the room its parent gives (a filling tab, a
 * splitter's region, a fixed-height dashboard panel's body: `--scroll-max` none there, GRID_CELL_FIXED)
 * and is otherwise at most 24rem tall, a pane too. Focusable, so the keyboard
 * scrolls it; its ring inside, as the box clips. `relative` keeps what is absolute in it (the
 * `sr-only` words of a link, a lent view's live regions) inside the box, scrolling with the rest:
 * else it is laid out against the panel around, which then scrolls as a whole, its head with it.
 */
export const SCROLL = cx("ui-scroll relative min-block-0 min-inline-0 overflow-auto max-block-[var(--scroll-max,24rem)]", FOCUS_INSET);

/** The mockup's `table.t`: small type, a muted upper-case head, a rule under each row; sideways scroll in its own box. */
export const TABLE = {
  wrap: cx("ui-table max-inline-full overflow-x-auto", FOCUS_INSET),
  table: "inline-full border-collapse text-sm",
  th: "border-be border-border px-2 py-[0.4rem] text-xs font-bold text-muted whitespace-nowrap",
  td: "border-be border-border p-2 align-middle [overflow-wrap:anywhere]",
  /** A column aligned at the end: numbers, in tabular figures. */
  end: "text-end tabular-nums",
  start: "text-start",
} as const;

/** The bar's colour by tone: the accent's for `neutral` and `primary`. */
export const PROGRESS_FILL: Record<Tone, string> = {
  neutral: "[&>i]:bg-accent",
  primary: "[&>i]:bg-accent",
  success: "[&>i]:bg-ok-text",
  warning: "[&>i]:bg-pending-text",
  danger: "[&>i]:bg-bad-text",
};

/** The mockup's `.prog`, 6px; the unknown progress slides along, still and faded under reduced motion. */
const PROGRESS_BASE = "ui-progress block block-[6px] overflow-hidden rounded-[2px] bg-surface-2 [&>i]:block [&>i]:block-full [&>i]:rounded-[2px]";
export const PROGRESS = PROGRESS_BASE;
export const PROGRESS_UNKNOWN = cx(
  PROGRESS_BASE,
  "[&>i]:inline-[35%] [&>i]:animate-prog motion-reduce:[&>i]:animate-none motion-reduce:[&>i]:inline-full motion-reduce:[&>i]:opacity-50",
);

/** `ui-avatar`'s sizes, in the brand's avatar sizes: 20, 28 and 40 px. */
export const AVATAR_SIZE_OF: Record<Size | "regular", AvatarSize> = { small: 20, regular: 28, large: 40 };
/** The labelled avatar's wrapper: as tall as the face. */
export const AVATAR_LABELLED = "ui-avatar inline-flex flex-none";
