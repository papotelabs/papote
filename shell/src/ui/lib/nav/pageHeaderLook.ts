// `ui-page-header`'s and `ui-page-toolbar`'s looks (PageHeader.tsx draws them). One title size,
// one 32 px row, fixed padding and a divider, whatever the view: a view sends no size or gap.
//
// The header's row wraps, its items placed by `order`: the title (0), a toolbar's controls and
// actions (1), the meta line (2, a row of its own), and, folded, a break (2) and the controls (3)
// on a row of their own. The widths it is measured with reach the CSS as variables (`--title-w`,
// and a sized toolbar's `--bar-*`), never as a class built from a number.

import { cx } from "../native";

/** The space between the header's items, in px: `gap-x-3` (--space-3, 0.75rem). */
export const HEADER_GAP_PX = 12;

export const PAGE_HEADER = {
  root: "ui-page-header relative flex min-inline-0 flex-col border-be border-border px-3 py-2",
  row: "ui-page-header-row flex min-inline-0 flex-wrap items-center gap-x-3 gap-y-0",
  /** Icon, badge and title: one 32 px line. */
  titleBox: "ui-page-header-title order-0 flex min-block-[2rem] min-inline-0 items-center gap-2 [&_.ui-icon]:inline-[1rem] [&_.ui-icon]:block-[1rem] [&_.ui-icon]:text-muted",
  /** Flat, the title grows into the room the actions leave, pushing them to the end. */
  titleFlat: "flex-[1_1_auto]",
  /** With a `nowrap` toolbar: it takes what the controls leave and is cut, so they stay on its row. */
  titlePinned: "flex-[1_1_0%]",
  /** Folded, it takes its whole width before the actions unfold, and gives way last. */
  titleFolded: "flex-[1000000_1_0%] max-inline-[var(--title-w,none)]",
  heading: "ui-page-title m-0 min-inline-0 text-md font-semibold text-text",
  /** Cut at its end. */
  cutEnd: "truncate",
  /** Cut in its middle: the head gives way, the tail stays (and is cut at its end when alone too wide). */
  cutMiddle: "flex min-inline-0 whitespace-nowrap",
  head: "min-inline-0 flex-[0_1_auto] truncate",
  tail: "max-inline-full flex-none truncate",
  /** The meta line: small and quiet, a row of its own under the title; its texts are small whatever they ask. */
  meta: "ui-page-meta order-2 m-0 flex min-inline-0 basis-full flex-wrap items-center gap-x-2 text-xs text-muted [overflow-wrap:anywhere] [&_.ui-text]:text-xs",
  /** The row's end (a wand): after the actions, on the title row folded or not; gone while empty. */
  end: "ui-page-header-end order-1 flex flex-none items-center empty:hidden",
  /** Folded: ends the title row, so the controls start a row of their own. */
  breakRow: "order-2 basis-full block-0",
  /** The hidden copy of the title line that measures its whole width. */
  probe: "flex items-center gap-2 text-md font-semibold [&_.ui-icon]:inline-[1rem] [&_.ui-icon]:block-[1rem]",
} as const;

/**
 * Every control in a page toolbar: the small size and one 32 px row (44 px on a phone, the touch
 * floor of look.ts's TOUCH stays), so their text lines up. An inline-labelled select's box is the
 * labelled frame, not the select in it.
 */
const ONE_ROW = cx(
  "[&_:is(.ui-button,.ui-chip,.ui-field-inline,.ui-segmented,.ui-text-field,.ui-split-button)]:block-[2rem]",
  "[&_.ui-select:not(.ui-select-inline)]:block-[2rem] [&_.ui-select:not(.ui-select-inline)]:py-0 [&_.ui-select:not(.ui-select-inline)]:text-xs",
  "[&_:is(.ui-button,.ui-chip,.ui-text-field)]:py-0 [&_:is(.ui-button,.ui-chip,.ui-text-field)]:text-xs",
  "[&_.ui-icon-button]:inline-[2rem] [&_.ui-icon-button]:block-[2rem] max-regular:[&_.ui-icon-button]:inline-[44px] max-regular:[&_.ui-icon-button]:block-[44px]",
  "[&_.ui-segmented]:flex-nowrap [&_.ui-segmented>button]:py-0",
);

/**
 * A tab strip in a page toolbar (Tabs.tsx): drawn as fields.tsx's segmented control, not as the
 * editor's strip. One bordered 32 px row, rounded, no strip background or line under it; the tabs
 * split by a line, the current one filled with the accent rather than lit on its top edge (and kept bold, a mark
 * that does not rest on colour alone), each
 * tab's button the whole row's height (its inset focus ring with it). Elsewhere the strip keeps its
 * editor look: these rules hold only under a page toolbar.
 */
const TABS_ROW = cx(
  "[&_.ui-tabs]:block-[2rem] [&_.ui-tabs]:max-inline-full [&_.ui-tabs]:rounded-sm [&_.ui-tabs]:border [&_.ui-tabs]:border-border-strong [&_.ui-tabs]:bg-transparent",
  "[&_.ui-tab:last-child]:border-e-0 [&_.ui-tab-btn]:self-stretch [&_.ui-tab-btn]:px-[0.7rem] [&_.ui-tab-btn]:py-0",
  "[&_.ui-tab[data-current]]:bg-accent [&_.ui-tab[data-current]]:text-on-accent [&_.ui-tab[data-current]]:shadow-none",
  "[&_.ui-tab[data-current]_:is(.ui-tab-x,.ui-tab-more)]:text-on-accent",
);

export const PAGE_TOOLBAR = {
  /** In a header: its parts are the header row's items. */
  inHeader: cx("ui-page-toolbar contents", ONE_ROW, TABS_ROW),
  /** Alone: a row of its own, controls at the start, actions at the end. */
  alone: cx("ui-page-toolbar flex min-inline-0 flex-wrap items-center gap-x-3 gap-y-2", ONE_ROW, TABS_ROW),
  /** The controls: at their own width, wrapping only when wider than the row. */
  controls: "ui-page-toolbar-controls flex min-inline-0 max-inline-full flex-none inline-[max-content] flex-wrap items-center gap-2",
  controlsFlat: "order-1",
  controlsFolded: "order-3 mbs-2",
  /** The actions: after the controls, at the end of the row. */
  actions: "ui-page-toolbar-actions order-1 ms-auto justify-end",
} as const;
