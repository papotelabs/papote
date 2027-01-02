// The virtual list and tree of the contract (wiki: Remote rendering, "Virtual lists"): their
// props, the props of a row, and the events the shell sends. A `ui-list` or `ui-tree` never holds
// all its rows: it declares a `count`, the shell asks for the rows it is about to show with
// `range`, and the view inserts those rows as `ui-list-item` children, each placed by its `index`.
// A tree is a list whose rows have a `depth`: the view keeps the tree and serves its flattened
// visible rows, so a collapsed folder costs nothing.

import type { Tone } from "./contract.js";
import type { KeyEvents, KeyPayload, Keyed, Mods } from "./components.js";

/** How many of a row's `marks` the shell draws; the rest are left plain. */
export const MAX_ROW_MARKS = 32;

/** The shell's own row height: `compact` (the default) for a file tree, `regular` for a roomier list. */
export type Density = "compact" | "regular";

/** Where `scrollTo` puts its row: at the top, in the middle, or just into view. */
export type ScrollAlign = "start" | "center" | "nearest";

/**
 * A command by prop: the shell scrolls to row `index` once per new `seq` (a `scrollTo` with the
 * `seq` it already followed is ignored, so setting other props never scrolls again).
 */
export interface ScrollTo {
  index: number;
  align?: ScrollAlign;
  seq: number;
}

/** The props of a `ui-list` or a `ui-tree`. */
export interface ListProps extends Keyed {
  /** Rows in the whole list: the shell sizes the scroll area from it. */
  count: number;
  /** The list's accessible name. */
  label: string;
  density?: Density;
  /**
   * The keys of the selected rows. The shell shows a click's or a key's selection at once and
   * sends `select` with a `seq`; a `selected` set with an older `seq` than the latest is dropped,
   * as a text field's `value` is. `setProp` stamps a `selected` set without a `seq` with the
   * latest `select` the view has had, so a view may select a row on its own (a file opened
   * elsewhere) and have it shown; set `focusKey` and `scrollTo` with it to bring it into view.
   */
  selected?: string[];
  /** The row with keyboard focus; the shell keeps it as focus moves, and scrolls to a new one. */
  focusKey?: string;
  scrollTo?: ScrollTo;
  /** Ctrl- and Shift-click, Shift-arrows and Ctrl+Space select several rows. */
  multiselect?: boolean;
  /** Letters typed move focus to the next row whose label starts with them. */
  typeahead?: boolean;
  /**
   * A `shell.menu` place: right-click on a row, the Menu key or Shift+F10 opens it with the row's
   * `menuContext`, drawn by the shell; the view then gets no `contextmenu`.
   */
  menu?: string;
  /**
   * A focus scope, `<plugin>.<name>` (`files.explorer`), that the plugin's `shell.command` keys
   * may name. Another plugin's prefix is ignored. The rows themselves are in the core's `list` scope.
   */
  scope?: string;
}

/**
 * The props of a `ui-list`: a list's, and `reorderable` (not a tree's). With it each row shows a
 * grip, the person drags a row or presses Alt+↑/↓ on the focused one, and the list sends
 * `reorder`. The view owns the order: the shell moves no row itself; it says the move aloud and
 * keeps the focus on the row once the view sends it at its new `index` (a move the view refuses
 * changes nothing). One row moves at a time, the selection included or not.
 */
export interface FlatListProps extends ListProps {
  reorderable?: boolean;
}

/** `reorder`: row `key` moved from `from` to `to`, its index once moved (both in the whole list). */
export interface ListReorderPayload {
  key: string;
  from: number;
  to: number;
}

/** A row's badge letter (`ListItemProps.decoration`): 1–2 characters. */
export interface RowDecoration {
  letter: string;
  tone?: Tone;
  title?: string;
}

/**
 * One item of the `files.tree.decorations` slot, as `tree.decorations` answers `{ items }`:
 * `path` is workspace-relative with `/` (usually a file), `letter` 1–2 characters (git: M, A, U,
 * D, R, C, !), `tone` its colour, `title` a tooltip ("Modified"). At most 20,000, one per path.
 */
export interface TreeDecoration {
  path: string;
  letter: string;
  tone: Tone;
  title: string;
}

