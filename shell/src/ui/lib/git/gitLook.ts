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
  subject: "ui-commit-subject min-inline-0 flex-1 truncate",
  refs: "flex flex-none items-center gap-1",
  author: "ui-commit-author hidden flex-none truncate text-xs text-muted @regular:inline @regular:max-inline-[10rem]",
  time: "ui-commit-time flex-none text-xs text-muted",
  empty: "ui-commit-empty m-0 p-3 text-sm text-muted",
} as const;

/** A ref's look by kind, a pill. */
export const REF_LOOK: Record<CommitRefKind, string> = {
  head: "ui-ref flex-none rounded-full border border-accent px-2 text-xs font-semibold text-accent-text",
  branch: "ui-ref flex-none rounded-full bg-accent-soft px-2 text-xs text-accent-text",
  remote: "ui-ref flex-none rounded-full bg-surface-2 px-2 text-xs text-muted",
  tag: "ui-ref flex-none rounded-full bg-pending-bg px-2 text-xs text-pending-text",
};

export const BLAME = {
  region: "ui-blame min-inline-0 overflow-auto font-mono text-xs",
  // A line off screen is not laid out (up to GIT_MAX_BLAME_LINES lines): its height is kept.
  line: "ui-blame-line flex min-inline-full min-block-[1.4rem] items-stretch [inline-size:max-content] [content-visibility:auto] [contain-intrinsic-block-size:auto_1.4rem]",
  runStart: "border-bs border-border",
  gutter: "ui-blame-gutter sticky inset-is-0 flex inline-[14rem] flex-none items-center gap-2 border-ie border-border bg-surface px-2 text-muted",
  gutterButton: `flex inline-full min-inline-0 items-center gap-2 border-0 bg-transparent p-0 text-start font-mono text-xs text-muted hover:text-text ${FOCUS_INSET}`,
  hash: "flex-none text-accent-text",
  author: "min-inline-0 flex-1 truncate",
  time: "flex-none",
  number: "inline-[4ch] flex-none px-1 text-end text-muted tabular-nums select-none",
  code: "min-inline-0 flex-1 px-2 whitespace-pre",
  selected: "bg-accent-soft",
  cut: "m-0 p-2 text-muted",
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
