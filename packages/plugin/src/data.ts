// The data-display family (wiki: UI lib gaps › Data display): the extra props and events of
// `ui-table` (sorting, selection, tree rows, total and group rows, columns that hide when narrow, a
// virtual mode), a key-value list, a stat tile, a card, a findings list, a file-type icon, and a
// list of rows that sort, page and move (`ui-item-list`). Their entries in `ComponentProps`,
// `ComponentEvents` and `COMPONENTS` are in components.ts, componentEvents.ts and componentSpecs.ts.

import type { Tone } from "./contract.js";
import type { Density } from "./list.js";

/** A table's sort in force: the 0-based `column` and its direction. */
export interface TableSort {
  column: number;
  dir: "asc" | "desc";
}

/** What a `ui-table-row` is: a `total` row (a rule above it, bold) or a `group` row (a band that heads the rows after it). */
export type TableRowKind = "total" | "group";

/**
 * The props of a `ui-table-row`. `key`: its id in the table's events (a row without one cannot be
 * selected or toggled). `depth`, `expandable`, `expanded`: a tree row; the table draws guides
 * (`│ ├ └`) for `depth` and a chevron when `expandable`, which sends `toggle` — the view keeps the
 * tree and sends only the visible rows, as a `ui-tree` does. `kind`: see {@link TableRowKind}.
 */
export interface TableRowProps {
  key?: string;
  depth?: number;
  expandable?: boolean;
  expanded?: boolean;
  kind?: TableRowKind;
  /**
   * One cell across every column, holding all the row's children (any nodes: a `ui-log`, a
   * `ui-kv`), for a detail under a row (a run's output under the run). A span row is never
   * selected, clicked, dragged nor counted in `reorder`; send it right after its row. Its height
   * is its content's: in a `virtual` table, which sizes rows by the first, keep span rows out.
   */
  span?: boolean;
  /**
   * A span row's: the `key` of the row it details. That row tells assistive software it
   * controls this one (`aria-controls`); give that row `expandable` and `expanded` too.
   */
  detailOf?: string;
  /** The facts the table's `menu` opens with for this row (at most 1 KB of JSON). */
  menuContext?: Record<string, unknown>;
}

/**
 * What a `ui-table` adds to its columns and rows. A column with `sortable` has a heading button
 * that sends `sort` and says `aria-sort` for the column `sort` names (the view sorts its rows
 * and sets `sort` back). `hideBelow`: the column is hidden while the table's own box is narrower
 * than that size class (`regular`: under 48rem, `wide`: under 75rem). `selectable`: a click or
 * Enter on a row with a `key` selects it (`selected`, the shell shows it at once) and sends
 * `select`; a double-click sends `activate`. `virtual`: the table draws only the rows near the
 * window (the view still sends them all, at most the view's 20,000 nodes), for a long table.
 *
 * A row with a `key` is focusable (one Tab stop for the table, ↑ ↓ move) once the table is
 * `selectable` or `reorderable`, names a `menu`, or listens to `rowclick` or `rowcontextmenu`.
 * `reorderable`: such a row shows a grip and is dragged, or moved with Alt+↑/↓, and the table
 * sends `reorder`; the view owns the order: the shell moves nothing itself, it says the move
 * aloud and keeps the focus on the row once the view sends the rows in their new order (a move
 * the view refuses changes nothing). `menu`: a `shell.menu` place opened on a row (right-click,
 * the Menu key, Shift+F10) with the row's `menuContext`; the table then sends no `rowcontextmenu`.
 */
export interface TableExtras {
  sort?: TableSort | null;
  selectable?: boolean;
  selected?: string;
  virtual?: boolean;
  reorderable?: boolean;
  menu?: string;
}

/** How a row event came: the pointer, or the keyboard (Enter or Space; the Menu key or Shift+F10). */
export type RowVia = "mouse" | "key";

/**
 * A row moved: `from` and `to` count the rows that may move (with a `key`, neither `span` nor of a
 * `kind`) in the order the view sent them; `to` is the row's index once moved. `before`: the
 * movable row it now stands before, null at the end.
 */
export interface TableReorderPayload {
  key: string;
  from: number;
  to: number;
  before: string | null;
}

/** The events of a `ui-table`. */
export interface TableEvents {
  /** A sortable heading was pressed: the column and the direction it asks for (the next of none, asc, desc). */
  sort: TableSort;
  /** A row of a `selectable` table was selected. */
  select: { key: string };
  /** Enter or a double-click on a row with a `key`. */
  activate: { key: string };
  /** The chevron of a tree row, or → on a closed row and ← on an open one. */
  toggle: { key: string; expanded: boolean };
  /** A click on a row with a `key` (not on a control in it), or Enter or Space on it (`via` `key`). */
  rowclick: { key: string; via: RowVia };
  /** Without `menu`: a right-click, the Menu key or Shift+F10 on a row; `x`, `y` from the view's top-left corner, for a `ui-menu`'s `at`. */
  rowcontextmenu: { key: string; x: number; y: number; via: RowVia };
  /** A `reorderable` table's row was dragged, or moved with Alt+↑/↓; see {@link TableReorderPayload}. */
  reorder: TableReorderPayload;
}

