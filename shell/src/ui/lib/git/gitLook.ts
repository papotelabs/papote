// The looks of the Git family (commit list, graph, blame, conflict view), every class written whole
// (look.ts says why).

import type { CommitRefKind } from "@papote/plugin";
import { FOCUS_INSET } from "../look";

/** One graph lane's width and the row's height, in pixels: the SVG is drawn in these units. */
export const LANE_W = 14;
export const ROW_H = 32;

/** The colours lanes cycle through (a lane keeps its colour down the list). */
export const LANE_COLORS = ["text-accent-text", "text-ok-text", "text-pending-text", "text-bad-text", "text-plug", "text-muted"] as const;

export const COMMITS = {
  list: "ui-commit-list @container m-0 flex min-inline-0 list-none flex-col p-0 text-sm",
  // A row off screen is not laid out (up to GIT_MAX_COMMITS rows): its height is kept.
  item: "m-0 flex min-inline-0 p-0 [content-visibility:auto] [contain-intrinsic-block-size:auto_32px]",
  row: `ui-commit flex min-inline-0 flex-1 items-center gap-2 border-0 bg-transparent px-2 text-start text-text hover:bg-surface-2 aria-selected:bg-accent-soft ${FOCUS_INSET}`,
  graph: "ui-commit-graph flex-none self-stretch overflow-visible",
  hash: "ui-commit-hash flex-none font-mono text-xs text-muted",
  // The subject keeps a readable start; the refs give way first, each cut with an ellipsis.
  subject: "ui-commit-subject min-inline-[min(4.5rem,40%)] flex-1 truncate",
  refs: "flex min-inline-0 items-center gap-1 overflow-hidden",
  author: "ui-commit-author hidden flex-none truncate text-xs text-muted @regular:inline @regular:max-inline-[10rem]",
  time: "ui-commit-time flex-none text-xs text-muted",
  empty: "ui-commit-empty m-0 p-3 text-sm text-muted",
} as const;

/** A ref's look by kind, a pill. */
export const REF_LOOK: Record<CommitRefKind, string> = {
  head: "ui-ref flex-none rounded-full border border-accent px-2 text-xs font-semibold text-accent-text",
  branch: "ui-ref min-inline-0 truncate rounded-full bg-accent-soft px-2 text-xs text-accent-text",
  remote: "ui-ref min-inline-0 truncate rounded-full bg-surface-2 px-2 text-xs text-muted",
  tag: "ui-ref min-inline-0 truncate rounded-full bg-pending-bg px-2 text-xs text-pending-text",
};

/**
 * The blame looks as `ui-diff` beside it does (editor/diffLook.ts, editor/theme.ts): its rounded
 * frame, its code size and line height, a gutter of line numbers ruled off from the text. The line
 * height is a length, inherited whole by every cell (the column's UI-font texts included), so the
 * column's words and the code share one line box and one baseline.
 */
export const BLAME = {
  region: `ui-blame min-inline-0 overflow-auto rounded-sm border border-border bg-surface font-mono text-[0.8125rem] leading-[1.3rem] ${FOCUS_INSET}`,
  // A line off screen is not laid out (up to GIT_MAX_BLAME_LINES lines): its height is kept.
  line: "ui-blame-line flex min-inline-full items-stretch [inline-size:max-content] [content-visibility:auto] [contain-intrinsic-block-size:auto_1.3rem]",
  // A run's first line is ruled off from the run above; the first of all has the frame's edge.
  runStart: "not-first:border-bs not-first:border-border",
  // The column and the numbers stay in place while the text scrolls sideways, one ruled-off gutter.
  gutter: "ui-blame-gutter sticky inset-is-0 flex flex-none items-stretch border-ie border-border bg-surface text-muted",
  info: "ui-blame-info flex inline-[14rem] min-inline-0 flex-none items-baseline gap-2 px-2",
  gutterButton: `ui-blame-info flex inline-[14rem] min-inline-0 flex-none items-baseline gap-2 border-0 bg-transparent px-2 py-0 text-start text-muted hover:text-text ${FOCUS_INSET}`,
  // The hash in the code font, the author and the time in the UI font, as `ui-commit-list` has them.
  hash: "flex-none font-mono text-[0.75rem] text-accent-text",
  author: "min-inline-0 flex-1 truncate font-sans text-[0.75rem]",
  time: "flex-none font-sans text-[0.75rem]",
  // As the editor's line numbers: right-aligned, CodeMirror's own padding, as wide as the most digits.
  number: "ui-blame-number flex-none ps-[5px] pe-[3px] text-end text-muted tabular-nums select-none",
  code: "min-inline-0 flex-1 ps-[6px] pe-[2px] whitespace-pre text-text",
  selected: "bg-accent-soft",
  cut: "m-0 border-bs border-border p-2 font-sans text-xs text-muted",
} as const;

export const CONFLICT = {
  region: "ui-conflict @container flex min-inline-0 flex-col gap-3 text-sm",
  summary: "m-0 text-xs font-semibold text-muted",
  text: "ui-conflict-text m-0 min-inline-0 overflow-x-auto font-mono text-xs whitespace-pre text-muted",
  block: "ui-conflict-block flex min-inline-0 flex-col overflow-hidden rounded-md border border-border bg-surface",
  head: "flex flex-wrap items-center justify-between gap-2 border-be border-border px-3 py-1 text-xs font-bold",
  actions: "flex flex-wrap items-center gap-1",
  columns: "grid min-inline-0 grid-cols-2 @max-regular:grid-cols-1",
  column: "flex min-inline-0 flex-col",
  columnHead: "m-0 px-3 py-1 text-xs font-bold text-muted",
  ours: "bg-ok-bg",
  theirs: "bg-accent-soft",
  base: "col-span-full bg-surface-2",
  code: "m-0 min-inline-0 overflow-x-auto px-3 py-1 font-mono text-xs whitespace-pre",
  resolved: "m-0 min-inline-0 overflow-x-auto bg-surface-2 px-3 py-1 font-mono text-xs whitespace-pre",
} as const;
