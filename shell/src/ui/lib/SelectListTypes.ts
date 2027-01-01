// The types of `SelectList`'s props (the list's own doc is in SelectList.tsx).

import type { JSX } from "solid-js";
import type { ReorderTarget, SortOption, SortState } from "./listOrder";
import type { Native } from "./native";

/** What a row's drawing may read of its row; reactive. */
export interface SelectListRow {
  selected: () => boolean;
  /** The row has the list's focus (the tab stop). */
  focused: () => boolean;
}

export type ActivateVia = "click" | "key";

export interface SelectListProps<T, G = never> extends Omit<Native<HTMLDivElement>, "onKeyDown" | "onSelectionChange"> {
  /** The list's accessible name. */
  label: string;
  /** The items, when not grouped. */
  items?: readonly T[];
  /** Groups of items, each drawn under `groupLabel`, its items from `groupItems`. */
  groups?: readonly G[];
  groupItems?: (group: G) => readonly T[];
  groupLabel?: (group: G) => JSX.Element;
  /** A stable key per item: the selection holds keys. */
  itemKey: (item: T) => string;
  /** Draws an item's content inside its row. */
  children: (item: T, row: SelectListRow) => JSX.Element;
  /** Several items at once (the default); false: one at a time. */
  multiple?: boolean;
  /** The selected keys, owned by the caller; without it the list keeps its own. */
  selected?: readonly string[];
  /** Every change of the selection, in the list's order. */
  onSelectionChange?: (keys: string[]) => void;
  /** Enter, and a plain double-click or click (`activateOn`): open the item. */
  onActivate?: (item: T, via: ActivateVia) => void;
  /**
   * What a pointer does to activate: `"double-click"` (the default; a click only selects) or
   * `"click"` (a plain click selects and activates, once; a modified click only selects).
   */
  activateOn?: "double-click" | "click";
  /** The item marked current (`aria-current`): the one open beside the list. */
  current?: (item: T) => boolean;
  /** A right-click (at the pointer), the Menu key or Shift+F10 (below the row). */
  onMenu?: (item: T, at: { x: number; y: number }, row: HTMLElement) => void;
  onKeyDown?: (e: KeyboardEvent) => void;
  /** The ways the person may sort the list; the sort menu shows only with some. */
  sortOptions?: readonly SortOption<T>[];
  /** The sort in force (null: the caller's order), owned by the caller; without it the list keeps its own, unsorted at first. */
  sort?: SortState | null;
  onSortChange?: (sort: SortState | null) => void;
  /**
   * Where the sort menu goes: above the rows (the default), or `none`, the caller drawing
   * SelectListBar's `SortMenu` itself (in its head), with `sort` and `onSortChange` its own.
   */
  sortMenu?: "above" | "none";
  /** Rearranges a group's items after the sort (a tree's order, with some rows left out); reactive. */
  arrange?: (items: readonly T[]) => readonly T[];
  /**
   * Which rows may move (drag, Alt+↑/↓), all when left out. A move is computed over these rows alone, in
   * the caller's order, so with `arrange` the others (a tree's nested rows) follow the row they hang from.
   */
  movable?: (item: T) => boolean;
  /** ArrowRight (`"expand"`) and ArrowLeft (`"collapse"`) on the focused row; it answers the key of the row to focus (a parent), or nothing when the key has no meaning there. */
  onExpand?: (item: T, action: "expand" | "collapse") => string | null | undefined;
  /** Rows on a page: pages, with Previous and Next. None: every row at once. */
  pageSize?: number;
  /** The page shown, 0-based, owned by the caller; without it the list keeps its own. */
  page?: number;
  onPageChange?: (page: number) => void;
  /** Rows move (drag, Alt+↑/↓) while no sort is in force; `keys` in list order. The caller applies the move. */
  onReorder?: (keys: string[], to: ReorderTarget) => void;
  /** With groups: whether rows may move into another group. Off by default. */
  reorderAcrossGroups?: boolean;
  /**
   * The order with no sort is the person's own ("Manual order" in the sort menu) rather than the
   * caller's ("Default order"). Left out: whether `onReorder` is given. For a caller that takes
   * `onReorder` away for a while (a filter) though the order stays the person's.
   */
  manualOrder?: boolean;
  /**
   * Draws the list as a `treegrid` rather than a `listbox`, for rows that hold controls of their own
   * (an option may hold none): each row a `row` with one `gridcell`, each group a `rowgroup` under a
   * header row. Keys, selection and looks are the same. `level`: a row's nesting, 1 at the top;
   * `expanded`: whether a parent row shows its children, undefined for a row with none. Off by default.
   */
  treegrid?: { level: (item: T) => number; expanded: (item: T) => boolean | undefined };
  /** The owner's name for this list (useKept.ts): its scroll place is kept under it. */
  keep?: string;
}