/** The props of a `ui-list-item`: one row, only inside a `ui-list` or `ui-tree`. */
export interface ListItemProps {
  /**
   * Its place in the list, 0-based: the shell draws it there, so rows may come in any order.
   * Required in a `ui-list` and a `ui-tree`; a `ui-item-list` draws its rows in child order and
   * needs none.
   */
  index?: number;
  /** A stable id (a path): selection, focus and events use it. */
  key: string;
  /** In a tree: 0 for a top row. */
  depth?: number;
  /** In a tree: the row has children (a folder), and whether they are shown. */
  expandable?: boolean;
  expanded?: boolean;
  /** A Lucide name. */
  icon?: string;
  /** The row's text, also what type-ahead matches. Children (a `ui-badge`, a `ui-text`) follow it. */
  label?: string;
  /**
   * Parts of `label` drawn highlighted (a search's matches): `[from, to]` in UTF-16 units, `from`
   * included and `to` excluded, sorted and not overlapping. The shell skips a range that is not
   * two integers, is empty, falls outside the label or overlaps the one before; it widens one that
   * would split a surrogate pair, and draws at most {@link MAX_ROW_MARKS}. The label's text and
   * accessible name stay the same.
   */
  marks?: [number, number][];
  /** A `ui-item-list` row's second line, in muted text (a path, a time). Not drawn in a virtual list. */
  detail?: string;
  /** A `ui-item-list` row's value for each of the list's sort options, by the option's `id`. */
  sortKeys?: Record<string, string | number>;
  /** Drawn faded: an excluded file. */
  dim?: boolean;
  /** Colours the row's label (a modified file); `dim` still fades it. */
  tone?: Tone;
  /** A small letter at the row's right end, in its tone, with `title` as tooltip. */
  decoration?: RowDecoration;
  /** The facts the list's `menu` opens with for this row (at most 1 KB of JSON). */
  menuContext?: Record<string, unknown>;
}

/** `range`: the rows the shell is about to show, `from` included, `to` excluded. Rising `seq`. */
export interface RangePayload {
  from: number;
  to: number;
  seq: number;
}

/** A row an event is about. */
export interface RowRef {
  key: string;
  index: number;
}

/**
 * How a row was selected: `click` a left click (with Ctrl or Shift too: see `mods`), `key` the
 * keyboard (arrows, Home/End, Page Up/Down, Space, type-ahead), `menu` a right-click on a row
 * not yet selected. A view that acts on a selection (a folder opening on one click) acts on
 * `click` only, so arrowing past rows does not.
 */
export type SelectVia = "click" | "key" | "menu";

/**
 * `select`: the person selected `key`, `via` a click, a key or a right-click. `selected` is the
 * whole selection the shell now shows; with Shift, `anchor` is where the range started (rows
 * between that the shell does not hold are not in `selected`: the view adds them). The event's
 * `seq` goes with a `selected` the view sets back.
 */
export interface SelectPayload extends RowRef {
  via: SelectVia;
  mods: Omit<Mods, "meta">;
  selected: string[];
  anchor?: number;
}

/** The list's events: the rows' events all name their row. */
export interface ListEvents extends Pick<KeyEvents, "focus" | "blur"> {
  range: RangePayload;
  select: SelectPayload;
  /** Enter or a double-click. */
  activate: RowRef;
  /** The chevron, → on a closed row or ← on an open one: show or hide its children. */
  toggle: RowRef & { expanded: boolean };
  /** Letters typed that match none of the rows the shell holds: search on from row `from`. */
  typeahead: { text: string; from: number };
  /** One of the list's `keys`, with the focused row's `key` and `index` (none on an empty list). */
  key: KeyPayload & Partial<RowRef>;
  /** Without `menu`: the view opens its own `ui-menu` at `x`, `y`. `key` and `index`: the row, if any. */
  contextmenu: { key?: string; index?: number; x: number; y: number; via: "mouse" | "key" };
}

/** A `ui-list`'s events: a list's, and `reorder` when it is `reorderable`. */
export interface FlatListEvents extends ListEvents {
  reorder: ListReorderPayload;
}