/** A key-value list (a `<dl>`): its children are `ui-kv-item`s, only those. */
export interface KvProps {
  /** Its accessible name. */
  label?: string;
  /** `stacked`: each value under its name; `inline` (the default): name and value on one line, in two columns. */
  layout?: "inline" | "stacked";
}

/** One name and value of a `ui-kv`, only there; its children are the value (a text, a link, a badge). */
export interface KvItemProps {
  label: string;
  /** The value in the monospace font (a path, a hash). */
  mono?: boolean;
}

/** A trend's direction. */
export type Trend = "up" | "down" | "flat";

/**
 * A stat tile: a `label`, a big `value`, an optional `delta` ("+4 since 10:00") with its `trend` arrow
 * and `deltaTone` (success for a good change, danger for a bad one: the view says which), and a
 * `hint` line under it. `tone` colours the value.
 */
export interface StatProps {
  label: string;
  value: string;
  delta?: string;
  trend?: Trend;
  deltaTone?: Tone;
  hint?: string;
  tone?: Tone;
}

/**
 * A card, a bordered box: a head with `title`, `subtitle` and, from a `ui-card-actions` child,
 * actions; the other children are its body. `icon`: a Lucide name before the title. `level`: the
 * title's heading level (2 when absent); the shell adds the view's own offset. A `ui-card-header`
 * child (one) stands in the head instead of `title` and `subtitle` (a name with a status beside
 * it). Without a title, a header or actions there is no head: a plain bordered container.
 * `label`: its accessible name when it has no `title` (a named region); none: a plain box.
 */
export interface CardProps {
  title?: string;
  subtitle?: string;
  icon?: string;
  level?: 2 | 3 | 4 | 5 | 6;
  label?: string;
}

/** How serious a finding is, from the worst. */
export type Severity = "error" | "warning" | "info" | "hint";

/** Where a finding is: a file, and where in it. */
export interface FindingLocation {
  path: string;
  line?: number;
  column?: number;
}

/** One finding (a problem, a secret, a changed file's note). */
export interface Finding {
  /** A stable id: the `open` event names it. */
  key: string;
  severity: Severity;
  message: string;
  /** Who found it (a scanner, a rule id): drawn after the message in muted text. */
  source?: string;
  /** Drawn as a link; pressing it sends `open`. */
  location?: FindingLocation;
}

/** A group of findings under a heading (a file, a rule), counted by severity. */
export interface FindingGroup {
  key: string;
  label: string;
  items: Finding[];
}

/** The most findings a `ui-findings` draws; the rest are dropped. */
export const MAX_FINDINGS = 2000;

/**
 * A findings list: `groups`, each a heading with its count and its findings, the most severe of a
 * group first; a finding shows its severity, message, source and location link. A group folds
 * with its heading. `label` is the list's accessible name; `empty`: the line drawn without a finding.
 */
export interface FindingsProps {
  label: string;
  groups: FindingGroup[];
  empty?: string;
}

/** The events of a `ui-findings`. */
export interface FindingsEvents {
  /** The location link of finding `key` (in group `group`) was pressed. */
  open: { key: string; group: string };
}

/**
 * The icon of a file or folder from its path, on the shell's one table (also the SDK's
 * {@link fileIconOf}). `dir`: a folder. Decorative: it draws no text.
 */
export interface FileIconProps {
  path: string;
  dir?: boolean;
}

/** One way a `ui-item-list` sorts: the `sortKeys` entry of each row it compares. */
export interface ItemSortOption {
  id: string;
  label: string;
}

/** The sort a `ui-item-list` is in: an option's `id`, and the direction. */
export interface ItemSort {
  id: string;
  dir: "asc" | "desc";
}

/**
 * A list of rows of any height (several lines, links), not virtual: tens to a few hundred rows. Its
 * children are `ui-list-item`s in the order to show: each holds `key`, `label` (with its `marks`),
 * a second line `detail`, `icon`, `dim`, `sortKeys` (the value of each sort option, number or text) and children
 * (badges, text, links, at most two icon buttons). `sortOptions` puts a sort menu above, the shell
 * orders the rows by `sortKeys` and sends `sort` (the view may keep it in `sort`); `pageSize` pages
 * the rows with Previous and Next; `reorderable` lets the person drag a row or press Alt+↑/↓
 * while no sort is in force, and sends `reorder` for the view to apply. `selected`, as a list's.
 */
export interface ItemListProps {
  label: string;
  density?: Density;
  selected?: string[];
  multiselect?: boolean;
  sortOptions?: ItemSortOption[];
  sort?: ItemSort | null;
  pageSize?: number;
  page?: number;
  reorderable?: boolean;
  /** The line drawn without a row. */
  empty?: string;
}

/** The events of a `ui-item-list`. */
export interface ItemListEvents {
  /** `selected`: the whole selection the shell now shows. */
  select: { key: string; selected: string[] };
  /** Enter or a double-click. */
  activate: { key: string };
  /** The person chose a sort (null: the view's own order). */
  sort: { sort: ItemSort | null };
  /** The person turned to page `page` (0-based). */
  page: { page: number };
  /** `keys` (in list order) were moved to `index` among the rows left, before `before` (null: at the end). */
  reorder: { keys: string[]; index: number; before: string | null };
}
