// The look of Markdown (MarkdownTree.tsx), as Tailwind class lists: a document a view shows
// (`ui-markdown`, DOC_LOOK) and the parts a store page's Markdown shares with it (tables, task
// items, placeholders). Every class is written whole.

import type { MdLook } from "./MarkdownTree";

/**
 * `ui-markdown` itself: the box that scrolls. In a plugin tab it takes the room left and scrolls
 * alone (the `fills` variant, viewLook.ts's TAB_PAGE); elsewhere it is as tall as its text.
 * `relative` keeps the links' screen-reader text (`sr-only`, absolute) inside it: else it
 * stretches the page below the box and the window scrolls too.
 */
export const DOC_ROOT = "ui-markdown relative block min-block-0 min-inline-0 overflow-auto";
/** The text: as wide as its pane, as the rest of a tab's page (no cap: it left a wide empty margin). */
export const DOC_BODY = "flex flex-col gap-3 pe-2 pbe-4 text-md leading-[1.6] [overflow-wrap:anywhere]";
/** Said under a document cut at its size cap. */
export const DOC_CUT = "m-0 border-bs border-border pbs-2 text-sm text-muted italic";

/** Shared with a store page's Markdown: a table scrolls sideways in its own box. */
export const MD_TABLE_WRAP = "max-inline-full overflow-x-auto";
export const MD_TABLE = "border-collapse text-sm leading-[1.5]";
/** Cells wrap at words only: a narrow window scrolls the table sideways rather than split a word. */
export const MD_TH = "border border-border bg-surface-2 px-2 py-1 align-bottom font-semibold [overflow-wrap:normal]";
export const MD_TD = "border border-border px-2 py-1 align-top [overflow-wrap:normal]";
/** A task item: no bullet, its box on the first line. */
export const MD_TASK = "-ms-5 flex list-none items-baseline gap-[0.4rem] [&>div]:min-inline-0 [&>div]:flex-1 [&>span]:text-muted";
export const MD_PICTURE =
  "inline-flex items-center gap-1 rounded-sm border border-dashed border-border-strong px-[0.35rem] py-0 text-[0.85em] text-muted";
/** An image shown (MarkdownImages.tsx): never wider than its line, its proportions kept. */
export const MD_IMAGE = "inline-block block-auto max-inline-full rounded-sm align-middle";
/** A web image's placeholder, which loads it: MD_PICTURE's box as a button, in the text's own font. */
export const MD_PICTURE_LOAD = "cursor-pointer bg-transparent font-[inherit] hover:border-accent hover:text-text";
/** The host in it, after the alt text. */
export const MD_PICTURE_HOST = "border-s border-border-strong ps-1 font-mono text-[0.9em]";
export const MD_LINK = "text-accent-text underline underline-offset-2";

export const DOC_LOOK: MdLook = {
  p: "m-0",
  heading: {
    1: "m-0 border-be border-border pbe-1 text-xl font-semibold leading-[1.25] [&:not(:first-child)]:mbs-2",
    2: "m-0 border-be border-border pbe-1 text-lg font-semibold leading-[1.3] [&:not(:first-child)]:mbs-2",
    3: "m-0 text-[1.0625rem] font-semibold leading-[1.4] [&:not(:first-child)]:mbs-1",
    4: "m-0 text-md font-semibold",
    5: "m-0 text-sm font-semibold",
    6: "m-0 text-sm font-semibold text-muted",
  },
  pre: "m-0 overflow-x-auto rounded-sm border border-border bg-surface-2 p-3 font-mono text-sm leading-[1.5] whitespace-pre",
  preCode: "font-mono",
  quote: "m-0 flex flex-col gap-2 border-s-[3px] border-border-strong ps-3 text-muted",
  list: "m-0 flex flex-col gap-1 ps-6 [ol&]:list-decimal [ul&]:list-disc [ul_&]:[ul&]:list-[circle] [&>li>*+*]:mbs-1",
  task: MD_TASK,
  code: "rounded-[4px] border border-border bg-surface-2 px-[0.25rem] py-0 font-mono text-[0.85em]",
  link: MD_LINK,
  hr: "m-0 border-0 border-bs border-border",
  tableWrap: MD_TABLE_WRAP,
  table: MD_TABLE,
  th: MD_TH,
  td: MD_TD,
  picture: MD_PICTURE,
};

/** A wiki link as its source text, for when nothing draws it: `[[page]]`, or `[[page|label]]`. */
export function wikiSource(href: string, label: string | null): string {
  const named = label === null ? "" : `|${label}`;
  return `[[${href}${named}]]`;
}
