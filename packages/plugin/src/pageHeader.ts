// The page header family: `ui-page-header`, the one head of every plugin tab and sub-view, with
// its `ui-page-meta` line, and `ui-page-toolbar`, the row of view controls and actions it holds.
// The shell draws the look (one compact title size, a 32 px row, fixed padding, a divider) and
// folds the header when narrow; a view sends the words and the nodes, never a size or a gap.
// Their entries in `ComponentProps`, `ComponentEvents` and `COMPONENTS` are in components.ts.

import type { Tone } from "./contract.js";
import type { ToolbarEvents, ToolbarItem } from "./navigation.js";

/** A short status mark before the title (a file's `M`), in a tone. */
export interface PageHeaderBadge {
  label: string;
  tone?: Tone;
}

/**
 * The head of a tab or of a sub-view. `title` is one line, a heading (level 2 in a tab), cut with
 * an ellipsis when it has no room: at its end, or with `truncate: "middle"` in its middle, the
 * end kept (a path keeps its file name: `.papote/wiki/…/todo.md`); its tooltip and accessible
 * name keep it whole. `icon` (a Lucide name) and `badge` stand before it. `meta` is a small quiet
 * line under the title (`42 files · 6 folders`); a `ui-page-meta` child holds richer facts
 * (`Modified +28 −29` in tones), after `meta` when both are given.
 *
 * Children other than `ui-page-meta` stand on the title row, after the title: one
 * `ui-page-toolbar`, typically. When narrow, the toolbar's `auto` actions fold into its ⋯ menu
 * first, then its controls move to a row of their own under the title, then the title is cut.
 *
 * `menu`, `menuContext`: as a `ui-stack`'s, right-click, the Menu key or Shift+F10 on the header
 * opens the `shell.menu` place `menu` with the facts `menuContext` (an object), drawn by the
 * shell, and the shell draws the place's wand at the end of the title row, after the actions. A
 * `wandSlot` inside the header takes that wand instead.
 *
 * `wandSlot`: the header is itself the slot of the nearest enclosing `menu` (a `ui-stack`'s around
 * it): that wand is drawn at the end of the title row, after the actions, and stays there when the
 * header folds, rather than at the end of the stack.
 *
 * `lead`: what starts the header. `title` (the default) is the form above. `tabs`: the toolbar's
 * `ui-tabs` are the header (a Dashboard's dashboards): one row, 48 px high, the tabs from its start
 * edge at its whole height, unboxed, the current one underlined in the accent on the header's
 * bottom line, the strip's "+" right after the last tab; then, at the row's end, `meta` (small and
 * quiet, on the row rather than under it), the toolbar's actions and the wand. The title, its icon
 * and its badge are not drawn: the title stays the header's heading for assistive software, so it
 * still names the header. The header never folds: when narrow, the meta gives way first, then the
 * tabs scroll sideways under a fade (the current one kept in view) while the "+", the actions and
 * the ⋯ stay; on a very narrow row an action's text is hidden, its icon and its accessible name
 * kept. So give such a strip no `collapse`, and every action drawn in the bar an `icon`.
 */
export interface PageHeaderProps {
  title: string;
  icon?: string;
  badge?: PageHeaderBadge;
  meta?: string;
  truncate?: "end" | "middle";
  lead?: "title" | "tabs";
  menu?: string;
  menuContext?: Record<string, unknown>;
  wandSlot?: boolean;
}

/**
 * A page header's toolbar: the view's controls (its children: `ui-segmented`, `ui-select`,
 * `ui-chip`, `ui-picker`, `ui-button`…) at its start, and its actions (`items`, drawn and folded
 * as a `ui-toolbar`'s, each `press`ed by its `key`) at its end. Every control is drawn at the small
 * size and one row's height (32 px), and a `ui-select` shows its label inline (`Whitespace: All`)
 * instead of above it. `label` names the actions' toolbar; `overflowLabel` its ⋯ button (`More`).
 */
export interface PageToolbarProps {
  label: string;
  items?: ToolbarItem[];
  overflowLabel?: string;
  /** The controls stay on the title's row, at its end, whatever the width: the title is cut instead of the header folding. */
  nowrap?: boolean;
}

/** `press`: an action was pressed, in the bar or in the ⋯ menu. */
export type PageToolbarEvents = ToolbarEvents;
